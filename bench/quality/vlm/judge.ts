// 見た目のベンチマークの VLM の採点。ケースごとの pair.png を claude -p に渡し、RUBRIC.md「VLM の採点」の 4 つの観点で採点させて vlm.json に書く（ADR-0016、RUBRIC.md）。
// 使い方：node bench/quality/vlm/judge.ts --out <出力先> [--model sonnet] [--concurrency 16] [--cases id1,id2]

import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { isAbsolute, join, resolve } from 'node:path';
import { which } from '../../../scripts/tools.ts';
import { ID_PATTERN, caseDir, type Metrics, type Vlm } from '../shared/case-types.ts';
import { DEFAULT_CONCURRENCY, DEFAULT_MODEL, MAX_CONCURRENCY, parseCaseList, printable } from '../shared/options.ts';

/**
 * 1 回の呼び出しの上限。
 * 2026-12-06 に Claude Code 2.1.332 で実測すると、1 回は数秒（53 ケースを並列 16 で約 30 秒）で返るので、詰まったときだけ切る（ADR-0016）。
 */
const CALL_TIMEOUT_MS = 45_000;
/** 失敗したときに呼び直す回数。 */
const RETRIES = 1;
/** VLM の講評の長さの上限（報告に出すので、長すぎる応答は切る）。 */
const MAX_COMMENT = 400;
/** claude -p の標準出力の上限。これを超えたら打ち切る。 */
const MAX_STDOUT = 4 * 1024 * 1024;
/** pair.png の大きさの上限（base64 にして 1 行の JSON で渡すため）。 */
const MAX_IMAGE_BYTES = 8 * 1024 * 1024;
const MODEL_PATTERN = /^[a-z0-9.-]+$/;

const rubricPath = join(import.meta.dirname, '..', '..', 'docs', 'RUBRIC.md');

export type Scores = NonNullable<Vlm['scores']>;
export const CRITERIA = ['content', 'structure', 'typography', 'fidelity'] as const;

export interface JudgeOptions {
  out: string;
  model: string;
  concurrency: number;
  cases: string[] | null;
}

function value(args: readonly string[], i: number, name: string): string {
  const v = args[i + 1];
  if (v === undefined || v.startsWith('--')) throw new Error(`${name} の後ろに値を渡してください`);
  return v;
}

export function parseJudgeArgs(args: readonly string[], cwd: string): JudgeOptions {
  let out: string | null = null;
  let model = DEFAULT_MODEL;
  let concurrency = DEFAULT_CONCURRENCY;
  let cases: string[] | null = null;
  for (let i = 0; i < args.length; i += 1) {
    const arg = args[i] ?? '';
    if (arg === '--out') {
      out = resolve(cwd, value(args, i, arg));
      i += 1;
    } else if (arg === '--model') {
      model = value(args, i, arg);
      if (!MODEL_PATTERN.test(model)) throw new Error(`--model の形が違います: ${printable(model)}`);
      i += 1;
    } else if (arg === '--concurrency') {
      const text = value(args, i, arg);
      const n = /^\d+$/.test(text) ? Number(text) : Number.NaN;
      if (!(n >= 1 && n <= MAX_CONCURRENCY)) {
        throw new Error(`--concurrency には 1〜${String(MAX_CONCURRENCY)} の整数を渡してください: ${printable(text)}`);
      }
      concurrency = n;
      i += 1;
    } else if (arg === '--cases') {
      cases = parseCaseList(value(args, i, arg));
      i += 1;
    } else {
      throw new Error(`知らない引数です: ${printable(arg)}`);
    }
  }
  if (out === null) throw new Error('--out に出力先を渡してください');
  return { out, model, concurrency, cases };
}

/**
 * RUBRIC.md から「VLM の採点」の節を切り出す。
 * 採点の基準の正本は RUBRIC.md なので、プロンプトに基準を書き写さず、実行のたびに読む。
 */
