# Рукопис · Rukopys

A Mac window that writes a text by hand on sheets of paper, and nothing else. Agents work on the same sheet as the person in front of it.

## Build

```sh
brew install xcodegen
cd apps/rukopys
xcodegen
xcodebuild -project Rukopys.xcodeproj -scheme Rukopys -configuration Release -derivedDataPath build ARCHS=arm64 build
open build/Build/Products/Release/Rukopys.app
```

It needs macOS 15. The build is signed for this Mac only.

## How it is made

| Part | What it knows |
|---|---|
| `crates/rukopys-kernel` | slices of state, commands, undo, a journal of who changed what. Nothing of handwriting |
| `crates/rukopys` | the modules `text`, `look`, `pages`, `file` and `export`; each reads the others only through the state |
| `crates/rukopys-mcp`, `crates/rukopys-door` | a door for agents. Its tools come from the modules, none is listed there |
| `crates/blank` | of it only the module `fill`, which writes into the zones of a PDF form |
| `apps/rukopys` | the window. Its panel is built from what `look` says of its settings, icons and groups included |

`suviy-live`, `suviy-hand`, `suviy-arm` and `suviy-ink` do the writing. Nothing here depends on the editor Suviy; hands of one's own are read from the folder they share, `~/Library/Application Support/Texted/hands`, when the window opens.

### A new module

Implement `Module`: a name, a clean slice, a check of slices from files, commands with a JSON Schema, and `call`. Add it to the list in `open` of `crates/rukopys/src/lib.rs`. Its commands are then there for the window and for agents, its slice is kept in files and can be undone. A new setting of the look is one line in `fields`.

Slow work is given back as `Outcome::Later`, so that it does not keep others from the desk.

## Agents

**Агент → Скопіювати команду для Claude Code** copies a line such as

```sh
claude mcp add rukopys -- '/Applications/Rukopys.app/Contents/MacOS/rukopys-mcp'
```

If the window is open when the agent starts, both have the same sheet: the person sees each change, who made it, and can take it back. Otherwise, or with `--alone`, the agent has a sheet of its own and keeps it with `file_save`.

A good order is `text_set`, `look_preset`, `look_set`, `pages_look`, `export_pdf`. Each answer has a `revision`; given back as `if_revision`, it keeps an agent from writing over what the person has just changed. `desk_journal` tells what happened since.

The window listens on `~/Library/Application Support/Rukopys/desk.sock`, which only this user can open. Each call is a line of JSON, and so is each answer. An agent can write files wherever the user can, but replaces one only when told `replace`. `RUKOPYS_FOLDER` gives a trial window a socket and a draft of its own.

## Files

A `.rukopys` file is JSON: the text, a number for each letter that decides its shape, and the look. Opened again, every letter is as it was. Slices of modules that are not there are kept.

## Limits

- One document at a time, up to 100 000 characters.
- PDF with sharp lines and printing show a pencil as an even grey; its grain is only in PDF with real ink.
- Plain SVG and PDF hold shapes, not text that can be searched.
