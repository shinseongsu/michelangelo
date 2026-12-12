import react from '@vitejs/plugin-react-swc';
import { defineConfig } from 'vite';
import { designSync } from './server/designSync.ts';

export default defineConfig({
  base: './', // the packaged app loads index.html from disk
  // MICHELANGELO_DESIGN_FILE (absolute) points the dev server at another design file, e.g. a test workspace.
  plugins: [react(), designSync(process.env.MICHELANGELO_DESIGN_FILE || 'design/page.json')],
});
