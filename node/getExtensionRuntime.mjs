import { createHash } from 'node:crypto';
import { readdir } from 'node:fs/promises';
import path from 'node:path';
import loadExtension from './loadExtension.mjs';

function extensionResourceBaseUrl(baseUrl, extensionId) {
  const url = new URL(baseUrl);
  const hostId = createHash('sha256').update(extensionId).digest('hex').slice(0, 20);
  url.hostname = `ext-${hostId}.localhost`;
  return url.origin;
}

export default async function(projectRoot, resourceBaseUrl) {
  const extensions = [];
  const ids = new Set();
  for (const category of ['extensions', 'componentextensions']) {
    const root = path.join(projectRoot, category);
    let entries;
    try {
      entries = await readdir(root, { withFileTypes: true });
    } catch (error) {
      if (error.code === 'ENOENT') continue;
      throw error;
    }

    for (const entry of entries) {
      if (!entry.isDirectory() || entry.name.startsWith('.')) continue;
      try {
        const extension = await loadExtension(
          projectRoot,
          entry.name,
          { includeSources: true, category },
        );
        if (ids.has(extension.id)) {
          throw new Error(`Duplicate extension id ${extension.id}`);
        }
        ids.add(extension.id);
        if (resourceBaseUrl) {
          extension.resourceBaseUrl = extensionResourceBaseUrl(resourceBaseUrl, extension.id);
        }
        extensions.push(extension);
      } catch (error) {
        console.error(`[${category}] failed to load ${entry.name}:`, error);
      }
    }
  }
  return extensions.sort((left, right) => left.title.localeCompare(right.title));
}