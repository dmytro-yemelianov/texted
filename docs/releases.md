# Building and delivering Suviy

## Download

Public builds are delivered from [GitHub Releases](https://github.com/dmytro-yemelianov/texted/releases).
Each macOS release contains a universal application for Apple Silicon and Intel:

- `Suviy-VERSION-macOS-universal.dmg`: open and drag Suviy into Applications.
- `Suviy-VERSION-macOS-universal.zip`: the same `Suviy.app`, preserving executable permissions.
- `.json`: build provenance, version, source commit, toolchain, architectures and distribution metadata.
- `.sha256`: checksums for the three files above.

The build deployment target is macOS 11.0. The workflows execute native tests on macOS 15 on both architectures; older OS versions are not tested by CI. Package metadata records the current ad-hoc signature.

The application is now **Сувій / Suviy**. New bundles are `Suviy.app`; historical releases below retain their original Texted names. The bundle identifier, user-data directory, `.textedpub` format and legacy executable aliases are preserved for compatibility.

## v0.5.0 preview

Suviy v0.5.0 Preview integrates PRs #21–#23 and redraws the «Почерк» handwriting. Settings, sessions and documents carry over.

- **One hand:** Ukrainian, Latin, digits and signs share the same pen, with several forms of each letter and smoother joins.
- **More characters:** accented Latin, currency, mathematics, arrows, and box-drawing frames and shades. Letters differ in width, so frames around text do not line up in columns.
- **Digits:** plainer when written fast or after another digit.
- **Pen settings:** nib tilt and writing speed. The writing can also follow the rhythm of typing: the faster you type, the more hurried it looks.
- **Suviy as a font:** the same letters are available separately as an [OpenType font](https://github.com/dmytro-yemelianov/texted/releases/tag/font-v1.000), Regular and Bold, under the SIL Open Font License; see [the font notes](handwriting-font.md).

Text editing still uses Unicode scalar columns; IME composition and syntax highlighting remain future work. The bundle is signed ad hoc and is not notarized.

## v0.4.0 preview

Suviy v0.4.0 Preview integrates PRs #18–#20. The application is renamed from Texted to **Suviy** (Сувій) and its interface is in Ukrainian by default. Settings, sessions, imported fonts and `.textedpub` files carry over. The bundle is now `Suviy.app`, so remove an older `Texted.app` yourself.

- **Pages:** an A4 preview with initials, frames, headings, sections and saved compositions, PDF export and the macOS print panel.
- **Diary:** F12 opens today's entry, with autosave, browsing, search and a typewriter mode.
- **Vector text:** Cormorant Garamond and Caveat with kerning and ligatures, and a connected Ukrainian handwriting prototype.
- **Ornaments:** lace between letters, vines, dividers, UPA embroidery patterns, animated typing effects and backgrounds.
- **Appearance:** settings grouped into Editor, Screen and Ornaments, with palette cards, sliders and ready-made designs.
- **MCP server:** `suviy-mcp` gives other programs access to settings, publications and the diary. It is included in the app at `Contents/MacOS/suviy-mcp`; see [API and MCP access](api-mcp.md).
- **Stability:** long handwriting sessions no longer freeze the window. If drawing ever fails, Suviy keeps every tab with its unsaved text, closes and says why.
- **Data safety:** diary saves and MCP appends no longer overwrite each other, paragraph roles survive a reload from disk, and saving recreates a file deleted elsewhere.

A4 line breaking now keeps a word that fits when only the following space overflows, so line and page breaks can move in documents made with development builds.

Text editing still uses Unicode scalar columns; IME composition and syntax highlighting remain future work. The bundle is signed ad hoc and is not notarized.

## v0.3.0 preview

[Texted v0.3.0 Preview](https://github.com/dmytro-yemelianov/texted/releases/tag/v0.3.0) integrates PRs #7–#16:

- Themes, typography and a Style/Appearance panel with dropdowns; bundled Ukrainian bitmap fonts and the local Verba library.
- Native macOS menus and a context menu; fixed platform framebuffers with aspect-fit scaling.
- Tabs, the F1–F12 command panel, 10% text scale and in-app file dialogs.
- `texted-tui` / `texted --terminal` with ANSI cells or Kitty graphics, sharing the GUI's controller.
- Windows-1251, KOI8-U and UTF-16 files, disk-change detection, restored sessions, case/whole-word search, word wrap after spaces, line tools and Go to line.
- A Visuals page with ShaderWallpaper machines, Pixel SSH's CRT pass and looks, and ditherGL's pixel separation, bloom and vignette.

Text still uses Unicode scalar columns; complex-script/grapheme shaping, IME composition and syntax highlighting remain future work.

## v0.2.0 preview

[Texted v0.2.0 Preview](https://github.com/dmytro-yemelianov/texted/releases/tag/v0.2.0) integrates PRs #1–#6:

- Native Open/Save As, file drop/Open With handling, and Save/Discard/Cancel guards.
- Metal rendering with a bounded glyph atlas, shared viewport geometry and horizontal scrolling.
- Asynchronous buffer commands, bulk edits and clipboard transfer, with ordered save/close barriers and stale-result rejection.
- Bounded search jobs/checkpoints/coverage, streaming replacement and rope-native word selection.
- Windowless editing/input controllers and a small native bootstrap/router.

Reference measurements and their limits are in the [hardening acceptance report](performance-hardening-results.md). Text still uses Unicode scalar columns; complex-script/grapheme shaping and IME composition remain future work. Exact search counts scan the document in the background, and file loading builds a complete rope. This version is a preview release.

## CI/CD

[Build and deliver](https://github.com/dmytro-yemelianov/texted/actions/workflows/build.yml) runs for pull requests, pushes to `main`, version tags and manual dispatches.

1. Apple Silicon and Intel runners check formatting, deny Clippy warnings, run Rust and packaging tests, smoke-test GUI/terminal entry points and cell-grid JSON, and exercise editing, save/cancel, resize and clean terminal restoration through a real PTY.
2. The packaging job builds both macOS targets with Rust 1.88.0 and `Cargo.lock`, assembles a universal GUI and terminal executables with `lipo`, creates the app icon and app bundle, and produces a ZIP and compressed DMG.
3. Packaging validates bundle metadata, both architectures, icon presence, the local signature, native startup/version, system-library load commands and ZIP round-trip integrity. The DMG is verified and delivery checksums are generated.
4. Workflow artifacts retain the delivery files for 30 days. A tag matching the Cargo version also publishes a GitHub Release with those files. Early `0.x` versions are marked as prereleases.

Actions are pinned to commit SHAs; Dependabot proposes monthly action updates. Only the release job has repository-write permission. Packaging uses no stored credentials.

## Local build

On a Mac with Rust and Xcode command-line tools:

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
python3 -m unittest discover -s scripts -p 'test_*.py'
python3 scripts/package_macos.py
(cd dist && shasum -a 256 -c ./*.sha256)
```

Outputs go to ignored `dist/`. The packager refuses to overwrite existing delivery files; pass `--output /path/to/new-directory` for a fresh run. The manifest identifies locally modified source trees. The icon source is [assets/icon.png](../assets/icon.png); the original generation prompt is [assets/icon-prompt.txt](../assets/icon-prompt.txt). Packaging creates the `.icns` sizes from that PNG with macOS `sips` and `iconutil`.

## Cut a release

Update the workspace Cargo version, refresh the lockfile if necessary, commit all intended changes and push `main`. After CI passes:

```sh
# The tag must exactly match the Cargo version, including any prerelease suffix.
git tag v0.5.0
git push origin v0.5.0
```

The tagged source is tested and packaged again before publication. A mismatched tag fails before delivery. Rerunning the tag workflow updates the existing release assets.

## Terminal executable in development packages

Packages since v0.3.0 include `Contents/MacOS/suviy-tui` as a universal executable, verified after ZIP restoration. The GUI executable also accepts `--terminal`. To run an installed build:

```sh
/Applications/Suviy.app/Contents/MacOS/suviy-tui path/to/file.txt
```

Both modes share the application controller, cell scene, tab state, command panel and in-app dialogs. See [terminal delivery](terminal-cell-grid.md) for controls and the JSON format.

Terminal builds support `--render=auto|kitty|ansi`, including Suviy bitmap fonts and 10% zoom through Kitty graphics. CI also runs the graphics PTY peer in both pixel-mouse and cell-mouse modes; see [graphics delivery](terminal-graphics.md).
