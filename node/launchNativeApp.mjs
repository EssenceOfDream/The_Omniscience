import path from 'node:path';
import { spawn } from 'node:child_process';
import listNativeApps from './listNativeApps.mjs';

export default async function (payload, context = {}) {
  const platform = typeof context === 'string'
    ? process.platform
    : context.platform ?? process.platform;
  if (platform !== 'win32') {
    throw new Error('Launching Windows apps is only supported on Windows');
  }
  const id = payload?.id;
  if (typeof id !== 'string') throw new Error('A Windows app id is required');

  const app = (await listNativeApps(context)).find((candidate) => candidate.id === id);
  if (!app) throw new Error('Windows app is no longer available');

  if (app.launchType === 'uwp') {
    throw new Error('Packaged applications must be activated by the Rust host');
  }

  const explorerPath = path.join(
    context.systemRoot ?? process.env.SystemRoot ?? 'C:\\Windows',
    'explorer.exe',
  );
  const spawnProcess = context.spawn ?? spawn;
  await new Promise((resolve, reject) => {
    const child = spawnProcess(explorerPath, [app.launchTarget], {
      detached: true,
      stdio: 'ignore',
      windowsHide: false,
    });
    child.once('error', reject);
    child.once('spawn', () => {
      child.unref();
      resolve();
    });
  });
  return { opened: true };
}