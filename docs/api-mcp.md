# API and MCP access

The `texted-app` Rust library exposes versioned A4 settings in
`texted_app::publication::Settings`, plus validated `load` and atomic `save`
functions in `texted_app::publication_project` for `.textedpub` files. The
existing `Appearance` and `Visuals` types expose the complete serializable
appearance model, including bitmap typography, ligatures, screen effects,
ornamental motifs, and shape controls. `texted_app::preferences::{load,
save_file}` reads and validates the same appearance file used by Suviy.

The `texted-mcp` executable and existing MCP registrations remain supported as compatibility aliases. The preferred executable name is now `suviy-mcp`.

## MCP server

Since v0.4.0 the server ships inside the application. Register it with:

```sh
codex mcp add suviy -- /Applications/Suviy.app/Contents/MacOS/suviy-mcp
```

To build it from source instead:

```sh
cargo build --release -p texted-mcp
install -d ~/.local/bin
install -m 755 target/release/suviy-mcp ~/.local/bin/suviy-mcp
codex mcp add suviy -- ~/.local/bin/suviy-mcp
```

For Codex, either command registers the local stdio server in
the global Codex configuration. Restart/reload Codex if the tools do not show
up in the current session. Other clients can register the binary directly as
an stdio MCP server:

```json
{
  "mcpServers": {
    "suviy": {
      "command": "/Applications/Suviy.app/Contents/MacOS/suviy-mcp",
      "env": {
        "TEXTED_SETTINGS_PATH": "/absolute/path/to/appearance.json"
      }
    }
  }
}
```

If `TEXTED_SETTINGS_PATH` is omitted, the server uses Suviy's normal
`~/Library/Application Support/Texted/appearance.json` path.

A failed call returns its message with the protocol's `isError` flag set.

Tools (22):

- `prepare_diary_entry`, `read_diary_entry`, `append_diary_entry` manage local
  dated UTF-8 diary files; their date/directory arguments support the GUI workflow.
- `get_appearance` / `set_appearance` read and validate the complete appearance
  JSON, including defaulted visual settings. Use the returned settings as the
  payload for whole-appearance updates.
- `list_appearance_options` returns valid theme, font, framebuffer, and cursor
  IDs with readable names.
- `get_ornament_settings` / `set_ornament_settings` read and patch lace JSON.
  Nested style values merge, so changing a shape slider preserves other
  ornament controls. `list_ornament_styles` returns supported styles, and
  `list_embroidery_patterns` returns the built-in UPA pattern IDs and metadata.
- `list_publication_paragraphs` / `set_publication_paragraph` inspect and change
  source-bound roles and per-section variants in a project.
- `read_publication_project` / `write_publication_project` read and atomically
  write self-contained `.textedpub` files with the GUI's size/version checks.
  Writing requires a `.textedpub` path and replaces an existing file only when it
  is a valid project. Saved handwriting is kept; paragraph roles are kept when
  `paragraphs_json` is omitted and cleared by `[]`.

- `export_publication_pdf` takes `path`, `text` and `settings_json`, and returns
  `{ "path": "…", "report": { "pages": 2, "bytes": 105252, "unsupported_clusters": 0 } }`.
  The path must end in `.pdf`. An existing file is replaced only if it is a PDF,
  atomically and after successful generation.
- `print_publication` takes `text` and `settings_json`, prepares the same PDF and
  launches the native macOS print panel. Its result is
  `{ "status": "dialog_requested", "request": { "process_id": 123, "report": { … } } }`.
  Only confirmation in the system panel submits a print job; the response does
  not report print completion. The normal temporary input is removed when the
  panel process exits. Install `Suviy.app` in `/Applications`, place `suviy`
  beside the MCP executable, or set `SUVIY_APP_PATH` to its executable path.

Both publication tools run composition on a blocking worker; one publication
job is accepted at a time per server. They use the same page settings as projects,
including defaults for missing fields in `settings_json` (pass `"{}"` or omit it for all defaults). Export limits are 8 MiB of
UTF‑8 text, 4,096 pages and 64 MiB of generated PDF.

