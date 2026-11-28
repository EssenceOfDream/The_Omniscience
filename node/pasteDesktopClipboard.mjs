import path from 'node:path';
import { constants as fsConstants } from 'node:fs';
import { lstat, copyFile, cp, rename, rm } from 'node:fs/promises';
import isPathInside from './isPathInside.mjs';
import getDesktopClipboard from './getDesktopClipboard.mjs';
import validatePasteDestination from './validatePasteDestination.mjs';
import { state } from './state.mjs';

export default async function (payload, clipboardOverride) {
  const directory = await validatePasteDestination(payload);
  let clipboard;
  if (clipboardOverride === undefined) {
    clipboard = await getDesktopClipboard();
  } else {
    if (!clipboardOverride
      || !Array.isArray(clipboardOverride.paths)
      || clipboardOverride.paths.some((source) => typeof source !== 'string')
      || typeof clipboardOverride.isCut !== 'boolean') {
      throw new Error('Invalid Windows file clipboard snapshot');
    }
    state.desktopClipboardPaths = [...clipboardOverride.paths];
    state.desktopCutPaths = clipboardOverride.isCut ? [...state.desktopClipboardPaths] : [];
    clipboard = clipboardOverride;
  }
  const clipboardPaths = clipboard.paths;
  const isCut = clipboard.isCut;
  if (clipboardPaths.length === 0) return { success: false, error: 'empty_clipboard', results: [] };
  const results = [];
  for (const source of clipboardPaths) {
    const destination = path.join(directory, path.basename(source));
    try {
      if (path.dirname(source) === directory) {
        throw new Error('Source and destination are the same directory');
      }
      const sourceInfo = await lstat(source);
      if (sourceInfo.isDirectory() && isPathInside(directory, source)) {
        throw new Error('A directory cannot be pasted into itself');
      }
      try {
        await lstat(destination);
        throw Object.assign(new Error('Destination already exists'), { code: 'EEXIST' });
      } catch (error) {
        if (error.code !== 'ENOENT') throw error;
      }
      if (isCut) {
        try {
          await rename(source, destination);
        } catch (error) {
          if (error.code !== 'EXDEV') throw error;
          await cp(source, destination, { recursive: true, errorOnExist: true, force: false });
          await rm(source, { recursive: true, force: false });
        }
      } else {
        if (sourceInfo.isDirectory()) {
          await cp(source, destination, { recursive: true, errorOnExist: true, force: false });
        } else {
          await copyFile(source, destination, fsConstants.COPYFILE_EXCL);
        }
      }
      results.push({ source, destination, success: true });
    } catch (error) {
      results.push({ source, destination, success: false, error: error.message });
    }
  }

  if (isCut && results.some((result) => result.success)) {
    const failedSources = new Set(results.filter((result) => !result.success).map((result) => result.source));
    state.desktopClipboardPaths = clipboardPaths.filter((source) => failedSources.has(source));
    state.desktopCutPaths = [...state.desktopClipboardPaths];
  }
  return {
    success: results.every((result) => result.success),
    results,
    cutPaths: [...state.desktopCutPaths],
  };
}