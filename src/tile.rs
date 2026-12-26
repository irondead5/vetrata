//! Una celda del mosaico: el lienzo más sus controles superpuestos.

use std::cell::{Cell, RefCell};
use std::time::Duration;

use gettextrs::gettext;
use gtk::{gio, glib, pango, prelude::*, subclass::prelude::*};

use crate::{
    i18n::{fill, with_key},
    image,
    media::{self, Kind},
    video::{Event, Video},
    view::View,
};

/// Por debajo de este ancho solo caben los controles esenciales.
const COMPACT_WIDTH: i32 = 380;
const HIDE_CONTROLS_AFTER: Duration = Duration::from_millis(2200);

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Tile {
        pub file: RefCell<Option<gio::File>>,
        pub overlay: gtk::Overlay,
        pub view: View,
        pub message: gtk::Box,
        pub message_icon: gtk::Image,
        pub message_label: gtk::Label,
        pub title: gtk::Label,
        pub kind: gtk::Image,
        pub details: gtk::Label,
        pub spinner: adw::Spinner,
        pub paused: gtk::Image,
        pub volume: gtk::Scale,
        /// Controles que se ocultan en las celdas estrechas.
        pub extras: RefCell<Vec<gtk::Widget>>,
        pub compact: Cell<bool>,
        pub top: gtk::Revealer,
        pub bottom: gtk::Revealer,
        pub play: gtk::Button,
        pub mute: gtk::Button,
        pub seek: gtk::Scale,
        pub time: gtk::Label,
        pub video: RefCell<Option<Video>>,
        pub task: RefCell<Option<glib::JoinHandle<()>>>,
        pub hide: RefCell<Option<glib::SourceId>>,
        pub tick: RefCell<Option<glib::SourceId>>,
        pub pointer: Cell<(f64, f64)>,
        pub muted: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Tile {
        const NAME: &'static str = "VetrataTile";
        type Type = super::Tile;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_css_name("tile");
        }
    }

    impl ObjectImpl for Tile {
        fn signals() -> &'static [glib::subclass::Signal] {
            static SIGNALS: std::sync::OnceLock<Vec<glib::subclass::Signal>> =
                std::sync::OnceLock::new();
            SIGNALS.get_or_init(|| {
                // «state-changed»: cambió el contenido, la pausa o el silencio.
                ["close-request", "monocle-request", "state-changed"]
                    .map(|name| glib::subclass::Signal::builder(name).build())
                    .into()
            })
        }

        fn constructed(&self) {
            self.parent_constructed();
            self.obj().build();
        }

        fn dispose(&self) {
            self.obj().unload();
            if let Some(id) = self.hide.take() {
                id.remove();
            }
            self.overlay.unparent();
        }
    }

    impl WidgetImpl for Tile {
        // Mínimo cero: el tamaño lo decide el árbol, no el contenido.
        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            (0, 0, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, baseline: i32) {
            let compact = w < COMPACT_WIDTH;
            if self.compact.replace(compact) != compact {
                let tile = self.obj().clone();
                glib::idle_add_local_once(move || tile.update_extras());
            }
            // En celdas diminutas los controles se recortan en vez de desbordar.
            let min_w = self.overlay.measure(gtk::Orientation::Horizontal, -1).0;
            let w = w.max(min_w);
            let min_h = self.overlay.measure(gtk::Orientation::Vertical, w).0;
            self.overlay.allocate(w, h.max(min_h), baseline, None);
        }
    }
}

