//! The launcher's words in English or Arabic.

use std::sync::atomic::{AtomicBool, Ordering};

static ARABIC: AtomicBool = AtomicBool::new(false);

pub fn arabic() -> bool {
    ARABIC.load(Ordering::Relaxed)
}

pub fn set_arabic(on: bool) {
    ARABIC.store(on, Ordering::Relaxed);
}

/// The launcher's own words in Arabic.
const AR: &[(&str, &str)] = &[
    ("Update", "تحديث"),
    ("There is an update:", "يوجد تحديث:"),
    ("Download it now? The launcher updates and opens again.", "تريد تنزيله الآن؟ اللانچر يتحدث ويفتح من جديد وحده."),
    ("Later", "لاحقاً"),
    ("The update did not start", "لم يبدأ التحديث"),
    ("Download", "تنزيل"),
    ("Installed", "منصّب"),
    ("Check now", "فحص الآن"),
    ("Checking", "جارِ الفحص"),
    ("Up to date", "أحدث نسخة"),
    ("Install", "تنصيب"),
    ("Try again", "حاول مرة أخرى"),
    ("Ready", "جاهز"),
    ("Choose file", "اختر الملف"),
    ("the update is ready to install", "التحديث جاهز للتنصيب"),
    ("That is not nvngx_dlssnr.dll", "هذا ليس ملف nvngx_dlssnr.dll"),
    ("DLSS 5 is ready: turn it on in the row above", "DLSS 5 جاهز: شغّله من السطر الأعلى"),
    ("The file was not copied", "لم يُنسخ الملف"),
    ("Play", "تشغيل"),
    ("Options", "خيارات"),
    ("Settings", "الإعدادات"),
    ("Diagnostics", "التشخيص"),
    ("Game folder", "مجلد اللعبة"),
    ("Choose game folder", "اختر مجلد اللعبة"),
    ("Change game folder", "تغيير مجلد اللعبة"),
    ("Play time", "وقت اللعب"),
    ("Last played", "آخر تشغيل"),
    ("Last save", "آخر حفظ"),
    ("Profile", "الملف"),
    ("Benchmark", "اختبار الأداء"),
    ("Credits", "الشكر والحقوق"),
    ("Arabic is ready: it is applied when you press Play", "التعريب جاهز: يُطبَّق عند الضغط على تشغيل"),
    ("Arabic needs Meerab's installer: download it, then choose Arabic again", "التعريب يحتاج مثبّت معراب: حمّله ثم اختر العربية مرة أخرى"),
    ("Arabic installer not chosen", "لم يُحدَّد مثبّت التعريب"),
    ("Never", "أبداً"),
    ("Today", "اليوم"),
    ("Yesterday", "أمس"),
    ("sessions", "جلسات"),
    ("Select", "اختيار"),
    ("Back", "رجوع"),
    ("Change", "تغيير"),
    ("Navigate", "تنقل"),
    ("Cancel", "إلغاء"),
    ("Open", "فتح"),
    ("Ready to play", "جاهزة للعب"),
    ("Checking game files", "فحص ملفات اللعبة"),
    ("Game files need attention", "ملفات اللعبة تحتاج انتباه"),
    ("No game folder yet", "لم يتم اختيار مجلد اللعبة"),
    ("Xbox Series version", "نسخة Xbox Series"),
    ("Runs on the GEN-LARP engine", "تعمل بمحرك GEN-LARP"),
    ("All engine and picture options", "كل خيارات المحرك والصورة"),
    ("Logs, reports and the shader cache", "السجلات والتقارير وذاكرة الشيدر"),
    ("Pick the folder with game_scarlett_master.exe", "اختر المجلد الذي يحتوي game_scarlett_master.exe"),
    ("Quality", "الجودة"),
    ("Restore my saved setup", "استعادة إعداداتي المحفوظة"),
    ("Open latest log", "فتح آخر سجل"),
    ("Open run report", "فتح تقرير التشغيل"),
    ("Edit keyboard & mouse controls", "تعديل تحكم لوحة المفاتيح والماوس"),
    ("Rebuild shader cache", "إعادة بناء ذاكرة الشيدر"),
    ("Open game folder", "فتح مجلد اللعبة"),
    ("Open GEN-LARP data folder", "فتح مجلد بيانات GEN-LARP"),
    ("Check game files again", "إعادة فحص ملفات اللعبة"),
    ("Music", "الموسيقى"),
    ("Starting", "جارٍ التشغيل"),
    ("Press B to cancel", "اضغط B للإلغاء"),
    ("Saved", "تم الحفظ"),
    ("default", "افتراضي"),
    ("Controller connected", "تم توصيل اليد"),
];

/// `en`, or its Arabic, ready to draw.
pub fn t(en: &str) -> String {
    if arabic()
        && let Some((_, ar)) = AR.iter().find(|(e, _)| *e == en)
    {
        return shape(ar);
    }
    en.to_owned()
}

/// `en` or `ar` by the language shown, ready to draw.
pub fn pick(en: &str, ar: &str) -> String {
    if arabic() && !ar.is_empty() { shape(ar) } else { en.to_owned() }
}

/// Text ready to draw: egui shapes Arabic itself (joined letters), so the
/// text goes as it is; its direction is handled by [`runs`].
pub fn shape(s: &str) -> String {
    s.to_owned()
}

fn rtl(c: char) -> bool {
    matches!(c as u32, 0x0590..=0x08FF | 0xFB1D..=0xFDFF | 0xFE70..=0xFEFF)
}

