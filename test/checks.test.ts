// How the 점검 panel shows the Rust core's reports, and the large-text results it borrows from 문구 점검.
import './setup';
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { largeTextItems, pageName, percent, ruleCounts, showValue, summaryText, summaryTone } from '../src/checks';
import type { CheckReport } from '../src/checks';
import type { DesignDoc } from '../src/doc';
import type { Finding, TextCheckResult } from '../src/TextCheckPanel';

const doc = { version: 2, pages: [{ id: 'p1', name: '홈' }], nodes: [] } as unknown as DesignDoc;

function report(summary: Partial<CheckReport['summary']>): CheckReport {
  return { kind: 'design', summary: { errors: 0, warnings: 0, info: 0, fixable: 0, byRule: {}, ...summary }, findings: [] };
}

test('summary and rule chips', () => {
  assert.equal(summaryText(report({})), '찾은 문제가 없어요');
  assert.equal(summaryText(report({ errors: 2, info: 1 })), '오류 2 · 참고 1');
  assert.equal(summaryTone(report({ errors: 2 })), 'bad');
  const handWritten = { ...report({}), coverage: { document: { color: { tokens: 0, total: 4, rate: 0 } }, pages: [] } } as unknown as CheckReport;
  assert.match(summaryText(handWritten), /토큰 후보/);
  assert.equal(summaryTone(handWritten), 'warn');
  assert.deepEqual(ruleCounts(report({ byRule: { contrast: 2, 'image-alt': 5, ending: 2 } })), [
    { rule: 'image-alt', count: 5 },
    { rule: 'contrast', count: 2 },
    { rule: 'ending', count: 2 },
  ]);
});

test('coverage, values, and page names', () => {
  assert.equal(percent({ tokens: 1, total: 3, rate: 0.333 }), '33%');
  assert.equal(percent({ tokens: 0, total: 0, rate: null }), '—');
  assert.equal(showValue(undefined), '(없음)');
  assert.equal(showValue(12), '12');
  assert.equal(showValue('x'.repeat(70)).length, 60);
  assert.equal(pageName(doc, 'p1'), '홈');
  assert.equal(pageName(doc, 'nope'), '');
});

test('large-text results come from the last full 문구 점검 of the same design', () => {
  const finding = (fontScale: number, id: string) =>
    ({
      key: id,
      id,
      context: null,
      rule: 'no-clip',
      severity: 'error',
      message: id,
      hint: '',
      stress: { fontScale, lengthScale: 1 },
      conditions: 1,
    }) as unknown as Finding;
  const full: TextCheckResult = { doc, findings: [finding(1, 'base'), finding(2, 'big')] };
  assert.equal(largeTextItems(null, doc), null);
  assert.equal(largeTextItems(full, { ...doc }), null, 'an edited design needs a new check');
  assert.deepEqual(largeTextItems(full, doc), [{ key: 'big', id: 'big', context: null, severity: 'error', message: 'big', scale: 2 }]);
});
