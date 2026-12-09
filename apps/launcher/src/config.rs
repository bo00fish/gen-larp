//! The settings the launcher shows and keeps: the engine's launch options
//! (`launcher-state.json` and `options.ini`) and the title's graphics
//! options (`settings.ini`, the same file the in-game menu writes).

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;
use serde_json::Value;

use crate::paths::Paths;

pub type Map = BTreeMap<String, String>;

/// The value of `key` in `map`, or `def` if it has none.
pub fn opt(map: &Map, key: &str, def: &str) -> String {
    map.get(key).map(|v| v.trim()).filter(|v| !v.is_empty()).unwrap_or(def).to_owned()
}

/// An ini file's keys and values, without comments and without the ones
/// set to `default`.
pub fn parse_ini(path: &Path) -> Map {
    let mut map = Map::new();
    let Ok(text) = std::fs::read_to_string(path) else { return map };
    for raw in text.lines() {
        let line = raw.trim_start_matches('\u{feff}');
        let cut = line.find([';', '#']).unwrap_or(line.len());
        let line = line[..cut].trim();
        let Some((k, v)) = line.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        if !k.is_empty() && !v.eq_ignore_ascii_case("default") {
            map.insert(k.to_owned(), v.to_owned());
        }
    }
    map
}

fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

fn value_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

