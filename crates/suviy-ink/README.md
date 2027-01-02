# Paper and what writes on it

A sheet with a relief of fibres, and tools that rub, press, roll and flow over it. No dependencies; strokes in, a picture out.

```rust
let mut sheet = Sheet::new(148., 105., 1200., Stock::NOTEBOOK, seed)?;   // millimetres, dpi
sheet.print(&page_lines, 0.15, [169, 189, 221]);
Ballpoint::new([38, 58, 150], Refill::PLAIN, seed).write(&mut sheet, strokes);
let rgb = sheet.picture();
```

A stroke is a list of `x`, `y` and the width of the line there. Strokes come in the order they are written in, since the sheet remembers: graphite fills its hollows, and a ball presses a groove. The tools remember too: a lead grows blunt, paste gathers and drops, a ball that slides stays bare for a while. The same seed gives the same picture.

| Paper | |
|---|---|
| `notebook` | a school notebook, a little warm |
| `office` | for printers: whiter and more even |
| `glossy` | coated: pencils go pale and even, a ball finds little hold |
| `drawing` | heavy, with a tooth that breaks a pencil's line |
| `newsprint` | grey and loose, with splinters |
| `kraft` | brown wrapping paper |

`Stock` has their properties one by one, for a paper of your own. `Refill` does the same for a ballpoint: `GOOD`, `PLAIN`, `CHEAP` and `DYING` differ in gaps, clots, colour and shine. A pencil has its softness and how much sand is in its lead.

`Nib` writes with ink that wets the paper, creeps along the fibres and dries. Paper and nib change each other: wet fibres soften and rise, the point catches in them on the way up, a catch drops a blot and flicks ink ahead, and a nib that is not fed fast enough splits its line in two. `Point` has the same four qualities, and `GEL` for a gel pen.

| Ink | |
|---|---|
| `school` | blue, thin and clear, paler where the pen was quick |
| `india` | black, thick and shining; stays where it is |
| `gall` | iron-gall ink of old letters, browned by time |
| `watery` | more water than dye: pale, with a dark edge |

## The hand and what lies under the sheet

Every tool has a `hand`. `press` is how heavy it is, and `uneven` how much its pressure wavers: over a word or two, within a letter, and as a tremble. A hand also leans where it is slow, presses harder on the way down and on the broad lines of a face, and lets go as it leaves the paper. A nib spreads under it, a soft lead is crushed broad, a ball gives more paste and digs a deeper groove.

That is made up from the shape of the strokes. When something knows better, such as [suviy-arm](../suviy-arm/README.md), a tool takes it as `felt`: the pressure, the speed and the slant of the pen at each point. A nib that is pushed ahead of the pen catches on the paper, one that is drawn after it does not, so a left hand spatters more. A lead that lies lower draws a broader line. Live forms and `hand write` do so.

`Sheet::lay_on` puts the sheet on something, before anyone writes:

| Backing | |
|---|---|
| `sheets` | more pages: the usual case |
| `pad` | a thick pad: deep, broad grooves |
| `table` | one sheet on a wooden table: shallow, and the veins come through |
| `glass` | hardly a groove; a ball finds less hold and leaves hollows white |
| `cloth` | the softest, with threads that come through |

### The hand rests

The outer side of the hand lies on the sheet and goes along with the pen. `Palm::new` is told where the hand is at each moment, and `Palm::smear` drags along what was loose where it slid.

| Grip | |
|---|---|
| `right` | below the line and to the right, on empty paper: smears nothing |
| `left` | below the line and to the left: next to nothing |
| `left_side` | behind the pen, on its own line: smears wet ink and graphite |
| `left_hook` | bent around from above: ink there is dry, graphite is not |

`Loose` tells how long ink stays wet, longer on glossy paper than on newsprint. Only the way of the hand along the lines smears; what it carries from one line to another, and the grease it leaves on paper, are not there yet.

### A rubber

`Eraser::CLEAN.rub(&mut sheet, strokes)` goes over the sheet along strokes as wide as its edge. It takes graphite off the tops of the relief, reaches less of what lies in hollows and grooves, spreads a grey haze, and leaves the fibres a little rougher. `Eraser::OLD` is the hard end of an old pencil: it smears more than it takes. `Eraser::INK` has sand in it and grinds ink off with the top of the paper. For the others ink and paste hardly come off. A pencil may write over the place again.

### A rubber stamp

`Stamp::press(&mut sheet, &face)` prints a face: a number for each point of the sheet, 1 where the rubber stands up. Ink flees to the edges, so they are dark and the middle of broad parts is pale. Thin lines carry all the weight and print whole. A dry film breaks up, a wet one closes and spreads along the fibres.

| | |
|---|---|
| `Rubber` | `LASER`, `POLYMER`, `FLASH`, `LINO`, `BRASS`: how sharp, soft and even the face is. Hard ones touch only the hills of the paper |
| `Ink` | `PAD`, `QUICK`, `OIL`, `PIGMENT` |
| `depth` | how deep the ground between the letters is cut, in millimetres |
| `film`, `press`, `lean` | how much ink, how heavy the hand, and which side it leans on |
| `slip`, `bounce` | it slid, or touched twice |
| `wear`, `dirt` | crumbled edges; lint, hairs and ink between the letters |

`Stamp::press_body` takes a `Face`: what stands up, how much higher or lower each place is, and where the ground is. The rubber is a bed of springs, each pulling down its neighbours: a lone line sinks deep, a broad field carries little in its middle, and under a heavy hand the ground comes down and prints. `Rubber::give` is how far it yields. `Stamp::relief` gives the same body as heights, at rest or squeezed, with the load on each place.

`next.take_dents(&sheet)` gives the next page the grooves of the one above. A pencil that passes over them leaves them pale.

From a terminal, with `hand` of `suviy-hand-tool`:

```sh
hand write cursive "Люба Маріє!" letter.jpg --tool ballpoint --paper grid --stock notebook --quality cheap
hand write bastarda "Люба Маріє!" letter.jpg --ink gall --width 120
hand write cursive "Люба Маріє!" letter.jpg --tool pencil_2b --under table --press 1.3 --uneven 0.8
hand write cursive "Люба Маріє!" letter.jpg --tool gel --side left_side --width 120
hand write cursive "Люба Маріє!" letter.jpg --tool pen --pace 1.8
```

A `.jpg` is about a tenth of a `.png` and sooner done; a `.png` loses nothing.

A letter there is as high as people write: 3 mm, or 5 mm on ruled paper; `--size` changes it.

## Limits

- The numbers are chosen by eye, not measured on real writing.
- Strokes of one `write` dry together: a line that crosses another is not darker there.
- No waves in a sheet that was wet, nothing on its back.
- A sheet has at most 40 million points: an A4 page at 600 dpi.

## Speed

Everything runs on the processor. Paper, creeping ink and light are shared out among the cores by rows; the picture does not depend on how many there are. Strokes go one after another, since each depends on what was there before.

`cargo run --release -p suviy-ink --example speed` measures each part and prints a sum over the picture, which must stay the same when something is only made faster.
