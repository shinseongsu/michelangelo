// The 디자인 시스템 panel's helpers, and generated frames staying out of the site.
import './setup';
import assert from 'node:assert/strict';
import { test } from 'node:test';
import type { DesignDoc, DesignNode } from '../src/doc';
import { impactLine, mainComponents, placeFrame, specFileName, usageLine, validTokenId } from '../src/library';
import type { UsageResult } from '../src/library';
import { sitePages } from '../src/render';

const frame = (id: string, extra: Partial<DesignNode> = {}) => ({ id, type: 'frame', x: 0, y: 0, width: 10, height: 10, ...extra }) as DesignNode;

test('generated frames are placed in place and are not site pages', () => {
  const doc = { version: 2, nodes: [frame('home'), frame('token-palette', { generated: 'token-palette', name: 'old' })] } as DesignDoc;
  const next = placeFrame(doc, frame('token-palette', { generated: 'token-palette', name: 'new' }));
  assert.deepEqual(
    next.nodes.map((n) => n.name ?? n.id),
    ['home', 'new'],
  );
  assert.equal(placeFrame(doc, frame('spec-button', { generated: 'component-spec' })).nodes.length, 3);
  assert.deepEqual(
    sitePages(next.nodes).map((n) => n.id),
    ['home'],
  );
});

test('component list and lines', () => {
  const doc = {
    version: 2,
    nodes: [
      frame('a', { component: true, children: [frame('b', { component: true })] }),
      frame('spec-a', { generated: 'component-spec', children: [frame('c', { component: true })] }),
    ],
  } as DesignDoc;
  assert.deepEqual(
    mainComponents(doc).map((n) => n.id),
    ['a', 'b'],
  );
  const result: UsageResult = {
    count: 3,
    usages: [],
    byPage: [
      { page: 'p1', name: '홈', count: 2 },
      { page: 'p2', name: '설정', count: 1 },
    ],
    affected: { components: [{ id: 'card', name: 'Card', instances: 2 }], instances: 6, tokens: [{ token: 'focus', path: 'tokens[1].value' }] },
  };
  assert.equal(usageLine(result), '3곳 · 홈 2, 설정 1');
  assert.equal(impactLine(result), '바꾸면 함께 바뀌어요: 컴포넌트 1개(Card) · 그 인스턴스 6개 · 토큰 focus');
  assert.equal(usageLine({ ...result, count: 0 }), '쓰는 곳이 없어요');
  assert.equal(impactLine({ ...result, affected: { components: [] } }), null);
  assert.ok(validTokenId('space-4_b') && !validTokenId('a b') && !validTokenId(''));
  assert.equal(specFileName({ id: 'ds button' }), 'ds-button-spec.md');
});
