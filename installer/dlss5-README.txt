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
2. Press Play. The model loads with any upscaler (DLSS, DLAA or dlss5)
   and on Series S or Series X.
3. In the game press F10 -> Picture -> "DLSS 5 strength" and choose
   weak, medium, strong or max (off leaves it idle).

Strength (in the game)
----------------------
Press F10 -> Picture -> "DLSS 5 strength":
  off     DLSS 5 off (plain DLSS) (default)
  weak    cinematic style, light touch
  medium  cinematic style, medium
  strong  cinematic style, clear light and faces
  max     the strongest; may show grain or smearing on some scenes
It changes while you play (2-3 seconds).

Under it, in the same menu, you can set each part yourself ("auto"
follows the strength):
  DLSS 5 style            standard / natural / cinematic
  DLSS 5 intensity        how much it relights the picture
  DLSS 5 local structure  fine detail on surfaces
  DLSS 5 local tone       local light and shadow (high looks heavy)
  DLSS 5 skin             detail on faces (high looks plastic)
The look follows the proportions of eziogg's DLSS 5 preconfigured tuning.

Performance
-----------
The model is heavy. Expect about 3 to 6 FPS less on an RTX 4070 at 1080p.
Frame generation (F10) helps. If the game is too slow, use "weak" or "off".

Advanced: tune.txt (optional)
-----------------------------
Make a text file named tune.txt in this folder to override the menu. One
setting per line; it is read again every second while you play:
  strength=1        0 = off, 1 = full (blends the model's picture in)
  style=2           0 standard, 1 natural, 2 cinematic
  intensity=1.5     the model's strength (0 to about 2.5)
  structure=1.1     fine detail
  tone=0.65         local light and shadow
  skin=0.6          skin detail (-1 = follow structure)
Delete tune.txt to go back to the menu's setting.

If it does not work
-------------------
- Check that nvngx_dlssnr.dll is in this folder and F10 -> Picture ->
  "DLSS 5 strength" is not off.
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
2. اضغط Play. النموذج يعمل مع أي Upscaler (DLSS أو DLAA أو dlss5).
3. داخل اللعبة اضغط F10 ثم Picture ثم "DLSS 5 strength" واختر
   weak أو medium أو strong أو max (off يوقفه).

تحتها بنفس القائمة تقدر تضبط: الأسلوب (style)، الشدة (intensity)،
التفاصيل (local structure)، الإضاءة المحلية (local tone)، والبشرة (skin).
"auto" يتبع القوة المختارة. التغيير يطبّق وأنت تلعب.

الأداء: النموذج ثقيل، وينقص حوالي 3 إلى 6 FPS على RTX 4070.
إذا كانت اللعبة بطيئة اختر weak أو off.

المتطلبات: كرت NVIDIA RTX وتعريف حديث. NVIDIA تدعم DLSS 5 على
كروت RTX 50، وكروت RTX 40 تحتاج نسخة من النموذج تعمل عليها.
