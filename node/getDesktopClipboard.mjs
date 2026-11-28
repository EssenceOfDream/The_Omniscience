import { state } from './state.mjs';

export default async function () {
  return { paths: [...state.desktopClipboardPaths], isCut: state.desktopCutPaths.length > 0 };
}