// @vitest-environment jsdom
// 参考文献のカード（設計書 9 章「表示の状態」の参考文献のカード）。開き方と閉じ方を、マウス、キーボード、タッチの操作ごとに確かめる。

import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  CARD_GAP_PX,
  CARD_MARGIN_PX,
  CITATION_BACKLINK_LABEL,
  CITATION_HIGHLIGHT_MS,
  citationBacklinkName,
  CLOSE_DELAY_MS,
  COPY_CITATION_LABEL,
  FOOTNOTE_CARD_JUMP,
  FOOTNOTE_CARD_LABEL,
  citationLink,
  citationText,
  collectCitations,
  copyReferenceItem,
  OPEN_DELAY_MS,
  placeCard,
  linkReferenceLabels,
  REFERENCE_CARD_JUMP,
  REFERENCE_CARD_LABEL,
  referenceItem,
  referenceLabelText,
  SCHOLAR_QUERY_MAX,
  SCHOLAR_SEARCH_LABEL,
  scholarQuery,
  scholarSearchUrl,
  setupReferenceCards,
} from '../src/shared/dom/reference-card.ts';
import { COPIED_LABEL, COPY_FAILED_LABEL, COPY_FEEDBACK_MS } from '../src/shared/dom/copy-tex.ts';

const ARTICLE = `
<p>Earlier notes used fixed windows <a href="#bib-1" id="cite-1">[1]</a> or weights <a href="#bib-2" id="cite-2">[2]</a>,
see <a href="#fig-1" id="fig-ref">Figure 1</a> and <a href="#bib-9" id="cite-missing">[9]</a>.</p>
<ol class="references">
  <li id="bib-1" data-testid="viewer-reference"><span class="reference-label">[1]</span>A. Example. Averaging readings over a fixed window. 2020.</li>
  <li id="bib-2" data-testid="viewer-reference"><span class="reference-label">[2]</span>B. Example. Exponential weights <span class="math-inline" data-math="1" data-testid="viewer-math" id="x">x</span>.<button>TeX をコピー</button></li>
</ol>`;

let dispose: (() => void) | null = null;

function setup(writeText?: (text: string) => Promise<void>) {
  document.body.innerHTML = `<article id="article">${ARTICLE}</article><p id="outside">outside</p>`;
  const article = document.getElementById('article') as HTMLElement;
  dispose = setupReferenceCards(article, writeText === undefined ? { prefix: 'viewer' } : { prefix: 'viewer', writeText });
  const card = document.querySelector<HTMLElement>('[data-testid="viewer-reference-card"]');
  if (card === null) throw new Error('カードがない');
  const link = (id: string) => document.getElementById(id) as HTMLAnchorElement;
  return { article, card, link };
}

function pointer(target: Element, type: string, pointerType: string, relatedTarget: Element | null = null): void {
  target.dispatchEvent(new PointerEvent(type, { bubbles: type !== 'pointerenter' && type !== 'pointerleave', pointerType, relatedTarget }));
}

/** 押して離してから click を送る。click の既定の動作を止めたかを返す。 */
function tap(target: Element, pointerType: string): boolean {
  pointer(target, 'pointerdown', pointerType);
  pointer(target, 'pointerup', pointerType);
  const click = new MouseEvent('click', { bubbles: true, cancelable: true });
  target.dispatchEvent(click);
  return click.defaultPrevented;
}

const squash = (s: string | null): string => (s ?? '').replace(/\s+/g, ' ').trim();

describe('placeCard', () => {
  const viewport = { width: 1000, height: 800 };
  const card = { width: 300, height: 120 };

  it('リンクの下に、リンクの左端にそろえて置く', () => {
    expect(placeCard({ left: 100, top: 200, right: 120, bottom: 220 }, card, viewport)).toEqual({
      left: 100,
      top: 220 + CARD_GAP_PX,
    });
  });

  it('下に収まらず上に収まるときは上に置き、どちらにも収まらなければ下に置く', () => {
    expect(placeCard({ left: 100, top: 700, right: 120, bottom: 720 }, card, viewport).top).toBe(700 - CARD_GAP_PX - 120);
    expect(placeCard({ left: 100, top: 50, right: 120, bottom: 70 }, { width: 300, height: 760 }, viewport).top).toBe(
      70 + CARD_GAP_PX,
    );
  });

  it('画面の右端からはみ出すなら左へずらし、左端より左には出さない', () => {
    expect(placeCard({ left: 900, top: 200, right: 920, bottom: 220 }, card, viewport).left).toBe(1000 - 300 - CARD_MARGIN_PX);
    expect(placeCard({ left: 2, top: 200, right: 20, bottom: 220 }, card, viewport).left).toBe(CARD_MARGIN_PX);
    expect(placeCard({ left: 100, top: 200, right: 120, bottom: 220 }, { width: 1200, height: 100 }, viewport).left).toBe(
      CARD_MARGIN_PX,
    );
  });
});

describe('citationLink と copyReferenceItem', () => {
  afterEach(() => {
    document.body.innerHTML = '';
  });

  it('本文の中の #bib- へのリンクだけを引用のリンクとみなす', () => {
    document.body.innerHTML = `<article id="a">${ARTICLE}</article><a id="out" href="#bib-1">[1]</a>`;
    const article = document.getElementById('a') as HTMLElement;
    const get = (id: string) => document.getElementById(id);
    expect(citationLink(get('cite-1'), article)).toBe(get('cite-1'));
    expect(citationLink(get('fig-ref'), article)).toBeNull();
    expect(citationLink(get('out'), article)).toBeNull();
    expect(citationLink(article, article)).toBeNull();
  });

  it('項目を写すとき、id と data-testid を外し、ボタンを除き、文と番号を残す', () => {
    document.body.innerHTML = ARTICLE;
    const copy = copyReferenceItem(document.getElementById('bib-2') as Element, document);
    const box = document.createElement('div');
    box.append(copy);
    expect(squash(box.textContent)).toBe('[2]B. Example. Exponential weights x.');
    expect(box.querySelector('[id], [data-testid], button')).toBeNull();
    expect(box.querySelector('.reference-label')?.textContent).toBe('[2]');
    expect(box.querySelector('.math-inline')).not.toBeNull();
  });

  it('項目を写すとき、一覧の番号のリンクを文字に戻す', () => {
    document.body.innerHTML = `<article id="a">${ARTICLE}</article>`;
    linkReferenceLabels(document.getElementById('a') as Element, 'viewer');
    const box = document.createElement('div');
    box.append(copyReferenceItem(document.getElementById('bib-2') as Element, document));
    expect(box.querySelector('a')).toBeNull();
    expect(box.querySelector('.reference-label')?.textContent).toBe('[2]');
  });
});

