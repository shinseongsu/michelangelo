// Turning check rules off on a layer, note replies and contexts, what counts as new note activity,
// spec sheets that follow their component, and the parts of the exported-site check that need no browser.
import './setup';
import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { DesignDoc } from '../src/doc';
import { clearRule, lintTarget, rulesOff, turnRuleOff } from '../src/layerLint';
import { specSourcesChanged } from '../src/library';
import { addNote, contextLabel, newActivity, noteMarks, notesOf, replyNote } from '../src/notes';
import { detachInstance } from '../src/resolve';
import { addPage, emptyReport, staticSite } from '../src/siteReport';

const doc = {
  version: 2,
  nodes: [
    {
      id: 'home',
      type: 'frame',
      x: 0,
      y: 0,
      width: 390,
      height: 800,
      breakpoints: [{ id: 'home-phone', name: 'Phone', width: 360 }],
      children: [
        { id: 'title', type: 'text', x: 0, y: 0, width: 1, height: 1, lint: { 'max-lines': 2 } },
        { id: 'cta', type: 'instance', componentId: 'btn', x: 0, y: 0, width: 1, height: 1 },
      ],
    },
    {
      id: 'btn',
      type: 'frame',
      name: 'Button',
      component: true,
      x: 0,
      y: 0,
      width: 10,
      height: 10,
      props: [{ id: 'p', name: 'Size', type: 'variant', values: ['S', 'L'] }],
      variants: [{ id: 'btn-l', values: { Size: 'L' } }],
    },
    { id: 'spec-btn', type: 'frame', generated: 'component-spec', generatedFrom: 'btn', generatedHash: 'abc', x: 0, y: 0, width: 1, height: 1 },
  ],
} as unknown as DesignDoc;

test('rules are turned off on the layer, or on the instance for a layer inside one', () => {
  assert.equal(lintTarget('cta::btn-label'), 'cta');
  const off = turnRuleOff(doc, 'title', 'token-color');
  const title = off.nodes[0].children![0];
  assert.deepEqual(title.lint, { 'max-lines': 2, 'token-color': 'off' });
  assert.deepEqual(rulesOff(title), ['token-color']);
  const inInstance = turnRuleOff(doc, 'cta::btn-label', 'contrast');
  assert.deepEqual(inInstance.nodes[0].children![1].lint, { contrast: 'off' });
  const back = clearRule(inInstance, 'cta', 'contrast');
  assert.equal('lint' in back.nodes[0].children![1], false, 'an empty lint goes away');
  assert.deepEqual(clearRule(off, 'title', 'token-color').nodes[0].children![0].lint, { 'max-lines': 2 });
});

test('notes about a breakpoint or variant, replies, and what is new', () => {
  const a = addNote(doc, { layer: 'title', text: '폰에서 두 줄', author: '민지', context: 'home-phone' }, 'T1');
  assert.equal(notesOf(a.doc)[0].context, 'home-phone');
  assert.equal(contextLabel(a.doc, 'home-phone'), 'Phone 360');
  assert.equal(contextLabel(a.doc, 'btn-l'), 'Button · Size=L');
  assert.equal(contextLabel(a.doc, 'nope'), null);
  const seen = noteMarks(a.doc);
  const replied = replyNote(a.doc, a.id, 'AI', '  줄였어요 ', 'T2');
  assert.deepEqual(notesOf(replied)[0].replies, [{ author: 'AI', text: '줄였어요', date: 'T2' }]);
  assert.equal(notesOf(replied)[0].resolved, false);
  assert.equal(replyNote(a.doc, a.id, 'AI', '   '), a.doc, 'an empty reply changes nothing');
  const more = addNote(replied, { layer: 'cta', text: '버튼 색', author: 'AI' }, 'T3').doc;
  const fresh = newActivity(seen, more);
  assert.deepEqual(
    fresh.notes.map((n) => n.id),
    ['note-2'],
  );
  assert.deepEqual(
    fresh.replies.map((n) => n.id),
    ['note-1'],
  );
});

test('spec sheets wait for a change to their component or the design values', () => {
  assert.equal(specSourcesChanged(null, doc), false);
  const other = { ...doc, nodes: doc.nodes.map((n) => (n.id === 'home' ? { ...n, name: 'Home' } : n)) };
  assert.equal(specSourcesChanged(doc, other), false);
  const main = { ...doc, nodes: doc.nodes.map((n) => (n.id === 'btn' ? { ...n, name: 'Btn' } : n)) };
  assert.equal(specSourcesChanged(doc, main), true);
  assert.equal(specSourcesChanged(doc, { ...doc, tokens: [] }), true);
});

test('the exported site is checked at rest, and problems lead to their layer', () => {
  const html =
    '<body data-start="home" data-rm="user"><div class="n1 page" id="home"><div data-id="a" data-appear="{&quot;tr&quot;:&quot;load&quot;}" data-pt="x"></div></div></body>';
  assert.equal(staticSite(html), '<body data-start="home" data-rm="always"><div class="n1 page" id="home"><div data-id="a"></div></div></body>');
  const report = emptyReport('4.14.1');
  const violation = {
    id: 'link-name',
    impact: 'serious',
    help: 'Links must have discernible text',
    helpUrl: 'https://example.com',
    nodes: [{ target: ['#x'], html: '<a href="#">', failureSummary: 'Fix any' }],
  };
  addPage(report, { id: 'home', name: 'Home' }, { violations: [violation], incomplete: [] }, (t) => (t === '#x' ? 'home-link' : null));
  addPage(
    report,
    { id: 'about', name: 'About' },
    { violations: [{ ...violation, nodes: [{ target: ['#y'], html: '<a>' }] }], incomplete: [{ ...violation, id: 'color-contrast' }] },
    () => null,
  );
  assert.equal(report.violations.length, 1);
  assert.deepEqual(
    report.violations[0].nodes.map((n) => n.nodeId),
    ['home-link', 'about'],
  );
  assert.deepEqual(report.summary, { violations: 1, elements: 2, incomplete: 1 });
  assert.deepEqual(
    report.pages.map((p) => p.violations),
    [1, 1],
  );
});

test('detaching an instance leaves no canvas page on the layers inside it', () => {
  const pages = {
    version: 2,
    pages: [
      { id: 'p1', name: 'App' },
      { id: 'p2', name: 'System' },
    ],
    nodes: [
      {
        id: 'home',
        type: 'frame',
        page: 'p1',
        x: 0,
        y: 0,
        width: 100,
        height: 100,
        children: [{ id: 'c1', type: 'instance', componentId: 'card', x: 0, y: 0, width: 50, height: 50 }],
      },
      { id: 'icon', type: 'frame', component: true, page: 'p2', x: 0, y: 0, width: 10, height: 10 },
      {
        id: 'card',
        type: 'frame',
        component: true,
        page: 'p2',
        x: 0,
        y: 0,
        width: 50,
        height: 50,
        children: [{ id: 'card-icon', type: 'instance', componentId: 'icon', x: 0, y: 0, width: 10, height: 10 }],
      },
    ],
  } as unknown as DesignDoc;
  const { doc: out, id } = detachInstance(pages, 'c1');
  const copy = out.nodes[0].children![0];
  assert.equal(copy.id, id);
  assert.equal(copy.page, undefined);
  assert.equal(copy.children![0].page, undefined);
});
