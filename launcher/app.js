"use strict";

const get = id => document.getElementById(id);
const input = get("file");
const browse = get("browse");
const run = get("run");
const recheck = get("recheck");
const imports = get("imports");
const showImports = get("show-imports");
const tabs = [...document.querySelectorAll(".tab")];
const screen = document.querySelector(".screen");
const padLabel = get("pad");
const graphics = get("graphics");
const helpHeading = get("help-heading");
const helpText = get("help-text");
const helpMeta = get("help-meta");
const imageMetrics = get("image-metrics");
const desktop = window.chrome?.webview;
const loading = get("loading");
const loadingDetail = get("loading-detail");
const progressFill = get("progress-fill");
const progressPercent = get("progress-percent");
const progressPhase = get("progress-phase");
const loadingCancel = get("loading-cancel");
const backendStatus = get("backend-status");
const musicToggle = get("music-toggle");
const startup = get("startup");
const startupSkip = get("startup-skip");
const languageToggle = get("language-toggle");
const catTabsEl = get("cat-tabs");
const searchInput = get("settings-search");
const summaryPills = get("summary-pills");
const saveNote = get("settings-save-note");
const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)");

const musicStorageKey = "vice-city-forge-menu-muted";
const languageStorageKey = "vice-city-forge-language";
let musicMuted = false;
try { musicMuted = localStorage.getItem(musicStorageKey) === "true"; } catch {}

let currentLang = "en";
try {
  const savedLang = localStorage.getItem(languageStorageKey);
  if (savedLang === "ar" || savedLang === "en") currentLang = savedLang;
} catch {}

// Live state loaded from disk by ForgeDesktop.cs (never overwrites user's settings.ini unless edited!)
let engineState = {
  engineBackend: "genesis",
  console: "auto",
  gameLanguage: "en",
  arabicFont: "default",
  arabicScale: "1.00",
  fullscreen: "on",
  frame_rate: "60",
  cores: "fast",
  recording_threads: "8",
  stream_budget: "default",
  cardBudget: "default",
  buttonPrompts: "auto",
  dsTriggers: "on",
  trainer: "on",
  hdrOutput: "off",
  exitButton: "off",
  shaderWarmup: "auto",
  benchmarkOverlay: "off",
  skipIntro: "on",
  dred: "off",
  afterGameExit: "close",
  forgeFullscreen: "off"
};
let larpState = {}; // key -> value string (omitted or "default" means title default)
let activeCategory = "engine";
let searchQuery = "";
let request = 0;
let view = "load";
let importCount = 0;
let selection = null;
let picking = false;
let playing = false;
let saveTimer = null;

function isAr() { return currentLang === "ar"; }

function updateMenuMusicLabel() {
  const label = musicMuted ? "Unmute menu music" : "Mute menu music";
  musicToggle.dataset.muted = String(musicMuted);
  musicToggle.setAttribute("aria-label", ForgeLanguage.translate(label));
  musicToggle.title = ForgeLanguage.translate(label);
}

function updateMenuMusic() {
  updateMenuMusicLabel();
  desktop?.postMessage(musicMuted ? "menu-music:muted" : "menu-music:audible");
}

musicToggle.addEventListener("click", () => {
  musicMuted = !musicMuted;
  try { localStorage.setItem(musicStorageKey, String(musicMuted)); } catch {}
  updateMenuMusic();
});

function setLoading(message, percent = null, detail = "", phase = "GENESIS ENGINE", cancellable = false) {
  ForgeLanguage.show(get("loading-message"), message || "");
  loadingDetail.textContent = detail || "";
  progressPhase.textContent = phase || "GENESIS ENGINE";
  loadingCancel.hidden = !cancellable;
  if (percent === null || percent < 0) {
    progressFill.classList.add("indeterminate");
    progressFill.style.width = "38%";
    progressPercent.textContent = "...";
  } else {
    const clamped = Math.max(0, Math.min(100, Math.round(percent)));
    progressFill.classList.remove("indeterminate");
    progressFill.style.width = clamped + "%";
    progressPercent.textContent = clamped + "%";
  }
  loading.hidden = !message;
  screen.inert = !startup.hidden || Boolean(message);
}

loadingCancel.addEventListener("click", () => {
  if (playing) desktop?.postMessage("game:stop");
});

function postJson(type, payload) {
  desktop?.postMessage(type + ":" + JSON.stringify(payload));
}

