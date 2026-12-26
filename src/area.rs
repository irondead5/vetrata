//! Contenedor que coloca las celdas según el árbol BSP y gestiona el foco y el ratón.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;

use adw::prelude::*;
use gettextrs::{gettext, ngettext};
use gtk::{gdk, gio, glib, graphene, gsk, subclass::prelude::*};

use crate::bsp::{Axis, Direction, Handle, Rect, TileId, Tree};
use crate::i18n::fill;
use crate::tile::Tile;

const GAP: f64 = 8.0;
const ANIMATION_MS: u32 = 220;
/// Margen a cada lado del centro de una separación en el que se puede agarrar.
const GRAB: f64 = 5.0;
const RESIZE_STEP: f64 = 0.04;
/// Franja junto al borde del mosaico que coloca la celda en toda la fila o columna.
const BORDER: f64 = 28.0;
/// Parte de cada lado de una celda que coloca al lado; el centro intercambia.
const SIDE: f64 = 0.28;

/// Lo que pasará al soltar la celda que se arrastra.
pub struct Plan {
    tree: Tree,
    /// Dónde quedará.
    rect: Rect,
    /// Cuántas filas o columnas abarca; 0 si no procede.
    span: usize,
}

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct Area {
        pub tree: RefCell<Tree>,
        pub tiles: RefCell<HashMap<TileId, Tile>>,
        pub next_id: Cell<TileId>,
        pub focused: Cell<Option<TileId>>,
        pub monocle: Cell<bool>,
        /// Dónde está cada celda en pantalla, y desde dónde parte la animación.
        pub shown: RefCell<HashMap<TileId, Rect>>,
        pub from: RefCell<HashMap<TileId, Rect>>,
        pub progress: Cell<f64>,
        pub animation: RefCell<Option<adw::TimedAnimation>>,
        pub resizing: RefCell<Option<Handle>>,
        pub moving: Cell<Option<TileId>>,
        pub plan: RefCell<Option<Plan>>,
        /// Filas o columnas que debe abarcar la celda arrastrada.
        pub span: Cell<usize>,
        pub drag_at: Cell<(f64, f64)>,
        pub preview: gtk::Label,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Area {
        const NAME: &'static str = "VetrataArea";
        type Type = super::Area;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for Area {
        fn signals() -> &'static [glib::subclass::Signal] {
            static SIGNALS: std::sync::OnceLock<Vec<glib::subclass::Signal>> =
                std::sync::OnceLock::new();
            // Cambió el foco, el contenido o la cantidad de celdas.
            SIGNALS.get_or_init(|| vec![glib::subclass::Signal::builder("changed").build()])
        }

        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            obj.set_hexpand(true);
            obj.set_vexpand(true);
            obj.set_overflow(gtk::Overflow::Hidden);
            self.preview.add_css_class("drop-preview");
            self.preview.set_can_target(false);
            self.preview.set_justify(gtk::Justification::Center);
            self.preview.set_visible(false);
            self.preview.set_ellipsize(gtk::pango::EllipsizeMode::End);
            self.preview.set_parent(&*obj);
            self.progress.set(1.0);
            obj.setup_controllers();
        }

        fn dispose(&self) {
            self.animation.take();
            self.preview.unparent();
            for (_, tile) in self.tiles.take() {
                tile.unparent();
            }
        }
    }

    impl WidgetImpl for Area {
        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            (0, 0, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, _: i32) {
            let tiles = self.tiles.borrow();
            let monocle = self.monocle.get().then(|| self.focused.get()).flatten();
            for (id, r) in self.tree.borrow().layout(self.obj().bounds(), GAP) {
                let Some(tile) = tiles.get(&id) else { continue };
                // GTK 4.24 avisa si se coloca un widget sin haberlo medido.
                tile.measure(gtk::Orientation::Horizontal, -1);
                tile.measure(gtk::Orientation::Vertical, -1);
                if let Some(only) = monocle {
                    tile.set_child_visible(id == only);
                    tile.allocate(w, h, -1, None);
                    continue;
                }
                tile.set_child_visible(true);
                let t = self.progress.get();
                let r = if t < 1.0 {
                    // Las celdas nuevas crecen desde el centro de su sitio.
                    let from = self.from.borrow().get(&id).copied();
                    from.unwrap_or_else(|| r.shrunk(0.85)).towards(&r, t)
                } else {
                    r
                };
                self.shown.borrow_mut().insert(id, r);
                let (x, y) = (r.x.round(), r.y.round());
                let transform =
                    gsk::Transform::new().translate(&graphene::Point::new(x as f32, y as f32));
                let width = ((r.x + r.w).round() - x).max(0.0) as i32;
                let height = ((r.y + r.h).round() - y).max(0.0) as i32;
                tile.allocate(width, height, -1, Some(transform));
            }
            if let Some(plan) = &*self.plan.borrow() {
                let r = plan.rect;
                let min_w = self.preview.measure(gtk::Orientation::Horizontal, -1).0;
                let min_h = self.preview.measure(gtk::Orientation::Vertical, -1).0;
                let at = graphene::Point::new(r.x as f32, r.y as f32);
                self.preview.allocate(
                    (r.w as i32).max(min_w),
                    (r.h as i32).max(min_h),
                    -1,
                    Some(gsk::Transform::new().translate(&at)),
                );
            }
        }
    }
}

