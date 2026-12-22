//! The launcher's screens: Home (the game, its art and its history),
//! Settings and Diagnostics, and the launch: the game's poster opening out
//! of its tile to fill the screen while the engine gets ready.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use egui::{Align2, Color32, Painter, Pos2, Rect, Sense, TextureHandle, Vec2, pos2, vec2};
use serde::{Deserialize, Serialize};

use crate::audio::{Audio, Sound, Track};
use crate::config::{self, Catalog, Map, Source, opt};
use crate::draw::{self as d, Icon, Weight};
use crate::game::{self, Playtime, Verify};
use crate::launch::{self, Event, Launch};
use crate::pad::{self, Nav, Pad};
use crate::paths::Paths;
use crate::text::{pick, t};

const MARGIN: f32 = 64.0;

#[derive(Default, Serialize, Deserialize)]
struct Prefs {
    muted: bool,
    arabic: bool,
}

struct ArtTex {
    splash: TextureHandle,
    blurred: TextureHandle,
    tile: Option<TextureHandle>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Settings,
    Diagnostics,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Zone {
    Tiles,
    Actions,
}

/// The home screen's tiles.
const TILES: usize = 4;
const T_GAME: usize = 0;
const T_SETTINGS: usize = 1;
const T_DIAG: usize = 2;
const T_FOLDER: usize = 3;

struct Progress {
    stage: String,
    percent: Option<f32>,
    detail: String,
}

pub struct App {
    /// The GEN-LARP logo, made at the first frame.
    logo: std::cell::OnceCell<TextureHandle>,
    paths: Arc<Paths>,
    catalog: Catalog,
    engine: Map,
    larp: Map,
    prefs: Prefs,

    folder: Option<PathBuf>,
    verify: Option<Verify>,
    verifying: Option<Receiver<Verify>>,
    art: Option<ArtTex>,
    art_rx: Option<Receiver<Option<game::Art>>>,
    playtime: Playtime,
    last_save: Option<u64>,

    page: Page,
    page_at: Instant,
    tile: usize,
    zone: Zone,
    action: usize,
    cat: usize,
    row: usize,
    in_list: bool,
    list_scroll: f32,
    diag: usize,

    launch: Option<Launch>,
    launch_at: Option<Instant>,
    launch_from: Rect,
    /// The game's window inside the launcher's, once the engine made it.
    embedded: isize,
    /// The game's own music started (its cover was in focus): it then
    /// stays on in the launcher.
    cover_on: bool,
    progress: Progress,
    rewarming: bool,

    toast: Option<(String, Color32, Instant)>,
    save_at: Option<Instant>,
    audio: Option<Audio>,
    pad: Pad,
    window: isize,
    /// When the game showed its first picture, while it runs.
    game_shown: Option<Instant>,
    started: Instant,
    last_pointer: Pos2,
    /// The launcher's start (the logo), while it plays.
    intro: Option<crate::intro::Intro>,
    updater: crate::update::Updater,
    update_told: bool,
    update_ask: bool,
    update_run: bool,
    update_asked: bool,
    kerosene: crate::update::Updater,
    kerosene_asked: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> App {
        crate::fonts::install(&cc.egui_ctx);
        let paths = Arc::new(Paths::new());
        let prefs: Prefs =
            std::fs::read_to_string(&paths.prefs).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        crate::text::set_arabic(prefs.arabic);
        let audio = Audio::new(&paths.assets, prefs.muted);
        // The start first (its own sound); the menu's music once it ends.
        let intro = Some(crate::intro::Intro::new());
        if let Some(a) = audio.as_ref()
            && !a.muted
        {
            a.play(Sound::Boot);
        }
        let mut app = App {
            catalog: Catalog::load(),
            engine: config::load_engine(&paths),
            larp: config::load_larp(&paths),
            playtime: game::load_playtime(&paths),
            last_save: game::last_save(&paths),
            prefs,
            folder: None,
            verify: None,
            verifying: None,
            art: None,
            art_rx: None,
            page: Page::Home,
            page_at: Instant::now(),
            tile: T_GAME,
            zone: Zone::Tiles,
            action: 0,
            cat: 0,
            row: 0,
            in_list: false,
            list_scroll: 0.0,
            diag: 0,
            launch: None,
            launch_at: None,
            launch_from: Rect::NOTHING,
            embedded: 0,
            cover_on: false,
            progress: Progress { stage: String::new(), percent: None, detail: String::new() },
            rewarming: false,
            toast: None,
            save_at: None,
            audio,
            pad: Pad::new(),
            window: 0,
            game_shown: None,
            logo: std::cell::OnceCell::new(),
            started: Instant::now(),
            last_pointer: Pos2::ZERO,
            intro,
            paths,
            updater: Default::default(),
            update_told: false,
            update_ask: false,
            update_run: false,
            update_asked: false,
            kerosene: Default::default(),
            kerosene_asked: false,
        };
        if opt(&app.engine, "autoUpdate", "on") == "on" {
            app.look_for_update(&cc.egui_ctx);
        }
        if let Some(folder) = game::find_folder(&app.paths) {
            app.set_folder(folder, &cc.egui_ctx);
        }
        app
    }

    fn sound(&self, s: Sound) {
        if let Some(a) = &self.audio {
            a.play(s);
        }
    }

    fn toast(&mut self, msg: impl Into<String>, color: Color32) {
        self.toast = Some((msg.into(), color, Instant::now()));
    }

    fn save_prefs(&self) {
        let _ = std::fs::create_dir_all(&self.paths.home);
        let _ = std::fs::write(&self.paths.prefs, serde_json::to_string(&self.prefs).unwrap_or_default());
    }

