//! Ventana principal: barra, estado vacío, atajos y apertura de archivos.

use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use gettextrs::gettext;

use crate::area::Area;
use crate::bsp::Direction;
use crate::i18n::{N_, fill, with_key};
use crate::media;

/// Celdas que se abren de golpe al pasar una carpeta; el resto se recorre con N/P.
const FOLDER_LIMIT: usize = 12;
/// Aire entre el mosaico y el borde de la ventana.
const MARGIN: i32 = 8;

const SHORTCUTS: &[(&str, &[(&str, &str)])] = &[
    (
        N_("Tiles"),
        &[
            (N_("Focus neighboring tile"), "Left Down Up Right"),
            (N_("Focus (Vim style)"), "h j k l"),
            (N_("Focus next / previous"), "Tab <Shift>Tab"),
            (N_("Swap with neighbor"), "<Shift>Left <Shift>Right"),
            (N_("Resize"), "<Ctrl>Left <Ctrl>Right"),
            (N_("Show only the focused tile"), "f"),
            (N_("Rotate split"), "t"),
            (N_("Equalize sizes"), "b"),
            (N_("Close tile"), "q <Ctrl>w"),
        ],
    ),
    (
        N_("While dragging a tile"),
        &[
            (N_("Span that many columns or rows"), "1 2 3"),
            (
                N_("Span one more / one less (or use the wheel)"),
                "plus minus",
            ),
            (N_("Cancel"), "Escape"),
        ],
    ),
    (
        N_("Image"),
        &[
            (N_("Next / previous file in the folder"), "n p"),
            (N_("Zoom in / zoom out / fit"), "plus minus 0"),
            (N_("Fill the tile, cropping"), "c"),
            (N_("Rotate 90°"), "r <Shift>r"),
        ],
    ),
    (
        N_("Video"),
        &[
            (N_("Play / pause"), "space"),
            (N_("Play / pause all"), "<Shift>space"),
            (N_("Back / forward 5 s"), "comma period"),
            (N_("Mute / unmute"), "m"),
            (N_("Hear only the focused tile"), "<Shift>m"),
            (N_("Mute / unmute all"), "a"),
        ],
    ),
    (
        N_("General"),
        &[
            (N_("Open files"), "<Ctrl>o"),
            (N_("Open folder"), "<Ctrl><Shift>o"),
            (N_("Fullscreen"), "F11"),
            (N_("Leave fullscreen or single-tile view"), "Escape"),
            (N_("Quit"), "<Ctrl>q"),
        ],
    ),
];

fn unreadable(name: &str, error: &glib::Error) -> String {
    fill(
        &gettext("Could not read “{name}”: {error}"),
        &[("name", name), ("error", error.message())],
    )
}

// Fuera del cierre que la usa: xgettext no lee dentro de `glib::clone!`.
fn position_text(area: &Area) -> String {
    let text = fill(
        &gettext("{position} of {total}"),
        &[
            ("position", &area.position().to_string()),
            ("total", &area.len().to_string()),
        ],
    );
    if area.is_monocle() {
        format!("{text} · {}", gettext("single tile"))
    } else {
        text
    }
}

