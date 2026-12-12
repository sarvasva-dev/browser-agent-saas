import * as esbuild from 'esbuild';
import { cpSync, mkdirSync, rmSync } from 'node:fs';

const watch = process.argv.includes('--watch');
rmSync('dist', { recursive: true, force: true });
mkdirSync('dist', { recursive: true });
cpSync('public', 'dist', { recursive: true });

const common = { bundle: true, target: 'chrome116', sourcemap: false, minify: false, logLevel: 'info' };
const builds = [
  { entryPoints: ['src/background.ts'], outfile: 'dist/background.js', format: 'esm' },
  { entryPoints: ['src/injected.ts'], outfile: 'dist/injected.js', format: 'iife' },
  { entryPoints: ['src/sidepanel/sidepanel.ts'], outfile: 'dist/sidepanel.js', format: 'iife' },
];
if (watch) {
  for (const b of builds) (await esbuild.context({ ...common, ...b })).watch();
} else {
  await Promise.all(builds.map((b) => esbuild.build({ ...common, ...b })));
}