    fn set_folder(&mut self, folder: PathBuf, ctx: &egui::Context) {
        self.folder = Some(folder.clone());
        self.verify = None;
        self.art = None;
        let (tx, rx) = std::sync::mpsc::channel();
        let (paths, f, c) = (self.paths.clone(), folder.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(game::verify(&paths, &f));
            c.request_repaint();
        });
        self.verifying = Some(rx);
        let (tx, rx) = std::sync::mpsc::channel();
        let c = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(game::load_art(&folder));
            c.request_repaint();
        });
        self.art_rx = Some(rx);
    }

    fn choose_folder(&mut self, ctx: &egui::Context) {
        let mut dialog = rfd::FileDialog::new().set_title("Choose the GTA VI game folder");
        if let Some(f) = &self.folder {
            dialog = dialog.set_directory(f);
        }
        if let Some(picked) = dialog.pick_folder() {
            // The game found at or under the folder picked (the folder above
            // the game, or one with the exe whose data lies in a subfolder).
            if let Some(folder) = game::locate(&picked) {
                if folder != picked {
                    self.toast(format!("Found the game in {}", folder.display()), d::GOOD);
                }
                game::remember(&self.paths, &folder);
                self.set_folder(folder, ctx);
                self.sound(Sound::Select);
            } else {
                self.sound(Sound::Deny);
                self.toast(format!("That folder has no {}.", game::EXE), d::BAD);
            }
        }
    }

    /// Arabic chosen without Meerab's installer: the player shows where they saved it
    /// (معراب - تثبيت تعريب GTA VI.exe, downloaded from Meerab). Cancelled, the game stays
    /// in English.
    fn choose_arabic_installer(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("Choose Meerab's Arabic installer (معراب - تثبيت تعريب GTA VI.exe)")
            .add_filter("Meerab installer", &["exe"])
            .pick_file();
        match picked {
            Some(exe) => {
                self.engine.insert("arabicInstaller".to_owned(), exe.display().to_string());
                self.toast(t("Arabic is ready: it is applied when you press Play"), d::GOOD);
            }
            None => {
                self.engine.insert("gameLanguage".to_owned(), "en".to_owned());
                self.toast(t("Arabic needs Meerab's installer: download it, then choose Arabic again"), d::CYAN);
            }
        }
        self.mark_changed();
    }

    // === Updates and the player's own files ===

    fn look_for_update(&self, ctx: &egui::Context) {
        let ctx = ctx.clone();
        self.updater.begin(move || ctx.request_repaint());
    }

    /// The update row or button: starts the file that is ready, else looks for one.
    fn update_pressed(&mut self, ctx: &egui::Context) {
        use crate::update::State;
        match self.updater.state() {
            State::Ready { file, .. } if self.launch.is_none() => {
                self.flush_save();
                self.sound(Sound::Launch);
                match crate::update::install(&file, &self.paths.root) {
                    Ok(()) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                    Err(e) => self.toast(format!("{}: {e}", t("The update did not start")), d::BAD),
                }
            }
            State::Offered(_) => {
                self.sound(Sound::Select);
                self.update_ask = true;
            }
            State::Checking | State::Fetching { .. } | State::Ready { .. } => self.sound(Sound::Deny),
            State::Idle | State::Newest | State::Done | State::Failed => {
                self.sound(Sound::Select);
                self.look_for_update(ctx);
            }
        }
    }

    fn kerosene_pressed(&mut self, ctx: &egui::Context) {
        if self.launch.is_some() {
            return self.sound(Sound::Deny);
        }
        self.sound(Sound::Select);
        let ctx = ctx.clone();
        self.kerosene.begin_kerosene(self.paths.home.join("updates"), self.paths.root.join("mods"), move || ctx.request_repaint());
    }

    fn kerosene_text(&self) -> String {
        use crate::update::State;
        let there = self.paths.root.join("mods").join("Kerosene.asi").is_file();
        match self.kerosene.state() {
            State::Checking => t("Checking"),
            State::Fetching { percent, .. } => format!("{percent}%"),
            State::Failed => t("Try again"),
            _ if there => t("Installed"),
            _ => t("Download"),
        }
    }

    fn update_answer(&mut self, yes: bool, ctx: &egui::Context) {
        self.update_ask = false;
        self.sound(if yes { Sound::Select } else { Sound::Back });
        if yes {
            self.update_run = false;
            let c = ctx.clone();
            self.updater.accept(self.paths.home.join("updates"), move || c.request_repaint());
        }
    }

    /// Over every page: a newer version, and whether to take it.
    fn update_question(&mut self, ui: &mut egui::Ui, p: &Painter, screen: Rect) {
        let crate::update::State::Offered(offer) = self.updater.state() else { return };
        if !self.update_ask || self.launch.is_some() {
            return;
        }
        // Nothing under it is pressed.
        ui.interact(screen, egui::Id::unique("update-under"), Sense::click());
        p.rect_filled(screen, 0.0, Color32::from_black_alpha(170));
        let card = Rect::from_center_size(screen.center(), vec2(560.0, 230.0));
        p.rect_filled(card, d::radius(20.0), Color32::from_rgb(24, 20, 40));
        d::horizontal(p, Rect::from_min_size(card.left_top() + vec2(32.0, 0.0), vec2(card.width() - 64.0, 3.0)), d::PINK, d::CYAN);
        let title = format!("{} GEN-LARP {}", t("There is an update:"), offer.version);
        d::text(p, pos2(card.center().x, card.top() + 48.0), Align2::CENTER_CENTER, &title, 22.0, Weight::Semi, d::TEXT);
        let about = format!("{} ({} MB)", t("Download it now? The launcher updates and opens again."), offer.size.div_ceil(1 << 20));
        d::text(p, pos2(card.center().x, card.top() + 92.0), Align2::CENTER_CENTER, &about, 15.0, Weight::Regular, d::SUB);
        let ctx = ui.ctx().clone();
        for (yes, x, label) in [(true, -130.0, t("Download")), (false, 130.0, t("Later"))] {
            let r = Rect::from_center_size(pos2(card.center().x + x, card.bottom() - 58.0), vec2(230.0, 52.0));
            let hit = ui.interact(r, egui::Id::unique(("update-answer", yes)), Sense::click());
            let color = if yes { d::fade(d::PINK, if hit.hovered() { 1.0 } else { 0.85 }) } else { d::white(if hit.hovered() { 0.2 } else { 0.1 }) };
            p.rect_filled(r, d::radius(26.0), color);
            d::text(p, r.center(), Align2::CENTER_CENTER, &label, 17.0, Weight::Semi, d::TEXT);
            if hit.clicked() {
                self.update_answer(yes, &ctx);
            }
        }
    }

    fn update_text(&self) -> String {
        use crate::update::State;
        match self.updater.state() {
            State::Idle | State::Done => t("Check now"),
            State::Checking => t("Checking"),
            State::Newest => t("Up to date"),
            State::Offered(offer) => format!("{} {}", t("Update"), offer.version),
            State::Fetching { percent, .. } => format!("{percent}%"),
            State::Ready { version, .. } => format!("{} {version}", t("Install")),
            State::Failed => t("Try again"),
        }
    }

    fn neural_file(&self) -> PathBuf {
        self.paths.root.join("dlss5").join("nvngx_dlssnr.dll")
    }

    /// DLSS 5's model, the player's own copy: chosen here, put where the engine looks for it.
    fn choose_neural_file(&mut self) {
        let picked = rfd::FileDialog::new()
            .set_title("Choose your nvngx_dlssnr.dll")
            .add_filter("nvngx_dlssnr.dll", &["dll"])
            .pick_file();
        let Some(from) = picked else { return };
        let named = from.file_name().is_some_and(|n| n.eq_ignore_ascii_case("nvngx_dlssnr.dll"));
        let large = std::fs::metadata(&from).is_ok_and(|m| m.len() > 50 << 20);
        if !named || !large {
            self.sound(Sound::Deny);
            self.toast(t("That is not nvngx_dlssnr.dll"), d::BAD);
            return;
        }
        // NVIDIA's signed file and the one for older cards are looked for in places of their own.
        let signed = crate::update::model(&from) == Some(crate::update::Model::Signed);
        let to = if signed { self.paths.root.join("dlss").join("nvngx_dlssnr.dll") } else { self.neural_file() };
        if to == from {
            return self.toast(t("DLSS 5 is ready: turn it on in the row above"), d::GOOD);
        }
        // The engine's own name of the file goes too, so that the new one is taken.
        let old = self.paths.root.join("dlss-nr-compat").join("nvngx_dlssnr.dll");
        let part = to.with_extension("part");
        let put = std::fs::create_dir_all(to.parent().unwrap_or(&self.paths.root))
            .and_then(|()| std::fs::copy(&from, &part).map(|_| ()))
            .and_then(|()| std::fs::rename(&part, &to));
        match put {
            Ok(()) => {
                if !signed {
                    let _ = std::fs::remove_file(old);
                }
                self.sound(Sound::Select);
                self.toast(t("DLSS 5 is ready: turn it on in the row above"), d::GOOD);
            }
            Err(e) => {
                let _ = std::fs::remove_file(part);
                self.sound(Sound::Deny);
                self.toast(format!("{}: {e}", t("The file was not copied")), d::BAD);
            }
        }
    }

    /// What a row that is a button shows as its value.
    fn button_value(&self, key: &str) -> Option<String> {
        match key {
            "updateNow" => Some(self.update_text()),
            "keroseneMenu" => Some(self.kerosene_text()),
            "neuralFile" => Some(if self.neural_file().is_file() || self.paths.root.join("dlss").join("nvngx_dlssnr.dll").is_file() { t("Ready") } else { t("Choose file") }),
            _ => None,
        }
    }

    fn ready(&self) -> bool {
        self.verify.as_ref().is_some_and(|v| v.ready) && self.launch.is_none()
    }

    fn start(&mut self, ctx: &egui::Context, rewarm_only: bool) {
        if self.launch.is_some() {
            return;
        }
        let Some(folder) = self.folder.clone() else { return };
        if !rewarm_only && !self.ready() {
            self.sound(Sound::Deny);
            self.toast(t("Game files need attention"), d::WARN);
            return;
        }
        self.flush_save();
        if let Err(e) = config::save_engine(&self.paths, &self.engine).and_then(|()| config::save_larp(&self.paths, &self.larp)) {
            self.toast(format!("Settings were not saved: {e}"), d::BAD);
        }
        if self.window == 0 {
            self.window = launch::window_of(std::process::id()).unwrap_or(0);
        }
        self.sound(Sound::Launch);
        self.rewarming = rewarm_only;
        self.progress = Progress { stage: t("Starting"), percent: Some(0.02), detail: String::new() };
        self.launch_at = Some(Instant::now());
        self.embedded = 0;
        // The loading's music from the click until the game shows (the one
        // playing goes on if the player put none in).
        if let Some(a) = self.audio.as_mut()
            && a.has(Track::Shaders)
        {
            a.music(Some(Track::Shaders));
        }
        let summary = self.run_summary();
        let req = launch::Request { engine: self.engine.clone(), game_exe: folder.join(game::EXE), rewarm_only, window: self.window, summary };
        self.launch = Some(launch::start(self.paths.clone(), req, ctx.clone()));
    }

    /// What this run is started with, for the game's menu (its "This run"
    /// tab): "name=value" parts joined by "|". The quality preset is the one
    /// whose values all match the settings, else "Custom".
    fn run_summary(&self) -> String {
        let preset = self
            .active_preset()
            .and_then(|i| self.catalog.presets.get(i))
            .map_or_else(|| "Custom".to_owned(), |(_, p)| p.name_en.clone());
        let e = |k: &str, d: &str| config::opt(&self.engine, k, d);
        [
            ("Quality preset", preset),
            ("Console profile", e("console", "auto")),
            ("FG Unlocker", e("fgUnlocker", "on")),
            ("CPU cores", e("cores", "free")),
            ("Recording threads", e("recording_threads", "default")),
            ("Streaming budget", e("stream_budget", "default")),
            ("Button prompts", e("buttonPrompts", "auto")),
            ("Performance overlay", e("benchmarkOverlay", "off")),
        ]
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("|")
    }

    /// The music the launcher plays now: the loading's while the game is
    /// prepared, else the game's own once its cover was in focus, else the
    /// menu's.
    fn wanted_track(&self) -> Option<Track> {
        let a = self.audio.as_ref()?;
        if self.launch.is_some() {
            if self.game_shown.is_some() {
                return None;
            }
            if a.has(Track::Shaders) {
                return Some(Track::Shaders);
            }
        }
        Some(if self.cover_on && a.has(Track::Cover) { Track::Cover } else { Track::Menu })
    }

    fn mark_changed(&mut self) {
        self.save_at = Some(Instant::now());
    }

    /// The preset whose values all match the settings now, if one does.
    fn active_preset(&self) -> Option<usize> {
        // Every key any preset sets counts: what one leaves alone is at the
        // game's own value under it, not at another preset's.
        let keys = self.catalog.preset_keys();
        self.catalog.presets.iter().position(|(_, p)| {
            let larp = p.larp();
            keys.iter().all(|k| config::opt(&self.larp, k, "default") == larp.get(k).map_or("default", String::as_str))
                && p.engine().iter().all(|(k, v)| config::opt(&self.engine, k, "default") == *v)
        })
    }

    /// The settings' category in focus; none on the first page, the
    /// quality presets.
    fn category(&self) -> Option<&config::Category> {
        self.cat.checked_sub(1).and_then(|i| self.catalog.shown(&self.engine).get(i))
    }

    fn flush_save(&mut self) {
        if self.save_at.take().is_some() {
            let r = config::save_engine(&self.paths, &self.engine).and_then(|()| config::save_larp(&self.paths, &self.larp));
            if let Err(e) = r {
                self.toast(format!("Settings were not saved: {e}"), d::BAD);
            }
        }
    }

    fn go(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.page_at = Instant::now();
            self.in_list = false;
        }
    }

    // === Input ===

    fn nav(&mut self, nav: Nav, ctx: &egui::Context) {
        if self.update_ask {
            match nav {
                Nav::Accept => self.update_answer(true, ctx),
                Nav::Back => self.update_answer(false, ctx),
                _ => {}
            }
            return;
        }
        // While the game is prepared the launcher stays usable; B on the
        // loading Play button cancels it.
        if let Some(l) = &self.launch {
            let on_play = self.page == Page::Home && self.tile == T_GAME && self.zone == Zone::Actions && self.action == 0;
            if nav == Nav::Back && on_play {
                l.cancel.store(true, Ordering::Relaxed);
                self.sound(Sound::Back);
                return;
            }
            if self.game_shown.is_some() {
                return;
            }
        }
        match self.page {
            Page::Home => self.nav_home(nav, ctx),
            Page::Settings => self.nav_settings(nav),
            Page::Diagnostics => self.nav_diag(nav, ctx),
        }
    }

    fn actions(&self) -> usize {
        if self.tile == T_GAME && self.folder.is_some() { 2 } else { 1 }
    }

    fn nav_home(&mut self, nav: Nav, ctx: &egui::Context) {
        match (self.zone, nav) {
            (Zone::Tiles, Nav::Left | Nav::PrevTab) if self.tile > 0 => {
                self.tile -= 1;
                self.sound(Sound::Move);
            }
            (Zone::Tiles, Nav::Right | Nav::NextTab) if self.tile + 1 < TILES => {
                self.tile += 1;
                self.sound(Sound::Move);
            }
            (Zone::Tiles, Nav::Down) => {
                self.zone = Zone::Actions;
                self.action = 0;
                self.sound(Sound::Move);
            }
            (Zone::Tiles, Nav::Accept) => self.activate(0, ctx),
            (Zone::Actions, Nav::Up | Nav::Back) => {
                self.zone = Zone::Tiles;
                self.sound(Sound::Move);
            }
            (Zone::Actions, Nav::Left) if self.action > 0 => {
                self.action -= 1;
                self.sound(Sound::Move);
            }
            (Zone::Actions, Nav::Right) if self.action + 1 < self.actions() => {
                self.action += 1;
                self.sound(Sound::Move);
            }
            (Zone::Actions, Nav::Accept) => self.activate(self.action, ctx),
            (_, Nav::Options) => {
                self.sound(Sound::Select);
                self.go(Page::Settings);
            }
            _ => {}
        }
    }

    /// The home screen's action `i` for the tile in focus.
    fn activate(&mut self, i: usize, ctx: &egui::Context) {
        match (self.tile, i) {
            (T_GAME, 0) if self.folder.is_some() => self.start(ctx, false),
            (T_GAME, 1) | (T_SETTINGS, _) => {
                self.sound(Sound::Select);
                self.go(Page::Settings);
            }
            (T_DIAG, _) => {
                self.sound(Sound::Select);
                self.go(Page::Diagnostics);
            }
            _ => self.choose_folder(ctx),
        }
    }

    /// The rows of the settings' category in focus.
    fn rows(&self) -> usize {
        match self.category() {
            Some(c) => self.catalog.in_category(&c.id, &self.engine).count(),
            None => self.catalog.presets.len() + 1,
        }
    }

    fn nav_settings(&mut self, nav: Nav) {
        let cats = self.catalog.shown(&self.engine).len() + 1;
        if !self.in_list {
            match nav {
                Nav::Up if self.cat > 0 => {
                    self.cat -= 1;
                    self.row = 0;
                    self.sound(Sound::Move);
                }
                Nav::Down if self.cat + 1 < cats => {
                    self.cat += 1;
                    self.row = 0;
                    self.sound(Sound::Move);
                }
                Nav::Right | Nav::Accept => {
                    self.in_list = true;
                    self.sound(Sound::Move);
                }
                Nav::Back => {
                    self.sound(Sound::Back);
                    self.flush_save();
                    self.go(Page::Home);
                }
                Nav::PrevTab | Nav::NextTab => self.nav_tab(nav),
                _ => {}
            }
            return;
        }
        let rows = self.rows();
        match nav {
            Nav::Up if self.row > 0 => {
                self.row -= 1;
                self.sound(Sound::Move);
            }
            Nav::Down if self.row + 1 < rows => {
                self.row += 1;
                self.sound(Sound::Move);
            }
            Nav::Left | Nav::Right | Nav::Accept if self.cat > 0 => {
                if nav == Nav::Left && self.row == usize::MAX {
                    return;
                }
                self.step_setting(if nav == Nav::Left { -1 } else { 1 });
            }
            Nav::Accept => self.apply_preset(self.row),
            Nav::Left | Nav::Back => {
                self.in_list = false;
                self.sound(Sound::Back);
            }
            Nav::PrevTab | Nav::NextTab => self.nav_tab(nav),
            _ => {}
        }
    }

    fn nav_tab(&mut self, nav: Nav) {
        let cats = self.catalog.shown(&self.engine).len() + 1;
        self.cat = if nav == Nav::PrevTab { (self.cat + cats - 1) % cats } else { (self.cat + 1) % cats };
        self.row = 0;
        self.sound(Sound::Move);
    }

    fn step_setting(&mut self, step: i32) {
        let Some(c) = self.category() else { return };
        let Some(key) = self.catalog.in_category(&c.id, &self.engine).nth(self.row).map(|s| s.key.clone()) else { return };
        match key.as_str() {
            "updateNow" => return self.update_asked = true,
            "keroseneMenu" => return self.kerosene_asked = true,
            "neuralFile" => return self.choose_neural_file(),
            _ => {}
        }
        if let Some(s) = self.catalog.settings.iter().find(|s| s.key == key) {
            s.step(&mut self.engine, &mut self.larp, step);
        }
        if key == "settingsView" {
            // The pages changed: stay on the row that changed them.
            let at = self.catalog.shown(&self.engine).iter().enumerate().find_map(|(i, c)| {
                self.catalog.in_category(&c.id, &self.engine).position(|s| s.key == key).map(|row| (i + 1, row))
            });
            (self.cat, self.row) = at.unwrap_or((0, 0));
        }
        if key == "gameLanguage" {
            self.row = self.row.min(self.rows().saturating_sub(1));
            if config::opt(&self.engine, "gameLanguage", "en") == "ar" && launch::arabic_installer(&self.paths, &self.engine).is_none() {
                self.choose_arabic_installer();
            }
        }
        self.sound(Sound::Tick);
        self.mark_changed();
    }

    fn apply_preset(&mut self, i: usize) {
        if let Some((_, preset)) = self.catalog.presets.get(i) {
            let (engine, larp) = (preset.engine(), preset.larp());
            let msg = pick(&format!("Preset applied: {}", preset.name_en), &format!("تم تطبيق: {}", preset.name_ar));
            self.engine.extend(engine);
            // Only what the presets set is replaced: the player's resolution,
            // frame rate, frame generation, DLSS 5, filter and the rest stay.
            let set: std::collections::BTreeSet<String> =
                self.catalog.preset_keys();
            self.larp.retain(|k, _| !set.contains(k));
            self.larp.extend(larp);
            self.mark_changed();
            self.flush_save();
            self.sound(Sound::Select);
            self.toast(msg, d::GOOD);
        } else {
            match config::restore_saved(&self.paths) {
                Ok(true) => {
                    self.larp = config::load_larp(&self.paths);
                    self.sound(Sound::Select);
                    self.toast(pick("Your saved setup is back.", "تمت استعادة إعداداتك."), d::GOOD);
                }
                Ok(false) => {
                    self.sound(Sound::Deny);
                    self.toast(pick("There is no saved setup yet.", "لا توجد إعدادات محفوظة بعد."), d::WARN);
                }
                Err(e) => self.toast(e.to_string(), d::BAD),
            }
        }
    }

    const DIAG: [(Icon, &'static str); 7] = [
        (Icon::Log, "Open latest log"),
        (Icon::Report, "Open run report"),
        (Icon::Keys, "Edit keyboard & mouse controls"),
        (Icon::Rebuild, "Rebuild shader cache"),
        (Icon::Folder, "Open game folder"),
        (Icon::Folder, "Open GEN-LARP data folder"),
        (Icon::Check, "Check game files again"),
    ];

    fn nav_diag(&mut self, nav: Nav, ctx: &egui::Context) {
        match nav {
            Nav::Up if self.diag > 0 => {
                self.diag -= 1;
                self.sound(Sound::Move);
            }
            Nav::Down if self.diag + 1 < Self::DIAG.len() => {
                self.diag += 1;
                self.sound(Sound::Move);
            }
            Nav::Accept => self.diag_action(self.diag, ctx),
            Nav::Back | Nav::Left => {
                self.sound(Sound::Back);
                self.go(Page::Home);
            }
            _ => {}
        }
    }

    fn diag_action(&mut self, i: usize, ctx: &egui::Context) {
        let p = self.paths.clone();
        let open_file = |app: &mut App, path: PathBuf| {
            if path.exists() {
                app.sound(Sound::Select);
                launch::open(&path);
            } else {
                app.sound(Sound::Deny);
                app.toast(format!("Not found: {}", path.display()), d::WARN);
            }
        };
        match i {
            0 => open_file(self, p.logs.join("play.log")),
            1 => open_file(self, p.study.join("game_scarlett_master-run.md")),
            2 => {
                let ini = p.root.join("controls.ini");
                let example = p.root.join("controls.example.ini");
                if !ini.exists() && example.exists() {
                    let _ = std::fs::copy(&example, &ini);
                }
                if ini.exists() {
                    self.sound(Sound::Select);
                    let _ = std::process::Command::new("notepad.exe").arg(&ini).spawn();
                } else {
                    open_file(self, ini);
                }
            }
            3 => self.start(ctx, true),
            4 => match self.folder.clone() {
                Some(f) => open_file(self, f),
                None => self.choose_folder(ctx),
            },
            5 => {
                let _ = std::fs::create_dir_all(&p.home);
                open_file(self, p.home.clone());
            }
            _ => {
                if let Some(f) = self.folder.clone() {
                    self.sound(Sound::Select);
                    self.set_folder(f, ctx);
                }
            }
        }
    }

    // === Each frame ===

    fn poll(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.verifying
            && let Ok(v) = rx.try_recv()
        {
            self.verify = Some(v);
            self.verifying = None;
        }
        if let Some(rx) = &self.art_rx
            && let Ok(art) = rx.try_recv()
        {
            self.art = art.map(|a| ArtTex {
                splash: ctx.load_texture("splash", a.splash, egui::TextureOptions::LINEAR),
                blurred: ctx.load_texture("blurred", a.blurred, egui::TextureOptions::LINEAR),
                tile: a.tile.map(|t| ctx.load_texture("tile", t, egui::TextureOptions::LINEAR)),
            });
            self.art_rx = None;
        }
        let mut done = None;
        if let Some(l) = &self.launch {
            while let Ok(e) = l.events.try_recv() {
                match e {
                    Event::Progress { stage, percent, detail } => {
                        self.progress = Progress { stage: t(&stage), percent, detail };
                    }
                    Event::Shaders => {
                        if let Some(a) = self.audio.as_mut()
                            && a.has(Track::Shaders)
                        {
                            a.music(Some(Track::Shaders));
                        }
                    }
                    Event::Embedded(h) => self.embedded = h,
                    Event::Shown => {
                        self.game_shown = Some(Instant::now());
                        if let Some(a) = self.audio.as_mut() {
                            a.music(None);
                        }
                        l.quiet.store(true, Ordering::Release);
                    }
                    Event::Done { message, failed, close } => done = Some((message, failed, close)),
                }
            }
        }
        if let Some((message, failed, close)) = done {
            self.launch = None;
            self.game_shown = None;
            self.launch_at = None;
            self.embedded = 0;
            if close {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                return;
            }
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(opt(&self.engine, "forgeFullscreen", "off") == "on"));
            self.playtime = game::load_playtime(&self.paths);
            self.last_save = game::last_save(&self.paths);
            self.engine = config::load_engine(&self.paths);
            self.larp = config::load_larp(&self.paths);
            let track = self.wanted_track();
            if let Some(a) = self.audio.as_mut() {
                a.music(track);
            }
            self.sound(if failed { Sound::Deny } else { Sound::Back });
            self.toast(message, if failed { d::BAD } else { d::SUB });
        }
        if self.save_at.is_some_and(|t| t.elapsed() > Duration::from_millis(400)) {
            self.flush_save();
        }
        if std::mem::take(&mut self.update_asked) {
            self.update_pressed(ctx);
        }
        if std::mem::take(&mut self.kerosene_asked) {
            self.kerosene_pressed(ctx);
        }
        if self.launch.is_none() {
            use crate::update::State;
            match self.updater.state() {
                // Asked once by itself, then from the button above and the settings.
                State::Offered(_) if !self.update_told => {
                    self.update_told = true;
                    self.update_ask = true;
                }
                // The player said yes: it goes on by itself.
                State::Ready { .. } if !self.update_run => {
                    self.update_run = true;
                    self.update_pressed(ctx);
                }
                _ => {}
            }
        }
    }
}

