//! Lienzo que dibuja una imagen o video con ajuste, zoom, desplazamiento y giro.

use std::cell::{Cell, RefCell};

use gtk::{gdk, glib, graphene, gsk, prelude::*, subclass::prelude::*};

const MAX_ZOOM: f64 = 40.0;
const BACKDROP_BLUR: f64 = 36.0;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct View {
        pub paintable: RefCell<Option<(gdk::Paintable, [glib::SignalHandlerId; 2])>>,
        /// 1.0 = ajustado a la celda.
        pub zoom: Cell<f64>,
        pub offset: Cell<(f64, f64)>,
        pub quarter_turns: Cell<u8>,
        pub cover: Cell<bool>,
        pub pointer: Cell<(f64, f64)>,
        pub drag_start: Cell<(f64, f64)>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for View {
        const NAME: &'static str = "VetrataView";
        type Type = super::View;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for View {
        fn constructed(&self) {
            self.parent_constructed();
            self.zoom.set(1.0);
            let obj = self.obj();
            obj.set_overflow(gtk::Overflow::Hidden);
            obj.set_hexpand(true);
            obj.set_vexpand(true);

            let motion = gtk::EventControllerMotion::new();
            motion.connect_motion(glib::clone!(
                #[weak]
                obj,
                move |_, x, y| obj.imp().pointer.set((x, y))
            ));
            obj.add_controller(motion);

            let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
            scroll.connect_scroll(glib::clone!(
                #[weak]
                obj,
                #[upgrade_or]
                glib::Propagation::Proceed,
                move |ctl, _, dy| {
                    let step = match ctl.unit() {
                        gdk::ScrollUnit::Surface => dy / 100.0,
                        _ => dy,
                    };
                    let (x, y) = obj.imp().pointer.get();
                    obj.zoom_at(0.85_f64.powf(step), x, y);
                    glib::Propagation::Stop
                }
            ));
            obj.add_controller(scroll);

            let drag = gtk::GestureDrag::new();
            drag.connect_drag_begin(glib::clone!(
                #[weak]
                obj,
                move |_, _, _| obj.imp().drag_start.set(obj.imp().offset.get())
            ));
            drag.connect_drag_update(glib::clone!(
                #[weak]
                obj,
                move |gesture, dx, dy| {
                    // Sin nada que desplazar, el arrastre es para mover la celda.
                    if !obj.can_pan() {
                        return;
                    }
                    if dx.hypot(dy) > 4.0 {
                        gesture.set_state(gtk::EventSequenceState::Claimed);
                    }
                    let (x, y) = obj.imp().drag_start.get();
                    obj.set_offset(x + dx, y + dy);
                }
            ));
            obj.add_controller(drag);
        }

        fn dispose(&self) {
            self.obj().set_paintable(None);
        }
    }

    impl WidgetImpl for View {
        fn measure(&self, _: gtk::Orientation, _: i32) -> (i32, i32, i32, i32) {
            (0, 0, -1, -1)
        }

        fn size_allocate(&self, w: i32, h: i32, baseline: i32) {
            self.parent_size_allocate(w, h, baseline);
            let (x, y) = self.offset.get();
            self.offset.set(self.obj().clamp_offset(x, y));
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            let paintable = self.paintable.borrow();
            let (Some((paintable, _)), Some(g)) = (paintable.as_ref(), obj.geometry()) else {
                return;
            };
            let (width, height) = (obj.width() as f64, obj.height() as f64);
            let draw = |scale: f64, (x, y): (f64, f64), backdrop: bool| {
                let (w, h) = (g.width * scale, g.height * scale);
                snapshot.save();
                snapshot.translate(&graphene::Point::new(
                    (width / 2.0 + x) as f32,
                    (height / 2.0 + y) as f32,
                ));
                snapshot.rotate(self.quarter_turns.get() as f32 * 90.0);
                snapshot.translate(&graphene::Point::new((-w / 2.0) as f32, (-h / 2.0) as f32));
                let bounds = graphene::Rect::new(0.0, 0.0, w as f32, h as f32);
                if let Some(texture) = paintable.downcast_ref::<gdk::Texture>() {
                    if !backdrop {
                        // Lo transparente se ve sobre liso, no sobre el fondo difuminado.
                        snapshot.append_color(&gdk::RGBA::new(0.09, 0.09, 0.11, 1.0), &bounds);
                    }
                    let filter = if scale < 1.0 {
                        gsk::ScalingFilter::Trilinear
                    } else {
                        gsk::ScalingFilter::Linear
                    };
                    snapshot.append_scaled_texture(texture, filter, &bounds);
                } else {
                    paintable.snapshot(snapshot, w, h);
                }
                snapshot.restore();
            };

            // Las franjas vacías se rellenan con la propia imagen, ampliada y difuminada.
            let (w, h) = obj.oriented(&g);
            let fill = (width / w).max(height / h);
            if w * g.scale < width - 1.0 || h * g.scale < height - 1.0 {
                let bounds = graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
                snapshot.push_clip(&bounds);
                snapshot.push_blur(BACKDROP_BLUR);
                draw(fill * 1.15, (0.0, 0.0), true);
                snapshot.pop();
                snapshot.append_color(&gdk::RGBA::new(0.04, 0.04, 0.06, 0.55), &bounds);
                snapshot.pop();
            }
            draw(g.scale, self.offset.get(), false);
        }
    }
}

pub struct Geometry {
    width: f64,
    height: f64,
    scale: f64,
}

glib::wrapper! {
    pub struct View(ObjectSubclass<imp::View>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Default for View {
    fn default() -> Self {
        glib::Object::new()
    }
}

impl View {
    pub fn set_paintable(&self, paintable: Option<&gdk::Paintable>) {
        let imp = self.imp();
        if let Some((old, handlers)) = imp.paintable.take() {
            handlers.into_iter().for_each(|h| old.disconnect(h));
        }
        if let Some(new) = paintable {
            let contents = new.connect_invalidate_contents(glib::clone!(
                #[weak(rename_to = view)]
                self,
                move |_| view.queue_draw()
            ));
            let size = new.connect_invalidate_size(glib::clone!(
                #[weak(rename_to = view)]
                self,
                move |_| view.queue_draw()
            ));
            imp.paintable.replace(Some((new.clone(), [contents, size])));
        }
        self.queue_draw();
    }

    fn turned(&self) -> bool {
        self.imp().quarter_turns.get() % 2 == 1
    }

    /// Medidas del contenido tal como se ve, con el giro aplicado.
    fn oriented(&self, g: &Geometry) -> (f64, f64) {
        if self.turned() {
            (g.height, g.width)
        } else {
            (g.width, g.height)
        }
    }

    /// Ancho y alto originales en píxeles.
    pub fn content_size(&self) -> Option<(i32, i32)> {
        let paintable = self.imp().paintable.borrow();
        let (p, _) = paintable.as_ref()?;
        Some((p.intrinsic_width(), p.intrinsic_height())).filter(|(w, h)| *w > 0 && *h > 0)
    }

    fn geometry(&self) -> Option<Geometry> {
        let imp = self.imp();
        let paintable = imp.paintable.borrow();
        let (paintable, _) = paintable.as_ref()?;
        let width = paintable.intrinsic_width() as f64;
        let height = paintable.intrinsic_height() as f64;
        if width <= 0.0 || height <= 0.0 {
            return None;
        }
        let (w, h) = if self.turned() {
            (height, width)
        } else {
            (width, height)
        };
        let (sx, sy) = (self.width() as f64 / w, self.height() as f64 / h);
        let fit = if imp.cover.get() {
            sx.max(sy)
        } else {
            sx.min(sy)
        };
        Some(Geometry {
            width,
            height,
            scale: fit * imp.zoom.get(),
        })
    }

    /// Cuánto sobresale el contenido por cada lado de la celda.
    fn overhang(&self) -> (f64, f64) {
        let Some(g) = self.geometry() else {
            return (0.0, 0.0);
        };
        let (w, h) = self.oriented(&g);
        (
            ((w * g.scale - self.width() as f64) / 2.0).max(0.0),
            ((h * g.scale - self.height() as f64) / 2.0).max(0.0),
        )
    }

    fn can_pan(&self) -> bool {
        let (x, y) = self.overhang();
        x > 0.5 || y > 0.5
    }

    fn clamp_offset(&self, x: f64, y: f64) -> (f64, f64) {
        let (mx, my) = self.overhang();
        (x.clamp(-mx, mx), y.clamp(-my, my))
    }

    fn set_offset(&self, x: f64, y: f64) {
        self.imp().offset.set(self.clamp_offset(x, y));
        self.queue_draw();
    }

    fn zoom_at(&self, factor: f64, x: f64, y: f64) {
        let imp = self.imp();
        let old = imp.zoom.get();
        let new = (old * factor).clamp(1.0, MAX_ZOOM);
        let factor = new / old;
        imp.zoom.set(new);
        let (px, py) = (
            x - self.width() as f64 / 2.0,
            y - self.height() as f64 / 2.0,
        );
        let (ox, oy) = imp.offset.get();
        self.set_offset(px - (px - ox) * factor, py - (py - oy) * factor);
    }

    pub fn zoom_center(&self, factor: f64) {
        self.zoom_at(
            factor,
            self.width() as f64 / 2.0,
            self.height() as f64 / 2.0,
        );
    }

    /// Vuelve al ajuste inicial; `turn` indica si también se deshace el giro.
    pub fn reset(&self, turn: bool) {
        let imp = self.imp();
        imp.zoom.set(1.0);
        if turn {
            imp.quarter_turns.set(0);
        }
        self.set_offset(0.0, 0.0);
    }

    pub fn toggle_cover(&self) {
        let imp = self.imp();
        imp.cover.set(!imp.cover.get());
        self.reset(false);
    }

    pub fn rotate_quarter(&self, clockwise: bool) {
        let imp = self.imp();
        let turns = imp.quarter_turns.get() + if clockwise { 1 } else { 3 };
        imp.quarter_turns.set(turns % 4);
        self.set_offset(0.0, 0.0);
    }
}
