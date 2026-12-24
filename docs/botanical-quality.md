# Botanical ornaments and design samples — 2026-11-13

Vine, Leaves and Roots now have a shared botanical generator. Details follow the
waved stem's tangent, alternate sides, and vary size, leaf aspect and curl turns from a stable procedural seed. Stem wavelength, phase and a secondary harmonic vary without moving either endpoint.
Leaves have asymmetrical curved shoulders and a width proportional to their length.
Root forks follow their parent branch. Each feature is rasterized before acceptance:
it must clear previous details, the stem outside its attachment, and both endpoints.
Two bounded size attempts precede omission. A rejected detail leaves the stem intact.
This clearance is local to the ornament, not a new whole-document collision solver.

The Design gallery offers four font/palette/ornament combinations. Its sample uses
the production viewport layout, ornament projection, lace service and editor painter.
It shows a fixed Ukrainian/English sample at 100%, without screen effects. The
current design and sample dimensions key a single retained scene; repeated redraws
reuse glyphs and sprites. Selecting a design changes ordinary appearance settings,
not document contents. There is no separately persisted preset identifier to become
stale after manual adjustments.

Native review caught a discrepancy between a cold sample and a warmed document:
horizontal ligatures previously survived Density = 0. Zero now suppresses all
letter connections and requests no pair tables; paragraph ornaments still render.
Positive densities keep the existing horizontal-ligature policy.

## Procedural composition

Document-position hashes now retain 32 bits instead of reducing each ornament to
four looks. The Pattern control still offers 32 global compositions; within each,
connections and paragraph ornaments derive their own seeds. Nothing rerolls during
redraw or scrolling. New pattern in the Ornament preview, or N with its gallery
focused, saves the next global composition and updates all preview samples. Preview
caches include seed and shape, with one retained slot per style.

Divider wings use S-curves, arches, shoulders, harmonic waves or straight rules.
Mirrored halves share their recipe and surround one of five open focal motifs.
Flourishes now grow from continuous heading/curvature traits rather than a cubic
with an always-present spiral. Reach, height, signed bend, signed tip turn, branching,
spread and variation determine the geometry. Side branches attach to the parent
tangent. A zero variation value fixes the complete recipe, including stroke texture.
The Ornaments → Flourish section exposes all seven sliders and six cached seed samples.
The idea follows [Florilegium's genome model](https://github.com/kevinraymond/florilegium/blob/678a7505162c83b79edaf76a69fadea8d48e4812/docs/species.md)
and curvature-driven growth; no source code or assets were imported. Physical page ornaments use a separate
seeded grammar: nested/linked diamonds, chevrons or frets; flowing leaf sprays; and
cross-stitch rhythms. Frame repeats share a recipe for a coherent border.

Initial artwork has up to 8x source-mask resolution, with a bounded 4x fallback
for larger faces. Botanical stems follow nearby ink lanes; lattice, lozenge, fret
and concentric-circle compositions and several stitch rhythms vary by recipe.
Every painted pixel belongs to exactly one original glyph-mask layer. Existing
saved recipes retain their settings but render with the richer generation rules.

## CPU profile

Local Apple M5, optimized build, 40,001 lines / 3,260,000 UTF-8 bytes. A 1280×800
viewport uses Spleen 8×16 with 150% line height. All three botanical styles are on,
with 60% connection density and paragraph dividers. Twelve warmup frames precede
300 samples per phase; up to 749 letter connections are visible. The typing phase
inserts a Ukrainian character and recomputes wrapping; scroll moves 38 document
lines per sample.

| CPU phase | p50 | p95 | Maximum |
| --- | ---: | ---: | ---: |
| Unchanged viewport | 0.123 ms | 0.188 ms | 0.359 ms |
| Typing and reflow | 0.361 ms | 0.563 ms | 2.042 ms |
| Scrolling | 3.143 ms | 3.464 ms | 4.707 ms |

The warmup maximum was 3.667 ms. Retained dressed sprites used 5,304,831 bytes
(8,192 entries); paragraph sprites used 4,192,932 bytes (2,047 entries), within
their 8 MiB and 4 MiB limits. Scrolling costs more than the former four-look run
(p95 0.445 ms): new document positions now generate their own geometry instead
of reusing four sprites. This is a diversity/cost tradeoff, not a performance gain.
These are one local run's CPU edit/snapshot, layout, selection and draw-command
preparation times. They exclude GPU submission/execution, display latency and the
asynchronous paragraph scanner. The fixture supplies its known blank-row anchors.
They do not establish a speedup over an earlier build or worst-case latency.

Reproduce with:

```sh
cargo test --release -p texted-app profile_botanical_editor -- --ignored --nocapture
```

## Validation

The workspace has 453 passing tests and 14 opt-in tests. Formatting and Clippy with
warnings denied pass. Regression coverage checks 64-seed geometry diversity and row bounds, deterministic variants, translation
invariance, endpoint attachment across shape extremes, leaf spacing over a full
branch, collision rejection, zero-density cache transitions, preset persistence,
keyboard/mouse selection, preview reuse and clipping down to a 160×144 canvas.

Native Metal review uses isolated settings and a 40,001-line document: apply a design,
confirm saved settings and preserved 180% zoom, type Ukrainian text, scroll, and
check the resulting paragraph ornaments. Review sheets also show strokes, dividers,
flourishes and all four design samples. Native screenshots and profile logs are local
evidence under the excluded `.stos/botanical-quality/` directory.

Current seed/initial contact sheets, actual settings/page raster renders and CPU
logs are in `.stos/procedural-patterns/`. The renderer is exercised directly; these
are not substitutes for an observed native GUI interaction.

Parametric-flourish renders, cache/trait checks and updated profile logs are under
`.stos/parametric-flourish/`. The earlier seed-uniqueness test alone was insufficient:
different bitmaps had still shared the same arch-and-spiral silhouette. Review now
includes body curvature, terminal direction, branch topology and direct trait changes.

## A4 composition review

Three original Ukrainian sample texts live in `examples/publication`: a verse with
physical line breaks and indentation, an essay spanning two pages, and a journal
with dates, short paragraphs and repeated initials. They use actual page-worker
composition and preview rendering, not separately positioned mockups.

The review added an independent `opening_divider` switch and corrected three
page-break cases: a rule without its following paragraph, a two-plus-one split of
a short paragraph, and widow protection leaving too few accompanying rows beside
an initial. Rules are considered after lookahead and omitted in favor of ordinary
paragraph spacing if needed. Text, source offsets and user-authored line breaks
remain intact.

Regression checks compare every non-whitespace source character across all pages,
check glyph hit rectangles for overlap and text-bound violations, and check page
motif paths against glyph hit regions. Narrow-screen selector access, old-settings
defaults, project/session persistence and immutable text are covered. The cases are
not exhaustive proofs for every font or document.

Reproduce actual renders and ready-to-open `.textedpub` examples with an absolute
output directory:

```sh
TEXTED_PAGE_EVIDENCE=/absolute/review/directory cargo test -p texted-app --lib composition_samples -- --nocapture
```

Local reviewed pages and projects are in `.stos/a4-composition/`. PDF export and
printing are still the following stage.
