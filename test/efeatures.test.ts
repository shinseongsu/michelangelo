// E 묶음 in the editor: extended collections, viewport-width modes, the 글자 배율 mode in 문구 점검, Korean axe-core
// rule names, and the merge of a branch review into the hash that review marks use.
import './setup';
import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { DesignDoc } from '../src/doc';
import { addExtension, breakpointWidths, pickExtension, removeExtension, setOverride, viewportFromBreakpoints } from '../src/modes';
import { frameHash } from '../src/review';
import { addPage, emptyReport } from '../src/siteReport';
import { modeStress, stressDoc } from '../src/textCheck';
import { collectionsOf, tokenVariables, viewportVariables } from '../src/tokens';

const doc = {
  version: 2,
  tokenCollections: [
    { id: 'space', name: '간격', modes: ['base', 'md'], viewport: { base: 0, md: 768 } },
    { id: 'text-scale', name: '글자 배율', modes: ['default', 'large'], fontScale: { default: 1, large: 1.3 } },
  ],
  tokens: [
    { id: 'brand', name: 'Brand', kind: 'color', value: '#3355ff', dark: '#99aaff' },
    { id: 'gutter', name: 'Gutter', kind: 'number', collection: 'space', value: 16, values: { md: 32 } },
    { id: 'body', name: 'Body', kind: 'number', collection: 'text-scale', value: 16, values: { large: 20 } },
    { id: 'leading', name: 'Leading', kind: 'number', unit: '', value: 1.5 },
  ],
  nodes: [
    {
      id: 'home',
      type: 'frame',
      x: 0,
      y: 0,
      width: 1280,
      height: 800,
      breakpoints: [{ id: 'home-phone', name: 'Phone', width: 390 }],
      children: [{ id: 't', type: 'text', x: 0, y: 0, width: 10, height: 10, text: 'a', style: { fontSize: 14 } }],
    },
  ],
} as unknown as DesignDoc;

test('an extension overrides values the way the Rust core does', () => {
  let d = addExtension(doc, 'color', '브랜드 B');
  assert.deepEqual(d.extended, { color: d.tokenCollections!.at(-1)!.id });
  const ext = d.tokenCollections!.at(-1)!.id;
  assert.deepEqual(collectionsOf(d).find((c) => c.id === ext)?.modes, ['light', 'dark']);
  d = setOverride(d, ext, 'brand', 'light', '#00aa77');
  assert.equal(tokenVariables(d)['--token-brand'], '#00aa77');
  assert.equal(tokenVariables(pickExtension(d, 'color', null))['--token-brand'], '#3355ff');
  assert.equal(tokenVariables(d)['--token-leading'], '1.5', 'a unitless number has no px');
  assert.equal(removeExtension(d, ext).extended, undefined);
});

test('viewport-width modes follow the frame width and the breakpoints', () => {
  assert.equal(viewportVariables(doc, 390)['--token-gutter'], '16px');
  assert.equal(viewportVariables(doc, 1280)['--token-gutter'], '32px');
  assert.deepEqual(viewportVariables({ ...doc, tokenCollections: [] }, 390), {});
  assert.deepEqual(breakpointWidths(doc), [390, 1280]);
  assert.deepEqual(
    viewportFromBreakpoints(
      doc,
      collectionsOf(doc).find((c) => c.id === 'space')!,
    ),
    { base: 0, md: 1280 },
  );
});

test('문구 점검 renders the 글자 배율 mode: its tokens and px sizes by its scale', () => {
  const c = collectionsOf(doc).find((x) => x.fontScale)!;
  const stress = modeStress(c, 'large');
  assert.deepEqual(stress, { fontScale: 1.3, lengthScale: 1, textMode: 'large' });
  const out = stressDoc(doc, stress);
  assert.equal(out.modes?.['text-scale'], 'large');
  assert.equal(out.nodes[0].children?.[0].style?.fontSize, 18.2);
});

test('site check rule names are Korean even where axe-core has no Korean', () => {
  const report = emptyReport('4.14.1');
  const v = (id: string) => ({ id, impact: 'serious', help: 'English', helpUrl: '', nodes: [{ target: ['#a'], html: '<a>' }] });
  addPage(report, { id: 'p', name: 'P' }, { violations: [v('color-contrast'), v('target-size'), v('made-up')], incomplete: [] }, () => null, {
    rules: { 'made-up': { help: '번역됨' } },
  });
  assert.deepEqual(
    report.violations.map((r) => r.help),
    ['글자와 배경의 대비가 WCAG AA 기준보다 낮아요', '누르는 영역이 24×24px보다 작아요', '번역됨'],
  );
});

test('who approved a frame is not part of its content', () => {
  const frame = doc.nodes[0];
  assert.equal(frameHash(doc, { ...frame, readyBy: '리드' }), frameHash(doc, frame));
});
