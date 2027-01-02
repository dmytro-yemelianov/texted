# Бланк · Blank

A Mac window that makes paper forms with zones to write in. Each zone says where to write and how: to a person with a pen, to any PDF reader, and to a program that writes by hand.

## Build

```sh
brew install xcodegen
cd apps/blank
xcodegen
xcodebuild -project Blank.xcodeproj -scheme Blank -configuration Release -derivedDataPath build ARCHS=arm64 build
open build/Build/Products/Release/Blank.app
```

It needs macOS 15. The build is signed for this Mac only.

## A blank

It is a list of blocks. Blocks whose widths make twelve twelfths or less together stand side by side; the rest follows by itself. There are titles, texts, lines, boxes for letters, ticks, choices, dates, and places for a signature and a stamp.

**PDF для заповнення** is a PDF form. In Preview or Acrobat its zones are fields with hints, limits and letters in boxes. **PDF для друку** has no fields and puts as many small blanks on an A4 sheet as fit.

**Заповнити бланк…** writes into the zones by hand, here and in Rukopys. It takes what somebody has typed into the PDF already, and asks for the rest. It works with forms of other programs too. Written zones are no fields any more; the others stay so. A signature or a stamp is never written: that is for a person.

### The blank ф-1

It is appendix 1 to the rules of order 360 of the Ministry of Health, as amended by orders [494](https://moz.gov.ua/uploads/9/45103-dn_494_15032023_dod1.pdf) of 15 March 2023 and 1333 of 21 July 2023. The last edition compared is that [of 12 June 2026](https://www.apteka.ua/article/70661); look for a newer one before printing many.

- Both sides, and the part above the cutting line, which stays with the doctor. A test compares every word. The rules (section III, 2) forbid printing anything else, so there are no stars, hints or frames; what the rules say of a zone is in its PDF field.
- The number is set in type, never by hand. In print the blanks are numbered one after another.
- What applies is underlined: the age, the payment, and thirty or ninety days.
- The number, the date and the patient are one field each for both parts.
- The order sets no size for ф-1. This one is A5, two to an A4 sheet, with the backs on every second page.

## How it is made

| Part | What it knows |
|---|---|
| `crates/rukopys-kernel` | state, commands, undo, files, the socket. Shared with Rukopys |
| `crates/blank` | the modules `form`, `pages`, `export` and `fill` |
| `crates/blank-mcp` | a door for agents, a few lines over `crates/rukopys-door` |
| `apps/blank` | the window. Its panel is built from what `form` says of blocks |
| `apps/shared` | what both windows have: the desk, settings, messages, the filling in |

`fill` needs none of the other modules, so Rukopys has it in its list too.

### What a field carries

Besides what PDF itself has for it, each field has the key `SuviyZone`: a text with JSON of the zone. Lengths are in millimetres.

| Key | What it says |
|---|---|
| `way` | `lines`, `cells`, `tick`, `underline` or `sign` |
| `count`, `most` | how many lines or boxes; the most characters, 0 for any |
| `letter`, `line` | the height of a small letter; from one line to the next |
| `only` | `any` or `digits` |
| `printed` | set in type, not written |
| `hand`, `tool`, `color` | what it is meant to be written with |

Preview's own library, PDFKit, keeps this key when it saves. Without it the size of a field and the flags of PDF have to do.

## Agents

**Агент → Скопіювати команду для Claude Code** copies a line such as

```sh
claude mcp add blank -- '/Applications/Blank.app/Contents/MacOS/blank-mcp'
```

A good order is `form_template` or `form_add`, `pages_look`, `export_pdf`. To fill in a PDF: `fill_read`, then `fill_write`. The rest is as [in Rukopys](../rukopys/README.md#agents); the trial folder is `BLANK_FOLDER`.

## Limits

- Up to 300 blocks and 50 sheets. Blocks cannot be put at any point of a sheet.
- Protected, signed, XFA and turned PDFs are refused by `fill_write`.
- PT Sans is whole in each PDF, about half a megabyte, so that any letter can be typed.
