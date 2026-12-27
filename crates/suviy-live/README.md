# Suviy Live

Turns text into living handwriting, for any program: a form filled in a browser, a letter, an animation. No two writings of a letter are the same, letters join, and the pen's pressure and order of strokes are kept. The result is vector ink, so it prints sharply at any size.

It runs where it is called. No text is sent anywhere.

## Try it

```sh
rustup target add wasm32-unknown-unknown
crates/suviy-live/build-web.sh
python3 -m http.server --directory crates/suviy-live/web
```

Open <http://localhost:8000>: a form that is written while you type.

## In a browser

`web/` holds all that is needed: `live.js`, its types and, once built, `suviy_live.wasm`.

```js
import { load } from './live.js';

const engine = await load(fetch('suviy_live.wasm'));
const live = engine.begin({ hand: 'chancery', size: 8, width: 114 }, 'Люба Маріє!');

live.play(document.querySelector('path'));  // the pen writes it
live.text = 'Люба Маріє! Пишу з дороги';    // old letters stay as they are
live.play(document.querySelector('path'));  // and it writes only the new ones
live.path();                                // the ink as the `d` of an SVG path
live.svg;                                   // a whole SVG file
```

## In Rust, C and a terminal

```rust
let mut live = suviy_live::Live::new(suviy_live::Options::default())?;
live.write("Люба Маріє!");
std::fs::write("letter.svg", live.svg())?;
```

C and everything that can call it use `live.h` with the static or dynamic library from `cargo build --release -p suviy-live`.

```sh
cargo run -p suviy-hand-tool -- write chancery "Люба Маріє!" letter.svg
```

A program that wrote the letters before, such as an editor, gives them to `Live::set_written` with their own shapes.

## Underlined, struck out, scribbled over

A pen marks words that are already written, each time a little differently. The stroke comes after the words are done and stays with them while the text around changes.

| Style | Signs | What the pen does |
|---|---|---|
| `underline` | `__text__` | a line under the words |
| `double` | `==text==` | two lines, mostly without lifting the pen |
| `wavy` | `^^text^^` | a wave under the words |
| `strike` | `~~text~~` | a line through them |
| `scribble` | `##text##` | a dense zigzag that hides them |
| `crosses` | `%%text%%` | a row of crosses |
| `ring` | `((text))` | a ring around them |
| `frame` | `[[text]]` | four lines around them |
| `press` | `**text**` | the letters themselves, with a heavy hand |
| `insert` | `{{text}}` | small words above the line: over the words struck or rubbed out before them, or over a tick. The pen is the same, so their line is as wide; the letters are wider and have shorter tails |
| `erase` | `\|\|text\|\|` | rubs them out: their grooves and a pale trace stay. For ink the rubber has sand in it and takes the top of the paper too |

```js
live.marked = 'Чекай ~~у четвер~~ {{у п’ятницю}}';  // a text with signs
live.text = 'Чекай у п’ятницю';                    // or a plain one
live.style(6, 16, 'underline');                    // and a style by places
```

Signs count only as a pair around something within one paragraph; others stay as text. `hand write` reads them too. A scribble covers the ink but not the data: the words are still in the text and in the order of strokes, so it is no way to hide a secret.

## Pens, pencils and paper

A tool changes how wide the line is and how the ink lies, never the way of the pen. Pencils and the ballpoint have a grain, which is vector too and prints sharply. The SVG file has it already; on a page of your own `live.ink(path)` fills the path with it:

```js
live.set({ tool: 'pencil_2b', paper: 'grid' });
live.ink(path);
live.play(path);
live.page.ruling;                                   // the printed lines, if you draw them yourself
```

In C, `live_grain` gives the `<pattern>`. From a terminal: `hand write cursive "Люба Маріє!" letter.svg --tool pencil_2b --paper grid --width 300`. Forms with lines of their own leave `paper` out and set `line`. A name that ends in `.jpg` or `.png` gives a picture of [real paper](../suviy-ink/README.md) instead.

## A real pen