The Rust equivalents are `publication_pdf::{export_pdf, export_snapshot}` and
`publication_print::request_print`. Hosts with a running macOS application loop
can call `publication_print::show` on the main thread with an existing PDF.
The GUI exposes **File → Export PDF…**, **File → Print…** and **Cmd+P**;
**F8** still opens the A4 preview. Export uses the shared path completer and
overwrite confirmation. PDF contains embedded vector bitmap contours, colored
initial layers, vector decoration and Unicode text maps. Complex unsupported
graphemes keep the preview's replacement box while copying retains the source
cluster. This is PDF 1.7; PDF/A and PDF/UA conformance are not asserted.

Appearance changes written by MCP persist atomically. A running Suviy instance
reads settings at startup, so restart it after external changes. Per-document
page settings remain part of `.textedpub` files and are persisted with tabs in
session restoration.

The graphical file path field supports live suggestions: type a prefix, press
Tab to complete it, use Up/Down to choose, and press Enter to accept.

## Reusable compositions

F8 → **Style** applies **Вірш**, **Есе** or **Щоденник**, or a custom saved recipe.
The selector follows Render, with Opening/Ending and **Save composition** beside it. Tab follows
visual control order; opening preview focuses Render. Selection changes formatting
only; Escape dismisses the selector without applying its highlighted option.
The preview redraws the current document using the accepted recipe.

**Save composition** opens an editable name field. Saving the same custom name
updates it; the dialog states this before Save. Names are trimmed, case-insensitive
for identity and limited to 48 characters / 120 UTF‑8 bytes. Built-in names/IDs are
reserved for new recipes; existing custom recipes keep their own IDs even if a later built-in adopts their name. Text, document paths and viewing zoom are not stored. A missing font
becomes Spleen so a recipe keeps its font across documents. Applying a recipe
copies settings into the tab and `.textedpub`; later library updates do not change
that document automatically. Opening F8 refreshes the library from disk.

The public Rust API is `texted_app::publication_styles::{builtins, list, resolve,
save, default_directory}`. Built-in IDs are `verse`, `essay`, `journal`, `chronicle` and `manuscript`; custom IDs
are returned by `save` and `list` and should be treated as opaque. Each custom
recipe has an atomic JSON file in `publication-styles` beside the appearance file.
`SUVIY_STYLES_DIR` overrides the directory for both GUI and MCP. The library accepts
128 saved recipes, reads at most 512 directory entries and limits each file to
64 KiB. Invalid recipe files are reported as catalog warnings while valid recipes
remain available. Explicit replacement affects only the named file.

`chronicle` (Літопис) uses Vector, a wine palette and geometric initials/frame.
`manuscript` (Рукопис) uses Vector, a forest palette and interlaced initials with botanical framing. Both treat the first unmarked paragraph as a rubric (illuminated for manuscript), reserve a finial, and keep later initials for section openings. Explicit paragraph roles override that opening. Existing verse/essay/journal settings are unchanged.

MCP tools:

- `list_publication_styles` returns `{ "styles": […], "warnings": […] }`, including
  IDs, names, built-in flags and complete settings.
- `get_publication_style` takes `id` and returns its settings.
- `save_publication_style` takes `name`, `settings_json` and optional `replace`
  (default `false`). Updating an existing custom name requires `replace: true`.

`write_publication_project`, `export_publication_pdf` and `print_publication`
accept **either** `style_id` **or** `settings_json`. Both together are rejected;
omitting both uses publication defaults. Existing callers using `settings_json`
remain supported. For example:

```json
{
  "path": "/absolute/path/to/essay.pdf",
  "text": "Папір береже написане.\n",
  "style_id": "essay"
}
```

