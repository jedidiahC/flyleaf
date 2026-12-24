# flyleaf design tokens

The visual spec for the GPUI build. `index.html` in this folder is the live reference; `styles.css` and `covers.js` are the source of every number here. All sizes are logical px at 100% scaling.

## The idea

Colour is the alphabet. The interface is neutral and has no accent of its own. Each book takes its colour from the first letter of its title, so a title-sorted shelf runs through the spectrum and colour tells you where you are. When a book opens, its colour becomes the room: the fetching screen, chapter openers, the progress line, selection.

Rules that keep it intact:
- Chrome never uses a letter colour except the A to Z rail, the indexing bar and the list swatch.
- PDF covers are set in the grotesk, EPUB covers in the serif. Format is readable without a badge.
- A title is never printed twice. Covers carry it; the caption carries format, length or progress; the status bar gives the full title and filename on hover or focus.

## Theme colours

| Token | Use | Day | Dusk | Night |
|---|---|---|---|---|
| bg | main ground | #FFFFFF | #F6E1D4 | #141416 |
| sunk | title bar, sidebar, inputs, bands | #F3F3F2 | #EFD5C5 | #0D0D0F |
| raise | popovers, active segment | #FFFFFF | #FBECE2 | #212124 |
| hover | hover and pressed fills, kbd | #E9E9E7 | #E6C7B4 | #29292D |
| line | borders, empty tracks | #DEDEDB | #DDBCA8 | #303034 |
| ink | primary text, focus ring | #161616 | #2E1C17 | #ECEBE9 |
| ink2 | secondary text | #565654 | #63463B | #B1B0AE |
| ink3 | captions, counts | #6A6A68 | #6F5044 | #92918F |
| sel | selected row, primary button | #161616 | #2E1C17 | #ECEBE9 |
| sel_ink | text on sel | #FFFFFF | #FBECE2 | #141416 |
| page | EPUB ground | #FFFFFF | #F6E1D4 | #141416 |
| read | EPUB body text | #1B1B1B | #33211B | #CFCDC9 |
| desk | around PDF pages | #2A2A2C | #33241F | #0D0D0F |
| desk2 | PDF bars and thumbnail strip | #202022 | #281B17 | #141416 |
| desk_ink | text on desk | #EDEDEB | #F6E1D4 | #ECEBE9 |
| desk_ink2 | secondary on desk | #B0B0AE | #C9A999 | #A5A4A2 |
| desk_line | lines and hover on desk | #3D3D40 | #4C3730 | #303034 |

PDF page paper. "Match theme" is the default (Day white, Dusk dim, Night dark):

| Paper | Page | Text |
|---|---|---|
| white | #FFFFFF | #1A1A1A |
| dim | #DAD7D1 | #1F1D1A |
| dark | #1D1D20 | #D2D0CC |

Do this to the page bitmap on the CPU after rasterising. For dim, multiply each channel by paper/255. For dark, map luminance linearly so white becomes #1D1D20 and black becomes #D2D0CC; leave clearly saturated image regions alone if that is cheap to detect. Cache per page, zoom and paper.

## Letter palette

Ground, deep, second and pale colour the motif. Ink is the cover text. Letter = first letter of the title after dropping a leading The, A or An. Anything not A to Z uses `#`.

"Night field" and "night ink" replace ground and ink on large areas (continue-reading band, fetching screen, chapter opener, next-chapter button) in Night only. Covers themselves keep the day colours in every theme.

