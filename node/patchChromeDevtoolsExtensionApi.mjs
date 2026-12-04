export default function patchChromeDevtoolsExtensionApi(source) {
  const variants = [
    { indent: '    ', bodyIndent: '        ' },
    { indent: '  ', bodyIndent: '    ' },
  ].map(({ indent, bodyIndent }) => ({
    original: `${indent}function getTabId() {\n${bodyIndent}return inspectedTabId;\n${indent}}`,
    patched: [
      `${indent}function getTabId() {`,
      `${bodyIndent}if (inspectedTabId !== null && inspectedTabId !== undefined) {`,
      `${bodyIndent}    return inspectedTabId;`,
      `${bodyIndent}}`,
      `${bodyIndent}const fallbackTabId = globalThis.__OMNI_DEVTOOLS_INSPECTED_TAB_ID__;`,
      `${bodyIndent}if (fallbackTabId === null || fallbackTabId === undefined) {`,
      `${bodyIndent}    return null;`,
      `${bodyIndent}}`,
      `${bodyIndent}const numericTabId = Number(fallbackTabId);`,
      `${bodyIndent}return Number.isSafeInteger(numericTabId) && numericTabId >= 0 ? numericTabId : null;`,
      `${indent}}`,
    ].join('\n'),
  }));
  if (variants.some(({ patched }) => source.includes(patched))) return source;
  const matches = variants.filter(({ original }) => source.includes(original));
  if (matches.length !== 1) {
    throw new Error('Could not add the inspected tab ID fallback to the DevTools extension API');
  }
  return source.replace(matches[0].original, matches[0].patched);
}
