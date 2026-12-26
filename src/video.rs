//! Reproductor GStreamer que pinta en un `gdk::Paintable`.
//!
//! El hilo principal nunca llama a `playbin` una vez en marcha: `gtk4paintablesink`
//! espera al hilo principal con cerrojos de GStreamer tomados, así que cambiar de
//! estado, buscar o silenciar desde él puede bloquear la aplicación para siempre.
//! De eso se encarga un hilo por video, que recibe órdenes por un canal.

use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use gettextrs::gettext;
use gst::prelude::*;
use gtk::{gdk, gio, glib, prelude::FileExt};

use crate::i18n::fill;

const POLL: Duration = Duration::from_millis(200);

/// Hilos de control que aún no han terminado de liberar su video.
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

pub enum Event {
    /// Pistas encontradas. Puede repetirse: algunos formatos, como FLV, anuncian
    /// primero el audio y después el video.
    Streams {
        has_video: bool,
    },
    Error(String),
}

enum Command {
    Play(bool),
    Mute(bool),
    Volume(f64),
    Seek(f64),
    Stop,
}

/// Lo que el hilo de control publica para la interfaz.
#[derive(Default)]
struct Shared {
    /// Posición y duración, en segundos.
    progress: Mutex<Option<(f64, f64)>>,
    pending_seeks: AtomicUsize,
}

pub struct Video {
    commands: mpsc::Sender<Command>,
    shared: Arc<Shared>,
    paintable: gdk::Paintable,
    playing: Cell<bool>,
    _watch: gst::bus::BusWatchGuard,
}

impl Video {
    pub fn new(file: &gio::File, on_event: impl Fn(Event) + 'static) -> Result<Self, String> {
        let make = |name: &str| {
            gst::ElementFactory::make(name).build().map_err(|_| {
                fill(
                    &gettext("GStreamer element “{name}” is missing"),
                    &[("name", name)],
                )
            })
        };
        let playbin = make("playbin3")?;
        let gtksink = make("gtk4paintablesink")?;
        let paintable = gtksink.property::<gdk::Paintable>("paintable");
        let sink = if paintable
            .property::<Option<gdk::GLContext>>("gl-context")
            .is_some()
        {
            let bin = make("glsinkbin")?;
            bin.set_property("sink", &gtksink);
            bin
        } else {
            gtksink
        };
        playbin.set_property("video-sink", &sink);
        playbin.set_property("uri", file.uri().as_str());
        playbin.set_property("mute", true);

        let (commands, inbox) = mpsc::channel();
        let sender = commands.clone();
        let watch = playbin
            .bus()
            .ok_or("GStreamer bus unavailable")?
            .add_watch_local(move |_, message| {
                match message.view() {
                    // Repetir siempre, como los GIF.
                    gst::MessageView::Eos(_) => {
                        let _ = sender.send(Command::Seek(0.0));
                    }
                    gst::MessageView::StreamsSelected(selected) => {
                        let has_video = selected
                            .streams()
                            .any(|s| s.stream_type().contains(gst::StreamType::VIDEO));
                        on_event(Event::Streams { has_video });
                    }
                    gst::MessageView::Error(error) => {
                        glib::g_warning!(
                            "vetrata",
                            "GStreamer: {} ({:?})",
                            error.error(),
                            error.debug()
                        );
                        let _ = sender.send(Command::Stop);
                        on_event(Event::Error(error.error().to_string()));
                    }
                    _ => {}
                }
                glib::ControlFlow::Continue
            })
            .map_err(|e| e.to_string())?;

        let shared = Arc::new(Shared::default());
        let for_thread = shared.clone();
        ACTIVE.fetch_add(1, Ordering::SeqCst);
        std::thread::Builder::new()
            .name("vetrata-video".into())
            .spawn(move || {
                control(&playbin, &inbox, &for_thread);
                // El destino de video debe destruirse en el hilo principal.
                glib::idle_add_once(move || drop(playbin));
                ACTIVE.fetch_sub(1, Ordering::SeqCst);
            })
            .map_err(|e| {
                ACTIVE.fetch_sub(1, Ordering::SeqCst);
                e.to_string()
            })?;

        Ok(Self {
            commands,
            shared,
            paintable,
            playing: Cell::new(true),
            _watch: watch,
        })
    }

