import getExtensionRuntime from './getExtensionRuntime.mjs';
import getDevtoolsTarget from './devtoolsTarget.mjs';
import extensionDirectory from './extensionDirectory.mjs';
import invokeComponentappIpc from './invokeComponentappIpc.mjs';
import readExtensionFile from './readExtensionFile.mjs';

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
  if (request?.method === 'get-devtools-target') {
    return getDevtoolsTarget(request.payload?.port, request.payload?.targetUrl);
  }
  if (request?.method === 'get-extension-resource') {
    const { directoryName, category, path: resourcePath } = request.payload ?? {};
    const directory = extensionDirectory(projectRoot, directoryName, category);
    return readExtensionFile(directory, resourcePath);
  }
  if (request?.method === 'componentapp-ipc') {
    return invokeComponentappIpc(request.payload, context);
  }
  throw new Error(`Unknown Node.js sidecar method: ${request?.method}`);
}