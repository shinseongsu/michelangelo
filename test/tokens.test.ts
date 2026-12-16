// Design values as the canvas uses them: CSS variables for the theme and numbers read through bindings.
import './setup';
import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { DesignDoc } from '../src/doc';
import { nodeCss } from '../src/render';
import { styleNumber, tokenVariables } from '../src/tokens';
import type { Token } from '../src/tokens';

const BRAND: Token = { id: 'brand', name: 'Brand', kind: 'color', value: '#6366f1', dark: '#a5b4fc' };

function docWith(tokens: Token[], extra: Partial<DesignDoc> = {}): DesignDoc {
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

test('number tokens are px, and older string numbers still work', () => {
  const doc = docWith([BRAND, { id: 'space', name: 'Space', kind: 'number', value: '4' }]);
  assert.equal(tokenVariables(doc)['--token-space'], '4px');
});

test('the theme picks dark values, and gap bindings win over the stack number', () => {
  const tokens: Token[] = [
    BRAND,
    { id: 'space', name: 'Space', kind: 'number', value: 12, dark: 16 },
    { id: 'font', name: 'Font', kind: 'string', value: 'Pretendard' },
  ];
  assert.deepEqual(tokenVariables(docWith(tokens)), { '--token-brand': '#6366f1', '--token-space': '12px', '--token-font': 'Pretendard' });
  const dark = docWith(tokens, { theme: 'dark' });
  assert.deepEqual(tokenVariables(dark), { '--token-brand': '#a5b4fc', '--token-space': '16px', '--token-font': 'Pretendard' });
  assert.equal(nodeCss(dark.nodes[0]).gap, 'var(--token-space)');
  assert.equal(nodeCss(dark.nodes[0]).padding, 8);
  assert.equal(styleNumber(dark, 'var(--token-space)', 0), 16);
});