const AUTHOR_YEAR = `
<p>As in <a href="#bib-kim" id="cite-kim">Kim et al. (2018)</a> and <a href="#bib-kim">Kim et al. 2018</a>.</p>
<ol class="references">
  <li id="bib-kim">Kim, B., Azevedo, V. Deep fluids. 2018.</li>
  <li id="bib-lee">Lee, C. Cited only from another item, see <a href="#bib-ng">Ng 2020</a>.</li>
  <li id="bib-ng">Ng, D. Not cited. 2020.</li>
</ol>`;

describe('referenceLabelText と linkReferenceLabels と citationText', () => {
  afterEach(() => {
    document.body.innerHTML = '';
  });

  it('番号のない項目の番号は、本文の引用の文字列から丸括弧を除いて空白をまとめ、角括弧で囲み、引用がなければ順番にする', () => {
    expect(referenceLabelText('Kim et al. (2018)', 3)).toBe('[Kim et al. 2018]');
    expect(referenceLabelText(' Kim  and\nThuerey, 2018 ', 1)).toBe('[Kim and Thuerey, 2018]');
    expect(referenceLabelText(null, 3)).toBe('[3]');
    expect(referenceLabelText(' () ', 2)).toBe('[2]');
  });

  it('番号のある項目では、番号を項目へのリンクにして番号の span の中に入れる', () => {
    document.body.innerHTML = `<article id="a">${ARTICLE}</article>`;
    linkReferenceLabels(document.getElementById('a') as Element, 'reader');
    const link = document.querySelector('#bib-1 > .reference-label > a') as HTMLAnchorElement;
    expect(link.getAttribute('href')).toBe('#bib-1');
    expect(link.textContent).toBe('[1]');
    expect(link.getAttribute('data-testid')).toBe('reader-reference-label-link');
    expect(document.querySelectorAll('#bib-2 .reference-label')).toHaveLength(1);
  });

  it('番号のない項目では、本文で最初にその項目を指す引用の文字列か順番を、番号の span に入れて先頭に置く', () => {
    document.body.innerHTML = `<article id="a">${AUTHOR_YEAR}</article>`;
    linkReferenceLabels(document.getElementById('a') as Element, 'viewer');
    const label = (id: string) => document.querySelector(`#${id} > .reference-label:first-child > a`);
    expect(label('bib-kim')?.textContent).toBe('[Kim et al. 2018]');
    expect(label('bib-kim')?.getAttribute('href')).toBe('#bib-kim');
    // ほかの項目の中の引用は、本文の引用に数えない。
    expect(label('bib-ng')?.textContent).toBe('[3]');
    expect(label('bib-lee')?.textContent).toBe('[2]');
    expect(squash(document.getElementById('bib-kim')?.textContent ?? null)).toBe('[Kim et al. 2018] Kim, B., Azevedo, V. Deep fluids. 2018.');
    // 置いた番号は、検索語と「引用をコピー」の文から除く。
    const kim = document.getElementById('bib-kim') as Element;
    expect(scholarQuery(kim)).toBe('Kim, B., Azevedo, V. Deep fluids. 2018.');
    expect(citationText(kim)).toBe('Kim, B., Azevedo, V. Deep fluids. 2018.');
  });

  it('返した関数を呼ぶと、リンクを外して元の番号に戻し、置いた番号を除く', () => {
    document.body.innerHTML = `<article id="a">${ARTICLE}${AUTHOR_YEAR}</article>`;
    const article = document.getElementById('a') as Element;
    const before = article.innerHTML;
    linkReferenceLabels(article, 'viewer')();
    expect(article.innerHTML).toBe(before);
  });

  it('書く文は、番号とボタンを除き、KaTeX の annotation の TeX を $ で囲み、TeX のない数式は除く', () => {
    const li = document.createElement('li');
    li.innerHTML = `<span class="reference-label">[4]</span> C. Example.  Bounds on
<span data-math="0"><span class="katex"><math><semantics><mi>n</mi><annotation encoding="application/x-tex"> O(n^2) </annotation></semantics></math><span aria-hidden="true">n2</span></span></span>-time
sorting <span data-math="1"><img alt="数式"></span>. 2019.<button>TeX をコピー</button>`;
    expect(citationText(li)).toBe('C. Example. Bounds on $O(n^2)$-time sorting . 2019.');
  });
});

describe('scholarQuery と scholarSearchUrl', () => {
  afterEach(() => {
    document.body.innerHTML = '';
  });

  it('検索語は、番号と数式とボタンを除き、空白の続きを 1 つにした項目の文にする', () => {
    document.body.innerHTML = ARTICLE;
    expect(scholarQuery(document.getElementById('bib-1') as Element)).toBe(
      'A. Example. Averaging readings over a fixed window. 2020.',
    );
    expect(scholarQuery(document.getElementById('bib-2') as Element)).toBe('B. Example. Exponential weights .');
  });

  it('検索語は 256 文字（サロゲートペアは 1 文字）までに切り詰め、切った後ろの空白を除く', () => {
    const li = document.createElement('li');
    li.textContent = `${'𝛼'.repeat(SCHOLAR_QUERY_MAX - 1)} tail`;
    const query = scholarQuery(li);
    expect(Array.from(query)).toHaveLength(SCHOLAR_QUERY_MAX - 1);
    expect(query.endsWith('𝛼')).toBe(true);
  });

  it('番号と数式のほかに文がない項目では、検索語を空にする', () => {
    const li = document.createElement('li');
    li.innerHTML = '<span class="reference-label">[3]</span> <span data-math="1">x</span>';
    expect(scholarQuery(li)).toBe('');
  });

  it('検索の URL は Google Scholar のオリジンとパスに固定し、項目の文は q の値の中だけに入れる', () => {
    const query = 'A & B #frag ?x=1 https://evil.example/ 日本語';
    const url = new URL(scholarSearchUrl(query));
    expect(url.origin).toBe('https://scholar.google.com');
    expect(url.pathname).toBe('/scholar');
    expect(url.hash).toBe('');
    expect([...url.searchParams.keys()]).toEqual(['q']);
    expect(url.searchParams.get('q')).toBe(query);
  });
});