Pass that object to `export_publication_pdf`; use a `.textedpub` destination with
`write_publication_project`, or omit `path` with `print_publication`. These tools
use the same resolved settings as F8 and preserve the supplied text.

## Initial artwork in publication settings

`settings_json` accepts `initial_art: {"pattern":"botanical","palette":"forest","seed":42}`.
Patterns: `mixed`, `botanical`, `geometric`, `embroidered`, `manuscript`. Palettes: `automatic`,
`wine`, `indigo`, `forest`, `ink` (one dark ink). Seed is an unsigned 32-bit integer. Missing fields
receive defaults (`mixed`, `automatic`, `0`), including older `.textedpub` files.
`list_appearance_options` includes `initial_patterns`, `initial_palettes` and
`publication_defaults` for discovery. The Rust types live in `publication`.
The same letter and recipe produce the same artwork regardless of source offset.

## Vector and Pixel publication rendering

F8 → **Render → Vector / Pixel** switches the whole document presentation.
`settings_json` accepts `"render_mode": "vector"` or `"pixel"`. Missing mode defaults
to Pixel for existing projects, sessions and compositions. New settings preserve
the same default; use the first F8 control to choose Vector. The setting round-trips
through all project, session, composition, PDF and print APIs. Unknown modes are
rejected. Applying a saved composition also applies its saved renderer.

Vector uses the bundled, unmodified Cormorant Garamond variable font at weight 400,
with Ukrainian coverage tested for all uppercase/lowercase letters. It requires
no system fonts or network access. Provenance and the SIL OFL license are bundled
in `assets/fonts/outline/` and described in the font NOTICE. The Font selector in
Vector offers that face; the chosen bitmap font is retained for switching back.
Proportional advances drive pagination. Initials use actual letter outlines with
botanical, geometric or stitch ornaments, according to the selected Art recipe.
They reserve their full decorated width in the text flow.

Preview rasterizes the shared paths into antialiased masks and uses smooth
sampling in Metal and CPU rendering. Body masks retain ink bearings rather than
clipping them to the advance width. Raster quality can change with zoom while
physical geometry remains fixed. Long frame sides are split into bounded masks
that fit the existing 1024² atlas. Pixel mode continues to use nearest sampling.
PDF embeds original font outlines and ornamental paths as vector operations,
with Unicode maps and ActualText; it does not embed a screenshot of the preview.
Switching renderers changes the font metrics and may change line/page breaks.

`list_appearance_options` includes `publication_render_modes`,
`publication_vector_font` and `publication_defaults.render_mode`. For example,
pass `"settings_json": "{\"render_mode\":\"vector\"}"` to PDF/project/print tools.
The Rust types are `publication::RenderMode` and `publication::Settings`;
`publication_vector::{layout, advance, ink, body, initial, Scene}` expose layout
and reusable outline scenes. `texted_layout::page::layout_page_with_metrics`
accepts caller-supplied proportional advances without depending on font libraries.

Vector mode currently uses one outline face and renders individual supported
graphemes. Full OpenType shaping, automatic ligatures and combined accent shaping
remain future work; complex unsupported clusters retain the replacement-box and
Unicode-copy behavior described below. Pixel Grid/Detail/Dither controls affect
Pixel manuscript art and are hidden in Vector mode.

## Chapter opening, rubric and closing ornament

`settings_json` accepts `opening`: `body` (default), `title`, `rubric` or
`illuminated`, and `closing_ornament`: `false` (default) or `true`.
`list_appearance_options.publication_openings` lists the IDs and names. Both
fields also appear in `publication_defaults` and persist through the same
Rust API, projects, sessions and custom compositions as all page settings.

F8's **Opening** selector applies the role to the **first nonblank paragraph**;
use a blank line to separate it from the main body. `title` centers it at 1.35×
the body size. `rubric` also uses dark red ink. `illuminated` adds a headpiece
above that rubric. The first body paragraph receives the initial; a title never
does. Ink palette keeps the rubric monochrome. A title can wrap across lines;
long opening paragraphs are not silently truncated or discarded.