/// How long the launcher fades to black before the game shows inside it.
pub const GAME_FADE: Duration = Duration::from_millis(900);

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll(&ctx);
        if self.intro.is_some() {
            self.intro_frame(ui, &ctx);
            return;
        }
        // The pad is the game's while it runs, and while the launcher is not
        // the window in front: B there must never stop the game.
        let pad_moves = self.pad.poll();
        let ours = self.game_shown.is_none() && launch::in_front(self.window);
        let moves: Vec<Nav> = if ours { pad_moves } else { Vec::new() }.into_iter().chain(pad::keys(&ctx)).collect();
        for m in moves {
            self.nav(m, &ctx);
        }
        // Alt+Enter: the launcher's window goes full screen, or back. While
        // the game is inside, `launch.rs` does it (the game has the keyboard).
        if self.game_shown.is_none() && ctx.input(|i| i.modifiers.alt && i.key_pressed(egui::Key::Enter)) {
            let full = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(!full));
        }
        let screen = ctx.content_rect();
        let painter = ui.painter().clone();
        let pointer = ctx.input(|i| i.pointer.hover_pos()).unwrap_or(self.last_pointer);
        let moved = pointer != self.last_pointer;
        self.last_pointer = pointer;

        self.background(&painter, screen, &ctx);
        match self.page {
            Page::Home => self.home(ui, &painter, screen, moved),
            Page::Settings => self.settings(ui, &painter, screen, moved),
            Page::Diagnostics => self.diagnostics(ui, &painter, screen, moved),
        }
        self.top_bar(ui, &painter, screen);
        self.hints(&painter, screen);
        self.update_question(ui, &painter, screen);
        self.toast_view(&painter, screen);
        self.cover_music();
        if let Some(since) = self.game_shown {
            // As a console goes into a game: the home fades to black, then the
            // game shows in this same window (`launch.rs` sizes it in).
            let t = (since.elapsed().as_secs_f32() / GAME_FADE.as_secs_f32()).min(1.0);
            let a = t * t * (3.0 - 2.0 * t);
            painter.rect_filled(screen, 0.0, egui::Color32::from_black_alpha((a * 255.0) as u8));
            // The game is inside: it has the keyboard, and the launcher under
            // it draws seldom, leaving the GPU to the game.
            launch::focus_game(self.window, self.embedded);
            ctx.request_repaint_after(Duration::from_millis(if t < 1.0 { 16 } else { 250 }));
        } else {
            ctx.request_repaint_after(Duration::from_millis(16));
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.flush_save();
        if let Some(l) = &self.launch {
            l.cancel.store(true, Ordering::Relaxed);
        }
    }
}