export function rubricVlmSection(markdown: string): string {
  const start = markdown.indexOf('## VLM の採点');
  if (start < 0) throw new Error('RUBRIC.md に「## VLM の採点」の節がありません');
  const next = markdown.indexOf('\n## ', start + 1);
  return markdown.slice(start, next < 0 ? undefined : next).trim();
}

/** ケースの種類ごとの、VLM への短い補足。 */
const MODE_HINTS: Record<string, string> = {
  text: '文字の段落か見出しです。行の折り返しの位置と段の幅の違いは減点しません。',
  math: '別行数式です。記号、添字、分数、平方根、式の番号を見比べてください。',
  table: '表です。セルの文字、行と列の並び、罫線を見比べてください。',
  raster: '図とキャプションです。図の線、文字、色と、キャプションの文字を見比べてください。',
};

export function buildSystemPrompt(rubricSection: string): string {
  return [
    'あなたは、論文の PDF を HTML に変換した結果の見た目を採点する審査員です。',
    '渡す画像は 1 枚で、左に元の PDF の切り抜き（見出し「PDF」）、右に変換した HTML の表示のスクリーンショット（見出し「表示」）を並べています。',
    '表示は HTML なので、行の折り返しの位置と段の幅が PDF と違うのは減点しません。画像の見出しの文字と、画像の外枠と余白は採点の対象にしません。',
    '次の採点基準の 4 つの観点を、1〜5 の整数で採点してください。',
    '',
    rubricSection,
    '',
    'comment には、減点した理由を日本語で 1〜2 文で書いてください（満点なら一致している点を 1 文で）。',
    '結果は StructuredOutput で返してください。',
  ].join('\n');
}

export const SCHEMA = {
  type: 'object',
  properties: {
    content: { type: 'integer', minimum: 1, maximum: 5 },
    structure: { type: 'integer', minimum: 1, maximum: 5 },
    typography: { type: 'integer', minimum: 1, maximum: 5 },
    fidelity: { type: 'integer', minimum: 1, maximum: 5 },
    comment: { type: 'string' },
  },
  required: ['content', 'structure', 'typography', 'fidelity', 'comment'],
  additionalProperties: false,
} as const;

/**
 * VLM の点 = 4 つの観点の平均 m について (m − 1) / 4 × 100（RUBRIC.md「VLM の採点」）。
 * 評価の境目で丸めの差が出ないよう、丸めずに返す（丸めるのは報告に表示するときだけ）。
 */
export function vlmScoreOf(scores: Scores): number {
  const m = (scores.content + scores.structure + scores.typography + scores.fidelity) / 4;
  return ((m - 1) / 4) * 100;
}

/** VLM の応答は外から来る値なので、形と範囲を確かめる。 */
export function parseJudgement(value: unknown): { scores: Scores; comment: string } {
  if (typeof value !== 'object' || value === null || Array.isArray(value)) throw new Error('応答がオブジェクトではない');
  const v = value as Record<string, unknown>;
  const score = (key: (typeof CRITERIA)[number]): number => {
    const n = v[key];
    if (typeof n !== 'number' || !Number.isInteger(n) || n < 1 || n > 5) throw new Error(`${key} が 1〜5 の整数ではない`);
    return n;
  };
  const comment = v['comment'];
  if (typeof comment !== 'string' || comment.trim() === '') throw new Error('comment が空');
  const scores: Scores = {
    content: score('content'),
    structure: score('structure'),
    typography: score('typography'),
    fidelity: score('fidelity'),
  };
  const trimmed = comment.trim();
  return { scores, comment: trimmed.length > MAX_COMMENT ? `${trimmed.slice(0, MAX_COMMENT)}…` : trimmed };
}

interface CallResult {
  scores: Scores;
  comment: string;
  /** init の行が報告したモデルの名前（claude-sonnet-… など）。取れなければ別名のまま。 */
  model: string;
}

