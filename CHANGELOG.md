# Changelog

## 0.1.1 — 2027-01-01

- The progress bar is dark in the dark theme, and the selected file can be seen there while the keyboard is somewhere else.
- Settings survive a power cut; a damaged settings file is kept as `….toml.broken`; and when another program holds the file at
  the start, it is no longer replaced by the standard settings.

## 0.1.0 — 2026-12-30

- New SDK crate lbf-archive: detect, list, extract and create; zip (Deflate, AES-256), 7z (LZMA2, AES-256, encrypted headers), tar / tar.gz / tar.xz / tar.zst, gz / xz / zst, cab, lzh; zip-slip protection, name sanitising, legacy zip name encoding detection, smart extract destination.
- Window: open (drop or dialog), list, extract here / to / test with progress and cancel, password field; create panel with format choice; CLI x / a; Explorer verbs (per user); English and Persian UI.
- Not yet: ISO and rar, ALZ/EGG, split volumes, updating existing archives.
- Checked before the first release (2026-12-30), fixed: extracting overwrote existing files without asking, and a damaged
  archive destroyed them; damage at the end of tar.gz went unnoticed; tar archives with links or names such as `a:b`, zip
  files under another extension and archives packed with `./` failed or spilled into the folder; dates were lost; folders
  that could not be read were left out silently; a password typed for a tar format was ignored without a word; the last
  password was reused for the next new archive; large files could not be cancelled; damaged cabinets could crash.
- 7z: small files share a block (2,000 text files: 131 → 14 KB, extracting 6.2 → 0.9 s) and several threads are used
  (187 MB: 37 → 15 s). Cabinets are read folder by folder (200 files: 5.7 → 0.2 s).
- Lists with tens of thousands of entries open at once; errors name the file; the password can be shown.
- Also not yet: Deflate64 (made by Explorer for files over 2 GB), cabinets in several parts.