    fn send(&self, command: Command) {
        // Si el hilo ya terminó por un error, no queda nada que controlar.
        let _ = self.commands.send(command);
    }

    pub fn paintable(&self) -> &gdk::Paintable {
        &self.paintable
    }

    pub fn is_playing(&self) -> bool {
        self.playing.get()
    }

    pub fn set_playing(&self, playing: bool) {
        self.playing.set(playing);
        self.send(Command::Play(playing));
    }

    pub fn set_muted(&self, muted: bool) {
        self.send(Command::Mute(muted));
    }

    /// `level` va de 0 a 1 según se percibe, no en amplitud.
    pub fn set_volume(&self, level: f64) {
        self.send(Command::Volume(level.powi(3)));
    }

    /// Posición y duración, en segundos.
    pub fn progress(&self) -> Option<(f64, f64)> {
        *self.shared.progress.lock().unwrap()
    }

    pub fn seek(&self, seconds: f64) {
        self.shared.pending_seeks.fetch_add(1, Ordering::SeqCst);
        // Se anticipa el resultado para que la barra no salte hacia atrás.
        if let Some((position, _)) = &mut *self.shared.progress.lock().unwrap() {
            *position = seconds;
        }
        self.send(Command::Seek(seconds));
    }

    pub fn seek_by(&self, delta: f64) {
        if let Some((position, duration)) = self.progress() {
            self.seek((position + delta).clamp(0.0, duration));
        }
    }
}

impl Drop for Video {
    fn drop(&mut self) {
        self.send(Command::Stop);
    }
}

/// Bucle del hilo de control; al volver, `playbin` está detenido.
fn control(playbin: &gst::Element, inbox: &mpsc::Receiver<Command>, shared: &Shared) {
    // Los fallos de cambio de estado llegan también por el bus, mejor explicados.
    let _ = playbin.set_state(gst::State::Playing);
    'running: loop {
        let mut next = match inbox.recv_timeout(POLL) {
            Ok(command) => Some(command),
            Err(mpsc::RecvTimeoutError::Timeout) => None,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        };
        // Al arrastrar la barra se acumulan búsquedas: solo cuenta la última.
        let mut target = None;
        let handled = shared.pending_seeks.load(Ordering::SeqCst);
        while let Some(command) = next {
            match command {
                Command::Play(playing) => {
                    let _ = playbin.set_state(if playing {
                        gst::State::Playing
                    } else {
                        gst::State::Paused
                    });
                }
                Command::Mute(muted) => playbin.set_property("mute", muted),
                Command::Volume(volume) => playbin.set_property("volume", volume),
                Command::Seek(seconds) => target = Some(seconds),
                Command::Stop => break 'running,
            }
            next = inbox.try_recv().ok();
        }
        if let Some(seconds) = target {
            // Exacta: muchos videos tienen muy pocos fotogramas clave.
            let _ = playbin.seek_simple(
                gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE,
                gst::ClockTime::from_seconds_f64(seconds.max(0.0)),
            );
            // Esperar a que se vea antes de atender la siguiente.
            let _ = playbin.state(gst::ClockTime::from_seconds(1));
        }
        let position = playbin.query_position::<gst::ClockTime>();
        let duration = playbin.query_duration::<gst::ClockTime>();
        if let (Some(position), Some(duration)) = (position, duration) {
            let mut progress = shared.progress.lock().unwrap();
            // Si entretanto se pidió otra búsqueda, esta posición ya no interesa.
            if shared.pending_seeks.load(Ordering::SeqCst) == handled {
                *progress = Some((position.seconds_f64(), duration.seconds_f64()));
            }
        }
    }
    let _ = playbin.set_state(gst::State::Null);
}

/// Espera, sin dejar de atender el bucle principal, a que se liberen los videos.
/// Salir antes dejaría hilos usando la GPU mientras se descarga el controlador.
pub fn finish() {
    let context = glib::MainContext::default();
    let deadline = Instant::now() + Duration::from_secs(3);
    while ACTIVE.load(Ordering::SeqCst) > 0 && Instant::now() < deadline {
        if !context.iteration(false) {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    while context.iteration(false) {}
}
