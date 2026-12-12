/// <reference lib="webworker" />
// Validates and pretty-prints the document off the main thread, so autosave never stalls editing. The result
// goes back as UTF-8 bytes in a transferred buffer: no copy on the way back, and the desktop app sends the
// bytes to the file as is instead of wrapping a very large string in JSON.
import { parseDoc } from './doc';

self.onmessage = (e: MessageEvent<{ id: number; text: string }>) => {
  const { id, text } = e.data;
  const { doc, errors } = parseDoc(text);
  if (!doc) {
    self.postMessage({ id, errors });
    return;
  }
  const bytes = new TextEncoder().encode(`${JSON.stringify(doc, null, 2)}\n`);
  self.postMessage({ id, errors, bytes }, [bytes.buffer]);
};
