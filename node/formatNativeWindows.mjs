import mapNativeWindow from './mapNativeWindow.mjs';
import getWindowsIcons from './getWindowsIcons.mjs';

export default async function (windows, hidden, context) {
  const selectedWindows = hidden
    ? windows.filter((window) => window.taskbarHidden === true)
    : windows.filter((window) => window.visible === true && window.taskbarHidden !== true);
  const icons = await getWindowsIcons(selectedWindows
    .filter((window) => typeof window.imagePath === 'string' && window.imagePath)
    .map((window) => ({ id: String(window.id), path: window.imagePath })), context);
  const mappedWindows = selectedWindows.map((window) => {
    const mapped = mapNativeWindow(window, icons.get(String(window.id)) || null);
    if (hidden) return mapped;
    return {
      ...mapped,
      x: window.x,
      y: window.y,
      width: window.width,
      height: window.height,
    };
  });

  return mappedWindows.sort((left, right) =>
    (hidden ? 0 : Number(right.focused) - Number(left.focused))
    || (left.processName || left.title).localeCompare(right.processName || right.title)
    || left.title.localeCompare(right.title));
}
