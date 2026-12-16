// The canvas draws stacks with the editor's own `nodeCss`; these tests pin it to the same rules as
// the Rust core's export (see src-tauri/core/tests).
import './setup';
import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { DesignDoc, DesignNode, Layout } from '../src/doc';
import { nodeCss } from '../src/render';

const BASE: Layout = { direction: 'column', gap: 8, padding: 16, align: 'start', justify: 'start' };

const box = (id: string, extra: Partial<DesignNode> = {}): DesignNode => ({ id, type: 'rectangle', x: 0, y: 0, width: 50, height: 40, ...extra });

/** A one-page document whose page is a stack with `layout` and three children. */
function docWith(layout: Partial<Layout>, extra: Partial<DesignNode> = {}): DesignDoc {
  return {
    version: 2,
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

test('a grid lays out equal columns, and fill children fill their column', () => {
  const page = docWith({ direction: 'grid', columns: 4, rowGap: 24 }).nodes[0];
  const css = nodeCss(page);
  assert.equal(css.display, 'grid');
  assert.equal(css.gridTemplateColumns, 'repeat(4, minmax(0, 1fr))');
  assert.equal(css.flexDirection, undefined);
  assert.deepEqual([css.rowGap, css.columnGap, css.gap], [24, 8, undefined]);
  assert.deepEqual([nodeCss(page.children![0], page).width, nodeCss(page.children![0], page).minWidth], ['100%', 0]);
  assert.equal(nodeCss(page.children![1], page).width, 50);
  // Without columns a grid has three.
  assert.equal(nodeCss(docWith({ direction: 'grid' }).nodes[0]).gridTemplateColumns, 'repeat(3, minmax(0, 1fr))');
});

test('wrap and rowGap: only an explicit wrap sets flex-wrap', () => {
  const wrapped = nodeCss(docWith({ direction: 'row', wrap: true, rowGap: 4 }).nodes[0]);
  assert.deepEqual([wrapped.display, wrapped.flexDirection, wrapped.flexWrap, wrapped.rowGap, wrapped.columnGap], ['flex', 'row', 'wrap', 4, 8]);
  assert.equal(nodeCss(docWith({ direction: 'row', wrap: false }).nodes[0]).flexWrap, 'nowrap');
  // Older files wrap with style.flexWrap; a layout without `wrap` leaves it alone.
  const legacy = nodeCss(docWith({ direction: 'row' }, { style: { flexWrap: 'wrap' } }).nodes[0]);
  assert.deepEqual([legacy.flexWrap, legacy.gap, legacy.rowGap], ['wrap', 8, undefined]);
});

test('per-side padding overrides the shared padding and comes after it', () => {
  const css = nodeCss(docWith({ paddingTop: 4, paddingLeft: 24 }).nodes[0]);
  assert.equal(css.padding, undefined);
  assert.deepEqual([css.paddingTop, css.paddingRight, css.paddingBottom, css.paddingLeft], [4, 16, 16, 24]);
  // A style number written before the stack stays overridden, as before.
  const styled = nodeCss(docWith({ paddingTop: 4 }, { style: { paddingTop: 30 } }).nodes[0]);
  const keys = Object.keys(styled);
  assert.equal(styled.paddingTop, 4);
  assert.ok(keys.indexOf('paddingTop') < keys.indexOf('paddingLeft'));
  // No per-side values: the shorthand stays.
  assert.equal(nodeCss(docWith({}).nodes[0]).padding, 16);
});

test('design value bindings in style win over the stack numbers', () => {
  const style = { padding: 'var(--token-pad)', rowGap: 'var(--token-sp)', paddingBottom: 'var(--token-sp)' };
  const css = nodeCss(docWith({ direction: 'grid', columns: 2, rowGap: 3, paddingTop: 2 }, { style }).nodes[0]);
  assert.deepEqual([css.rowGap, css.columnGap], ['var(--token-sp)', 8]);
  assert.deepEqual([css.paddingTop, css.paddingRight, css.paddingBottom, css.paddingLeft], [2, 'var(--token-pad)', 'var(--token-sp)', 'var(--token-pad)']);
});
