"use strict";

const arabicMessages = Object.freeze({
  "Skip intro": "تخطّي المقدّمة",
  "Workspace views": "أقسام Forge",
  "Previous tab (LB)": "التبويب السابق (LB)",
  "Next tab (RB)": "التبويب التالي (RB)",
  "Loader": "التشغيل",
  "Diagnostics": "التشخيص",
  "Settings": "الإعدادات",
  "Press a button to detect your controller": "اضغط أي زر للتعرّف على يد التحكّم",
  "Mute menu music": "كتم موسيقى القائمة",
  "Unmute menu music": "تشغيل موسيقى القائمة",
  "Workspace controls": "عناصر التحكّم",
  "Select the GTA VI Xbox Series game folder.": "اختر مجلد لعبة GTA VI لنسخة Xbox Series.",
  "Choose game folder": "اختيار مجلد اللعبة",
  "Selected folder": "المجلد المحدد",
  "None": "لا يوجد",
  "Run GTA VI": "تشغيل GTA VI",
  "Recheck files": "إعادة فحص الملفات",
  "Your saved settings are loaded untouched. Customize presets, Xbox profile, Arabic language, or any LARP graphic option before launching.": "تم تحميل إعداداتك المحفوظة كما هي دون تغيير. يمكنك اختيار إعداد جاهز أو وضع Xbox أو اللغة العربية أو أي خيار رسومي قبل التشغيل.",
  "Low-End PC": "أجهزة ضعيفة",
  "6–8 GB GPU · Max FPS": "بطاقات 6–8GB · أعلى فريمات",
  "Mid-Range PC": "أجهزة متوسطة",
  "Balanced 1080p · 30+ Stable": "1080p متوازن · 30+ ثابت",
  "High-End PC": "أجهزة قوية",
  "RTX 4070+ · High / Ultra": "RTX 4070+ · عالي / فائق",
  "My Saved Setup": "إعداداتي المحفوظة",
  "Restore last settings": "استعادة آخر إعداداتك",
  "Review the executable layout, engine logs, run reports, and shader cache.": "راجع تفاصيل الملف التنفيذي وسجلات المحرك وتقارير الأداء وكاش الشيدرات.",
  "Image details": "تفاصيل الملف التنفيذي",
  "Architecture": "المعمارية",
  "Mapped image": "حجم الصورة في الذاكرة",
  "Entry point RVA": "العنوان النسبي لنقطة الدخول",
  "Preferred image base": "العنوان الأساسي المفضّل",
  "Sections": "الأقسام",
  "Imported libraries": "المكتبات المستوردة",
  "Open Latest Log": "فتح آخر سجل تشغيل",
  "Open Run Report": "فتح تقرير التشغيل",
  "Edit Keyboard & Mouse Controls": "تعديل أزرار الماوس والكيبورد (controls.ini)",
  "Boost NVIDIA Shader Heap (2048 MB)": "رفع كاش شيدرات NVIDIA إلى 2048 MB (منع التقطيع)",
  "Force Re-Warm Cache": "إعادة تجهيز كاش الشيدرات",
  "Load an executable to see its imports.": "اختر مجلد اللعبة لعرض مكتبات الملف التنفيذي.",
  "Select the folder containing the GTA VI executable and its game files.": "اختر المجلد الذي يحتوي على ملف GTA VI التنفيذي وبقية ملفات اللعبة.",
  "Ready — Genesis Engine linked": "جاهز — تم الربط بمحرك Genesis",
  "D-pad": "أزرار الاتجاهات",
  "Navigate": "تنقّل",
  "Select": "اختيار",
  "Back": "رجوع",
  "Cancel launch": "إلغاء التشغيل",
  "Reading executable": "جارٍ قراءة الملف التنفيذي",
  "Forge could not read the selected executable.": "تعذّرت قراءة الملف التنفيذي المحدد.",
  "Inspect executable": "فحص الملف التنفيذي",
  "Review the image layout and imported libraries for the executable selected in Loader.": "راجع بنية الملف التنفيذي المحدد ومكتباته المستوردة.",
  "Genesis & LARP Settings": "إعدادات Genesis و LARP",
  "All 95+ Genesis Engine and LARP graphics settings, Xbox Series S/X profile, Arabic localization, and hardware presets.": "جميع إعدادات محرك Genesis و LARP، وضع Series S/X، تعريب اللعبة، والإعدادات الجاهزة للأجهزة.",
  "Show the libraries listed in the executable's static import table.": "اعرض المكتبات المدرجة في جدول الاستيراد للملف التنفيذي.",
  "Game files verified. Ready to launch with Genesis Engine.": "تم التحقق من ملفات اللعبة. جاهز للتشغيل بمحرك Genesis.",
  "Forge checks game files before enabling Play.": "يفحص Forge ملفات اللعبة قبل إتاحة التشغيل.",
  "Forge is built for the Xbox version of GTA VI.": "يدعم Forge إصدار Xbox من GTA VI.",
  "Checking game files": "جارٍ فحص ملفات اللعبة",
  "Reading executable…": "جارٍ قراءة الملف التنفيذي…",
  "Reading import table…": "جارٍ قراءة جدول الاستيراد…",
  "No static libraries imported.": "لا توجد مكتبات مستوردة في الجدول.",
  "Static mapping complete": "اكتمل فحص الملف التنفيذي",
  "Checking Genesis Engine": "جارٍ فحص محرك Genesis",
  "Load a valid executable to see its imports.": "اختر ملفاً تنفيذياً صالحاً لعرض مكتباته المستوردة.",
  "Choose the folder that contains game_scarlett_master.exe.": "اختر المجلد الذي يحتوي على game_scarlett_master.exe.",
  "Controller access unavailable": "لا يمكن الوصول إلى يد التحكّم",
  "Xbox controller connected": "يد تحكّم Xbox متصلة",
  "Controller connected": "يد التحكّم متصلة",
  "Previous": "السابق",
  "Next": "التالي",
  "Applying Arabic localization...": "جارٍ تطبيق التعريب والخط المختار...",
  "Restoring original English...": "جارٍ استعادة اللغة الإنجليزية الأصلية...",
  "Checking shader & pipeline cache...": "جارٍ فحص كاش الشيدرات والبايبلاين...",
  "Translating shaders...": "جارٍ ترجمة الشيدرات...",
  "Warming pipelines...": "جارٍ تجهيز البايبلاين...",
  "Cache ready — launching GTA VI...": "الكاش جاهز — جارٍ تشغيل GTA VI...",
  "Starting GTA VI...": "جارٍ تشغيل GTA VI مباشرة...",
  "GTA VI is running": "لعبة GTA VI قيد التشغيل",
  "Launch stopped.": "تم إلغاء التشغيل.",
  "Game closed.": "تم إغلاق اللعبة.",
  "Settings saved.": "تم حفظ الإعدادات.",
  "Restored your saved settings.": "تمت استعادة إعداداتك المحفوظة."
});

