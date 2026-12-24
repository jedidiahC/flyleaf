# Writing a plugin

A plugin is a folder with a `plugin.json` in it, inside `%LOCALAPPDATA%\flyleaf\plugins` on Windows or
`~/Library/Application Support/flyleaf/plugins` on a Mac. The folder's name is the
plugin's id. Turn it on in Settings, at the bottom of the library's sidebar.

flyleaf starts the program the first time its panel is opened, keeps it running, and talks to it over stdin and stdout.
It runs with your permissions and isn't sandboxed.

## plugin.json

```json
{
  "flyleaf": 1,
  "name": "Hello",
  "about": "Says where you are.",
  "run": ["python", "hello.py"],
  "icon": "\ue76e",
  "key": "e",
  "search": "Say something"
}
```

| Field | |
|---|---|
| `flyleaf` | Version of this protocol: `1` |
| `name` | Shown on the button and in the list |
| `run` | Program and arguments. The program is looked for in the plugin's folder, next to flyleaf's own program, then on the `PATH`. It starts in the plugin's folder |
| `about` | Optional. One line for the list |
| `icon` | Optional. A [Segoe Fluent Icons](https://learn.microsoft.com/windows/apps/design/style/segoe-fluent-icons-font) character. A Mac has only [the ones flyleaf draws](../src/ui/icons.rs), and shows a puzzle piece for the rest |
| `key` | Optional. Opens the panel from a book. Keys flyleaf already uses keep their meaning |
| `search` | Optional. What the empty search field says |
| `settings` | Optional. Things people can set, described below |

## Questions and answers

Each question is one line of JSON on stdin. Answer with one line on stdout, carrying the same `id`. Use UTF-8, and flush
after each line. Leave when stdin closes. A question that isn't answered in 15 seconds gets the program stopped.

```json
{
  "id": 7,
  "ask": "panel",
  "query": "what's typed in the search field",
  "library": "C:\\Books",
  "book": { "file": "Fiction/Dune.epub", "title": "Dune", "author": "Frank Herbert", "format": "epub" },
  "place": { "unit": "paragraph", "position": 112, "total": 4031, "chapter": "Book One" }
}
```

`ask` is `panel` when the panel opens or the search changes. It's `act` when a row is chosen, and then `action` holds
whatever that row carried. `file` is relative to `library`. `position` counts from 1, in pages for PDFs and paragraphs
for EPUBs. `author` and `chapter` can be null.

Everything in an answer but the `id` is optional:

```json
{
  "id": 7,
  "panel": [
    {
      "title": "A heading",
      "note": "A sentence under it.",
      "rows": [
        {
          "title": "A row",
          "detail": "Smaller, underneath",
          "icon": "\ue70b",
          "action": { "anything": "you like" },
          "side": { "icon": "\ue711", "label": "Remove", "action": { "remove": 3 } }
        }
      ]
    }
  ],
  "open": "https://example.com",
  "error": "Shown above the rows."
}
```

- `panel` replaces what's in the panel. After an `act` it also clears the search, so answer as if `query` were empty
- `open` opens a link in the app it belongs to. It only counts after an `act`
- A row without an `action` can't be chosen. The first 100 rows are shown

## Settings

List them in `plugin.json` and flyleaf shows them under your plugin's switch:

```json
"settings": [
  { "key": "vault", "label": "Vault", "kind": "folder" },
  { "key": "folder", "label": "New notes", "kind": "folder", "within": "vault" },
  { "key": "tag", "label": "Tag", "kind": "text" }
]
```

`kind` is `folder` or `text`. A folder `within` another has to be inside it, and is kept relative to it with forward
slashes, or as an empty string if it's the same folder.

What people choose is saved as strings in `settings.json`, in the folder named by the `FLYLEAF_PLUGIN_DATA` environment
variable. Neither may exist yet. Read the file each time you need it, since it can change while you're running. The
folder is yours to keep other files in.

A plugin with settings is also asked `{ "id": 8, "ask": "settings" }`, without a book, when they're shown or changed.
Answer with what you use for anything not chosen, and an `error` if something won't work:

```json
{ "id": 8, "defaults": { "vault": "C:\\Notes", "folder": "Books", "tag": "" }, "error": null }
```

## A whole plugin

`hello.py`, for the `plugin.json` above:

```python
import json, sys

sys.stdin.reconfigure(encoding="utf-8")
for line in sys.stdin:
    q = json.loads(line)
    place = q["place"]
    where = f"{place['unit']} {place['position']} of {place['total']}"
    rows = [{"title": q["query"] or "Hello", "detail": where, "action": "again"}]
    print(json.dumps({"id": q["id"], "panel": [{"title": q["book"]["title"], "rows": rows}]}), flush=True)
```

For a longer one, see `src/bin/flyleaf-obsidian.rs`.
