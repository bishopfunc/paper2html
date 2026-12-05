// ベンチマークに使う実在の論文の PDF を、sha256 で固定して用意する（ADR-0016、ADR-0017、ADR-0019、設計書 14 章「速さ」「見た目」）。
// 第三者の論文で再配布できないので、このリポジトリにはコミットせず、公開の URL から取得してリポジトリの外のキャッシュ（~/.cache/paper2html/papers/）に置く。
// リポジトリの中に置かないのは、セルフホストのランナーの actions/checkout が .gitignore で除いたファイルも消し、実行のたびに取得し直すことになるため。

import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { isAbsolute, join } from 'node:path';

/** 渡せる PDF のバイト数の上限（設計書 6 章「上限」の PDF のバイト数と同じ 100 MB）。 */
export const MAX_PINNED_PDF_BYTES = 100 * 1024 * 1024;
const DOWNLOAD_TIMEOUT_MS = 60_000;
/** キャッシュの場所を変える環境変数（絶対パス）。 */
export const ENV_PAPERS_DIR = 'PDF2HTML_PAPERS_DIR';
const SHA256_PATTERN = /^[0-9a-f]{64}$/;
const FILE_NAME_PATTERN = /^[A-Za-z0-9][A-Za-z0-9._-]{0,127}\.pdf$/;

/** 固定した PDF。url は取得元の公開の URL（https）。 */
export interface PinnedPdf {
  fileName: string;
  sha256: string;
  url: string;
}

/** キャッシュのディレクトリ。PDF2HTML_PAPERS_DIR（絶対パス）か ~/.cache/paper2html/papers。 */
export function papersDir(env: NodeJS.ProcessEnv = process.env): string {
  const v = env[ENV_PAPERS_DIR];
  if (v !== undefined && v !== '') {
    if (!isAbsolute(v)) throw new Error(`${ENV_PAPERS_DIR} は絶対パスにしてください`);
    return v;
  }
  return join(homedir(), '.cache', 'paper2html', 'papers');
}

/** JSON から来た値を確かめる。fileName はパスに使うので、区切りを含まない形に限る。url は https に限る。 */
export function checkPinnedPdf(value: { fileName: unknown; sha256: unknown; url: unknown }, what: string): PinnedPdf {
  const { fileName, sha256, url } = value;
  if (typeof fileName !== 'string' || !FILE_NAME_PATTERN.test(fileName)) throw new Error(`${what} の fileName の形が違います`);
  if (typeof sha256 !== 'string' || !SHA256_PATTERN.test(sha256)) throw new Error(`${what} の sha256 の形が違います`);
  if (typeof url !== 'string') throw new Error(`${what} の url の形が違います`);
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    throw new Error(`${what} の url が URL ではありません`);
  }
  if (parsed.protocol !== 'https:') throw new Error(`${what} の url が https ではありません`);
  return { fileName, sha256, url };
}

export function sha256Of(data: Uint8Array): string {
  return createHash('sha256').update(data).digest('hex');
}

/** 取得したものが PDF で、sha256 が固定した値と合うことを確かめる。 */
function checkFetched(data: Uint8Array, pdf: PinnedPdf, from: string): Uint8Array {
  if (data.length > MAX_PINNED_PDF_BYTES) throw new Error(`PDF が上限の 100 MB を超えています: ${from}`);
  if (Buffer.from(data.subarray(0, 5)).toString('latin1') !== '%PDF-') throw new Error(`取得したものが PDF ではありません: ${from}`);
  const actual = sha256Of(data);
  if (actual !== pdf.sha256) throw new Error(`取得した PDF の sha256 が固定した値と違います（${actual}、期待は ${pdf.sha256}）: ${from}`);
  return data;
}

/** URL から PDF を取得する。上限を超えるものは読み切る前に止め、先頭が %PDF- で sha256 が合うものだけを返す。 */
async function download(pdf: PinnedPdf): Promise<Uint8Array> {
  console.log(`PDF を取得する：${pdf.url}`);
  const res = await fetch(pdf.url, { redirect: 'follow', signal: AbortSignal.timeout(DOWNLOAD_TIMEOUT_MS) });
  if (!res.ok || res.body === null) throw new Error(`PDF を取得できません（HTTP ${String(res.status)}）: ${pdf.url}`);
  const length = Number(res.headers.get('content-length') ?? '0');
  if (length > MAX_PINNED_PDF_BYTES) throw new Error(`PDF が上限の 100 MB を超えています: ${pdf.url}`);
  const chunks: Uint8Array[] = [];
  let total = 0;
  for await (const chunk of res.body) {
    total += chunk.byteLength;
    if (total > MAX_PINNED_PDF_BYTES) throw new Error(`PDF が上限の 100 MB を超えています: ${pdf.url}`);
    chunks.push(chunk);
  }
  return checkFetched(Buffer.concat(chunks), pdf, pdf.url);
}

/**
 * キャッシュに PDF を用意し（なければ URL から取得し）、sha256 を確かめてパスを返す。
 * 取得できないときは、手元の PDF の置き場所を書いたエラーで止まる。
 */
export async function ensurePinnedPdf(pdf: PinnedPdf, dir: string = papersDir()): Promise<string> {
  const path = join(dir, pdf.fileName);
  if (!existsSync(path)) {
    let data: Uint8Array;
    try {
      data = await download(pdf);
    } catch (e) {
      throw new Error(`${e instanceof Error ? e.message : String(e)}。取得できないときは、手元の PDF を ${path} に置いてください（sha256 ${pdf.sha256}）`);
    }
    mkdirSync(dir, { recursive: true });
    // 途中で止まっても壊れたファイルを残さないよう、別の名前に書いてから置き換える。
    const tmp = `${path}.${String(process.pid)}.tmp`;
    try {
      writeFileSync(tmp, data);
      renameSync(tmp, path);
    } finally {
      rmSync(tmp, { force: true });
    }
  }
  const data = readFileSync(path);
  if (data.length > MAX_PINNED_PDF_BYTES) throw new Error(`${path} が上限の 100 MB を超えています`);
  const sha = sha256Of(data);
  if (sha !== pdf.sha256) throw new Error(`${path} の sha256 が固定した値と違います（${sha}、期待は ${pdf.sha256}）。消すか置き直してから流し直してください。`);
  if (data.subarray(0, 5).toString('latin1') !== '%PDF-') throw new Error(`${path} が PDF ではありません`);
  return path;
}