pub fn load_engine(paths: &Paths) -> Map {
    let arabic_installed = paths.root.join("winmm.dll").exists() && paths.root.join("gtavi_ar_dict.bin").exists();
    let mut state: Map = [
        ("engineBackend", "genesis"),
        ("console", "auto"),
        ("gameLanguage", if arabic_installed { "ar" } else { "en" }),
        ("arabicFont", "default"),
        ("arabicScale", "1.00"),
        ("fullscreen", "on"),
        ("frame_rate", "60"),
        ("cores", "fast"),
        ("recording_threads", "8"),
        ("stream_budget", "default"),
        ("cardBudget", "default"),
        ("buttonPrompts", "auto"),
        ("dsTriggers", "on"),
        ("trainer", "on"),
        ("hdrOutput", "off"),
        ("exitButton", "off"),
        ("shaderWarmup", "auto"),
        ("benchmarkOverlay", "off"),
        ("skipIntro", "on"),
        ("dred", "off"),
        ("afterGameExit", "close"),
        ("forgeFullscreen", "off"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .collect();
    if let Ok(text) = std::fs::read_to_string(&paths.launcher_state)
        && let Ok(Value::Object(saved)) = serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}'))
    {
        for (k, v) in saved {
            if !v.is_null() {
                state.insert(k, value_text(&v));
            }
        }
    }
    let options = parse_ini(&paths.options_ini);
    for key in ["console", "fullscreen", "frame_rate", "cores", "recording_threads", "stream_budget"] {
        if let Some(v) = options.get(key) {
            state.insert(key.to_owned(), v.clone());
        }
    }
    state
}

pub fn save_engine(paths: &Paths, engine: &Map) -> std::io::Result<()> {
    write_atomic(&paths.launcher_state, &serde_json::to_string(engine).unwrap_or_default())?;
    let options = format!(
        "; GEN-LARP launch options: written by the GEN-LARP launcher.\n\nconsole = {}\nresolution = default\nfullscreen = {}\nframe_rate = {}\ncores = {}\nrecording_threads = {}\nstream_budget = {}\n",
        opt(engine, "console", "auto"),
        opt(engine, "fullscreen", "on"),
        opt(engine, "frame_rate", "60"),
        opt(engine, "cores", "fast"),
        opt(engine, "recording_threads", "8"),
        opt(engine, "stream_budget", "default"),
    );
    write_atomic(&paths.options_ini, &options)
}

pub fn load_larp(paths: &Paths) -> Map {
    parse_ini(&paths.settings_ini)
}

pub fn save_larp(paths: &Paths, larp: &Map) -> std::io::Result<()> {
    let mut text = String::from("# GEN-LARP graphics settings (written by the GEN-LARP launcher and the F10 menu)\n");
    for (k, v) in larp {
        let v = v.trim();
        if !v.is_empty() && !v.eq_ignore_ascii_case("default") {
            text.push_str(&format!("{k} = {v}\n"));
        }
    }
    write_atomic(&paths.settings_ini, &text)
}

/// The saved setup kept beside `settings.ini`, put back in its place.
pub fn restore_saved(paths: &Paths) -> std::io::Result<bool> {
    if !paths.settings_backup.exists() {
        return Ok(false);
    }
    let text = std::fs::read_to_string(&paths.settings_backup)?;
    write_atomic(&paths.settings_ini, text.trim_start_matches('\u{feff}'))?;
    Ok(true)
}

// === The catalog of settings (`assets/catalog.json`) ===

#[derive(Deserialize)]
pub struct Category {
    pub id: String,
    pub en: String,
    pub ar: String,
}

#[derive(Deserialize)]
struct EngineChoice {
    v: String,
    en: String,
    ar: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct EngineItem {
    key: String,
    category: String,
    en: String,
    ar: String,
    about_en: String,
    about_ar: String,
    choices: Vec<EngineChoice>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LarpItem {
    key: String,
    category: String,
    en: String,
    ar: String,
    about_en: String,
    about_ar: String,
    choices: Vec<Value>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preset {
    pub name_en: String,
    pub name_ar: String,
    pub desc_en: String,
    pub desc_ar: String,
    engine: BTreeMap<String, Value>,
    larp: BTreeMap<String, Value>,
}

impl Preset {
    pub fn engine(&self) -> Map {
        self.engine.iter().map(|(k, v)| (k.clone(), value_text(v))).collect()
    }
    pub fn larp(&self) -> Map {
        self.larp.iter().map(|(k, v)| (k.clone(), value_text(v))).collect()
    }
}

#[derive(Deserialize)]
struct RawCatalog {
    categories: Vec<Category>,
    engine: Vec<EngineItem>,
    larp: Vec<LarpItem>,
    presets: BTreeMap<String, Preset>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Engine,
    Larp,
}

/// One setting as the launcher shows it.
pub struct Setting {
    pub key: String,
    pub source: Source,
    pub category: String,
    pub en: String,
    pub ar: String,
    pub about_en: String,
    pub about_ar: String,
    /// The values, and how each is named in English and Arabic.
    pub values: Vec<(String, String, String)>,
}

pub struct Catalog {
    pub categories: Vec<Category>,
    pub settings: Vec<Setting>,
    /// low, mid and high, in that order.
    pub presets: Vec<(String, Preset)>,
}

impl Catalog {
    pub fn load() -> Catalog {
        let raw: RawCatalog =
            serde_json::from_str(include_str!("../assets/catalog.json")).expect("the catalog built into the launcher");
        let mut settings: Vec<Setting> = raw
            .engine
            .into_iter()
            .map(|e| Setting {
                key: e.key,
                source: Source::Engine,
                category: e.category,
                en: e.en,
                ar: e.ar,
                about_en: e.about_en,
                about_ar: e.about_ar,
                values: e.choices.into_iter().map(|c| (c.v, c.en, c.ar)).collect(),
            })
            .collect();
        settings.extend(raw.larp.into_iter().map(|l| Setting {
            key: l.key,
            source: Source::Larp,
            category: l.category,
            en: l.en,
            ar: l.ar,
            about_en: l.about_en,
            about_ar: l.about_ar,
            values: l
                .choices
                .iter()
                .map(|v| {
                    let v = value_text(v);
                    if v == "default" {
                        (v, "Default".to_owned(), "افتراضي".to_owned())
                    } else {
                        (v.clone(), v.clone(), v)
                    }
                })
                .collect(),
        }));
        let mut presets: Vec<(String, Preset)> = raw.presets.into_iter().collect();
        let order = |k: &str| ["low", "mid", "high"].iter().position(|o| *o == k).unwrap_or(9);
        presets.sort_by_key(|(k, _)| order(k));
        Catalog { categories: raw.categories, settings, presets }
    }

    pub fn in_category<'a>(&'a self, id: &'a str, engine: &'a Map) -> impl Iterator<Item = &'a Setting> + 'a {
        self.settings.iter().filter(move |s| {
            s.category == id
                && (!(s.key == "arabicFont" || s.key == "arabicScale") || opt(engine, "gameLanguage", "en") == "ar")
        })
    }
}

impl Setting {
    /// The setting's value now.
    pub fn current(&self, engine: &Map, larp: &Map) -> String {
        match self.source {
            Source::Engine => engine
                .get(&self.key)
                .cloned()
                .unwrap_or_else(|| self.values.first().map(|v| v.0.clone()).unwrap_or_default()),
            Source::Larp => larp.get(&self.key).cloned().unwrap_or_else(|| "default".to_owned()),
        }
    }

    /// How `value` is named in the language shown.
    pub fn label(&self, value: &str) -> String {
        match self.values.iter().find(|v| v.0 == value) {
            Some((_, en, ar)) => crate::text::pick(en, ar),
            None if value == "default" => crate::text::t("default"),
            None => value.to_owned(),
        }
    }

    /// Moves the setting `step` values on (wrapping), in `engine` or `larp`.
    pub fn step(&self, engine: &mut Map, larp: &mut Map, step: i32) -> String {
        let n = self.values.len().max(1) as i32;
        let now = self.current(engine, larp);
        let at = self.values.iter().position(|v| v.0 == now).unwrap_or(0) as i32;
        let next = self.values[((at + step).rem_euclid(n)) as usize].0.clone();
        match self.source {
            Source::Engine => {
                engine.insert(self.key.clone(), next.clone());
                if self.key == "frame_rate" {
                    larp.insert("frame_rate".to_owned(), next.clone());
                }
            }
            Source::Larp => {
                if next == "default" {
                    larp.remove(&self.key);
                } else {
                    larp.insert(self.key.clone(), next.clone());
                }
                if self.key == "frame_rate" && next != "default" {
                    engine.insert("frame_rate".to_owned(), next.clone());
                }
            }
        }
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalog_loads() {
        let c = Catalog::load();
        assert_eq!(c.categories.len(), 6);
        assert!(c.settings.len() > 100);
        assert_eq!(c.presets.len(), 3);
        assert!(c.settings.iter().all(|s| !s.values.is_empty()), "every setting has values");
    }
}
