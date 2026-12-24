# flyleaf

A quiet, native reader for PDFs and EPUBs, on Windows and macOS.

Point it at your books folder and it becomes a wall of covers. Open one and everything else gets out of the way.
It's built in Rust with [GPUI](https://www.gpui.rs), and it only ever reads your files: nothing is moved, copied or changed.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/library-night.png">
  <img src="docs/library-day.png" alt="The library: the book you left off, with a line from the page you were on, above a wall of colourful covers">
</picture>

## The library

Colour is the alphabet. A book's first letter picks its colour, so the shelf runs from red to violet and you learn where
things are by eye. Books without a cover get one drawn for them, always the same one.

![The Fiction folder at night, with Adventure, Gothic and Science fiction nested under it in the sidebar](docs/folders.png)

- Folders nest in the sidebar as they do on disk
- Search titles, authors and filenames with `Ctrl K`, or jump by letter down the right edge
- Folders are scanned many at a time, and covers load as you reach them, which suits a library on Google Drive
- Three lights to read in: Day, Dusk and Night

## Reading

![An EPUB at dusk, opening on a chapter with a full-width coloured title](docs/epub.png)

![A PDF with two facing pages side by side on a dark desk](docs/pdf.png)

- The timeline down the right shows chapters, your marks and how far you've come. Hover to preview, click to jump
- Tabs keep several books open, and flyleaf starts on the one you were last reading
- PDFs can show facing pages, and their paper can follow the theme
- Scrolling glides, and a PDF page that fits comes to rest in the middle of the window
- Your place, zoom, colours and text size are remembered for each book

Press `?` in a book for all the keys. The ones worth knowing, with `⌘` in place of `Ctrl` on a Mac except where noted:

| Keys | |
|---|---|
| `j` `k`, `d` `u` | Scroll, half a page |
| `h` `l`, `[` `]` | Previous and next page, chapter |
| `gg` `G` `140G` | Start, end, page 140 |
| `ma` `'a` | Set a mark, go back to it |
| `Ctrl O` `Ctrl I` | Back and forward through jumps (`Ctrl` on a Mac too) |
| `s` | Facing pages (PDF) |
| `t`, `c` | Contents, change the light |
| `gt` `gT`, `Ctrl 1`–`9` | Switch tabs |
| `Esc`, `q` | Back to the library, close the book |

## Install

Get it from [Releases](https://github.com/jedidiahC/flyleaf/releases).

**Windows:** run the `-setup.exe`. It installs just for you, so there's no administrator to ask, and its last page takes
you to where you can make flyleaf your default for PDFs and EPUBs. Run a newer one to update, and uninstall from Settings
like anything else. `--quiet` does it without a window. It needs 64-bit Windows. The app isn't signed, so Windows may warn
you the first time: choose More info, then Run anyway.

If you'd rather not install anything, unzip the `.zip` anywhere, keep the files together and run `flyleaf.exe`.

**macOS:** open the disk image and drag flyleaf to Applications. It needs macOS 13 or later on Apple silicon. The app
isn't notarised, so macOS will stop it the first time: go to System Settings, Privacy & Security, and choose Open Anyway.

To build it yourself, with [Rust](https://rustup.rs) installed:

```
cargo run --release
```

The first run looks for folders that might be your library, then fills in a page as it reads them.
Each tile takes the colour of a book it finds.

![The first run: a patterned page filling with colour as 105 books are counted](docs/welcome.png)

## Working with agents

`flyleaf-mcp` is an [MCP](https://modelcontextprotocol.io) server that lets an assistant read alongside you.
It can search the library, open books, turn pages, read and search the text, look at PDF pages and set marks.
It can't touch the book files.

```
claude mcp add --scope user flyleaf -- <where it is>
```

On Windows it sits next to `flyleaf.exe`. On a Mac it's `/Applications/flyleaf.app/Contents/MacOS/flyleaf-mcp`.
**New gallery**, in the library's sidebar, has this command with your own path filled in, ready to copy.

Other MCP clients take the same path as their command. It controls the window you have open, or opens one. The app listens
on 127.0.0.1 only, with a new token each run.

### Galleries

Agents can also build **galleries**: library pages of their own, such as a course with steps to tick off, a reading list
with notes and page ranges, or a shelf that fills itself from a search.

![A gallery called How to Make a Monster: a course of six gothic tales, each with a note, the first two ticked off](docs/gallery.png)

Ask for one in your own words, or copy a prompt from **New gallery**. Leave that page open and the gallery appears there
when it's made.

## Plugins

Plugins add a panel to the reader. Turn them on in Settings, at the bottom of the library's sidebar.

**Obsidian** comes with flyleaf. Press `n` in a book to see its notes, link others by searching your vault, or start a
new one. `Enter` opens a linked note in Obsidian. The link is a `flyleaf` property in the note, so it survives renaming
the note and you can query it. It's the only thing the plugin changes in a note.

It finds the vault you have open and puts new notes in a `Books` folder, inside Obsidian's own folder for new notes if
you've set one. You can change both under its switch.

A plugin is a small program in any language that answers questions in JSON. [docs/plugins.md](docs/plugins.md) shows how
to write one.

## Shelving without moving files

To file books under other folders and leave the disk alone, map them in `shelves.json`, in [flyleaf's data folder](#for-developers):

```json
{
  "Papers/unsorted": "Papers/Databases",
  "Papers/unsorted/x.pdf": "Maths"
}
```

Keys are files or folders inside the library, and the closest match wins. Refresh the shelf to pick up changes.

## For developers

- `flyleaf <folder>` uses another library, and `--open "<title or path>"` opens a book straight away
- Settings, reading places and saved covers live in the data folder: `%LOCALAPPDATA%\flyleaf` on Windows,
  `~/Library/Application Support/flyleaf` on a Mac. Set `FLYLEAF_DATA` to run a test copy somewhere else
- `cargo xtask package` builds the zip and installer, or the disk image into `target/dist`, and `cargo xtask smoke` starts it and reads a
  book with it. GitHub runs both on every change. Pushing a tag like `v0.5.0` leaves a draft release with both packages
- What differs between Windows and macOS is in `crates/platform`, and in `src/app/frame` for the window's edges.
  Everything else is shared
- PDFium comes from [pdfium-binaries](https://github.com/bblanchon/pdfium-binaries), chromium/8218, win-x64 and mac-arm64.
  To update it, replace both files in `vendor/pdfium/bin`
- Colours, type, spacing and motion are written down in [design/tokens.md](design/tokens.md), with a clickable prototype
  in `design/index.html`

## Licence

flyleaf is under the [MIT licence](LICENSE). The parts it's built with keep their own: Schibsted Grotesk and Literata are
under the SIL Open Font License (in `assets/fonts`), the icons are
from Microsoft's Fluent UI System Icons under the MIT licence (in `assets/fonts/icons`), and PDFium's licences are in
`vendor/pdfium`.

The books in these screenshots are a demo library, mostly public domain classics.
