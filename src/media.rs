//! Clasificación de archivos y lectura de carpetas.

use gtk::{gio, glib, prelude::*};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Image,
    Video,
    Audio,
    Unknown,
}

pub struct Info {
    pub kind: Kind,
    pub content_type: String,
    pub is_dir: bool,
}

/// Contenedores de video cuyo tipo MIME no empieza por `video/`.
const VIDEO_TYPES: &[&str] = &[
    "application/x-matroska",
    "application/ogg",
    "application/mxf",
    "application/vnd.rn-realmedia",
    "application/vnd.ms-asf",
    "application/x-shockwave-flash",
];

/// Extensiones que la base de datos MIME confunde con otra cosa o no conoce.
const VIDEO_EXTENSIONS: &[&str] = &[
    "ts", "mts", "m2ts", "vob", "rm", "rmvb", "mxf", "y4m", "ivf",
];

fn classify(content_type: &str, name: &str) -> Kind {
    let mime = gio::content_type_get_mime_type(content_type);
    let mime = mime.as_deref().unwrap_or(content_type);
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase());
    if mime.starts_with("image/") {
        Kind::Image
    } else if mime.starts_with("video/")
        || VIDEO_TYPES.contains(&mime)
        || ext.is_some_and(|e| VIDEO_EXTENSIONS.contains(&e.as_str()))
    {
        Kind::Video
    } else if mime.starts_with("audio/") {
        Kind::Audio
    } else {
        Kind::Unknown
    }
}

fn info_from(info: &gio::FileInfo) -> Info {
    let content_type = info
        .attribute_string("standard::content-type")
        .or_else(|| info.attribute_string("standard::fast-content-type"))
        .unwrap_or_default();
    let name = info.name();
    Info {
        kind: classify(&content_type, &name.to_string_lossy()),
        content_type: content_type.into(),
        is_dir: info.file_type() == gio::FileType::Directory,
    }
}

pub fn inspect(file: &gio::File) -> Result<Info, glib::Error> {
    file.query_info(
        "standard::name,standard::type,standard::content-type",
        gio::FileQueryInfoFlags::NONE,
        gio::Cancellable::NONE,
    )
    .map(|i| info_from(&i))
}

/// Imágenes y videos de una carpeta (sin subcarpetas ni ocultos), en orden natural.
pub fn list_folder(folder: &gio::File) -> Result<Vec<gio::File>, glib::Error> {
    let mut found = Vec::new();
    let entries = folder.enumerate_children(
        "standard::name,standard::type,standard::is-hidden,standard::fast-content-type",
        gio::FileQueryInfoFlags::NONE,
        gio::Cancellable::NONE,
    )?;
    for entry in entries {
        let entry = entry?;
        let info = info_from(&entry);
        if !info.is_dir && !entry.is_hidden() && matches!(info.kind, Kind::Image | Kind::Video) {
            let name = entry.name();
            let key = glib::FilenameCollationKey::from(name.to_string_lossy().as_ref());
            found.push((key, folder.child(name)));
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(found.into_iter().map(|(_, f)| f).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_by_mime_and_extension() {
        assert_eq!(classify("image/heif", "a.heic"), Kind::Image);
        assert_eq!(classify("video/mp4", "a.mp4"), Kind::Video);
        assert_eq!(classify("text/vnd.trolltech.linguist", "a.TS"), Kind::Video);
        assert_eq!(classify("audio/flac", "a.flac"), Kind::Audio);
        assert_eq!(classify("text/plain", "ts"), Kind::Unknown);
    }
}
