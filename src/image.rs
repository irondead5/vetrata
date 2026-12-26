//! Carga de imágenes: glycin y, si no conoce el formato, FFmpeg e ImageMagick.

use std::ffi::OsString;

use gettextrs::gettext;
use gtk::{gdk, gio, glib, prelude::*};

/// Lado mayor mínimo al rasterizar un SVG, para que no se vea borroso.
const SVG_SIDE: f64 = 2048.0;

/// Muestra la imagen con `show`. En las animadas no termina: va entregando
/// fotogramas en bucle hasta que se cancela la tarea.
pub async fn load(
    file: &gio::File,
    content_type: &str,
    show: impl Fn(gdk::Texture),
) -> Result<(), String> {
    // glycin abriría la miniatura incrustada de un RAW como si fuese un TIFF.
    let raw = gio::content_type_is_a(content_type, "image/x-dcraw");
    let error = if raw {
        String::new()
    } else {
        match load_glycin(file, content_type, &show).await {
            Ok(()) => return Ok(()),
            Err(e) => e,
        }
    };

    if let Some(path) = file.path() {
        let mut ffmpeg: Vec<OsString> = ["ffmpeg", "-v", "error", "-nostdin", "-i"]
            .map(Into::into)
            .to_vec();
        let mut input = OsString::from("file:");
        input.push(&path);
        ffmpeg.push(input);
        ffmpeg.extend(["-frames:v", "1", "-c:v", "png", "-f", "image2pipe", "-"].map(Into::into));

        let mut magick: Vec<OsString> = vec!["magick".into()];
        let mut input = path.into_os_string();
        input.push("[0]");
        magick.push(input);
        magick.extend(["-auto-orient", "png:-"].map(Into::into));

        // ImageMagick solo recibe lo que el sistema ya identifica como imagen.
        let is_image = content_type.starts_with("image/");
        let mut commands = Vec::new();
        if is_image && raw {
            commands.push(magick.clone());
        }
        commands.push(ffmpeg);
        if is_image && !raw {
            commands.push(magick);
        }
        for command in commands {
            if let Some(texture) = convert(&command).await {
                show(texture);
                return Ok(());
            }
        }
    }
    Err(if error.is_empty() {
        gettext("No decoder recognizes this image")
    } else {
        error
    })
}

/// Vacío si glycin no conoce el formato: su mensaje vuelca toda la configuración.
fn describe(error: glycin::Error) -> String {
    if error.unsupported_format().is_some() {
        String::new()
    } else {
        error.to_string()
    }
}

async fn load_glycin(
    file: &gio::File,
    content_type: &str,
    show: &impl Fn(gdk::Texture),
) -> Result<(), String> {
    let mut image = glycin::Loader::new(file.clone())
        .load()
        .await
        .map_err(describe)?;

    let mut request = glycin::FrameRequest::new();
    if content_type.starts_with("image/svg") {
        let details = image.details();
        let (w, h) = (details.width() as f64, details.height() as f64);
        let scale = SVG_SIDE / w.max(h).max(1.0);
        if scale > 1.0 {
            request = request.scale((w * scale).round() as u32, (h * scale).round() as u32);
        }
    }
    let mut frame = image.specific_frame(request).await.map_err(describe)?;
    loop {
        show(frame.texture());
        let Some(delay) = frame.delay() else {
            return Ok(());
        };
        glib::timeout_future(delay.max(std::time::Duration::from_millis(10))).await;
        // Si un fotograma está dañado se conserva el último que sí se pudo leer.
        match image.next_frame().await {
            Ok(next) => frame = next,
            Err(e) => {
                glib::g_warning!("vetrata", "{}: animation stopped: {e}", file.uri());
                return Ok(());
            }
        }
    }
}

/// Ejecuta un conversor que escribe un PNG en su salida estándar.
async fn convert(command: &[OsString]) -> Option<gdk::Texture> {
    let args: Vec<_> = command.iter().map(|a| a.as_os_str()).collect();
    let process = gio::Subprocess::newv(
        &args,
        gio::SubprocessFlags::STDOUT_PIPE | gio::SubprocessFlags::STDERR_SILENCE,
    )
    .ok()?;
    let (out, _) = process.communicate_future(None).await.ok()?;
    if !process.is_successful() {
        return None;
    }
    let bytes = out.filter(|b| !b.is_empty())?;
    gio::spawn_blocking(move || gdk::Texture::from_bytes(&bytes).ok())
        .await
        .ok()?
}