| Letter | Ground | Deep | Second | Pale | Ink | Night field | Night ink |
|---|---|---|---|---|---|---|---|
| A | #D02C2A | #920521 | #F5AE39 | #FEE1D3 | #FFFFFF | #5B1D1E | #FEE1D3 |
| B | #E45128 | #8E0B03 | #EBB432 | #FEE2CE | #17130F | #632B1D | #FEE2CE |
| C | #F0772D | #9D3901 | #DBBC33 | #FDE3C9 | #17130F | #683A1F | #FDE3C9 |
| D | #FB9A32 | #AA5907 | #D15B58 | #F7E6C7 | #17130F | #6C4721 | #F7E6C7 |
| E | #FCB52C | #AE7102 | #CF6139 | #EFE9C7 | #17130F | #6C511E | #EFE9C7 |
| F | #FAD03E | #B38805 | #C96811 | #E8EBC9 | #17130F | #6B5B25 | #E8EBC9 |
| G | #E8DC59 | #A7921F | #BD7200 | #E1EECD | #17130F | #65602F | #E1EECD |
| H | #BDC83A | #827F04 | #B27901 | #DCEFD1 | #17130F | #545824 | #DCEFD1 |
| I | #87AE3A | #566606 | #14DCB6 | #D6F1D6 | #17130F | #404F24 | #D6F1D6 |
| J | #3E7F39 | #285114 | #02D9D1 | #CEF2DF | #FFFFFF | #243D23 | #CEF2DF |
| K | #256E43 | #10431D | #15D7E2 | #CAF2E5 | #FFFFFF | #1A3627 | #CAF2E5 |
| L | #195A44 | #00321E | #17D4F4 | #C7F2EC | #FFFFFF | #162F27 | #C7F2EC |
| M | #167A69 | #034F3E | #4BCEFD | #C6F2F3 | #FFFFFF | #153B36 | #C6F2F3 |
| N | #209993 | #05544C | #72C8FE | #C6F1F9 | #17130F | #194746 | #C6F1F9 |
| O | #41B0BB | #036B6E | #8DC2FE | #C9EFFE | #17130F | #254F55 | #C9EFFE |
| P | #6BBEDA | #307A8B | #009B8E | #D3ECFF | #17130F | #355560 | #D3ECFF |
| Q | #2F9CD8 | #095A7A | #B8B4FD | #DBE9FE | #17130F | #1E4860 | #DBE9FE |
| R | #0772CC | #024E7F | #C9ACFF | #E0E7FF | #FFFFFF | #0F385B | #E0E7FF |
| S | #0A4AC5 | #003169 | #D8A5FE | #E4E6FE | #FFFFFF | #102959 | #E4E6FE |
| T | #28309A | #040B62 | #E89CF9 | #E8E4FD | #FFFFFF | #1C1F48 | #E8E4FD |
| U | #382676 | #130345 | #F996E2 | #EFE1FE | #FFFFFF | #221B3A | #EFE1FE |
| V | #623186 | #351158 | #FE9AC0 | #F9DEF7 | #FFFFFF | #321F41 | #F9DEF7 |
| W | #9A3C99 | #641D6F | #FE9FA5 | #FEDDED | #FFFFFF | #472348 | #FEDDED |
| X | #D15AA3 | #7C2366 | #FEA28E | #FFDEE4 | #17130F | #5C2F4C | #FFDEE4 |
| Y | #EF90AE | #9C5473 | #AF64BB | #FDE0DF | #17130F | #674350 | #FDE0DF |
| Z | #AE2845 | #75002E | #FEA754 | #FDE1DA | #FFFFFF | #4F1C28 | #FDE1DA |
| # | #2B2B2E | #151517 | #8E8E93 | #E4E4E6 | #FFFFFF | #1D1D1F | #E4E4E6 |

