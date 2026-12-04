// fixtures の LaTeX のソースが \includegraphics で読むラスター画像を作る（設計書 14 章「速さ」、docs/dev/testing.md「テスト用のデータ」）。
// 画像をリポジトリに置かずにここで作るのは、同じ画像を 2 か所（PNG と PDF）にコミットしないため。
// 乱数は固定の種から作るので、同じ Node（同じ zlib）なら毎回同じバイト列になる。

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { crc32, deflateSync } from 'node:zlib';

const WIDTH = 480;
const HEIGHT = 320;
/** 画素ごとに足す揺れの幅（0〜255 の値に ±NOISE）。写真のように圧縮しにくくするために入れる。 */
const NOISE = 4;

type Pattern = (x: number, y: number) => readonly [number, number, number];

/** 作る画像の名前と模様。名前は fixtures/tex/large.tex の \rasterfigure の引数と合わせる。 */
const PATTERNS: Readonly<Record<string, Pattern>> = {
  a: (x) => {
    const v = 128 + 100 * Math.sin(x / 12);
    return [v, 160, 255 - v];
  },
  b: (x, y) => {
    const r = Math.hypot(x - WIDTH / 2, y - HEIGHT / 2);
    const v = 128 + 110 * Math.cos(r / 9);
    return [200, v, v / 2];
  },
  c: (x, y) => {
    const v = (Math.floor(x / 40) + Math.floor(y / 40)) % 2 === 0 ? 220 : 40;
    return [v, v, 120];
  },
  d: (x, y) => {
    const v = (255 * (x + y)) / (WIDTH + HEIGHT);
    return [v, 255 - v, 128];
  },
};

function chunk(type: string, data: Buffer): Buffer {
  const length = Buffer.alloc(4);
  length.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type, 'latin1'), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body));
  return Buffer.concat([length, body, crc]);
}

/** 模様に、固定の種の線形合同法で作った揺れを足した RGB の PNG を作る。 */
function encodePng(pattern: Pattern, seed: number): Buffer {
  let state = seed >>> 0;
  const next = (): number => {
    state = (Math.imul(state, 1664525) + 1013904223) >>> 0;
    return state / 0x1_0000_0000;
  };
  const raw = Buffer.alloc((WIDTH * 3 + 1) * HEIGHT);
  let offset = 0;
  for (let y = 0; y < HEIGHT; y += 1) {
    raw[offset] = 0; // 行のフィルタ：なし
    offset += 1;
    for (let x = 0; x < WIDTH; x += 1) {
      for (const channel of pattern(x, y)) {
        const value = Math.round(channel + (next() * 2 - 1) * NOISE);
        raw[offset] = Math.min(255, Math.max(0, value));
        offset += 1;
      }
    }
  }
  const header = Buffer.alloc(13);
  header.writeUInt32BE(WIDTH, 0);
  header.writeUInt32BE(HEIGHT, 4);
  header[8] = 8; // 1 チャンネルあたりのビット数
  header[9] = 2; // 色の種類：RGB
  // 圧縮、フィルタ、インターレースはどれも 0（既定、インターレースなし）。
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', header),
    chunk('IDAT', deflateSync(raw, { level: 9 })),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

/** dir に noise-<名前>.png を作る。 */
export function writeFixtureImages(dir: string): void {
  let seed = 1;
  for (const [name, pattern] of Object.entries(PATTERNS)) {
    writeFileSync(join(dir, `noise-${name}.png`), encodePng(pattern, seed));
    seed += 1;
  }
}
