# Handwriting faces as data

A face is a folder of text. It holds no code, so the engine (`suviy-hand`) can open one from a
stranger. The built-in ones are
[`chancery`](../crates/suviy-hand/hands/chancery), [`bastarda`](../crates/suviy-hand/hands/bastarda)
and [`cursive`](../crates/suviy-hand/hands/cursive), the plain hand.

The format is at version 1 and still **unstable**: it may change until more faces use it.

## Trying a face in Suviy

Put the folder into `hands` beside Suviy's settings:

    ~/Library/Application Support/Texted/hands/my-hand/face.toml

The folder may be a link to where you keep the face. It appears under its `name` in
**F9 → Редактор → Текст → Шрифт** with Vector rendering, or as `hand:<id>` in
`vector_typography.family`. Give a copy of a built-in face an `id` and a `name` of its own.

Suviy reads a face again within about a second of a file being saved, and the text on screen
changes at once; a line over the foot of the text says so. If a file has a mistake, the last
good face stays and that line names the file and line. Characters the face lacks are written by the plain hand. When the folder is
gone, the text falls back to Caveat and the setting stays.

A letter keeps its form when others are added, except where a new form takes its share.

## The files

    face.toml       who the face is and how the pen is held
    rules.toml      which form a letter takes, and how capitals sweep out
    letters/*.txt   the letters

`rules.toml` may be missing. The files in `letters` may come in any order.

## Checking a face

    cargo run --release -p suviy-hand-tool -- check FOLDER
    cargo run --release -p suviy-hand-tool -- proof FOLDER [OUT.png]
    cargo run --release -p suviy-hand-tool -- sheet FOLDER [OUT.png]

`check` names the file and line of the first mistake it cannot read past. In a face that reads
well it looks for faults, joins that stop short of the next letter and ink cut by the line, and
fails if there are any. Notes tell what may be meant: missing letters, letters with one form,
places where the pen lifts.

`proof` writes every pair of letters and compares each with the rest of the face. It names the
forms that sit badly next to others: crossed by a join, crowded, or so far apart that the gap
looks like a space. A form to blame for many pairs is named once, the worst first, and the
picture shows only those, under the same numbers. Suspects are for the eye to judge: a join
across «х» is often as it should be. They are not faults, so `proof` never fails because of
them.

`sheet` draws every letter in all its forms, the joins and some words. Letters and forms are
numbered, so a remark can name them. Frames and shading are left out.

## Reading letters off a page

    cargo run --release -p suviy-hand-tool -- trace INDEX [OUT.txt]

An index tells where letters stand on scanned pages. `trace` follows their ink and writes a file
for `letters`. Pages are PNG files, named from the folder of the index; places are in their
pixels, `y` down.

    page scans/one.png  unit 18.5
    letter в  box 611,1930 676,1983  base 1978  cell 616,646  exit base
      602,1961 650,1950 621,1964 676,1974

`unit` is the x-height; a letter may have its own. `box` holds all the ink of the letter and as
little of its neighbours as it can. `cell` is where the letter begins and ends in the line, the
box if it is not given. `exit` is as in the files of letters. Small letters are joined at their
first point, unless they are `fresh`. A letter that comes again is one more form.

The points are hints: where each stroke starts and ends, and between them only what shows the
way at a crossing or round a ring. `;` lifts the pen. The line bridges small gaps in the ink. Where
strokes have run together no line is to be found: write `exact` and give every point.

Letters that could not be read are named, and the others are written all the same. Look at the
result: a line can keep to the ink and still go the wrong way.

## Units

Lengths are in x-heights: the baseline is 0, small letters reach 1, `y` grows upwards.
Letters stand upright; the slant is added later.

## The pen

`[pen]` in `face.toml` sets the size, the slant, the hairline and, with `space`, the gap between words. A pointed pen presses where the
points say so. A broad one is

    nib = { angle = 20, width = 0.14 }

Its edge lies `angle` degrees from the line of writing, so a stroke is wide across the edge and
thin along it, and the letters need no widths. A width given to a point still holds as the least
width there, which is how dots keep their weight.

`[variation]` keeps two writings of a letter from being alike. `stray` is how far every point
wanders, in x-heights, and `weight` how much heavier or lighter a letter may be. `shape`, from 0
to 1, changes the letter as a whole: its width, height and lean, its loops and tails.

An optional `[ink]` makes the line less perfect. Everything is 0 unless given:

| Property | Meaning |
| --- | --- |
| `contrast` | how much wider the way down is than the way up, as a share of the width |
| `taper` | how far a free end thins out, in x-heights |
| `tremor` | how far the hand shakes, in x-heights |
| `rough` | how uneven the edge is, as a share of the width |
| `pale` | how much paler the ink may get where it runs dry, from 0 to 1 |

## Letters

    letter д  width 0.88  entry 0.03,0.5  exit base
      form down  weight 60
        0.52,0.9,0.05 0.3,1,0.05 0.08,0.72,0.055 …
      form up  weight 40  exit lift
        0.44,0.8 0.3,1,0.05 …

- A point is `x,y` or `x,y,width`. Without a width it is a hairline. The pen runs smoothly
  through the points in order.
- `!` after a point is a sharp turn. `;` between points lifts the pen.
- `entry` is where a join arrives: a point, or `low` for letters that begin with a hook on
  the baseline («л», «м», «я»). Their first three points are that hook, which a join
  replaces. Without `entry` nothing joins from the left.
- `exit` is `base`, `high` (from the top, as «о») or `lift` (the default). A form may have
  its own.
- A join lands on the next letter as it was really written, so every form has to pass near
  the `entry`. From a `high` exit the pen lifts before a `low` entry, because the line would
  turn «ол» into «оп»; `sag = 0.38` under `[joins]` in `face.toml` joins them instead and
  gives the line that much room.
- After a `high` exit a letter whose first stroke climbs from low into a loop, as «в» does, is
  entered at the top: the line does not go down to the foot of the loop and back.
- `letter т after с` is a shape for «т» straight after «с».
- A line that begins with `#` is a comment.

Several characters may share a letter: `letter а a  width 1.22`.

## Joins at shared heights

With `heights = true` under `[joins]` every letter hands the pen over at heights all of them
share, and the next one starts there. Without it a join reaches for the ink of the next letter
as it was written. Shared heights are what lets a face become a font file, and they come with
words of their own; a face that mixes the two ways is refused. Such a face has a round nib the
settings can turn, no sweeps and no `after`, and gets frames and shading for text pictures from
the engine.

    letter б  width 1.1  entry middle  exit high
      form first  careful  smooth  leave 0.73,0.6  low 0.54,0.05
        [0.16,0.55] 0.66,0.84 0.42,0.96 …
      marks
        0.28,1.44 ; 0.46,1.46

- `entry middle` lets the engine choose the height at which a join arrives.
- `careful` and `hurried` forms belong to a slow and to a fast hand. A digit alone is
  careful, one among others hurried.
- `[…]` is a lead-in, written only when no letter joins from the left. With `smooth` that
  join flows into the first point instead of turning there.
- `leave` is where the join to the next letter leaves when that is not the last point, `low`
  where it leaves for the hook of «л», «м», «я».
- `marks` are dots, breves and crossbars, written once the word is done.

Accents make letters out of letters:

    accent acute  above
        0.16,0.3 -0.02,0.02
      áéí from aei

An accent lies `above` the letter or goes `through` it. `[accents]` in `face.toml` says where:
`at` across the width, `small` and `capital` for the height, and `crouch` for how much of its
height a capital keeps. `dot 0.42` on a letter says where its dot stands; an accent takes the
dot's place.

## Names and weights

A form's **name** is its identity. Each written letter picks a form by its own seed and the
names, so adding a form takes only its own share of the letters already written and leaves the
rest as they were. Renaming a form reshuffles that letter. `weight` is a form's share against
the others, 1 by default.

## Rules

    [class]
    tails = "рфдзу"

    [[choose]]
    letters = "зру"
    near = "@tails"
    form = "short"

The first rule that fits decides; without one, the weights do. `near` looks at the two
characters on the left. There is no way to look right: ink on the page must not change when
the next letter is typed.

A `[[tail]]` is a way to end a word. Once a space follows, the letter's last stroke runs on:

    [[tail]]
    name = "scroll"
    letters = "@round"
    weight = 2
    length = [0.9, 1.4]
    rise = 0.6
    curl = [0.8, 1.3]

Every property but the name, letters and weight is a number or a range, and each writing takes
its own value from the range. Lengths are in x-heights.

| Property | Meaning |
| --- | --- |
| `length` | how far it runs to the right; required |
| `rise` | how much higher it ends; below zero, lower |
| `bend` | 0 rises evenly; the more, the later and the steeper |
| `dip` | how far it sags on the way |
| `waves`, `swell` | how many waves, and how high they are |
| `loop`, `loop_at` | the radius of a loop on the way, below the line when negative, and its place from 0 to 1 |
| `back`, `depth` | turns under and runs back this far, this deep |
| `curl`, `radius` | the turns of a spiral at the end, to the right when negative, and its size |
| `press`, `tip` | the width in the middle and at the end; a hairline unless given |

Of several tails that suit a letter each writing takes one by `weight`. A tail needs a letter
the pen leaves without lifting, and a face with joins at set heights has none.

A `[[divider]]` is an ornament between the parts of a text or at its end. A line that holds
nothing but its `mark` is written as the ornament:

    [[divider]]
    name = "fir"
    mark = "***"
    width = [6, 8]
    rows = [6, 9]
    narrow = 0.1
    joined = true

| Property | Meaning |
| --- | --- |
| `mark` | 3 to 8 signs |
| `width` | the width of the first row; required |
| `rows`, `gap` | strokes under each other, and how far apart |
| `narrow` | how wide the last row is against the first |
| `fade` | 1 narrows evenly; the less, the sooner |
| `joined` | the pen zigzags from one row into the next |
| `pieces` | dashes each row is broken into |
| `dip`, `waves`, `swell` | how far a row sags, its waves and their height |
| `loops`, `size` | loops along a row and their radius |
| `curl`, `radius` | the turns of a spiral at each end, down when negative, and its size |
| `press`, `tip` | the width in the middle and at the end |

These too are numbers or ranges, except `mark` and `joined`. Of several dividers with one mark
each writing takes one by `weight`. The text keeps its signs: the ornament is only how they look.

`[sweeps.modest]`, `[sweeps.rich]` and `[sweeps.grand]` shape the flourishes of a capital that
begins a word. The engine finds the free ends of its strokes; the numbers say how far the pen
runs (`lead`, `rise`), how wide it turns (`radius`) and how often (`turns`). `room` is the space
kept on the left. A level left out grows nothing.

## Mistakes

Reading stops at the first mistake and names the file and, where there is one, the line:

    letters/ukrainian.txt:42: «0.5» is not x,y or x,y,width

Unknown keys, missing forms, points far outside the letter and oversized files are refused.
