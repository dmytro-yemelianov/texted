#!/usr/bin/env python3
"""Export the small local UPA pack, validating exact full-cell repeat geometry.

Usage: python3 scripts/import-upa-pack.py /path/to/upa-archive
No database, source scans, dependencies or generated variations are imported.
"""
import argparse
import hashlib
import json
from pathlib import Path

IDS = [
    'p08_L_b09', 'p08_L_b13', 'p08_R_b04', 'p08_R_b06',
    'p08_R_b07', 'p08_R_b10', 'p09_-_b03', 'p09_-_b04',
    'p09_-_b07', 'p10_-_b06', 'p10_-_b07', 'p11_-_b01',
]


def build(root):
    raw = (root / 'data/patterns.v3.json').read_bytes()
    corpus = {p['pattern_id']: p for p in json.loads(raw)}
    numbers = json.loads((root / 'data/pattern-display-numbers.json').read_text())['assignments']
    audit = json.loads((root / 'data/catalog.audit.json').read_text())
    patterns = []
    for source_id in IDS:
        p = corpus[source_id]
        cells = p['unit_stitches']
        if p['unit_axes'] != ['x'] or p['reps_h'] < 2:
            raise ValueError(f'{source_id}: requires an observed horizontal repeat')
        if len(cells) != p['height'] or not 1 <= len(cells) <= 8:
            raise ValueError(f'{source_id}: must retain the entire source height, at most 8')
        width = len(cells[0])
        if not 1 <= width <= 48 or any(len(row) != width for row in cells):
            raise ValueError(f'{source_id}: invalid repeat dimensions')
        def color(c):
            if not isinstance(c, dict) or c.get('segments') or c.get('fillShape') or c.get('sourcePixels'):
                raise ValueError(f'{source_id}: detailed geometry cannot be represented by one pixel')
            value = c.get('fill') or 'B'
            if value not in 'ABCDEFG':
                raise ValueError(f'{source_id}: unexpected colour {value}')
            return value
        rows = [''.join(color(c) for c in row) for row in cells]
        for y, row in enumerate(p['stitches']):
            for x, cell in enumerate(row):
                if color(cell) != rows[y][x % width]:
                    raise ValueError(f'{source_id}: source reconstruction mismatch at {x},{y}')
        patterns.append(dict(id=source_id, number=numbers[source_id], pdf_page=p['page'] + 1,
                             canonical_color_sha256=p['invariant_color_hash'], rows=rows))
    return dict(version='texted:upa:v1', rights_status='undetermined',
                citation='Hough, Helen. Ukrainian Folk Embroidery Patterns. James G Collins & Associates, 2025. Derived from patterns identified and drawn by Klymentij [Klemens] B. Habdank-Rohozynskyj.',
                corpus_sha256=hashlib.sha256(raw).hexdigest(),
                source_sha256=audit['source_sha256'], patterns=patterns)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('archive', type=Path)
    parser.add_argument('--check', action='store_true')
    args = parser.parse_args()
    target = Path(__file__).resolve().parents[1] / 'assets/ornaments/upa-local.json'
    encoded = json.dumps(build(args.archive), ensure_ascii=False, indent=2) + '\n'
    if args.check:
        if target.read_text() != encoded:
            raise SystemExit('UPA pack differs; review the source change before importing it')
    else:
        target.write_text(encoded)
    print(f'Validated {len(IDS)} complete repeat units: {target}')
