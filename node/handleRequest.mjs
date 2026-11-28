import path from 'node:path';
import getExtensionRuntime from './getExtensionRuntime.mjs';
import listNativeApps from './listNativeApps.mjs';
import launchNativeApp from './launchNativeApp.mjs';
import getNativeAppLaunchTarget from './getNativeAppLaunchTarget.mjs';
import invokeComponentappIpc from './invokeComponentappIpc.mjs';
import formatNativeWindows from './formatNativeWindows.mjs';
import setDesktopClipboard from './setDesktopClipboard.mjs';
import getDesktopClipboard from './getDesktopClipboard.mjs';
import pasteDesktopClipboard from './pasteDesktopClipboard.mjs';
import getWindowsIcons from './getWindowsIcons.mjs';
import validatePasteDestination from './validatePasteDestination.mjs';
import validateExistingPaths from './validateExistingPaths.mjs';
import { state } from './state.mjs';

export default async function (request, context) {
  const projectRoot = typeof context === 'string' ? context : context.projectRoot;
  if (request?.method === 'health') {
    return {
      nodeVersion: process.version,
      platform: process.platform,
      projectRoot,
      fileServerUrl: typeof context === 'string' ? null : context.fileServerUrl,
    };
  }
  if (request?.method === 'get-extension-runtime') {
    return getExtensionRuntime(projectRoot);
  }
  if (request?.method === 'componentapp-ipc') {
    return invokeComponentappIpc(request.payload, context);
  }
  if (request?.method === 'list-native-apps') {
    const apps = await listNativeApps(context);
    return apps.map(({ id, name, launchType, icon }) => ({
      id,
      name,
      title: name,
      category: 'native',
      entryPoint: null,
      launchable: true,
      launchType,
      icon,
    }));
  }
  if (request?.method === 'launch-native-app') {
    return launchNativeApp(request.payload, context);
  }
  if (request?.method === 'get-native-app-launch-target') {
    return getNativeAppLaunchTarget(request.payload, context);
  }
  if (request?.method === 'get-windows-file-icons') {
    const requests = request.payload?.requests;
    if (!Array.isArray(requests)
      || requests.some((entry) => !entry
        || typeof entry.id !== 'string'
        || typeof entry.path !== 'string'
        || entry.id !== entry.path
        || !path.isAbsolute(entry.path))) {
      throw new Error('Windows icon requests must contain absolute paths');
    }
    return Object.fromEntries(await getWindowsIcons(requests, context));
  }
  if (request?.method === 'format-native-windows') {
    const windows = request.payload?.windows;
    if ((context.platform ?? process.platform) !== 'win32') {
      throw new Error('The hidden-windows panel is only supported on Windows');
    }
    if (!Array.isArray(windows) || typeof request.payload.hidden !== 'boolean') {
      throw new Error('Native window formatting requires a window list and visibility mode');
    }
    return formatNativeWindows(windows, request.payload.hidden, context);
  }
  if (request?.method === 'copy-files' || request?.method === 'cut-files') {
    return setDesktopClipboard(
      request.payload,
      request.method === 'cut-files' ? 'cut' : 'copy',
    );
  }
  if (request?.method === 'paste-files') {
    return pasteDesktopClipboard(request.payload);
  }
  if (request?.method === 'paste-files-with-clipboard') {
    return pasteDesktopClipboard(request.payload, request.payload?.clipboard);
  }
  if (request?.method === 'validate-paste-destination') {
    await validatePasteDestination(request.payload);
    return true;
  }
  if (request?.method === 'validate-file-clipboard-paths') {
    return validateExistingPaths(request.payload?.paths);
  }
  if (request?.method === 'get-cut-paths') {
    await getDesktopClipboard();
    return [...state.desktopCutPaths];
  }
  if (request?.method === 'clear-cut') {
    await getDesktopClipboard();
    state.desktopCutPaths = [];
    return { success: true };
  }
  throw new Error(`Unknown Node.js sidecar method: ${request?.method}`);
}