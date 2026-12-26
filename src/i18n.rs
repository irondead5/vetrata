//! Traducciones con gettext. Los textos del código están en inglés; ver `po/`.

use gettextrs::LocaleCategory;
use gtk::glib;

const DOMAIN: &str = "vetrata";

/// Activa el idioma del sistema. Los catálogos se buscan junto al ejecutable
/// (`bin/../share/locale`), así sirve igual en /usr, ~/.local, Flatpak o Snap.
pub fn init() {
    gettextrs::setlocale(LocaleCategory::LcAll, "");
    let catalogs = std::env::current_exe()
        .ok()
        .and_then(|exe| Some(exe.parent()?.parent()?.join("share/locale")));
    let bound = catalogs
        .map_or(Ok(()), |dir| {
            gettextrs::bindtextdomain(DOMAIN, dir).map(drop)
        })
        .and_then(|()| gettextrs::bind_textdomain_codeset(DOMAIN, "UTF-8").map(drop))
        .and_then(|()| gettextrs::textdomain(DOMAIN).map(drop));
    if let Err(e) = bound {
        glib::g_warning!("vetrata", "Translations unavailable: {e}");
    }
}

/// Marca un texto constante para traducirlo más tarde con `gettext`.
#[allow(non_snake_case)]
pub const fn N_(text: &'static str) -> &'static str {
    text
}

/// Sustituye cada `{nombre}` de un texto ya traducido.
pub fn fill(template: &str, values: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    // De una pasada: un nombre de archivo puede contener «{error}».
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let found = values.iter().find_map(|(name, value)| {
            let after = rest[1..].strip_prefix(name)?.strip_prefix('}')?;
            Some((value, after))
        });
        match found {
            Some((value, after)) => {
                out.push_str(value);
                rest = after;
            }
            None => {
                out.push('{');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// «Texto (Atajo)», con el nombre de la tecla en el idioma del sistema.
pub fn with_key(text: &str, accelerator: &str) -> String {
    match gtk::accelerator_parse(accelerator) {
        Some((key, modifiers)) => {
            format!("{text} ({})", gtk::accelerator_get_label(key, modifiers))
        }
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::fill;

    #[test]
    fn fill_replaces_only_known_names_once() {
        let values = [("name", "{error}.png"), ("error", "boom")];
        assert_eq!(fill("“{name}”: {error}", &values), "“{error}.png”: boom");
        assert_eq!(fill("{x} {", &values), "{x} {");
    }
}
