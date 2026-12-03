import { existsSync } from 'node:fs';
import { cp, mkdir, rm } from 'node:fs/promises';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const projectRoot = path.resolve(scriptDir, '..');
const buildDir = path.join(projectRoot, 'node_modules', '.cache', 'project-assets');

global.paths = {
  projectRoot,
  srcDir: path.join(projectRoot, 'src'),
  publicDir: path.join(projectRoot, 'public'),
  distDir: buildDir,
  componentappsDir: path.join(projectRoot, 'componentapps'),
  componentextensionsDir: path.join(projectRoot, 'componentextensions'),
  webappsDir: path.join(projectRoot, 'webapps'),
};

const buildModule = await import(pathToFileURL(path.join(projectRoot, 'main', 'vite_build.js')));
await buildModule.default();

if (process.env.CHROME_DEVTOOLS_FRONTEND_ROOT
  && process.env.OMNISCIENCE_DEVTOOLS_FRONTEND_PREPARED !== '1') {
  await import('./buildChromeDevtools.mjs');
}

await cp(path.join(projectRoot, 'extensions'), path.join(buildDir, 'extensions'), {
  recursive: true,
  force: true,
});

const publicAssets = path.join(projectRoot, 'public', 'omniscience');
const bundledAssets = path.join(projectRoot, 'dist', 'omniscience');
const outputRoots = process.env.OMNISCIENCE_DEV_SERVER === '1'
  ? [publicAssets]
  : [publicAssets, bundledAssets];
await Promise.all(outputRoots.map((root) => mkdir(root, { recursive: true })));
for (const root of outputRoots) {
  await Promise.all(['extensions', 'componentextensions'].map((category) =>
    rm(path.join(root, category), { recursive: true, force: true })));
}
const backgroundPage = path.join(scriptDir, 'extension-background.html');
await Promise.all(outputRoots.map((root) =>
  cp(backgroundPage, path.join(root, 'extension-background.html'), { force: true })));
for (const directory of [
  'assets',
  'componentapps',
  'componentextensions',
  'webapps',
  'extensions',
  'images',
  'libs',
  'styles',
]) {
  const source = path.join(buildDir, directory);
  if (!existsSync(source)) continue;
  await Promise.all(outputRoots.map((root) =>
    cp(source, path.join(root, directory), { recursive: true, force: true })));
}
