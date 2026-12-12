/** The element showing a layer in the shared design, or in a breakpoint frame when `bp` is set. */
export function nodeElement(root: ParentNode, id: string, bp: string | null): HTMLElement | null {
  const selector = `[data-node-id="${CSS.escape(id)}"]`;
  if (bp) {
    const el = root.querySelector<HTMLElement>(`[data-bp-root="${CSS.escape(bp)}"] ${selector}`);
    if (el) return el;
  }
  return root.querySelector<HTMLElement>(`${selector}:not([data-bp-root] *)`);
}