describe('setupReferenceCards', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    dispose?.();
    dispose = null;
    document.body.innerHTML = '';
    vi.useRealTimers();
  });

  it('マウスを載せて 200 ms で、ラベル、項目の文、項目へ移るリンクのカードを開き、リンクからカードを指す', () => {
    const { card, link } = setup();
    pointer(link('cite-1'), 'pointerover', 'mouse');
    vi.advanceTimersByTime(OPEN_DELAY_MS - 1);
    expect(card.hidden).toBe(true);
    vi.advanceTimersByTime(1);
    expect(card.hidden).toBe(false);

    expect(card.querySelector('.reference-card-label')?.textContent).toBe(REFERENCE_CARD_LABEL);
    expect(squash(card.querySelector('.reference-card-text')?.textContent ?? null)).toBe(
      '[1]A. Example. Averaging readings over a fixed window. 2020.',
    );
    const jump = card.querySelector<HTMLAnchorElement>('.reference-card-jump');
    expect(jump?.getAttribute('href')).toBe('#bib-1');
    expect(squash(jump?.textContent ?? null)).toBe(`↳ ${REFERENCE_CARD_JUMP}`);
    expect(card.querySelector('.reference-card-icon svg')).not.toBeNull();
    const search = card.querySelector<HTMLAnchorElement>('.reference-card-search');
    expect(search?.textContent).toBe(SCHOLAR_SEARCH_LABEL);
    expect(search?.hidden).toBe(false);
    expect(search?.href).toBe(scholarSearchUrl('A. Example. Averaging readings over a fixed window. 2020.'));
    expect(search?.target).toBe('_blank');
    expect(search?.rel).toBe('noopener noreferrer');
    expect(link('cite-1').getAttribute('aria-describedby')).toBe(card.id);
    expect(card.id).toBe('viewer-reference-card');
    const copy = card.querySelector<HTMLButtonElement>('.reference-card-copy');
    expect(copy?.textContent).toBe(COPY_CITATION_LABEL);
    expect(copy?.type).toBe('button');
    expect(copy?.hidden).toBe(false);
  });

  it('開く前にリンクから離れたら開かない', () => {
    const { card, link } = setup();
    pointer(link('cite-1'), 'pointerover', 'mouse');
    pointer(link('cite-1'), 'pointerout', 'mouse', document.getElementById('outside'));
    vi.advanceTimersByTime(OPEN_DELAY_MS * 2);
    expect(card.hidden).toBe(true);
  });

  it('リンクから離れて 300 ms で閉じるが、その間にカードに入れば閉じず、カードから出ると閉じる', () => {
    const { card, link } = setup();
    const cite = link('cite-1');
    pointer(cite, 'pointerover', 'mouse');
    vi.advanceTimersByTime(OPEN_DELAY_MS);

    pointer(cite, 'pointerout', 'mouse', document.getElementById('outside'));
    vi.advanceTimersByTime(CLOSE_DELAY_MS - 1);
    expect(card.hidden).toBe(false);
    pointer(card, 'pointerenter', 'mouse');
    vi.advanceTimersByTime(CLOSE_DELAY_MS * 2);
    expect(card.hidden).toBe(false);

    pointer(card, 'pointerleave', 'mouse', document.getElementById('outside'));
    vi.advanceTimersByTime(CLOSE_DELAY_MS);
    expect(card.hidden).toBe(true);
    expect(cite.hasAttribute('aria-describedby')).toBe(false);
  });

  it('別の引用に載せ直すと、その項目のカードに替わり、前のリンクからはカードを指さない', () => {
    const { card, link } = setup();
    pointer(link('cite-1'), 'pointerover', 'mouse');
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    pointer(link('cite-1'), 'pointerout', 'mouse', link('cite-2'));
    pointer(link('cite-2'), 'pointerover', 'mouse');
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    expect(card.hidden).toBe(false);
    expect(card.querySelector('.reference-card-jump')?.getAttribute('href')).toBe('#bib-2');
    expect(link('cite-1').hasAttribute('aria-describedby')).toBe(false);
    expect(link('cite-2').getAttribute('aria-describedby')).toBe(card.id);
  });

  it('開いた引用から離れて、閉じる前に別の引用に載せると、前の閉じる時間に邪魔されずにその項目のカードを開く', () => {
    const { card, link } = setup();
    const outside = document.getElementById('outside');
    pointer(link('cite-1'), 'pointerover', 'mouse');
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    pointer(link('cite-1'), 'pointerout', 'mouse', outside);
    vi.advanceTimersByTime(CLOSE_DELAY_MS / 2);
    pointer(link('cite-2'), 'pointerover', 'mouse');
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    expect(card.hidden).toBe(false);
    expect(card.querySelector('.reference-card-jump')?.getAttribute('href')).toBe('#bib-2');
  });

  it('開く前に別の引用から離れたら、開いていたカードも閉じる', () => {
    const { card, link } = setup();
    const outside = document.getElementById('outside');
    pointer(link('cite-1'), 'pointerover', 'mouse');
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    pointer(link('cite-1'), 'pointerout', 'mouse', link('cite-2'));
    pointer(link('cite-2'), 'pointerover', 'mouse');
    pointer(link('cite-2'), 'pointerout', 'mouse', outside);
    vi.advanceTimersByTime(CLOSE_DELAY_MS);
    expect(card.hidden).toBe(true);
  });

  it('引用から「項目へ移動」にフォーカスを移しても開いたままで、カードの外へ移すと閉じる', () => {
    const { card, link } = setup();
    link('cite-1').focus();
    const jump = card.querySelector<HTMLAnchorElement>('.reference-card-jump');
    jump?.focus();
    expect(card.hidden).toBe(false);
    link('fig-ref').focus();
    expect(card.hidden).toBe(true);
    expect(link('cite-1').hasAttribute('aria-describedby')).toBe(false);
  });

  it('キーボードでフォーカスして開いたカードは、マウスがリンクやカードから離れても、フォーカスが残る間は閉じない', () => {
    const { card, link } = setup();
    const outside = document.getElementById('outside');
    link('cite-1').focus();
    pointer(link('cite-1'), 'pointerover', 'mouse');
    pointer(link('cite-1'), 'pointerout', 'mouse', outside);
    vi.advanceTimersByTime(CLOSE_DELAY_MS * 2);
    expect(card.hidden).toBe(false);
    pointer(card, 'pointerenter', 'mouse');
    pointer(card, 'pointerleave', 'mouse', outside);
    vi.advanceTimersByTime(CLOSE_DELAY_MS * 2);
    expect(card.hidden).toBe(false);
  });

  it('フォーカスで開いた後、マウスで別の引用のカードに替えたら、そのカードはマウスが離れると閉じる', () => {
    const { card, link } = setup();
    link('cite-1').focus();
    pointer(link('cite-2'), 'pointerover', 'mouse');
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    expect(card.querySelector('.reference-card-jump')?.getAttribute('href')).toBe('#bib-2');
    pointer(link('cite-2'), 'pointerout', 'mouse', document.getElementById('outside'));
    vi.advanceTimersByTime(CLOSE_DELAY_MS);
    expect(card.hidden).toBe(true);
  });

  it('マウスで開いたカードの「項目へ移動」にキーボードでフォーカスすると、マウスが離れても閉じない', () => {
    const { card, link } = setup();
    const outside = document.getElementById('outside');
    pointer(link('cite-1'), 'pointerover', 'mouse');
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    pointer(link('cite-1'), 'pointerout', 'mouse', outside);
    card.querySelector<HTMLAnchorElement>('.reference-card-jump')?.focus();
    vi.advanceTimersByTime(CLOSE_DELAY_MS * 2);
    expect(card.hidden).toBe(false);
    link('fig-ref').focus();
    expect(card.hidden).toBe(true);
  });

  it('マウスで押してフォーカスが残ったリンクでは、載せて開いたカードを、離れたら閉じる', () => {
    const { card, link } = setup();
    const cite = link('cite-1');
    pointer(cite, 'pointerdown', 'mouse');
    cite.focus();
    pointer(cite, 'pointerup', 'mouse');
    cite.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
    expect(card.hidden).toBe(true);

    pointer(cite, 'pointerover', 'mouse');
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    expect(card.hidden).toBe(false);
    pointer(cite, 'pointerout', 'mouse', document.getElementById('outside'));
    vi.advanceTimersByTime(CLOSE_DELAY_MS);
    expect(card.hidden).toBe(true);
  });

  it('開いている間に画面の幅が変わると、カードを画面の内に置き直す', () => {
    const { card, link } = setup();
    const root = document.documentElement;
    const cite = link('cite-1');
    cite.getBoundingClientRect = () => new DOMRect(500, 100, 20, 20);
    Object.defineProperty(root, 'clientWidth', { value: 1000, configurable: true });
    cite.focus();
    expect(card.style.left).toBe('500px');
    Object.defineProperty(root, 'clientWidth', { value: 300, configurable: true });
    window.dispatchEvent(new Event('resize'));
    expect(card.style.left).toBe(`${String(300 - CARD_MARGIN_PX)}px`);
    delete (root as { clientWidth?: number }).clientWidth;
  });

  it('マウスでリンクを押すと、項目へ移る既定の動作を止めずにカードを閉じる', () => {
    const { card, link } = setup();
    pointer(link('cite-1'), 'pointerover', 'mouse');
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    expect(tap(link('cite-1'), 'mouse')).toBe(false);
    expect(card.hidden).toBe(true);
  });

  it('キーボードでフォーカスするとすぐ開き、フォーカスがリンクの外に出ると閉じる', () => {
    const { card, link } = setup();
    link('cite-1').focus();
    expect(card.hidden).toBe(false);
    link('cite-2').focus();
    expect(card.querySelector('.reference-card-jump')?.getAttribute('href')).toBe('#bib-2');
    link('fig-ref').focus();
    expect(card.hidden).toBe(true);
  });

  it('Enter での click（押す操作のない click）は、項目へ移る既定の動作を止めずに閉じる', () => {
    const { card, link } = setup();
    link('cite-1').focus();
    const click = new MouseEvent('click', { bubbles: true, cancelable: true });
    link('cite-1').dispatchEvent(click);
    expect(click.defaultPrevented).toBe(false);
    expect(card.hidden).toBe(true);
  });

  it('開いたカードには、引用から Tab で入り、最後のリンクから Tab で引用の次へ出て、最初のリンクから Shift+Tab で引用に戻る', () => {
    const { card, link } = setup();
    const jump = card.querySelector('.reference-card-jump') as HTMLAnchorElement;
    const search = card.querySelector('.reference-card-search') as HTMLAnchorElement;
    const tab = (el: Element, shiftKey = false): boolean => {
      const e = new KeyboardEvent('keydown', { key: 'Tab', shiftKey, bubbles: true, cancelable: true });
      el.dispatchEvent(e);
      return e.defaultPrevented;
    };
    link('cite-1').focus();
    expect(tab(link('cite-1'))).toBe(true);
    expect(document.activeElement).toBe(jump);
    expect(card.hidden).toBe(false);

    expect(tab(jump, true)).toBe(true);
    expect(document.activeElement).toBe(link('cite-1'));

    // 「項目へ移動」から「Google Scholar で検索」、「引用をコピー」へは、カードの中の並びのとおりブラウザが移す。
    search.focus();
    expect(card.hidden).toBe(false);
    expect(tab(search)).toBe(false);
    const copy = card.querySelector('.reference-card-copy') as HTMLButtonElement;
    copy.focus();
    expect(tab(copy)).toBe(true);
    expect(document.activeElement).toBe(link('cite-2'));
    expect(card.querySelector('.reference-card-jump')?.getAttribute('href')).toBe('#bib-2');
  });

  it('Shift+Tab で引用から離れるときと、カードを開いていないときは、Tab の既定の動作を止めない', () => {
    const { card, link } = setup();
    const tab = (el: Element, shiftKey = false): boolean => {
      const e = new KeyboardEvent('keydown', { key: 'Tab', shiftKey, bubbles: true, cancelable: true });
      el.dispatchEvent(e);
      return e.defaultPrevented;
    };
    expect(tab(link('fig-ref'))).toBe(false);
    link('cite-1').focus();
    expect(tab(link('cite-1'), true)).toBe(false);
    expect(card.hidden).toBe(false);
  });

  it('Esc キーで閉じ、カードの中にフォーカスがあればリンクに戻す', () => {
    const { card, link } = setup();
    link('cite-1').focus();
    card.querySelector<HTMLAnchorElement>('.reference-card-jump')?.focus();
    expect(card.hidden).toBe(false);
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    expect(card.hidden).toBe(true);
    expect(document.activeElement).toBe(link('cite-1'));
  });

  it('タッチで押すと、移らずにカードを開き、もう一度押すと移り、カードの外を押すと閉じる', () => {
    const { card, link } = setup();
    expect(tap(link('cite-1'), 'touch')).toBe(true);
    expect(card.hidden).toBe(false);
    expect(tap(link('cite-1'), 'touch')).toBe(false);
    expect(card.hidden).toBe(true);

    expect(tap(link('cite-2'), 'touch')).toBe(true);
    expect(card.hidden).toBe(false);
    pointer(document.getElementById('outside') as Element, 'pointerdown', 'touch');
    expect(card.hidden).toBe(true);
  });

  it('タッチの操作では、載せたことにならず開かない（pointerover の後に開く処理を待たない）', () => {
    const { card, link } = setup();
    pointer(link('cite-1'), 'pointerover', 'touch');
    vi.advanceTimersByTime(OPEN_DELAY_MS * 2);
    expect(card.hidden).toBe(true);
  });

  it('カードの「項目へ移動」を押すと、既定の動作（項目へ移る）を止めずにカードを閉じる', () => {
    const { card, link } = setup();
    tap(link('cite-1'), 'touch');
    const jump = card.querySelector('.reference-card-jump') as HTMLAnchorElement;
    expect(tap(jump, 'touch')).toBe(false);
    expect(card.hidden).toBe(true);
  });

  it('「Google Scholar で検索」を押すとカードを閉じ、検索語が空の項目ではリンクを出さない', () => {
    document.body.innerHTML = `<article id="article"><a href="#bib-1" id="c1">[1]</a><a href="#bib-2" id="c2">[2]</a>
<ol><li id="bib-1"><span class="reference-label">[1]</span>Some title.</li>
<li id="bib-2"><span class="reference-label">[2]</span><span data-math="1">x</span></li></ol></article>`;
    dispose = setupReferenceCards(document.getElementById('article') as HTMLElement, { prefix: 'reader' });
    const card = document.querySelector('.reference-card') as HTMLElement;
    const search = card.querySelector('.reference-card-search') as HTMLAnchorElement;
    (document.getElementById('c1') as HTMLAnchorElement).focus();
    search.addEventListener('click', (e) => {
      e.preventDefault();
    });
    search.click();
    expect(card.hidden).toBe(true);
    (document.getElementById('c2') as HTMLAnchorElement).focus();
    expect(card.hidden).toBe(false);
    expect(search.hidden).toBe(true);
    expect(search.hasAttribute('href')).toBe(false);
  });

  it('指す項目が文書にないリンクでは、カードを出さず、タッチでも既定の動作を止めない', () => {
    const { card, link } = setup();
    pointer(link('cite-missing'), 'pointerover', 'mouse');
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    expect(card.hidden).toBe(true);
    link('cite-missing').focus();
    expect(card.hidden).toBe(true);
    expect(tap(link('cite-missing'), 'touch')).toBe(false);
  });

  it('図への参照のリンクではカードを出さない', () => {
    const { card, link } = setup();
    pointer(link('fig-ref'), 'pointerover', 'mouse');
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    link('fig-ref').focus();
    expect(card.hidden).toBe(true);
  });

  it('開いても、写した項目が元の項目と ID を重ねない', () => {
    const { link } = setup();
    link('cite-2').focus();
    expect(document.querySelectorAll('[id="bib-2"]')).toHaveLength(1);
    expect(document.querySelectorAll('[id="x"]')).toHaveLength(1);
    expect(document.querySelectorAll('[data-testid="viewer-reference"]')).toHaveLength(2);
    expect(document.querySelectorAll('[data-testid="viewer-math"]')).toHaveLength(1);
  });

  it('開いたときに onOpen に写す項目を渡し、開いている間に項目が変わったら写し直す', async () => {
    document.body.innerHTML = `<article id="article">${ARTICLE}</article>`;
    const article = document.getElementById('article') as HTMLElement;
    const opened: Element[] = [];
    dispose = setupReferenceCards(article, { prefix: 'viewer', onOpen: (item) => opened.push(item) });
    const card = document.querySelector('.reference-card') as HTMLElement;
    const item = document.getElementById('bib-2') as HTMLElement;
    (document.getElementById('cite-2') as HTMLAnchorElement).focus();
    expect(opened).toEqual([item]);

    // 画像にする数式が描き上がったときのように、項目の中に画像が入る。
    const img = document.createElement('img');
    img.alt = '数式';
    item.querySelector('.math-inline')?.replaceChildren(img);
    await Promise.resolve();
    expect(card.querySelector('.reference-card-text img[alt="数式"]')).not.toBeNull();

    // 閉じた後の変化は写さない（次に開くときに写す）。
    document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    item.append('later');
    await Promise.resolve();
    expect(card.querySelector('.reference-card-text')?.textContent).toBe('');
  });

  it('「引用をコピー」は、番号を除いた項目の文を書き、カードを閉じずに 1.5 秒だけ結果を出す', async () => {
    const written: string[] = [];
    const { card, link } = setup((text) => {
      written.push(text);
      return Promise.resolve();
    });
    link('cite-1').focus();
    const copy = card.querySelector('.reference-card-copy') as HTMLButtonElement;
    copy.click();
    await Promise.resolve();
    await Promise.resolve();
    expect(written).toEqual(['A. Example. Averaging readings over a fixed window. 2020.']);
    expect(copy.textContent).toBe(COPIED_LABEL);
    expect(card.hidden).toBe(false);
    vi.advanceTimersByTime(COPY_FEEDBACK_MS);
    expect(copy.textContent).toBe(COPY_CITATION_LABEL);
  });

  it('「引用をコピー」で書けなければ、失敗を出し、次に開いたカードでは元の文言に戻す', async () => {
    const warn = vi.spyOn(console, 'warn').mockImplementation(() => undefined);
    const { card, link } = setup(() => Promise.reject(new Error('denied')));
    link('cite-1').focus();
    const copy = card.querySelector('.reference-card-copy') as HTMLButtonElement;
    copy.click();
    await Promise.resolve();
    await Promise.resolve();
    expect(copy.textContent).toBe(COPY_FAILED_LABEL);
    expect(warn).toHaveBeenCalledTimes(1);
    expect(String(warn.mock.calls[0]?.[0])).not.toContain('Averaging');
    link('cite-2').focus();
    expect(copy.textContent).toBe(COPY_CITATION_LABEL);
    warn.mockRestore();
  });

  it('書く文が空になる項目では「引用をコピー」を出さない', () => {
    document.body.innerHTML = `<article id="article"><a href="#bib-1" id="c1">[1]</a>
<ol><li id="bib-1"><span class="reference-label">[1]</span><span data-math="1">x</span></li></ol></article>`;
    dispose = setupReferenceCards(document.getElementById('article') as HTMLElement, { prefix: 'reader' });
    (document.getElementById('c1') as HTMLAnchorElement).focus();
    const card = document.querySelector('.reference-card') as HTMLElement;
    expect(card.hidden).toBe(false);
    expect((card.querySelector('.reference-card-copy') as HTMLButtonElement).hidden).toBe(true);
  });

  it('一覧の項目の番号のリンクにマウスを載せて 200 ms で、「項目へ移動」のないその項目のカードを開き、離れると閉じる', () => {
    const { card } = setup();
    const label = document.querySelector('#bib-1 .reference-label-link') as HTMLAnchorElement;
    pointer(label, 'pointerover', 'mouse');
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    expect(card.hidden).toBe(false);
    expect(squash(card.querySelector('.reference-card-text')?.textContent ?? null)).toBe(
      '[1]A. Example. Averaging readings over a fixed window. 2020.',
    );
    const jump = card.querySelector('.reference-card-jump') as HTMLAnchorElement;
    expect(jump.hidden).toBe(true);
    expect(jump.hasAttribute('href')).toBe(false);
    expect((card.querySelector('.reference-card-search') as HTMLAnchorElement).hidden).toBe(false);
    expect(label.getAttribute('aria-describedby')).toBe(card.id);

    pointer(label, 'pointerout', 'mouse', document.getElementById('outside'));
    vi.advanceTimersByTime(CLOSE_DELAY_MS);
    expect(card.hidden).toBe(true);
  });

  it('一覧の項目は、番号の外を押しても、載せても、カードを開かず、フォーカスできるようにもしない', () => {
    const { card } = setup();
    const item = document.getElementById('bib-2') as HTMLLIElement;
    expect(item.hasAttribute('tabindex')).toBe(false);
    expect(tap(item, 'mouse')).toBe(false);
    expect(card.hidden).toBe(true);
    expect(tap(item, 'touch')).toBe(false);
    expect(card.hidden).toBe(true);
    pointer(item, 'pointerover', 'mouse');
    vi.advanceTimersByTime(OPEN_DELAY_MS * 2);
    expect(card.hidden).toBe(true);
  });

  it('番号のリンクをマウスで押すと、項目へ移る既定の動作を止めずにカードを閉じ、タッチで押すと移らずに開く', () => {
    const { card } = setup();
    const label = document.querySelector('#bib-2 .reference-label-link') as HTMLAnchorElement;
    pointer(label, 'pointerover', 'mouse');
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    expect(tap(label, 'mouse')).toBe(false);
    expect(card.hidden).toBe(true);

    expect(tap(label, 'touch')).toBe(true);
    expect(card.hidden).toBe(false);
    expect((card.querySelector('.reference-card-jump') as HTMLAnchorElement).hidden).toBe(true);
  });

  it('キーボードで番号のリンクにフォーカスするとすぐ開き、Tab でカードの「本文の引用へ移動」に入り、フォーカスが出ると閉じる', () => {
    const { card, link } = setup();
    const label = document.querySelector('#bib-1 .reference-label-link') as HTMLAnchorElement;
    label.focus();
    expect(card.hidden).toBe(false);
    const tab = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true });
    label.dispatchEvent(tab);
    expect(tab.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(card.querySelector('.reference-card-backlink'));
    link('cite-1').focus();
    // 本文の引用にフォーカスが移ると、その引用のカードに替わる（項目へ移動を出す）。
    expect(card.hidden).toBe(false);
    expect((card.querySelector('.reference-card-jump') as HTMLAnchorElement).hidden).toBe(false);
    (document.getElementById('outside') as HTMLElement).tabIndex = 0;
    (document.getElementById('outside') as HTMLElement).focus();
    expect(card.hidden).toBe(true);
  });

  it('本文の引用から開いたカードの項目の文には、番号のリンクを写さない', () => {
    const { card, link } = setup();
    link('cite-1').focus();
    expect(card.querySelector('.reference-card-text a')).toBeNull();
    expect(card.querySelector('.reference-card-text .reference-label')?.textContent).toBe('[1]');
  });

  it('返した関数を呼ぶと、一覧の番号のリンクを外す', () => {
    setup();
    dispose?.();
    dispose = null;
    expect(document.querySelector('.reference-label-link')).toBeNull();
    expect(document.querySelector('#bib-1 .reference-label')?.textContent).toBe('[1]');
  });

  it('返した関数を呼ぶと、カードを消し、以後は開かない', () => {
    const { link } = setup();
    dispose?.();
    dispose = null;
    expect(document.querySelector('.reference-card')).toBeNull();
    link('cite-1').focus();
    expect(document.querySelector('.reference-card')).toBeNull();
  });

  it('本文の右肩の記号のリンクにマウスを載せると、脚注の札と脚注の文と「脚注へ移動」だけのカードを開き、参考文献のカードに戻すと元の札と操作に戻す', () => {
    document.body.innerHTML = `<article id="article">${ARTICLE}${NOTES}</article>`;
    const article = document.getElementById('article') as HTMLElement;
    dispose = setupReferenceCards(article, { prefix: 'viewer' });
    const card = document.querySelector('[data-testid="viewer-reference-card"]') as HTMLElement;
    pointer(document.getElementById('note-ref') as Element, 'pointerover', 'mouse');
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    expect(card.hidden).toBe(false);
    expect(card.querySelector('.reference-card-label')?.textContent).toBe(FOOTNOTE_CARD_LABEL);
    expect(squash(card.querySelector('.reference-card-text')?.textContent ?? null)).toBe('1A note at the foot.');
    expect(card.querySelector('.reference-card-text [id]')).toBeNull();
    const jump = card.querySelector<HTMLAnchorElement>('.reference-card-jump');
    expect(jump?.getAttribute('href')).toBe('#fn-3');
    expect(squash(jump?.textContent ?? null)).toBe(`↳ ${FOOTNOTE_CARD_JUMP}`);
    expect(card.querySelector<HTMLElement>('.reference-card-search')?.hidden).toBe(true);
    expect(card.querySelector<HTMLElement>('.reference-card-copy')?.hidden).toBe(true);

    pointer(document.getElementById('cite-1') as Element, 'pointerover', 'mouse');
    vi.advanceTimersByTime(OPEN_DELAY_MS);
    expect(card.querySelector('.reference-card-label')?.textContent).toBe(REFERENCE_CARD_LABEL);
    expect(squash(card.querySelector('.reference-card-jump')?.textContent ?? null)).toBe(`↳ ${REFERENCE_CARD_JUMP}`);
    expect(card.querySelector<HTMLElement>('.reference-card-search')?.hidden).toBe(false);
    expect(card.querySelector<HTMLElement>('.reference-card-copy')?.hidden).toBe(false);
  });

  it('右肩の記号のリンクでも、フォーカスで開き、タッチでは移らずに開く', () => {
    document.body.innerHTML = `<article id="article">${NOTES}</article>`;
    const article = document.getElementById('article') as HTMLElement;
    dispose = setupReferenceCards(article, { prefix: 'viewer' });
    const card = document.querySelector('[data-testid="viewer-reference-card"]') as HTMLElement;
    const ref = document.getElementById('note-ref') as HTMLAnchorElement;
    ref.focus();
    expect(card.hidden).toBe(false);
    ref.blur();
    expect(card.hidden).toBe(true);
    expect(tap(ref, 'touch')).toBe(true);
    expect(card.hidden).toBe(false);
  });
});