/** stream-json の出力の行から、結果を取り出す。 */
export function parseStreamOutput(stdout: string, alias: string): CallResult {
  let model = alias;
  let result: Record<string, unknown> | null = null;
  for (const line of stdout.split('\n')) {
    if (line.trim() === '') continue;
    let msg: unknown;
    try {
      msg = JSON.parse(line);
    } catch {
      continue;
    }
    if (typeof msg !== 'object' || msg === null) continue;
    const m = msg as Record<string, unknown>;
    if (m['type'] === 'system' && m['subtype'] === 'init' && typeof m['model'] === 'string') model = m['model'];
    if (m['type'] === 'result') result = m;
  }
  if (result === null) throw new Error('claude -p の出力に result の行がない');
  if (result['is_error'] === true || result['subtype'] !== 'success') {
    const detail = typeof result['result'] === 'string' ? result['result'] : String(result['subtype']);
    throw new Error(`claude -p が失敗した: ${detail.slice(0, 200)}`);
  }
  let structured: unknown = result['structured_output'];
  // structured_output がないときは、本文の JSON を読む。
  if (structured === undefined && typeof result['result'] === 'string') {
    const text = result['result'];
    const first = text.indexOf('{');
    const last = text.lastIndexOf('}');
    if (first >= 0 && last > first) {
      try {
        structured = JSON.parse(text.slice(first, last + 1));
      } catch {
        structured = undefined;
      }
    }
  }
  return { ...parseJudgement(structured), model };
}

function isRegularFile(path: string): boolean {
  try {
    return statSync(path).isFile();
  } catch {
    return false;
  }
}

/**
 * claude の実行ファイルの絶対パス。CLAUDE_BIN、~/.local/bin/claude、PATH の絶対パスのディレクトリの順に探す。
 * 起動した claude には利用者の login した認証情報と PDF の切り抜きが渡るので、名前だけで PATH に探させず、
 * 絶対パスの普通のファイルに限る（docs/dev/security.md「プロセスとビルド」）。
 */
export function claudeBin(): string {
  const env = process.env['CLAUDE_BIN'];
  if (env !== undefined && env !== '') {
    if (!isAbsolute(env) || !isRegularFile(env)) {
      throw new Error(`CLAUDE_BIN は claude の実行ファイルの絶対パスにしてください: ${printable(env)}`);
    }
    return env;
  }
  const home = process.env['HOME'];
  if (home !== undefined && isAbsolute(home)) {
    const local = join(home, '.local', 'bin', 'claude');
    if (isRegularFile(local)) return local;
  }
  const found = which('claude');
  if (found !== null) return found;
  throw new Error('claude が見つかりません。CLAUDE_BIN に claude の絶対パスを渡すか、--no-vlm で流してください');
}

/**
 * claude -p を 1 回呼ぶ。速くするため（2026-12-06 に Claude Code 2.1.332 で実測）：
 * - 画像は stream-json の利用者のメッセージに base64 で埋める（Read の道具を使わせると 1 往復増える）。
 * - --system-prompt で既定のシステムプロンプトを置き換え、--tools "" と --strict-mcp-config と --setting-sources "" で
 *   道具、MCP、設定、フックを読まない。既定のままだと MCP の道具の定義で入力が 11 万トークンになり、遅く高い。
 * - cwd をリポジトリの外の空のディレクトリにし、リポジトリの CLAUDE.md と AGENTS.md を読ませない。
 */
