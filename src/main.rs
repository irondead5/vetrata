mod area;
mod bsp;
mod i18n;
mod image;
mod media;
mod tile;
mod video;
mod view;
mod window;

use std::cell::RefCell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{gdk, gio, glib};

use window::Window;

pub const APP_ID: &str = "io.github.irondead5.Vetrata";

fn main() -> glib::ExitCode {
    // El renderizador Vulkan de GTK se cae con NVIDIA al importar las texturas OpenGL
    // de varios videos a la vez; con el de OpenGL se comparten directamente.
    if std::env::var_os("GSK_RENDERER").is_none() {
        // SAFETY: todavía no se ha creado ningún otro hilo.
        unsafe { std::env::set_var("GSK_RENDERER", "gl") };
    }

    i18n::init();

    if let Err(e) = gst::init() {
        eprintln!("Could not start GStreamer: {e}");
        return glib::ExitCode::FAILURE;
    }

    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();

    app.connect_startup(|_| {
        adw::StyleManager::default().set_color_scheme(adw::ColorScheme::PreferDark);
        let css = gtk::CssProvider::new();
        css.load_from_string(include_str!("style.css"));
        if let Some(display) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &css,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
    });

    // Una sola ventana: abrir más archivos los suma al mosaico existente.
    let current: Rc<RefCell<Option<Rc<Window>>>> = Rc::default();
    let window = {
        let current = current.clone();
        move |app: &adw::Application| {
            current
                .borrow_mut()
                .get_or_insert_with(|| Window::new(app))
                .clone()
        }
    };
    app.connect_window_removed(move |_, _| {
        current.take();
    });
    app.connect_activate({
        let window = window.clone();
        move |app| window(app).present()
    });
    app.connect_open(move |app, files, _| {
        let window = window(app);
        window.open(files.to_vec());
        window.present();
    });

    let code = app.run();
    video::finish();
    code
}
