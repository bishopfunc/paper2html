// dist/ を Chrome Web Store に上げる zip にする（AGENTS.md「コマンド」の npm run package、設計書 16 章 Phase 5）。
// 外部の zip のコマンドに頼らず、Node の zlib で ZIP（deflate）を書く。
// 使い方：npm run build のあと node scripts/package.ts（出力は pdf2html-<版>.zip）

import { readFileSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { crc32, deflateRawSync } from 'node:zlib';
import { repoRoot } from './tools.ts';

interface Entry {
  name: string;
  data: Buffer;
}

function listFiles(dir: string): string[] {
  const out: string[] = [];
  for (const name of readdirSync(dir).sort()) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) out.push(...listFiles(path));
    else out.push(path);
  }
  return out;
}

// ZIP の日時は 1980-01-01 00:00 に固定し、作り直しても同じバイト列にする。
const DOS_TIME = 0;
const DOS_DATE = (0 << 9) | (1 << 5) | 1;

function zip(entries: readonly Entry[]): Buffer {
  const locals: Buffer[] = [];
  const centrals: Buffer[] = [];
  let offset = 0;
  for (const e of entries) {
    const name = Buffer.from(e.name, 'utf8');
    const compressed = deflateRawSync(e.data, { level: 9 });
    const crc = crc32(e.data);
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4); // 展開に要る版
    local.writeUInt16LE(0x0800, 6); // 名前は UTF-8
    local.writeUInt16LE(8, 8); // deflate
    local.writeUInt16LE(DOS_TIME, 10);
    local.writeUInt16LE(DOS_DATE, 12);
    local.writeUInt32LE(crc, 14);
    local.writeUInt32LE(compressed.length, 18);
    local.writeUInt32LE(e.data.length, 22);
    local.writeUInt16LE(name.length, 26);
    local.writeUInt16LE(0, 28);
    locals.push(local, name, compressed);
    const central = Buffer.alloc(46);
    central.writeUInt32LE(0x02014b50, 0);
    central.writeUInt16LE(20, 4);
    central.writeUInt16LE(20, 6);
    central.writeUInt16LE(0x0800, 8);
    central.writeUInt16LE(8, 10);
    central.writeUInt16LE(DOS_TIME, 12);
    central.writeUInt16LE(DOS_DATE, 14);
    central.writeUInt32LE(crc, 16);
    central.writeUInt32LE(compressed.length, 20);
    central.writeUInt32LE(e.data.length, 24);
    central.writeUInt16LE(name.length, 28);
    central.writeUInt32LE(offset, 42);
    centrals.push(central, name);
    offset += local.length + name.length + compressed.length;
  }
  const centralSize = centrals.reduce((n, b) => n + b.length, 0);
  const end = Buffer.alloc(22);
  end.writeUInt32LE(0x06054b50, 0);
  end.writeUInt16LE(entries.length, 8);
  end.writeUInt16LE(entries.length, 10);
  end.writeUInt32LE(centralSize, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...locals, ...centrals, end]);
}

const dist = join(repoRoot, 'dist');
const manifest: unknown = JSON.parse(readFileSync(join(dist, 'manifest.json'), 'utf8'));
const version =
  typeof manifest === 'object' && manifest !== null ? Reflect.get(manifest, 'version') : undefined;
if (typeof version !== 'string' || !/^\d+(\.\d+){0,3}$/.test(version)) {
  console.error('package: dist/manifest.json の version が読めません。先に npm run build を流してください。');
  process.exit(1);
}
const entries = listFiles(dist).map((path) => ({
  name: relative(dist, path).split(sep).join('/'),
  data: readFileSync(path),
}));
const out = join(repoRoot, `pdf2html-${version}.zip`);
writeFileSync(out, zip(entries));
console.log(`package: ${relative(repoRoot, out)}（${String(entries.length)} ファイル）`);