// === Drawing ===

impl App {
    /// A frame of the start: the launcher's background drawn under it (so it
    /// is there as the logo fades out), any key, click or button skipping it.
    fn intro_frame(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let screen = ctx.content_rect();
        let painter = ui.painter().clone();
        let skip = !self.pad.poll().is_empty()
            || !crate::pad::keys(ctx).is_empty()
            || ctx.input(|i| i.pointer.any_pressed() || i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. })));
        if skip {
            self.intro.as_mut().unwrap().skip();
        }
        // Under it: the launcher's background, as it will show.
        self.background(&painter, screen, ctx);
        let intro = self.intro.as_mut().unwrap();
        intro.paint(ctx, &painter, screen);
        if intro.finished() {
            self.intro = None;
            self.page_at = Instant::now();
            let track = self.wanted_track();
            if let Some(a) = self.audio.as_mut() {
                a.music(track);
            }
        }
    }

    /// The game's own music starts once its cover is in focus (moved to or
    /// hovered), and then stays on.
    fn cover_music(&mut self) {
        if self.cover_on || self.page != Page::Home || self.tile != T_GAME || self.folder.is_none() || self.intro.is_some() {
            return;
        }
        let Some(a) = self.audio.as_ref() else { return };
        if !a.has(Track::Cover) {
            return;
        }
        self.cover_on = true;
        let track = self.wanted_track();
        if let Some(a) = self.audio.as_mut() {
            a.music(track);
        }
    }

    fn behind(&self, screen: Rect) -> Option<(egui::TextureId, Rect, Rect)> {
        self.art.as_ref().map(|a| (a.blurred.id(), screen, d::cover_uv(a.blurred.resolution_vec2(), screen, 1.0)))
    }

    /// The page's fade-in, 0 to 1.
    fn enter(&self) -> f32 {
        d::ease_out(self.page_at.elapsed().as_secs_f32() / 0.35)
    }

    fn background(&self, p: &Painter, screen: Rect, ctx: &egui::Context) {
        p.rect_filled(screen, 0.0, d::NIGHT);
        let t = self.started.elapsed().as_secs_f32();
        let home_game = self.page == Page::Home && self.tile == T_GAME;
        let sharp = ctx.animate_value_with_time(egui::Id::unique("sharp-bg"), if home_game { 1.0 } else { 0.0 }, 0.6);
        match &self.art {
            Some(a) => {
                // A slow drift in and out, like a console's home screen.
                let zoom = 1.04 + 0.04 * (t * 0.05).sin().abs();
                let pan = vec2((t * 0.031).sin() * 0.008, (t * 0.023).cos() * 0.006);
                let uv = d::cover_uv(a.splash.resolution_vec2(), screen, zoom).translate(pan);
                p.image(a.blurred.id(), screen, d::cover_uv(a.blurred.resolution_vec2(), screen, 1.0), Color32::WHITE);
                p.image(a.splash.id(), screen, uv, d::white(sharp));
                p.rect_filled(screen, 0.0, d::black(0.35 + 0.30 * (1.0 - sharp)));
            }
            None => {
                let w = screen.width();
                d::glow(p, pos2(screen.left() + w * 0.18, screen.bottom() - 80.0), w * 0.55, d::fade(d::PINK, 0.20));
                d::glow(p, pos2(screen.right() - w * 0.1, screen.top() + 120.0), w * 0.5, d::fade(d::CYAN, 0.14));
            }
        }
        // Darken where the words go: the left, the bottom and the top.
        d::horizontal(p, screen, d::black(0.78), Color32::TRANSPARENT);
        let bottom = Rect::from_min_max(pos2(screen.left(), screen.bottom() - screen.height() * 0.55), screen.max);
        d::vertical(p, bottom, Color32::TRANSPARENT, d::black(0.88));
        let top = Rect::from_min_max(screen.min, pos2(screen.right(), screen.top() + 200.0));
        d::vertical(p, top, d::black(0.55), Color32::TRANSPARENT);
    }

    fn top_bar(&mut self, ui: &mut egui::Ui, p: &Painter, screen: Rect) {
        let y = screen.top() + 44.0;
        let x = screen.left() + MARGIN;
        // The brand: the logo, then GEN-LARP with its neon line.
        let x = x + self.paint_logo(ui.ctx(), p, pos2(x, y), 1.0);
        let r = d::spaced(p, pos2(x, y), Align2::LEFT_CENTER, "GEN-LARP", 19.0, Weight::Semi, d::TEXT, 4.0);
        let line = Rect::from_min_size(pos2(r.left(), r.bottom() + 5.0), vec2(r.width(), 2.5));
        d::horizontal(p, line, d::PINK, d::CYAN);
        let page = match self.page {
            Page::Home => None,
            Page::Settings => Some(t("Settings")),
            Page::Diagnostics => Some(t("Diagnostics")),
        };
        if let Some(name) = page {
            d::text(p, pos2(r.right() + 22.0, y), Align2::LEFT_CENTER, "/", 19.0, Weight::Light, d::DIM);
            d::text(p, pos2(r.right() + 40.0, y), Align2::LEFT_CENTER, &name, 19.0, Weight::Light, d::SUB);
        }

        // Right: clock, controller, music, language.
        let mut rx = screen.right() - MARGIN;
        let (_, _, _, h, m) = game::local(game::now());
        let clock = d::text(p, pos2(rx, y), Align2::RIGHT_CENTER, &format!("{h:02}:{m:02}"), 22.0, Weight::Light, d::TEXT);
        rx = clock.left() - 26.0;
        if self.pad.connected {
            let r = Rect::from_center_size(pos2(rx - 14.0, y), vec2(30.0, 30.0));
            d::icon(p, r, Icon::Pad, d::TEXT);
            rx = r.left() - 18.0;
        }
        let music = Rect::from_center_size(pos2(rx - 18.0, y), vec2(36.0, 36.0));
        let resp = ui.interact(music, egui::Id::unique("music"), Sense::click());
        if resp.hovered() {
            p.circle_filled(music.center(), 18.0, d::white(0.12));
        }
        d::icon(p, music.shrink(7.0), Icon::Note, if self.prefs.muted { d::DIM } else { d::TEXT });
        if self.prefs.muted {
            p.line_segment([music.left_top() + vec2(9.0, 9.0), music.right_bottom() - vec2(9.0, 9.0)], egui::Stroke::new(2.0, d::DIM));
        }
        if resp.clicked() {
            self.prefs.muted = !self.prefs.muted;
            if let Some(a) = self.audio.as_mut() {
                a.muted = self.prefs.muted;
            }
            let track = if self.prefs.muted { None } else { self.wanted_track() };
            if let Some(a) = self.audio.as_mut() {
                a.music(track);
            }
            self.save_prefs();
            self.sound(Sound::Tick);
        }
        let label = if self.prefs.arabic { "English".to_owned() } else { crate::text::shape("العربية") };
        let w = d::text_width(p, &label, 15.0, Weight::Regular) + 28.0;
        let lang = Rect::from_center_size(pos2(music.left() - 16.0 - w / 2.0, y), vec2(w, 34.0));
        let resp = ui.interact(lang, egui::Id::unique("lang"), Sense::click());
        p.rect_stroke(lang, d::radius(17.0), egui::Stroke::new(1.0, d::white(if resp.hovered() { 0.6 } else { 0.25 })), egui::StrokeKind::Inside);
        d::text(p, lang.center(), Align2::CENTER_CENTER, &label, 15.0, Weight::Regular, d::TEXT);
        if self.launch.is_none() && matches!(self.updater.state(), crate::update::State::Offered(_) | crate::update::State::Fetching { .. }) {
            let label = self.update_text();
            let w = d::text_width(p, &label, 15.0, Weight::Semi) + 32.0;
            let r = Rect::from_center_size(pos2(lang.left() - 16.0 - w / 2.0, y), vec2(w, 34.0));
            let hit = ui.interact(r, egui::Id::unique("update"), Sense::click());
            p.rect_filled(r, d::radius(17.0), d::fade(d::PINK, if hit.hovered() { 1.0 } else { 0.8 }));
            d::text(p, r.center(), Align2::CENTER_CENTER, &label, 15.0, Weight::Semi, d::TEXT);
            self.update_asked |= hit.clicked();
        }
        if resp.clicked() {
            self.prefs.arabic = !self.prefs.arabic;
            crate::text::set_arabic(self.prefs.arabic);
            self.save_prefs();
            self.sound(Sound::Tick);
        }
    }

    fn tile_name(&self, i: usize) -> String {
        match i {
            T_GAME => "Grand Theft Auto VI".to_owned(),
            T_SETTINGS => t("Settings"),
            T_DIAG => t("Diagnostics"),
            _ => t("Game folder"),
        }
    }

    fn home(&mut self, ui: &mut egui::Ui, p: &Painter, screen: Rect, moved: bool) {
        let ctx = ui.ctx().clone();
        let enter = self.enter();
        let lift = (1.0 - enter) * 16.0;
        let behind = self.behind(screen);

        // The row of tiles; the one in focus grows and is named beside it.
        let y = screen.top() + 104.0 + lift;
        let mut x = screen.left() + MARGIN;
        for i in 0..TILES {
            let focus = ctx.animate_value_with_time(egui::Id::unique(("tile", i)), if self.tile == i { 1.0 } else { 0.0 }, 0.22);
            let size = 92.0 + 40.0 * focus;
            let rect = Rect::from_min_size(pos2(x, y), vec2(size, size));
            let resp = ui.interact(rect, egui::Id::unique(("tile-hit", i)), Sense::click());
            if resp.hovered() && moved && self.tile != i {
                self.tile = i;
                self.zone = Zone::Tiles;
                self.sound(Sound::Move);
            }
            if resp.clicked() {
                self.tile = i;
                self.activate(0, &ctx);
            }
            d::shadow(p, rect, 18.0, 0.4 + 0.6 * focus);
            let art = self.art.as_ref().and_then(|a| a.tile.as_ref());
            match (i, art) {
                (T_GAME, Some(tex)) => {
                    p.add(egui::Shape::Rect(
                        egui::epaint::RectShape::filled(rect, d::radius(18.0), d::white(enter)).with_texture(tex.id(), Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0))),
                    ));
                    if self.launch_at.is_none() {
                        self.launch_from = rect;
                    }
                }
                _ => {
                    d::glass(p, rect, 18.0, behind, enter);
                    let ic = match i {
                        T_GAME => Icon::Pad,
                        T_SETTINGS => Icon::Gear,
                        T_DIAG => Icon::Pulse,
                        _ => Icon::Folder,
                    };
                    d::icon(p, Rect::from_center_size(rect.center(), vec2(size * 0.42, size * 0.42)), ic, d::white(0.7 + 0.3 * focus));
                    if i == T_GAME {
                        self.launch_from = rect;
                    }
                }
            }
            let ring = if self.zone == Zone::Tiles { focus } else { focus * 0.0 };
            d::ring(p, rect, 18.0, ring * enter);
            x = rect.right() + 18.0;
            if focus > 0.01 {
                let name = self.tile_name(i);
                let w = d::text_width(p, &name, 22.0, Weight::Regular);
                d::text(p, pos2(x + 6.0, rect.center().y), Align2::LEFT_CENTER, &name, 22.0, Weight::Regular, d::white(focus * enter));
                x += (w + 34.0) * focus;
            }
        }

        // The tile's hero: what it is, and what can be done.
        let hero_y = (screen.top() + screen.height() * 0.42).max(y + 190.0) + lift;
        let left = screen.left() + MARGIN;
        let (title, sub): (String, String) = match self.tile {
            T_GAME if self.folder.is_some() => {
                ("Grand Theft Auto VI".into(), format!("{}  ·  {}", t("Xbox Series version"), t("Runs on the GEN-LARP engine")))
            }
            T_GAME => ("Grand Theft Auto VI".into(), t("No game folder yet")),
            T_SETTINGS => (t("Settings"), t("All engine and picture options")),
            T_DIAG => (t("Diagnostics"), t("Logs, reports and the shader cache")),
            _ => (
                t("Game folder"),
                self.folder.as_ref().map_or_else(|| t("Pick the folder with game_scarlett_master.exe"), |f| f.display().to_string()),
            ),
        };
        d::text(p, pos2(left, hero_y), Align2::LEFT_TOP, &title, 58.0, Weight::Light, d::white(enter));
        d::text(p, pos2(left + 2.0, hero_y + 80.0), Align2::LEFT_TOP, &sub, 18.0, Weight::Regular, d::fade(d::SUB, enter));

        // Buttons.
        let by = hero_y + 130.0;
        let primary = match self.tile {
            T_GAME if self.folder.is_some() => t("Play"),
            T_GAME => t("Choose game folder"),
            T_FOLDER => t("Change game folder"),
            _ => t("Open"),
        };
        let with_icon = self.tile == T_GAME && self.folder.is_some();
        let label_w = d::text_width(p, &primary, 21.0, Weight::Semi);
        let content_w = label_w + if with_icon { 30.0 } else { 0.0 };
        let pw = (content_w + 88.0).max(200.0);
        let loading = ctx.animate_value_with_time(
            egui::Id::unique("play-loading"),
            if self.launch.is_some() && self.tile == T_GAME { 1.0 } else { 0.0 },
            0.45,
        );
        let loading = d::ease_in_out(loading);
        let pw = pw + (440.0 - pw).max(0.0) * loading;
        let play = Rect::from_min_size(pos2(left, by), vec2(pw, 58.0));
        let focus0 = ctx.animate_value_with_time(egui::Id::unique("act0"), if self.zone == Zone::Actions && self.action == 0 { 1.0 } else { 0.0 }, 0.18);
        let play_ok = self.tile != T_GAME || self.folder.is_none() || self.ready();
        let resp = ui.interact(play, egui::Id::unique("play"), Sense::click());
        if resp.hovered() && moved && !(self.zone == Zone::Actions && self.action == 0) {
            self.zone = Zone::Actions;
            self.action = 0;
            self.sound(Sound::Move);
        }
        if resp.clicked() {
            self.activate(0, &ctx);
        }
        let grow = play.expand(3.0 * focus0);
        d::shadow(p, grow, 29.0, 0.8);
        let idle = 1.0 - loading;
        if idle > 0.001 {
            let fill = if play_ok || self.launch.is_some() { d::white(enter * idle) } else { d::white(0.35 * enter * idle) };
            p.rect_filled(grow, d::radius(29.0 + 3.0 * focus0), fill);
            // The icon and the word as one group, in the middle of the button.
            let start = grow.center().x - content_w / 2.0;
            let ink = d::fade(d::NIGHT, idle);
            if with_icon {
                d::icon(p, Rect::from_center_size(pos2(start + 9.0, grow.center().y), vec2(22.0, 22.0)), Icon::Play, ink);
            }
            let tx = start + if with_icon { 30.0 } else { 0.0 };
            d::text_mid(p, pos2(tx, grow.center().y), Align2::LEFT_CENTER, &primary, 21.0, Weight::Semi, ink);
        }
        if loading > 0.001 {
            self.play_loading(p, grow, 29.0 + 3.0 * focus0, loading * enter, focus0 > 0.5);
        }
        d::ring(p, grow, 29.0, focus0 * enter);
        let mut status_x = play.right() + 28.0;
        if self.actions() > 1 {
            let more = Rect::from_min_size(pos2(play.right() + 18.0, by), vec2(58.0, 58.0));
            let focus1 = ctx.animate_value_with_time(egui::Id::unique("act1"), if self.zone == Zone::Actions && self.action == 1 { 1.0 } else { 0.0 }, 0.18);
            let resp = ui.interact(more, egui::Id::unique("more"), Sense::click());
            if resp.hovered() && moved && !(self.zone == Zone::Actions && self.action == 1) {
                self.zone = Zone::Actions;
                self.action = 1;
                self.sound(Sound::Move);
            }
            if resp.clicked() {
                self.activate(1, &ctx);
            }
            d::glass(p, more, 29.0, behind, enter);
            d::icon(p, more.shrink(14.0), Icon::Dots, d::white(enter));
            d::ring(p, more, 29.0, focus1 * enter);
            status_x = more.right() + 28.0;
        }
        if self.tile == T_GAME && self.folder.is_some() {
            let (dot, words) = match &self.verify {
                None => (d::SUB, t("Checking game files")),
                Some(v) if v.ready => (d::GOOD, t("Ready to play")),
                Some(v) => (d::WARN, format!("{}  ·  {}", t("Game files need attention"), v.report)),
            };
            p.circle_filled(pos2(status_x + 5.0, by + 29.0), 5.0, d::fade(dot, enter));
            d::text(p, pos2(status_x + 20.0, by + 29.0), Align2::LEFT_CENTER, &words, 16.0, Weight::Regular, d::fade(d::SUB, enter));
        }

        // The game's cards: its history and this engine's setup.
        let show_cards = ctx.animate_value_with_time(egui::Id::unique("cards"), if self.tile == T_GAME { 1.0 } else { 0.0 }, 0.3) * enter;
        if show_cards > 0.01 {
            let card_h = 118.0;
            let cy = (screen.bottom() - 96.0 - card_h).max(by + 90.0) + (1.0 - show_cards) * 20.0;
            let upscaler = opt(&self.larp, "upscaler", "dlss").to_uppercase();
            let mode = opt(&self.larp, "upscaler_mode", "");
            let fg = opt(&self.larp, "frame_generation", "off");
            let console = match opt(&self.engine, "console", "auto").as_str() {
                "series-s" => "Series S".to_owned(),
                "series-x" => "Series X".to_owned(),
                _ => "Auto".to_owned(),
            };
            let cards: Vec<(String, String, String)> = vec![
                (
                    t("Play time"),
                    game::duration(self.playtime.seconds),
                    format!("{} {}", self.playtime.sessions, t("sessions")),
                ),
                (
                    t("Last played"),
                    if self.playtime.last_played > 0 { game::when(self.playtime.last_played) } else { t("Never") },
                    String::new(),
                ),
                (t("Last save"), self.last_save.map_or_else(|| t("Never"), game::when), String::new()),
                (
                    t("Profile"),
                    format!("{upscaler} {mode}").trim().to_owned(),
                    format!("{console}  ·  FG {fg}"),
                ),
            ];
            let avail = screen.width() - 2.0 * MARGIN;
            let n = cards.len() as f32;
            let w = ((avail - 16.0 * (n - 1.0)) / n).min(260.0);
            for (i, (cap, big, small)) in cards.iter().enumerate() {
                let r = Rect::from_min_size(pos2(left + i as f32 * (w + 16.0), cy), vec2(w, card_h));
                d::glass(p, r, 16.0, behind, show_cards);
                d::text(p, r.left_top() + vec2(20.0, 18.0), Align2::LEFT_TOP, cap, 14.0, Weight::Semi, d::fade(d::SUB, show_cards));
                d::text(p, r.left_top() + vec2(20.0, 42.0), Align2::LEFT_TOP, big, 28.0, Weight::Light, d::white(show_cards));
                d::text(p, r.left_top() + vec2(20.0, 84.0), Align2::LEFT_TOP, small, 13.0, Weight::Regular, d::fade(d::DIM, show_cards));
            }
        }
    }

    fn settings(&mut self, ui: &mut egui::Ui, p: &Painter, screen: Rect, moved: bool) {
        let ctx = ui.ctx().clone();
        let enter = self.enter();
        let lift = (1.0 - enter) * 16.0;
        let behind = self.behind(screen);
        let top = screen.top() + 112.0 + lift;
        let left = screen.left() + MARGIN;
        let bottom = screen.bottom() - 92.0;

        // The quality presets, then the categories.
        let cat_w = 300.0;
        let names: Vec<String> = std::iter::once(t("Quality"))
            .chain(self.catalog.shown(&self.engine).iter().map(|c| pick(&c.en, &c.ar)))
            .collect();
        for (i, name) in names.iter().enumerate() {
            let r = Rect::from_min_size(pos2(left, top + i as f32 * 56.0), vec2(cat_w, 48.0));
            let on = i == self.cat;
            let focus = ctx.animate_value_with_time(egui::Id::unique(("cat", i)), if on { 1.0 } else { 0.0 }, 0.18);
            let resp = ui.interact(r, egui::Id::unique(("cat-hit", i)), Sense::click());
            if resp.clicked() || (resp.hovered() && moved && !self.in_list && !on) {
                self.cat = i;
                self.row = 0;
                self.in_list = false;
                self.sound(Sound::Move);
            }
            if focus > 0.01 {
                p.rect_filled(r, d::radius(12.0), d::white(0.10 * focus * enter));
                let bar = Rect::from_min_size(pos2(r.left(), r.top() + 12.0), vec2(3.0, 24.0));
                d::vertical(p, bar, d::fade(d::PINK, focus), d::fade(d::CYAN, focus));
            }
            d::ring(p, r, 12.0, if !self.in_list { focus * enter } else { 0.0 });
            d::text(p, pos2(r.left() + 20.0, r.center().y), Align2::LEFT_CENTER, name, 17.0, if on { Weight::Semi } else { Weight::Regular }, d::fade(if on { d::TEXT } else { d::SUB }, enter));
        }

        // The rows of the category in focus.
        let list_left = left + cat_w + 40.0;
        let list = Rect::from_min_max(pos2(list_left, top), pos2(screen.right() - MARGIN, bottom - 150.0));
        let row_h = 58.0;
        let in_cat: Vec<(String, String, bool, String)> = match self.category() {
            Some(c) => self
                .catalog
                .in_category(&c.id, &self.engine)
                .map(|s| {
                    let v = s.current(&self.engine, &self.larp);
                    let changed = s.source == Source::Larp && v != "default";
                    (pick(&s.en, &s.ar), self.button_value(&s.key).unwrap_or_else(|| s.label(&v)), changed, pick(&s.about_en, &s.about_ar))
                })
                .collect(),
            None => {
                let active = self.active_preset();
                self.catalog
                .presets
                .iter()
                .enumerate()
                .map(|(i, (_, pr))| {
                    let on = active == Some(i);
                    let value = if on { pick("Active", "\u{0645}\u{0641}\u{0639}\u{0651}\u{0644}").to_owned() } else { t("Select") };
                    (pick(&pr.name_en, &pr.name_ar), value, on, pick(&pr.desc_en, &pr.desc_ar))
                })
                .chain(Some((t("Restore my saved setup"), t("Select"), false, String::new())))
                .collect()
            }
        };
        self.row = self.row.min(in_cat.len().saturating_sub(1));
        let visible = ((list.height() / row_h).floor() as usize).max(1);
        let target = (self.row as f32 - visible as f32 + 2.0).max(0.0).min((in_cat.len().saturating_sub(visible)) as f32);
        let want = if (self.row as f32) < self.list_scroll + 1.0 { (self.row as f32 - 1.0).max(0.0) } else { self.list_scroll.max(target) };
        self.list_scroll = ctx.animate_value_with_time(egui::Id::unique(("scroll", self.cat)), want, 0.15);
        let clip = p.with_clip_rect(list.expand2(vec2(12.0, 10.0)));
        for (i, (label, value, changed, _)) in in_cat.iter().enumerate() {
            let ry = list.top() + (i as f32 - self.list_scroll) * row_h;
            if ry < list.top() - row_h || ry > list.bottom() {
                continue;
            }
            let r = Rect::from_min_size(pos2(list.left(), ry), vec2(list.width(), row_h - 8.0));
            let on = self.in_list && i == self.row;
            let focus = ctx.animate_value_with_time(egui::Id::unique(("row", self.cat, i)), if on { 1.0 } else { 0.0 }, 0.15);
            let resp = ui.interact(r.intersect(list), egui::Id::unique(("row-hit", self.cat, i)), Sense::click());
            if resp.hovered() && moved && !on {
                self.in_list = true;
                self.row = i;
                self.sound(Sound::Move);
            }
            if resp.clicked() {
                self.in_list = true;
                self.row = i;
                if self.cat > 0 {
                    let right_half = ctx.input(|inp| inp.pointer.interact_pos()).is_some_and(|pp| pp.x > r.right() - 140.0);
                    let left_arrow = ctx.input(|inp| inp.pointer.interact_pos()).is_some_and(|pp| pp.x < r.right() - 140.0 && pp.x > r.right() - 320.0);
                    self.step_setting(if left_arrow && !right_half { -1 } else { 1 });
                } else {
                    self.apply_preset(i);
                }
            }
            if focus > 0.01 {
                d::glass(&clip, r, 14.0, behind, focus * enter);
            } else {
                clip.line_segment([pos2(r.left() + 16.0, r.bottom() + 4.0), pos2(r.right() - 16.0, r.bottom() + 4.0)], egui::Stroke::new(1.0, d::white(0.06 * enter)));
            }
            d::ring(&clip, r, 14.0, focus * enter);
            d::text(&clip, pos2(r.left() + 22.0, r.center().y), Align2::LEFT_CENTER, label, 17.0, Weight::Regular, d::white(enter));
            let vcol = if *changed { d::CYAN } else { d::TEXT };
            let vr = d::text(&clip, pos2(r.right() - 48.0, r.center().y), Align2::RIGHT_CENTER, value, 17.0, Weight::Semi, d::fade(vcol, enter));
            if self.cat > 0 {
                let a = 0.35 + 0.65 * focus;
                d::text(&clip, pos2(vr.left() - 16.0, r.center().y), Align2::RIGHT_CENTER, "‹", 22.0, Weight::Regular, d::white(a * enter));
                d::text(&clip, pos2(r.right() - 24.0, r.center().y), Align2::CENTER_CENTER, "›", 22.0, Weight::Regular, d::white(a * enter));
            }
        }
        if in_cat.len() > visible {
            let track = Rect::from_min_max(pos2(list.right() + 14.0, list.top()), pos2(list.right() + 17.0, list.bottom()));
            p.rect_filled(track, d::radius(2.0), d::white(0.08));
            let frac = visible as f32 / in_cat.len() as f32;
            let at = self.list_scroll / in_cat.len() as f32;
            let thumb = Rect::from_min_size(pos2(track.left(), track.top() + at * track.height()), vec2(3.0, track.height() * frac));
            p.rect_filled(thumb, d::radius(2.0), d::white(0.5));
        }

        // What the row in focus does.
        let about = Rect::from_min_max(pos2(list_left, bottom - 130.0), pos2(screen.right() - MARGIN, bottom));
        d::glass(p, about, 16.0, behind, enter);
        if let Some((label, _, _, text)) = in_cat.get(self.row) {
            d::text(p, about.left_top() + vec2(22.0, 18.0), Align2::LEFT_TOP, label, 16.0, Weight::Semi, d::white(enter));
            d::wrapped(p, about.left_top() + vec2(22.0, 46.0), text, 15.0, Weight::Regular, d::fade(d::SUB, enter), about.width() - 44.0);
            if let Some(c) = self.category()
                && let Some(s) = self.catalog.in_category(&c.id, &self.engine).nth(self.row)
            {
                let file = if s.source == Source::Engine { "options.ini" } else { "settings.ini" };
                d::text(p, about.right_top() + vec2(-22.0, 18.0), Align2::RIGHT_TOP, &format!("{file}  ·  {}", s.key), 13.0, Weight::Regular, d::fade(d::DIM, enter));
            }
        }
    }

    fn diagnostics(&mut self, ui: &mut egui::Ui, p: &Painter, screen: Rect, moved: bool) {
        let ctx = ui.ctx().clone();
        let enter = self.enter();
        let lift = (1.0 - enter) * 16.0;
        let behind = self.behind(screen);
        let top = screen.top() + 112.0 + lift;
        let left = screen.left() + MARGIN;
        let w = 520.0;
        for (i, (ic, name)) in Self::DIAG.iter().enumerate() {
            let r = Rect::from_min_size(pos2(left, top + i as f32 * 66.0), vec2(w, 56.0));
            let on = i == self.diag;
            let focus = ctx.animate_value_with_time(egui::Id::unique(("diag", i)), if on { 1.0 } else { 0.0 }, 0.15);
            let resp = ui.interact(r, egui::Id::unique(("diag-hit", i)), Sense::click());
            if resp.hovered() && moved && !on {
                self.diag = i;
                self.sound(Sound::Move);
            }
            if resp.clicked() {
                self.diag = i;
                self.diag_action(i, &ctx);
            }
            d::glass(p, r, 14.0, behind, (0.35 + 0.65 * focus) * enter);
            d::ring(p, r, 14.0, focus * enter);
            d::icon(p, Rect::from_center_size(pos2(r.left() + 34.0, r.center().y), vec2(26.0, 26.0)), *ic, d::white(enter));
            d::text(p, pos2(r.left() + 64.0, r.center().y), Align2::LEFT_CENTER, &t(name), 17.0, Weight::Regular, d::white(enter));
        }
        // What this install is.
        let info = Rect::from_min_size(pos2(left + w + 40.0, top), vec2((screen.right() - MARGIN - left - w - 40.0).max(200.0), 400.0));
        d::glass(p, info, 16.0, behind, enter);
        let lines: Vec<(String, String)> = vec![
            ("GEN-LARP".into(), format!("v{}", env!("CARGO_PKG_VERSION"))),
            ("Engine".into(), if self.paths.engine.is_file() { "gen-larp-engine.exe".into() } else { "missing".into() }),
            (t("Game folder"), self.folder.as_ref().map_or_else(|| "—".into(), |f| f.display().to_string())),
            ("Files".into(), self.verify.as_ref().map_or_else(|| "…".into(), |v| v.report.clone())),
            ("Data".into(), self.paths.home.display().to_string()),
            (
                t("Credits"),
                format!(
                    "Arabic: Meerab team ({})  ·  FG Unlocker: dashdogy  ·  Based on VODKA (skuza), LarpCity / LARP, VIctory",
                    crate::text::shape("فريق معراب")
                ),
            ),
        ];
        let mut y = info.top() + 22.0;
        for (k, v) in lines {
            d::text(p, pos2(info.left() + 24.0, y), Align2::LEFT_TOP, &k, 13.0, Weight::Semi, d::fade(d::DIM, enter));
            let h = d::wrapped(p, pos2(info.left() + 24.0, y + 20.0), &v, 15.0, Weight::Regular, d::white(enter), info.width() - 48.0);
            y += 30.0 + h;
        }
    }

    fn hints(&self, p: &Painter, screen: Rect) {
        if self.launch.is_some() {
            return;
        }
        let y = screen.bottom() - 40.0;
        let mut x = screen.right() - MARGIN;
        let mut hint = |glyph: &str, words: String| {
            let r = if words.is_empty() {
                Rect::from_min_size(pos2(x, y), Vec2::ZERO)
            } else {
                d::text_mid(p, pos2(x, y), Align2::RIGHT_CENTER, &words, 15.0, Weight::Regular, d::SUB)
            };
            let gap = if words.is_empty() { 0.0 } else { 10.0 };
            let half = if glyph.chars().count() > 1 { 18.0 } else { 12.0 };
            let w = d::button_glyph(p, pos2(r.left() - gap - half, y), glyph, d::SUB);
            x = r.left() - gap - w - 28.0;
        };
        if self.page != Page::Home || self.zone == Zone::Actions {
            hint("B", t("Back"));
        }
        hint("A", if self.page == Page::Settings && self.in_list { t("Change") } else { t("Select") });
        if self.page == Page::Settings {
            hint("RB", String::new());
            hint("LB", String::new());
        }
    }

    fn toast_view(&mut self, p: &Painter, screen: Rect) {
        let Some((msg, color, at)) = &self.toast else { return };
        let age = at.elapsed().as_secs_f32();
        if age > 5.0 {
            self.toast = None;
            return;
        }
        let a = d::ease_out(age / 0.25) * (1.0 - ((age - 4.4) / 0.6).clamp(0.0, 1.0));
        let y = screen.bottom() - 40.0;
        p.circle_filled(pos2(screen.left() + MARGIN + 5.0, y), 5.0, d::fade(*color, a));
        d::text(p, pos2(screen.left() + MARGIN + 20.0, y), Align2::LEFT_CENTER, msg, 15.0, Weight::Regular, d::white(a));
    }

    /// The Play button while the game is prepared: a dark pill that fills
    /// with the progress (its colour going from pink to cyan), a light that
    /// runs over it, a spinning arc, the stage and the percentage.
    fn play_loading(&self, p: &Painter, rect: Rect, r: f32, a: f32, focused: bool) {
        let secs = self.launch_at.map_or(0.0, |t| t.elapsed().as_secs_f32());
        let f = self.progress.percent.map(|f| f.clamp(0.0, 1.0));
        let tint = |f: f32| {
            let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * f) as u8;
            Color32::from_rgb(mix(d::PINK.r(), d::CYAN.r()), mix(d::PINK.g(), d::CYAN.g()), mix(d::PINK.b(), d::CYAN.b()))
        };
        let color = tint(f.unwrap_or(0.5));
        // A soft light breathing behind it.
        let breath = 0.6 + 0.4 * (secs * 2.0).sin();
        d::glow(p, rect.center(), rect.width() * 0.55, d::fade(color, 0.14 * a * breath));
        p.rect_filled(rect, d::radius(r), d::rgba(12, 14, 26, (235.0 * a) as u8));
        let inner = rect.shrink(4.0);
        let ir = (r - 4.0).max(0.0);
        let fill = match f {
            Some(f) => Rect::from_min_size(inner.min, vec2((inner.width() * f).max(inner.height()), inner.height())),
            None => {
                let x = (secs * 0.55).fract();
                let w = inner.width() * 0.3;
                Rect::from_min_size(pos2(inner.left() + (inner.width() - w) * x, inner.top()), vec2(w, inner.height()))
            }
        };
        p.rect_filled(fill, d::radius(ir), d::fade(color, 0.32 * a));
        // A light running over the filled part.
        let clip = fill.shrink2(vec2(ir * 0.5, 0.0));
        if clip.width() > 4.0 {
            let pc = p.with_clip_rect(clip);
            let x = clip.left() + (secs * 0.7).fract() * (clip.width() + 120.0) - 60.0;
            d::horizontal(&pc, Rect::from_min_max(pos2(x - 60.0, clip.top()), pos2(x, clip.bottom())), Color32::TRANSPARENT, d::white(0.10 * a));
            d::horizontal(&pc, Rect::from_min_max(pos2(x, clip.top()), pos2(x + 60.0, clip.bottom())), d::white(0.10 * a), Color32::TRANSPARENT);
        }
        // The line of the progress along its foot.
        let line = Rect::from_min_max(pos2(inner.left() + ir, inner.bottom() - 3.0), pos2(fill.right().min(inner.right() - ir).max(inner.left() + ir), inner.bottom() - 1.0));
        d::horizontal(p, line, d::fade(d::PINK, a), d::fade(color, a));
        p.rect_stroke(rect, d::radius(r), egui::Stroke::new(1.0, d::fade(color, 0.55 * a)), egui::StrokeKind::Inside);
        // The spinner.
        let c = pos2(rect.left() + r + 2.0, rect.center().y);
        let rad = 11.0;
        p.circle_stroke(c, rad, egui::Stroke::new(2.5, d::white(0.14 * a)));
        let from = secs * 5.2;
        let sweep = 1.5 + 0.9 * (secs * 2.1).sin();
        let arc: Vec<Pos2> = (0..=28).map(|i| {
            let t = from + sweep * i as f32 / 28.0;
            pos2(c.x + rad * t.cos(), c.y + rad * t.sin())
        }).collect();
        p.add(egui::Shape::line(arc, egui::Stroke::new(2.5, d::white(a))));
        // The stage and the percentage.
        let stage = if self.rewarming { t("Rebuild shader cache") } else { self.progress.stage.clone() };
        let tx = c.x + rad + 16.0;
        d::text_mid(p, pos2(tx, rect.center().y), Align2::LEFT_CENTER, &stage, 18.0, Weight::Semi, d::white(a));
        if let Some(f) = f {
            d::text_mid(p, pos2(rect.right() - 24.0, rect.center().y), Align2::RIGHT_CENTER, &format!("{}%", (f * 100.0).round() as i32), 18.0, Weight::Light, d::white(a));
        }
        // Under it: what is being done, and how to stop.
        if !self.progress.detail.is_empty() {
            d::text(p, pos2(rect.left() + 26.0, rect.bottom() + 12.0), Align2::LEFT_TOP, &self.progress.detail, 13.0, Weight::Regular, d::fade(d::SUB, a));
        }
        if focused {
            let r = d::text(p, pos2(rect.right() - 8.0, rect.bottom() + 20.0), Align2::RIGHT_CENTER, &t("Cancel"), 13.0, Weight::Regular, d::fade(d::SUB, a));
            d::button_glyph(p, pos2(r.left() - 20.0, r.center().y + 1.0), "B", d::fade(d::SUB, a));
        }
    }

    /// The logo, 36 points high, its left edge at `at` and centred on it; the
    /// width it takes with the gap after it.
    fn paint_logo(&self, ctx: &egui::Context, p: &Painter, at: Pos2, alpha: f32) -> f32 {
        const SIZE: f32 = 36.0;
        let logo = self.logo.get_or_init(|| {
            let img = image::load_from_memory(include_bytes!("../assets/logo-mark-256.png")).map(|i| i.to_rgba8()).unwrap_or_default();
            let size = [img.width() as usize, img.height() as usize];
            ctx.load_texture("logo", egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR)
        });
        let r = Rect::from_center_size(pos2(at.x + SIZE / 2.0, at.y), vec2(SIZE, SIZE));
        let tint = Color32::from_white_alpha((alpha.clamp(0.0, 1.0) * 255.0) as u8);
        p.image(logo.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
        SIZE + 14.0
    }
}
