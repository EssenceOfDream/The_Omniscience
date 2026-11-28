import { stat } from 'node:fs/promises';
import absoluteDirectory from './absoluteDirectory.mjs';

export default async function (payload) {
  const directory = absoluteDirectory({ path: payload?.dir });
  if (!(await stat(directory)).isDirectory()) throw new Error('Paste destination is not a directory');
  return directory;
}
