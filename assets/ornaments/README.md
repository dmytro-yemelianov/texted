# Local UPA divider pack

`upa-local.json` is a small local-preview snapshot from `upa-archive`, selected for
Texted's bitmap paragraph dividers. Its twelve units contain only full-cell
fills, retain every source row, have at least two observed horizontal repeats,
and are no more than eight cells tall. Rendering preserves their geometry.
Palette adaptation and row fitting are Texted display choices.

The data records each source ID, persistent UPA display number, one-based PDF
page, canonical coloured identity, and the source PDF and corpus SHA-256 values.
The JSON is embedded in the executable; no external runtime or network access is
required. Source scans, the full catalog, candidate object registry and variation
engine are not included.

Source: Helen Hough, *Ukrainian Folk Embroidery Patterns*, James G Collins &
Associates, 2025, derived from patterns identified and drawn by Klymentij
[Klemens] B. Habdank-Rohozynskyj. The source archive records publication/reuse
terms as **undetermined**. This local-preview data is not a cleared public
redistribution package or a claim that generated designs are historical originals.

Regenerate from an explicit local checkout:

```sh
python3 scripts/import-upa-pack.py /path/to/upa-archive
python3 scripts/import-upa-pack.py /path/to/upa-archive --check
```

The exporter refuses partial fills, stitches, retained source pixels, unsupported
axes, oversized units, or any mismatch when reconstructing the original excerpt
from the repeat. `--check` validates the exact pinned output without rewriting it.
Keep source and identity changes reviewable; do not silently refresh the pack.
