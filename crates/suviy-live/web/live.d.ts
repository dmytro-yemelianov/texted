export type Tool = 'pen' | 'ballpoint' | 'gel' | 'pencil_2h' | 'pencil_hb' | 'pencil_2b' | 'pencil_6b';
export interface Options {
  /** A name from `Engine.hands`, or "own" after `setFace`. */
  hand?: string;
  /** The height of a line of letters without a gap. All lengths share your own unit. */
  size?: number;
  /** From one line to the next. */
  line?: number;
  width?: number;
  height?: number;
  align?: 'start' | 'center' | 'end';
  /** The width of a box, for forms with one letter in each. */
  cell?: number;
  /** Writes smaller, down to 60 %, until the text fits. */
  fit?: boolean;
  /** Each from 0 to 1. */
  speed?: number;
  nib?: number;
  life?: number;
  /** The share of words with a letter skipped, doubled or swapped, 0 to 1. The text stays as it is. */
  typos?: number;
  /** The share of words that are misspelt, 0 to 1. */
  mistakes?: number;
  /** The share of words begun twice, repeated, or put in later above the line, 0 to 1. */
  doubts?: number;
  /** How many typos and mistakes are seen and put right, 0 to 1; 0.8 unless said. */
  mended?: number;
  /** How: `any` takes turns. Only pencils `erase`; pens strike out instead. */
  mend?: 'any' | 'strike' | 'scribble' | 'above' | 'erase';
  flourishes?: 'off' | 'modest' | 'rich' | 'grand';
  tool?: Tool;
  /** Sets how far apart lines are, unless `line` does. */
  paper?: 'plain' | 'lines' | 'grid';
  seed?: number;
  /** `#rrggbb` */
  color?: string;
}
export interface Stroke {
  letter: number;
  part: 'body' | 'join' | 'mark' | 'over';
  start: number;
  seconds: number;
  /** x, y and the width of the ink. */
  points: [number, number, number][];
  /** Rubbed out: only a trace is left, and `path` leaves it out. */
  erased: boolean;
}
export interface Page {
  width: number;
  height: number;
  size: number;
  rows: { from: number; to: number; x: number; baseline: number; width: number }[];
  strokes: Stroke[];
  /** Printed lines, each from x, y to x, y. */
  ruling: [number, number, number, number][];
  seconds: number;
  missing: string;
  /** The first character that did not fit. */
  rest: number | null;
}
/** Real paper and a real pen. */
export interface Real {
  /** Points to an inch, 200 to 2400; 1200 unless said. */
  dpi?: number;
  /** Millimetres in the unit of the options; 1 unless said. */
  unit?: number;
  stock?: 'notebook' | 'office' | 'glossy' | 'drawing' | 'newsprint' | 'kraft';
  /** What the sheet lies on; `sheets` unless said. */
  under?: 'sheets' | 'pad' | 'table' | 'glass' | 'cloth';
  /** How hard the hand presses, 0.3 to 2.5; 1 unless said. */
  press?: number;
  /** How much its pressure wavers, 0 to 1; 0.5 unless said. */
  uneven?: number;
  /** How fast the hand writes, 0.3 to 3; 1 unless said. Hurry spoils letters. */
  pace?: number;
  /** Which hand writes and how it is held; a left one may smear. `right` unless said. */
  hand?: 'right' | 'left' | 'left_side' | 'left_hook';
  quality?: 'good' | 'plain' | 'cheap' | 'dying';
  /** For the pen. */
  ink?: 'school' | 'india' | 'gall' | 'watery';
  /** `#rrggbb` instead of the ink's own colour. */
  color?: string;
  /** Shows the paper too, not only the ink. */
  sheet?: boolean;
}
export type Style =
  | 'underline' | 'double' | 'wavy' | 'strike' | 'scribble' | 'crosses' | 'ring' | 'frame' | 'press' | 'insert' | 'erase';
export interface Live {
  text: string;
  /** Sets a text with signs around what stands out, such as `~~struck out~~`. */
  set marked(text: string);
  style(from: number, to: number, name: Style, on?: boolean): void;
  readonly page: Page;
  readonly svg: string;
  set(options: Options): void;
  setFace(files: { face: string; rules?: string; letters: string[] }): void;
  path(seconds?: number): string;
  /** The text as a real pen leaves it, and its place: x, y, width and height. */
  picture(real?: Real): { image: ImageData; place: [number, number, number, number] };
  /** How an arm moves while it writes the text: the data of `arm.html`. */
  arm(real?: Pick<Real, 'press' | 'uneven' | 'pace' | 'hand'>): string;
  /** Fills the path with the colour and the grain of the tool. */
  ink(element: SVGPathElement): void;
  play(element: SVGPathElement): void;
  free(): void;
}
export interface Engine {
  readonly hands: string[];
  readonly tools: Tool[];
  readonly styles: { name: Style; open: string; close: string }[];
  begin(options?: Options, text?: string): Live;
}
export function load(source: BufferSource | Response | Promise<BufferSource | Response>): Promise<Engine>;