Night motif on large fields: deep = mix(deep, #141416, 35%), second = mix(second, #141416, 45%), pale = mix(pale, #141416, 45%). Mixes are plain sRGB per channel. Night field = mix(ground, #141416, 62%).

Progress colour (`bar`): ground in Day and Dusk, second in Night and always in the PDF reader.

## Type

| Family | Use | Weights | Licence |
|---|---|---|---|
| Schibsted Grotesk | interface, PDF covers, chapter titles | 400 500 600 700 | SIL OFL 1.1 |
| Literata | default reading face, EPUB covers, resume quote | 400, 400 italic, 600 | SIL OFL 1.1 |
| Source Serif 4 | reading option | 400, 400 italic, 600 | SIL OFL 1.1 |
| Atkinson Hyperlegible | reading option | 400, 400 italic, 700 | SIL OFL 1.1 |

All four are on Google Fonts and can be bundled; ship each family's OFL text with the app. Bundle static instances rather than variable files, so weights do not depend on variable-font support. Literata and Source Serif have an optical size axis: cut statics near 20pt for text and near 36pt for the quote. Chinese falls back to Microsoft YaHei UI, then Noto Sans SC (SIL OFL 1.1) if bundled.

| Style | Family | Size/line | Weight | Tracking |
|---|---|---|---|---|
| Interface | Schibsted | 14/20 | 400, 500, 600 | 0 |
| Small | Schibsted | 13/20 | 400 | 0 |
| Rail letter | Schibsted | 12/12 | 400, current 700 | 0 |
| App name | Schibsted | 15/20 | 700 | -0.02em |
| View title | Schibsted | 24/30 | 700 | -0.025em |
| Message title | Schibsted | 32/36 | 700 | -0.03em |
| Message body | Schibsted | 16/25 | 400 | 0 |
| Resume title (no quote) | Schibsted | 40/42 | 700 | -0.03em |
| Resume quote | Literata | 27/36 | 400 | -0.01em |
| Chapter title | Schibsted | 54/56 | 700 | -0.035em |
| Reading text | chosen face | 20/33 default | 400 | 0 |

If letter spacing is not available in GPUI text, skip it; nothing depends on it. Avoid Schibsted's tabular figures: they put a gap around commas.

Reading controls: size 14 to 32, step 1, default 20. Line width 480 to 840, step 40, default 640. Line spacing 1.35 to 2.00, step 0.05, default 1.65, line height rounded to a whole px.
Paragraphs: no gap, 1.4em first-line indent except after a chapter opener. First line of a chapter weight 600. Verse: italic, 2.8em left inset, half a line above and below. Section numbers: Schibsted 600, centred. Ragged right, never justified.

## Space, shape, depth, motion

- Spacing steps in use: 4, 8, 12, 16, 20, 24, 28, 36, 40, 56, 72.
- Radii: cover 2, segment 4, control and row 6, band 8, popover 10, pill 13.
- Focus: 2px solid ink, 2px offset. Covers: 3px, 3px offset. Thumbnail current page: 3px `bar`, 3px offset.

| Shadow | Day and Dusk | Night |
|---|---|---|
| cover | 0 1 2 rgba(0,0,0,.20), 0 5 12 rgba(0,0,0,.10) | 0 1 2 .60, 0 5 12 .40 |
| cover hover | 0 2 4 .22, 0 14 28 .18 | 0 2 4 .60, 0 14 28 .55 |
| popover | 0 2 6 .10, 0 16 44 .18, plus 1px `line` ring | 0 2 6 .50, 0 16 44 .60, plus ring |
| PDF page | 0 2 6 .35, 0 12 36 .28 | same |

Easing everywhere: cubic-bezier(0.2, 0.7, 0.2, 1).

| Motion | Duration |
|---|---|
| popover in (opacity) | 140ms |
| cover hover shadow, rail width | 160ms |
| view in, reader chrome in and out (opacity) | 200ms |
| fetching screen in | 220ms |
| title bar colour change | 240ms |
| cover art arriving (opacity) | 280ms |
| continue-reading band colour change | 320ms |
| reader chrome idle before hiding | 2600ms |

Scrolling, by key or wheel, and turning pages: critically damped at 24/s, about 250ms for a tap, speed carried from one press to the next. Turns of more than two pages slide the last one only. Jumps (gg, G, marks, chapters) land at once. PDF pages that fit rest in the middle of the window; stop within 20% of that, heading for it, and after 130ms the page is nudged there at 11/s. By wheel it's 35%, and slipping off a page brings it back too, after 350ms.

With reduced motion on: every duration 0, page turns jump. Nothing moves position on hover.

## Generated cover

Ratio 2:3. Width w, height 1.5w. Deterministic from the title, so nothing is stored. The generated cover is also the loading state: ground and title draw on the first frame, the motif or the real cover fades in over it later. No skeletons.

- Hinge: 1px line, rgba(0,0,0,.16), at x = 0.035w, full height.
- Title: left and right inset 0.08w, top 0.075w, line height 1.06, weight 700 grotesk (PDF) or 600 serif (EPUB).
- Title size by character count n: n <= 12: .165w. <= 24: .132w. <= 42: .108w. <= 80: .088w. Longer: .072w.
  Then cap at .84w / (longest word length x k), k = .585 grotesk, .60 serif. Words split on spaces and hyphens. Floor .06w.
- Lines: floor(.64w / (size x 1.06)), then ellipsis.
- Motif box: full width, bottom half (0.75w tall, a 4:3 box). Clip to the cover.
- On a field of its own colour (continue band, fetching) add a 1px outline, field ink at 32%.

Motifs. s = FNV-1a hash of the title; v = [0,0,2,3,4,5,6,1][s mod 8]. 0 and 1 share one generator, seeded differently per title.

| v | Drawing | Built from |
|---|---|---|
| 0, 1 | 4 by 3 tiles: quarter circle 50%, dot 14%, leaf 14%, square 10%, empty 12% | one div per tile, per-corner radii |
| 2 | two half-width quarter circles, one dot | 3 divs |
| 3 | four nested quarter circles in a bottom corner, widths 75, 57, 39, 21% | 4 divs, largest first |
| 4 | seven stair columns, heights 18% to 96%, rising or falling | 7 divs |
| 5 | three concentric circles cut by the bottom edge, widths 72, 48, 24% | 3 divs |
| 6 | an arch on a striped base | 4 divs |

Exact coordinates are in `covers.js`, function `motif`. A quarter circle is a square with one corner radius equal to its side; a leaf has two opposite corners rounded.

Unreadable file: no fill, 1.5px ink3 outline, title in ink2, "Can't open" 13px at bottom left.

Titles from untidy files: drop the extension, turn underscores and hyphens used as separators into spaces, collapse repeats. Keep the original filename for the status bar and for search.

## Window and library

| Part | Size |
|---|---|
| Reference window, minimum | 1440 x 900, 900 x 600 |
| Title bar | 40 high; window buttons 46 x 40; takes the view's colour |
| Logomark | the icon's two leaves at 16 high, gap 7, app name, all in the bar's ink, or `ink` over an EPUB. In a book: name and lower leaf 60%, upper leaf 32%. On hover: 80% and 44%. In the library: 100% and 55%, at once, and the bar cuts to its colour too. No hover fill, no pressed state |
| Sidebar | 232 wide, 216 below 1180; padding 8; rows 32 high, padding 10, radius 6 |
| Continue-reading band | 328 high, 280 when the window is under 760 high; inset 40 (28 below 1180); cover 160; gap 36; text max 620 |
| Other open books | up to 4 covers, 92 wide, gap 16; 2 below 1180; none below 1020 |
| Toolbar | 72 high, sticks to the top of the scroll area; controls 36 high; search 240 (190, then 150) |
| Status bar | 40 high, 1px top line; level with the sidebar's last row |
| Galleries in the sidebar | always there, above Folders. The last row is New gallery, which opens the page on connecting an assistant and asking for one |
| Sidebar footer | one row: Settings, and a button that changes the light. Everything else you can set is in the Settings sheet, 460 wide, opening beside it |
| Band message | radius 8, padding 14 x 18, margin 40 |

Cover grid: minimum cover width 116, 148 or 188 (small, medium, large) with gaps 20, 26, 30. Columns = floor((W + gap) / (min + gap)); cover width = floor((W - (cols - 1) x gap) / cols). Row height = 1.5w + 48 (30 caption, 18 space). Rows are uniform, so `uniform_list` over rows fits. Overscan two rows.

List: rows 44 high, radius 6, padding 12. Columns 20 swatch, flexible title, 180 author or folder, 56 format, 72 length or progress, 110 last opened; gap 14.

A to Z rail: 36 wide on the right edge of the main area, from 4 below the toolbar to 44 above the window bottom. 27 equal segments, gap 2. Bar 6 wide, 10 when hovered or current. Under 390 high, show only the current letter. Show it only when sorted by title with 60 or more books. Letters with no books are 35% opacity and disabled.

The band appears on All books only, without search or filter. Clicking another open book changes the band to that book; its cover or Continue opens it. For an EPUB, quote a sentence near the saved position, 50 to 125 characters. For a PDF, show the title and page.

## EPUB reader

- Top bar 52 over the text, bottom bar about 50. Both fade together. Shown at the chapter start, on pointer within 90 of the top or 70 of the bottom, or when a control has focus. Hidden by scrolling or after 2600ms.
- What stays while reading: one 3px line along the bottom, one segment per part of the book, width by word count, 2 gap, filled with `bar`. Segments are 7 high on hover and clickable.
- Chapter opener: 46% of window height, max 420, letter field colour. Text sits 40 above its bottom edge, aligned to the reading column. Motif 4:3 at full height on the right, seeded with title + chapter index.
- Text column: padding 56 top, 120 bottom. Page turn = visible height less two lines and 52.
- Contents: 340 wide, 12 from the left, 60 from the top. Rows min 36, minutes on the right (240 words a minute).
- Type panel: 320 wide, 12 from the right, padding 16. Theme tiles 72 high, face tiles 60, setting rows 44.

## PDF reader

- Top bar 52 on desk2 with a 1px desk_line. Page field 44 x 30, centred in the window.
- Thumbnail strip 176 wide; thumbnails 120 wide, 14 apart.
- Pages: 24 padding, 20 apart. Fit width uses pane width less 56, capped at 145%. Fit page uses pane height less 48.
- Zoom steps: 50, 67, 80, 90, 100, 110, 125, 150, 175, 200, 300%. Ctrl and wheel zooms.
- While a page rasterises, show the previous bitmap scaled, or blank paper. Never a spinner on the page.

## Shortcuts

Library: Ctrl K or / search, arrows move, Enter opens, Shift + letter jumps, Ctrl + and - cover size, Esc steps out (search, then folder).
Both readers: Esc back, Space and Shift Space, PageUp and PageDown, D next theme, F11 full screen, T contents or thumbnails, + and - size or zoom.
EPUB: A type panel. PDF: G page field, W fit width, F fit page, Home, End. Anywhere: ? shortcut list.

## Setup

The installer and uninstaller are flyleaf itself, laid out like the first run: endpaper on the left, quiet pages on the right.

| Part | Size |
|---|---|
| Window | 920 x 620, fixed; title bar as everywhere, without maximise |
| Endpaper | 440 wide, blank at first. Tiles take their colours as files go in, over 1.8s, then sort A to Z. Uninstalling starts sorted and drains |
| Pages | i asks, ii counts, iii finishes. 56 padding, same type as the first run |
| File icons | a generated cover: P's colours and the grotesk for PDF, E's and the serif for EPUB. The word from 48 up |

## Copy for the awkward moments

| State | Words |
|---|---|
| Indexing | Reading your shelves: 642 of 1,583. Anything you can see is ready to open. They sort themselves out once the last one is in. |
| Fetching | Fetching from Drive / 9.9 of 37.2 MB / After this it opens straight away. / Cancel |
| Fetching, slow (after 4s) | Drive is being slow. You can go back to the library and this will carry on without you. / Keep browsing |
| Drive missing | Google Drive isn't connected. The 88 books kept on this PC still open. The rest come back when Drive does. / Try again |
| Not on this PC, Drive missing | This book is still on Drive. Google Drive isn't connected, and there is no copy on this PC yet. Once Drive is back it takes about two seconds to fetch. |
| Unreadable, empty file | This one won't open. The file is empty, so the upload to Drive probably never finished. If you still have the original, copying it over this one will fix it. |
| Empty folder | 日本語 is empty. Put a PDF or EPUB in this folder on Drive and it will turn up here by itself. |
| No results | Nothing matches "marginalia" in Design. Search looks at titles, authors and filenames. A shorter word often finds a badly named file. / Look in all 1,583 books / Clear search |

While indexing, append books in the order found and sort once at the end, so covers do not jump under the pointer.
If a book fetches in under 150ms, skip the fetching screen.