glib::wrapper! {
    pub struct Area(ObjectSubclass<imp::Area>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for Area {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl Area {
    fn setup_controllers(&self) {
        // Enfocar al hacer clic, sin quitarle el evento a los controles.
        let click = gtk::GestureClick::new();
        click.set_button(0);
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        click.connect_pressed(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |_, _, x, y| {
                if area.handle_at(x, y).is_none() {
                    area.focus_at(x, y);
                }
            }
        ));
        self.add_controller(click);

        let double = gtk::GestureClick::new();
        double.connect_pressed(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |_, presses, _, _| {
                if presses == 2 {
                    area.toggle_monocle();
                }
            }
        ));
        self.add_controller(double);

        // Arrastrar una separación cambia el reparto.
        let resize = gtk::GestureDrag::new();
        resize.set_propagation_phase(gtk::PropagationPhase::Capture);
        resize.connect_drag_begin(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |gesture, x, y| {
                let handle = area.handle_at(x, y);
                gesture.set_state(if handle.is_some() {
                    gtk::EventSequenceState::Claimed
                } else {
                    gtk::EventSequenceState::Denied
                });
                area.imp().resizing.replace(handle);
            }
        ));
        resize.connect_drag_update(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |gesture, dx, dy| {
                let Some((sx, sy)) = gesture.start_point() else {
                    return;
                };
                if let Some(handle) = &*area.imp().resizing.borrow() {
                    let a = handle.area;
                    let ratio = match handle.axis {
                        Axis::Horizontal => (sx + dx - a.x - GAP / 2.0) / (a.w - GAP),
                        Axis::Vertical => (sy + dy - a.y - GAP / 2.0) / (a.h - GAP),
                    };
                    if ratio.is_finite() {
                        area.imp().tree.borrow_mut().set_ratio(&handle.path, ratio);
                        area.queue_allocate();
                    }
                }
            }
        ));
        resize.connect_drag_end(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |_, _, _| {
                area.imp().resizing.take();
            }
        ));
        self.add_controller(resize);

        // Arrastrar una celda la recoloca; ver `plan_at`.
        let drag = gtk::GestureDrag::new();
        drag.connect_drag_begin(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |_, x, y| {
                let tile = (!area.imp().monocle.get()).then(|| area.tile_at(x, y));
                area.imp().moving.set(tile.flatten());
                area.imp().span.set(1);
            }
        ));
        drag.connect_drag_update(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |gesture, dx, dy| {
                let (Some(moving), Some((x, y))) = (area.imp().moving.get(), gesture.start_point())
                else {
                    return;
                };
                if dx.hypot(dy) < 16.0 && !area.is_dragging() {
                    return;
                }
                gesture.set_state(gtk::EventSequenceState::Claimed);
                area.set_cursor_from_name(Some("grabbing"));
                if !area.is_dragging() {
                    // La vista previa debe quedar por encima de todas las celdas.
                    let preview = &area.imp().preview;
                    preview.insert_before(&area, gtk::Widget::NONE);
                    if let Some(tile) = area.imp().tiles.borrow().get(&moving) {
                        tile.add_css_class("moving");
                    }
                }
                area.imp().drag_at.set((x + dx, y + dy));
                area.update_plan();
            }
        ));
        drag.connect_drag_end(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |_, _, _| {
                let plan = area.imp().plan.take();
                area.cancel_drag();
                if let Some(plan) = plan {
                    area.imp().tree.replace(plan.tree);
                    area.rearrange();
                }
            }
        ));
        drag.connect_cancel(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |_, _| area.cancel_drag()
        ));
        self.add_controller(drag);

        // Durante el arrastre, la rueda cambia cuántas filas o columnas abarca.
        let wheel = gtk::EventControllerScroll::new(
            gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE,
        );
        wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
        wheel.connect_scroll(glib::clone!(
            #[weak(rename_to = area)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, _, dy| {
                if !area.is_dragging() {
                    return glib::Propagation::Proceed;
                }
                if dy != 0.0 {
                    area.change_span(dy < 0.0);
                }
                glib::Propagation::Stop
            }
        ));
        self.add_controller(wheel);

        let motion = gtk::EventControllerMotion::new();
        motion.connect_motion(glib::clone!(
            #[weak(rename_to = area)]
            self,
            move |_, x, y| {
                if area.is_dragging() {
                    return;
                }
                let cursor = area.handle_at(x, y).map(|h| match h.axis {
                    Axis::Horizontal => "col-resize",
                    Axis::Vertical => "row-resize",
                });
                area.set_cursor_from_name(cursor);
            }
        ));
        self.add_controller(motion);
    }

    fn bounds(&self) -> Rect {
        let (w, h) = (self.width() as f64, self.height() as f64);
        if w > 0.0 && h > 0.0 {
            Rect::new(0.0, 0.0, w, h)
        } else {
            // Aún sin tamaño: una proporción de pantalla corriente.
            Rect::new(0.0, 0.0, 1600.0, 900.0)
        }
    }

    fn handle_at(&self, x: f64, y: f64) -> Option<Handle> {
        if self.imp().monocle.get() {
            return None;
        }
        let handles = self.imp().tree.borrow().handles(self.bounds(), GAP);
        handles.into_iter().find(|h| {
            let across = match h.axis {
                Axis::Horizontal => x,
                Axis::Vertical => y,
            };
            h.area.contains(x, y) && (across - h.pos).abs() <= GRAB
        })
    }

    fn tile_at(&self, x: f64, y: f64) -> Option<TileId> {
        let imp = self.imp();
        if imp.monocle.get() {
            return imp.focused.get();
        }
        let rects = imp.tree.borrow().layout(self.bounds(), GAP);
        rects
            .into_iter()
            .find(|(_, r)| r.contains(x, y))
            .map(|(id, _)| id)
    }

    /// Hay una celda en movimiento, con el ratón ya lejos de donde se agarró.
    pub fn is_dragging(&self) -> bool {
        let imp = self.imp();
        imp.moving
            .get()
            .and_then(|id| imp.tiles.borrow().get(&id).cloned())
            .is_some_and(|tile| tile.has_css_class("moving"))
    }

    pub fn cancel_drag(&self) {
        let imp = self.imp();
        if let Some(id) = imp.moving.take() {
            if let Some(tile) = imp.tiles.borrow().get(&id) {
                tile.remove_css_class("moving");
            }
            self.set_cursor_from_name(None);
        }
        imp.plan.take();
        imp.preview.set_visible(false);
    }

    /// Fija cuántas filas o columnas abarcará la celda que se arrastra.
    pub fn set_span(&self, span: usize) {
        self.imp().span.set(span.max(1));
        self.update_plan();
    }

    pub fn change_span(&self, more: bool) {
        // Se parte de lo que se ve, no de una cantidad mayor que no cupo.
        let shown = self.imp().plan.borrow().as_ref().map_or(0, |p| p.span);
        let span = if shown > 0 {
            shown
        } else {
            self.imp().span.get()
        };
        self.set_span(if more { span + 1 } else { span - 1 });
    }

    fn update_plan(&self) {
        let imp = self.imp();
        let (x, y) = imp.drag_at.get();
        let plan = imp.moving.get().and_then(|id| self.plan_at(id, x, y));
        if let Some((_, text)) = &plan {
            imp.preview.set_label(text);
        }
        imp.preview.set_visible(plan.is_some());
        imp.plan.replace(plan.map(|(plan, _)| plan));
        self.queue_allocate();
    }

    /// Qué ocurre al soltar `id` en un punto: el borde del mosaico le da una fila o
    /// columna entera, el lado de una celda la pone junto a ella y el centro las
    /// intercambia.
    fn plan_at(&self, id: TileId, x: f64, y: f64) -> Option<(Plan, String)> {
        let bounds = self.bounds();
        let tree = self.imp().tree.borrow();
        let finish = |tree: Tree, span: usize, text: String| {
            let layout = tree.layout(bounds, GAP);
            let rect = layout.into_iter().find(|(i, _)| *i == id)?.1;
            Some((Plan { tree, rect, span }, text))
        };
        let nearest = |r: Rect, unit_x: f64, unit_y: f64| {
            [
                (Direction::Left, (x - r.x) / unit_x),
                (Direction::Right, (r.x + r.w - x) / unit_x),
                (Direction::Up, (y - r.y) / unit_y),
                (Direction::Down, (r.y + r.h - y) / unit_y),
            ]
            .into_iter()
            .min_by(|a, b| a.1.total_cmp(&b.1))
        };

        let (side, distance) = nearest(bounds, 1.0, 1.0)?;
        if distance < BORDER {
            let text = match side {
                Direction::Up | Direction::Down => gettext("Full row"),
                Direction::Left | Direction::Right => gettext("Full column"),
            };
            return finish(tree.place_at_border(id, side, bounds)?, 0, text);
        }

        let rects = tree.layout(bounds, GAP);
        let (target, rect) = rects.into_iter().find(|(_, r)| r.contains(x, y))?;
        if target == id {
            return None;
        }
        let (side, distance) = nearest(rect, rect.w, rect.h)?;
        if distance >= SIDE {
            let mut swapped = tree.clone();
            swapped.swap(id, target);
            return finish(swapped, 0, gettext("Swap"));
        }
        let placed = tree.place(id, target, side, Some(self.imp().span.get()), bounds)?;
        let n = placed.span;
        let count = n as u32;
        let label = match side {
            Direction::Up | Direction::Down => ngettext("{n} column", "{n} columns", count),
            Direction::Left | Direction::Right => ngettext("{n} row", "{n} rows", count),
        };
        let mut text = fill(&label, &[("n", &n.to_string())]);
        if placed.available > 1 {
            let hint = gettext("Wheel or 1–9: up to {n}");
            text.push('\n');
            text.push_str(&fill(&hint, &[("n", &placed.available.to_string())]));
        }
        finish(placed.tree, n, text)
    }

    /// Actualiza el realce del foco y avisa a la ventana.
    fn refresh(&self) {
        let imp = self.imp();
        for (id, tile) in &*imp.tiles.borrow() {
            if Some(*id) == imp.focused.get() {
                tile.add_css_class("focused");
            } else {
                tile.remove_css_class("focused");
            }
        }
        self.queue_allocate();
        self.emit_by_name::<()>("changed", &[]);
    }

    /// Como `refresh`, llevando además cada celda a su nuevo sitio con una animación.
    fn rearrange(&self) {
        let imp = self.imp();
        if !imp.monocle.get() {
            let mut shown = imp.shown.borrow_mut();
            shown.retain(|id, _| imp.tiles.borrow().contains_key(id));
            imp.from.replace(shown.clone());
            drop(shown);
            let target = adw::CallbackAnimationTarget::new(glib::clone!(
                #[weak(rename_to = area)]
                self,
                move |value| {
                    area.imp().progress.set(value);
                    area.queue_allocate();
                }
            ));
            let animation = adw::TimedAnimation::new(self, 0.0, 1.0, ANIMATION_MS, target);
            animation.set_easing(adw::Easing::EaseOutCubic);
            // La anterior se descarta sin saltar a su final.
            if let Some(old) = imp.animation.replace(Some(animation.clone())) {
                old.pause();
            }
            imp.progress.set(0.0);
            animation.play();
        }
        self.refresh();
    }

    fn set_focused(&self, id: TileId) {
        if self.imp().focused.replace(Some(id)) != Some(id) {
            self.refresh();
        }
    }

    pub fn focus_at(&self, x: f64, y: f64) {
        if let Some(id) = self.tile_at(x, y) {
            self.set_focused(id);
        }
    }

    /// Añade archivos. Uno solo divide la celda enfocada, como bspwm; varios a la
    /// vez dividen siempre la mayor, para que ninguna quede diminuta.
    pub fn add(&self, files: &[gio::File]) {
        let imp = self.imp();
        let bounds = self.bounds();
        let mut first = None;
        for file in files {
            let id = imp.next_id.get();
            imp.next_id.set(id + 1);
            first.get_or_insert(id);

            let tile = Tile::new(file);
            tile.connect_closure(
                "close-request",
                false,
                glib::closure_local!(
                    #[weak(rename_to = area)]
                    self,
                    move |_: Tile| area.close(id)
                ),
            );
            tile.connect_closure(
                "monocle-request",
                false,
                glib::closure_local!(
                    #[weak(rename_to = area)]
                    self,
                    move |_: Tile| {
                        area.set_focused(id);
                        area.toggle_monocle();
                    }
                ),
            );
            tile.connect_closure(
                "state-changed",
                false,
                glib::closure_local!(
                    #[weak(rename_to = area)]
                    self,
                    move |_: Tile| area.emit_by_name::<()>("changed", &[])
                ),
            );
            tile.set_parent(self);
            let mut tree = imp.tree.borrow_mut();
            let target = if files.len() == 1 {
                imp.focused.get()
            } else {
                tree.biggest(bounds, GAP)
            };
            tree.insert(id, target, bounds, GAP);
            imp.tiles.borrow_mut().insert(id, tile);
        }
        if first.is_some() {
            imp.focused.set(first);
            self.cancel_drag();
            self.rearrange();
        }
    }

    fn close(&self, id: TileId) {
        let imp = self.imp();
        self.cancel_drag();
        let heir = imp.tree.borrow_mut().remove(id);
        let tile = imp.tiles.borrow_mut().remove(&id);
        if let Some(tile) = tile {
            tile.unparent();
        }
        if imp.focused.get() == Some(id) {
            imp.focused.set(heir);
        }
        if imp.tiles.borrow().is_empty() {
            imp.monocle.set(false);
        }
        self.rearrange();
    }

    pub fn close_focused(&self) {
        if let Some(id) = self.imp().focused.get() {
            self.close(id);
        }
    }

    pub fn close_all(&self) {
        let ids = self.imp().tree.borrow().ids();
        ids.into_iter().for_each(|id| self.close(id));
    }

    pub fn focused_tile(&self) -> Option<Tile> {
        let id = self.imp().focused.get()?;
        self.imp().tiles.borrow().get(&id).cloned()
    }

    pub fn len(&self) -> usize {
        self.imp().tiles.borrow().len()
    }

    /// Posición (desde 1) de la celda enfocada dentro del árbol.
    pub fn position(&self) -> usize {
        let focused = self.imp().focused.get();
        let ids = self.imp().tree.borrow().ids();
        ids.iter()
            .position(|id| Some(*id) == focused)
            .map_or(0, |i| i + 1)
    }

    fn neighbor(&self, dir: Direction) -> Option<(TileId, TileId)> {
        let id = self.imp().focused.get()?;
        let other = self.imp().tree.borrow().neighbor(id, dir, self.bounds())?;
        Some((id, other))
    }

    pub fn focus_direction(&self, dir: Direction) {
        // En monóculo las flechas recorren todas las celdas.
        if self.imp().monocle.get() {
            return self.focus_cycle(matches!(dir, Direction::Right | Direction::Down));
        }
        if let Some((_, other)) = self.neighbor(dir) {
            self.set_focused(other);
        }
    }

    pub fn focus_cycle(&self, forward: bool) {
        let ids = self.imp().tree.borrow().ids();
        let position = self.position();
        if position == 0 {
            return;
        }
        let step = if forward { 1 } else { ids.len() - 1 };
        self.set_focused(ids[(position - 1 + step) % ids.len()]);
    }

    pub fn swap_direction(&self, dir: Direction) {
        if self.imp().monocle.get() {
            return;
        }
        if let Some((id, other)) = self.neighbor(dir) {
            self.edit_tree(|tree, _| tree.swap(id, other));
        }
    }

    pub fn resize_direction(&self, dir: Direction) {
        self.edit_tree(|tree, id| tree.resize(id, dir, RESIZE_STEP));
    }

    pub fn toggle_axis(&self) {
        self.edit_tree(|tree, id| tree.toggle_axis(id));
    }

    pub fn balance(&self) {
        self.edit_tree(|tree, _| tree.balance());
    }

    fn edit_tree(&self, edit: impl FnOnce(&mut Tree, TileId)) {
        if let Some(id) = self.imp().focused.get() {
            self.cancel_drag();
            edit(&mut self.imp().tree.borrow_mut(), id);
            self.rearrange();
        }
    }

    pub fn is_monocle(&self) -> bool {
        self.imp().monocle.get()
    }

    pub fn toggle_monocle(&self) {
        self.cancel_drag();
        let monocle = &self.imp().monocle;
        monocle.set(!monocle.get() && self.len() > 0);
        self.refresh();
    }

    /// Silencia todo si algo suena; si no, devuelve el sonido a todos.
    pub fn toggle_all_muted(&self) {
        let muted = self.any_audible();
        self.each_tile(|_, tile| tile.set_muted(muted));
    }

    /// Deja sonando solo la celda enfocada.
    pub fn solo_focused(&self) {
        let focused = self.imp().focused.get();
        self.each_tile(|id, tile| tile.set_muted(Some(id) != focused));
    }

    pub fn any_audible(&self) -> bool {
        let tiles = self.imp().tiles.borrow();
        tiles.values().any(|t| t.is_muted() == Some(false))
    }

    pub fn any_playing(&self) -> bool {
        let tiles = self.imp().tiles.borrow();
        tiles.values().any(|t| t.is_playing() == Some(true))
    }

    pub fn has_videos(&self) -> bool {
        let tiles = self.imp().tiles.borrow();
        tiles.values().any(|t| t.is_playing().is_some())
    }

    fn each_tile(&self, run: impl Fn(TileId, &Tile)) {
        // Copia: cada cambio avisa a la ventana, que vuelve a consultar las celdas.
        let tiles = self.imp().tiles.borrow().clone();
        tiles.iter().for_each(|(id, tile)| run(*id, tile));
    }

    /// Pausa todos los videos si alguno se reproduce; si no, los reanuda.
    pub fn toggle_all_playing(&self) {
        let playing = !self.any_playing();
        self.each_tile(|_, tile| tile.set_playing(playing));
    }

    pub fn connect_changed(&self, f: impl Fn(&Self) + 'static) {
        self.connect_closure(
            "changed",
            false,
            glib::closure_local!(move |area: Area| f(&area)),
        );
    }

    /// Recibe archivos soltados en `host`, que debe ocupar el mismo sitio que el mosaico.
    pub fn accept_drops(
        &self,
        host: &impl IsA<gtk::Widget>,
        on_drop: impl Fn(&Self, Vec<gio::File>) + 'static,
    ) {
        let target = gtk::DropTarget::new(gdk::FileList::static_type(), gdk::DragAction::COPY);
        target.connect_drop(glib::clone!(
            #[weak(rename_to = area)]
            self,
            #[upgrade_or]
            false,
            move |_, value, x, y| {
                let Ok(list) = value.get::<gdk::FileList>() else {
                    return false;
                };
                // Soltar sobre una celda divide esa celda.
                let (x, y) = (x - area.margin_start() as f64, y - area.margin_top() as f64);
                area.focus_at(x, y);
                on_drop(&area, list.files());
                true
            }
        ));
        host.add_controller(target);
    }
}