function scheduleSave() {
  if (saveTimer) clearTimeout(saveTimer);
  saveTimer = setTimeout(() => {
    saveTimer = null;
    postJson("settings:save", { engine: engineState, larp: larpState });
  }, 160);
}

function renderSummaryPills() {
  if (!selection) {
    summaryPills.hidden = true;
    return;
  }
  const res = larpState.resolution && larpState.resolution !== "default" ? larpState.resolution : "default";
  const upsc = (larpState.upscaler || "dlss").toUpperCase();
  const mode = larpState.upscaler_mode || "default";
  const fg = larpState.frame_generation || "off";
  const prof = engineState.console === "auto"
    ? (isAr() ? "تلقائي (1080p→Series S)" : "Auto (1080p→Series S)")
    : engineState.console.toUpperCase();
  const lang = engineState.gameLanguage === "ar"
    ? (isAr() ? "العربية" : "Arabic")
    : (isAr() ? "الإنجليزية" : "English");

  const coreLabel = "Genesis Engine";
  const pills = [
    [isAr() ? "المحرك" : "Core", coreLabel],
    [isAr() ? "الوضع" : "Profile", prof],
    [isAr() ? "الدقة" : "Res", res],
    [isAr() ? "رفع الدقة" : "Upscaler", `${upsc} ${mode}`],
    [isAr() ? "توليد الإطارات" : "FG", fg],
    [isAr() ? "لغة اللعبة" : "Game Lang", lang]
  ];
  summaryPills.replaceChildren(...pills.map(([k, v]) => {
    const el = document.createElement("span");
    el.className = "summary-pill";
    el.innerHTML = `${k}: <strong>${escapeHtml(v)}</strong>`;
    return el;
  }));
  summaryPills.hidden = false;
}