fn ltr(c: char) -> bool {
    c.is_alphanumeric() && !rtl(c)
}

fn mirror(c: char) -> char {
    match c {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '<' => '>',
        '>' => '<',
        '«' => '»',
        '»' => '«',
        c => c,
    }
}

/// Text with Arabic in it, as the characters seen from left to right:
/// the Arabic joined into its letter forms (one character each), each run
/// of one direction in its place, the paragraph's direction that of its
/// first strong letter. Drawn one character at a time, so that nothing
/// turns it around again. `None` for text without Arabic.
pub fn visual(s: &str) -> Option<Vec<char>> {
    if !s.chars().any(rtl) {
        return None;
    }
    let chars: Vec<char> = ar_reshaper::reshape_line(s).chars().collect();
    let strong: Vec<Option<bool>> =
        chars.iter().map(|&c| if rtl(c) { Some(true) } else if ltr(c) { Some(false) } else { None }).collect();
    let base_rtl = strong.iter().find_map(|d| *d).unwrap_or(true);
    // A neutral (space, punctuation) takes the direction of the letters on
    // both sides of it when they agree, else the paragraph's.
    let mut dir: Vec<bool> = (0..chars.len())
        .map(|i| {
            strong[i].unwrap_or_else(|| {
                let before = strong[..i].iter().rev().find_map(|d| *d);
                let after = strong[i + 1..].iter().find_map(|d| *d);
                match (before, after) {
                    (Some(a), Some(b)) if a == b => a,
                    _ => base_rtl,
                }
            })
        })
        .collect();
    // A pair of brackets goes the way of the text inside it, as one.
    let mut open: Vec<usize> = Vec::new();
    for i in 0..chars.len() {
        match chars[i] {
            '(' | '[' => open.push(i),
            ')' | ']' => {
                if let Some(o) = open.pop() {
                    let inside = strong[o + 1..i].iter().find_map(|d| *d).unwrap_or(base_rtl);
                    dir[o] = inside;
                    dir[i] = inside;
                }
            }
            _ => {}
        }
    }
    let mut runs: Vec<(bool, Vec<char>)> = Vec::new();
    for (i, &c) in chars.iter().enumerate() {
        match runs.last_mut() {
            Some((d, run)) if *d == dir[i] => run.push(c),
            _ => runs.push((dir[i], vec![c])),
        }
    }
    if base_rtl {
        runs.reverse();
    }
    let mut out = Vec::with_capacity(chars.len());
    for (d, run) in runs {
        if d {
            out.extend(run.into_iter().rev().map(mirror));
        } else {
            out.extend(run);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(s: &str) -> String {
        visual(s).unwrap().into_iter().collect()
    }

    #[test]
    fn latin_text_is_left_alone() {
        assert_eq!(visual("Play GTA VI"), None);
    }

    #[test]
    fn latin_inside_arabic_keeps_its_order() {
        assert!(seen("نسخة Xbox Series").starts_with("Xbox Series "));
        assert!(seen("اليوم, 02:12").starts_with("02:12"));
        // The brackets turn with the Arabic around them.
        assert!(seen("مرفع الدقة (DLSS / FSR)").starts_with("(DLSS / FSR)"));
        assert!(seen("نموذج DLSS (Preset)").starts_with("DLSS (Preset) "));
    }

    #[test]
    fn arabic_is_joined_and_turned() {
        // "العربية": the final teh marbuta is seen first, the alef last.
        assert_eq!(visual("العربية").unwrap(), vec!['\u{fe94}', '\u{fef4}', '\u{fe91}', '\u{feae}', '\u{fecc}', '\u{fedf}', '\u{fe8d}']);
    }

    #[test]
    fn every_arabic_word_is_named() {
        assert!(AR.iter().all(|(en, ar)| !en.is_empty() && visual(ar).is_some()));
    }
}


#[cfg(test)]
mod layout {
    #[test]
    fn glyphs_go_where_they_are_seen() {
        use egui::epaint::text::{FontData, FontDefinitions, FontFamily, Fonts, TextOptions};
        let Ok(segoe) = std::fs::read(r"C:\Windows\Fonts\segoeui.ttf") else { return };
        let mut defs = FontDefinitions::default();
        defs.font_data.insert("s".into(), std::sync::Arc::new(FontData::from_owned(segoe)));
        defs.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "s".into());
        let mut fonts = Fonts::new(TextOptions::default(), defs);
        for s in ["نسخة Xbox Series", "مرفع الدقة (DLSS / FSR)", "العربية"] {
            let want = super::visual(s).unwrap();
            let mut job = egui::text::LayoutJob::default();
            let mut buf = [0u8; 4];
            for (i, c) in want.iter().enumerate() {
                let f = egui::TextFormat { font_id: egui::FontId::proportional(14.0), expand_bg: if i % 2 == 0 { 0.0 } else { 0.001 }, ..Default::default() };
                job.append(c.encode_utf8(&mut buf), 0.0, f);
            }
            let g = fonts.with_pixels_per_point(1.0).layout_job(job);
            let got: Vec<char> = g.rows[0].glyphs.iter().map(|g| g.chr).collect();
            let xs: Vec<f32> = g.rows[0].glyphs.iter().map(|g| g.pos.x).collect();
            assert_eq!(got, want, "{s}");
            assert!(xs.windows(2).all(|w| w[0] <= w[1]), "{s}: {xs:?}");
        }
    }
}
