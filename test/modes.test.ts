// Token collections and modes as the editor reads and edits them; the Rust core (modes.rs, token_modes.rs) follows the same rules.
import './setup';
import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { DesignDoc } from '../src/doc';
import { parseLength } from '../src/length';
import { moveToken, putCollection, removeCollection, selectMode, setModeValue } from '../src/modes';
import { collectionsOf, selectedModes, tokenVariables, valueIn } from '../src/tokens';
import type { Token } from '../src/tokens';

const base = (extra: Partial<DesignDoc> = {}): DesignDoc => ({ version: 2, nodes: [], ...extra });

test('a document without collections keeps the light/dark shape', () => {
  const brand: Token = { id: 'brand', name: 'Brand', kind: 'color', value: '#fff' };
  const color = collectionsOf(base())[0];
  const dark = setModeValue(brand, color, 'dark', '#000');
  assert.deepEqual(dark, { ...brand, dark: '#000' });
  assert.deepEqual(setModeValue(dark, color, 'dark', undefined), brand);
  assert.deepEqual(selectMode(base(), 'color', 'light'), base());
  assert.equal(selectMode(base(), 'color', 'dark').theme, 'dark');
});

test('collections pick values by mode, and taking a mode out takes its values', () => {
  let doc = putCollection(base(), { id: 'text', name: '글자 배율', modes: ['default', 'large'] });
  doc.tokens = [{ id: 'body', name: 'Body', kind: 'number', value: 16, collection: 'text', values: { large: 20 } }];
  assert.deepEqual(tokenVariables(doc), { '--token-body': '16px' });
  doc = selectMode(doc, 'text', 'large');
  assert.deepEqual(selectedModes(doc), { color: 'light', text: 'large' });
  assert.deepEqual(tokenVariables(doc), { '--token-body': '20px' });
  doc = putCollection(doc, { id: 'text', name: '글자 배율', modes: ['default'] });
  assert.equal(doc.tokens![0].values, undefined);
  assert.equal(doc.modes, undefined);
  assert.equal(valueIn(doc.tokens![0], 'large'), 16);
  assert.deepEqual(removeCollection(doc, 'text').tokenCollections, undefined);
});

test('moving a token drops values of modes the new collection lacks', () => {
  const t: Token = { id: 'a', name: 'A', kind: 'color', value: '#fff', dark: '#000' };
  assert.deepEqual(moveToken(t, { id: 'brand', name: 'Brand', modes: ['a', 'b'] }), { id: 'a', name: 'A', kind: 'color', value: '#fff', collection: 'brand' });
});

test('letter spacing keeps its unit', () => {
  assert.deepEqual(parseLength('.01em'), { n: 0.01, unit: 'em' });
  assert.deepEqual(parseLength('-0.025em'), { n: -0.025, unit: 'em' });
  assert.deepEqual(parseLength(1.5), { n: 1.5, unit: 'px' });
  assert.deepEqual(parseLength('normal'), { n: 0, unit: 'px' });
});