/// Pantalla de inicio: qué es, cómo abrir algo y los gestos principales.
fn welcome() -> gtk::Widget {
    let logo = gtk::Image::from_icon_name(crate::APP_ID);
    if !gtk::IconTheme::for_display(&logo.display()).has_icon(crate::APP_ID) {
        logo.set_icon_name(Some("view-grid-symbolic"));
    }
    logo.set_pixel_size(112);
    logo.add_css_class("icon-dropshadow");
    let title = gtk::Label::new(Some(&gettext("See it all at once")));
    title.add_css_class("title-1");
    let text = gtk::Label::new(Some(&gettext("Drop your pictures, videos or folders here")));
    text.add_css_class("dim-label");

    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    buttons.set_halign(gtk::Align::Center);
    for (label, action, class) in [
        (gettext("Open files"), "win.open", "suggested-action"),
        (gettext("Open folder"), "win.open-folder", "raised"),
    ] {
        let button = gtk::Button::with_label(&label);
        button.set_action_name(Some(action));
        button.add_css_class("pill");
        button.add_css_class(class);
        buttons.append(&button);
    }

    let tips = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    tips.set_homogeneous(true);
    tips.set_margin_top(18);
    for (icon, name, tip) in [
        (
            "view-grid-symbolic",
            gettext("Arrange"),
            gettext("Drag a tile to the edge of another one, or of the window"),
        ),
        (
            "view-fullscreen-symbolic",
            gettext("Enlarge"),
            gettext("Double-click to see just one; the wheel zooms"),
        ),
        (
            "audio-volume-high-symbolic",
            gettext("Listen"),
            gettext("Every video has its own volume and mute button"),
        ),
    ] {
        let image = gtk::Image::from_icon_name(icon);
        image.set_halign(gtk::Align::Start);
        image.add_css_class("accent");
        let name = gtk::Label::new(Some(&name));
        name.set_xalign(0.0);
        name.add_css_class("heading");
        let tip = gtk::Label::new(Some(&tip));
        tip.set_xalign(0.0);
        tip.set_wrap(true);
        tip.set_max_width_chars(22);
        tip.add_css_class("dim-label");
        tip.add_css_class("caption");
        let card = gtk::Box::new(gtk::Orientation::Vertical, 6);
        card.add_css_class("tip");
        card.append(&image);
        card.append(&name);
        card.append(&tip);
        tips.append(&card);
    }

    let page = gtk::Box::new(gtk::Orientation::Vertical, 12);
    page.set_halign(gtk::Align::Center);
    page.set_valign(gtk::Align::Center);
    page.append(&logo);
    page.append(&title);
    page.append(&text);
    page.append(&buttons);
    page.append(&tips);
    // Con la ventana pequeña se desplaza en vez de imponerle un tamaño mínimo.
    gtk::ScrolledWindow::builder().child(&page).build().upcast()
}

#[derive(Clone)]
pub struct Window {
    window: adw::ApplicationWindow,
    area: Area,
    toasts: adw::ToastOverlay,
}

