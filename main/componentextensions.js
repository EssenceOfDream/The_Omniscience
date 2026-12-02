import fs from 'node:fs';
import path from 'node:path';

export function listComponentExtensionSources(projectRoot) {
  const root = path.join(projectRoot, 'componentextensions');
  if (!fs.existsSync(root)) return [];

  return fs.readdirSync(root, { withFileTypes: true })
    .filter((entry) => entry.isDirectory()
      && !entry.name.startsWith('.')
      && !entry.name.startsWith('PASTE ')
      && fs.existsSync(path.join(root, entry.name, 'manifest.json')))
    .map((entry) => ({
      name: entry.name,
      sources: [{ directory: path.join(root, entry.name), priority: 1 }],
    }));
}
