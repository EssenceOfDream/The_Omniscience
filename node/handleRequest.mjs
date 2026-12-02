import getExtensionRuntime from './getExtensionRuntime.mjs';
import invokeComponentappIpc from './invokeComponentappIpc.mjs';
import setDesktopClipboard from './setDesktopClipboard.mjs';
import getDesktopClipboard from './getDesktopClipboard.mjs';
import pasteDesktopClipboard from './pasteDesktopClipboard.mjs';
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
    return getExtensionRuntime(projectRoot, context?.fileServerUrl);
  }
  if (request?.method === 'componentapp-ipc') {
    return invokeComponentappIpc(request.payload, context);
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