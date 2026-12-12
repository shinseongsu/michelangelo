import { updateNodes } from './doc';
import type { DesignDoc, DesignNode } from './doc';

/**
 * Turning a check rule off for one layer (`"lint": { "token-color": "off" }`), the inline ESLint
 * comment of the 점검 panel. The Rust core (src-tauri/core/src/check/layer.rs) reads it: a setting
 * holds for the layer and everything inside it, and the innermost one wins. `lint` also holds the
 * 문구 점검 settings, which are kept as they are.
 */

/** The layer a finding's setting goes on: the layer itself, or for a layer inside an instance the instance on the canvas. */
export const lintTarget = (nodeId: string) => nodeId.split('::')[0];

function withLint(node: DesignNode, change: (lint: Record<string, unknown>) => void): DesignNode {
  const lint = { ...node.lint };
  change(lint);
  const { lint: _old, ...rest } = node;
  return (Object.keys(lint).length ? { ...rest, lint } : rest) as DesignNode;
}

/** Turns `rule` off for the layer a finding is on. */
export function turnRuleOff(doc: DesignDoc, nodeId: string, rule: string): DesignDoc {
  return { ...doc, nodes: updateNodes(doc.nodes, [lintTarget(nodeId)], (n) => withLint(n, (l) => void (l[rule] = 'off'))) };
}

/** Takes a layer's setting for `rule` away, so the document's rule applies again. */
export function clearRule(doc: DesignDoc, layerId: string, rule: string): DesignDoc {
  return { ...doc, nodes: updateNodes(doc.nodes, [layerId], (n) => withLint(n, (l) => void delete l[rule])) };
}

/** The 점검 rules a layer turned off (not the 문구 점검 numbers). */
export function rulesOff(node: DesignNode | undefined): string[] {
  return Object.entries(node?.lint ?? {})
    .filter(([, v]) => v === 'off' || (Array.isArray(v) && v[0] === 'off'))
    .map(([k]) => k);
}
