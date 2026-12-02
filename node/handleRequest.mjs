import getExtensionRuntime from './getExtensionRuntime.mjs';
import invokeComponentappIpc from './invokeComponentappIpc.mjs';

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
  throw new Error(`Unknown Node.js sidecar method: ${request?.method}`);
}