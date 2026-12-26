# The Suviy handwriting as a font

`scripts/build_handwriting_font.py` turns the editor's «Почерк» into an ordinary OpenType
font, so a letter is drawn once and reaches both the editor and the font.

```sh
cargo run -q -p texted-app --example handwriting_font_source > target/handwriting.json
uv run scripts/build_handwriting_font.py target/handwriting.json target/font
```

- Every letter has four writings, each in every joining state it can take. The contextual
  alternates feature (`calt`) alternates them and joins the letters; digits beside other
  digits take plainer forms.
- The last letter of a word ends in a longer stroke. The editor leaves it out, because it
  never changes ink already on the page.
- Stylistic sets draw over the words: `ss01` underlines, `ss02` strikes out, `ss03`
  scribbles over, `ss04` underlines with a wave and `ss05` twice. Each character brings its
  own piece of the line, and the pieces meet. In CSS: `font-feature-settings: "ss02"`; in
  Word: Font → Advanced → Stylistic sets. The text underneath stays in the file.
- A combining acute (U+0301) marks the stress over any Cyrillic vowel and does not break
  the joins.
- Regular and Bold each become an OTF, a full WOFF2 and a light WOFF2 with Ukrainian, plain
  Latin, digits and everyday signs.
- Letters that do not join are kerned from the shape of their ink.
- Letters are 1.2 times larger in the em than in the editor, to sit well beside other fonts.
- The build shapes every pair of letters with HarfBuzz and fails if a join is missing.
- Where an application leaves `calt` off, letters stand apart. Microsoft Word needs
  Font → Advanced → Use Contextual Alternates.
- Nib tilt, writing speed and the rhythm of typing stay in the editor.

The font is under the SIL Open Font License, in `assets/fonts/suviy/OFL.txt`. The code that
builds it keeps the repository's licence.
