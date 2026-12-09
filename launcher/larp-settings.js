"use strict";

// Complete catalog of Genesis Engine / LARP settings (all 82 settings.ini keys + engine options)
// plus tuned Low-End, Mid-Range, and High-End PC hardware presets.
const LarpCatalog = (() => {
  const SWITCH = ["default", "off", "on"];
  const QUALITY = ["default", "low", "medium", "high", "ultra"];
  const SCALE_4 = ["default", "0.25", "0.5", "0.75", "1", "1.5", "2", "4"];
  const NUM_0_3 = ["default", "0", "1", "2", "3"];
  const GAMMA = ["default", ...Array.from({ length: 31 }, (_, i) => String(i))];

  const CATEGORIES = [
    { id: "engine", en: "Engine & Profile", ar: "المحرك والنظام والتعريب" },
    { id: "picture", en: "Picture & Upscaling", ar: "الصورة ورفع الدقة" },
    { id: "lighting", en: "Shadows, Lighting & RT", ar: "الظلال والإضاءة وتتبع الأشعة" },
    { id: "world", en: "World, Trees & Water", ar: "العالم والأشجار والمياه" },
    { id: "textures", en: "Textures & Streaming", ar: "الخامات والبث" },
    { id: "advanced", en: "Advanced Distance & GPU", ar: "مسافات التفاصيل والمتقدم" }
  ];

  // Engine / launcher options stored in options.ini + launcher state (NOT in settings.ini)
  const ENGINE_SETTINGS = [
    {
      key: "console",
      source: "engine",
      category: "engine",
      en: "Xbox Profile",
      ar: "وضع جهاز Xbox",
      aboutEn: "Auto chooses Series S at 1080p or below (prevents 2x UI zoom) and Series X above 1080p. You can also lock Series S or Series X manually.",
      aboutAr: "التلقائي يختار Series S لدقة 1080p وأقل (يمنع مشكلة الزووم) و Series X لما فوق 1080p. يمكنك أيضاً اختيار Series S أو Series X يدوياً.",
      choices: [
        { v: "auto", en: "Auto (1080p → Series S)", ar: "تلقائي (1080p ← Series S)" },
        { v: "series-s", en: "Xbox Series S", ar: "Xbox Series S" },
        { v: "series-x", en: "Xbox Series X", ar: "Xbox Series X" }
      ]
    },
    {
      key: "gameLanguage",
      source: "engine",
      category: "engine",
      en: "Game Language (Arabic / English)",
      ar: "لغة اللعبة (عربي / إنجليزي)",
      aboutEn: "Switch GTA VI between original English and Arabic localization before launching — completely silent, without touching original game files.",
      aboutAr: "اختر لغة لعبة GTA VI بين الإنجليزية الأصلية والعربية قبل التشغيل مباشرة — بدون نوافذ إضافية ودون تعديل ملفات اللعبة الأصلية.",
      choices: [
        { v: "en", en: "English (Original)", ar: "الإنجليزية (الأصلية)" },
        { v: "ar", en: "Arabic (العربية)", ar: "العربية (تعريب GTA VI)" }
      ]
    },
    {
      key: "arabicFont",
      source: "engine",
      category: "engine",
      en: "Arabic Font Style",
      ar: "نوع الخط العربي",
      aboutEn: "Choose the Arabic typeface used in-game when Game Language is set to Arabic.",
      aboutAr: "اختر شكل الخط العربي المستخدم داخل اللعبة عند تفعيل اللغة العربية.",
      choices: [
        { v: "default", en: "Almarai (Default)", ar: "المراعي (افتراضي)" },
        { v: "alexandria", en: "Alexandria", ar: "الإسكندرية" },
        { v: "cairo", en: "Cairo", ar: "القاهرة (Cairo)" },
        { v: "tajawal", en: "Tajawal", ar: "تجوال" },
        { v: "amiri", en: "Amiri", ar: "الأميري" }
      ]
    },
    {
      key: "arabicScale",
      source: "engine",
      category: "engine",
      en: "Arabic Font Size",
      ar: "حجم الخط العربي",
      aboutEn: "Scale the Arabic in-game font size from 85% to 120% for best readability on your screen.",
      aboutAr: "تحكم بحجم الخط العربي داخل اللعبة من 85% إلى 120% لأفضل وضوح على شاشتك.",
      choices: [
        { v: "0.85", en: "85% (Small)", ar: "85% (صغير)" },
        { v: "0.90", en: "90%", ar: "90%" },
        { v: "0.95", en: "95%", ar: "95%" },
        { v: "1.00", en: "100% (Default)", ar: "100% (افتراضي)" },
        { v: "1.05", en: "105%", ar: "105%" },
        { v: "1.10", en: "110% (Large)", ar: "110% (كبير)" },
        { v: "1.15", en: "115%", ar: "115%" },
        { v: "1.20", en: "120% (Extra Large)", ar: "120% (كبير جداً)" }
      ]
    },
    {
      key: "fullscreen",
      source: "engine",
      category: "engine",
      en: "Borderless Fullscreen",
      ar: "ملء الشاشة بلا حدود",
      aboutEn: "Start GTA VI in pixel-exact borderless fullscreen (Alt+Enter toggles anytime in-game).",
      aboutAr: "تشغيل اللعبة بملء الشاشة الكامل بدون حواف (يمكن التبديل بزر Alt+Enter داخل اللعبة).",
      choices: [
        { v: "on", en: "On", ar: "تشغيل" },
        { v: "off", en: "Off (Windowed)", ar: "إيقاف (نافذة)" }
      ]
    },
    {
      key: "frame_rate",
      source: "engine",
      category: "engine",
      en: "Engine Frame Cap",
      ar: "حد الإطارات (المحرك)",
      aboutEn: "Target real FPS cap passed to Genesis Engine (30, 40, or 60). Frame Generation multiplies the displayed FPS.",
      aboutAr: "حد الإطارات الحقيقية المستهدف في المحرك (30 أو 40 أو 60). توليد الإطارات يضاعف الإطارات المعروضة.",
      choices: [
        { v: "60", en: "60 FPS", ar: "60 إطار" },
        { v: "40", en: "40 FPS", ar: "40 إطار" },
        { v: "30", en: "30 FPS (Stable Lock)", ar: "30 إطار (ثابت)" }
      ]
    },
    {
      key: "cores",
      source: "engine",
      category: "engine",
      en: "CPU Core Affinity",
      ar: "توزيع أنوية المعالج",
      aboutEn: "Fast keeps game, recording & submit threads on P-cores while background tasks use E-cores (+20% on hybrid Intel CPUs).",
      aboutAr: "الوضع السريع (Fast) يخصص أنوية الأداء P-Cores للعبة ويبعد مهام الخلفية عنها (أسرع بنسبة +20% على i5-13400F).",
      choices: [
        { v: "fast", en: "Fast (P-Cores Priority)", ar: "سريع (أولوية أنوية الأداء)" },
        { v: "default", en: "Default", ar: "افتراضي" },
        { v: "free", en: "Free (Leave OS Cores)", ar: "متوازن" },
        { v: "title", en: "Title Default", ar: "اللعبة الافتراضي" }
      ]
    },
    {
      key: "recording_threads",
      source: "engine",
      category: "engine",
      en: "Command Recording Threads",
      ar: "خيوط تسجيل الأوامر الرسومية",
      aboutEn: "Parallel D3D12 command-list workers (5 to 8). 8 gives maximum throughput on 12+ thread CPUs.",
      aboutAr: "عدد خيوط تسجيل أوامر D3D12 بالتوازي (5 إلى 8). الرقم 8 يعطي أعلى أداء على المعالجات الحديثة.",
      choices: [
        { v: "8", en: "8 Threads (Fastest)", ar: "8 خيوط (الأسرع)" },
        { v: "7", en: "7 Threads", ar: "7 خيوط" },
        { v: "6", en: "6 Threads", ar: "6 خيوط" },
        { v: "5", en: "5 Threads", ar: "5 خيوط" },
        { v: "default", en: "Auto", ar: "تلقائي" }
      ]
    },
    {
      key: "stream_budget",
      source: "engine",
      category: "engine",
      en: "VRAM Streaming Budget (MB)",
      ar: "ميزانية ذاكرة البث VRAM",
      aboutEn: "Cap the title's streamed texture & geometry pool in MB. Leave Default for 12 GB+ GPUs, or 2000–3500 MB for 6–8 GB cards.",
      aboutAr: "تحديد حجم ذاكرة الخامات بالميجابايت. اتركه افتراضياً لبطاقات 12GB+، أو اختر 2000–3500 لبطاقات 6–8GB.",
      choices: [
        { v: "default", en: "Default (Full)", ar: "افتراضي (كامل)" },
        { v: "4096", en: "4096 MB", ar: "4096 MB" },
        { v: "3072", en: "3072 MB", ar: "3072 MB" },
        { v: "2560", en: "2560 MB", ar: "2560 MB" },
        { v: "2000", en: "2000 MB (Low VRAM)", ar: "2000 MB (VRAM منخفض)" }
      ]
    },
    {
      key: "exitButton",
      source: "engine",
      category: "engine",
      en: "In-Game Return to Forge Button",
      ar: "زر الرجوع للانشر فوق اللعبة",
      aboutEn: "Show a compact Return to Forge button at top-right while playing inside the launcher. Alt+F10 always returns to Forge.",
      aboutAr: "إظهار زر صغير للرجوع إلى اللانشر أثناء اللعب. الاختصار Alt+F10 يعمل دائماً.",
      choices: [
        { v: "off", en: "Off (Alt+F10 Returns)", ar: "إيقاف (Alt+F10 للرجوع)" },
        { v: "on", en: "On (Show Top-Right Bar)", ar: "تشغيل (إظهار الزر)" }
      ]
    },
    {
      key: "shaderWarmup",
      source: "engine",
      category: "engine",
      en: "Shader & Pipeline Pre-Warm",
      ar: "تجهيز الشيدرات قبل التشغيل",
      aboutEn: "Auto checks the saved warm stamp and skips in 0.00s when already cached, or warms inside this launcher with a progress bar.",
      aboutAr: "التلقائي يتحقق من الكاش المحفوظ ويتخطى التجهيز في 0.00 ثانية إذا كان جاهزاً، أو يجهزه داخل اللانشر بشريط تقدم.",
      choices: [
        { v: "auto", en: "Auto (Instant When Cached)", ar: "تلقائي (فوري عند وجود الكاش)" },
        { v: "force", en: "Force Re-Warm", ar: "إعادة تجهيز كاملة" },
        { v: "skip", en: "Skip", ar: "تخطّي" }
      ]
    },
    {
      key: "benchmarkOverlay",
      source: "engine",
      category: "engine",
      en: "In-Game Benchmark (F9)",
      ar: "عداد الأداء داخل اللعبة (F9)",
      aboutEn: "Show the simplified Vice City Forge benchmark card automatically on launch (F9 toggles anytime in-game).",
      aboutAr: "إظهار بطاقة الأداء المبسطة تلقائياً عند التشغيل (زر F9 يفتحها ويغلقها داخل اللعبة).",
      choices: [
        { v: "off", en: "Off (Press F9 In-Game)", ar: "إيقاف (F9 داخل اللعبة)" },
        { v: "on", en: "On at Startup", ar: "تشغيل عند البدء" }
      ]
    },
    {
      key: "skipIntro",
      source: "engine",
      category: "engine",
      en: "Skip Boot Intro (-skipToIIS)",
      ar: "تخطي مقدمة اللعبة",
      aboutEn: "Jump straight to the GTA VI title/load screen.",
      aboutAr: "الدخول مباشرة إلى شاشة التحميل الرئيسية للعبة.",
      choices: [
        { v: "on", en: "On (Faster Boot)", ar: "تشغيل (أسرع)" },
        { v: "off", en: "Off (Show Intro)", ar: "إيقاف (عرض المقدمة)" }
      ]
    },
    {
      key: "dred",
      source: "engine",
      category: "engine",
      en: "GPU Crash Diagnostics (DRED)",
      ar: "تشخيص أعطال البطاقة (DRED)",
      aboutEn: "Keep Off for highest FPS. Turn On only if troubleshooting a GPU device-removed crash.",
      aboutAr: "اتركه مغلقاً لأعلى أداء. فعّله فقط عند فحص تعطل بطاقة الرسوميات.",
      choices: [
        { v: "off", en: "Off (Best FPS)", ar: "إيقاف (أعلى أداء)" },
        { v: "on", en: "On (Diagnostic)", ar: "تشغيل (تشخيصي)" }
      ]
    },
    {
      key: "afterGameExit",
      source: "engine",
      category: "engine",
      en: "After Exiting GTA VI",
      ar: "بعد الخروج من اللعبة",
      aboutEn: "Close the launcher automatically when you exit GTA VI, or return to Vice City Forge. Alt+F10 always returns to Forge.",
      aboutAr: "إغلاق اللانشر تلقائياً عند الخروج من اللعبة، أو الرجوع إلى واجهة Vice City Forge.",
      choices: [
        { v: "close", en: "Close Launcher", ar: "إغلاق اللانشر" },
        { v: "return", en: "Return to Launcher", ar: "الرجوع للانشر" }
      ]
    },
    {
      key: "forgeFullscreen",
      source: "engine",
      category: "engine",
      en: "Launcher Fullscreen",
      ar: "ملء شاشة اللانشر",
      aboutEn: "Toggle the Vice City Forge launcher window between windowed and fullscreen.",
      aboutAr: "التبديل بين نافذة اللانشر وملء الشاشة.",
      choices: [
        { v: "off", en: "Windowed", ar: "نافذة" },
        { v: "on", en: "Fullscreen", ar: "ملء الشاشة" }
      ]
    }
  ];

  // ALL 82 LARP settings.ini keys — exact match with crates/larp-game/src/settings.rs
  const LARP_SETTINGS = [
    // Picture & Upscaling (16)
    { key: "resolution", category: "picture", en: "Resolution", ar: "دقة العرض", aboutEn: "Output resolution the title renders at (1920x1080 auto-selects Series S so UI never zooms).", aboutAr: "دقة إخراج اللعبة (دقة 1920x1080 تختار Series S تلقائياً لمنع الزووم).", choices: ["default", "3840x2160", "2560x1440", "1920x1080", "1664x936", "1280x720"] },
    { key: "frame_rate", category: "picture", en: "Title Frame-Rate Cap", ar: "حد إطارات اللعبة", aboutEn: "Frame-rate cap unlocked up to 240 FPS or Unlimited (synced with engine pacer and F10).", aboutAr: "حد الإطارات المفتوح حتى 240 FPS أو مفتوح بالكامل (Unlimited).", choices: ["default", "30", "40", "60", "90", "120", "144", "240", "unlimited"] },
    { key: "upscaler", category: "picture", en: "Upscaler (DLSS / DLSS 5 / FSR)", ar: "مُرفع الدقة (DLSS / DLSS 5 / FSR)", aboutEn: "NVIDIA DLSS, DLSS 5 (uses runtime\\dlss5 swapper folder if present, else 310.9 Transformer), AMD FSR, or Off.", aboutAr: "اختر DLSS أو DLSS 5 (يدعم مجلد التبديل runtime\\dlss5) أو AMD FSR أو إيقاف.", choices: ["default", "off", "dlss", "dlss5", "fsr"] },
    { key: "upscaler_mode", category: "picture", en: "Upscaler Mode", ar: "وضع رفع الدقة", aboutEn: "Internal render scale: DLAA (100%), Ultra Quality (77%), Quality (67%), Balanced (58%), Performance (50%), Ultra Performance (33%).", aboutAr: "نسبة الرندر الداخلي: DLAA (100%)، Ultra Quality (77%)، Quality (67%)، Balanced (58%)، Performance (50%)، Ultra Performance (33%).", choices: ["default", "dlaa", "ultra quality", "quality", "balanced", "performance", "ultra performance"] },
    { key: "dlss_preset", category: "picture", en: "DLSS Model Preset", ar: "نموذج DLSS (Preset)", aboutEn: "DLSS AI model preset: O/N/M (latest Transformer), L/K/J (Transformer), E/F (CNN lightweight).", aboutAr: "نموذج الذكاء الاصطناعي لـ DLSS: O/N/M الأحدث، L/K/J حاد وسريع، E/F أخف على الكرت.", choices: ["default", "O", "N", "M", "L", "K", "J", "E", "F"] },
    { key: "upscaler_sharpening", category: "picture", en: "Upscaler Sharpening", ar: "حدة الصورة", aboutEn: "Sharpening strength from off to 1.0.", aboutAr: "درجة الحدة بعد رفع الدقة (من إيقاف إلى 1).", choices: ["default", "off", "0.1", "0.2", "0.3", "0.4", "0.5", "0.6", "0.7", "0.8", "0.9", "1"] },
    { key: "frame_generation", category: "picture", en: "Frame Generation", ar: "توليد الإطارات", aboutEn: "Generate extra frames between real frames (2x, 3x, 4x). Enable FG Unlocker below for 3x/4x on RTX 40 / FSR.", aboutAr: "توليد إطارات إضافية (2x أو 3x أو 4x). فعّل FG Unlocker بالأسفل لتشغيل 3x و 4x على RTX 40 و FSR.", choices: ["default", "off", "2x", "3x", "4x"] },
    { key: "fg_unlocker", category: "picture", en: "FG Unlocker (3x/4x)", ar: "فتح توليد الإطارات (3x/4x)", aboutEn: "Unlocks 3x and 4x multi-frame generation on RTX 40 / FSR cards using DLSS/FSR midpoint + GPU motion-vector synthesis.", aboutAr: "يفتح توليد الإطارات 3x و 4x على بطاقات RTX 40 و FSR بدمج DLSS/FSR مع معالجة Motion Vectors على الكرت.", choices: SWITCH },
    { key: "frame_generator", category: "picture", en: "Frame Generator", ar: "محرك توليد الإطارات", aboutEn: "Choose NVIDIA DLSS or AMD FSR frame generation.", aboutAr: "اختيار محرك التوليد: DLSS أو FSR.", choices: ["default", "dlss", "fsr"] },
    { key: "reflex", category: "picture", en: "NVIDIA Reflex", ar: "NVIDIA Reflex", aboutEn: "Minimizes input latency; Boost also keeps GPU clocks locked high.", aboutAr: "تقليل زمن الاستجابة؛ وضع Boost يثبّت تردد البطاقة عالياً.", choices: ["default", "off", "on", "boost"] },
    { key: "texture_detail", category: "picture", en: "Texture Detail (VRAM Drop)", ar: "تفاصيل الخامات (VRAM)", aboutEn: "Drop streamed textures 1–2 mip levels to save ~75% VRAM on 6–8 GB cards.", aboutAr: "تقليل دقة الخامات 1 أو 2 مستوى لتوفير ذاكرة البطاقة للأجهزة الضعيفة.", choices: ["default", "full", "1 level down", "2 levels down"] },
    { key: "menu_theme", category: "picture", en: "In-Game Menu Style (F10/F9)", ar: "شكل قائمة F10 و F9", aboutEn: "Switch the in-game F10/F9 overlay style live: Vice City Neon, LarpCity Classic, Cyber Gold, or Obsidian.", aboutAr: "تغيير شكل وألوان قائمة F10 وشاشة الأداء F9 مباشرة داخل اللعبة.", choices: ["default", "vice", "classic", "cyber", "obsidian"] },
    { key: "perf_corner", category: "picture", en: "F9 Overlay Corner", ar: "مكان شاشة الأداء F9", aboutEn: "Choose which corner of the screen displays the F9 performance panel.", aboutAr: "تحديد زاوية الشاشة التي تظهر فيها قائمة الأداء F9.", choices: ["default", "top-left", "top-right", "bottom-left", "bottom-right"] },
    { key: "cinematic_grade", category: "picture", en: "Cinematic Lighting & Clarity", ar: "إضاءة سينمائية وتفاصيل واقعية", aboutEn: "Real-time GPU filmic tone & micro-contrast for sharper faces and richer lighting (Filmic / Vivid / Photoreal).", aboutAr: "تحسين فوري للإضاءة وتفاصيل الوجوه والتباين السينمائي على الكرت بدون تأثير على الفريمات.", choices: ["default", "off", "filmic", "vivid", "photoreal"] },
    { key: "scaling_mode", category: "picture", en: "Title Render Scale", ar: "مقياس الرندر الداخلي", aboutEn: "Title's internal render ratio (used when DLSS/FSR upscaler is Off).", aboutAr: "نسبة الرندر الداخلي الخاصة باللعبة عند إيقاف DLSS/FSR.", choices: ["default", "1/1", "1/2", "2/3", "3/4", "4/5", "5/6", "7/8", "9/10", "11/12", "14/15", "29/30"] },
    { key: "taa", category: "picture", en: "Temporal Anti-Aliasing (TAA)", ar: "تنعيم الحواف TAA", aboutEn: "0 disables TAA; 1 is title default; 2 higher.", aboutAr: "تنعيم الحواف الزمني (0 إيقاف، 1 افتراضي، 2 عالي).", choices: ["default", "0", "1", "2"] },
    { key: "motion_blur", category: "picture", en: "Motion Blur", ar: "ضبابية الحركة", aboutEn: "Enable or disable camera/object motion blur.", aboutAr: "تشغيل أو إيقاف ضبابية الحركة.", choices: SWITCH },
    { key: "motion_blur_limit", category: "picture", en: "Motion Blur Limit", ar: "حد ضبابية الحركة", aboutEn: "Maximum motion blur length (default 16).", aboutAr: "أقصى طول لضبابية الحركة (الافتراضي 16).", choices: ["default", "4", "8", "12", "16", "24", "32"] },
    { key: "motion_blur_scale", category: "picture", en: "Motion Blur Strength", ar: "قوة ضبابية الحركة", aboutEn: "Multiplier on motion blur length (default 1).", aboutAr: "قوة تأثير ضبابية الحركة (الافتراضي 1).", choices: ["default", "0.25", "0.5", "0.75", "1", "1.5", "2"] },
    { key: "gamma", category: "picture", en: "Gamma", ar: "سطوع جاما", aboutEn: "Display gamma (15 = 2.4 default).", aboutAr: "درجة السطوع والتباين (15 هو الافتراضي).", choices: GAMMA },
    { key: "sync_interval", category: "picture", en: "V-Sync Interval", ar: "فترة المزامنة الرأسية", aboutEn: "Display refresh interval (1..4).", aboutAr: "فترة مزامنة الشاشة.", choices: ["default", "1", "2", "3", "4"] },

    // Shadows, Lighting & Ray Tracing (22)
    { key: "directional_shadow_quality", category: "lighting", en: "Sun Shadow Quality", ar: "جودة ظلال الشمس", aboutEn: "Quality of directional sunlight shadows.", aboutAr: "جودة ظلال الشمس الرئيسية.", choices: QUALITY },
    { key: "local_shadow_quality", category: "lighting", en: "Local Shadow Quality", ar: "جودة ظلال الأضواء القريبة", aboutEn: "Quality of shadows cast by street & interior lights.", aboutAr: "جودة ظلال المصابيح والأضواء المحلية.", choices: QUALITY },
    { key: "global_illumination_quality", category: "lighting", en: "Global Illumination Quality", ar: "جودة الإضاءة الشاملة GI", aboutEn: "Quality of indirect bounce lighting (heavy GPU cost).", aboutAr: "جودة الإضاءة غير المباشرة الشاملة (تؤثر بقوة على الأداء).", choices: QUALITY },
    { key: "lighting_quality", category: "lighting", en: "Lighting Quality", ar: "جودة الإضاءة", aboutEn: "Overall scene lighting precision.", aboutAr: "الجودة العامة للإضاءة.", choices: QUALITY },
    { key: "reflection_quality", category: "lighting", en: "Reflection Quality", ar: "جودة الانعكاسات", aboutEn: "Quality of surface and window reflections.", aboutAr: "جودة انعكاسات الأسطح والزجاج.", choices: QUALITY },
    { key: "mirror_quality", category: "lighting", en: "Mirror Quality", ar: "جودة المرايا", aboutEn: "Quality of mirror reflections.", aboutAr: "جودة انعكاسات المرايا.", choices: QUALITY },
    { key: "volumetrics_quality", category: "lighting", en: "Volumetrics Quality", ar: "جودة الضباب الحجمي", aboutEn: "Quality of fog, clouds, and sunbeams.", aboutAr: "جودة الضباب وأشعة الشمس الحجمية.", choices: QUALITY },
    { key: "volumetrics_lighting_quality", category: "lighting", en: "Volumetric Lighting Quality", ar: "جودة إضاءة الضباب الحجمي", aboutEn: "Quality of volumetric light scattering.", aboutAr: "جودة تشتت الإضاءة داخل الضباب.", choices: QUALITY },
    { key: "volumetrics_raymarch_resolution_unclamped", category: "lighting", en: "Volumetric Full Resolution", ar: "دقة كاملة للضباب الحجمي", aboutEn: "Run volumetric raymarching unclamped (very heavy).", aboutAr: "تشغيل الضباب الحجمي بالدقة الكاملة (ثقيل جداً).", choices: SWITCH },
    { key: "bvh_quality", category: "lighting", en: "Ray-Tracing BVH Quality", ar: "جودة بنية تتبع الأشعة BVH", aboutEn: "Quality of ray-tracing acceleration structures (big CPU/GPU impact in cities).", aboutAr: "جودة بنية تتبع الأشعة (تؤثر بقوة على CPU و GPU داخل المدينة).", choices: QUALITY },
    { key: "rt_directional_shadows", category: "lighting", en: "Ray-Traced Sun Shadows", ar: "ظلال الشمس بتتبع الأشعة", aboutEn: "Ray-traced shadows from the sun.", aboutAr: "ظلال الشمس عبر تتبع الأشعة.", choices: QUALITY },
    { key: "rt_local_shadows", category: "lighting", en: "Ray-Traced Local Shadows", ar: "ظلال الأضواء بتتبع الأشعة", aboutEn: "Ray-traced shadows from local lights. Keep on Low — Medium/High/Ultra causes 16x16 dark square artifacts under streetlights (known GTA VI/LARP bug #2806).", aboutAr: "ظلال المصابيح المحلية بتتبع الأشعة. أبقِها على Low — رفعها فوق Low يسبب مربعات داكنة 16×16 تحت الإنارة (خلل معروف في اللعبة/LARP #2806).", choices: QUALITY },
    { key: "rt_lod_light_shadows", category: "lighting", en: "Ray-Traced Distant Lights", ar: "تتبع أشعة الأضواء البعيدة", aboutEn: "Ray-traced shadows for distant LOD lights.", aboutAr: "تتبع الأشعة للأضواء البعيدة.", choices: SWITCH },
    { key: "rt_dynamic_shadows", category: "lighting", en: "Ray-Traced Moving Shadows", ar: "تتبع أشعة الأجسام المتحركة", aboutEn: "Ray-traced shadows for moving objects.", aboutAr: "تتبع الأشعة لظلال السيارات والأجسام المتحركة.", choices: SWITCH },
    { key: "directional_screen_space_shadow_quality", category: "lighting", en: "Sun Screen-Space Shadows", ar: "ظلال الشمس على الشاشة", aboutEn: "Contact shadows for sunlight (0..3).", aboutAr: "دقة ظلال التلامس للشمس (0 إلى 3).", choices: NUM_0_3 },
    { key: "shadow_soft_shadows", category: "lighting", en: "Soft Shadows", ar: "نعومة الظلال", aboutEn: "Quality of soft shadow filtering.", aboutAr: "نعومة حواف الظلال.", choices: QUALITY },
    { key: "shadow_alpha_shadow_quality", category: "lighting", en: "See-Through Shadow Quality", ar: "ظلال الأسطح الشفافة", aboutEn: "Shadows cast through foliage & fences.", aboutAr: "جودة ظلال أوراق الشجر والأسوار.", choices: QUALITY },
    { key: "shadow_alpha_tinted_shadows", category: "lighting", en: "Tinted See-Through Shadows", ar: "الظلال الشفافة الملونة", aboutEn: "Color-tinted shadows through stained glass/foliage.", aboutAr: "تلوين الظلال المارة عبر الأسطح الشفافة.", choices: SWITCH },
    { key: "shadow_grass_shadows", category: "lighting", en: "Grass Shadows", ar: "ظلال العشب", aboutEn: "Quality of grass shadows.", aboutAr: "جودة ظلال العشب.", choices: QUALITY },
    { key: "shadow_long_shadows", category: "lighting", en: "Long Shadows", ar: "الظلال الطويلة", aboutEn: "Extended shadow range at sunrise/sunset.", aboutAr: "ظلال طويلة وقت الشروق والغروب.", choices: SWITCH },
    { key: "shadow_particle_shadows", category: "lighting", en: "Particle Shadows", ar: "ظلال الجزيئات", aboutEn: "Cast shadows from smoke and particles.", aboutAr: "ظلال الدخان والجزيئات.", choices: SWITCH },
    { key: "world_height_shadow_quality", category: "lighting", en: "Height-Map Shadow Quality", ar: "جودة ظلال التضاريس البعيدة", aboutEn: "Far terrain height-map shadows (0..3).", aboutAr: "ظلال التضاريس والمباني البعيدة (0 إلى 3).", choices: NUM_0_3 },

    // World, Trees, Characters & Water (23)
    { key: "water_quality", category: "world", en: "Water Quality", ar: "جودة المياه", aboutEn: "Overall water shading quality.", aboutAr: "الجودة العامة للمياه.", choices: QUALITY },
    { key: "water_lighting_quality", category: "world", en: "Water Lighting Quality", ar: "إضاءة المياه", aboutEn: "Lighting & caustics quality on water.", aboutAr: "جودة إضاءة وانكسار الضوء في المياه.", choices: QUALITY },
    { key: "water_simulation_quality", category: "world", en: "Water Simulation Quality", ar: "محاكاة المياه", aboutEn: "Physics simulation resolution of water.", aboutAr: "جودة محاكاة حركة المياه.", choices: QUALITY },
    { key: "water_surface_wave_sim_quality", category: "world", en: "Water Wave Simulation", ar: "محاكاة الأمواج", aboutEn: "Surface wave simulation quality.", aboutAr: "جودة محاكاة أمواج البحر.", choices: QUALITY },
    { key: "water_tessellation_quality", category: "world", en: "Water Tessellation", ar: "تفصيل سطح المياه", aboutEn: "Geometric tessellation of water waves.", aboutAr: "تفصيل هندسة أمواج المياه.", choices: QUALITY },
    { key: "water_reflection_ssr", category: "world", en: "Water Screen-Space Reflections", ar: "انعكاسات المياه SSR", aboutEn: "Enable screen-space reflections on water.", aboutAr: "انعكاسات الشاشة على سطح المياه.", choices: SWITCH },
    { key: "water_reflection_res_x", category: "world", en: "Water Reflection Width", ar: "عرض انعكاس المياه", aboutEn: "Horizontal resolution of water reflections.", aboutAr: "دقة عرض انعكاسات المياه.", choices: ["default", "256", "512", "1024", "2048"] },
    { key: "water_reflection_res_y", category: "world", en: "Water Reflection Height", ar: "ارتفاع انعكاس المياه", aboutEn: "Vertical resolution of water reflections.", aboutAr: "دقة ارتفاع انعكاسات المياه.", choices: ["default", "128", "256", "512", "1024"] },
    { key: "particle_quality", category: "world", en: "Particle Quality", ar: "جودة الجزيئات والمؤثرات", aboutEn: "Quality of smoke, sparks, dust & splashes.", aboutAr: "جودة الدخان والشرر والمؤثرات.", choices: QUALITY },
    { key: "subsurface_scatter_quality", category: "world", en: "Subsurface Scattering", ar: "تشتت إضاءة البشرة", aboutEn: "Skin & translucent material scattering quality.", aboutAr: "واقعية إضاءة البشرة والأسطح الرقيقة.", choices: QUALITY },
    { key: "alpha_transmission", category: "world", en: "Light Through Thin Surfaces", ar: "نفاذ الضوء عبر الأوراق", aboutEn: "Light passing through leaves and fabric.", aboutAr: "إضاءة أوراق الشجر والأقمشة.", choices: QUALITY },
    { key: "tessellation", category: "world", en: "Tessellation", ar: "تفصيل الأسطح Tessellation", aboutEn: "Geometric displacement detail on terrain & surfaces.", aboutAr: "درجة تفصيل بروز الأسطح والأرضيات.", choices: QUALITY },
    { key: "deepsurface_quality", category: "world", en: "Deep Surface Quality", ar: "تفاعل الرمل والطين", aboutEn: "Deformable sand, mud, and snow tracks.", aboutAr: "جودة آثار الإطارات والأقدام في الرمل والطين.", choices: QUALITY },
    { key: "pom_quality", category: "world", en: "Parallax Occlusion Quality", ar: "جودة البروز POM", aboutEn: "Parallax depth mapping on brick, stone, and roads.", aboutAr: "عمق وبروز تفاصيل الطرق والجدران.", choices: QUALITY },
    { key: "decal_quality", category: "world", en: "Decal Quality", ar: "جودة الملصقات والآثار", aboutEn: "Bullet holes, tire marks, and graffiti.", aboutAr: "آثار الرصاص والإطارات والرسومات.", choices: QUALITY },
    { key: "tree_quality", category: "world", en: "Tree Quality", ar: "جودة الأشجار", aboutEn: "Foliage & tree canopy detail.", aboutAr: "تفاصيل الأشجار والنخيل.", choices: QUALITY },
    { key: "tree_tessellation_enabled", category: "world", en: "Tree Tessellation", ar: "تفصيل جذوع الأشجار", aboutEn: "Tessellate tree trunks and branches.", aboutAr: "تفصيل ثلاثي الأبعاد لجذوع الأشجار.", choices: SWITCH },
    { key: "grass_lod", category: "world", en: "Grass Detail Distance", ar: "مسافة عرض العشب", aboutEn: "Distance scale of dense grass.", aboutAr: "مسافة ظهور العشب الكثيف.", choices: SCALE_4 },
    { key: "hair_simulation_quality", category: "world", en: "Hair Simulation Quality", ar: "محاكاة الشعر", aboutEn: "Physics simulation of character hair.", aboutAr: "جودة فيزياء وحركة الشعر.", choices: QUALITY },
    { key: "hair_gpu_memory_budget", category: "world", en: "Hair GPU Memory Budget", ar: "ميزانية ذاكرة الشعر", aboutEn: "VRAM budget reserved for strand hair.", aboutAr: "حجم ذاكرة البطاقة المخصصة للشعر.", choices: QUALITY },
    { key: "fur_display_quality", category: "world", en: "Fur Display Quality", ar: "جودة الفرو", aboutEn: "Display quality of animal/clothing fur.", aboutAr: "جودة عرض الفرو والملابس.", choices: QUALITY },
    { key: "damage_models_enabled", category: "world", en: "Vehicle & Object Damage", ar: "تضرر السيارات والأجسام", aboutEn: "Enable detailed deformation damage models.", aboutAr: "تفعيل نماذج التضرر والانبعاج للسيارات.", choices: SWITCH },
    { key: "timecycle_quality", category: "world", en: "Time-of-Day Quality", ar: "جودة دورة الليل والنهار", aboutEn: "Atmospheric & sky timecycle quality.", aboutAr: "جودة تأثيرات السماء وتغير الأوقات.", choices: QUALITY },

    // Textures & Streaming (10)
    { key: "texture_quality", category: "textures", en: "Texture Quality", ar: "جودة الخامات", aboutEn: "Title texture quality setting.", aboutAr: "جودة خامات اللعبة.", choices: QUALITY },
    { key: "texture_streaming_quality", category: "textures", en: "Texture Streaming Quality", ar: "جودة بث الخامات", aboutEn: "Streaming aggressiveness for world textures.", aboutAr: "سرعة وجودة تحميل الخامات أثناء التنقل.", choices: QUALITY },
    { key: "max_tex_upgrades_per_frame", category: "textures", en: "Max Texture Upgrades / Frame", ar: "ترقيات الخامات لكل إطار", aboutEn: "Limit texture mip upgrades per frame to reduce streaming hitches.", aboutAr: "الحد الأقصى لترقية الخامات في كل إطار (تقليله يمنع التقطيع).", choices: ["default", "1", "2", "5", "10", "20", "40"] },
    { key: "decoration_resolution_shift", category: "textures", en: "Decoration Texture Shift", ar: "خفض دقة خامات الديكور", aboutEn: "Power-of-two mip shift down for decorations (0 = full).", aboutAr: "خفض دقة خامات الديكور (0 = كامل، 2–3 أخف).", choices: NUM_0_3 },
    { key: "ped_max_texture_quality", category: "textures", en: "People Texture Limit", ar: "جودة خامات الشخصيات", aboutEn: "Max texture level for pedestrians and characters.", aboutAr: "أقصى جودة لخامات الشخصيات والمارة.", choices: QUALITY },
    { key: "ped_prop_max_texture_quality", category: "textures", en: "People Props Texture Limit", ar: "خامات إكسسوارات الشخصيات", aboutEn: "Max texture level for hats, glasses, bags.", aboutAr: "أقصى جودة لإكسسوارات الشخصيات.", choices: QUALITY },
    { key: "vehicle_max_texture_quality", category: "textures", en: "Vehicle Texture Limit", ar: "جودة خامات السيارات", aboutEn: "Max texture level for vehicles.", aboutAr: "أقصى جودة لخامات السيارات.", choices: QUALITY },
    { key: "vehicle_hd_count", category: "textures", en: "High-Detail Vehicles Count", ar: "عدد السيارات عالية التفاصيل", aboutEn: "Number of simultaneous HD vehicles (lower helps city FPS).", aboutAr: "عدد السيارات فائقة التفاصيل في المشهد (تقليله يرفع FPS المدينة).", choices: ["default", "0", "1", "2", "3", "4", "6", "8"] },
    { key: "weapon_max_texture_quality", category: "textures", en: "Weapon Texture Limit", ar: "جودة خامات الأسلحة", aboutEn: "Max texture level for weapons.", aboutAr: "أقصى جودة لخامات الأسلحة.", choices: QUALITY },
    { key: "manual_mip_bias", category: "textures", en: "Manual Texture Mip Bias", ar: "انحياز حدة الخامات", aboutEn: "Below 0 sharper, above 0 softer/lighter VRAM.", aboutAr: "أقل من 0 أوضح، أكبر من 0 أخف على الذاكرة.", choices: ["default", "-2", "-1", "-0.5", "0", "0.5", "1"] },

    // Advanced Distance & GPU (21)
    { key: "lod_scale", category: "advanced", en: "Object Detail Distance (LOD)", ar: "مسافة تفاصيل الأجسام", aboutEn: "Global object detail distance scale (lower boosts city CPU/GPU FPS).", aboutAr: "مسافة رسم تفاصيل الأجسام والمباني (تقليله يرفع الفريمات في المدينة).", choices: SCALE_4 },
    { key: "vehicle_lod_bias", category: "advanced", en: "Vehicle Detail Bias", ar: "انحياز تفاصيل السيارات", aboutEn: "LOD bias for vehicles (-1..1).", aboutAr: "انحياز مسافة تفاصيل السيارات.", choices: ["default", "-1", "-0.5", "0", "0.5", "1"] },
    { key: "imposter_quality", category: "advanced", en: "Imposter Quality", ar: "جودة الأجسام البعيدة", aboutEn: "Quality of distant stand-in billboards.", aboutAr: "جودة المجسمات البديلة البعيدة.", choices: QUALITY },
    { key: "small_cull_threshold", category: "advanced", en: "Small Object Cull Size", ar: "إخفاء الأجسام الصغيرة البعيدة", aboutEn: "Hide tiny distant props below this pixel size (higher = faster CPU).", aboutAr: "عدم رسم الأجسام الصغيرة جداً البعيدة (أعلى = أداء أسرع للمعالج).", choices: ["default", "0", "0.5", "1", "2", "4"] },
    { key: "ssro_sample_count", category: "advanced", en: "Screen-Space Samples (SSRO)", ar: "عينات انعكاس وظل الشاشة", aboutEn: "Samples for screen-space reflection & occlusion (1..8).", aboutAr: "عدد عينات الانعكاس والظل على الشاشة (1 الأسرع، 8 الأعلى).", choices: ["default", "1", "2", "4", "8"] },
    { key: "vrs_enabled", category: "advanced", en: "Variable-Rate Shading (VRS)", ar: "التظليل متغير المعدل VRS", aboutEn: "Boosts GPU throughput by lowering shading rate on flat areas.", aboutAr: "رفع أداء بطاقة الرسوميات بتخفيف التظليل في المناطق البسيطة.", choices: SWITCH },
    { key: "async_compute_enabled", category: "advanced", en: "Asynchronous Compute", ar: "الحوسبة غير المتزامنة", aboutEn: "Allow concurrent compute work on GPU async queue.", aboutAr: "السماح للبطاقة بتنفيذ مهام الحوسبة بالتوازي.", choices: SWITCH },
    { key: "transfer_queues_enabled", category: "advanced", en: "Transfer Queues", ar: "طوابير النقل المباشر", aboutEn: "Allow title DMA copy queues.", aboutAr: "تفعيل طوابير نقل البيانات المباشرة.", choices: SWITCH },
    { key: "map_msaa", category: "advanced", en: "Minimap MSAA", ar: "تنعيم الخريطة المصغرة", aboutEn: "Multisampling on the HUD minimap.", aboutAr: "تنعيم حواف الخريطة المصغرة.", choices: SWITCH },
    { key: "lens_flares_screen_res_div_exponent", category: "advanced", en: "Lens Flare Resolution Shift", ar: "دقة وهج العدسة", aboutEn: "Downscale lens flares by 2^N (higher = faster).", aboutAr: "خفض دقة وهج الإضاءة لتوفير الأداء.", choices: ["default", "0", "1", "2", "3", "4"] },
    { key: "sharpen_intensity", category: "advanced", en: "Advanced Sharpening", ar: "حدة متقدمة", aboutEn: "Advanced graphics sharpening strength.", aboutAr: "شدة الحدة الإضافية.", choices: ["default", "0", "0.25", "0.5", "0.75", "1", "1.25", "1.5", "2"] },
    { key: "desired_fps", category: "advanced", en: "Desired FPS Hint", ar: "معدل الإطارات المرغوب", aboutEn: "Title desired FPS hint alongside frame cap.", aboutAr: "تلميح معدل الإطارات المرغوب للعبة.", choices: ["default", "30", "40", "60"] },
    { key: "graphics_quality_preset", category: "advanced", en: "Title Preset Index", ar: "فهرس إعداد اللعبة", aboutEn: "Internal graphics preset number (0..3).", aboutAr: "رقم الإعداد المسبق الداخلي (0 إلى 3).", choices: NUM_0_3 },
    { key: "tex_lod_scale_global", category: "advanced", en: "Texture Distance: Global", ar: "مسافة الخامات: عام", aboutEn: "Global texture LOD distance multiplier.", aboutAr: "مقياس مسافة تحميل جميع الخامات.", choices: SCALE_4 },
    { key: "tex_lod_scale_mat_high", category: "advanced", en: "Texture Distance: High Mat.", ar: "مسافة الخامات: عالية", aboutEn: "High-detail materials distance scale.", aboutAr: "مسافة خامات المواد عالية التفاصيل.", choices: ["default", "0.0625", "0.125", "0.1875", "0.25", "0.375", "0.5", "1"] },
    { key: "tex_lod_scale_mat_med", category: "advanced", en: "Texture Distance: Med Mat.", ar: "مسافة الخامات: متوسطة", aboutEn: "Medium-detail materials distance scale.", aboutAr: "مسافة خامات المواد متوسطة التفاصيل.", choices: ["default", "0.125", "0.25", "0.375", "0.5", "0.75", "1", "2"] },
    { key: "tex_lod_scale_mat_low", category: "advanced", en: "Texture Distance: Low Mat.", ar: "مسافة الخامات: منخفضة", aboutEn: "Low-detail materials distance scale.", aboutAr: "مسافة خامات المواد منخفضة التفاصيل.", choices: SCALE_4 },
    { key: "tex_lod_scale_buildings", category: "advanced", en: "Texture Distance: Buildings", ar: "مسافة خامات المباني", aboutEn: "Buildings texture distance scale.", aboutAr: "مسافة تفاصيل خامات المباني.", choices: SCALE_4 },
    { key: "tex_lod_scale_objects", category: "advanced", en: "Texture Distance: Objects", ar: "مسافة خامات الأجسام", aboutEn: "Objects texture distance scale.", aboutAr: "مسافة تفاصيل خامات الأجسام.", choices: SCALE_4 },
    { key: "tex_lod_scale_hd", category: "advanced", en: "Texture Distance: HD Models", ar: "مسافة خامات النماذج HD", aboutEn: "HD models texture distance scale.", aboutAr: "مسافة خامات النماذج عالية الدقة.", choices: SCALE_4 },
    { key: "tex_lod_scale_orphan_hd", category: "advanced", en: "Texture Distance: Lone HD", ar: "مسافة النماذج المستقلة HD", aboutEn: "Orphan HD models texture distance scale.", aboutAr: "مسافة خامات النماذج المستقلة.", choices: SCALE_4 },
    { key: "tex_lod_scale_lod", category: "advanced", en: "Texture Distance: Distant", ar: "مسافة الخامات البعيدة", aboutEn: "Distant LOD texture distance scale.", aboutAr: "مسافة خامات النماذج البعيدة.", choices: ["default", "0.5", "1", "1.5", "2", "3", "4", "8"] },
    { key: "tex_lod_scale_slod1", category: "advanced", en: "Texture Distance: Far 1", ar: "مسافة الخامات البعيدة 1", aboutEn: "Super-LOD level 1 texture distance.", aboutAr: "مسافة خامات المستوى البعيد 1.", choices: ["default", "1", "2", "3", "4", "6", "8", "16"] },
    { key: "tex_lod_scale_slod2", category: "advanced", en: "Texture Distance: Far 2", ar: "مسافة الخامات البعيدة 2", aboutEn: "Super-LOD level 2 texture distance.", aboutAr: "مسافة خامات المستوى البعيد 2.", choices: ["default", "2", "4", "6", "8", "12", "16", "32"] },
    { key: "tex_lod_scale_slod3", category: "advanced", en: "Texture Distance: Far 3", ar: "مسافة الخامات البعيدة 3", aboutEn: "Super-LOD level 3 texture distance.", aboutAr: "مسافة خامات المستوى البعيد 3.", choices: ["default", "4", "8", "12", "16", "24", "32", "64"] },
    { key: "tex_lod_scale_slod4", category: "advanced", en: "Texture Distance: Far 4", ar: "مسافة الخامات البعيدة 4", aboutEn: "Super-LOD level 4 texture distance.", aboutAr: "مسافة خامات المستوى البعيد 4.", choices: ["default", "8", "16", "24", "32", "48", "64", "128"] }
  ];

  // Tuned hardware presets (applied ONLY when the user explicitly clicks a preset button!)
  const PRESETS = {
    low: {
      nameEn: "Low-End PC",
      nameAr: "أجهزة ضعيفة",
      descEn: "720p/936p + Series S + Performance Upscaling + Low RT/Shadows + 2560 MB stream budget. Maximum FPS & zero VRAM spill on 6–8 GB GPUs.",
      descAr: "دقة 936p + Series S + وضع Performance + تخفيف الظلال وتتبع الأشعة + ميزانية 2560MB. أعلى سلاسة للأجهزة الضعيفة وبطاقات 6–8GB.",
      engine: {
        console: "series-s",
        fullscreen: "on",
        frame_rate: "30",
        cores: "fast",
        recording_threads: "6",
        stream_budget: "2560"
      },
      larp: {
        resolution: "1664x936",
        frame_rate: "30",
        upscaler: "dlss",
        upscaler_mode: "performance",
        upscaler_sharpening: "0.4",
        frame_generation: "2x",
        reflex: "boost",
        texture_detail: "1 level down",
        motion_blur: "off",
        directional_shadow_quality: "low",
        local_shadow_quality: "low",
        global_illumination_quality: "low",
        lighting_quality: "low",
        reflection_quality: "low",
        mirror_quality: "low",
        volumetrics_lighting_quality: "low",
        bvh_quality: "low",
        rt_directional_shadows: "low",
        rt_local_shadows: "low",
        rt_lod_light_shadows: "off",
        rt_dynamic_shadows: "off",
        shadow_soft_shadows: "low",
        shadow_alpha_shadow_quality: "low",
        shadow_alpha_tinted_shadows: "off",
        shadow_grass_shadows: "low",
        shadow_long_shadows: "off",
        shadow_particle_shadows: "off",
        water_lighting_quality: "low",
        water_simulation_quality: "low",
        water_surface_wave_sim_quality: "low",
        water_tessellation_quality: "low",
        water_reflection_ssr: "off",
        water_reflection_res_x: "256",
        water_reflection_res_y: "128",
        particle_quality: "low",
        subsurface_scatter_quality: "low",
        alpha_transmission: "low",
        tessellation: "low",
        deepsurface_quality: "low",
        pom_quality: "low",
        decal_quality: "low",
        tree_quality: "low",
        tree_tessellation_enabled: "off",
        grass_lod: "0.5",
        hair_simulation_quality: "low",
        hair_gpu_memory_budget: "low",
        fur_display_quality: "low",
        timecycle_quality: "low",
        texture_quality: "medium",
        texture_streaming_quality: "medium",
        max_tex_upgrades_per_frame: "5",
        decoration_resolution_shift: "2",
        ped_max_texture_quality: "medium",
        ped_prop_max_texture_quality: "low",
        vehicle_max_texture_quality: "medium",
        vehicle_hd_count: "2",
        weapon_max_texture_quality: "medium",
        lod_scale: "0.75",
        imposter_quality: "low",
        small_cull_threshold: "2",
        async_compute_enabled: "on",
        map_msaa: "off",
        lens_flares_screen_res_div_exponent: "2"
      }
    },
    mid: {
      nameEn: "Mid-Range PC",
      nameAr: "أجهزة متوسطة",
      descEn: "1080p + Auto (Series S, zero UI zoom) + DLSS Balanced + 2x FG + Medium/High visuals for locked 30+ real FPS (60+ displayed) with zero stutter.",
      descAr: "دقة 1080p + Series S تلقائي (بدون زووم) + DLSS Balanced + توليد إطارات 2x + رسوميات متوسطة/عالية لأداء ثابت وسلس 30+ حقيقي.",
      engine: {
        console: "auto",
        fullscreen: "on",
        frame_rate: "60",
        cores: "fast",
        recording_threads: "8",
        stream_budget: "default"
      },
      larp: {
        resolution: "1920x1080",
        frame_rate: "60",
        upscaler: "dlss",
        upscaler_mode: "balanced",
        upscaler_sharpening: "0.4",
        frame_generation: "2x",
        reflex: "boost",
        texture_detail: "full",
        motion_blur: "off",
        directional_shadow_quality: "medium",
        local_shadow_quality: "medium",
        global_illumination_quality: "medium",
        lighting_quality: "medium",
        reflection_quality: "medium",
        mirror_quality: "medium",
        volumetrics_lighting_quality: "medium",
        bvh_quality: "low",
        rt_directional_shadows: "medium",
        rt_local_shadows: "low",
        rt_lod_light_shadows: "off",
        rt_dynamic_shadows: "off",
        shadow_soft_shadows: "medium",
        shadow_alpha_shadow_quality: "medium",
        shadow_alpha_tinted_shadows: "off",
        shadow_grass_shadows: "low",
        shadow_long_shadows: "off",
        shadow_particle_shadows: "off",
        water_lighting_quality: "medium",
        water_simulation_quality: "medium",
        water_surface_wave_sim_quality: "medium",
        water_tessellation_quality: "medium",
        water_reflection_ssr: "on",
        water_reflection_res_x: "512",
        water_reflection_res_y: "256",
        particle_quality: "medium",
        subsurface_scatter_quality: "medium",
        alpha_transmission: "medium",
        tessellation: "medium",
        deepsurface_quality: "medium",
        pom_quality: "medium",
        decal_quality: "medium",
        tree_quality: "medium",
        tree_tessellation_enabled: "off",
        grass_lod: "0.75",
        hair_simulation_quality: "medium",
        hair_gpu_memory_budget: "medium",
        fur_display_quality: "medium",
        timecycle_quality: "medium",
        texture_quality: "high",
        texture_streaming_quality: "high",
        max_tex_upgrades_per_frame: "10",
        decoration_resolution_shift: "1",
        ped_max_texture_quality: "high",
        ped_prop_max_texture_quality: "medium",
        vehicle_max_texture_quality: "high",
        vehicle_hd_count: "4",
        weapon_max_texture_quality: "high",
        lod_scale: "1",
        imposter_quality: "medium",
        small_cull_threshold: "1",
        async_compute_enabled: "on",
        map_msaa: "off",
        lens_flares_screen_res_div_exponent: "1"
      }
    },
    high: {
      nameEn: "High-End PC",
      nameAr: "أجهزة قوية",
      descEn: "1080p/1440p + DLSS Quality + 2x FG + High/Ultra lighting, shadows, water & textures (RTX 4070 / 4080 / 4090 / 50-series).",
      descAr: "دقة عالية + DLSS Quality + توليد إطارات 2x + إضاءة وظلال ومياه وخامات عالية/فائقة لبطاقات RTX 4070 فما فوق.",
      engine: {
        console: "auto",
        fullscreen: "on",
        frame_rate: "60",
        cores: "fast",
        recording_threads: "8",
        stream_budget: "default"
      },
      larp: {
        resolution: "1920x1080",
        frame_rate: "60",
        upscaler: "dlss",
        upscaler_mode: "quality",
        upscaler_sharpening: "0.4",
        frame_generation: "2x",
        reflex: "boost",
        texture_detail: "full",
        motion_blur: "off",
        directional_shadow_quality: "high",
        local_shadow_quality: "high",
        global_illumination_quality: "high",
        lighting_quality: "high",
        reflection_quality: "high",
        mirror_quality: "high",
        volumetrics_lighting_quality: "high",
        bvh_quality: "high",
        rt_directional_shadows: "high",
        rt_local_shadows: "high",
        rt_lod_light_shadows: "on",
        rt_dynamic_shadows: "on",
        shadow_soft_shadows: "high",
        shadow_alpha_shadow_quality: "high",
        shadow_alpha_tinted_shadows: "on",
        shadow_grass_shadows: "high",
        shadow_long_shadows: "on",
        shadow_particle_shadows: "on",
        water_lighting_quality: "ultra",
        water_simulation_quality: "high",
        water_surface_wave_sim_quality: "high",
        water_tessellation_quality: "high",
        water_reflection_ssr: "on",
        water_reflection_res_x: "1024",
        water_reflection_res_y: "512",
        particle_quality: "high",
        subsurface_scatter_quality: "high",
        alpha_transmission: "high",
        tessellation: "high",
        deepsurface_quality: "high",
        pom_quality: "high",
        decal_quality: "high",
        tree_quality: "high",
        tree_tessellation_enabled: "on",
        grass_lod: "1",
        hair_simulation_quality: "high",
        hair_gpu_memory_budget: "high",
        fur_display_quality: "high",
        timecycle_quality: "high",
        texture_quality: "ultra",
        texture_streaming_quality: "ultra",
        max_tex_upgrades_per_frame: "20",
        decoration_resolution_shift: "0",
        ped_max_texture_quality: "ultra",
        ped_prop_max_texture_quality: "high",
        vehicle_max_texture_quality: "ultra",
        vehicle_hd_count: "6",
        weapon_max_texture_quality: "ultra",
        lod_scale: "1",
        imposter_quality: "high",
        small_cull_threshold: "0.5",
        async_compute_enabled: "on",
        map_msaa: "on",
        lens_flares_screen_res_div_exponent: "0"
      }
    }
  };

  return Object.freeze({ CATEGORIES, ENGINE_SETTINGS, LARP_SETTINGS, PRESETS });
})();