const NOTES = `
<p>A word<sup class="footnote-ref"><a href="#fn-3" id="note-ref">1</a></sup> and a title mark <a href="#fn-1" id="title-ref">∗</a>.</p>
<div class="footnotes"><p class="footnote" id="fn-3" data-testid="viewer-footnote"><sup class="footnote-mark">1</sup>A note at the foot.</p></div>
<div class="title-notes"><p class="footnote" id="fn-1"><sup class="footnote-mark">∗</sup>Equal.</p></div>
<p id="fn-9">Not a footnote.</p>`;

describe('citationLink と referenceItem の脚注', () => {
  afterEach(() => {
    document.body.innerHTML = '';
  });

  it('本文の中の #fn- へのリンクを右肩の記号のリンクとみなし、指す要素が脚注のときだけ項目にする', () => {
    document.body.innerHTML = `<article id="a">${NOTES}<a id="bad" href="#fn-9">9</a></article>`;
    const article = document.getElementById('a') as HTMLElement;
    const ref = document.getElementById('note-ref') as HTMLAnchorElement;
    expect(citationLink(ref, article)).toBe(ref);
    expect(referenceItem(ref, article)).toBe(document.getElementById('fn-3'));
    expect(referenceItem(document.getElementById('bad') as HTMLAnchorElement, article)).toBeNull();
  });
});