function callClaude(
  bin: string,
  image: Buffer,
  hint: string,
  systemPrompt: string,
  model: string,
  cwd: string,
): Promise<CallResult> {
  const args = [
    '-p',
    '--input-format', 'stream-json',
    '--output-format', 'stream-json',
    '--verbose',
    '--model', model,
    '--json-schema', JSON.stringify(SCHEMA),
    '--system-prompt', systemPrompt,
    '--tools', '',
    '--strict-mcp-config',
    '--setting-sources', '',
    '--disable-slash-commands',
    '--no-session-persistence',
  ];
  const message = {
    type: 'user',
    message: {
      role: 'user',
      content: [
        { type: 'image', source: { type: 'base64', media_type: 'image/png', data: image.toString('base64') } },
        { type: 'text', text: `${hint}\n左の PDF と右の表示を見比べて採点してください。` },
      ],
    },
  };
  return new Promise((resolvePromise, reject) => {
    const child = spawn(bin, args, { cwd, stdio: ['pipe', 'pipe', 'pipe'] });
    let stdout = '';
    let stderr = '';
    let settled = false;
    const finish = (err: Error | null, value?: CallResult): void => {
      if (settled) return;
      settled = true;
      clearTimeout(timer);
      if (err !== null) reject(err);
      else if (value !== undefined) resolvePromise(value);
    };
    const timer = setTimeout(() => {
      child.kill('SIGKILL');
      finish(new Error(`${String(CALL_TIMEOUT_MS / 1000)} 秒で返らなかった`));
    }, CALL_TIMEOUT_MS);
    child.stdout.setEncoding('utf8');
    child.stderr.setEncoding('utf8');
    child.stdout.on('data', (chunk: string) => {
      stdout += chunk;
      if (stdout.length > MAX_STDOUT) {
        child.kill('SIGKILL');
        finish(new Error('claude -p の出力が大きすぎる'));
      }
    });
    child.stderr.on('data', (chunk: string) => {
      if (stderr.length < 4000) stderr += chunk;
    });
    child.on('error', (err) => finish(new Error(`claude を起動できない: ${err.message}`)));
    child.on('close', (code) => {
      try {
        finish(null, parseStreamOutput(stdout, model));
      } catch (err) {
        const reason = err instanceof Error ? err.message : String(err);
        const tail = stderr.trim().split('\n').slice(-2).join(' ').slice(0, 200);
        finish(new Error(`${reason}（終了コード ${String(code)}${tail === '' ? '' : `、${tail}`}）`));
      }
    });
    child.stdin.on('error', () => {
      // 子が先に終わったときの EPIPE は close の側で扱う。
    });
    child.stdin.end(`${JSON.stringify(message)}\n`);
  });
}

function readMetrics(dir: string): Metrics | null {
  const path = join(dir, 'metrics.json');
  if (!existsSync(path)) return null;
  try {
    return JSON.parse(readFileSync(path, 'utf8')) as Metrics;
  } catch {
    return null;
  }
}

async function judgeCase(
  bin: string,
  out: string,
  id: string,
  systemPrompt: string,
  model: string,
  cwd: string,
): Promise<Vlm> {
  const dir = caseDir(out, id);
  const metrics = readMetrics(dir);
  // 表示で見つからないケースは VLM の点も 0 にする（RUBRIC.md）。report.ts がそうするので、VLM には渡さない。
  if (metrics !== null && !metrics.found) {
    return { id, status: 'skipped', error: '表示に見つからないので VLM に渡さない' };
  }
  const pairPath = join(dir, 'pair.png');
  let image: Buffer;
  try {
    image = readFileSync(pairPath);
  } catch (err) {
    return { id, status: 'error', error: `pair.png を読めない: ${err instanceof Error ? err.message : String(err)}` };
  }
  if (image.length > MAX_IMAGE_BYTES) return { id, status: 'error', error: 'pair.png が大きすぎる' };
  const hint = (metrics !== null ? MODE_HINTS[metrics.mode] : undefined) ?? '';
  const started = Date.now();
  let lastError = '';
  for (let attempt = 0; attempt <= RETRIES; attempt += 1) {
    try {
      const r = await callClaude(bin, image, hint, systemPrompt, model, cwd);
      return {
        id,
        status: 'ok',
        model: r.model,
        scores: r.scores,
        vlmScore: vlmScoreOf(r.scores),
        comment: r.comment,
        durationMs: Date.now() - started,
      };
    } catch (err) {
      lastError = err instanceof Error ? err.message : String(err);
    }
  }
  return { id, status: 'error', error: lastError, model, durationMs: Date.now() - started };
}

