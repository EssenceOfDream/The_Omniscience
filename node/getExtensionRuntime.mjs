import { readdir } from 'node:fs/promises';
import path from 'node:path';
import loadExtension from './loadExtension.mjs';

export default async function(projectRoot, resourceBaseUrl) {
  const root = path.join(projectRoot, 'extensions');
  let entries;
  try {
    entries = await readdir(root, { withFileTypes: true });
  } catch (error) {
    if (error.code === 'ENOENT') return [];
    throw error;
  }

  const extensions = [];
  for (const entry of entries) {
    if (!entry.isDirectory() || entry.name.startsWith('.')) continue;
    try {
      const extension = await loadExtension(
        projectRoot,
        entry.name,
        { includeSources: true },
      );
      if (resourceBaseUrl) {
        extension.resourceBaseUrl = resourceBaseUrl.replace(/\/+$/, '');
      }
      extensions.push(extension);
    } catch (error) {
      console.error(`[extensions] failed to load ${entry.name}:`, error);
    }
  }
  return extensions.sort((left, right) => left.title.localeCompare(right.title));
}