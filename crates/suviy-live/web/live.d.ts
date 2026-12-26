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
  flourishes?: 'off' | 'modest' | 'rich' | 'grand';
  seed?: number;
  /** `#rrggbb` */
  color?: string;
}
export interface Stroke {
  letter: number;
  part: 'body' | 'join' | 'mark';
  start: number;
  seconds: number;
  /** x, y and the width of the ink. */
  points: [number, number, number][];
}
export interface Page {
  width: number;
  height: number;
  size: number;
  rows: { from: number; to: number; x: number; baseline: number; width: number }[];
  strokes: Stroke[];
  seconds: number;
  missing: string;
  /** The first character that did not fit. */
  rest: number | null;
}
export interface Live {
  text: string;
  readonly page: Page;
  readonly svg: string;
  set(options: Options): void;
  setFace(files: { face: string; rules?: string; letters: string[] }): void;
  path(seconds?: number): string;
  play(element: SVGPathElement): void;
  free(): void;
}
export interface Engine {
  readonly hands: string[];
  begin(options?: Options, text?: string): Live;
}
export function load(source: BufferSource | Response | Promise<BufferSource | Response>): Promise<Engine>;