**Ending → Finial** reserves space for a closing ornament. At the bottom of a
page, final text rows move with it; it does not create a decoration-only page.
Empty documents receive neither ornament. The existing **Divider** still
controls the rule after the first **body** paragraph independently.

```json
{
  "render_mode": "vector",
  "font_points": 11,
  "opening": "illuminated",
  "closing_ornament": true,
  "opening_divider": false,
  "frame_style": "botanical"
}
```

Use the title plus body in `examples/publication/manuscript.txt` with that recipe.
`publication::Opening` is the public role selector. Physical layout adds
`PageScene.headpiece`, `PageScene.closing` and `Glyph.role`; preview and PDF consume
the same `page::decoration::compose_page` geometry. Rubric glyph programs
retain their own color and Unicode mapping when the same letters also occur in
black body text. Leading blank lines and normal text edits are recomposed from
the current source snapshot; no marker characters are inserted into `.txt`.

## Paragraph roles and internal sections

In F8, **Alt-click** text to select its paragraph, then choose **Role → Automatic /
Body / Heading / Section**. A narrow green stripe marks the selected paragraph;
the top bar names it. Without a preview selection, the editor caret chooses the
paragraph. **Heading** is a rubric kept with the next body opening; **Section**
adds a separately seeded headpiece and resets the next body initial. Sections
start on a new page by default; **Break → Continuous / New page** changes that.
**Section variant** changes only the selected section. **Cmd+Z / Shift+Cmd+Z**
undo and redo while preview stays open. Normal text clicks return to the editor.

Consecutive headings are kept with the following body opening when the group fits a page, including the initial’s full footprint. Explicit page breaks take precedence. Oversized headings may continue across pages; they cannot create empty pages or prevent pagination progress. Finial reservation includes the trailing leading below the last glyph, so large line spacing does not drop the ornament.

Paragraphs are runs of nonblank physical lines separated by blank lines, as in
page layout. A role belongs to a stable ID, not a line number. Prefix insertion
moves the binding; splitting keeps the role on the first surviving part, and
merging keeps the first explicitly styled paragraph. Deleting an entire marked
paragraph removes its role. Undo/redo restores text and roles together, including
background paste and Replace All. A failed transaction restores both.

The Rust model is `texted_buffer::paragraphs::{ParagraphRole, ParagraphStyle,
ParagraphMark}`; `TextBuffer::set_paragraph_style(at, Option<ParagraphStyle>)`
is undoable. `at` and `ParagraphMark.range` use Unicode scalar offsets, **not byte
offsets**. Blank lines cannot receive a role. `None` clears the override; explicit
`Body` overrides the global first-paragraph opening. Up to 256 explicit roles
are supported. Each mark has an ID, source range, style (`role`, `new_page`,
optional `seed`) and a 16-digit hexadecimal `fingerprint`. Validation rejects
stale ranges/checksums, duplicates and overlaps.

Projects add an optional `paragraphs` array; old projects omit it. Use
`publication_project::save_annotated` and `Project::snapshot` to preserve bindings.
`save` still writes an unannotated project. Sessions restore bindings with their
paired draft; if a clean source file changed externally, its saved bindings are
skipped with a notice. Reusable composition styles contain page settings only.
Text-only saves still contain exactly the source text.

MCP adds:

- `list_publication_paragraphs({"path":"book.textedpub"})` returns bindings and
  short excerpts.
- `set_publication_paragraph({"path":"book.textedpub","at":120,
  "role":"section","new_page":true,"seed":31})` atomically updates a project.
  Roles are `automatic`, `body`, `heading`, `section`; `automatic` clears the role.
  Omitted `new_page` defaults to true for sections and false for other roles.
- `read_publication_project` includes `paragraphs` when nonempty. Pass that array
  serialized as `paragraphs_json` to `write_publication_project`,
  `export_publication_pdf`, or `print_publication`. Omitting it means no explicit
  roles; pass it when round-tripping an annotated project.