function escapeHtml(s) {
  return String(s).replace(/[&<>"']/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c]));
}

// === Settings UI (All 15 Engine/Arabic options + All 82 LARP settings.ini keys) ===
function buildCategoryTabs() {
  catTabsEl.replaceChildren();
  for (const cat of LarpCatalog.CATEGORIES) {
    const btn = document.createElement("button");
    btn.type = "button";
    btn.className = "cat-tab";
    btn.dataset.cat = cat.id;
    btn.setAttribute("role", "tab");
    btn.setAttribute("aria-selected", String(cat.id === activeCategory && !searchQuery));
    btn.textContent = isAr() ? cat.ar : cat.en;
    btn.addEventListener("click", () => {
      activeCategory = cat.id;
      searchQuery = "";
      searchInput.value = "";
      renderSettingsList();
      buildCategoryTabs();
    });
    catTabsEl.appendChild(btn);
  }
}

function choiceLabel(item, value) {
  if (item.source === "engine") {
    const found = item.choices.find(c => c.v === value);
    if (found) return isAr() ? found.ar : found.en;
    return value;
  }
  if (!value || value === "default") return isAr() ? "افتراضي (اللعبة)" : "default";
  return value;
}

function getAllItems() {
  return [
    ...LarpCatalog.ENGINE_SETTINGS,
    ...LarpCatalog.LARP_SETTINGS.map(s => ({ ...s, source: "larp" }))
  ];
}

function renderSettingsList() {
  const q = searchQuery.trim().toLowerCase();
  const items = getAllItems().filter(item => {
    // Hide Arabic sub-options when gameLanguage is English unless searching
    if (!q && (item.key === "arabicFont" || item.key === "arabicScale") && engineState.gameLanguage !== "ar") {
      return false;
    }
    if (q) {
      return item.key.toLowerCase().includes(q)
        || item.en.toLowerCase().includes(q)
        || item.ar.toLowerCase().includes(q)
        || item.aboutEn.toLowerCase().includes(q)
        || item.aboutAr.toLowerCase().includes(q);
    }
    return item.category === activeCategory;
  });

  graphics.replaceChildren();
  if (items.length === 0) {
    const p = document.createElement("p");
    p.className = "hint";
    p.style.padding = "16px";
    p.textContent = isAr() ? "لا توجد إعدادات مطابقة للبحث." : "No settings match your search.";
    graphics.appendChild(p);
    return;
  }

  for (const item of items) {
    const row = document.createElement("div");
    row.className = "setting-row";
    row.tabIndex = 0;
    row.setAttribute("role", "group");
    row.setAttribute("aria-disabled", "false");

    const curVal = item.source === "engine"
      ? (engineState[item.key] ?? item.choices[0].v)
      : (larpState[item.key] ?? "default");

    if (item.source === "larp" && curVal !== "default") {
      row.classList.add("is-modified");
    }

    const nameWrap = document.createElement("span");
    nameWrap.className = "setting-name";
    nameWrap.textContent = isAr() ? item.ar : item.en;
    if (item.source === "larp") {
      const tag = document.createElement("span");
      tag.className = "setting-key-tag";
      tag.textContent = item.key;
      nameWrap.appendChild(tag);
    }

    const control = document.createElement("div");
    control.className = "setting-control";
    const prev = document.createElement("button");
    prev.type = "button";
    prev.className = "setting-arrow";
    prev.tabIndex = -1;
    prev.textContent = "\u2039";
    const valSpan = document.createElement("span");
    valSpan.className = "setting-value";
    valSpan.textContent = choiceLabel(item, curVal);
    const next = document.createElement("button");
    next.type = "button";
    next.className = "setting-arrow";
    next.tabIndex = -1;
    next.textContent = "\u203a";

    const values = item.source === "engine" ? item.choices.map(c => c.v) : item.choices;
    const step = dir => {
      const current = item.source === "engine"
        ? (engineState[item.key] ?? values[0])
        : (larpState[item.key] ?? "default");
      let idx = values.indexOf(current);
      if (idx < 0) idx = 0;
      const nextVal = values[(idx + dir + values.length) % values.length];
      if (item.source === "engine") {
        engineState[item.key] = nextVal;
        if (item.key === "frame_rate") larpState.frame_rate = nextVal;
        if (item.key === "forgeFullscreen") {
          desktop?.postMessage("fullscreen:" + nextVal);
        }
        if (item.key === "gameLanguage") {
          renderSettingsList();
        }
      } else {
        if (nextVal === "default") delete larpState[item.key];
        else larpState[item.key] = nextVal;
        if (item.key === "frame_rate" && nextVal !== "default") engineState.frame_rate = nextVal;
        row.classList.toggle("is-modified", nextVal !== "default");
      }
      valSpan.textContent = choiceLabel(item, nextVal);
      clearActivePreset();
      renderSummaryPills();
      scheduleSave();
    };

    prev.addEventListener("click", () => { row.focus(); step(-1); });
    next.addEventListener("click", () => { row.focus(); step(1); });
    row.addEventListener("keydown", e => {
      if (e.key === "ArrowLeft") { e.preventDefault(); step(-1); }
      else if (e.key === "ArrowRight") { e.preventDefault(); step(1); }
    });

    const showItemHelp = () => {
      helpHeading.textContent = isAr() ? item.ar : item.en;
      helpText.textContent = isAr() ? item.aboutAr : item.aboutEn;
      helpMeta.hidden = false;
      helpMeta.textContent = item.source === "engine"
        ? `options.ini / launcher  •  ${item.key}`
        : `settings.ini  •  ${item.key} = ${larpState[item.key] ?? "default"}`;
    };
    row.addEventListener("focusin", showItemHelp);
    row.addEventListener("pointerenter", showItemHelp);

    control.append(prev, valSpan, next);
    row.append(nameWrap, control);
    graphics.appendChild(row);
  }
}

searchInput.addEventListener("input", () => {
  searchQuery = searchInput.value;
  buildCategoryTabs();
  renderSettingsList();
});

function clearActivePreset() {
  for (const btn of document.querySelectorAll(".preset-btn")) btn.classList.remove("active");
}

for (const btn of document.querySelectorAll(".preset-btn[data-preset]")) {
  btn.addEventListener("click", () => {
    const id = btn.dataset.preset;
    const preset = LarpCatalog.PRESETS[id];
    if (!preset) return;
    // Preserve user's chosen Arabic/English game language & font when switching graphics preset!
    engineState = {
      ...engineState,
      ...preset.engine
    };
    larpState = { ...preset.larp };
    clearActivePreset();
    btn.classList.add("active");
    renderSettingsList();
    renderSummaryPills();
    postJson("settings:save", { engine: engineState, larp: larpState });
    ForgeLanguage.show(saveNote, "Preset applied: " + preset.nameEn);
    helpHeading.textContent = isAr() ? preset.nameAr : preset.nameEn;
    helpText.textContent = isAr() ? preset.descAr : preset.descEn;
    helpMeta.hidden = true;
  });
  btn.addEventListener("pointerenter", () => {
    const preset = LarpCatalog.PRESETS[btn.dataset.preset];
    if (!preset) return;
    helpHeading.textContent = isAr() ? preset.nameAr : preset.nameEn;
    helpText.textContent = isAr() ? preset.descAr : preset.descEn;
    helpMeta.hidden = true;
  });
}

get("preset-restore").addEventListener("click", () => {
  clearActivePreset();
  desktop?.postMessage("settings:restore-saved");
});

// === Startup Signature Reveal ===
function finishStartup() {
  if (screen.dataset.opening !== "waiting") return;
  clearTimeout(startupDeadline);
  window.removeEventListener("keydown", skipStartupWithKey);
  const moveFocus = document.activeElement === startupSkip;
  screen.dataset.opening = "revealing";
  for (const logo of document.querySelectorAll("[data-wordmark]")) {
    logo.src = "vice-city-wordmark.svg";
  }
  startup.classList.add("startup-leaving");
  const revealControls = () => {
    startup.hidden = true;
    screen.inert = !loading.hidden;
    if (moveFocus) browse.focus();
  };
  if (reducedMotion.matches) revealControls();
  else setTimeout(revealControls, 700);
  updateMenuMusic();
}

function skipStartupWithKey(event) {
  if (event.key !== "Escape" && event.key !== "Enter" && event.key !== " ") return;
  event.preventDefault();
  finishStartup();
}

startup.addEventListener("click", finishStartup);
window.addEventListener("keydown", skipStartupWithKey);
const startupDeadline = setTimeout(finishStartup, reducedMotion.matches ? 850 : 2250);
startup.classList.add("startup-playing");

// === Navigation ===
const viewHelp = {
  load: ["Choose game folder", "Select the folder containing the GTA VI executable and its game files."],
  diagnostics: ["Inspect executable", "Review the image layout and imported libraries for the executable selected in Loader."],
  settings: ["Genesis & LARP Settings", "All 95+ Genesis Engine and LARP graphics settings, Xbox Series S/X profile, Arabic localization, and hardware presets."]
};

function showHelp([heading, description]) {
  ForgeLanguage.show(helpHeading, heading);
  ForgeLanguage.show(helpText, description);
  helpMeta.hidden = true;
}

function chooseView(name, focus = false) {
  view = name;
  screen.dataset.view = name;
  showHelp(viewHelp[name]);
  for (const tab of tabs) {
    const active = tab.dataset.view === name;
    tab.setAttribute("aria-pressed", active);
    get(tab.dataset.view).hidden = !active;
    if (active && focus) tab.focus();
  }
}

for (const tab of tabs) tab.addEventListener("click", () => chooseView(tab.dataset.view));
for (const shoulder of document.querySelectorAll("[data-tab-step]")) {
  shoulder.addEventListener("click", () => stepTab(Number(shoulder.dataset.tabStep)));
}

function stepTab(direction, focus = false) {
  const index = tabs.findIndex(tab => tab.dataset.view === view);
  chooseView(tabs[(index + direction + tabs.length) % tabs.length].dataset.view, focus);
}

// === Language Toggle ===
function setLanguage(language) {
  currentLang = language;
  ForgeLanguage.apply(language);
  languageToggle.textContent = language === "ar" ? "English" : "العربية";
  languageToggle.lang = language === "ar" ? "en" : "ar";
  languageToggle.dir = language === "ar" ? "ltr" : "rtl";
  searchInput.placeholder = language === "ar" ? "ابحث في أكثر من 95 إعداد..." : "Search 95+ settings...";
  updateMenuMusicLabel();
  buildCategoryTabs();
  renderSettingsList();
  renderSummaryPills();
  desktop?.postMessage("language:" + language);
  try { localStorage.setItem(languageStorageKey, language); } catch {}
}

languageToggle.addEventListener("click", () => {
  setLanguage(currentLang === "ar" ? "en" : "ar");
});

// === Game Selection & Launch ===
function setStatus(message, state = "") {
  const status = get("status");
  ForgeLanguage.show(status, message);
  status.dataset.state = state;
}

function updateLaunch() {
  get("launch").hidden = !selection;
  run.disabled = !desktop || !selection?.ready;
  recheck.hidden = !desktop || !selection?.checked || selection.ready;
  renderSummaryPills();
  if (!selection) return;
  const note = get("launch-note");
  ForgeLanguage.show(note, selection.target === "xbox"
    ? selection.ready ? "Game files verified. Ready to launch with Genesis Engine."
      : selection.fileReport || "Forge checks game files before enabling Play."
    : "Forge is built for the Xbox version of GTA VI.");
  note.hidden = !note.textContent;
}

run.addEventListener("click", () => {
  if (!desktop || !selection?.ready || playing) return;
  if (saveTimer) { clearTimeout(saveTimer); saveTimer = null; }
  playing = true;
  setLoading("Checking shader & pipeline cache...", 4, "", "GENESIS ENGINE", true);
  postJson("game:run", { request, engine: engineState, larp: larpState });
});

get("open-latest-log")?.addEventListener("click", () => desktop?.postMessage("diagnostics:open-latest-log"));
get("open-run-report")?.addEventListener("click", () => desktop?.postMessage("diagnostics:open-run-report"));
get("open-controls-ini")?.addEventListener("click", () => desktop?.postMessage("diagnostics:open-controls-ini"));
get("boost-nv-heap")?.addEventListener("click", () => desktop?.postMessage("diagnostics:boost-nv-heap"));
get("force-rewarm")?.addEventListener("click", () => {
  if (playing) return;
  playing = true;
  setLoading("Checking shader & pipeline cache...", 2, "Forcing full shader & pipeline warm-up...", "SHADER WARM-UP", true);
  desktop?.postMessage("diagnostics:force-rewarm");
});

recheck.addEventListener("click", () => {
  setLoading("Checking game files", -1, "", "VERIFY", false);
  desktop?.postMessage("game:recheck:" + request);
});

window.addEventListener("keydown", event => {
  if (event.key === "Escape" && playing) desktop?.postMessage("game:stop");
});

function browseExecutable() {
  if (desktop) {
    if (!picking) {
      picking = true;
      desktop.postMessage("game:choose");
    }
    return;
  }
  input.click();
}

function toggleImports() {
  if (!importCount) return;
  imports.hidden = !imports.hidden;
  showImports.setAttribute("aria-expanded", !imports.hidden);
}
showImports.addEventListener("click", toggleImports);

async function load(file, token = null, folder = file.name) {
  const id = ++request;
  backendStatus.hidden = true;
  if (desktop) setLoading("Reading executable", -1, folder, "INSPECT", false);
  selection = null;
  updateLaunch();
  imageMetrics.hidden = true;
  get("chosen").dataset.folder = "selected";
  get("chosen").textContent = folder;
  ForgeLanguage.show(get("status"), "Reading executable\u2026");
  get("status").dataset.state = "";
  for (const key of ["architecture", "image", "entry", "base", "sections", "libraries", "import-count"]) get(key).textContent = "—";
  importCount = 0;
  imports.hidden = true;
  showImports.setAttribute("aria-expanded", "false");
  showImports.setAttribute("aria-disabled", "true");
  get("no-imports").hidden = false;
  ForgeLanguage.show(get("no-imports"), "Reading import table\u2026");
  imports.replaceChildren();
  try {
    if (file.size > 512 * 1024 * 1024) throw new Error("The executable exceeds the 512 MiB file limit.");
    const result = ForgeLoader.inspect(await file.arrayBuffer());
    if (id !== request) return;
    get("architecture").textContent = result.machine + " / " + result.format;
    get("image").textContent = (result.imageSize / 1048576).toFixed(1) + " MiB";
    get("entry").textContent = "0x" + result.entry.toString(16).toUpperCase();
    get("base").textContent = result.imageBase;
    get("sections").textContent = result.sections.length;
    importCount = result.imports.length;
    showImports.setAttribute("aria-disabled", String(importCount === 0));
    get("libraries").textContent = importCount;
    get("import-count").textContent = importCount;
    imports.replaceChildren(...result.imports.map(name => {
      const row = document.createElement("li");
      row.textContent = name;
      return row;
    }));
    get("no-imports").hidden = importCount > 0;
    ForgeLanguage.show(get("no-imports"), "No static libraries imported.");
    ForgeLanguage.show(get("status"), "Static mapping complete");
    get("status").dataset.state = "done";
    selection = { target: result.launchTarget, ready: false };
    imageMetrics.hidden = false;
    updateLaunch();
    if (desktop && result.launchTarget === "xbox") {
      setLoading("Checking Genesis Engine", -1, "", "VERIFY", false);
      if (token) desktop.postMessage("game:inspect:" + id + ":" + token);
      else desktop.postMessageWithAdditionalObjects("game:inspect:" + id, [file]);
    } else if (desktop) {
      setLoading("");
    }
  } catch (error) {
    if (id !== request) return;
    if (desktop) setLoading("");
    ForgeLanguage.show(get("no-imports"), "Load a valid executable to see its imports.");
    ForgeLanguage.show(get("status"), error.message);
    get("status").dataset.state = "error";
  }
}

browse.addEventListener("click", browseExecutable);
input.addEventListener("change", () => {
  const file = [...input.files].find(item => {
    const parts = item.webkitRelativePath.split("/");
    return parts.length === 2 && item.name.toLowerCase() === "game_scarlett_master.exe";
  });
  input.value = "";
  if (file) load(file, null, file.webkitRelativePath.split("/")[0]);
  else setStatus("Choose the folder that contains game_scarlett_master.exe.", "error");
});

// === Messages from ForgeDesktop.cs ===
if (desktop) {
  desktop.addEventListener("message", async ({ data }) => {
    if (typeof data !== "string") return;
    if (data === "menu-music:ready" || data === "menu-music:unavailable") {
      musicToggle.hidden = data !== "menu-music:ready";
    } else if (data.startsWith("settings:state:")) {
      try {
        const parsed = JSON.parse(data.slice("settings:state:".length));
        if (parsed.engine) engineState = { ...engineState, ...parsed.engine };
        if (parsed.larp) larpState = { ...parsed.larp };
        renderSettingsList();
        renderSummaryPills();
        if (parsed.notice) ForgeLanguage.show(saveNote, parsed.notice);
      } catch {}
    } else if (data === "settings:saved") {
      ForgeLanguage.show(saveNote, "Settings saved.");
    } else if (data === "game:cancelled") {
      picking = false;
    } else if (data.startsWith("game:folder-error:")) {
      picking = false;
      setStatus(data.slice("game:folder-error:".length), "error");
    } else if (data.startsWith("game:chosen:")) {
      const [, , token, ...rest] = data.split(":");
      const folder = rest.join(":");
      setLoading("Reading executable", -1, folder, "INSPECT", false);
      try {
        const response = await fetch("https://forge-file.local/selected/" + token);
        if (!response.ok) throw new Error("Forge could not read the selected executable.");
        await load(new File([await response.blob()], "game_scarlett_master.exe"), token, folder);
      } catch (error) {
        setLoading("");
        setStatus(error.message, "error");
      } finally {
        picking = false;
      }
    } else if (data.startsWith("backend:result:")) {
      const [, , id, readiness, ...message] = data.split(":");
      if (Number(id) !== request || !selection) return;
      const report = message.join(":");
      ForgeLanguage.show(backendStatus, report);
      backendStatus.hidden = false;
      selection.ready = readiness === "ready";
      selection.checked = true;
      selection.fileReport = report.split("\n").find(line => line.startsWith("Files: "));
      updateLaunch();
      setLoading("");
    } else if (data.startsWith("play:progress:")) {
      try {
        const p = JSON.parse(data.slice("play:progress:".length));
        setLoading(p.stage || "Preparing...", p.percent, p.detail || "", p.phase || "GENESIS ENGINE", Boolean(p.cancellable));
      } catch {}
    } else if (data.startsWith("play:result:")) {
      playing = false;
      setLoading("");
      const msg = data.slice("play:result:".length);
      setStatus(msg, msg.startsWith("Launch failed") ? "error" : "done");
      ForgeLanguage.show(get("launch-note"), msg);
      run.focus();
    }
  });
}

// === Controller Polling ===
let prior = new Set();
let padKey = null;
const xbox = /xbox|xinput|045e/i;

function pollGamepad() {
  try {
    const pads = navigator.getGamepads ? [...navigator.getGamepads()].filter(Boolean) : [];
    const pad = pads[0];
    const key = pad ? pad.id : null;
    if (key !== padKey) {
      padKey = key;
      padLabel.dataset.connected = String(Boolean(pad));
      ForgeLanguage.show(padLabel, !pad ? "Press a button to detect your controller"
        : xbox.test(pad.id) ? "Xbox controller connected" : "Controller connected");
    }
    if (pad && startup.hidden && loading.hidden) {
      const pressed = new Set();
      pad.buttons.forEach((b, i) => { if (b.pressed) pressed.add(i); });
      const just = i => pressed.has(i) && !prior.has(i);
      if (just(4)) stepTab(-1, true);
      if (just(5)) stepTab(1, true);
      prior = pressed;
    }
  } catch {}
  requestAnimationFrame(pollGamepad);
}

// Initialize UI
setLanguage(currentLang);
chooseView("load");
desktop?.postMessage("settings:load");
requestAnimationFrame(pollGamepad);
