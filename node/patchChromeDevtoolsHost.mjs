export default function patchChromeDevtoolsHost(hostStub) {
  const patches = [
    [
      /^( {2,4})setInjectedScriptForOrigin\([^)]*\) \{[\s\S]*?^\1\}[ \t]*$/m,
      `    setInjectedScriptForOrigin(origin, script) {
        const scripts = globalThis.__OMNI_DEVTOOLS_INJECTED_APIS__
          || (globalThis.__OMNI_DEVTOOLS_INJECTED_APIS__ = {});
        scripts[origin] = script;
        if (globalThis.__OMNI_DEVTOOLS_INJECTION_LISTENER__) return;
        globalThis.__OMNI_DEVTOOLS_INJECTION_LISTENER__ = true;
        let nextInjectedScriptId = 0;
        globalThis.addEventListener('message', event => {
          const message = event.data;
          if (message?.type !== '__omniscience_devtools_extension_ready__'
              || event.origin !== message.origin || typeof message.origin !== 'string') return;
          const frame = [...document.querySelectorAll('iframe[data-devtools-extension]')].find(candidate => {
            try {
              return candidate.contentWindow === event.source
                && new URL(candidate.src).origin === event.origin;
            } catch {
              return false;
            }
          });
          const injectedAPI = scripts[message.origin];
          if (!frame) {
            console.error('[devtools extensions] could not find iframe for', message.origin);
            return;
          }
          if (typeof injectedAPI !== 'string') {
            console.error('[devtools extensions] API is not registered for', message.origin);
            return;
          }
          const inspectedTabId = globalThis.__OMNI_DEVTOOLS_INSPECTED_TAB_ID__;
          if (inspectedTabId !== null && inspectedTabId !== undefined
              && typeof globalThis.DevToolsAPI?.setInspectedTabId === 'function') {
            globalThis.DevToolsAPI.setInspectedTabId(String(inspectedTabId));
            console.info('[devtools extensions] inspected tab id set before extension API delivery:', inspectedTabId);
          }
          event.source.postMessage({
            type: '__omniscience_devtools_extension_api__',
            origin: message.origin,
            script: injectedAPI,
            injectedScriptId: ++nextInjectedScriptId,
          }, event.origin);
          console.info('[devtools extensions] API delivered to', message.origin);
        });
    }`,
    ],
    [
      /^( {2,4})setAddExtensionCallback\([^)]*\) \{[\s\S]*?^\1\}[ \t]*$/m,
      `    setAddExtensionCallback(callback) {
        globalThis.__OMNI_DEVTOOLS_EXTENSION_BRIDGE_VERSION__ = 7;
        const descriptors = globalThis.__OMNI_DEVTOOLS_EXTENSION_DESCRIPTORS__ || [];
        console.info('[devtools extensions] registering descriptors:', descriptors.length);
        for (const descriptor of descriptors) {
          const result = callback(descriptor);
          console.info(
            '[devtools extensions] descriptor result:',
            descriptor.name,
            descriptor.startPage,
            result === true ? 'accepted' : 'deferred',
          );
        }
    }`,
    ],
    [
      /^( {2,4})async initialTargetId\(\) \{[\s\S]*?^\1\}[ \t]*$/m,
      `    async initialTargetId() {
        const inspectedTabId = globalThis.__OMNI_DEVTOOLS_INSPECTED_TAB_ID__;
        if (inspectedTabId !== null && inspectedTabId !== undefined) {
          const setInspectedTabId = () => {
            if (typeof globalThis.DevToolsAPI?.setInspectedTabId !== 'function') return false;
            globalThis.DevToolsAPI.setInspectedTabId(String(inspectedTabId));
            console.info('[devtools extensions] inspected tab id set:', inspectedTabId);
            return true;
          };
          if (!setInspectedTabId()) {
            globalThis.addEventListener('load', () => {
              if (!setInspectedTabId()) {
                console.error('[devtools extensions] DevToolsAPI.setInspectedTabId is unavailable');
              }
            }, { once: true });
          }
        }
        return globalThis.__OMNI_DEVTOOLS_CDP_TARGET_ID__ ?? null;
    }`,
    ],
  ];
  let patched = hostStub;
  for (const [pattern, replacement] of patches) {
    if (patched.includes(replacement)) continue;
    const matches = patched.match(new RegExp(pattern.source, `${pattern.flags}g`)) || [];
    if (matches.length !== 1) {
      throw new Error('Could not patch hosted DevTools extension support');
    }
    const indentation = matches[0].match(/^ */)[0];
    const bodyIndent = indentation.length === 2 ? 2 : 4;
    const indentedReplacement = replacement.replace(/^ */gm, (spaces) => {
      if (spaces.length <= 4) {
        return ' '.repeat(spaces.length - 4 + indentation.length);
      }
      return ' '.repeat(indentation.length + bodyIndent + spaces.length - 8);
    });
    patched = patched.replace(pattern, indentedReplacement);
  }
  return patched;
}
