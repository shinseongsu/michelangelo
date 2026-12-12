// Runs the editor's pure TypeScript tests (test/*.test.ts) with Node's test runner. esbuild bundles each test
// into node_modules/.cache, so the tests import the editor's own modules as they are.
import { execFileSync } from 'node:child_process';
import { readdirSync } from 'node:fs';
import path from 'node:path';
import { build } from 'esbuild';

const root = path.resolve(import.meta.dirname, '..');
const outdir = path.join(root, 'node_modules/.cache/michelangelo-test');
const tests = readdirSync(path.join(root, 'test'))
  .filter((f) => f.endsWith('.test.ts'))
  .map((f) => path.join(root, 'test', f));
await build({ entryPoints: tests, bundle: true, platform: 'node', format: 'esm', outdir, outExtension: { '.js': '.mjs' }, logLevel: 'warning' });
execFileSync(process.execPath, ['--test', ...tests.map((t) => path.join(outdir, path.basename(t, '.ts') + '.mjs'))], { stdio: 'inherit' });
