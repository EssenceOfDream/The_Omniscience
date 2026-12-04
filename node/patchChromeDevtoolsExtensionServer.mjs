export default function patchChromeDevtoolsExtensionServer(source) {
  const field = '    inspectedTabId;';
  const patchedField = '    inspectedTabId = null;';
  if (!source.includes(patchedField)) {
    if (source.split(field).length - 1 !== 1) {
      throw new Error('Could not initialize the DevTools inspected tab ID');
    }
    source = source.replace(field, patchedField);
  }

  const initialization = `        const existingTabId = window.DevToolsAPI?.getInspectedTabId?.();
        if (existingTabId) {`;
  const patchedInitialization = `        const existingTabId = window.__OMNI_DEVTOOLS_INSPECTED_TAB_ID__
            ?? window.DevToolsAPI?.getInspectedTabId?.()
            ?? null;
        if (existingTabId !== null) {`;
  if (!source.includes(patchedInitialization)) {
    if (source.split(initialization).length - 1 !== 1) {
      throw new Error('Could not initialize the DevTools inspected tab ID');
    }
    source = source.replace(initialization, patchedInitialization);
  }

  return source;
}
