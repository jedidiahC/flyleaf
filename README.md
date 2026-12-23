# flyleaf

A native Windows reader for PDFs and EPUBs, built with GPUI. Look and measurements: `design/tokens.md`.

- `cargo run --release -- "<your books folder>"` (the folder is remembered after the first run)
- `--open "<title or path>"` opens a book straight away
- `pdfium.dll` is looked for next to the exe, then in `vendor/pdfium/bin` (bblanchon/pdfium-binaries, chromium/8218, win-x64)
- Keys: `?` while reading. Vim-style: `j k d u h l gg G 140G [ ] ma 'a Ctrl-O Ctrl-I`; `s` for facing pages, `S` to shift the pairs
- Tabs: `gt gT 2gt`, `Ctrl-Tab`, `Ctrl-1..9`, `Ctrl-W` or `q` closes, `Esc` goes to the library and leaves books open
- It starts on the book you were last reading, with the other tabs asleep until you open them
- Zoom, colours, facing pages (PDF) and text size (EPUB) are remembered per book
- Folders nest in the sidebar as they do on disk. To shelve books somewhere else without moving any files, map them in
  `%LOCALAPPDATA%\flyleaf\shelves.json`: `{"Papers/unsorted": "Papers/Databases", "Papers/unsorted/x.pdf": "Maths"}`.
  Keys are files or folders inside the library; the closest match wins. Refresh the shelf to pick up changes.
- Settings, reading positions and cover cache: `%LOCALAPPDATA%\flyleaf`. The library itself is only ever read.

## Agents

`flyleaf-mcp.exe` is an MCP server (stdio) that controls the running window, and opens one if there isn't one:

```
claude mcp add --scope user flyleaf -- <path to this repo>\target\release\flyleaf-mcp.exe
```

Any other MCP client takes the same path as its command. Agents can search and show the library, open and close
books, move around, read and search text, look at PDF pages, set marks and change the view. They can't touch book files.
The app listens on 127.0.0.1 only, with a fresh token each run in `%LOCALAPPDATA%\flyleaf\control.json`.

## Galleries

Custom library pages, built by agents with `save_gallery` and kept in `%LOCALAPPDATA%\flyleaf\galleries.json`.
A gallery is a list of sections: `feature`, `row`, `grid`, `list`, `path` (numbered steps you tick off), `text`, `quote`.
Sections hold hand-picked books, with notes and page ranges, or a query that stays up to date.

`FLYLEAF_DATA` points a test copy at another data folder.