glib::wrapper! {
    pub struct Tile(ObjectSubclass<imp::Tile>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Tile {
    pub fn new(file: &gio::File) -> Self {
        let tile: Self = glib::Object::new();
        tile.load(file);
        tile
    }

    fn build(&self) {
        let imp = self.imp();
        self.set_overflow(gtk::Overflow::Hidden);

        imp.message.set_orientation(gtk::Orientation::Vertical);
        imp.message.set_spacing(8);
        imp.message.set_halign(gtk::Align::Center);
        imp.message.set_valign(gtk::Align::Center);
        imp.message.set_can_target(false);
        imp.message.set_visible(false);
        imp.message_icon.set_pixel_size(48);
        imp.message_label.set_wrap(true);
        imp.message_label.set_wrap_mode(pango::WrapMode::WordChar);
        imp.message_label.set_justify(gtk::Justification::Center);
        imp.message_label.set_max_width_chars(40);
        imp.message.append(&imp.message_icon);
        imp.message.append(&imp.message_label);

        let button = |icon: &str, tip: String, run: fn(&Self)| {
            let button = gtk::Button::from_icon_name(icon);
            button.set_tooltip_text(Some(&tip));
            self.wire(&button, run);
            button
        };
        let close = button(
            "window-close-symbolic",
            with_key(&gettext("Close tile"), "q"),
            |t| t.emit_by_name("close-request", &[]),
        );
        let expand = button(
            "view-fullscreen-symbolic",
            with_key(&gettext("Show only the focused tile"), "f"),
            |t| t.emit_by_name("monocle-request", &[]),
        );
        imp.title.set_ellipsize(pango::EllipsizeMode::Middle);
        imp.title.set_xalign(0.0);
        imp.title.add_css_class("tile-title");
        imp.details.set_ellipsize(pango::EllipsizeMode::End);
        imp.details.set_xalign(0.0);
        imp.details.add_css_class("tile-details");
        let names = gtk::Box::new(gtk::Orientation::Vertical, 0);
        names.set_hexpand(true);
        names.set_valign(gtk::Align::Center);
        names.append(&imp.title);
        names.append(&imp.details);
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        top.add_css_class("tile-top");
        top.append(&imp.kind);
        top.append(&names);
        top.append(&expand);
        top.append(&close);

        self.wire(&imp.play, Self::toggle_playing);
        self.wire(&imp.mute, Self::toggle_muted);
        let tip = with_key(&gettext("Play / pause"), "space");
        imp.play.set_tooltip_text(Some(&tip));
        let tip = with_key(&gettext("Mute / unmute"), "m");
        imp.mute.set_tooltip_text(Some(&tip));
        let back = button(
            "media-seek-backward-symbolic",
            with_key(&gettext("Back 5 s"), "comma"),
            |t| t.seek_by(-5.0),
        );
        let forward = button(
            "media-seek-forward-symbolic",
            with_key(&gettext("Forward 5 s"), "period"),
            |t| t.seek_by(5.0),
        );
        imp.seek.set_hexpand(true);
        imp.seek.set_range(0.0, 1.0);
        imp.seek.connect_change_value(glib::clone!(
            #[weak(rename_to = tile)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, _, value| {
                if let Some(video) = &*tile.imp().video.borrow() {
                    video.seek(value);
                }
                glib::Propagation::Proceed
            }
        ));
        imp.volume.set_range(0.0, 1.0);
        imp.volume.set_value(1.0);
        imp.volume.set_size_request(90, -1);
        imp.volume.set_tooltip_text(Some(&gettext("Volume")));
        imp.volume.connect_change_value(glib::clone!(
            #[weak(rename_to = tile)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, _, value| {
                // Mover el volumen de un video silenciado le devuelve el sonido.
                tile.imp().muted.set(value <= 0.0);
                if let Some(video) = &*tile.imp().video.borrow() {
                    video.set_volume(value.clamp(0.0, 1.0));
                }
                tile.state_changed();
                glib::Propagation::Proceed
            }
        ));
        imp.time.add_css_class("numeric");
        imp.time.set_hexpand(true);
        imp.time.set_xalign(0.0);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        row.append(&back);
        row.append(&imp.play);
        row.append(&forward);
        row.append(&imp.time);
        row.append(&imp.mute);
        row.append(&imp.volume);
        let controls = gtk::Box::new(gtk::Orientation::Vertical, 0);
        controls.add_css_class("tile-bottom");
        controls.append(&imp.seek);
        controls.append(&row);

        for (revealer, child, align) in [
            (&imp.top, &top, gtk::Align::Start),
            (&imp.bottom, &controls, gtk::Align::End),
        ] {
            revealer.set_transition_type(gtk::RevealerTransitionType::Crossfade);
            revealer.set_valign(align);
            revealer.set_child(Some(child));
            revealer.set_can_target(false);
        }
        // El teclado lo gestiona la ventana; ningún control debe robarle el foco.
        for button in [&close, &expand, &back, &forward, &imp.play, &imp.mute] {
            button.add_css_class("flat");
            button.add_css_class("circular");
            button.set_focusable(false);
        }
        for scale in [&imp.seek, &imp.volume] {
            scale.set_focusable(false);
        }
        imp.extras.replace(vec![
            back.upcast(),
            forward.upcast(),
            imp.volume.clone().upcast(),
            imp.kind.clone().upcast(),
        ]);

        imp.paused
            .set_icon_name(Some("media-playback-start-symbolic"));
        imp.paused.set_pixel_size(28);
        imp.paused.add_css_class("tile-paused");
        imp.spinner.set_size_request(32, 32);
        for widget in [
            imp.paused.upcast_ref::<gtk::Widget>(),
            imp.spinner.upcast_ref(),
        ] {
            widget.set_halign(gtk::Align::Center);
            widget.set_valign(gtk::Align::Center);
            widget.set_can_target(false);
            widget.set_visible(false);
        }

        imp.overlay.set_child(Some(&imp.view));
        imp.overlay.add_overlay(&imp.message);
        imp.overlay.add_overlay(&imp.spinner);
        imp.overlay.add_overlay(&imp.paused);
        imp.overlay.add_overlay(&imp.top);
        imp.overlay.add_overlay(&imp.bottom);
        imp.overlay.set_parent(self);

        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = tile)]
            self,
            move |_, x, y| {
                // GTK repite el evento al redibujar aunque el puntero no se mueva.
                if tile.imp().pointer.replace((x, y)) != (x, y) {
                    tile.show_controls();
                }
            }
        ));
        motion.connect_leave(glib::clone!(
            #[weak(rename_to = tile)]
            self,
            move |_| tile.reveal(false)
        ));
        self.add_controller(motion);
    }

    fn wire(&self, button: &gtk::Button, run: fn(&Self)) {
        button.connect_clicked(glib::clone!(
            #[weak(rename_to = tile)]
            self,
            move |_| run(&tile)
        ));
    }

    fn update_extras(&self) {
        let visible = !self.imp().compact.get();
        for widget in &*self.imp().extras.borrow() {
            widget.set_visible(visible);
        }
    }

    /// Ponerse al día tras cambiar el contenido, la pausa o el silencio.
    fn state_changed(&self) {
        self.update_buttons();
        self.emit_by_name::<()>("state-changed", &[]);
    }

    /// Tipo y medidas del archivo, bajo el nombre.
    fn update_details(&self) {
        let imp = self.imp();
        let name = self.name();
        let format = name
            .rsplit_once('.')
            .map(|(_, e)| e.to_uppercase())
            .unwrap_or_default();
        let size = imp.view.content_size().map(|(w, h)| format!("{w} × {h}"));
        let parts: Vec<String> = [Some(format), size]
            .into_iter()
            .flatten()
            .filter(|p| !p.is_empty())
            .collect();
        imp.details.set_label(&parts.join("  ·  "));
        imp.details.set_visible(!parts.is_empty());
    }

    fn reveal(&self, visible: bool) {
        let imp = self.imp();
        for (revealer, wanted) in [
            (&imp.top, visible),
            (&imp.bottom, visible && imp.video.borrow().is_some()),
        ] {
            revealer.set_reveal_child(wanted);
            revealer.set_can_target(wanted);
        }
    }

    fn show_controls(&self) {
        self.update_details();
        self.reveal(true);
        let id = glib::timeout_add_local_once(
            HIDE_CONTROLS_AFTER,
            glib::clone!(
                #[weak(rename_to = tile)]
                self,
                move || {
                    tile.imp().hide.take();
                    tile.reveal(false);
                }
            ),
        );
        if let Some(old) = self.imp().hide.replace(Some(id)) {
            old.remove();
        }
    }

    fn unload(&self) {
        let imp = self.imp();
        if let Some(task) = imp.task.take() {
            task.abort();
        }
        if let Some(tick) = imp.tick.take() {
            tick.remove();
        }
        imp.view.set_paintable(None);
        imp.video.take();
        imp.spinner.set_visible(false);
        imp.paused.set_visible(false);
    }

    fn show_message(&self, icon: &str, text: &str) {
        let imp = self.imp();
        imp.message_icon.set_icon_name(Some(icon));
        imp.message_label.set_label(text);
        imp.message.set_visible(true);
        imp.spinner.set_visible(false);
    }

    fn fail(&self, reason: &str) {
        self.unload();
        self.reveal(false);
        self.show_message(
            "dialog-warning-symbolic",
            &format!(
                "{}
{reason}",
                fill(
                    &gettext("Could not open “{name}”"),
                    &[("name", &self.name())]
                )
            ),
        );
    }

    pub fn file(&self) -> Option<gio::File> {
        self.imp().file.borrow().clone()
    }

    pub fn name(&self) -> String {
        self.file()
            .and_then(|f| f.basename())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    }

    pub fn load(&self, file: &gio::File) {
        let imp = self.imp();
        self.unload();
        self.reveal(false);
        imp.file.replace(Some(file.clone()));
        imp.title.set_label(&self.name());
        imp.message.set_visible(false);
        imp.view.reset(true);
        imp.spinner.set_visible(true);
        imp.kind.set_icon_name(Some("image-x-generic-symbolic"));

        let file = file.clone();
        let task = glib::spawn_future_local(glib::clone!(
            #[weak(rename_to = tile)]
            self,
            async move {
                let probe = file.clone();
                let info = match gio::spawn_blocking(move || media::inspect(&probe)).await {
                    Ok(Ok(info)) => info,
                    Ok(Err(e)) => return tile.fail(e.message()),
                    Err(_) => return tile.fail(&internal_error()),
                };
                if matches!(info.kind, Kind::Video | Kind::Audio) {
                    return tile.start_video(&file);
                }
                let view = tile.imp().view.clone();
                let spinner = tile.imp().spinner.clone();
                let result = image::load(&file, &info.content_type, move |texture| {
                    view.set_paintable(Some(texture.upcast_ref()));
                    spinner.set_visible(false);
                })
                .await;
                match result {
                    Err(_) if info.kind == Kind::Unknown => tile.start_video(&file),
                    Err(e) => tile.fail(&e),
                    Ok(()) => {}
                }
            }
        ));
        imp.task.replace(Some(task));
    }

    fn start_video(&self, file: &gio::File) {
        let on_event = glib::clone!(
            #[weak(rename_to = tile)]
            self,
            move |event| match event {
                Event::Streams { has_video: true } => {
                    tile.imp().message.set_visible(false);
                    tile.imp().spinner.set_visible(false);
                }
                Event::Streams { has_video: false } =>
                    tile.show_message("audio-x-generic-symbolic", &tile.name()),
                Event::Error(reason) => {
                    // Fuera del aviso del bus, que pertenece al video que se va a soltar.
                    glib::idle_add_local_once(move || tile.fail(&reason));
                }
            }
        );
        let video = match Video::new(file, on_event) {
            Ok(video) => video,
            Err(e) => return self.fail(&e),
        };
        let imp = self.imp();
        imp.view.set_paintable(Some(video.paintable()));
        video.set_volume(imp.volume.value());
        imp.video.replace(Some(video));
        imp.seek.set_value(0.0);
        imp.kind.set_icon_name(Some("video-x-generic-symbolic"));
        self.state_changed();
        let tick = glib::timeout_add_local(
            Duration::from_millis(250),
            glib::clone!(
                #[weak(rename_to = tile)]
                self,
                #[upgrade_or]
                glib::ControlFlow::Break,
                move || {
                    tile.update_progress();
                    glib::ControlFlow::Continue
                }
            ),
        );
        imp.tick.replace(Some(tick));
    }

    fn update_progress(&self) {
        let imp = self.imp();
        if !imp.bottom.reveals_child() {
            return;
        }
        let progress = imp.video.borrow().as_ref().and_then(Video::progress);
        if let Some((position, duration)) = progress {
            imp.seek.set_range(0.0, duration.max(0.1));
            imp.seek.set_value(position);
            imp.time
                .set_label(&format!("{} / {}", clock(position), clock(duration)));
        }
    }

    fn update_buttons(&self) {
        let imp = self.imp();
        let video = imp.video.borrow();
        let Some(video) = &*video else { return };
        let muted = imp.muted.get();
        video.set_muted(muted);
        imp.paused
            .set_visible(!video.is_playing() && !imp.message.is_visible());
        imp.play.set_icon_name(if video.is_playing() {
            "media-playback-pause-symbolic"
        } else {
            "media-playback-start-symbolic"
        });
        imp.mute.set_icon_name(if muted {
            "audio-volume-muted-symbolic"
        } else {
            "audio-volume-high-symbolic"
        });
    }

    pub fn view(&self) -> &View {
        &self.imp().view
    }

    /// `None` si la celda no tiene sonido.
    pub fn is_muted(&self) -> Option<bool> {
        let imp = self.imp();
        imp.video.borrow().is_some().then(|| imp.muted.get())
    }

    pub fn set_muted(&self, muted: bool) {
        self.imp().muted.set(muted);
        self.state_changed();
    }

    pub fn toggle_muted(&self) {
        self.set_muted(!self.imp().muted.get());
    }

    /// `None` si la celda no es un video.
    pub fn is_playing(&self) -> Option<bool> {
        self.imp().video.borrow().as_ref().map(Video::is_playing)
    }

    pub fn set_playing(&self, playing: bool) {
        if let Some(video) = &*self.imp().video.borrow() {
            video.set_playing(playing);
        }
        self.state_changed();
    }

    pub fn toggle_playing(&self) {
        if let Some(playing) = self.is_playing() {
            self.set_playing(!playing);
        }
    }

    pub fn seek_by(&self, seconds: f64) {
        if let Some(video) = &*self.imp().video.borrow() {
            video.seek_by(seconds);
        }
        self.show_controls();
    }
}

// Aparte: xgettext no lee dentro de `glib::clone!`.
fn internal_error() -> String {
    gettext("Internal error")
}

fn clock(seconds: f64) -> String {
    let s = seconds as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
