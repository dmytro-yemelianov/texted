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

`[sweeps.modest]`, `[sweeps.rich]` and `[sweeps.grand]` shape the flourishes of a capital that
begins a word. The engine finds the free ends of its strokes; the numbers say how far the pen
runs (`lead`, `rise`), how wide it turns (`radius`) and how often (`turns`). `room` is the space
kept on the left. A level left out grows nothing.

## Mistakes

Reading stops at the first mistake and names the file and, where there is one, the line:

    letters/ukrainian.txt:42: «0.5» is not x,y or x,y,width

Unknown keys, missing forms, points far outside the letter and oversized files are refused.
