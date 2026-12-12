/// <reference lib="webworker" />
// Validates and pretty-prints the document off the main thread, so autosave never stalls editing.
import { parseDoc } from './doc';

self.onmessage = (e: MessageEvent<{ id: number; text: string }>) => {
  const { id, text } = e.data;
  const { doc, errors } = parseDoc(text);
  self.postMessage({ id, errors, text: doc ? `${JSON.stringify(doc, null, 2)}\n` : undefined });
};
