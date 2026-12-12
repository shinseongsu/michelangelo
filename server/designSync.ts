import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { copyFile, mkdir, readFile, rename, writeFile } from 'node:fs/promises';
import path from 'node:path';
import type { Plugin } from 'vite';
import type { DesignDoc } from '../src/doc.ts';

const BUNDLED = 'design/page.json';

/** The Rust core's command line tool (src-tauri/core/src/bin), which reads and checks design files here as the app does. */
function coreTool(root: string) {
  const manifest = path.join(root, 'src-tauri/Cargo.toml');
  const binary = path.join(root, 'src-tauri/target/debug', process.platform === 'win32' ? 'michelangelo-core.exe' : 'michelangelo-core');
  const built = spawnSync('cargo', ['build', '--quiet', '--manifest-path', manifest, '-p', 'michelangelo-core', '--bin', 'michelangelo-core'], {
    stdio: 'inherit',
  });
  if (built.status !== 0) console.warn('[design-sync] could not build michelangelo-core; is Rust installed?');
  return (command: string, input: string, ...args: string[]): string => {
    const run = spawnSync(binary, [command, ...args], { input, encoding: 'utf8', maxBuffer: 1 << 30 });
    if (run.status !== 0) throw new Error(run.stderr || run.error?.message || `michelangelo-core ${command} failed`);
    return run.stdout;
  };
}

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
      const core = coreTool(server.config.root);
      const parse = (text: string): { doc?: DesignDoc; errors?: string[] } => {
        try {
          return JSON.parse(core('parse', text));
        } catch (e) {
          return { errors: [(e as Error).message] };
        }
      };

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
        if (!doc) server.ws.send('design:error', { errors });
        else server.ws.send('design:update', { doc });
      };
      server.watcher.add(file);
      server.watcher.on('change', onFileEvent);
      server.watcher.on('add', onFileEvent);

      server.middlewares.use('/api/export', async (req, res) => {
        let body = '';
        for await (const chunk of req) body += chunk;
        const start = new URL(req.url ?? '', 'http://localhost').searchParams.get('start');
        try {
          const html = core('export-html', body, ...(start ? [start] : []));
          res.setHeader('Content-Type', 'text/html; charset=utf-8');
          res.end(html);
        } catch (e) {
          res.statusCode = 500;
          res.end((e as Error).message);
        }
      });

      // 점검 runs in the core tool with the project's rules file next to the design file.
      for (const command of ['check', 'fix']) {
        server.middlewares.use(`/api/${command}`, async (req, res) => {
          let body = '';
          for await (const chunk of req) body += chunk;
          const rules = path.join(path.dirname(file), 'check-rules.json');
          try {
            const out = core(command, body, ...(existsSync(rules) ? [rules] : []));
            res.setHeader('Content-Type', 'application/json');
            res.end(out);
          } catch (e) {
            res.statusCode = 500;
            res.end((e as Error).message);
          }
        });
      }

      // 디자인 시스템 (usages, renaming, palette, specs) also runs in the core tool.
      server.middlewares.use('/api/library', async (req, res) => {
        let body = '';
        for await (const chunk of req) body += chunk;
        try {
          const out = core('library', body);
          res.setHeader('Content-Type', 'application/json');
          res.end(out);
        } catch (e) {
          res.statusCode = 500;
          res.end((e as Error).message);
        }
      });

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
          return doc ? reply(200, { doc }) : reply(422, { errors });
        }

        if (req.method === 'PUT') {
          let body = '';
          for await (const chunk of req) body += chunk;
          let saved: { text?: string; errors?: string[] };
          try {
            saved = JSON.parse(core('save', body));
          } catch (e) {
            saved = { errors: [(e as Error).message] };
          }
          if (saved.text === undefined) return reply(422, { errors: saved.errors });
          lastContent = saved.text;
          const tmp = `${file}.tmp`;
          await writeFile(tmp, saved.text);
          await rename(tmp, file);
          return reply(200, { ok: true });
        }

        reply(405, { errors: ['Method not allowed'] });
      });
    },
  };
}