/** 並びの順に、同時に limit 個までの仕事を走らせる。 */
async function pool<T, R>(items: readonly T[], limit: number, work: (item: T) => Promise<R>): Promise<R[]> {
  const results: R[] = new Array<R>(items.length);
  let next = 0;
  const worker = async (): Promise<void> => {
    while (next < items.length) {
      const i = next;
      next += 1;
      results[i] = await work(items[i] as T);
    }
  };
  await Promise.all(Array.from({ length: Math.min(limit, items.length) }, worker));
  return results;
}

/** pair.png のあるケースの ID（cases を指定したらそのうち pair.png のあるもの）。 */
export function listCases(out: string, cases: readonly string[] | null): string[] {
  const root = join(out, 'cases');
  const ids =
    cases ?? (existsSync(root) ? readdirSync(root, { withFileTypes: true }).filter((d) => d.isDirectory()).map((d) => d.name) : []);
  return ids.filter((id) => ID_PATTERN.test(id) && existsSync(join(caseDir(out, id), 'pair.png'))).sort();
}

export async function judge(options: JudgeOptions): Promise<Vlm[]> {
  const systemPrompt = buildSystemPrompt(rubricVlmSection(readFileSync(rubricPath, 'utf8')));
  const ids = listCases(options.out, options.cases);
  if (options.cases !== null) {
    for (const id of options.cases.filter((c) => !ids.includes(c))) {
      process.stderr.write(`judge: ${id} は pair.png がないので飛ばす\n`);
    }
  }
  // ケースごとに探すと、見つからないときに全ケースが同じ理由で失敗するので、始めに 1 度だけ決める。
  const bin = claudeBin();
  const cwd = mkdtempSync(join(tmpdir(), 'bench-quality-judge-'));
  try {
    // 1 ケースの失敗はそのケースの vlm.json に閉じ込め、pool を途中で止めない。
    // 途中で止めると、finally が走っている claude の子の cwd を消してしまうため。
    return await pool(ids, options.concurrency, async (id) => {
      let vlm: Vlm;
      try {
        vlm = await judgeCase(bin, options.out, id, systemPrompt, options.model, cwd);
      } catch (err) {
        vlm = { id, status: 'error', error: err instanceof Error ? err.message : String(err) };
      }
      try {
        writeFileSync(join(caseDir(options.out, id), 'vlm.json'), `${JSON.stringify(vlm, null, 2)}\n`);
      } catch (err) {
        process.stderr.write(`judge: ${id} の vlm.json を書けない: ${printable(err instanceof Error ? err.message : String(err))}\n`);
        vlm = { ...vlm, status: 'error', error: 'vlm.json を書けない' };
      }
      // 講評と claude の stderr は外から来る文字列なので、文字の向きを変える制御文字を除いて端末に出す（docs/dev/security.md）。
      const detail =
        vlm.status === 'ok'
          ? `${String(vlm.vlmScore)} 点（${String(vlm.durationMs)} ms）`
          : `${vlm.status}: ${printable(vlm.error ?? '')}`;
      process.stdout.write(`judge: ${id} ${detail}\n`);
      return vlm;
    });
  } finally {
    rmSync(cwd, { recursive: true, force: true });
  }
}

if (import.meta.main) {
  try {
    const options = parseJudgeArgs(process.argv.slice(2), process.cwd());
    const started = Date.now();
    const results = await judge(options);
    const ok = results.filter((r) => r.status === 'ok').length;
    process.stdout.write(
      `judge: ${String(ok)}/${String(results.length)} 件を採点した（${String(Date.now() - started)} ms、${options.model}、同時 ${String(options.concurrency)}）\n`,
    );
  } catch (err) {
    process.stderr.write(`judge: ${printable(err instanceof Error ? err.message : String(err))}\n`);
    process.exitCode = 1;
  }
}
