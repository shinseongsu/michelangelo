/**
 * Entry for the bundle the Rust MCP server embeds (QuickJS). It fills in the few browser/Node
 * globals the editor code uses and exposes a JSON-in, JSON-out API on `globalThis.michelangelo`.
 */
// eslint-disable-next-line @typescript-eslint/no-explicit-any -- the engine globals this shim fills in have no types
const g = globalThis as Record<string, any>;
if (!g.crypto?.randomUUID) {
  const hex = (n: number) => Array.from({ length: n }, () => Math.floor(Math.random() * 16).toString(16)).join('');
  g.crypto = { ...g.crypto, randomUUID: () => `${hex(8)}-${hex(4)}-4${hex(3)}-${hex(4)}-${hex(12)}` };
}
if (!g.structuredClone) g.structuredClone = (value: unknown) => (value === undefined ? undefined : JSON.parse(JSON.stringify(value)));

import { runTool, TOOLS } from './core';

g.michelangelo = {
  tools: () => JSON.stringify(TOOLS),
  run: (name: string, args: string, fileText: string, ctx: string) => JSON.stringify(runTool(name, JSON.parse(args), fileText, JSON.parse(ctx))),
};