impl Window {
    pub fn new(app: &adw::Application) -> Rc<Self> {
        let area = Area::default();

        let open_menu = gio::Menu::new();
        open_menu.append(Some(&gettext("Open files")), Some("win.open"));
        open_menu.append(Some(&gettext("Open folder")), Some("win.open-folder"));
        let content = adw::ButtonContent::builder()
            .icon_name("list-add-symbolic")
            .label(gettext("Add"))
            .build();
        let open = adw::SplitButton::builder()
            .child(&content)
            .menu_model(&open_menu)
            .action_name("win.open")
            .tooltip_text(with_key(&gettext("Open files"), "<Ctrl>o"))
            .build();

        let menu = gio::Menu::new();
        let layout = gio::Menu::new();
        layout.append(
            Some(&gettext("Hear only the focused tile")),
            Some("win.solo"),
        );
        layout.append(Some(&gettext("Close all tiles")), Some("win.close-all"));
        menu.append_section(None, &layout);
        let general = gio::Menu::new();
        general.append(Some(&gettext("Fullscreen")), Some("win.fullscreen"));
        general.append(Some(&gettext("Keyboard shortcuts")), Some("win.shortcuts"));
        general.append(Some(&gettext("About Vetrata")), Some("win.about"));
        menu.append_section(None, &general);
        let menu_button = gtk::MenuButton::builder()
            .icon_name("open-menu-symbolic")
            .menu_model(&menu)
            .primary(true)
            .tooltip_text(gettext("Menu"))
            .build();

        let tool = |icon: &str, tip: String, action: &str| {
            gtk::Button::builder()
                .icon_name(icon)
                .tooltip_text(tip)
                .action_name(action)
                .build()
        };
        let play_all = tool(
            "media-playback-pause-symbolic",
            with_key(&gettext("Play / pause all"), "<Shift>space"),
            "win.play-all",
        );
        let mute_all = tool(
            "audio-volume-high-symbolic",
            with_key(&gettext("Mute / unmute all"), "a"),
            "win.mute-all",
        );
        let balance = tool(
            "view-grid-symbolic",
            with_key(&gettext("Equalize sizes"), "b"),
            "win.balance",
        );
        let single = tool(
            "view-fullscreen-symbolic",
            with_key(&gettext("Show only the focused tile"), "f"),
            "win.monocle",
        );
        let tools = gtk::Box::new(gtk::Orientation::Horizontal, 2);
        tools.add_css_class("tools");
        for button in [&play_all, &mute_all, &balance, &single] {
            button.add_css_class("flat");
            button.set_focus_on_click(false);
            tools.append(button);
        }

        let title = adw::WindowTitle::new("Vetrata", "");
        let header = adw::HeaderBar::builder().title_widget(&title).build();
        header.pack_start(&open);
        header.pack_end(&menu_button);
        header.pack_end(&tools);

        let empty = welcome();
        let stack = gtk::Overlay::new();
        stack.set_child(Some(&area));
        stack.add_overlay(&empty);
        let toasts = adw::ToastOverlay::new();
        toasts.set_child(Some(&stack));
        let view = adw::ToolbarView::new();
        view.add_top_bar(&header);
        view.set_content(Some(&toasts));

        let window = adw::ApplicationWindow::builder()
            .application(app)
            .title("Vetrata")
            .default_width(1280)
            .default_height(800)
            .content(&view)
            .build();
        window.add_css_class("vetrata");
        let set_margin = |area: &Area, margin: i32| {
            area.set_margin_start(margin);
            area.set_margin_end(margin);
            area.set_margin_bottom(margin);
        };
        set_margin(&area, MARGIN);
        window.connect_fullscreened_notify(glib::clone!(
            #[weak]
            area,
            move |w| {
                view.set_reveal_top_bars(!w.is_fullscreen());
                set_margin(&area, if w.is_fullscreen() { 0 } else { MARGIN });
            }
        ));

        area.connect_changed(glib::clone!(
            #[weak]
            window,
            move |area| {
                empty.set_visible(area.len() == 0);
                tools.set_visible(area.len() > 0);
                play_all.set_visible(area.has_videos());
                mute_all.set_visible(area.has_videos());
                play_all.set_icon_name(if area.any_playing() {
                    "media-playback-pause-symbolic"
                } else {
                    "media-playback-start-symbolic"
                });
                mute_all.set_icon_name(if area.any_audible() {
                    "audio-volume-high-symbolic"
                } else {
                    "audio-volume-muted-symbolic"
                });
                single.set_icon_name(if area.is_monocle() {
                    "view-restore-symbolic"
                } else {
                    "view-fullscreen-symbolic"
                });
                let Some(tile) = area.focused_tile() else {
                    title.set_title("Vetrata");
                    title.set_subtitle("");
                    window.set_title(Some("Vetrata"));
                    return;
                };
                let name = tile.name();
                window.set_title(Some(&name));
                title.set_title(&name);
                title.set_subtitle(&position_text(area));
            }
        ));

        window.connect_close_request(glib::clone!(
            #[weak]
            area,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_| {
                area.close_all();
                glib::Propagation::Proceed
            }
        ));

        area.emit_by_name::<()>("changed", &[]);

        let this = Rc::new(Self {
            window,
            area,
            toasts,
        });
        this.setup_actions();
        this.setup_keys();
        let weak = Rc::downgrade(&this);
        this.area.accept_drops(&stack, move |_, files| {
            if let Some(this) = weak.upgrade() {
                this.open(files);
            }
        });
        this
    }

    pub fn present(&self) {
        self.window.present();
    }

    fn toast(&self, text: &str) {
        let toast = adw::Toast::new(text);
        toast.set_use_markup(false);
        self.toasts.add_toast(toast);
    }

    /// Abre archivos y carpetas mezclados.
    pub fn open(self: &Rc<Self>, files: Vec<gio::File>) {
        let this = self.clone();
        glib::spawn_future_local(async move {
            let result = gio::spawn_blocking(move || {
                let mut out = Vec::new();
                let mut notes = Vec::new();
                for file in files {
                    let name = file.basename().unwrap_or_default();
                    let name = name.to_string_lossy();
                    if !media::inspect(&file).is_ok_and(|i| i.is_dir) {
                        out.push(file);
                        continue;
                    }
                    match media::list_folder(&file) {
                        Ok(found) if found.is_empty() => {
                            notes.push(fill(
                                &gettext("“{name}” has no pictures or videos"),
                                &[("name", &name)],
                            ));
                        }
                        Ok(found) => {
                            if found.len() > FOLDER_LIMIT {
                                notes.push(fill(
                                    &gettext(
                                        "Showing {shown} of {total}. Press N and P to see the rest",
                                    ),
                                    &[
                                        ("shown", &FOLDER_LIMIT.to_string()),
                                        ("total", &found.len().to_string()),
                                    ],
                                ));
                            }
                            out.extend(found.into_iter().take(FOLDER_LIMIT));
                        }
                        Err(e) => notes.push(unreadable(&name, &e)),
                    }
                }
                (out, notes)
            })
            .await;
            if let Ok((files, notes)) = result {
                this.area.add(&files);
                notes.iter().for_each(|n| this.toast(n));
            }
        });
    }

