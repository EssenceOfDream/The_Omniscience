import path from 'node:path';

export default function(projectRoot, extensionId, category = 'extensions') {
  if (category !== 'extensions' && category !== 'componentextensions') {
    throw new Error('Invalid extension category');
  }
  if (typeof extensionId !== 'string'
    || !extensionId
    || path.basename(extensionId) !== extensionId
    || extensionId.startsWith('.')
    || /[<>:"/\\|?*\u0000-\u001f]/.test(extensionId)) {
    throw new Error('Invalid extension id');
  }
  return path.join(projectRoot, category, extensionId);
}