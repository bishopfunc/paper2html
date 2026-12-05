// 見た目のベンチマークの VLM の採点。ケースごとの pair.png を agy -p（既定）か claude -p に渡し、RUBRIC.md「VLM の採点」の 4 つの観点で採点させて vlm.json に書く（ADR-0016、RUBRIC.md）。
// 使い方：node bench/quality/vlm/judge.ts --out <出力先> [--judge agy|claude] [--model <名前>] [--concurrency <数>] [--cases id1,id2]

import { spawn } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, isAbsolute, join, resolve } from 'node:path';
import { which } from '../../../scripts/tools.ts';
import { ID_PATTERN, caseDir, type Metrics, type Vlm } from '../shared/case-types.ts';
import { JUDGE_DEFAULTS, MAX_CONCURRENCY, parseCaseList, parseJudge, printable, type Judge } from '../shared/options.ts';

/**
 * 1 回の呼び出しの上限。詰まったときだけ切る（ADR-0016）。
 * 2026-12-06 の実測：claude -p（Claude Code 2.1.332）は 1 回 4〜6 秒、agy -p（1.5.25）は 1 回 18〜24 秒で、53 ケースを同時に呼んでも 26 秒。
 */
const CALL_TIMEOUT_MS: Readonly<Record<Judge, number>> = { claude: 45_000, agy: 90_000 };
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
  judge: Judge;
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
  let judge: Judge = 'agy';
  let model: string | null = null;
  let concurrency: number | null = null;
  let cases: string[] | null = null;
  for (let i = 0; i < args.length; i += 1) {
    const arg = args[i] ?? '';
    if (arg === '--out') {
      out = resolve(cwd, value(args, i, arg));
      i += 1;
    } else if (arg === '--judge') {
      judge = parseJudge(value(args, i, arg));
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
  return {
    out,
    judge,
    model: model ?? JUDGE_DEFAULTS[judge].model,
    concurrency: concurrency ?? JUDGE_DEFAULTS[judge].concurrency,
    cases,
  };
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
    '結果は、指定した JSON の形（content、structure、typography、fidelity、comment）で返してください。',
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
  /** init の行が報告したモデルの名前（claude-sonnet-… など）。取れなければ渡した名前のまま。 */
  model: string;
}

/** 本文の中の最初の { から最後の } までを JSON として読む。読めなければ undefined。 */
function jsonInText(text: string): unknown {
  const first = text.indexOf('{');
  const last = text.lastIndexOf('}');
  if (first < 0 || last <= first) return undefined;
  try {
    return JSON.parse(text.slice(first, last + 1)) as unknown;
  } catch {
    return undefined;
  }
}

/**
 * agy -p --output-format json の出力（1 つの JSON）から結果を取り出す。
 * 形は 2026-12-06 に agy 1.5.25 で確かめた：{ status: 'SUCCESS', response, structured_output, ... }。
 */
export function parseAgyOutput(stdout: string, model: string): CallResult {
  let out: unknown;
  try {
    out = JSON.parse(stdout.trim());
  } catch {
    throw new Error('agy -p の出力が JSON ではない');
  }
  if (typeof out !== 'object' || out === null || Array.isArray(out)) throw new Error('agy -p の出力がオブジェクトではない');
  const o = out as Record<string, unknown>;
  if (o['status'] !== 'SUCCESS') {
    const detail = typeof o['error'] === 'string' ? o['error'] : String(o['status']);
    throw new Error(`agy -p が失敗した: ${detail.slice(0, 200)}`);
  }
  let structured: unknown = o['structured_output'];
  if ((structured === undefined || structured === null) && typeof o['response'] === 'string') structured = jsonInText(o['response']);
  return { ...parseJudgement(structured), model };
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
  if (structured === undefined && typeof result['result'] === 'string') structured = jsonInText(result['result']);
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
 * 採点の CLI（agy か claude）の実行ファイルの絶対パス。AGY_BIN か CLAUDE_BIN、~/.local/bin/<名前>、PATH の絶対パスのディレクトリの順に探す。
 * 起動した CLI には利用者の login した認証情報と PDF の切り抜きが渡るので、名前だけで PATH に探させず、
 * 絶対パスの普通のファイルに限る（docs/dev/security.md「プロセスとビルド」）。
 */
export function judgeBin(judge: Judge): string {
  const envName = judge === 'agy' ? 'AGY_BIN' : 'CLAUDE_BIN';
  const env = process.env[envName];
  if (env !== undefined && env !== '') {
    if (!isAbsolute(env) || !isRegularFile(env)) {
      throw new Error(`${envName} は ${judge} の実行ファイルの絶対パスにしてください: ${printable(env)}`);
    }
    return env;
  }
  const home = process.env['HOME'];
  if (home !== undefined && isAbsolute(home)) {
    const local = join(home, '.local', 'bin', judge);
    if (isRegularFile(local)) return local;
  }
  const found = which(judge);
  if (found !== null) return found;
  throw new Error(`${judge} が見つかりません。${envName} に ${judge} の絶対パスを渡すか、--no-vlm で流してください`);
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
      finish(new Error(`${String(CALL_TIMEOUT_MS.claude / 1000)} 秒で返らなかった`));
    }, CALL_TIMEOUT_MS.claude);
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

/**
 * agy -p を 1 回呼ぶ（2026-12-06 に agy 1.5.25 で確かめた）。
 * - agy の stream-json の入力は claude と形が違うので、画像は埋めず、pair.png のパスをプロンプトに書き、
 *   --add-dir でそのケースのディレクトリだけを見せて、agy のファイルを読む道具で読ませる。
 * - agy には --system-prompt がないので、採点の基準はプロンプトの先頭に置く。
 * - --sandbox でコマンドの実行を制限し、cwd をリポジトリの外の空のディレクトリにして、リポジトリの AGENTS.md を読ませない。
 */
function callAgy(bin: string, pairPath: string, hint: string, systemPrompt: string, model: string, cwd: string): Promise<CallResult> {
  const prompt = [
    systemPrompt,
    '',
    hint,
    `採点する画像：${pairPath}`,
    'この画像ファイルを開いて、左の PDF と右の表示を見比べて採点してください。ファイルの書き換えとコマンドの実行はしないでください。',
  ].join('\n');
  const args = [
    '--model', model,
    '--print-timeout', `${String(CALL_TIMEOUT_MS.agy / 1000 - 5)}s`,
    '--output-format', 'json',
    '--json-schema', JSON.stringify(SCHEMA),
    '--add-dir', dirname(pairPath),
    '--sandbox',
    '--disable-slash-commands',
    `-p=${prompt}`,
  ];
  return new Promise((resolvePromise, reject) => {
    const child = spawn(bin, args, { cwd, stdio: ['ignore', 'pipe', 'pipe'] });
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
      finish(new Error(`${String(CALL_TIMEOUT_MS.agy / 1000)} 秒で返らなかった`));
    }, CALL_TIMEOUT_MS.agy);
    child.stdout.setEncoding('utf8');
    child.stderr.setEncoding('utf8');
    child.stdout.on('data', (chunk: string) => {
      stdout += chunk;
      if (stdout.length > MAX_STDOUT) {
        child.kill('SIGKILL');
        finish(new Error('agy -p の出力が大きすぎる'));
      }
    });
    child.stderr.on('data', (chunk: string) => {
      if (stderr.length < 4000) stderr += chunk;
    });
    child.on('error', (err) => finish(new Error(`agy を起動できない: ${err.message}`)));
    child.on('close', (code) => {
      try {
        finish(null, parseAgyOutput(stdout, model));
      } catch (err) {
        const reason = err instanceof Error ? err.message : String(err);
        const tail = stderr.trim().split('\n').slice(-2).join(' ').slice(0, 200);
        finish(new Error(`${reason}（終了コード ${String(code)}${tail === '' ? '' : `、${tail}`}）`));
      }
    });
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
  judge: Judge,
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
      const r =
        judge === 'agy'
          ? await callAgy(bin, pairPath, hint, systemPrompt, model, cwd)
          : await callClaude(bin, image, hint, systemPrompt, model, cwd);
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
  const bin = judgeBin(options.judge);
  const cwd = mkdtempSync(join(tmpdir(), 'bench-quality-judge-'));
  try {
    // 1 ケースの失敗はそのケースの vlm.json に閉じ込め、pool を途中で止めない。
    // 途中で止めると、finally が走っている claude の子の cwd を消してしまうため。
    return await pool(ids, options.concurrency, async (id) => {
      let vlm: Vlm;
      try {
        vlm = await judgeCase(options.judge, bin, options.out, id, systemPrompt, options.model, cwd);
      } catch (err) {
        vlm = { id, status: 'error', error: err instanceof Error ? err.message : String(err) };
      }
      try {
        writeFileSync(join(caseDir(options.out, id), 'vlm.json'), `${JSON.stringify(vlm, null, 2)}\n`);
      } catch (err) {
        process.stderr.write(`judge: ${id} の vlm.json を書けない: ${printable(err instanceof Error ? err.message : String(err))}\n`);
        vlm = { ...vlm, status: 'error', error: 'vlm.json を書けない' };
      }
      // 講評と CLI の stderr は外から来る文字列なので、文字の向きを変える制御文字を除いて端末に出す（docs/dev/security.md）。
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
    const failed = results.filter((r) => r.status === 'error').length;
    process.stdout.write(
      `judge: ${String(ok)}/${String(results.length)} 件を採点した（${String(Date.now() - started)} ms、${options.judge}：${options.model}、同時 ${String(options.concurrency)}）\n`,
    );
    // 採点を試みたケースがすべて失敗したら、CLI の login が切れたなどの全体の問題なので、段を失敗させる。
    // 一部の失敗は、そのケースの vlm_status に残してルールの点で総合の点を決める（RUBRIC.md「総合の点と評価」）。
    if (failed > 0 && ok === 0) {
      process.stderr.write(`judge: 採点を試みた ${String(failed)} 件がすべて失敗した。${options.judge} の login と、vlm.json の error を確かめてください\n`);
      process.exitCode = 1;
    }
  } catch (err) {
    process.stderr.write(`judge: ${printable(err instanceof Error ? err.message : String(err))}\n`);
    process.exitCode = 1;
  }
}
