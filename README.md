# folio

A native Windows reader for PDFs and EPUBs, built with GPUI. Look and measurements: `design/tokens.md`.

- `cargo run --release -- "<your books folder>"` (the folder is remembered after the first run)
- `--open "<title or path>"` opens a book straight away
- `pdfium.dll` is looked for next to the exe, then in `vendor/pdfium/bin` (bblanchon/pdfium-binaries, chromium/8218, win-x64)
- Settings, reading positions and cover cache: `%LOCALAPPDATA%\folio`. The library itself is only ever read.
