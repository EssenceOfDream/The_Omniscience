export default function patchChromeDevtoolsExtensionApi(source) {
  const original = `    function getTabId() {
        return inspectedTabId;
    }`;
  const patched = `    function getTabId() {
        if (inspectedTabId !== null && inspectedTabId !== undefined) {
            return inspectedTabId;
        }
        const fallbackTabId = globalThis.__OMNI_DEVTOOLS_INSPECTED_TAB_ID__;
        if (fallbackTabId === null || fallbackTabId === undefined) {
            return null;
        }
        const numericTabId = Number(fallbackTabId);
        return Number.isSafeInteger(numericTabId) && numericTabId >= 0 ? numericTabId : null;
    }`;
  if (source.includes(patched)) return source;
  if (source.split(original).length - 1 !== 1) {
    throw new Error('Could not add the inspected tab ID fallback to the DevTools extension API');
  }
  return source.replace(original, patched);
}
