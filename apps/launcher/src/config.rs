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
        ("cores", "free"),
        ("recording_threads", "default"),
        ("stream_budget", "default"),
        ("cardBudget", "default"),
        ("buttonPrompts", "auto"),
        ("dsTriggers", "on"),
        ("hdrOutput", "off"),
        ("ultrawide", "off"),
        ("settingsView", "simple"),
        ("shaderWarmup", "auto"),
        ("pipelines", "full"),
        ("benchmarkOverlay", "off"),
        ("skipIntro", "on"),
        ("afterGameExit", "close"),
        ("forgeFullscreen", "off"),
        ("gameWindow", "auto"),
        ("screenRecording", "off"),
        ("windowsHdr", "auto"),
        ("fgUnlocker", "on"),
        ("memorySaver", "off"),
        ("autoUpdate", "on"),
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
    for key in ["console", "cores", "recording_threads", "stream_budget"] {
        if let Some(v) = options.get(key) {
            state.insert(key.to_owned(), v.clone());
        }
    }
    // 0.1.7: "free" measured about 25% more real FPS than "fast" (an i5-13400F),
    // so a "fast" saved by an earlier preset moves to "free" once.
    if state.get("coresMoved").is_none_or(|v| v != "1") {
        if state.get("cores").is_some_and(|v| v == "fast") {
            state.insert("cores".into(), "free".into());
        }
        state.insert("coresMoved".into(), "1".into());
    }
    // 0.2.0: the new engine picks its recording threads by the processor;
    // the old default, 8, moves to that once.
    if state.get("threadsMoved").is_none_or(|v| v != "1") {
        if state.get("recording_threads").is_some_and(|v| v == "8") {
            state.insert("recording_threads".into(), "default".into());
        }
        state.insert("threadsMoved".into(), "1".into());
    }
    state
}

pub fn save_engine(paths: &Paths, engine: &Map) -> std::io::Result<()> {
    write_atomic(&paths.launcher_state, &serde_json::to_string(engine).unwrap_or_default())?;
    let options = format!(
        "; GEN-LARP launch options: written by the GEN-LARP launcher.\n\nconsole = {}\ncores = {}\nrecording_threads = {}\nstream_budget = {}\n",
        opt(engine, "console", "auto"),
        opt(engine, "cores", "free"),
        opt(engine, "recording_threads", "default"),
        opt(engine, "stream_budget", "default"),
    );
    write_atomic(&paths.options_ini, &options)
}

pub fn load_larp(paths: &Paths) -> Map {
    let written = parse_ini(&paths.settings_ini);
    let larp = renamed(written.clone());
    if larp != written {
        // The engine reads the file itself: it gets the new names too. The
        // old file is kept once, for an engine before 0.2.0 put back.
        let kept = paths.settings_ini.with_file_name("settings.ini.before-0.2");
        if !kept.exists() {
            let _ = std::fs::copy(&paths.settings_ini, &kept);
        }
        let _ = save_larp(paths, &larp);
    }
    larp
}

/// Settings of the engine before 0.2.0 under the names the new one has.
fn renamed(mut larp: Map) -> Map {
    if larp.get("upscaler_mode").is_some_and(|v| v == "dlaa") {
        larp.insert("upscaler_mode".into(), "native".into());
    }
    let model = larp.get("upscaler").is_some_and(|v| v == "dlss5");
    if model {
        larp.insert("upscaler".into(), "dlss".into());
    }
    let strength = larp.remove("dlss5_strength").is_some_and(|v| v != "off" && v != "default");
    if (model || strength) && !larp.contains_key("neural_rendering") {
        larp.insert("neural_rendering".into(), "on".into());
    }
    if larp.get("frame_rate").is_some_and(|v| v == "unlimited") {
        larp.insert("frame_rate".into(), "240".into());
    }
    if let Some(v) = larp.get_mut("first_person_fov") {
        *v = v.trim_end_matches("deg").trim().to_owned();
    }
    larp.retain(|k, _| !k.starts_with("dlss5_") && !["dlss_preset", "menu_theme", "perf_corner"].contains(&k.as_str()));
    larp
}

#[cfg(test)]
mod renamed_tests {
    use super::*;