`picture` computes what the pen does to the paper: ink soaks in, creeps along the fibres and dries, a nib catches and drops blots, a ballpoint skips. It gives points, not vectors, and takes about a second for a field, so use it for print and PDF, not while someone types.

```js
const { image, place } = live.picture({ dpi: 600, ink: 'gall', quality: 'cheap' });
context.putImageData(image, 0, 0);  // only the ink, to lay over a form at `place`
live.picture({ stock: 'newsprint', sheet: true });  // the paper as well
```

`under` says what the sheet lies on, `press` how hard the hand presses and `uneven` how much that wavers from letter to letter. `hand` is `right`, `left`, `left_side` or `left_hook`: a left hand that follows the pen smears what is not dry. `pace` is how fast it writes: in a hurry letters become round and flat.

All of this comes of one arm, [suviy-arm](../suviy-arm/README.md): its muscles press the pen, are late, and slide the hand along. On the screen lines stay as they are; only `picture` knows all this.

`unit` tells how many millimetres your unit is. Papers and qualities are listed in [suviy-ink](../suviy-ink/README.md). In Rust it is `Live::on_paper`, in C `live_picture`.

Slips change only what the pen writes: `text` and the places in a page stay those of the text. The same word with the same `seed` always goes wrong in the same way. Words with digits, words with a style, the word being typed and boxes of a form are always written as they stand.

With `erase` a pencil's wrong word is rubbed out and the right one written in its place. The strokes that are gone have `erased` set: `path` leaves them out, an SVG shows them faintly, and real paper keeps their grooves, a little graphite and a grey haze. A pen strikes out instead.

`web/rukopys.html` shows all of this: a text of your own, tools, inks, papers and hands, a magnifier, and the arm at work. Serve the folder `web` after `build-web.sh`. The arm is `live.arm({ hand, press, uneven, pace })`: its answer goes in place of `/*DATA*/null` in `web/arm.html`. In C it is `live_arm`.

## Options

Lengths are in your own unit, such as millimetres of a form. The field begins at its top left corner, and `y` goes down.

| Option | Meaning | Default |
|---|---|---|
| `hand` | `cursive`, `chancery`, `bastarda`, or `own` after `setFace` | `cursive` |
| `size` | the height of a line of letters without a gap | 24 |
| `line` | from one line to the next, such as between the rules of a form | 1.35 × size |
| `width`, `height` | the field; text wraps, and `page.rest` tells where it no longer fits | none |
| `align` | `start`, `center`, `end` | `start` |
| `cell` | the width of a box, for one letter in each | none |
| `fit` | writes smaller, down to 60 %, until the text fits | off |
| `life` | how far lines, words and gaps stray from a ruler, 0 to 1 | 0.5 |
| `typos` | share of words with a slip of the pen: a letter skipped, doubled or swapped | 0 |
| `mistakes` | share of words that are misspelt, as by ear | 0 |
| `doubts` | share of words begun twice, repeated, or left out and put in above the line | 0 |
| `mended` | how many typos and mistakes the writer sees and puts right, 0 to 1 | 0.8 |
| `mend` | how: `any`, `strike`, `scribble`, `above` or `erase` | `any` |
| `speed` | from a careful hand to a hurried one, 0 to 1 | 0.2 |
| `nib` | how far the pen turns to its broad edge, 0 to 1; only for `cursive` | 0 |
| `flourishes` | `off`, `modest`, `rich`, `grand`; for hands that have them | `off` |
| `tool` | `pen` of the face, `ballpoint`, `gel`, `pencil_2h`, `pencil_hb`, `pencil_2b`, `pencil_6b` | `pen` |
| `paper` | `plain`, `lines`, `grid`; sets how far apart lines are unless `line` does, and is drawn in the SVG file | `plain` |
| `seed` | another number, another writing; the same number, the same one | 1 |
| `color` | `#rrggbb`, for the SVG file | `#1f2a5a` |

`page` also gives the rows, every stroke with its points, width and time, and `missing`: the characters that no hand has.

A face of your own is a folder described in [the handwriting format](../../docs/handwriting-format.md). Uneven ink of such a face is not drawn here yet.