    fn choose(self: &Rc<Self>, folder: bool) {
        let this = self.clone();
        glib::spawn_future_local(async move {
            let dialog = gtk::FileDialog::new();
            let chosen = if folder {
                dialog.set_title(&gettext("Open folder"));
                dialog
                    .select_multiple_folders_future(Some(&this.window))
                    .await
            } else {
                dialog.set_title(&gettext("Open files"));
                let media = gtk::FileFilter::new();
                media.set_name(Some(&gettext("Pictures, videos and audio")));
                for mime in ["image/*", "video/*", "audio/*"] {
                    media.add_mime_type(mime);
                }
                let all = gtk::FileFilter::new();
                all.set_name(Some(&gettext("All files")));
                all.add_pattern("*");
                let filters = gio::ListStore::from_iter([media, all]);
                dialog.set_filters(Some(&filters));
                dialog.open_multiple_future(Some(&this.window)).await
            };
            match chosen {
                Ok(list) => this.open(list.iter::<gio::File>().flatten().collect()),
                Err(e) if e.matches(gtk::DialogError::Dismissed) => {}
                Err(e) => this.toast(&fill(
                    &gettext("Could not open the file chooser: {error}"),
                    &[("error", e.message())],
                )),
            }
        });
    }

    /// Sustituye el archivo de la celda enfocada por el siguiente de su carpeta.
    fn browse(self: &Rc<Self>, forward: bool) {
        let Some(tile) = self.area.focused_tile() else {
            return;
        };
        let Some((current, folder)) = tile.file().and_then(|f| f.parent().map(|p| (f, p))) else {
            return;
        };
        let folder_name = folder.basename().unwrap_or_default();
        let folder_name = folder_name.to_string_lossy().into_owned();
        let this = self.clone();
        glib::spawn_future_local(async move {
            let listing = gio::spawn_blocking(move || media::list_folder(&folder)).await;
            let files = match listing {
                Ok(Ok(files)) if !files.is_empty() => files,
                Ok(Err(e)) => {
                    return this.toast(&unreadable(&folder_name, &e));
                }
                _ => return,
            };
            // Otra pulsación llegó antes: esta ya no parte del archivo actual.
            if !tile.file().is_some_and(|f| f.equal(&current)) {
                return;
            }
            let step = if forward { 1 } else { files.len() - 1 };
            let next = match files.iter().position(|f| f.equal(&current)) {
                Some(i) => (i + step) % files.len(),
                None => 0,
            };
            if !files[next].equal(&current) {
                tile.load(&files[next]);
                this.area.emit_by_name::<()>("changed", &[]);
            }
        });
    }