describe('本文の引用へ移動', () => {
  // bib-1 は本文で 3 回（節の見出しのない位置で 1 回、2 つの節で 1 回ずつ）、bib-2 は 1 回引き、bib-3 は引かない。
  const CITED = `
<section class="abstract"><p>Prior notes <a href="#bib-1">[1]</a>.</p></section>
<section id="sec-1"><h2 data-testid="viewer-heading"><span class="heading-number">1</span>Introduction</h2>
<p>Windows <a href="#bib-1">[1]</a> and weights <a href="#bib-2">[2]</a>.</p></section>
<section id="sec-2"><h2 data-testid="viewer-heading"><span class="heading-number">2</span>Method</h2>
<p>Again <a href="#bib-1">[1]</a>.</p></section>
<ol class="references">
  <li id="bib-1"><span class="reference-label">[1]</span>A. Example. Fixed windows. 2020.</li>
  <li id="bib-2"><span class="reference-label">[2]</span>B. Example. Weights. 2021.</li>
  <li id="bib-3"><span class="reference-label">[3]</span>C. Example. Never cited. 2022.</li>
</ol>`;

  function setupCited() {
    document.body.innerHTML = `<article id="article">${CITED}</article><p id="outside">outside</p>`;
    const article = document.getElementById('article') as HTMLElement;
    dispose = setupReferenceCards(article, { prefix: 'viewer' });
    const card = document.querySelector('[data-testid="viewer-reference-card"]') as HTMLElement;
    const label = (n: number) => document.querySelector(`#bib-${String(n)} .reference-label-link`) as HTMLAnchorElement;
    const citations = Array.from(article.querySelectorAll<HTMLAnchorElement>('p a[href^="#bib-"]'));
    const backlinks = () => Array.from(card.querySelectorAll<HTMLAnchorElement>('.reference-card-backlink'));
    const box = card.querySelector('.reference-card-backlinks') as HTMLElement;
    return { card, label, citations, backlinks, box };
  }

  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    dispose?.();
    dispose = null;
    document.body.innerHTML = '';
    vi.useRealTimers();
  });

  it('本文の引用を、一覧の項目の中のリンクを除いて、項目ごとに文書の並びの順で集める', () => {
    document.body.innerHTML = `<article id="a">${CITED}</article>`;
    const citations = collectCitations(document.getElementById('a') as HTMLElement);
    expect(citations.get('#bib-1')?.map((a) => a.closest('section')?.id ?? '')).toEqual(['', 'sec-1', 'sec-2']);
    expect(citations.get('#bib-2')).toHaveLength(1);
    expect(citations.has('#bib-3')).toBe(false);
  });

  it('本文の引用に、接頭辞と文書の並びの順の番号の ID を付け、もとからある ID は変えず、返した関数で付けた ID だけを外す', () => {
    document.body.innerHTML = `<article id="article">${CITED.replace('<a href="#bib-2">', '<a href="#bib-2" id="bib-own">')}</article>`;
    dispose = setupReferenceCards(document.getElementById('article') as HTMLElement, { prefix: 'reader' });
    const ids = () => Array.from(document.querySelectorAll('p a[href^="#bib-"]')).map((a) => a.id);
    expect(ids()).toEqual(['reader-cite-1', 'reader-cite-2', 'bib-own', 'reader-cite-4']);
    dispose();
    dispose = null;
    expect(ids()).toEqual(['', '', 'bib-own', '']);
  });

  it('引用が 2 つ以上の項目の番号から開くと、文言の後ろに引用ごとの番号のリンクを並べ、節の見出しを読み上げの名前に入れる', () => {
    const { card, label, citations, backlinks, box } = setupCited();
    label(1).focus();
    expect(card.hidden).toBe(false);
    expect(box.hidden).toBe(false);
    expect(box.getAttribute('role')).toBe('group');
    const title = document.getElementById(box.getAttribute('aria-labelledby') ?? '');
    expect(squash(title?.textContent ?? null)).toBe(`↳ ${CITATION_BACKLINK_LABEL}`);
    expect(title?.querySelector('[aria-hidden="true"]')?.textContent).toBe('↳ ');
    const links = backlinks();
    expect(links.map((a) => a.textContent)).toEqual(['1', '2', '3']);
    expect(links.map((a) => a.getAttribute('href'))).toEqual([citations[0], citations[1], citations[3]].map((a) => `#${a?.id ?? ''}`));
    expect(links.map((a) => a.getAttribute('aria-label'))).toEqual(['引用 1', '引用 2（1 Introduction）', '引用 3（2 Method）']);
    // 項目にいるので「項目へ移動」は出さない。
    expect((card.querySelector('.reference-card-jump') as HTMLAnchorElement).hidden).toBe(true);
  });

  it('番号のリンクの読み上げの名前は、見える番号を含み、節の見出しがなければ番号だけにする', () => {
    expect(citationBacklinkName(2, '3 Method')).toBe('引用 2（3 Method）');
    expect(citationBacklinkName(1, '')).toBe('引用 1');
  });

  it('引用が 1 つの項目では「↳ 本文の引用へ移動」を 1 つのリンクにし、引用のない項目と本文の引用から開いたカードでは出さない', () => {
    const { card, label, citations, backlinks, box } = setupCited();
    label(2).focus();
    expect(backlinks()).toHaveLength(1);
    expect(squash(backlinks()[0]?.textContent ?? null)).toBe(`↳ ${CITATION_BACKLINK_LABEL}`);
    expect(backlinks()[0]?.getAttribute('href')).toBe(`#${citations[2]?.id ?? ''}`);
    expect(box.hasAttribute('role')).toBe(false);

    label(3).focus();
    expect(card.hidden).toBe(false);
    expect(box.hidden).toBe(true);
    expect(backlinks()).toHaveLength(0);

    citations[0]?.focus();
    expect(card.hidden).toBe(false);
    expect(box.hidden).toBe(true);
    expect(backlinks()).toHaveLength(0);
    expect((card.querySelector('.reference-card-jump') as HTMLAnchorElement).hidden).toBe(false);
  });

  it('Tab で番号のリンクからカードに入ると、最初の引用のリンクに移り、カードの中は引用ごとのリンク、「Google Scholar で検索」の順に並ぶ', () => {
    const { card, label, backlinks } = setupCited();
    label(1).focus();
    const tab = new KeyboardEvent('keydown', { key: 'Tab', bubbles: true, cancelable: true });
    label(1).dispatchEvent(tab);
    expect(tab.defaultPrevented).toBe(true);
    expect(document.activeElement).toBe(backlinks()[0]);
    // カードの中は、ブラウザの既定の Tab で文書の並びのとおりに移る。
    const order = Array.from(card.querySelectorAll<HTMLElement>('a[href], button')).filter((el) => !el.hidden);
    expect(order.map((el) => el.className)).toEqual([
      'reference-card-backlink',
      'reference-card-backlink',
      'reference-card-backlink',
      'reference-card-search',
      'reference-card-copy',
    ]);
  });

  it('押すと、既定の動作（引用へ移る）を止めずにカードを閉じ、引用にフォーカスを移してもカードを開かず、1.5 秒だけ引用を強調する', () => {
    const { card, label, citations, backlinks } = setupCited();
    label(1).focus();
    const target = citations[1] as HTMLAnchorElement;
    const click = new MouseEvent('click', { bubbles: true, cancelable: true });
    backlinks()[1]?.dispatchEvent(click);
    expect(click.defaultPrevented).toBe(false);
    expect(card.hidden).toBe(true);
    expect(document.activeElement).toBe(target);
    expect(target.classList.contains('citation-highlight')).toBe(true);
    vi.advanceTimersByTime(CITATION_HIGHLIGHT_MS - 1);
    expect(target.classList.contains('citation-highlight')).toBe(true);
    vi.advanceTimersByTime(1);
    expect(target.classList.contains('citation-highlight')).toBe(false);
  });

  it('別の引用へ移ると前の引用の強調を外し、返した関数を呼ぶと強調も外す', () => {
    const { label, citations, backlinks } = setupCited();
    label(1).focus();
    backlinks()[0]?.click();
    label(1).focus();
    backlinks()[2]?.click();
    expect(citations[0]?.classList.contains('citation-highlight')).toBe(false);
    expect(citations[3]?.classList.contains('citation-highlight')).toBe(true);
    dispose?.();
    dispose = null;
    expect(citations[3]?.classList.contains('citation-highlight')).toBe(false);
  });
});
