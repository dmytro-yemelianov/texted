# Печатка · Pechatka

A Mac window that designs rubber stamps and shows what they leave on paper: with the rubber, the ink, the hand and the sheet you choose.

## Build

```sh
brew install xcodegen
cd apps/pechatka
xcodegen
xcodebuild -project Pechatka.xcodeproj -scheme Pechatka -configuration Release -derivedDataPath build ARCHS=arm64 build
open build/Build/Products/Release/Pechatka.app
```

It needs macOS 15. The build is signed for this Mac only.

## A stamp

**Макет** is the drawing. The stamp is round, oval, rectangular or triangular, and has parts: lines along the edge, words along it, words in rows, straight lines, ornaments, a solid ground, and pictures of your own, whose edges are traced so that they stay sharp. Parts are dragged; words along the edge go around it. A part with **Вирізати** is cut out of what is under it.

**Відбиток** is the print. Rubber may be cut by laser, of polymer, of foam, of linoleum or brass, new or crumbled. Ink is on water, alcohol or oil, or with pigment; the pad may be dry or dripping, and each print after it is paler. The hand presses, leans, slips or touches twice. Paper and what lies under it are those of Rukopys. How all this behaves is in [suviy-ink](../../crates/suviy-ink/README.md#a-rubber-stamp).

**Гума** is the stamp itself as a body, mirrored, with ink on it. It is turned with the mouse and brought nearer with a pinch. **Під тиском** squeezes it as the paper does, and colours show what each place carries. It is the same relief that prints: letters that stand higher print darker, and if the ground is shallow or the hand heavy, the ground prints too.

### Stamps that change

**Дата** is a date on bands: always today's, or a day you choose, written in six ways. **Номер** is a numerator with a prefix, a step, up to nine digits, and as many prints with one number as you like. It goes on with each new print and after each export; a run of prints has numbers in a row, and the file keeps where it stopped. On both, the digits stand a little unevenly, and the edges of those beside them on the wheel may touch.

A text may be **set of single letters**: each stands a little askew, higher or lower, the rails that hold them print under a heavy hand, and one letter may be put in upside down.

Whatever there is to choose is shown as a picture with its name below: the sides of the stamp, its parts, samples, typefaces, rubbers, inks, papers. They are made by the same modules; agents get them with `look_choices`.

Out come pictures in true size, on paper or as ink alone on nothing; a run of prints, each a little different; and the drawing as SVG, mirrored if it goes to whoever cuts the rubber.

The samples bear made-up names. There is no coat of arms among the ornaments, and the program puts no print on a document by itself. Make stamps that are yours to use: a copied seal of somebody else is a forgery.

## How it is made

| Part | What it knows |
|---|---|
| `crates/rukopys-kernel` | state, commands, undo, files, the socket. Shared with Rukopys and Blank |
| `crates/pechatka` | the modules `design`, `print`, `look` and `export` |
| `crates/pechatka-mcp` | a door for agents, a few lines over `crates/rukopys-door` |
| `apps/pechatka` | the window. Its panel is built from what the modules say |

## Agents

**Агент → Скопіювати команду для Claude Code** copies a line such as

```sh
claude mcp add pechatka -- '/Applications/Pechatka.app/Contents/MacOS/pechatka-mcp'
```

A good order is `design_template` or `design_add`, `look_design`, `print_preset`, `look_print` with `zoom`, `export_picture`, and `design_advance` once numbered prints are kept. The rest is as [in Rukopys](../rukopys/README.md#agents); the trial folder is `PECHATKA_FOLDER`.

## Limits

- Up to 80 parts, 100 mm a side. Words go along round and oval edges only.
- Traced pictures have one tone: no halftones.
- The numbers behind rubber and ink are chosen by eye, not measured. The rubber is reckoned as springs that pull at each other, not as a true solid.
