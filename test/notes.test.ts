// Review notes the editor writes itself: the same shape the Rust core writes and checks (library/notes.rs).
import './setup';
import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { DesignDoc } from '../src/doc';
import { addNote, deleteNote, layerPages, notePage, notesOf, nowIso, reopenNote, resolveNote, when } from '../src/notes';

const doc = {
  version: 2,
  pages: [
    { id: 'p1', name: 'One' },
    { id: 'p2', name: 'Two' },
  ],
  nodes: [
    { id: 'home', type: 'frame', page: 'p2', x: 0, y: 0, width: 10, height: 10, children: [{ id: 'title', type: 'text', x: 0, y: 0, width: 1, height: 1 }] },
  ],
} as unknown as DesignDoc;

test('add, close, reopen, and delete like the core', () => {
  const a = addNote(doc, { layer: 'title', text: '  제목을 키워 주세요 ', author: '민지' }, 'T1');
  assert.equal(a.id, 'note-1');
  assert.deepEqual(notesOf(a.doc)[0], { id: 'note-1', layer: 'title', author: '민지', text: '제목을 키워 주세요', date: 'T1', resolved: false });
  const b = addNote(a.doc, { layer: '', text: '여기', author: '', page: 'p1', x: 10.4, y: 20 }, 'T2');
  assert.deepEqual(notesOf(b.doc)[1], { id: 'note-2', layer: '', author: '디자이너', text: '여기', date: 'T2', resolved: false, page: 'p1', x: 10, y: 20 });
  const closed = resolveNote(b.doc, 'note-1', 'AI', '제목을 24px로\n키웠어요', 'T3');
  assert.deepEqual(notesOf(closed)[0], {
    id: 'note-1',
    layer: 'title',
    author: '민지',
    text: '제목을 키워 주세요',
    date: 'T1',
    resolved: true,
    resolvedAt: 'T3',
    resolvedBy: 'AI',
    replies: [{ author: 'AI', text: '제목을 24px로 키웠어요', date: 'T3' }],
  });
  assert.equal(notesOf(resolveNote(b.doc, 'note-2', '', '', 'T4'))[1].replies, undefined);
  const reopened = notesOf(reopenNote(closed, 'note-1'))[0];
  assert.equal(reopened.resolved, false);
  assert.equal('resolvedAt' in reopened, false);
  assert.deepEqual(
    notesOf(deleteNote(closed, 'note-1')).map((n) => n.id),
    ['note-2'],
  );
  const taken = { ...doc, notes: [{ id: 'note-2' }] } as never;
  assert.equal(addNote(taken, { layer: 'title', text: '다음', author: '' }, 'T5').id, 'note-3');
});

test('pages, times, and dates', () => {
  const tops = layerPages(doc);
  assert.equal(tops.get('title'), 'p2');
  const note = { id: 'n', layer: 'title', author: '', text: '', date: '', resolved: false };
  assert.equal(notePage(doc, note, tops), 'p2');
  assert.equal(notePage(doc, { ...note, layer: 'gone', page: 'p1' }, tops), 'p1');
  assert.equal(notePage(doc, { ...note, layer: '' }, tops), 'p1');
  assert.equal(nowIso(new Date(Date.UTC(2026, 11, 13, 1, 2, 3, 456))), '2026-12-13T01:02:03Z');
  const now = Date.UTC(2026, 11, 13, 12);
  assert.equal(when('2026-12-13T11:55:00Z', now), '5분 전');
  assert.equal(when('2026-12-13T09:00:00Z', now), '3시간 전');
  assert.equal(when('2026-12-12T09:00:00Z', now), '어제');
  assert.equal(when('2026-12-01T09:00:00Z', now), '12월 1일');
});
