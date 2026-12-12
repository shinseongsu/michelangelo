import assert from 'node:assert/strict';
import { test } from 'node:test';
import { runTool } from '../mcp/core';
import { docWarnings, parseDoc } from '../src/doc';
import type { DesignDoc } from '../src/doc';
import { exportHtml, nodeCss } from '../src/render';
import { styleNumber, tokenIssues, tokenVariables } from '../src/tokens';

const CTX = { designFile: '/ws/design/page.json', guide: 'GUIDE', exportFile: '/ws/site.html' };

/** A one-page document with the given tokens; the page binds its background and gap to tokens. */
function docWith(tokens: unknown[], extra: Record<string, unknown> = {}) {
  return {
    version: 2,
    ...extra,
    tokens,
    nodes: [
      {
        id: 'home',
        type: 'frame',
        name: 'Home',
        x: 0,
        y: 0,
        width: 400,
        height: 300,
        style: { background: 'var(--token-brand)', gap: 'var(--token-space)' },
        layout: { direction: 'column', gap: 4, padding: 8, align: 'start', justify: 'start' },
      },
    ],
  };
}
const BRAND = { id: 'brand', name: 'Brand', kind: 'color', value: '#6366f1', dark: '#a5b4fc' };

test('number tokens written as numbers pass without warnings', () => {
  const text = JSON.stringify(docWith([BRAND, { id: 'space', name: 'Space', kind: 'number', value: 4, dark: 0 }]));
  const { doc, errors } = parseDoc(text);
  assert.deepEqual(errors, []);
  assert.deepEqual(docWarnings(doc!), []);
  assert.equal(runTool('validate', {}, text, CTX).text, '문제 없음');
});

test('number tokens written as strings load, and validate warns with the path and the fix', () => {
  const text = JSON.stringify(docWith([BRAND, { id: 'space', name: 'Space', kind: 'number', value: '4' }]));
  const { doc, errors } = parseDoc(text);
  assert.deepEqual(errors, []);
  const out = runTool('validate', {}, text, CTX);
  assert.equal(out.isError, undefined);
  assert.match(out.text, /^문제 없음\n경고 1개:\ntokens\[1\]\.value: 숫자를 문자열 "4"로 썼습니다\. 따옴표 없이 4로 쓰세요/);
  assert.equal(tokenVariables(doc!)['--token-space'], '4px');
});

test('wrong token values are rejected with their JSON path', () => {
  const cases: [unknown, RegExp][] = [
    [{ id: 'space', name: 'S', kind: 'number', value: '4px' }, /^tokens\[0\]\.value: number 토큰의 값은 숫자여야 합니다/],
    [{ id: 'space', name: 'S', kind: 'number', value: 4, dark: true }, /^tokens\[0\]\.dark: number/],
    [{ id: 'brand', name: 'B', kind: 'color', value: 5 }, /^tokens\[0\]\.value: color 토큰의 값은 문자열/],
    [{ id: 'my brand', name: 'B', kind: 'color', value: '#fff' }, /^tokens\[0\]\.id: 영문·숫자/],
    [{ id: 'b', name: 'B', kind: 'size', value: 4 }, /^tokens\[0\]\.kind: color, number, string/],
  ];
  for (const [token, message] of cases) {
    const text = JSON.stringify(docWith([token]));
    assert.match(parseDoc(text).errors[0], message);
    const out = runTool('validate', {}, text, CTX);
    assert.equal(out.isError, true);
  }
  assert.match(tokenIssues({ tokens: [BRAND, BRAND] }).errors[0], /^tokens\[1\]\.id: id 중복 "brand"/);
  assert.deepEqual(tokenIssues({ theme: 'sepia' }).errors, ['theme: light 또는 dark가 필요합니다']);
  assert.equal(runTool('update_layer', { id: 'home', changes: { name: 'x' } }, JSON.stringify(docWith([{ ...BRAND, value: 1 }])), CTX).isError, true);
});

test('saving keeps each token value type', () => {
  const tokens = [BRAND, { id: 'space', name: 'Space', kind: 'number', value: 4 }, { id: 'old', name: 'Old', kind: 'number', value: '8' }];
  const text = JSON.stringify(docWith(tokens, { theme: 'dark' }));
  // The editor saves `JSON.stringify(parseDoc(text).doc)`; the MCP writes its edits the same way.
  const saved = JSON.parse(JSON.stringify(parseDoc(text).doc));
  assert.deepEqual(saved.tokens, tokens);
  const edited = runTool('update_layer', { id: 'home', changes: { name: 'Start' } }, text, CTX);
  assert.deepEqual(JSON.parse(edited.write!).tokens, tokens);
  assert.equal(typeof JSON.parse(edited.write!).tokens[1].value, 'number');
});

test('export writes --token variables for the theme, and gap bindings win over the stack number', () => {
  const tokens = [
    BRAND,
    { id: 'space', name: 'Space', kind: 'number', value: 12, dark: 16 },
    { id: 'font', name: 'Font', kind: 'string', value: 'Pretendard' },
  ];
  const light = exportHtml(parseDoc(JSON.stringify(docWith(tokens))).doc!);
  assert.ok(light.includes(':root{--token-brand:#6366f1;--token-space:12px;--token-font:Pretendard}'), light.slice(0, 600));
  const dark = parseDoc(JSON.stringify(docWith(tokens, { theme: 'dark' }))).doc!;
  assert.ok(exportHtml(dark).includes(':root{--token-brand:#a5b4fc;--token-space:16px;--token-font:Pretendard}'));
  assert.equal(nodeCss(dark.nodes[0]).gap, 'var(--token-space)');
  assert.equal(nodeCss(dark.nodes[0]).padding, 8);
  assert.equal(styleNumber(dark, 'var(--token-space)', 0), 16);
  const plain: DesignDoc = { version: 2, nodes: [] };
  assert.ok(!exportHtml(plain).includes(':root{'));
});

test('validate warns about styles that name a missing token', () => {
  const text = JSON.stringify(docWith([BRAND]));
  assert.match(runTool('validate', {}, text, CTX).text, /nodes\[0\]\.style\.gap: 없는 디자인 값 "space"/);
});
