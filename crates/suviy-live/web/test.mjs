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
// Strokes over words, by signs and by place.
{
  const live = engine.begin();
  live.marked = 'ні, ~~четвер~~ пʼятниця';
  const over = () => live.page.strokes.filter((s) => s.part === 'over').length;
  assert.equal(live.text, 'ні, четвер пʼятниця');
  assert.equal(over(), 1);
  live.style(4, 10, 'strike', false);
  assert.equal(over(), 0);
  for (const { name } of engine.styles) live.style(0, 2, name);
  assert.ok(over() >= 8);
  assert.throws(() => live.style(0, 2, 'neon'), /neon/);
  live.free();
}
// Tools and paper.
{
  assert.equal(engine.tools.length, 7);
  const live = engine.begin({ paper: 'grid', width: 100 }, 'Мамо');
  assert.ok(live.page.ruling.length > 5);
  assert.doesNotMatch(live.svg, /<pattern/);
  live.set({ tool: 'pencil_2b' });
  assert.match(live.svg, /<pattern id="ink"/);
  assert.throws(() => live.set({ tool: 'crayon' }), /crayon/);
  live.free();
}
// A real pen.
{
  const live = engine.begin({ size: 8, width: 60 }, 'Мамо');
  const { image, place } = live.picture({ dpi: 300, ink: 'gall', quality: 'good' });
  assert.equal(image.data.length, image.width * image.height * 4);
  assert.ok(Math.abs(place[2] / 25.4 * 300 - image.width) <= 1);
  assert.equal(image.data[3], 0);
  assert.ok(image.data.some((v, i) => i % 4 === 3 && v > 150));
  assert.equal(live.picture({ dpi: 200, sheet: true }).image.data[3], 255);
  const inked = (real) => live.picture({ dpi: 300, ...real }).image.data.reduce((sum, v, i) => i % 4 === 3 ? sum + v : sum, 0);
  live.set({ tool: 'pencil_2b', size: 8, width: 60 });
  assert.ok(inked({ under: 'glass', press: 0.7 }) < inked({ under: 'cloth', press: 1.5 }));
  assert.throws(() => live.picture({ stock: 'silk' }), /silk/);
  assert.throws(() => live.picture({ hand: 'third' }), /third/);
  assert.throws(() => live.picture({ under: 'water' }), /water/);
  assert.throws(() => live.picture({ press: 9 }), /press/);
  assert.throws(() => live.picture({ pace: 9 }), /pace/);
  assert.notEqual(inked({ pace: 2.5 }), inked({}));
  live.free();
}
// Memory given back is used again.
const live = engine.begin({}, 'Мамо');
live.svg;
const before = engine.wasm.memory.buffer.byteLength;
for (let i = 0; i < 2000; i++) live.svg;
assert.equal(engine.wasm.memory.buffer.byteLength, before);
// A pencil rubs out what went wrong, and the text stays.
{
  const text = 'Ранкове сонце розбудило маленьке містечко. ';
  const live = engine.begin({ tool: 'pencil_hb', size: 9, mistakes: 1, mended: 1, mend: 'erase' }, text);
  assert.ok(live.page.strokes.some((s) => s.erased) && live.page.strokes.some((s) => !s.erased));
  assert.equal(live.text, text);
  assert.ok(live.picture({ dpi: 200 }).image.width > 0);
  live.free();
}
// Any pen's words can be rubbed out where they stand.
{
  const live = engine.begin({ tool: 'pen', size: 9 }, '');
  live.marked = 'Чекай ||у четвер||';
  assert.equal(live.text, 'Чекай у четвер');
  assert.ok(live.page.strokes.every((s) => s.erased === s.letter > 5));
  live.free();
}
// The arm behind the writing.
{
  const live = engine.begin({ size: 9 }, 'Так');
  const { frames, left } = JSON.parse(live.arm({ hand: 'left_side' }));
  assert.ok(left && frames.length > 50 && frames.every((f) => f.length === frames[0].length));
  assert.throws(() => live.arm({ pace: 9 }), /pace/);
  live.free();
}
console.log('ok');
