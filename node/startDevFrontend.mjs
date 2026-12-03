import { spawn } from 'node:child_process';
import path from 'node:path';
import process from 'node:process';
import { fileURLToPath } from 'node:url';

const projectRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const viteCli = path.join(projectRoot, 'node_modules', 'vite', 'bin', 'vite.js');
const port = Number(process.env.OMNISCIENCE_DEV_PORT);
let stopping = false;
let buildProcess = null;
let vite = null;

if (!Number.isInteger(port) || port < 1 || port > 65535) {
  throw new Error('OMNISCIENCE_DEV_PORT must be set to a valid TCP port.');
}

function runNode(args) {
  return new Promise((resolve, reject) => {
    const child = spawn(process.execPath, args, {
      cwd: projectRoot,
      env: { ...process.env, OMNISCIENCE_DEV_SERVER: '1' },
      stdio: 'inherit',
    });
    buildProcess = child;
    child.once('error', reject);
    child.once('exit', (code, signal) => {
      buildProcess = null;
      if (code === 0) resolve();
      else reject(new Error(`Command failed (${signal || `exit ${code}`}).`));
    });
  });
}

function stopChildren(signal) {
  if (vite && !vite.killed) vite.kill(signal);
  if (buildProcess && !buildProcess.killed) buildProcess.kill(signal);
}

for (const signal of ['SIGINT', 'SIGTERM']) {
  process.on(signal, () => {
    stopping = true;
    stopChildren(signal);
  });
}

try {
  await runNode(['node/build-project.mjs']);
  if (!stopping) {
    vite = spawn(process.execPath, [
      viteCli,
      '--host',
      '127.0.0.1',
      '--port',
      String(port),
      '--strictPort',
    ], {
      cwd: projectRoot,
      env: process.env,
      stdio: 'inherit',
    });

    await new Promise((resolve, reject) => {
      vite.once('error', reject);
      vite.once('exit', (code, signal) => {
        if (stopping) resolve();
        else reject(new Error(`Vite exited (${signal || `exit ${code}`}).`));
      });
    });
  }
} catch (error) {
  stopChildren();
  throw error;
}
