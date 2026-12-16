import { rust, rustEdit } from './core';
import type { DesignDoc, DesignNode } from './doc';

/**
 * Turning a check rule off for one layer (`"lint": { "token-color": "off" }`), the inline ESLint
 * comment of the 점검 panel. The Rust core reads it (src-tauri/core/src/check/layer.rs) and writes it (src-tauri/wasm/src/ops/layers.rs): a setting
 * holds for the layer and everything inside it, and the innermost one wins. `lint` also holds the
 * 문구 점검 settings, which are kept as they are.
 */

/** The layer a finding's setting goes on: the layer itself, or for a layer inside an instance the instance on the canvas. */
export const lintTarget = (nodeId: string) => nodeId.split('::')[0];

/** Turns `rule` off for the layer a finding is on. */
export const turnRuleOff = (doc: DesignDoc, nodeId: string, rule: string): DesignDoc =>
  rustEdit<DesignDoc, { doc: DesignDoc }>(doc, 'turn_rule_off', { nodeId, rule }).doc;

/** Takes a layer's setting for `rule` away, so the document's rule applies again. */
export const clearRule = (doc: DesignDoc, layerId: string, rule: string): DesignDoc =>
  rustEdit<DesignDoc, { doc: DesignDoc }>(doc, 'clear_rule', { layerId, rule }).doc;

/** The 점검 rules a layer turned off (not the 문구 점검 numbers). */
export const rulesOff = (node: DesignNode | undefined): string[] => rust('rules_off', { lint: node?.lint });
