// ベンチマークに使う実在の論文の PDF を、sha256 で固定して用意する（ADR-0016、ADR-0017、設計書 14 章「速さ」「見た目」）。
// 第三者の論文なのでこの公開のリポジトリにはコミットせず、リポジトリの外のキャッシュ（~/.cache/paper2html/papers/）に置く。
// キャッシュにないときは、URL（arXiv など）から、それもなければ非公開のリポジトリ bishopfunc/paper2html-papers から gh で取得する。
// リポジトリの中に置かないのは、セルフホストのランナーの actions/checkout が .gitignore で除いたファイルも消し、実行のたびに取得し直すことになるため。

import { execFileSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import { homedir } from 'node:os';
import { isAbsolute, join } from 'node:path';
import { which } from '../../scripts/tools.ts';

/** 渡せる PDF のバイト数の上限（設計書 6 章「上限」の PDF のバイト数と同じ 100 MB）。 */
export const MAX_PINNED_PDF_BYTES = 100 * 1024 * 1024;
const DOWNLOAD_TIMEOUT_MS = 60_000;
/** キャッシュの場所を変える環境変数（絶対パス）。 */
export const ENV_PAPERS_DIR = 'PDF2HTML_PAPERS_DIR';
/** 論文の PDF を置く非公開のリポジトリ（owner/name）。PDF2HTML_PAPERS_REPO で変えられる。 */
export const DEFAULT_PAPERS_REPO = 'bishopfunc/paper2html-papers';
export const ENV_PAPERS_REPO = 'PDF2HTML_PAPERS_REPO';
const REPO_PATTERN = /^[A-Za-z0-9-]{1,39}\/[A-Za-z0-9._-]{1,100}$/;
const SHA256_PATTERN = /^[0-9a-f]{64}$/;
const FILE_NAME_PATTERN = /^[A-Za-z0-9][A-Za-z0-9._-]{0,127}\.pdf$/;

/** 固定した PDF。url が null のものは取得せず、利用者がキャッシュに置く（出版社の PDF など）。 */
export interface PinnedPdf {
  fileName: string;
  sha256: string;
  url: string | null;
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
  if (url !== null) {
    if (typeof url !== 'string') throw new Error(`${what} の url の形が違います`);
    let parsed: URL;
    try {
      parsed = new URL(url);
    } catch {
      throw new Error(`${what} の url が URL ではありません`);
    }
    if (parsed.protocol !== 'https:') throw new Error(`${what} の url が https ではありません`);
  }
  return { fileName, sha256, url: url as string | null };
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

/** 非公開のリポジトリの名前。外から来る値なので、owner/name の形に限る。 */
export function papersRepo(env: NodeJS.ProcessEnv = process.env): string {
  const v = env[ENV_PAPERS_REPO];
  const repo = v === undefined || v === '' ? DEFAULT_PAPERS_REPO : v;
  if (!REPO_PATTERN.test(repo)) throw new Error(`${ENV_PAPERS_REPO} は owner/name の形にしてください`);
  return repo;
}

/**
 * 非公開のリポジトリから、gh の login で PDF を取得する（GitHub の contents API の raw）。
 * gh は絶対パスで起こし、引数は配列で渡してシェルを通さない。fileName と repo は形を確かめてある。
 */
function fetchFromRepo(pdf: PinnedPdf, repo: string): Uint8Array {
  const gh = which('gh');
  if (gh === null) throw new Error('gh が見つかりません');
  const from = `${repo} の ${pdf.fileName}`;
  console.log(`PDF を取得する：${from}`);
  const data = execFileSync(gh, ['api', '-H', 'Accept: application/vnd.github.raw', `repos/${repo}/contents/${pdf.fileName}`], {
    maxBuffer: MAX_PINNED_PDF_BYTES + 1,
    stdio: ['ignore', 'pipe', 'pipe'],
    timeout: DOWNLOAD_TIMEOUT_MS,
  });
  return checkFetched(data, pdf, from);
}

/** URL から PDF を取得する。上限を超えるものは読み切る前に止め、先頭が %PDF- で sha256 が合うものだけを返す。 */
async function download(pdf: PinnedPdf & { url: string }): Promise<Uint8Array> {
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

/** URL から、取れなければ非公開のリポジトリから取得する。どちらも失敗したら、理由を並べたエラーで止まる。 */
async function fetchPinned(pdf: PinnedPdf, path: string): Promise<Uint8Array> {
  const reasons: string[] = [];
  if (pdf.url !== null) {
    try {
      return await download({ ...pdf, url: pdf.url });
    } catch (e) {
      reasons.push(e instanceof Error ? e.message : String(e));
    }
  }
  try {
    return fetchFromRepo(pdf, papersRepo());
  } catch (e) {
    // gh の失敗の文言は長く、認証の情報を含みうるので、最初の 1 行だけを出す。
    reasons.push((e instanceof Error ? e.message : String(e)).split('\n')[0] ?? '');
  }
  throw new Error(
    `${pdf.fileName} を取得できません（${reasons.join('、')}）。` +
      `${papersRepo()} を読める gh の login をするか、手元の PDF を ${path} に置いてください（sha256 ${pdf.sha256}）`,
  );
}

/**
 * キャッシュに PDF を用意し（なければ URL か非公開のリポジトリから取得し）、sha256 を確かめてパスを返す。
 * どこからも取得できなければ、置き場所を書いたエラーで止まる。
 */
export async function ensurePinnedPdf(pdf: PinnedPdf, dir: string = papersDir()): Promise<string> {
  const path = join(dir, pdf.fileName);
  if (!existsSync(path)) {
    const data = await fetchPinned(pdf, path);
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