const ForgeLanguage = (() => {
  const messages = new Map();
  const labels = [...document.querySelectorAll("[data-translate]")].map(node => [node, node.textContent.trim()]);
  const descriptions = [...document.querySelectorAll("[aria-label]")]
    .map(node => [node, node.getAttribute("aria-label")])
    .filter(([, label]) => Object.hasOwn(arabicMessages, label));

  function isArabic() {
    return document.documentElement.lang === "ar";
  }

  function translate(message) {
    if (!message) return message;
    if (!isArabic()) return message;
    const lines = String(message).split("\n");
    if (lines.length > 1) return lines.map(translate).join("\n");
    if (Object.hasOwn(arabicMessages, message)) return arabicMessages[message];
    if (message.startsWith("Preset applied: ")) return "تم تطبيق الإعداد الجاهز: " + translate(message.slice("Preset applied: ".length));
    if (message.startsWith("Engine exited with code ")) return "توقّف المحرك بالرمز " + message.slice("Engine exited with code ".length);
    if (message.startsWith("Launch failed: ")) return "تعذّر تشغيل اللعبة: " + message.slice("Launch failed: ".length);
    return message;
  }

  function show(node, message) {
    if (!node) return;
    if (message === null) {
      messages.delete(node);
      return;
    }
    messages.set(node, message);
    const displayed = translate(message);
    if (node.textContent !== displayed) node.textContent = displayed;
  }

  function apply(language) {
    document.documentElement.lang = language;
    document.documentElement.dir = language === "ar" ? "rtl" : "ltr";
    for (const [node, label] of labels)
      if (!messages.has(node) && node.id !== "chosen") node.textContent = translate(label);
    const chosen = document.getElementById("chosen");
    if (chosen && !chosen.dataset.folder) chosen.textContent = translate("None");
    for (const [node, label] of descriptions) node.setAttribute("aria-label", translate(label));
    for (const [node, message] of messages) show(node, message);
  }

  return Object.freeze({ apply, show, translate, isArabic });
})();
