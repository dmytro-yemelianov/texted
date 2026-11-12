# Texted

<p align="center"><img src="assets/icon.png" width="144" alt="Texted app icon"></p>

[Download for macOS](https://github.com/dmytro-yemelianov/texted/releases) · [Build status](https://github.com/dmytro-yemelianov/texted/actions/workflows/build.yml) · [Packaging and releases](docs/releases.md)

A minimal Rust plain-text editor with a GPU-rendered GUI and a buffer owned by a separate server thread. The QNX, Ghostty and Zed references in the original design describe inspiration; they are not claims of equivalent architecture or measured display latency.

## Run

```sh
cargo run --release --bin texted -- path/to/file.txt
cargo run --release --bin texted
cargo run --release --bin texted-tui -- path/to/file.txt
# Require our own bitmap fonts through terminal graphics:
cargo run --release --bin texted-tui -- --render=kitty path/to/file.txt
# Or use the same executable:
cargo run --release --bin texted -- --terminal path/to/file.txt
```

The current GUI uses bundled bitmap fonts and macOS `pbcopy`/`pbpaste`. Running without a path opens an empty document. Open, Save As, overwrite and save-before-close use shared in-app dialogs in both the window and terminal modes. New and Open create tabs. Files can also be dropped onto the window, passed together on the command line, or opened together through Finder. Each tab retains its own buffer, undo/redo, selection, search and scroll position. Closing a changed tab prompts to save it. Quitting does not ask: every tab, with its unsaved text, caret line and encoding, is kept in `~/Library/Application Support/Texted/session/` (beside the preferences) and comes back at the next start; files named at launch open as extra tabs. Closing the last tab starts the next session empty. Session writes run in the background; if keeping or clearing the session fails, Texted stays open, reports the error and lets you retry. A second running Texted and the terminal mode keep no session; their Quit checks each changed tab and Cancel stops the sequence. When Texted regains focus or switches tabs it checks the file on disk: a document without unsaved changes rereads a newer version and keeps the caret line; a document with changes is kept and noted. Saving over a version another program wrote asks first: Overwrite, Reload or Cancel.

Terminal rendering defaults to Auto: supporting terminals receive pixel graphics with Texted’s own bitmap fonts, zoom and Appearance; other terminals receive ANSI characters. Use `--render=kitty` or `--render=ansi` to require either mode. See [terminal graphics, controls and limits](docs/terminal-graphics.md).

## Implementation

- `texted-buffer`: persistent Ropey tree, indexed byte/character/line conversions, immutable shared snapshots, bounded undo/redo (1,000 transactions), and grouped consecutive character input. Block operations and replacements are individual transactions.
- `texted-kernel`: reusable typed request/reply and notification primitives, retained for their tests and benchmarks. The GUI uses the bounded asynchronous `buffer_service` instead of blocking RPC.
- `texted-layout`: reads only visible rope slices; wrapping, caret placement, hit-testing, and highlight clipping share the same visual-row geometry. The viewport stores a physical top line and a wrapped subrow, so scrolling does not reflow preceding document lines.
- `texted-io`: streaming loading of UTF-8, UTF-16 (with a byte-order mark), Windows-1251 and KOI8-U, internal LF normalization, BOM/newline metadata, and buffered atomic saves through a unique sibling file. Files that are not UTF-8 are read as Windows-1251 or KOI8-U, whichever gives mostly lowercase Cyrillic; files with NUL bytes are refused as binary. Saves keep the file's encoding and stop, leaving the file untouched, at the first character it cannot hold. Mixed line endings and CR+CRLF sequences load verbatim so they save back unchanged. Saving through a symlink writes its target. Saves flush and sync the file and, on Unix, its parent directory. Existing permissions are preserved.
- `texted-app`: winit/wgpu shell using Metal on macOS. `graphics.rs` builds ordered drawing commands; `gpu.rs` draws instanced rectangles and glyphs from a bounded texture atlas. Search has one active job, one latest pending job and a bounded result mailbox; it counts matches without storing every offset. Bulk edits and replacements prepare snapshot plans outside the buffer owner and commit only against the same document, revision, cursor and selection. Shared dialogs return asynchronous tickets; file loading and saving run in background workers. The saved rope root tracks unsaved edits, including undo back to the saved state.

Snapshots do not flatten the document. Search streams across rope chunks. Text compositing, backgrounds, selection and the caret render on the GPU. Native one-bit glyph masks are unpacked on CPU cache misses and uploaded once per atlas entry. Atlas coverage is limited to eight 1 MiB pages, with eviction between frames; instance buffers are reused. There is no full-window CPU pixel buffer. The window backend requires a Metal-capable Mac; the terminal backend creates no window or GPU. See [shared cell-grid transport and terminal controls](docs/terminal-cell-grid.md).

## Controls

Texted has native **Texted / File / Edit / Search / View / Window** menus. Right-click the document, or press **Shift+F10**, for editing and Style actions, including Duplicate line, Trim trailing spaces (spaces and tabs only; a raw `\r` is kept) and Go to line. Right-clicking inside a selection preserves it; clicking outside positions the caret first. Unavailable actions are disabled, and View options reflect the current editor state. Native Window actions include minimize, zoom and fullscreen.

| Action | Shortcut |
|---|---|
| Copy / cut / paste | Cmd+C / Cmd+X / Cmd+V |
| Undo / redo | Cmd+Z / Cmd+Shift+Z |
| New / open | Cmd+N / Cmd+O |
| Save | Cmd+S |
| Save As | Cmd+Shift+S |
| Close / quit | Cmd+W / Cmd+Q |
| Find / replace | Cmd+F / Cmd+R |
| Next / previous match | Cmd+G / Cmd+Shift+G |
| Toggle wrapping | Option+Z |
| Horizontal scrolling (wrap off) | Trackpad / Shift+wheel / scrollbar |
| Block selection | Option+drag or Cmd+B |
| Toggle line numbers | Cmd+L |
| Duplicate line(s) | Cmd+Shift+D |
| Move line(s) up / down | Cmd+Option+Up / Down |
| Go to line (`:line` or `:line:column`, Enter) | Cmd+J |
| Appearance / styles | Cmd+, or F9 |
| Context menu | Right-click / Shift+F10 |
| Text scale, steps of 10% | Cmd++ / Cmd+- / Cmd+0 (100%) |
| Previous / next tab | Ctrl+Shift+Tab / Ctrl+Tab; Cmd+Shift+[ / ] |
| Document details | Cmd+Shift+I |
| Show / hide F-key panel | F1; View → Function Key Commands |
| Diagnostics | View → Diagnostics |

Physical letter keys keep shortcuts working with Ukrainian keyboard layouts. Wrapping breaks rows after spaces; a word longer than a row is split at the edge, and lines over 64 Ki characters wrap at character cells so deep scrolling stays cheap. Text uses character columns rather than grapheme clusters or shaped display cells; complex-script shaping and IME composition remain future work. No-wrap mode supports the trackpad horizontal axis, Shift+wheel, scrollbar dragging and page clicks. Navigation and typing keep the caret visible; manual scrolling leaves its document position unchanged.

The bottom of the window has one command-button row. There is no separate status strip. Hold **Control** to reveal scale and document values in the existing F-key cells:

| Ctrl layer | Button value and action |
|---|---|
| F7 / F8 | Decrease / increase text scale by 10% |
| F9 | Current scale, e.g. `110%`; click or press to reset to 100% |
| F10 | Cursor line:column; open document details |
| F11 | Wrapping state; click or press to toggle |
| F12 | Word count, or selected characters/rectangle size; open document details |

Buttons highlight on hover and briefly when invoked by mouse or keyboard. Hover help describes the current action and full values. Details show Unicode character count, normalized UTF-8 bytes and newlines, plus switches for the save encoding (UTF-8, UTF-8 with BOM, UTF-16 LE/BE, Windows-1251, KOI8-U), rereading the file in another encoding, and wrapping. A changed save encoding counts as an unsaved change. Word counts run on cancellable background snapshots; bytes exclude the BOM and use internal LF, so they can differ from saved file size.

The one-line panel can be hidden with F1. F-keys work while hidden: **F2 Save · F3 Find · F4 Replace · F5 Open · F6 New · F7 Previous tab · F8 Next tab · F9 Appearance · F10 Close tab · F11 Wrap · F12 Details**. Labels adapt to editor, search and Appearance context. While searching, F5 switches case matching (**Case** must match, **NoCs** ignores it, including Cyrillic capitals) and F6 switches whole words (**Word** only, **Part** also inside words); Replace and Replace All follow the same rules. Narrow framebuffers prioritize the active task; the Ctrl layer keeps zoom and counts visible. Hold **Cmd / Option / Control / Shift** on the keyboard for alternate actions; no modifier controls are drawn. Shift offers Save As, previous match and Replace All; Cmd exposes undo/redo, quit and diagnostics; Option exposes clipboard and selection actions. Shift+F10 retains the context menu. On keyboards reserving F-keys for media, use Fn or click the buttons while holding the modifier.

## Themes and typography

Appearance offers Pixel SSH's Modern Dark/Light, VGA, EGA, Atari, Commander, C64, ZX Spectrum, Amber and Green CRT palettes, and ShaderWallpaper's Mac System 2.0, Game Boy, ZX Blue (its ZX Spectrum machine) and Atari ST palettes. The palette applies to the document, selection/search highlights, gutter, status, search and appearance panels. Palettes, editor fonts and screen effects are independent: choosing a palette changes only the colours.

Open **Appearance** with **F9** or **Cmd+,**; it opens centred in the window. Drag the free part of its title row to move it (a click that barely moves does not; tab titles never drag). The **Palette** tab shows every palette as a card in its own colours with swatches, and the current palette's colour strip below, as Pixel SSH shows its sixteen colours; click a card, or use the arrow keys and Home/End, and it applies at once. Numeric rows are sliders: click or drag along the track, or use Left/Right or Up/Down (Shift for a tenth of the scale) and Home/End; each value applies and saves at once. Rows with two to five short choices are buttons: click one, use the arrow keys, or Enter/Space for the next. Other rows open a list: click the field, or use Tab/Shift+Tab then Enter/Space. In a list, Up/Down, Home/End and Page Up/Down preview the highlighted value immediately; Enter or a click keeps it, and Escape/outside clicks restore the previous value. Preview settings are not written to disk. Done keeps the preview and closes the panel. Font lists contain actual bitmap specimens and accept typed name searches; wheel scrolling browses long lists.

Five embedded faces include the complete Ukrainian alphabet: IBM BIOS 8×8, EGA 8×14, VGA 8×16, Spleen 6×12 and 8×16. The optional [Verba library bridge](docs/verba-font-library.md) adds the complete local catalog and saved glyph edits with actual coverage, disabled reasons and source metadata. It currently exposes 2,266 entries, of which 1,993 have unambiguous Unicode bitmap glyphs. The font selector does not invent Unicode mappings for raw-code fonts.

Text scale changes by **10%**, from 10–800%; 110%, 120%, etc. scale the original masks through nearest-texel sampling. The native glyph pixels stay one-bit. Legacy integer `size_px` settings still load. Line height is independently adjustable from 100–180%. UI labels use fixed bitmap faces. Unsupported characters display a missing-glyph box. See the [bundled font review](docs/bitmap-font-review.md). Appearance settings do not edit document text or undo history.

The Mouse cursor selector offers **System**, **Small pixel**, **Pixel**, **Large pixel**, **Dark pixel**, **Amber pixel**, **Green pixel**, **Cyan pixel**, **Classic arrow**, **Crosshair** and **Ring**. Pointer shapes follow the hovered control: text, buttons and draggable headers. Reticles retain text and drag-specific shapes. Pixel cursor sizes are bounded inside limited-resolution framebuffers. Custom cursors render within the app; the system cursor returns outside the client scene, on focus loss and during file dialogs.

Style also offers a **Screen / Resolution** row. **Auto (theme)** renders retro palettes into a real limited-resolution framebuffer: VGA 640×480, EGA 640×350, Atari/C64 320×200, Commander 720×400, ZX Spectrum 256×192, monochrome 720×350, Mac System 2.0 512×342 and Game Boy 160×144. On small screens the Appearance panel shows fewer rows and scrolls. Modern themes stay native. Choose **Native** for a full-resolution palette, or select an explicit raster independently of the theme. The complete in-app scene scales to the largest size that fits the window, preserving the source aspect ratio with letterboxing and nearest-texel sampling. Fractional upscale factors are supported. Compact Style/search/status controls remain usable at 256×192. Native and framebuffer typography are saved separately; framebuffers start with IBM BIOS 8×8 at 8 px. See [framebuffer behavior and reference platforms](docs/framebuffer.md).

Preferences save atomically in the background to `~/Library/Application Support/Texted/appearance.json`. The latest accepted settings are flushed on normal exit. An invalid or newer-version file is left intact; the app uses session-only defaults and reports the load error. `TEXTED_SETTINGS_PATH` selects an alternate file for isolated previews.

For custom colors, edit that file while Texted is closed; for example:

```json
{
  "version": 1,
  "theme": "c64",
  "framebuffer": "auto",
  "pixel_typography": { "family": "bios_8x8", "size_px": 8, "line_spacing": 100 },
  "typography": { "family": "spleen_8x16", "size_px": 16, "line_spacing": 120 },
  "colors": { "text": "#E8DCFF", "selection": "#6454A0" }
}
```

Optional `colors` keys are `bg`, `text`, `caret`, `selection`, `block_selection`, `search_match`, `search_active`, `gutter_bg`, `gutter_border`, `gutter_text`, `panel_bg`, `panel_border`, `input_bg`, `input_border`, `input_active`, `button_bg`, `button_border`, `status_bg`, `status_border`, `status_text`, `status_accent`, and `shadow`. Values must be `#RRGGBB`; unknown keys are rejected. Selecting another palette clears color overrides; typography changes retain them. Reset defaults restores the built-in appearance. All five faces are embedded in the executable. Older `courier`, `menlo`, `monaco` and `pixel` preferences migrate to bitmap faces with valid native sizes. Fixed framebuffers use a nearest-texel presentation pass. Appearance has ten tabs: **Palette**; **Style**; **Screen** (preset, frame rate, time of day, brightness, curvature, aberration, afterglow, vignette, bloom); **Signal** (scanlines, signal jitter, antenna hum, noise snow, flicker); **Pixels** (pixel grid and pixel separation); **Frame** (shadow, border, inset); **Lace**; **Ornament** (the lace styles); **UPA** (archive dividers); and **Motion**. Click a tab, press Page Up/Down or Ctrl+Tab (Ctrl+Shift+Tab back) to turn tabs, or Tab through every field; a window shows each tab whole, and narrow screens show one tab title between arrows. The visual tabs combine Pixel SSH's CRT pass, ditherGL's pixel separation, and ShaderWallpaper's timing, flicker and chrome. **Preset** offers ShaderWallpaper's machines (ZX Spectrum, Atari ST, Mac System 2.0, Game Boy), which also set frame rate and chrome, and Pixel SSH's looks (Pixel SSH, CRT, Arcade, Bloom, Glitch), which set only the effects; Off clears them. **Frame rate** (4–30 FPS) and **Time of day** (Live, or a fixed hour that holds the picture still) pace the moving effects, including curvature breathing, aberration drift and afterglow. Pixel SSH's effects run 0–1 in steps of 0.05: curvature with its corner vignette, chromatic aberration, afterglow, scanlines (one electron beam per font pixel row), pixel grid with an RGB aperture-grille mask, signal jitter, antenna hum, and analog noise snow. Brightness (0.5–1.6) and flicker with a hum bar (0–2) come from ShaderWallpaper; vignette (0–3) and bloom (0–2) from ditherGL. **Separation** picks ditherGL's LCD Grid, CRT Dots, Retro Square, Tetris Matrix, LED Matrix or Gameboy Matrix, with **Sep. strength**, **Matrix spacing** (the gap between matrix pixels), **Inner square** and **Matrix gap** (black, or the theme background). Amber, Green CRT, Mac System 2.0 and Game Boy are monochrome tubes: no aberration split, a dot-pitch mask instead of triads, and snow in the phosphor's colour. Pixel SSH's mouse magnet and ditherGL's VHS, tape and frame-history effects are not included. **Shadow** with **Shadow X/Y** (0–4 font pixels) draws ShaderWallpaper's text shadow in the palette's `shadow` color (black, grey on Modern Light, or a custom `shadow` color); like there, an offset over a quarter of the cell is not drawn, and on near-black backgrounds the shadow barely shows. **Border** frames every panel with ShaderWallpaper's tiles, **Single** ─│ or **Double** ═║, one font pixel thick with eight-pixel corner cells; **Corner inset** (0–32) starts the edge tiles farther from the corners, leaving gaps past 16, and the shadow falls behind the frame too. **Lines** keeps Texted's thin borders. **Inset X/Y** (0–8 font pixels) is the wallpaper's panel inset, applied around the document text. **Lace** (off by default, on its own tab) draws thin connecting strokes between neighbouring letters below the text, leaving the glyphs untouched. The **Ornament** tab sets how connections are drawn: **Lines** (plain), **Vine** (a wavy stem that curls a tendril on longer connections), **Leaves** (curved, tapered leaves on a flowing stem), **Thorns** (a straight stem with backward spikes), **Lightning** (a jagged bolt that forks on longer connections), **Stitch** (cross-stitches over a running stitch, as on an embroidered shirt), **Circuit** (a trace with square turns and vias), **Beads** (spaced rings on a thread), **Rope** (strands with alternating over-and-under crossings), **Barbed** (a double wire with barbs), **Roots** (gently bending roots with curved branches and fine twigs), **Sparks** (four-point stars on a dotted trail) and **Flame** (tongues rising from the stroke). **By letter** leans each connection towards styles that suit its letters: vines, leaves and roots on round letters and tails (`у`, `g`), thorns and wire on sharp ones (`А`, `К`, `x`), circuits on straight ones (`н`, `l`), flames on tall ones; known Latin and Cyrillic letters go by their design, other characters by their measured strokes. Its style gallery shows all thirteen patterns with checkboxes and miniature samples: click a name to edit it, or its checkbox to enable it. Enabling a style also turns on the ornament layer; the **Ornaments** switch controls the whole layer. A live preview shows the selected stroke, divider and flourish, updating with its colour and shape controls. Small screens use previous/next style buttons and retain a compact preview; with the gallery focused, arrows choose a style and Space or Enter toggles it. The selected style's rows set **Use style**, **Mix** (how often connections take it among the styles that are on), **Colour** (the palette's Ink, Accent, Muted or Highlight, or Leaf, Moss, Gold, Ember, Rose, Sky, Violet, Frost; Strength still fades it towards the background), and three shape sliders: Vine's wave, wavelength and curls; Leaves' leaf size, leaf gap and stem wave; Thorns' length, gap and slant; Lightning's jag, kink gap and forks; Stitch's cross, gap and thread; Circuit's via, turn and chamfer; Beads' bead, gap and thread; Rope's twist, lay and braid; Barbed's barb, gap and twist; Roots' branch, gap and forks; Sparks' star, gap and dashes; Flame's height, gap and flicker. The Lace tab's **Dividers** draw balanced rules with mirrored sides, a small open centre motif and space around it, in one of the styles that are on, on the first blank row between two paragraphs, half as wide as the shorter neighbouring document line (6–40 cells), anchored to the document and fitted to the wrap width; **Flourishes** curl up from a paragraph's first letter into the blank row above. The **Motion** tab (all off by default): **Flicker** moves Lightning, Sparks and Flame to their next look four times a second while the window has focus; **Grow** draws new connections on a line you are editing in three stages over about half a second (scrolling grows nothing); **Caret sparks** throws a few pixels up from the caret with each typed character, in the first ornament style's colour. Several styles can be on at once; each connection takes one by its place in the document and the pattern, and one of four looks, so nothing changes while scrolling. Lines alone are on by default. Pattern spacing accounts for the size of its details; botanical shapes vary gently along their stems, while beads and stitches keep an even rhythm. Flourishes use a smooth rising curve and an uncluttered terminal spiral. Styles are drawn in font pixels; connections between touching letters are too short to dress and stay lines, so decorations show across spaces and between rows. **Density**, **Strength**, **Spacing** (1–3 cells), **Serifs** (Ignored or Strokes) and **Pattern** (1–32) tune it, the Lace row says why (with **On** disabled) when the face cannot carry it, and **Lace defaults** restores those settings, Dividers and Flourishes without changing the layer’s on/off state or the Ornament and Motion settings. **Palette look** on the Screen, Signal, Pixels and Frame tabs applies the look that goes with the palette, as choosing a machine does in ShaderWallpaper (ZX Spectrum, ZX Blue, Atari, Atari ST, Mac System 2.0 and Game Boy bring their machines; other palettes have no effects); **Default palette** on the Palette tab restores Modern Dark and clears custom colours. Moving effects advance at the frame rate on the local clock, only while the window has focus. Effects apply to Native and limited-resolution screens in the window, sized in font pixels; clicks follow curvature and signal displacement. Terminals skip the screen effects; Kitty graphics terminals still draw the lace, ANSI cell terminals do not. An older `"crt"` setting, and effect amounts saved for ShaderWallpaper's shader, are converted on load.

The **UPA** tab offers twelve compact patterns from the local Ukrainian Pattern Archive pack. Click a card, or use arrows with the gallery focused, to select the pattern and enable paragraph dividers. Space or Enter toggles UPA use; turning it off restores procedural divider styles. **Layout** offers Original (the exact archived repeat), Spaced (whole motifs in rhythmic groups) or Balanced (mirrored wings around a quiet centre). **Variation** selects one of eight deterministic compositions; it is inactive for Original. The generator chooses cuts with the fewest broken ink contacts, keeps complete repeats, and falls back to the original band in narrow slots or when a double rail forms a frame. Generated arrangements retain the source motif cells and are separate from historical originals. **Colour** offers Theme (inks derived entirely from the current palette, including monochrome looks) or Classic (red and archive colours, with black following the theme’s text ink for visibility). **Size** uses one pixel per archive cell or fits an integer scale into the blank row. **Strength** controls these dividers independently of letter connections. The live preview uses the same renderer and strength. Whole repeat units are centred without stretching or cropping their geometry; scrolling clips the finished divider in document coordinates. Small screens keep previous/next selection, previews and direct control buttons. No archive server, database or JavaScript runtime is needed. The local pack retains source references and checksums; see [its source and regeneration notes](assets/ornaments/README.md).

## Validation

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
# Hardware rendering test, explicitly run on a Mac with a Metal GPU:
cargo test -p texted-app metal_ -- --ignored --nocapture
cargo run --release --bin bench
cargo run --release --bin bench -- --hardening
```

The benchmark reports CPU operation times and percentiles, never keyboard-to-pixel latency. View → Diagnostics reports UI command preparation time, layout time, document bytes, snapshot storage type and the active GPU/backend. These CPU times exclude GPU execution, submission and display scanout; the HUD does not report display FPS or RAM usage.

See [performance notes](docs/performance.md) for the audit, measurements and remaining limits. [The original design](docs/design-spec.md) is historical planning material.

The [hardening results](docs/performance-hardening-results.md) record implementation, benchmarks and acceptance evidence for the [specification](docs/performance-hardening-spec.md) and [staged plan](docs/performance-hardening-plan.md).

`main.rs` bootstraps the app; `app.rs` adapts native events. `input`/`commands` decode intents, `editing`/`selection` own canonical transitions, `search` owns bounded scan jobs, and `editor_view` paints immutable snapshots. `file_flow` and `transfers` enforce save/close and clipboard barriers. Redraw never waits for a buffer reply.

Search queries are limited to 64 KiB and auxiliary search storage to 8 MiB. Generated edit growth and clipboard text are limited to 128 MiB. The buffer accepts at most 64 undrained commands; saturation is visible in the window title. Clipboard operations have a five-second deadline. Escape cancels pending bulk/clipboard work. New edits can invalidate a worker plan; its conflict is shown without overwriting the newer content. Save, New, Open and Close wait for earlier accepted mutations and clipboard continuations.
