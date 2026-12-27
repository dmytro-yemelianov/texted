// Living handwriting in a browser or Node. No text leaves the page.

/** Loads the engine: `await load(fetch('suviy_live.wasm'))`, or its bytes. */
export async function load(source) {
  const from = await source;
  const bytes = from instanceof Response ? await from.arrayBuffer() : from;
  const { instance } = await WebAssembly.instantiate(bytes);
  return new Engine(instance.exports);
}

class Engine {
  constructor(wasm) { this.wasm = wasm; }

  /** The names of the hands. */
  get hands() { return JSON.parse(this.read(this.wasm.live_hands())); }

  /** What a hand can write with. */
  get tools() { return JSON.parse(this.read(this.wasm.live_tools())); }

  /** The styles a stretch of text may have: `{ name, open, close }`, with their signs. */
  get styles() {
    return JSON.parse(this.read(this.wasm.live_styles())).map(([name, open, close]) => ({ name, open, close }));
  }

  /** Begins a text. See README.md for the options. */
  begin(options = {}, text = '') {
    const live = new Live(this);
    try {
      live.set(options);
      live.text = text;
    } catch (error) {
      live.free();
      throw error;
    }
    return live;
  }

  read(at) {
    if (!at) return null;
    const memory = new Uint8Array(this.wasm.memory.buffer);
    const text = new TextDecoder().decode(memory.subarray(at, memory.indexOf(0, at)));
    this.wasm.live_drop(at);
    return text;
  }

  /** Calls `act` with the place of a text in the engine's memory. */
  lend(text, act) {
    const bytes = new TextEncoder().encode(text.replaceAll('\0', '') + '\0');
    const at = this.wasm.live_room(bytes.length);
    new Uint8Array(this.wasm.memory.buffer).set(bytes, at);
    try {
      const error = this.read(act(at));
      if (error !== null) throw new Error(error);
    } finally {
      this.wasm.live_take_back(at, bytes.length);
    }
  }
}

class Live {
  #engine; #at; #options = {}; #playing = 0;

  constructor(engine) {
    this.#engine = engine;
    this.#at = engine.wasm.live_new();
  }

  /** Changes some options and keeps the others. */
  set(options) {
    const all = { ...this.#options, ...options };
    this.#engine.lend(JSON.stringify(all), (at) => this.#engine.wasm.live_set(this.#at, at));
    this.#options = all;
  }

  /** Writes with a face of your own: `{ face, rules, letters: [] }`, the texts of its files. */
  setFace(files) {
    this.#engine.lend(JSON.stringify(files), (at) => this.#engine.wasm.live_set_face(this.#at, at));
    this.#options = { ...this.#options, hand: 'own' };
  }

  get text() { return this.#engine.read(this.#engine.wasm.live_text(this.#at)); }
  set text(text) { this.#engine.lend(text, (at) => this.#engine.wasm.live_set_text(this.#at, at)); }

  /** Sets a text with signs around what stands out, such as `~~struck out~~`. */
  set marked(text) { this.#engine.lend(text, (at) => this.#engine.wasm.live_set_marked(this.#at, at)); }

  /** Gives the characters from `from` to `to` a style, or takes it away. */
  style(from, to, name, on = true) {
    this.#engine.lend(name, (at) => this.#engine.wasm.live_style(this.#at, from, to, at, on));
  }

  /** Rows, strokes with their time, characters no hand has, and what did not fit. */
  get page() { return JSON.parse(this.#engine.read(this.#engine.wasm.live_page(this.#at))); }

  /** The ink as the `d` of an SVG path to be filled, as far as the pen comes in `seconds`. */
  path(seconds = Infinity) { return this.#engine.read(this.#engine.wasm.live_path(this.#at, seconds)); }

  /** The page as an SVG file. */
  get svg() { return this.#engine.read(this.#engine.wasm.live_svg(this.#at)); }

  /**
   * The text as a real pen leaves it: `{ dpi, unit, stock, under, press, uneven, pace, hand, quality,
   * ink, color, sheet }`. Gives an ImageData and its place `[x, y, width, height]` in the unit of the options, or without
   * `sheet` only the ink, to lay over a form.
   */
  picture({ sheet = false, ...real } = {}) {
    const { wasm } = this.#engine;
    const out = wasm.live_room(32);
    try {
      this.#engine.lend(JSON.stringify(real), (at) => wasm.live_picture(this.#at, at, sheet, out));
      const about = new DataView(wasm.memory.buffer, out, 32);
      const [data, length, width, height] = [0, 4, 8, 12].map((at) => about.getUint32(at, true));
      const place = [16, 20, 24, 28].map((at) => about.getFloat32(at, true));
      const points = new Uint8ClampedArray(wasm.memory.buffer, data, length).slice();
      wasm.live_take_back(data, length);
      const image = globalThis.ImageData ? new ImageData(points, width, height) : { data: points, width, height };
      return { image, place };
    } finally {
      wasm.live_take_back(out, 32);
    }
  }

  /**
   * How an arm moves while it writes the text, for the page `arm.html`: put it in place of
   * `/*DATA*\/null` there. Takes `press`, `uneven`, `pace` and `hand` of `picture`; lengths are in millimetres.
   */
  arm(real = {}) {
    const { wasm } = this.#engine;
    const out = wasm.live_room(4);
    try {
      this.#engine.lend(JSON.stringify(real), (at) => wasm.live_arm(this.#at, at, out));
      return this.#engine.read(new DataView(wasm.memory.buffer, out, 4).getUint32(0, true));
    } finally {
      wasm.live_take_back(out, 4);
    }
  }

  /** Fills an SVG `<path>` with the colour and the grain of the tool. Call it after `set`. */
  ink(element) {
    const id = `ink-${this.#at}`;
    let grain = '';
    this.#engine.lend(id, (at) => { grain = this.#engine.read(this.#engine.wasm.live_grain(this.#at, at)); return 0; });
    const sheet = element.ownerSVGElement;
    sheet.querySelector(`#${id}`)?.parentNode.remove();
    if (grain) {
      const defs = element.ownerDocument.createElementNS('http://www.w3.org/2000/svg', 'defs');
      defs.innerHTML = grain;
      sheet.prepend(defs);
    }
    element.setAttribute('fill', grain ? `url(#${id})` : this.#options.color ?? '#1f2a5a');
  }

  /** Lets the pen write in an SVG `<path>` whatever is new. Call it after each change. */
  play(element) {
    cancelAnimationFrame(this.#playing);
    const { wasm } = this.#engine;
    const step = () => {
      if (!this.#at) return;
      const flag = wasm.live_room(1);
      element.setAttribute('d', this.#engine.read(wasm.live_frame(this.#at, performance.now() / 1000, flag)));
      const moving = new Uint8Array(wasm.memory.buffer)[flag];
      wasm.live_take_back(flag, 1);
      if (moving) this.#playing = requestAnimationFrame(step);
    };
    step();
  }

  free() {
    if (this.#playing) cancelAnimationFrame(this.#playing);
    this.#engine.wasm.live_free(this.#at);
    this.#at = 0;
  }
}