    #[test]
    fn settings_of_the_old_engine_get_their_new_names() {
        let old = [
            ("upscaler", "dlss5"), ("upscaler_mode", "dlaa"), ("frame_rate", "unlimited"), ("dlss5_structure", "auto"),
            ("first_person_fov", "104 deg"), ("draw_scale", "150%"), ("menu_theme", "vice"),
        ];
        let new = renamed(old.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect());
        let want = [
            ("draw_scale", "150%"), ("first_person_fov", "104"), ("frame_rate", "240"), ("neural_rendering", "on"),
            ("upscaler", "dlss"), ("upscaler_mode", "native"),
        ];
        assert_eq!(new, want.iter().map(|(k, v)| ((*k).to_owned(), (*v).to_owned())).collect());
    }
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
    /// What "default" is, where one word says it.
    default_en: Option<String>,
    default_ar: Option<String>,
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

/// The one page of the simple view beside the presets: what a player
/// chooses for himself, in this order.
const SIMPLE: [&str; 21] = [
    "beer_rr",
    "character_detail",
    "neural_rendering",
    "neuralFile",
    "neural_rendering_look",
    "neural_rendering_generation",
    "ray_reconstruction",
    "frame_generation",
    "reflex",
    "resolution",
    "upscaler_mode",
    "hdr",
    "cinematic_grade",
    "first_person_zoom",
    "gameLanguage",
    "afterGameExit",
    "screenRecording",
    "keroseneMenu",
    "updateNow",
    "autoUpdate",
    "settingsView",
];
const SIMPLE_ID: &str = "simple";

pub struct Catalog {
    simple: Category,
    pub categories: Vec<Category>,
    pub settings: Vec<Setting>,
    /// perf, mid, high, ultra, then the two consoles' own.
    pub presets: Vec<(String, Preset)>,
}

fn everything(engine: &Map) -> bool {
    opt(engine, "settingsView", "simple") == "all"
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
                        let name = |n: &Option<String>, or: &str| n.clone().unwrap_or_else(|| or.to_owned());
                        (v, name(&l.default_en, "Default"), name(&l.default_ar, "افتراضي"))
                    } else {
                        (v.clone(), v.clone(), v)
                    }
                })
                .collect(),
        }));
        let mut presets: Vec<(String, Preset)> = raw.presets.into_iter().collect();
        let order = |k: &str| ["perf", "mid", "high", "ultra", "seriesx", "seriess"].iter().position(|o| *o == k).unwrap_or(9);
        presets.sort_by_key(|(k, _)| order(k));
        let simple = Category { id: SIMPLE_ID.into(), en: "Options".into(), ar: "الخيارات".into() };
        Catalog { simple, categories: raw.categories, settings, presets }
    }

    /// Every graphics setting one of the presets sets.
    pub fn preset_keys(&self) -> std::collections::BTreeSet<String> {
        self.presets.iter().flat_map(|(_, p)| p.larp().into_keys()).collect()
    }

    /// The categories shown: one short page, or all with "Everything".
    pub fn shown(&self, engine: &Map) -> &[Category] {
        if everything(engine) { &self.categories } else { std::slice::from_ref(&self.simple) }
    }

    pub fn in_category<'a>(&'a self, id: &'a str, engine: &'a Map) -> Box<dyn Iterator<Item = &'a Setting> + 'a> {
        if id == SIMPLE_ID {
            return Box::new(SIMPLE.iter().filter_map(|k| self.settings.iter().find(|s| s.key == *k)));
        }
        Box::new(self.settings.iter().filter(move |s| {
            s.category == id
                && (!(s.key == "arabicFont" || s.key == "arabicScale") || opt(engine, "gameLanguage", "en") == "ar")
        }))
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
            }
            Source::Larp => {
                if next == "default" {
                    larp.remove(&self.key);
                } else {
                    larp.insert(self.key.clone(), next.clone());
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
        let names: Vec<&str> = c.presets.iter().map(|(k, _)| k.as_str()).collect();
        assert_eq!(names, ["perf", "mid", "high", "ultra", "seriesx", "seriess"]);
        // Each value a preset sets is one its setting offers.
        for (name, p) in &c.presets {
            for (k, v) in p.larp().iter().chain(&p.engine()) {
                let s = c.settings.iter().find(|s| s.key == *k).unwrap_or_else(|| panic!("{name}: no setting {k}"));
                assert!(s.values.iter().any(|x| x.0 == *v), "{name}: {k} has no {v}");
            }
        }
        assert!(c.settings.iter().all(|s| !s.values.is_empty()), "every setting has values");
    }
}

#[cfg(test)]
mod view_tests {
    use super::*;

    #[test]
    fn the_simple_view_shows_a_few_full_pages_and_everything_shows_all() {
        let catalog = Catalog::load();
        let mut engine = Map::new();
        engine.insert("gameLanguage".into(), "ar".into());
        let count = |engine: &Map| -> usize {
            catalog.shown(engine).iter().map(|c| catalog.in_category(&c.id, engine).count()).sum()
        };
        assert_eq!(catalog.shown(&engine).len(), 1);
        assert_eq!(count(&engine), SIMPLE.len(), "every row of the short page is a setting");
        engine.insert("settingsView".into(), "all".into());
        assert_eq!(catalog.shown(&engine).len(), catalog.categories.len());
        assert_eq!(count(&engine), catalog.settings.len());
    }
}
