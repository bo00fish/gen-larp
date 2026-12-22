GEN-LARP - DLSS 5 (NVIDIA neural rendering)
============================================

DLSS 5 is optional. Everything else in GEN-LARP works without it.

What it does
------------
NVIDIA's model goes over the game's finished picture: lighting, skin and
materials look closer to a photo. The minimap, subtitles and menus are not
touched. It costs about 3 to 6 FPS on an RTX 4070 at 1080p.

What you need
-------------
- An NVIDIA RTX card and a recent driver. It does not run on AMD or Intel.
- The model file: nvngx_dlssnr.dll (about 260 MB). It is NVIDIA's, so
  GEN-LARP does not include, share or link to it. You bring your own.
    RTX 50:            NVIDIA's own signed file.
    RTX 20, 30, 40:    NVIDIA has no file for these that we know of. They need
                       a build changed to run on them, at your own risk.
- An upscaler on: DLSS, FSR or XeSS.

How to add it
-------------
1. Open GEN-LARP and go to Settings.
2. Press "DLSS 5 File" and choose your nvngx_dlssnr.dll. The launcher puts
   it in the right folder for its kind. (Or put it in THIS folder yourself.)
3. Turn "DLSS 5 Neural Rendering" on there, or in the game: F10.

If something is wrong
---------------------
- "That is not nvngx_dlssnr.dll": the file has another name or is too small.
- The picture does not change: check that an upscaler is on.
- RTX 40 with 3x or 4x frame generation: on some PCs this hung the card. So
  generation comes down to 2x while DLSS 5 is on. "DLSS 5 With 3x / 4x" keeps
  your number, at your own risk. After a hang DLSS 5 stays off for one run.
- Too slow: lower "Neural Rendering resolution" in F10, or turn it off.


بالعربي
=======

DLSS 5 اختياري. كل شي ثاني بـGEN-LARP يشتغل بدونه.

شنو تحتاج
- كرت NVIDIA RTX وتعريف حديث. ما يشتغل على AMD ولا Intel.
- ملف nvngx_dlssnr.dll (حوالي 260 ميجا). الملف مال NVIDIA، فـGEN-LARP
  ما يحتويه ولا ينشره ولا يحط رابطه. انت تجيبه.
    RTX 50:          ملف NVIDIA الأصلي الموقّع.
    RTX 20 و30 و40:  ما نعرف ملف رسمي من NVIDIA لهاي الكروت. تحتاج نسخة
                     معدّلة تشتغل عليها، على مسؤوليتك.
- رفع الدقة مفعّل: DLSS أو FSR أو XeSS.

شلون تضيفه
1. افتح GEN-LARP وادخل الإعدادات.
2. اضغط "ملف DLSS 5" واختار nvngx_dlssnr.dll. اللانچر يحطه بالمجلد
   الصحيح وحده. (أو حطه انت بهذا المجلد.)
3. شغّل DLSS 5 من نفس الصفحة، أو من داخل اللعبة: F10.

إذا صارت مشكلة
- الصورة ما تغيّرت: تأكد إن رفع الدقة مفعّل.
- RTX 40 ويا توليد 3x أو 4x: عند بعض الأجهزة هذا علّق الكرت، فالتوليد
  ينزل إلى 2x وحده. "DLSS 5 ويا 3x و4x" يبقي رقمك، على مسؤوليتك.
- ثقيل: نزّل دقته من F10، أو طفيه.