    fn setup_actions(self: &Rc<Self>) {
        let add = |name: &str, run: fn(&Rc<Self>)| {
            let action = gio::SimpleAction::new(name, None);
            let weak = Rc::downgrade(self);
            action.connect_activate(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    run(&this);
                }
            });
            self.window.add_action(&action);
        };
        add("open", |w| w.choose(false));
        add("open-folder", |w| w.choose(true));
        add("balance", |w| w.area.balance());
        add("monocle", |w| w.area.toggle_monocle());
        add("play-all", |w| w.area.toggle_all_playing());
        add("mute-all", |w| w.area.toggle_all_muted());
        add("solo", |w| w.area.solo_focused());
        add("close-all", |w| w.area.close_all());
        add("fullscreen", |w| {
            w.window.set_fullscreened(!w.window.is_fullscreen())
        });
        add("shortcuts", |w| w.show_shortcuts());
        add("about", |w| w.show_about());
    }

    fn show_about(&self) {
        let url = "https://github.com/irondead5/vetrata";
        adw::AboutDialog::builder()
            .application_name("Vetrata")
            .application_icon(crate::APP_ID)
            .developer_name("irondead5")
            .version(env!("CARGO_PKG_VERSION"))
            .website(url)
            .issue_url(format!("{url}/issues"))
            .copyright("© 2026 irondead5")
            .license_type(gtk::License::Gpl30)
            .build()
            .present(Some(&self.window));
    }

    fn show_shortcuts(&self) {
        let dialog = adw::ShortcutsDialog::new();
        for (title, items) in SHORTCUTS {
            let section = adw::ShortcutsSection::new(Some(&gettext(*title)));
            for (label, keys) in *items {
                section.add(adw::ShortcutsItem::new(&gettext(*label), keys));
            }
            dialog.add(section);
        }
        dialog.present(Some(&self.window));
    }

    fn setup_keys(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let weak = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, state| {
            let Some(this) = weak.upgrade() else {
                return glib::Propagation::Proceed;
            };
            // Con un diálogo o un menú abierto, las teclas son suyas.
            let in_popover = gtk::prelude::GtkWindowExt::focus(&this.window)
                .is_some_and(|w| w.ancestor(gtk::Popover::static_type()).is_some());
            if in_popover || this.window.visible_dialog().is_some() {
                return glib::Propagation::Proceed;
            }
            if this.on_key(key, state) {
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        self.window.add_controller(keys);
    }

    fn on_key(self: &Rc<Self>, key: gdk::Key, state: gdk::ModifierType) -> bool {
        use gdk::{Key, ModifierType as Mod};
        if state.intersects(Mod::ALT_MASK | Mod::SUPER_MASK) {
            return false;
        }
        let ctrl = state.contains(Mod::CONTROL_MASK);
        let shift = state.contains(Mod::SHIFT_MASK);
        let key = key.to_lower();
        let area = &self.area;
        let tile = area.focused_tile();

        if area.is_dragging() {
            match key {
                Key::Escape => area.cancel_drag(),
                Key::plus | Key::equal | Key::KP_Add => area.change_span(true),
                Key::minus | Key::KP_Subtract => area.change_span(false),
                _ => {
                    let digit = key.to_unicode().and_then(|c| c.to_digit(10));
                    if let Some(n @ 1..) = digit {
                        area.set_span(n as usize);
                    }
                }
            }
            return true;
        }

        let direction = match key {
            Key::Left | Key::KP_Left | Key::h => Some(Direction::Left),
            Key::Down | Key::KP_Down | Key::j => Some(Direction::Down),
            Key::Up | Key::KP_Up | Key::k => Some(Direction::Up),
            Key::Right | Key::KP_Right | Key::l => Some(Direction::Right),
            _ => None,
        };
        if let Some(direction) = direction {
            // Sin celdas, las flechas siguen moviendo el foco entre botones.
            if tile.is_none() {
                return false;
            }
            match (ctrl, shift) {
                (true, _) => area.resize_direction(direction),
                (false, true) => area.swap_direction(direction),
                (false, false) => area.focus_direction(direction),
            }
            return true;
        }

        if ctrl {
            match key {
                Key::o if shift => self.choose(true),
                Key::o => self.choose(false),
                Key::w if tile.is_some() => area.close_focused(),
                Key::w | Key::q => self.window.close(),
                _ => return false,
            }
            return true;
        }

        match key {
            Key::F11 => self.window.set_fullscreened(!self.window.is_fullscreen()),
            Key::Escape if self.window.is_fullscreen() => self.window.unfullscreen(),
            Key::Escape if area.is_monocle() => area.toggle_monocle(),
            Key::question | Key::F1 => self.show_shortcuts(),
            Key::a => area.toggle_all_muted(),
            _ => {
                let Some(tile) = tile else { return false };
                match key {
                    Key::Tab => area.focus_cycle(true),
                    Key::ISO_Left_Tab => area.focus_cycle(false),
                    Key::f => area.toggle_monocle(),
                    Key::t => area.toggle_axis(),
                    Key::b => area.balance(),
                    Key::q => area.close_focused(),
                    Key::n | Key::Page_Down => self.browse(true),
                    Key::p | Key::Page_Up => self.browse(false),
                    Key::plus | Key::equal | Key::KP_Add => tile.view().zoom_center(1.25),
                    Key::minus | Key::KP_Subtract => tile.view().zoom_center(0.8),
                    Key::_0 | Key::KP_0 => tile.view().reset(false),
                    Key::c => tile.view().toggle_cover(),
                    Key::r => tile.view().rotate_quarter(!shift),
                    Key::space if shift => area.toggle_all_playing(),
                    Key::space => tile.toggle_playing(),
                    Key::comma => tile.seek_by(-5.0),
                    Key::period => tile.seek_by(5.0),
                    Key::m if shift => area.solo_focused(),
                    Key::m => tile.toggle_muted(),
                    _ => return false,
                }
            }
        }
        true
    }
}
