GEN-LARP - DLSS 5 (NVIDIA neural rendering)
============================================

What it is
----------
DLSS 5 is NVIDIA's neural rendering model. GEN-LARP runs it on the game's
finished picture (after DLSS upscaling, before the HUD), using the game's
own depth and motion, so lighting, skin, faces and materials look closer to
a photo. The minimap, subtitles and menus are not touched.

GEN-LARP does NOT include NVIDIA's model file. You add it yourself.

What you need
-------------
- An NVIDIA RTX graphics card (NVIDIA supports DLSS 5 on RTX 50 cards;
  RTX 40 cards need a build of the model that runs on them).
- A recent NVIDIA driver.
- NVIDIA's model file: nvngx_dlssnr.dll (about 260 MB). Get it yourself;
  GEN-LARP does not include or share it.

How to turn it on
-----------------
1. Put nvngx_dlssnr.dll in THIS folder (dlss5), next to
   nvngx.dll_gen-larp-dlssnr.dll. Do not delete or rename
   nvngx.dll_gen-larp-dlssnr.dll: GEN-LARP needs it to talk to the model.
2. Open GEN-LARP, go to Settings and set Upscaler to "dlss5".
3. Press Play. DLSS 5 starts with the game.

Strength (in the game)
----------------------
Press F10 -> Picture -> "DLSS 5 strength":
  off     DLSS 5 off (plain DLSS)
  weak    natural style, light touch
  medium  natural style, full intensity
  strong  standard style, stronger light and faces (default)
  max     the strongest; may show grain or smearing on some scenes
It changes while you play (2-3 seconds).

Performance
-----------
The model is heavy. Expect about 3 to 6 FPS less on an RTX 4070 at 1080p.
Frame generation (F10) helps. If the game is too slow, use "weak" or "off".

Advanced: tune.txt (optional)
-----------------------------
Make a text file named tune.txt in this folder to override the menu. One
setting per line; it is read again every second while you play:
  strength=1        0 = off, 1 = full (blends the model's picture in)
  style=0           0 standard, 1 natural, 2 cinematic
  intensity=1.5     the model's strength (0 to about 2)
  structure=1.25    fine detail
  tone=1.25         local light and shadow
  skin=-1           skin detail (-1 = follow structure)
Delete tune.txt to go back to the menu's setting.

If it does not work
-------------------
- Check that nvngx_dlssnr.dll is in this folder and Upscaler is "dlss5".
- The log (logs folder) says "DLSS 5 neural rendering: model started" when
  it works, or the reason when it does not.
- If the game crashes with DLSS 5, set Upscaler back to "dlss" and tell us.


بالعربي
========
DLSS 5 هو نموذج الرندر العصبي من NVIDIA. يعمل في GEN-LARP على صورة
اللعبة النهائية قبل الواجهة (الخريطة والنصوص لا تتأثر)، فتصبح الإضاءة
والوجوه والخامات أقرب للصورة الحقيقية.

GEN-LARP لا يحتوي على ملف NVIDIA، يجب أن تضيفه بنفسك.

التشغيل:
1. ضع الملف nvngx_dlssnr.dll في هذا المجلد (dlss5)، بجانب الملف
   nvngx.dll_gen-larp-dlssnr.dll (لا تحذفه ولا تغيّر اسمه).
2. افتح GEN-LARP، ومن الإعدادات اختر Upscaler = dlss5.
3. اضغط Play.

القوة: داخل اللعبة اضغط F10 ثم Picture ثم "DLSS 5 strength"
(off / weak / medium / strong / max). التغيير يطبّق وأنت تلعب.

الأداء: النموذج ثقيل، وينقص حوالي 3 إلى 6 FPS على RTX 4070.
إذا كانت اللعبة بطيئة اختر weak أو off.

المتطلبات: كرت NVIDIA RTX وتعريف حديث. NVIDIA تدعم DLSS 5 على
كروت RTX 50، وكروت RTX 40 تحتاج نسخة من النموذج تعمل عليها.
