# LBF Pack

**Open, extract and create archives** — part of [LBF Tools](https://github.com/LBF-Tools).

[فارسی](README.fa.md)

- **Opens:** zip, 7z, tar, tar.gz / .tgz, tar.xz, tar.zst, gz, xz, zst, cab, lzh / lha.
- **Creates:** zip (Deflate), 7z (LZMA2), tar.gz, tar.xz, tar.zst — zip and 7z with an **AES-256 password**
  (7z also hides file names).
- **Smart extract:** no doubled folders — an archive with one top-level folder extracts as that folder, anything else
  into a folder named after the archive. **Test** checks every file without writing anything.
- **Safe:** nothing that exists is overwritten (a new file or folder becomes "name (2)"), a damaged archive never leaves
  half a file, and entries can never be written outside the destination ("zip slip"). Files from the internet keep their
  mark, so Windows still warns about them.
- **Names and dates:** names Windows can't use are fixed instead of failing; zip and lzh names in old encodings are
  detected (no mojibake for Persian, Arabic, Cyrillic, Chinese or Japanese names); files keep their dates.
- Drag and drop: drop an archive to open it, or files to pack them. Explorer: **Extract here**, **Open with LBF Pack**,
  **Compress with LBF Pack…** (optional, per user). Command line: `lbfpack <archive>`, `lbfpack x <archive>`,
  `lbfpack a <items…>`.

## Install

Portable: download the zip from [Releases](https://github.com/LBF-Tools/lbf-pack/releases), extract it anywhere and run
`lbfpack.exe`. The program is not signed yet, so Windows SmartScreen may warn on first start; `SHA256SUMS` on the release
page lets you check the download.

MIT License.
