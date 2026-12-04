// viewer の src の検査（設計書 6 章「service worker から viewer へ」、14 章「安全性」、docs/dev/security.md）。

import { describe, expect, it } from 'vitest';
import { MAX_SRC_LENGTH } from '../src/shared/limits.ts';
import { parseSrc, redactUrl } from '../src/viewer/src.ts';

describe('parseSrc（セキュリティ）', () => {
  it('https、http、file の URL を通す', () => {
    expect(parseSrc('https://example.com/a.pdf')?.href).toBe('https://example.com/a.pdf');
    expect(parseSrc('http://example.com/a.pdf')?.href).toBe('http://example.com/a.pdf');
    expect(parseSrc('file:///tmp/a.pdf')?.href).toBe('file:///tmp/a.pdf');
  });

  it('javascript:、data:、chrome: の URL を拒む（大文字や前の空白を混ぜても）', () => {
    expect(parseSrc('javascript:alert(1)')).toBeNull();
    expect(parseSrc(' JavaScript:alert(1)')).toBeNull();
    expect(parseSrc('data:application/pdf;base64,JVBERi0=')).toBeNull();
    expect(parseSrc('chrome://settings')).toBeNull();
  });

  it('認証情報を埋め込んだ URL を拒む', () => {
    expect(parseSrc('https://user:pass@example.com/a.pdf')).toBeNull();
    expect(parseSrc('https://user@example.com/a.pdf')).toBeNull();
  });

  it('src がないか、空か、長さが上限を超えれば拒む', () => {
    expect(parseSrc(null)).toBeNull();
    expect(parseSrc('')).toBeNull();
    const base = 'https://example.com/';
    expect(parseSrc(base + 'a'.repeat(MAX_SRC_LENGTH - base.length))).not.toBeNull();
    expect(parseSrc(base + 'a'.repeat(MAX_SRC_LENGTH - base.length + 1))).toBeNull();
  });

  it('URL として解析できなければ拒む', () => {
    expect(parseSrc('example.com/a.pdf')).toBeNull();
  });
});

describe('redactUrl（セキュリティ）', () => {
  it('クエリ文字列とフラグメントを除く', () => {
    expect(redactUrl(new URL('https://example.com/a.pdf?token=secret#page=2'))).toBe(
      'https://example.com/a.pdf',
    );
  });
});
