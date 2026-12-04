// 仮のアイコンの PNG（16、32、48、128 px）を、extension/public/icons/icon.svg と同じ矩形から作る（設計書 9 章「アイコン」）。
// 図柄は Phase 1 で作り直すので、SVG の描画の道具を依存に足さず、矩形だけを塗る。
// 使い方：node scripts/make-icons.ts

import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { crc32, deflateSync } from 'node:zlib';

type Rgb = readonly [number, number, number];
interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
  color: Rgb;
  radius?: number;
}

const ACCENT: Rgb = [0x2f, 0x5d, 0x8a];
const PAPER: Rgb = [0xfb, 0xfa, 0xf7];
// icon.svg と同じ矩形（128 px の座標）。
const BOXES: readonly Box[] = [
  { x: 0, y: 0, w: 128, h: 128, color: ACCENT, radius: 16 },
  { x: 32, y: 20, w: 64, h: 88, color: PAPER },
  { x: 42, y: 38, w: 44, h: 8, color: ACCENT },
  { x: 42, y: 56, w: 44, h: 8, color: ACCENT },
  { x: 42, y: 74, w: 30, h: 8, color: ACCENT },
];

function inside(b: Box, px: number, py: number): boolean {
  if (px < b.x || px >= b.x + b.w || py < b.y || py >= b.y + b.h) return false;
  const r = b.radius ?? 0;
  if (r === 0) return true;
  const cx = Math.min(Math.max(px, b.x + r), b.x + b.w - r);
  const cy = Math.min(Math.max(py, b.y + r), b.y + b.h - r);
  return (px - cx) ** 2 + (py - cy) ** 2 <= r * r;
}

function chunk(type: string, data: Buffer): Buffer {
  const len = Buffer.alloc(4);
  len.writeUInt32BE(data.length);
  const body = Buffer.concat([Buffer.from(type, 'latin1'), data]);
  const crc = Buffer.alloc(4);
  crc.writeUInt32BE(crc32(body));
  return Buffer.concat([len, body, crc]);
}

/** size px の RGBA の PNG。1 画素を 4 × 4 の点で数えて縁をなめらかにする。 */
function png(size: number): Buffer {
  const rows: Buffer[] = [];
  const scale = 128 / size;
  for (let y = 0; y < size; y += 1) {
    const row = Buffer.alloc(1 + size * 4);
    for (let x = 0; x < size; x += 1) {
      let r = 0;
      let g = 0;
      let b = 0;
      let a = 0;
      for (let sy = 0; sy < 4; sy += 1) {
        for (let sx = 0; sx < 4; sx += 1) {
          const px = (x + (sx + 0.5) / 4) * scale;
          const py = (y + (sy + 0.5) / 4) * scale;
          let color: Rgb | null = null;
          for (const box of BOXES) if (inside(box, px, py)) color = box.color;
          if (color !== null) {
            r += color[0];
            g += color[1];
            b += color[2];
            a += 1;
          }
        }
      }
      const o = 1 + x * 4;
      if (a > 0) {
        row[o] = Math.round(r / a);
        row[o + 1] = Math.round(g / a);
        row[o + 2] = Math.round(b / a);
      }
      row[o + 3] = Math.round((a / 16) * 255);
    }
    rows.push(row);
  }
  const header = Buffer.alloc(13);
  header.writeUInt32BE(size, 0);
  header.writeUInt32BE(size, 4);
  header[8] = 8; // ビット深度
  header[9] = 6; // RGBA
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', header),
    chunk('IDAT', deflateSync(Buffer.concat(rows))),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}

const dir = join(import.meta.dirname, '..', 'extension', 'public', 'icons');
for (const size of [16, 32, 48, 128]) {
  writeFileSync(join(dir, `icon${String(size)}.png`), png(size));
}
