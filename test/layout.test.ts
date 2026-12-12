import assert from 'node:assert/strict';
import { test } from 'node:test';
import { runTool } from '../mcp/core';
import { parseDoc } from '../src/doc';
import type { DesignNode, Layout } from '../src/doc';
import { exportHtml, nodeCss } from '../src/render';

const CTX = { designFile: '/ws/design/page.json', guide: 'GUIDE', exportFile: '/ws/site.html' };
const BASE: Layout = { direction: 'column', gap: 8, padding: 16, align: 'start', justify: 'start' };

const box = (id: string, extra: Partial<DesignNode> = {}): DesignNode => ({ id, type: 'rectangle', x: 0, y: 0, width: 50, height: 40, ...extra });

/** A one-page document whose page is a stack with `layout` and three children. */
function docWith(layout: Record<string, unknown>, extra: Partial<DesignNode> = {}, tokens?: unknown[]) {
  return {
    version: 2,
    ...(tokens && { tokens }),
    nodes: [
      {
        id: 'home',
        type: 'frame',
        name: 'Home',
        x: 0,
        y: 0,
        width: 400,
        height: 300,
        layout: { ...BASE, ...layout },
        ...extra,
        children: [box('a', { widthMode: 'fill' }), box('b'), box('c')],
      },
    ],
  };
}
const parsed = (doc: unknown) => {
  const { doc: out, errors } = parseDoc(JSON.stringify(doc));
  assert.deepEqual(errors, []);
  return out!;
};

test('a grid lays out equal columns, and fill children fill their column', () => {
  const doc = parsed(docWith({ direction: 'grid', columns: 4, rowGap: 24 }));
  const page = doc.nodes[0];
  const css = nodeCss(page);
  assert.equal(css.display, 'grid');
  assert.equal(css.gridTemplateColumns, 'repeat(4, minmax(0, 1fr))');
  assert.equal(css.flexDirection, undefined);
  assert.deepEqual([css.rowGap, css.columnGap, css.gap], [24, 8, undefined]);
  assert.deepEqual([nodeCss(page.children![0], page).width, nodeCss(page.children![0], page).minWidth], ['100%', 0]);
  assert.equal(nodeCss(page.children![1], page).width, 50);
  // Without columns a grid has three.
  assert.equal(nodeCss(parsed(docWith({ direction: 'grid' })).nodes[0]).gridTemplateColumns, 'repeat(3, minmax(0, 1fr))');
});

test('wrap and rowGap: only an explicit wrap sets flex-wrap', () => {
  const wrapped = nodeCss(parsed(docWith({ direction: 'row', wrap: true, rowGap: 4 })).nodes[0]);
  assert.deepEqual([wrapped.display, wrapped.flexDirection, wrapped.flexWrap, wrapped.rowGap, wrapped.columnGap], ['flex', 'row', 'wrap', 4, 8]);
  assert.equal(nodeCss(parsed(docWith({ direction: 'row', wrap: false })).nodes[0]).flexWrap, 'nowrap');
  // Older files wrap with style.flexWrap; a layout without `wrap` leaves it alone.
  const legacy = nodeCss(parsed(docWith({ direction: 'row' }, { style: { flexWrap: 'wrap' } })).nodes[0]);
  assert.deepEqual([legacy.flexWrap, legacy.gap, legacy.rowGap], ['wrap', 8, undefined]);
});

test('per-side padding overrides the shared padding and comes after it', () => {
  const css = nodeCss(parsed(docWith({ paddingTop: 4, paddingLeft: 24 })).nodes[0]);
  assert.equal(css.padding, undefined);
  assert.deepEqual([css.paddingTop, css.paddingRight, css.paddingBottom, css.paddingLeft], [4, 16, 16, 24]);
  // A style number written before the stack stays overridden, as before.
  const styled = nodeCss(parsed(docWith({ paddingTop: 4 }, { style: { paddingTop: 30 } })).nodes[0]);
  const keys = Object.keys(styled);
  assert.equal(styled.paddingTop, 4);
  assert.ok(keys.indexOf('paddingTop') < keys.indexOf('paddingLeft'));
  // No per-side values: the shorthand stays.
  assert.equal(nodeCss(parsed(docWith({})).nodes[0]).padding, 16);
});

