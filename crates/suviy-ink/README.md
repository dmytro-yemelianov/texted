# Paper and what writes on it

A sheet with a relief of fibres, and tools that rub, press and roll over it. No dependencies; strokes in, a picture out.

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

From a terminal, with `hand` of `suviy-hand-tool`:

```sh
hand write cursive "Люба Маріє!" letter.png --tool ballpoint --paper grid --stock notebook --quality cheap
```

A letter there is as high as people write: 3 mm, or 5 mm on ruled paper; `--size` changes it.

## Limits

- The numbers are chosen by eye, not measured on real writing.
- Only pencils and ballpoints so far. Ink that flows, soaks and spreads comes next.
- A sheet has at most 40 million points: an A4 page at 600 dpi.
