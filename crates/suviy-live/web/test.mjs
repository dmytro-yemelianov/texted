// node test.mjs: the engine as a browser calls it.
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { load } from './live.js';

const engine = await load(readFile(new URL('suviy_live.wasm', import.meta.url)));
assert.deepEqual(engine.hands, ['cursive', 'chancery', 'bastarda']);
for (const hand of engine.hands) {
  const live = engine.begin({ hand, size: 7, width: 90, line: 9 }, 'Їжак і щука, 25 грудня: “ґедзь”');
  const { rows, strokes, seconds, missing } = live.page;
  assert.equal(missing, '');
  assert.ok(rows.length >= 1 && strokes.length > 20 && seconds > 2);
  assert.match(live.path(), /^m[-\d.]/);
  assert.ok(live.path(seconds / 2).length < live.path().length);
  assert.match(live.svg, /^<svg /);
  live.set({ size: 9 });
  assert.equal(live.page.size, 9);
  live.text = 'Дім 🌻';
  assert.equal(live.page.missing, '🌻');
  assert.throws(() => live.set({ size: -1 }), /size/);
  assert.equal(live.text, 'Дім 🌻');
  live.free();
}
// Memory given back is used again.
const live = engine.begin({}, 'Мамо');
live.svg;
const before = engine.wasm.memory.buffer.byteLength;
for (let i = 0; i < 2000; i++) live.svg;
assert.equal(engine.wasm.memory.buffer.byteLength, before);
console.log('ok');
