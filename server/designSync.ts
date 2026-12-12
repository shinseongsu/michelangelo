import { existsSync } from 'node:fs';
import { copyFile, mkdir, readFile, rename, writeFile } from 'node:fs/promises';
import path from 'node:path';
import type { Plugin } from 'vite';
import { parseDoc as parse } from '../src/doc.ts';

const BUNDLED = 'design/page.json';

/**
 * Serves the design file to the editor and pushes external edits to it. `designPath` is relative to the
 * Vite root or absolute; a missing file is seeded from the bundled design/page.json, as the app does.
 */
export function designSync(designPath: string): Plugin {
  let file = '';
  let lastContent = '';

  return {
    name: 'design-sync',
    async configureServer(server) {
      file = path.resolve(server.config.root, designPath);
      const bundled = path.resolve(server.config.root, BUNDLED);
      if (!existsSync(file) && file !== bundled) {
        await mkdir(path.dirname(file), { recursive: true });
        await copyFile(bundled, file);
      }

      const onFileEvent = async (changed: string) => {
        if (path.resolve(changed) !== file) return;
        let text: string;
        try {
          text = await readFile(file, 'utf8');
        } catch (e) {
          server.ws.send('design:error', { errors: [`파일을 읽을 수 없습니다: ${(e as Error).message}`] });
          return;
        }
        if (text === lastContent) return; // our own write
        lastContent = text;
        const { doc, errors } = parse(text);
        if (errors.length) server.ws.send('design:error', { errors });
        else server.ws.send('design:update', { doc });
      };
      server.watcher.add(file);
      server.watcher.on('change', onFileEvent);
      server.watcher.on('add', onFileEvent);

      server.middlewares.use('/api/doc', async (req, res) => {
        const reply = (status: number, body: unknown) => {
          res.statusCode = status;
          res.setHeader('Content-Type', 'application/json');
          res.end(JSON.stringify(body));
        };

        if (req.method === 'GET') {
          let text: string;
          try {
            text = await readFile(file, 'utf8');
          } catch (e) {
            return reply(500, { errors: [`파일을 읽을 수 없습니다: ${(e as Error).message}`] });
          }
          lastContent = text;
          const { doc, errors } = parse(text);
          return errors.length ? reply(422, { errors }) : reply(200, { doc });
        }

        if (req.method === 'PUT') {
          let body = '';
          for await (const chunk of req) body += chunk;
          const { doc, errors } = parse(body);
          if (errors.length) return reply(422, { errors });
          const text = `${JSON.stringify(doc, null, 2)}\n`;
          lastContent = text;
          const tmp = `${file}.tmp`;
          await writeFile(tmp, text);
          await rename(tmp, file);
          return reply(200, { ok: true });
        }

        reply(405, { errors: ['Method not allowed'] });
      });
    },
  };
}
