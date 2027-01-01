<div dir="rtl">

# LBF Pack

**باز کردن، استخراج و ساختن بایگانی** — بخشی از [LBF Tools](https://github.com/LBF-Tools).

[English](README.md)

- باز می‌کند: zip، 7z، tar و انواع فشردهٔ آن، gz، xz، zst، cab و lzh.
- می‌سازد: zip، 7z، tar.gz، tar.xz و tar.zst؛ zip و 7z با **گذرواژهٔ AES-256**.
- استخراج هوشمند بدون پوشهٔ تکراری، آزمودن سلامت، و ایمن در برابر مسیرهای مخرب.
- نام پرونده‌های فارسی در zipهای قدیمی درست نمایش داده می‌شود.
- هیچ پرونده‌ای رونویسی نمی‌شود (مورد تازه «نام (2)» می‌شود)، از بایگانی آسیب‌دیده پروندهٔ نیمه‌کاره نمی‌ماند و تاریخ پرونده‌ها حفظ می‌شود.
- نصب لازم نیست: فایل zip را از [Releases](https://github.com/LBF-Tools/lbf-pack/releases) بگیرید، باز کنید و `lbfpack.exe` را اجرا کنید. برنامه هنوز امضا نشده است و ویندوز شاید بار نخست هشدار بدهد.

**حذف برنامه:**

1. اگر **افزودن «استخراج همین‌جا»، «باز کردن با LBF Pack» و «فشرده‌سازی با LBF Pack» به Explorer** تیک دارد آن را بردارید.
2. برنامه را ببندید و پوشهٔ آن را پاک کنید.
3. اگر تنظیمات و داده‌ها را هم نمی‌خواهید، `%APPDATA%\LBF\pack` و `%LOCALAPPDATA%\LBF\pack` را (اگر وجود دارند) پاک کنید.

اگر پرونده‌ای به نام `portable` کنار برنامه باشد، داده‌ها در پوشهٔ `data` همان‌جا هستند. تنظیمات مشترک همهٔ ابزارهای LBF در
`%APPDATA%\LBF\common.toml` است.

[سیاست امضای کد (Code signing policy)](https://github.com/LBF-Tools/.github/blob/main/CODE_SIGNING.md) · [حریم خصوصی](https://github.com/LBF-Tools/.github/blob/main/PRIVACY.md)

پروانه: MIT

</div>
