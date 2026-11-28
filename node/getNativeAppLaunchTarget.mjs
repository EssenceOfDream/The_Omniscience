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
  if (!app || app.launchType !== 'uwp') {
    throw new Error('Windows app is no longer available');
  }
  return app.launchTarget;
}
