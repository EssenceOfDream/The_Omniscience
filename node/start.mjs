import { spawn, spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { createInterface } from 'node:readline/promises';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const projectRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const defaultFrontendRoot = 'C:\\src\\devtools-frontend';
const configuredFrontendRoot = process.env.CHROME_DEVTOOLS_FRONTEND_ROOT;
const startupMarker = '--omniscience-internal-start';
const tauriArgs = process.argv.slice(2).filter((argument) => argument !== startupMarker);
const frontendRoot = configuredFrontendRoot
  || (process.platform === 'win32'
    && existsSync(path.join(defaultFrontendRoot, 'package.json'))
    ? defaultFrontendRoot
    : null);
const prompt = createInterface({ input: process.stdin, output: process.stdout });
let rebuildFrontend;

try {
  while (rebuildFrontend === undefined) {
    const answer = (await prompt.question('Перекомпилировать DevTools? [Y/n] ')).trim().toLowerCase();
    if (answer === '' || answer === 'y' || answer === 'yes') {
      rebuildFrontend = true;
    } else if (answer === 'n' || answer === 'no') {
      rebuildFrontend = false;
    } else {
      console.log('Введите Y или n.');
    }
  }
} finally {
  prompt.close();
}

if (rebuildFrontend) {
  if (!frontendRoot) {
    throw new Error(
      'DevTools checkout not found. Set CHROME_DEVTOOLS_FRONTEND_ROOT or choose n to use existing files.',
    );
  }
  process.env.CHROME_DEVTOOLS_FRONTEND_ROOT = frontendRoot;
  const build = spawnSync(
    process.execPath,
    [path.join(projectRoot, 'node', 'buildChromeDevtools.mjs'), '--rebuild'],
    { cwd: projectRoot, env: process.env, stdio: 'inherit' },
  );
  if (build.error) throw build.error;
  if (build.status !== 0) {
    throw new Error(`Chrome DevTools frontend rebuild failed with exit code ${build.status}`);
  }
} else {
  console.log('[devtools] keeping existing frontend files');
}

process.env.OMNISCIENCE_DEVTOOLS_FRONTEND_PREPARED = '1';
const tauri = spawn(
  process.execPath,
  [path.join(projectRoot, 'node', 'tauri.mjs'), 'dev', ...tauriArgs],
  { cwd: projectRoot, env: process.env, stdio: 'inherit' },
);
const exitCode = await new Promise((resolve, reject) => {
  tauri.once('error', reject);
  tauri.once('exit', (code) => resolve(code));
});

process.exitCode = exitCode ?? 1;