- `list_appearance_options.publication_paragraph_roles` exposes all role IDs.

For direct exports, use `publication_pdf::export_snapshot` and
`publication_print::request_print_snapshot`. Both consume the same annotated
snapshot as preview. `PageScene.section_ornaments` carries each section's reserved
headpiece/finial and stable seed; `page::decoration::compose_page` supplies shared
preview/PDF geometry. Changing colors or layout does not renumber sections.

The [three-section project](../examples/publication/sections.textedpub) and its
[source](../examples/publication/sections.txt) demonstrate independent headpieces.
No decorative marks or role syntax are inserted into the text.

## Pixel manuscript initial prototype

F8 → **Art → Manuscript** enables a glyph-and-vine tile. The additional **Pixels**,
**Detail** and **Dither** selectors appear only in that mode. **Color → Ink**
produces a monochrome version. The same settings survive session restoration,
`.textedpub` projects and saved compositions, and are used by PDF/print.

```json
{
  "initial_art": {
    "pattern": "manuscript",
    "palette": "wine",
    "seed": 42,
    "pixels": { "version": 1, "grid": "medium", "detail": "automatic", "dither": 25 }
  }
}
```

Grid IDs: `coarse`, `medium`, `fine` (2×, 4×, 8× the source glyph's grid before
fitting the tile into its reserved physical ink rectangle). Detail IDs: `simple`,
`automatic`, `rich`; dithering is 0–100 and normalized at load/save. Missing
`pixels` fields receive defaults shown above; unknown renderer versions are
rejected. These options are discovered through `list_appearance_options` as
`initial_pixel_grids`, `initial_pixel_details`, `initial_dither` and
`publication_defaults.initial_art.pixels`.

The public `manuscript::{GlyphMask, generate, Artwork}` API takes a source mask
up to 64×64 pixels and returns palette-indexed pixels (255 = transparent),
dimensions and detail counts. Output is capped at 256² pixels. Passing a screen
height can select a coarser raster; `None` preserves the document's requested
export grid. The preview caches each chosen grid independently of pagination;
its enlarged initial detail uses the export grid. PDF embeds the resulting
pixel runs as exact rectangles, with the same searchable Unicode source.

This prototype retains the existing bitmap letter as integer-scaled rectangles
and generates a seeded cubic vine with attached leaf contours beside it. The
combined tile is fitted into the initial’s reserved ink rectangle, keeping its
bearings clear of neighboring text and narrowing the letter to make room for the vine. It does not yet grow outside
that rectangle, weave through letter strokes or provide a new calligraphic font.
Dithering changes pigment inside thick letter strokes; counters, diacritics and
coverage remain intact. It is deterministic in tile coordinates; scrolling does
not change it. Minor leaves/veins are selected before rasterization according
to available pixels and detail setting.

## Page frames and dividers

`settings_json` accepts `border: true` and `frame_style`: `classic` (the default),
`match_initial`, `botanical`, `geometric`, or `embroidered`. `border: false`
hides the frame while retaining the chosen style for the divider. The palette
and seed come from `initial_art`. For `match_initial` with a Mixed initial family,
the document seed selects the frame family. `list_appearance_options` includes
`frame_styles`. These fields round-trip through projects and sessions.
Physical frame/divider geometry is exposed by `texted_layout::page::decoration`.

## Parametric paragraph flourishes

`set_ornament_settings` patches `styles.flourish` independently of the
`styles.flourishes` on/off flag. All values are continuous floats, defaulted for
older appearance files, normalized and persisted by the same GUI/API model.

| Field | Range | Meaning |
| --- | --- | --- |
| `reach` | 1–3.5 | Horizontal span in font cells |
| `height` | 0.3–0.9 | Height above the source row, in font rows |
| `bend` | −1–1 | Signed body curvature |
| `curl` | −1–1 | Signed terminal turn |
| `branching` | 0–1 | Branch density, from none to two side branches |
| `spread` | 0–1 | Branch opening and reach |
| `variation` | 0–1 | Seeded trait deviation; zero fixes the complete recipe |

