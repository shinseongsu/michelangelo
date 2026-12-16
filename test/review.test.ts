// Review marks: the editor's frame hash is the Rust core's (src-tauri/core/src/review/mod.rs pins the same value).
import './setup';
import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { DesignDoc } from '../src/doc';
import { fnv, frameHash, markReady, reviewStates } from '../src/review';

const SAMPLE: DesignDoc = {
  version: 2,
  nodes: [
    { id: 'btn', type: 'frame', component: true, x: 0, y: 0, width: 10, height: 10, style: { background: '#000' } },
    {
      id: 'home',
      type: 'frame',
      name: '홈 화면',
      x: 0,
      y: 0,
      width: 100,
      height: 100,
      children: [{ id: 'i', type: 'instance', componentId: 'btn', x: 0, y: 0, width: 10, height: 10, overrides: { '2': { text: '가' } } }],
    },
  ],
};

test('the frame hash matches the Rust core', () => {
  assert.equal(fnv('가a'), '64d2e15a');
  assert.equal(frameHash(SAMPLE, SAMPLE.nodes[1]), '74a3f0fd');
});

test('a reviewed frame turns changed when it or a component it uses changes, not when it moves', () => {
  let doc = markReady(SAMPLE, 'home', true);
  assert.equal(reviewStates(doc).get('home'), 'ready');
  doc = { ...doc, nodes: doc.nodes.map((n) => (n.id === 'home' ? { ...n, x: 300 } : n)) };
  assert.equal(reviewStates(doc).get('home'), 'ready');
  const changed = { ...doc, nodes: doc.nodes.map((n) => (n.id === 'btn' ? { ...n, style: { background: '#fff' } } : n)) };
  assert.equal(reviewStates(changed).get('home'), 'changed');
  assert.equal(reviewStates(markReady(changed, 'home', false)).size, 0);
});