test('design value bindings in style win over the stack numbers', () => {
  const tokens = [
    { id: 'sp', name: 'Space', kind: 'number', value: 12 },
    { id: 'pad', name: 'Pad', kind: 'number', value: 20 },
  ];
  const style = { padding: 'var(--token-pad)', rowGap: 'var(--token-sp)', paddingBottom: 'var(--token-sp)' };
  const doc = parsed(docWith({ direction: 'grid', columns: 2, rowGap: 3, paddingTop: 2 }, { style }, tokens));
  const css = nodeCss(doc.nodes[0]);
  assert.deepEqual([css.rowGap, css.columnGap], ['var(--token-sp)', 8]);
  assert.deepEqual([css.paddingTop, css.paddingRight, css.paddingBottom, css.paddingLeft], [2, 'var(--token-pad)', 'var(--token-sp)', 'var(--token-pad)']);
  const html = exportHtml(doc);
  assert.ok(html.includes(':root{--token-sp:12px;--token-pad:20px}'));
  assert.ok(html.includes('row-gap:var(--token-sp);column-gap:8px'), html);
});

test('HTML export writes grid, wrap, row gap, and per-side padding', () => {
  const html = exportHtml(parsed(docWith({ direction: 'grid', columns: 2, rowGap: 30, paddingTop: 5, paddingBottom: 7 })));
  assert.match(html, /display:grid;grid-template-columns:repeat\(2, minmax\(0, 1fr\)\)/);
  assert.match(html, /row-gap:30px;column-gap:8px;padding-top:5px;padding-right:16px;padding-bottom:7px;padding-left:16px/);
  assert.match(html, /width:100%;height:40px;flex-shrink:0;min-width:0px/);
  const wrapped = exportHtml(parsed(docWith({ direction: 'row', wrap: true })));
  assert.match(wrapped, /flex-direction:row;flex-wrap:wrap;gap:8px;padding:16px/);
});

test('a breakpoint that drops per-side padding reverts the longhands before setting the shorthand', () => {
  const doc = parsed({
    ...docWith({ paddingTop: 40 }),
    nodes: [{ ...docWith({ paddingTop: 40 }).nodes[0], breakpoints: [{ id: 'bp', name: 'Phone', width: 390, overrides: { home: { layout: BASE } } }] }],
  });
  const html = exportHtml(doc);
  const rule = html.slice(html.indexOf('@media'));
  assert.ok(rule.indexOf('padding-top:revert') < rule.indexOf('padding:16px'), rule.slice(0, 400));
});

test('validate accepts the extended layout and keeps value types when saving', () => {
  const text = JSON.stringify(docWith({ direction: 'grid', columns: 2, rowGap: 6, paddingTop: 0, paddingRight: 1.5, wrap: false }));
  assert.equal(runTool('validate', {}, text, CTX).text, '문제 없음');
  const saved = JSON.parse(runTool('update_layer', { id: 'b', changes: { name: 'B' } }, text, CTX).write!);
  assert.deepEqual(saved.nodes[0].layout, { ...BASE, direction: 'grid', columns: 2, rowGap: 6, paddingTop: 0, paddingRight: 1.5, wrap: false });
});

test('validate reports wrong layout values with the JSON path and the fix', () => {
  const cases: [Record<string, unknown>, RegExp][] = [
    [{ direction: 'stack' }, /^nodes\[0\]\.layout\.direction: row, column, grid 중 하나여야 합니다/],
    [{ direction: 'grid', columns: 0 }, /^nodes\[0\]\.layout\.columns: 1–100 사이 정수여야 합니다/],
    [{ direction: 'grid', columns: 2.5 }, /^nodes\[0\]\.layout\.columns:/],
    [{ direction: 'grid', columns: 101 }, /^nodes\[0\]\.layout\.columns:/],
    [{ rowGap: -1 }, /^nodes\[0\]\.layout\.rowGap: 0 이상의 숫자여야 합니다\. 단위 없이 숫자만 쓰세요/],
    [{ paddingLeft: '12px' }, /^nodes\[0\]\.layout\.paddingLeft: 0 이상의 숫자여야 합니다/],
    [{ paddingTop: 'var(--token-sp)' }, /^nodes\[0\]\.layout\.paddingTop: .*style\.paddingTop에 "var\(--token-sp\)"로 쓰고/],
    [{ gap: undefined }, /^nodes\[0\]\.layout\.gap: 필요합니다/],
  ];
  for (const [layout, message] of cases) {
    const text = JSON.stringify(docWith(layout));
    assert.match(parseDoc(text).errors[0] ?? '', message, JSON.stringify(layout));
    const out = runTool('validate', {}, text, CTX);
    assert.equal(out.isError, true);
    assert.match(out.text, message);
  }
  const warned = runTool('validate', {}, JSON.stringify(docWith({ direction: 'row', wrap: 'yes' })), CTX);
  assert.equal(warned.isError, undefined);
  assert.match(warned.text, /경고 1개:\nnodes\[0\]\.layout\.wrap: true 또는 false로 쓰세요/);
});