For example, `lace_json` may contain
`{"styles":{"flourishes":true,"flourish":{"bend":-0.6,"curl":0.8,"branching":0.7,"variation":0}}}`.
`list_appearance_options` returns `flourish_defaults` and `flourish_parameters`
with IDs, names, ranges, steps and defaults. `texted_app::visuals::FlourishSettings`
is the public Rust model. The GUI exposes these controls in Appearance → Ornaments → Flourish.

## Opening divider and page composition

`settings_json` accepts `opening_divider: false` to omit the rule after the opening
paragraph without hiding the page frame. Missing values default to `true`, preserving
older projects. `list_appearance_options.publication_defaults` exposes this default.
The same field is available in `PageSpec`, session restoration and F8's **Divider**
selector. It affects pagination, so changing it recomposes from page one and returns to the visible source location.

An enabled divider is optional: layout omits it when its spacing would strand the
following paragraph or its initial. Paragraph starts with only two rows available
move whole when a third row would otherwise be left alone on the next page.


## OpenType publication typography

Vector F8 preview, PDF and printing shape bounded LTR Ukrainian/Latin runs with
[rustybuzz 0.20.1](https://docs.rs/rustybuzz/0.20.1/rustybuzz/), using the same bundled
Cormorant Garamond weight 400 as the outline renderer. Shaping precedes line
breaking. Cluster glyph IDs, advances and mark offsets reach both painters;
ligature hit targets refer to the source cluster start, and PDF ActualText/CMaps
retain all original code points (including decomposed accents). Bitmap editing
fonts retain their existing renderer. Bidirectional paragraph layout is not part
of this change.

`settings_json.typography` defaults to:

```json
{"kerning":true,"ligatures":true,"leading_percent":150,"paragraph_gap_percent":70,"indent_em":0}
```

Leading is clamped to 120–200%, paragraph gap to 0–200% of leading and first-line
indent to 0–4 em. F8 **Leading / Gap / Indent / Kerning / Ligatures** use selectors;
non-preset values received through API remain selectable. Kerning and ligatures
apply to Vector; spacing/indent also apply to Pixel. These settings participate
in pagination caches and persist in `.textedpub`, sessions and saved compositions.
Missing settings receive the defaults above. Discover them through
`list_appearance_options.publication_typography_defaults`.

## Interlaced initials

`initial_art.pattern: "interlaced"` is available in F8 **Art** and option discovery.
The contour letter acts as an occupancy mask: leaves favor unoccupied paper,
stems alternate short overpasses with underpasses, long stroke intersections
stay behind the letter and foreground crossings avoid its top quarter. Seeds
change the vine paths. Preview preserves paint order between colors and paper
knockouts; PDF uses the same contours. Pixel samples this outline composition
onto a bounded grid with binary coverage. Its reserved ink box still keeps the
initial clear of adjacent text. See `examples/publication/typography.textedpub`.

`initial_art.pattern: "flourished"` draws a pen-written capital inside one unbroken
looping line, after Lieven Coppenol's plates of 1618. The editor writes it stroke by stroke.

## Typewriter mode and diary

Appearance JSON adds `typewriter: false` and `writing_columns: 76` (clamped to
32–120). Existing `get_appearance` / `set_appearance` expose these fields. The GUI
persists them through its normal preference writer. **View → Typewriter Mode**,
**Shift+F6**, centers the caret row while editing, including the first row,
hides line numbers and uses symmetric side margins. Mouse/selection mapping
accounts for the virtual space above the document. Scrolling remains available;
the next editing/navigation action returns to the caret. F8 remains print preview.
Pointer gestures keep the paper still until keyboard editing/navigation resumes.

The editor's independent `Appearance.editor_render` accepts `pixel` (legacy/default)
or `vector`. `vector_typography.family` accepts `cursive` (authored joined-handwriting prototype with Caveat fallback), `cormorant_garamond` (legacy/default)
or `caveat` (handwriting with Ukrainian coverage). `hand:<id>` names a face from
the user's own `hands` folder; see [handwriting-format.md](handwriting-format.md). `vector_typography` also contains `size_px` (12–96, default 32),
`zoom_percent` (10–800, default 100), `line_spacing` (100–180, default 150),
`kerning` and `ligatures` (both default true). Pixel typography remains stored
separately. **Shift+F7** or **Appearance → Text → Editor rendering** switches modes.
`get_appearance` / `set_appearance` read and save these fields; preserve the rest
of the complete appearance object when updating it. `list_appearance_options`
discovers modes, `editor_vector_fonts`, the font setting and defaults. External changes apply at startup.
Publication render mode is a per-document setting and is independent of editor mode.
The public `EditorCommand::MoveVisual` resolves proportional navigation against
the buffer owner's current snapshot, preserving order for queued keystrokes.

Vector editing also consumes the existing `visuals.lace` settings. Decorative
connections use the real shaped glyph contours with neighboring-ink/diacritic
collision checks. Dividers, parameterized flourishes, style weights/colours,
letter-shape matching and source-bound UPA patterns share Pixel's configuration.
`get_ornament_settings` / `set_ornament_settings` work for both editor modes;
`list_appearance_options.editor_vector_ornaments` declares this coverage.
`Editor → Text` provides direct Kerning / Font ligatures switches. Mixed-script
OpenType runs preserve Latin ligatures within Ukrainian paragraphs.
Rust clients can obtain continuous recipe geometry through
`lace::style::{styled_paths, divider_paths, flourish_paths}`; each returns a
`Drawing` containing stroked polylines and filled polygons before pixel sampling.

**File → Today's Diary Entry**, **F12**, creates or reopens a local file
`~/Documents/Suviy/Diary/YYYY-MM-DD.txt` using the system's local date. Set
`SUVIY_DIARY_DIR` to choose another root; **Browse Diary…** (**Shift+F12**) opens a dedicated newest-first date list with a search field, Today, Refresh and paginated older entries. Up/Down selects, Enter opens, Tab cycles actions, Escape closes. Search selects the first literal match when the entry opens; the match is resolved against the live buffer to avoid stale disk offsets. **Ctrl+Shift+F7 / F8** open the previous / next existing date, skipping gaps. Entries are plain UTF-8; a new entry
starts with the date and a blank line. Existing contents are never replaced by
creation. The editor places the caret at the end, enables typewriter mode and
uses a vector/interlaced page composition. Reopening an already open entry keeps
its custom page settings. Diary history uses that same initial page recipe, and the deferred move to the end remains attached to the destination tab if the user navigates elsewhere. The default page recipe is exposed by
`journal::publication_settings` and option discovery's `diary_publication_defaults`.

After a two-second text-edit pause, active and inactive diary tabs save through
FileFlow's version-checked worker. The version is checked again after the temporary file has been encoded and flushed, just before its replacement is published; a late detected change leaves the draft and external file intact. Autosave errors/external changes produce a
notice and retain dirty text, without automatically confirming an overwrite.
Manual Save uses the ordinary conflict dialog. Normal session draft restoration
also protects unsaved diary text. A failed autosave is retried after a new edit
or an explicit Save, rather than continuously prompting. Plain diary files do
not contain formatting metadata; portable projects and sessions retain it.

The diary navigation strip shows the date and persistent Saved / Unsaved / Saving / Conflict / Error status. Clicking Unsaved saves; Conflict or Error opens Save copy / Save… / Reload… options. Replacement and reload retain the ordinary confirmation flow.

MCP tools accept optional `directory` and `day` (`YYYY-MM-DD`, defaults to today):

- `prepare_diary_entry` atomically publishes a complete new entry without
  replacing an existing one, and returns `path`, `day`, default publication
  `settings`.
- `read_diary_entry` returns `path`, `day`, literal `text` (8 MiB limit), without
  creating a missing entry.
- `append_diary_entry` requires literal `text` (1 MiB limit), preserves prior
  contents and flushes the append. Supply newlines explicitly. Cooperating append
  writers use a file lock. Invalid calendar dates and traversal strings are rejected.

Three additional read-only tools bring the server to **22 tools**:

- `list_diary_entries`: newest-first `entries`, with optional exclusive `before` date and `limit` (1–500, default 100); `next_before` continues the listing.
- `adjacent_diary_entry`: `direction` is `previous` or `next`, relative to `day` (default today); returns the nearest existing entry or null.
- `search_diary_entries`: required `query` (1–256 characters, one line), optional `before` and `limit`. Searches saved UTF-8 entries with literal Unicode lowercase matching, returning the first hit per entry, newest first. Each hit includes original UTF-8 byte offsets, zero-based source line/scalar columns and an excerpt. `next_before` continues; `examined` and `skipped` describe the scanned page.

Discovery ignores symlinks, directories and filenames other than valid `YYYY-MM-DD.txt`. Missing roots return empty results. Scans are capped at 100,000 directory items; search skips entries over 8 MiB and reads at most 64 MiB per page. Follow the cursor even when a search page has no hits. These tools read disk state; they do not inspect unsaved GUI drafts.

The public Rust `texted_app::journal` module exposes the same operations. These
are filesystem tools; preparing an entry through MCP does not activate a GUI tab.

Shift+F6 toggles typewriter mode, F12 opens today’s diary, Shift+F12 browses entries,
and Option+Z toggles wrapping. Ctrl+F12 opens document details. F8 remains A4
preview. Plain F11 is reserved for macOS Show Desktop. Cmd+Shift+T / Cmd+Shift+E are retained as additional writing shortcuts.


## Drop caps in the editing viewport

`get_appearance` / `set_appearance` expose `editor_initials` (boolean, default
`false`) and independent `editor_initial_style`: `lines` (2–4, default 3),
`every_paragraph` (default true), `pen` (default true, brief native ink reveal), and `art` (pattern, palette, seed and pixel
settings with the same shape as `publication.initial_art`). Controls live in
F9 → Редактор → Буквиці. `list_appearance_options.editor_initials` describes
these appearance keys. Older preferences receive the editor defaults while
preserving their enable switch. Cell terminals retain their source-cell grid.

F8, publication projects and PDF keep their own settings. Changing their
initial size, scope, recipe, opening or paragraph seed does not select the
editor's recipe; editor controls do not modify publication settings. An unset
publication bitmap font uses the publication default, independently of the
editor font. The artwork generator is shared; its configuration is not.

`texted_layout::initial::{Settings, Visible}` supplies a row exclusion region;
`ViewportConfig.initials` enables it. Source text and scalar offsets remain
unchanged. Painting, caret motion, mouse hits, selections and search use the
same row geometry. A short physical line retains reserved blank rows; keyboard
navigation skips those source-free rows. Wrapped continuation rows return to
full width after the initial. At narrow widths, in no-wrap mode, for unsupported
letters, or for multi-scalar opening graphemes the editor keeps ordinary text.
First-body discovery is bounded to 256 physical lines per section. Explicit
headings and the document's opening title are skipped; a section restarts the
first-body scope. Initial masks are bounded to 96 entries / 8 MiB and fit the
GPU atlas. Sampling and dark-paper ink adaptation do not alter PDF geometry or
stored colors.

`visuals.lace.styles.typing_particles.motion` also accepts `"pen"` for native
per-letter ink tracing; `lifetime` controls its duration. The common enable switch remains `caret_sparks`.
The pen writes every letter while the other effects take turns.
`typing_particles.guide: false` hides letters until the pen reaches them; the field is omitted
when on.
