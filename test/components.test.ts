// Component set edits run in the Rust core (src-tauri/wasm/src/ops/components.rs).
import './setup';
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { addProp, addVariant, moveValue, removeProp, removeVariant, renameProp, renameValue, setVariantValues, withoutSlot } from '../src/components';
import type { DesignDoc } from '../src/doc';
import { findNode } from '../src/doc';

const PIC = `data:image/png;base64,${'A'.repeat(4000)}`;

const doc: DesignDoc = {
  version: 2,
  nodes: [
    {
      id: 'btn',
      type: 'frame',
      name: 'Button',
      component: true,
      x: 0,
      y: 0,
      width: 100,
      height: 40,
      props: [{ id: 'p-size', name: 'Size', type: 'variant', values: ['Small', 'Large'] }],
      values: { Size: 'Small' },
      variants: [{ id: 'v-large', values: { Size: 'Large' }, overrides: {} }],
      children: [
        { id: 'label', type: 'text', name: 'Label', x: 0, y: 0, width: 50, height: 20, text: 'Go' },
        { id: 'pic', type: 'image', name: 'Pic', x: 0, y: 0, width: 10, height: 10, src: PIC },
      ],
    },
    {
      id: 'home',
      type: 'frame',
      x: 200,
      y: 0,
      width: 300,
      height: 300,
      children: [{ id: 'i1', type: 'instance', componentId: 'btn', x: 0, y: 0, width: 100, height: 40, values: { Size: 'Large' } }],
    },
  ],
};

test('adding a variant gives it a new value of the first property; pictures come back as they were', () => {
  const out = addVariant(doc, 'btn');
  const main = findNode(out.doc.nodes, 'btn')!;
  assert.deepEqual(main.props![0].values, ['Small', 'Large', 'Variant3']);
  assert.equal(main.variants!.at(-1)!.id, out.id);
  assert.deepEqual(main.variants!.at(-1)!.values, { Size: 'Variant3' });
  assert.equal((findNode(out.doc.nodes, 'pic') as { src?: string }).src, PIC);
  // The page the edit did not touch is the same object.
  assert.equal(out.doc.nodes[1], doc.nodes[1]);
});

test('a combination that exists is refused, and renaming follows into instances', () => {
  assert.equal(setVariantValues(doc, 'btn', null, { Size: 'Large' }).error, 'Size=Large 조합은 이미 있습니다');
  const renamed = renameProp(doc, 'btn', 'p-size', '크기').doc;
  assert.deepEqual(findNode(renamed.nodes, 'i1')!.values, { 크기: 'Large' });
  const value = renameValue(doc, 'btn', 'p-size', 'Large', 'Big').doc;
  assert.deepEqual(findNode(value.nodes, 'i1')!.values, { Size: 'Big' });
  assert.equal(renameValue(doc, 'btn', 'p-size', 'Large', 'Small').error, '"Small" 값이 이미 있습니다');
  assert.deepEqual(findNode(moveValue(doc, 'btn', 'p-size', 'Large', -1).nodes, 'btn')!.props![0].values, ['Large', 'Small']);
});

test('a property whose removal would make two variants the same stays; removing a variant clears instances naming it', () => {
  assert.equal(removeProp(doc, 'btn', 'p-size').error, 'Size을 지우면 같은 조합의 베리언트가 생깁니다');
  const one = { ...doc, nodes: [{ ...doc.nodes[0], variants: [] }, doc.nodes[1]] };
  const gone = removeProp(one, 'btn', 'p-size').doc;
  assert.equal(findNode(gone.nodes, 'btn')!.props!.length, 0);
  assert.equal(findNode(gone.nodes, 'btn')!.values, undefined);
  assert.equal(findNode(gone.nodes, 'i1')!.values, undefined);
  const named = {
    ...doc,
    nodes: doc.nodes.map((n) => (n.id === 'home' ? { ...n, children: [{ ...n.children![0], values: undefined, variant: 'v-large' }] } : n)),
  };
  assert.equal(findNode(removeVariant(named, 'btn', 'v-large').nodes, 'i1')!.variant, undefined);
});

test('a text property binds to the first text layer, and a slot is emptied', () => {
  const out = addProp(doc, 'btn', 'text');
  assert.deepEqual(
    findNode(out.doc.nodes, 'btn')!.props!.find((p) => p.id === out.id),
    { id: out.id, name: 'Label', type: 'text', layer: 'label' },
  );
  const main = { ...doc.nodes[0], props: [{ id: 's', name: 'Body', type: 'slot' as const, layer: 'label' }] };
  const inst = { id: 'i', type: 'instance' as const, componentId: 'btn', x: 0, y: 0, width: 1, height: 1, children: [doc.nodes[0].children![0]] };
  assert.equal(withoutSlot(inst, 'label', main).children, undefined);
});
