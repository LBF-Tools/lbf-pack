# LBF Pack

**Open, extract and create archives** — part of [LBF Tools](https://github.com/LBF-Tools).

[فارسی](README.fa.md)

- **Opens:** zip, 7z, tar, tar.gz / .tgz, tar.xz, tar.zst, gz, xz, zst, cab, lzh / lha.
- **Creates:** zip (Deflate), 7z (LZMA2), tar.gz, tar.xz, tar.zst — zip and 7z with an **AES-256 password**
  (7z also hides file names).
- **Smart extract:** no doubled folders — an archive with one top-level folder extracts as that folder, anything else
  into a folder named after the archive. **Test** checks every file without keeping anything.
- **Safe:** entries can never be written outside the destination ("zip slip"); names Windows can't use are fixed instead
  of failing; zip file names without the UTF-8 flag are decoded with encoding detection (no mojibake for Persian,
  Arabic, Cyrillic, Chinese or Japanese names).
- Drag and drop: drop an archive to open it, or files to pack them. Explorer: **Extract here**, **Open with LBF Pack**,
  **Compress with LBF Pack…** (optional, per user). Command line: `lbfpack <archive>`, `lbfpack x <archive>`,
  `lbfpack a <items…>`.

MIT License.
