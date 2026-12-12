// Builds the Rust MCP server and puts it where Tauri's `externalBin` expects it
// (src-tauri/binaries/michelangelo-mcp-<target triple>), so it ships in Contents/MacOS.
import { execFileSync } from 'node:child_process';
import { copyFileSync, mkdirSync } from 'node:fs';
import path from 'node:path';

const root = path.resolve(import.meta.dirname, '..');
const profile = process.argv.includes('--debug') ? 'debug' : 'release';
const triple = execFileSync('rustc', ['-vV'], { encoding: 'utf8' }).match(/^host: (.+)$/m)[1];
execFileSync('cargo', ['build', '-p', 'michelangelo-mcp', ...(profile === 'release' ? ['--release'] : [])], {
  cwd: path.join(root, 'src-tauri'),
  stdio: 'inherit',
});
const ext = process.platform === 'win32' ? '.exe' : '';
mkdirSync(path.join(root, 'src-tauri/binaries'), { recursive: true });
copyFileSync(path.join(root, 'src-tauri/target', profile, `michelangelo-mcp${ext}`), path.join(root, 'src-tauri/binaries', `michelangelo-mcp-${triple}${ext}`));
console.log(`michelangelo-mcp (${profile}) → src-tauri/binaries/michelangelo-mcp-${triple}${ext}`);
