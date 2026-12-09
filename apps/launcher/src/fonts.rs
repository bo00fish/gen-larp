//! The launcher's type: Segoe UI from Windows (light for titles, semibold
//! for buttons), with egui's own fonts behind it for anything Segoe lacks.

use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily};

fn system(name: &str) -> Option<Vec<u8>> {
    let windir = std::env::var_os("WINDIR").unwrap_or_else(|| r"C:\Windows".into());
    std::fs::read(std::path::Path::new(&windir).join("Fonts").join(name)).ok()
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let fallback: Vec<String> = fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
    let mut add = |key: &str, file: &str| -> bool {
        match system(file) {
            Some(bytes) => {
                fonts.font_data.insert(key.to_owned(), Arc::new(FontData::from_owned(bytes)));
                true
            }
            None => false,
        }
    };
    let regular = add("segoe", "segoeui.ttf");
    let light = add("segoe-light", "segoeuil.ttf");
    let semi = add("segoe-semi", "seguisb.ttf");
    let family = |first: &[(&str, bool)]| -> Vec<String> {
        first.iter().filter(|(_, ok)| *ok).map(|(k, _)| (*k).to_owned()).chain(fallback.iter().cloned()).collect()
    };
    fonts.families.insert(FontFamily::Proportional, family(&[("segoe", regular)]));
    fonts.families.insert(FontFamily::Name("light".into()), family(&[("segoe-light", light), ("segoe", regular)]));
    fonts.families.insert(FontFamily::Name("semi".into()), family(&[("segoe-semi", semi), ("segoe", regular)]));
    ctx.set_fonts(fonts);
}
