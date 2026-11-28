import validateExistingPaths from './validateExistingPaths.mjs';
import { state } from './state.mjs';

export default async function (payload, mode) {
  const paths = await validateExistingPaths(payload?.paths);
  state.desktopClipboardPaths = paths;
  state.desktopCutPaths = mode === 'cut' ? paths : [];
  return { success: true, count: paths.length, cutPaths: [...state.desktopCutPaths] };
}