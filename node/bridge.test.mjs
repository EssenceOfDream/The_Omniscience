import test from 'node:test';
import assert from 'node:assert/strict';
import { createServer } from 'node:net';
import { createServer as createHttpServer } from 'node:http';
import { mkdtemp, mkdir, readFile, rm, stat, writeFile } from 'node:fs/promises';
import vm from 'node:vm';
import os from 'node:os';
import path from 'node:path';
import { WebSocket } from 'ws';
import { handleRequest, startFileServer } from './bridge.mjs';
import getExtensionRuntime from './getExtensionRuntime.mjs';
import getDevtoolsTarget, { resolveDevtoolsTarget } from './devtoolsTarget.mjs';
import loadExtension from './loadExtension.mjs';
import patchChromeDevtoolsCsp from './patchChromeDevtoolsCsp.mjs';
import patchChromeDevtoolsExtensionApi from './patchChromeDevtoolsExtensionApi.mjs';
import patchChromeDevtoolsExtensionServer from './patchChromeDevtoolsExtensionServer.mjs';
import patchChromeDevtoolsHost from './patchChromeDevtoolsHost.mjs';
import { getOmniscienceProcessTerminationOrder } from './terminateOmniscienceProcesses.mjs';
import { resolveSettingValues } from '../src/componentextensions/shared/settingValues.js';
import { zipAndSplit } from '../componentapps/omni-archiver/zip.js';
import buildComponentApps from '../main/vite_build.js';
import { resolveForDisplay } from '../src/viewRuntime/paths.js';
import shortcutFromKeyboardEvent from '../componentapps/desktop/components/FileView/shortcutFromKeyboardEvent.mjs';

function readyTauriInternals() {
  return {
    invoke() {},
    transformCallback() {},
  };
}

test('selects Omniscience processes and their children without stopping unrelated apps', () => {
  const processes = [{
    pid: 100,
    parentPid: 1,
    name: 'node.exe',
    commandLine: 'node node/tauri.mjs dev',
  }, {
    pid: 98,
    parentPid: 1,
    name: 'node.exe',
    commandLine: 'node "C:\\Other Copy\\node\\tauri.mjs" dev',
  }, {
    pid: 99,
    parentPid: 100,
    name: 'node.exe',
    commandLine: 'node node_modules/@tauri-apps/cli/tauri.js dev',
  }, {
    pid: 101,
    parentPid: 99,
    name: 'The_Omniscience.exe',
    commandLine: '"C:\\Apps\\The_Omniscience.exe"',
  }, {
    pid: 102,
    parentPid: 101,
    name: 'node.exe',
    commandLine: 'node node-bridge.mjs',
  }, {
    pid: 90,
    parentPid: 1,
    name: 'node.exe',
    commandLine: 'node node/start.mjs --omniscience-internal-start',
  }, {
    pid: 91,
    parentPid: 1,
    name: 'node.exe',
    commandLine: 'node node/start.mjs',
  }, {
    pid: 92,
    parentPid: 90,
    name: 'node.exe',
    commandLine: 'node node/tauri.mjs dev',
  }, {
    pid: 201,
    parentPid: 99,
    name: 'node.exe',
    commandLine: 'node node/startDevFrontend.mjs',
  }, {
    pid: 202,
    parentPid: 201,
    name: 'node.exe',
    commandLine: 'node vite.js',
  }, {
    pid: 301,
    parentPid: 1,
    name: 'node.exe',
    commandLine: 'node unrelated-project/devServer.mjs',
  }];

  const order = getOmniscienceProcessTerminationOrder(processes, 999).map(({ pid }) => pid);
  assert.deepEqual([...order].sort((left, right) => left - right), [90, 92, 98, 99, 100, 101, 102, 201, 202]);
  assert.ok(!order.includes(91));
  for (const [child, parent] of [[92, 90], [99, 100], [101, 99], [102, 101], [201, 99], [202, 201]]) {
    assert.ok(order.indexOf(child) < order.indexOf(parent));
  }
});

test('does not stop the current launcher or its ancestors', () => {
  const processes = [{
    pid: 10,
    parentPid: 1,
    name: 'node.exe',
    commandLine: 'node node/start.mjs --omniscience-internal-start',
  }, {
    pid: 11,
    parentPid: 10,
    name: 'node.exe',
    commandLine: 'node node/tauri.mjs dev',
  }, {
    pid: 12,
    parentPid: 11,
    name: 'node.exe',
    commandLine: 'node node/startDevFrontend.mjs',
  }];

  assert.deepEqual(getOmniscienceProcessTerminationOrder(processes, 11), []);
});

test('resolves only a unique loopback WebView2 DevTools target', () => {
  const target = {
    type: 'page',
    id: 'target-id',
    url: 'http://tauri.localhost/componentapps/example/index.html',
    webSocketDebuggerUrl: 'ws://127.0.0.1:9222/devtools/page/target-id',
  };
  assert.deepEqual(resolveDevtoolsTarget([target], target.url, 9222), {
    id: 'target-id',
    websocketPath: '127.0.0.1:9222/devtools/page/target-id',
  });
  assert.throws(() => resolveDevtoolsTarget([], target.url, 9222), /Could not find/);
  assert.throws(() => resolveDevtoolsTarget([target, target], target.url, 9222), /Multiple/);
  assert.throws(() => resolveDevtoolsTarget([{
    ...target,
    webSocketDebuggerUrl: 'ws://192.0.2.1:9222/devtools/page/target-id',
  }], target.url, 9222), /unsafe/);
});

test('patches hosted DevTools to register extension frames and injected APIs', async () => {
  const hostSources = await Promise.all([
    readFile(
    new URL('../public/omniscience/devtools-frontend/core/host/InspectorFrontendHostStub.js', import.meta.url),
    'utf8',
    ),
    readFile(
      new URL('../public/omniscience/devtools-frontend/core/host/host.js', import.meta.url),
      'utf8',
    ),
  ]);
  for (const hostSource of hostSources) {
    const patched = patchChromeDevtoolsHost(hostSource);
    assert.match(patched, /__OMNI_DEVTOOLS_EXTENSION_DESCRIPTORS__/);
    assert.match(patched, /__OMNI_DEVTOOLS_CDP_TARGET_ID__/);
    assert.match(patched, /__omniscience_devtools_extension_api__/);
    assert.match(patched, /registering descriptors:/);
    assert.match(patched, /descriptor result:/);
    assert.match(patched, /descriptor\.startPage/);
    assert.match(patched, /__OMNI_DEVTOOLS_EXTENSION_BRIDGE_VERSION__ = 7/);
    assert.match(patched, /injectedScriptId: \+\+nextInjectedScriptId/);
    const inspectedTabReady = patched.indexOf(
      'inspected tab id set before extension API delivery:',
    );
    const extensionApiDelivery = patched.indexOf(
      "type: '__omniscience_devtools_extension_api__'",
    );
    assert.ok(inspectedTabReady >= 0 && inspectedTabReady < extensionApiDelivery);
    assert.match(patched, /inspected tab id set:/);
    assert.match(patched, /DevToolsAPI\.setInspectedTabId is unavailable/);
    assert.equal(patchChromeDevtoolsHost(patched), patched);
  }
});

test('initializes the inspected tab ID before registering DevTools extensions', async () => {
  const source = await readFile(
    new URL(
      '../public/omniscience/devtools-frontend/panels/common/ExtensionServer.js',
      import.meta.url,
    ),
    'utf8',
  );
  const patched = patchChromeDevtoolsExtensionServer(source);
  assert.match(patched, /inspectedTabId = null;/);
  assert.match(patched, /window\.__OMNI_DEVTOOLS_INSPECTED_TAB_ID__\s*\?\?/);
  assert.match(patched, /if \(existingTabId !== null\)/);
  assert.equal(patchChromeDevtoolsExtensionServer(patched), patched);
});

test('uses the live inspected tab ID when the DevTools extension API captured null', async () => {
  for (const file of ['ExtensionAPI.js', 'extensions.js']) {
    const source = await readFile(
      new URL(`../public/omniscience/devtools-frontend/models/extensions/${file}`, import.meta.url),
      'utf8',
    );
    const patched = patchChromeDevtoolsExtensionApi(source);
    const getTabIdStart = patched.indexOf('function getTabId() {');
    assert.ok(getTabIdStart >= 0, `${file} should contain getTabId`);
    const lineStart = patched.lastIndexOf('\n', getTabIdStart) + 1;
    const indent = patched.slice(lineStart, getTabIdStart);
    const close = patched.indexOf(`\n${indent}}`, getTabIdStart);
    assert.ok(close >= 0, `${file} should close getTabId`);
    const getTabIdSource = patched.slice(getTabIdStart, close + indent.length + 2);
    assert.equal(patchChromeDevtoolsExtensionApi(patched), patched);

    const getTabId = (capturedTabId, hostTabId) => vm.runInNewContext(
      `(function(inspectedTabId) { ${getTabIdSource}; return getTabId; })(${JSON.stringify(capturedTabId)})`,
      { __OMNI_DEVTOOLS_INSPECTED_TAB_ID__: hostTabId },
    );
    assert.equal(getTabId(null, '23')(), 23);
    assert.equal(getTabId(7, '23')(), 7);
    assert.equal(getTabId(null, 'not-a-tab')(), null);
  }
});

test('allows Tauri IPC in the standalone DevTools content security policy', () => {
  const html = `<meta http-equiv="Content-Security-Policy" content="connect-src data: https://chromeuxreport.googleapis.com 'self' devtools: ws://127.0.0.1:*;">`;
  const patched = patchChromeDevtoolsCsp(html);
  assert.match(patched, /connect-src[^"]*'self' http:\/\/ipc\.localhost devtools:/);
  assert.equal(patchChromeDevtoolsCsp(patched), patched);
  assert.throws(() => patchChromeDevtoolsCsp('<html></html>'), /content security policy/);
});

test('reads the selected target from the local WebView2 debugging endpoint', async () => {
  const target = {
    type: 'page',
    id: 'target-id',
    url: 'http://tauri.localhost/componentapps/example/index.html',
    webSocketDebuggerUrl: 'ws://127.0.0.1:0/devtools/page/target-id',
  };
  const server = createHttpServer((request, response) => {
    assert.equal(request.url, '/json/list');
    response.writeHead(200, { 'Content-Type': 'application/json' });
    response.end(JSON.stringify([{
      ...target,
      webSocketDebuggerUrl: `ws://127.0.0.1:${server.address().port}/devtools/page/target-id`,
    }]));
  });
  await new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(0, '127.0.0.1', resolve);
  });

  try {
    const port = server.address().port;
    assert.deepEqual(await getDevtoolsTarget(port, target.url), {
      id: target.id,
      websocketPath: `127.0.0.1:${port}/devtools/page/target-id`,
    });
  } finally {
    await new Promise((resolve, reject) => {
      server.close((error) => error ? reject(error) : resolve());
    });
  }
});

test('maps file-manager keyboard shortcuts without intercepting text editing', () => {
  assert.deepEqual(shortcutFromKeyboardEvent({ key: 'с', code: 'KeyC', ctrlKey: true }), {
    action: 'copy',
    shift: false,
  });
  assert.deepEqual(shortcutFromKeyboardEvent({ key: 'м', code: 'KeyV', ctrlKey: true }), {
    action: 'paste',
    shift: false,
  });
  assert.deepEqual(shortcutFromKeyboardEvent({ key: 'Delete', code: 'Delete', shiftKey: true }), {
    action: 'delete',
    shift: true,
  });
  assert.equal(shortcutFromKeyboardEvent({
    key: 'м',
    code: 'KeyV',
    ctrlKey: true,
    target: { tagName: 'INPUT' },
  }), null);
});

test('executes preload and content scripts from their generated entry functions', async () => {
  const runtimeTemplate = await readFile(
    new URL('../src-tauri/src/extension-runtime.js', import.meta.url),
    'utf8',
  );
  const extensions = [{
    id: 'runtime-test',
    targets: { webapps: true },
    preloads: [{ matches: ['<all_urls>'], css: [] }],
    contentScripts: [{
      matches: ['<all_urls>'],
      runAt: 'document_start',
      css: [],
    }],
  }];
  const executorLiteral = `[{
    preloads: [[function(chrome) { window.__preloadRan = Boolean(chrome.runtime); }]],
    contentScripts: [[function(chrome) { window.__contentScriptRan = Boolean(chrome.runtime); }]],
  }]`;
  const script = runtimeTemplate
    .replace('__OMNI_EXTENSION_CONFIG__', JSON.stringify(extensions))
    .replace('__OMNI_EXTENSION_EXECUTORS__', executorLiteral)
    .replace('__OMNI_EXTENSION_API_TOKEN__', '"test-token"')
    .replace('__OMNI_TARGET__', '"webapps"');
  const window = { addEventListener() {} };
  const document = {
    readyState: 'loading',
    head: { appendChild() {} },
    documentElement: {},
    createElement: () => ({ dataset: {} }),
    querySelector: () => null,
    addEventListener() {},
  };

  vm.runInNewContext(script, {
    window,
    document,
    location: { href: 'https://example.com/', pathname: '/' },
    URL,
    console,
  });

  assert.equal(window.__preloadRan, true);
  assert.equal(window.__contentScriptRan, true);
});

for (const target of ['devtools', 'webapps']) {
  test(`waits for the Tauri IPC bridge before using extension APIs in ${target} windows`, async () => {
    const runtimeTemplate = await readFile(
      new URL('../src-tauri/src/extension-runtime.js', import.meta.url),
      'utf8',
    );
    const extensions = [{
      id: 'devtools-runtime-test',
      resourceBaseUrl: 'http://ext-runtime-test.localhost:12345',
      targets: { [target]: true },
      permissions: [],
      hostPermissions: ['<all_urls>'],
      preloads: [{ matches: ['<all_urls>'], css: [] }],
      contentScripts: [],
    }];
    const executorLiteral = '[{ preloads: [[function(chrome) { chrome.storage.local.get(null); }]], contentScripts: [] }]';
    const script = runtimeTemplate
      .replace('__OMNI_EXTENSION_CONFIG__', JSON.stringify(extensions))
      .replace('__OMNI_EXTENSION_EXECUTORS__', executorLiteral)
      .replace('__OMNI_EXTENSION_API_TOKEN__', '"test-token"')
      .replace('__OMNI_TARGET__', JSON.stringify(target));
    let bridgeReady = false;
    const subscriptions = [];
    const invocations = [];
    const window = {
      __TAURI__: {
        core: {
          invoke(command) {
            assert.equal(bridgeReady, true);
            invocations.push(command);
            return Promise.resolve({});
          },
        },
        event: {
          listen(name) {
            assert.equal(bridgeReady, true);
            subscriptions.push(name);
            return Promise.resolve(() => {});
          },
        },
      },
      addEventListener() {},
    };
    const document = {
      readyState: 'complete',
      createElement: () => ({ dataset: {} }),
      documentElement: {},
      querySelector: () => null,
      addEventListener() {},
    };

    vm.runInNewContext(script, {
      window,
      document,
      location: {
        href: target === 'devtools'
          ? 'http://127.0.0.1:1420/omniscience/devtools-frontend/devtools_app.html'
          : 'https://example.com/',
        pathname: target === 'devtools'
          ? '/omniscience/devtools-frontend/devtools_app.html'
          : '/',
      },
      URL,
      console,
      setTimeout,
    });
    setTimeout(() => {
      bridgeReady = true;
      window.__TAURI_INTERNALS__ = readyTauriInternals();
    }, 30);
    await new Promise((resolve) => setTimeout(resolve, 100));

    if (target === 'devtools') assert.ok(subscriptions.length > 0);
    else assert.equal(subscriptions.length, 0);
    assert.ok(invocations.includes('extension_storage_get'));
  });
}

test('waits for the global Tauri API before invoking or subscribing', async () => {
  const runtimeTemplate = await readFile(
    new URL('../src-tauri/src/extension-runtime.js', import.meta.url),
    'utf8',
  );
  const extensions = [{
    id: 'late-tauri-runtime-test',
    resourceBaseUrl: 'http://ext-runtime-test.localhost:12345',
    targets: { devtools: true },
    permissions: [],
    hostPermissions: ['<all_urls>'],
    preloads: [{ matches: ['<all_urls>'], css: [] }],
    contentScripts: [],
  }];
  const script = runtimeTemplate
    .replace('__OMNI_EXTENSION_CONFIG__', JSON.stringify(extensions))
    .replace(
      '__OMNI_EXTENSION_EXECUTORS__',
      '[{ preloads: [[function(chrome) { chrome.storage.local.get(null); }]], contentScripts: [] }]',
    )
    .replace('__OMNI_EXTENSION_API_TOKEN__', '"test-token"')
    .replace('__OMNI_TARGET__', '"devtools"');
  let bridgeReady = false;
  const subscriptions = [];
  const invocations = [];
  const window = { addEventListener() {} };
  const document = {
    readyState: 'complete',
    createElement: () => ({ dataset: {} }),
    documentElement: {},
    querySelector: () => null,
    addEventListener() {},
  };

  vm.runInNewContext(script, {
    window,
    document,
    location: {
      href: 'http://127.0.0.1:1420/omniscience/devtools-frontend/devtools_app.html',
      pathname: '/omniscience/devtools-frontend/devtools_app.html',
    },
    URL,
    console,
    setTimeout,
  });

  setTimeout(() => {
    bridgeReady = true;
    window.__TAURI__ = {
      core: {
        invoke(command) {
          assert.equal(bridgeReady, true);
          invocations.push(command);
          return Promise.resolve({});
        },
      },
      event: {
        listen(name) {
          assert.equal(bridgeReady, true);
          subscriptions.push(name);
          return Promise.resolve(() => {});
        },
      },
    };
    window.__TAURI_INTERNALS__ = readyTauriInternals();
  }, 30);
  await new Promise((resolve) => setTimeout(resolve, 100));

  assert.ok(invocations.includes('extension_storage_get'));
  assert.ok(subscriptions.includes('extension-runtime-message'));
});

test('starts background scripts without waiting for Tauri event subscriptions', async () => {
  const runtimeTemplate = await readFile(
    new URL('../src-tauri/src/extension-runtime.js', import.meta.url),
    'utf8',
  );
  const extensionId = 'background-runtime-test';
  const extensions = [{
    id: extensionId,
    resourceBaseUrl: 'http://ext-runtime-test.localhost:12345',
    version: '1.0.0',
    background: { serviceWorker: 'build/background.js', type: 'module' },
  }];
  const script = runtimeTemplate
    .replace('__OMNI_EXTENSION_CONFIG__', JSON.stringify(extensions))
    .replace('__OMNI_EXTENSION_EXECUTORS__', '[]')
    .replace('__OMNI_EXTENSION_API_TOKEN__', '"test-token"')
    .replace('__OMNI_TARGET__', '"background"');
  const subscriptions = [];
  const subscriptionResolvers = [];
  const invocations = [];
  const pendingMessage = {
    extensionId,
    message: {
      source: 'devtools-page',
      payload: { type: 'inject-backend-manager', tabId: 23 },
    },
    messageId: 'devtools-message',
    responseTo: 'program-devtools-test',
    sender: {},
  };
  let backgroundScript;
  const window = {
    __TAURI__: {
      core: {
        invoke(command, args) {
          invocations.push({ command, args });
          return Promise.resolve({});
        },
      },
      event: {
        listen(name, listener) {
          subscriptions.push({ name, listener });
          return new Promise((resolve) => subscriptionResolvers.push(
            () => resolve(() => {}),
          ));
        },
      },
    },
    __TAURI_INTERNALS__: readyTauriInternals(),
    __omniExtensionPendingRuntimeMessages: [pendingMessage],
    addEventListener() {},
  };
  const document = {
    readyState: 'complete',
    head: { appendChild(scriptElement) { backgroundScript = scriptElement; } },
    documentElement: {},
    createElement: () => ({}),
    querySelector: () => null,
    addEventListener() {},
  };

  vm.runInNewContext(script, {
    window,
    document,
    location: {
      href: `http://127.0.0.1:12345/extension-background.html?extension=${extensionId}`,
      origin: 'http://127.0.0.1:12345',
      pathname: '/extension-background.html',
    },
    URL,
    console,
    setTimeout,
  });

  await new Promise((resolve) => setImmediate(resolve));
  assert.ok(backgroundScript);
  assert.ok(subscriptions.some(({ name }) => name === 'extension-runtime-connect'));
  assert.ok(subscriptionResolvers.length > 0);
  assert.equal(typeof window.__omniExtensionReceiveRuntimeMessage, 'function');
  assert.equal(window.__omniExtensionPendingRuntimeMessages, undefined);

  const receivedConnections = [];
  const receivedMessages = [];
  window.chrome.runtime.onConnect.addListener((port) => receivedConnections.push(port.name));
  window.chrome.runtime.onMessage.addListener((message) => {
    receivedMessages.push(message.payload.type);
  });

  subscriptions.find(({ name }) => name === 'extension-runtime-connect').listener({
    payload: {
      extensionId,
      portId: 'proxy-port',
      name: 'proxy',
      sender: {},
    },
  });

  assert.deepEqual(receivedConnections, []);
  assert.deepEqual(receivedMessages, []);
  backgroundScript.onload();
  assert.ok(invocations.some(({ command }) =>
    command === 'extension_runtime_background_ready'));
  assert.deepEqual(receivedConnections, ['proxy']);
  assert.deepEqual(receivedMessages, ['inject-backend-manager']);
  window.__omniExtensionReceiveRuntimeMessage({
    ...pendingMessage,
    messageId: 'devtools-message-after-ready',
  });
  assert.deepEqual(receivedMessages, [
    'inject-backend-manager',
    'inject-backend-manager',
  ]);
  for (const resolve of subscriptionResolvers) resolve();
  await new Promise((resolve) => setImmediate(resolve));
});

test('preserves the WebView2 chrome.webview IPC bridge when installing extension APIs', async () => {
  const runtimeTemplate = await readFile(
    new URL('../src-tauri/src/extension-runtime.js', import.meta.url),
    'utf8',
  );
  const extensions = [{
    id: 'runtime-test',
    targets: { webapps: true },
    preloads: [{ matches: ['<all_urls>'], css: [] }],
    contentScripts: [],
  }];
  const executorLiteral = `[{
    preloads: [[function(chrome) {
      window.__webviewBridgePreserved = typeof chrome.webview?.postMessage === 'function';
      window.__testExtensionApi = chrome;
    }]],
    contentScripts: [],
  }]`;
  const script = runtimeTemplate
    .replace('__OMNI_EXTENSION_CONFIG__', JSON.stringify(extensions))
    .replace('__OMNI_EXTENSION_EXECUTORS__', executorLiteral)
    .replace('__OMNI_EXTENSION_API_TOKEN__', '"test-token"')
    .replace('__OMNI_TARGET__', '"webapps"');
  const postedMessages = [];
  const nativeChrome = {
    webview: {
      postMessage(message) {
        postedMessages.push(message);
      },
    },
  };
  const window = {
    chrome: nativeChrome,
    __TAURI__: {
      core: {
        invoke(command) {
          window.chrome.webview.postMessage(command);
          return Promise.resolve({ enabled: true });
        },
      },
    },
    __TAURI_INTERNALS__: readyTauriInternals(),
    addEventListener() {},
  };
  const document = {
    readyState: 'loading',
    head: { appendChild() {} },
    documentElement: {},
    createElement: () => ({ dataset: {} }),
    querySelector: () => null,
    addEventListener() {},
  };

  vm.runInNewContext(script, {
    window,
    document,
    location: { href: 'https://example.com/', pathname: '/' },
    URL,
    console,
  });

  test('runs dynamically registered extension scripts in matching app windows', async () => {
    const runtimeTemplate = await readFile(
      new URL('../src-tauri/src/extension-runtime.js', import.meta.url),
      'utf8',
    );
    const extension = {
      id: 'react-devtools',
      resourceBaseUrl: 'http://ext-12345678901234567890.localhost:12345',
      targets: { webapps: true },
      permissions: ['scripting'],
      hostPermissions: ['<all_urls>'],
      preloads: [],
      contentScripts: [],
    };
    const script = runtimeTemplate
      .replace('__OMNI_EXTENSION_CONFIG__', JSON.stringify([extension]))
      .replace('__OMNI_EXTENSION_EXECUTORS__', '[{}]')
      .replace('__OMNI_EXTENSION_API_TOKEN__', '"test-token"')
      .replace('__OMNI_TARGET__', '"webapps"');
    const listeners = new Map();
    const document = {
      readyState: 'complete',
      createElement: () => ({ dataset: {} }),
      documentElement: {},
      querySelector: () => null,
      addEventListener() {},
    };
    const window = {
      __TAURI__: {
        core: { invoke: () => Promise.resolve() },
        event: {
          listen() {
            throw new Error('webapp runtime must not use Tauri event.listen');
          },
        },
      },
      __TAURI_INTERNALS__: readyTauriInternals(),
      __OMNI_EXTENSION_DYNAMIC_SCRIPTS__: {
        'react-devtools': [{
          id: 'react-hook',
          matches: ['<all_urls>'],
          js: ['window.__registeredScripts = (window.__registeredScripts || 0) + 1;'],
        }],
      },
      document,
      addEventListener(name, listener) {
        const entries = listeners.get(name) || [];
        entries.push(listener);
        listeners.set(name, entries);
      },
      dispatchEvent(event) {
        for (const listener of listeners.get(event.type) || []) listener(event);
      },
    };
    vm.runInNewContext(script, {
      window,
      document,
      location: {
        href: 'http://example.test/app',
        origin: 'http://example.test',
        pathname: '/app',
      },
      URL,
      console,
      setTimeout,
    });
    assert.equal(window.__registeredScripts, 1);
    window.dispatchEvent({
      type: '__omni_extension_event__',
      detail: {
        name: 'extension-dynamic-content-scripts-updated',
        payload: {
          extensionId: 'react-devtools',
          scripts: [{
            id: 'react-hook',
            matches: ['<all_urls>'],
            js: ['window.__registeredScripts += 1;'],
          }],
        },
      },
    });
    assert.equal(window.__registeredScripts, 2);
  });

  assert.equal(window.chrome, nativeChrome);
  assert.equal(window.__webviewBridgePreserved, true);
  assert.equal(
    await window.__testExtensionApi.storage.local.get('enabled').then((value) => value.enabled),
    true,
  );
  assert.deepEqual(postedMessages, ['extension_storage_get']);
});

test('keeps extension page APIs scoped to that extension when others preload', async () => {
  const runtimeTemplate = await readFile(
    new URL('../src-tauri/src/extension-runtime.js', import.meta.url),
    'utf8',
  );
  const extensions = [{
    id: 'legacy-fixture',
    resourceBaseUrl: 'http://127.0.0.1:12345',
    targets: { extensions: true },
    preloads: [{ matches: ['<all_urls>'], css: [] }],
    contentScripts: [{ matches: ['<all_urls>'], runAt: 'document_start', css: [] }],
  }, {
    id: 'omni-theme',
    resourceBaseUrl: 'http://127.0.0.1:12345',
    targets: { extensions: true },
    preloads: [{ matches: ['<all_urls>'], css: [] }],
    contentScripts: [],
  }];
  const executorLiteral = `[{
    preloads: [[function() { window.__preloadRan = true; }]],
    contentScripts: [[function() { window.__contentScriptRan = true; }]],
  }, {
    preloads: [[function(chrome) { window.__otherPreloadId = chrome.runtime.id; }]],
    contentScripts: [],
  }]`;
  const script = runtimeTemplate
    .replace('__OMNI_EXTENSION_CONFIG__', JSON.stringify(extensions))
    .replace('__OMNI_EXTENSION_EXECUTORS__', executorLiteral)
    .replace('__OMNI_EXTENSION_API_TOKEN__', '"test-token"')
    .replace('__OMNI_TARGET__', '"extensions"');
  const ipcCalls = [];
  let eventListenCalls = 0;
  const window = {
    __TAURI__: {
      core: {
        invoke(command, args) {
          ipcCalls.push({ command, args });
          return Promise.resolve(command === 'extension_storage_get' ? { enabled: true } : undefined);
        },
      },
      event: {
        listen() {
          eventListenCalls += 1;
          return Promise.resolve(() => {});
        },
      },
    },
    __TAURI_INTERNALS__: readyTauriInternals(),
    addEventListener() {},
  };
  const document = {
    readyState: 'loading',
    head: { appendChild() {} },
    documentElement: {},
    createElement: () => ({ dataset: {} }),
    querySelector: () => null,
    addEventListener() {},
  };

  vm.runInNewContext(script, {
    window,
    document,
    location: {
      href: 'http://127.0.0.1:12345/extensions/legacy-fixture/popups/context_menu/index.html',
      origin: 'http://127.0.0.1:12345',
      pathname: '/extensions/legacy-fixture/popups/context_menu/index.html',
    },
    URL,
    console,
  });

  assert.equal(window.chrome.runtime.id, 'legacy-fixture');
  assert.equal(window.chrome.omniscience, undefined);
  assert.equal(window.__otherPreloadId, 'omni-theme');
  assert.equal(
    window.chrome.runtime.getURL('popups/context_menu/index.html'),
    'http://127.0.0.1:12345/extensions/legacy-fixture/popups/context_menu/index.html',
  );
  assert.equal(window.__preloadRan, true);
  assert.equal(window.__contentScriptRan, undefined);
  assert.deepEqual(await window.chrome.storage.local.get('enabled'), { enabled: true });
  await window.chrome.storage.local.set({ enabled: false });
  assert.deepEqual(ipcCalls.map(({ command }) => command), [
    'extension_storage_get',
    'extension_storage_set',
  ]);
  assert.ok(eventListenCalls > 0);
});

test('discovers componentextensions separately and exposes their privileged bridge', async () => {
  const projectRoot = await mkdtemp(path.join(os.tmpdir(), 'omni-componentextension-'));
  const directory = path.join(projectRoot, 'componentextensions', 'sample');
  await mkdir(directory, { recursive: true });
  await writeFile(path.join(directory, 'manifest.json'), JSON.stringify({
    manifest_version: 3,
    name: 'Sample componentextension',
    version: '1.0.0',
    action: { default_popup: 'index.html' },
    content_scripts: [{
      matches: ['<all_urls>'],
      js: ['content.js', 'bundles/encrypt.js'],
    }],
  }));
  await writeFile(path.join(directory, 'index.html'), '<div id="root"></div>');
  await writeFile(path.join(directory, 'content.js'), 'window.__loaded = true;');
  await mkdir(path.join(
    projectRoot,
    'public',
    'omniscience',
    'componentextensions',
    'sample',
    'bundles',
  ), { recursive: true });
  await writeFile(path.join(
    projectRoot,
    'public',
    'omniscience',
    'componentextensions',
    'sample',
    'bundles',
    'encrypt.js',
  ), 'window.__bundled = true;');

  try {
    const [extension] = await getExtensionRuntime(projectRoot, 'http://127.0.0.1:12345');
    assert.equal(extension.id, 'componentextension-sample');
    assert.equal(extension.kind, 'componentextension');
    assert.equal(extension.resourceCategory, 'componentextensions');
    assert.equal(extension.targets.componentextensions, true);
    assert.equal(extension.contentScripts[0].js[0], 'window.__loaded = true;');
    assert.equal(extension.contentScripts[0].js[1], 'window.__bundled = true;');

    const runtimeTemplate = await readFile(
      new URL('../src-tauri/src/extension-runtime.js', import.meta.url),
      'utf8',
    );
    const script = runtimeTemplate
      .replace('__OMNI_EXTENSION_CONFIG__', JSON.stringify([extension]))
      .replace('__OMNI_EXTENSION_EXECUTORS__', '[{preloads:[function(chrome){window.__componentApi=chrome;}],contentScripts:[]}]')
      .replace('__OMNI_EXTENSION_API_TOKEN__', '"test-token"')
      .replace('__OMNI_TARGET__', '"componentextensions"');
    const calls = [];
      const extensionPageUrl = `${extension.resourceBaseUrl}/componentextensions/sample/index.html`;
    const window = {
      __TAURI__: {
        core: {
          invoke(command, args) {
            calls.push({ command, args });
            return Promise.resolve(command);
          },
        },
        event: { listen: async () => () => {} },
      },
      __TAURI_INTERNALS__: readyTauriInternals(),
      addEventListener() {},
    };
    const document = {
      readyState: 'loading',
      head: { appendChild() {} },
      documentElement: {},
      createElement: () => ({ dataset: {} }),
      querySelector: () => null,
      addEventListener() {},
    };
    vm.runInNewContext(script, {
      window,
      document,
      location: {
        href: extensionPageUrl,
        origin: extension.resourceBaseUrl,
        pathname: '/componentextensions/sample/index.html',
      },
      URL,
      console,
    });

    assert.equal(
      window.chrome.runtime.getURL('icons/icon.png'),
      `${extension.resourceBaseUrl}/componentextensions/sample/icons/icon.png`,
    );
    assert.equal(typeof window.chrome.omniscience.node.request, 'function');
    assert.equal(typeof window.chrome.omniscience.rust.invoke, 'function');
    await window.chrome.omniscience.node.request('health');
    await window.chrome.omniscience.rust.invoke('ping', { ok: true });
    assert.deepEqual(calls.map(({ command }) => command), [
      'node_request',
      'componentextension_request',
    ]);
    assert.equal(JSON.stringify(calls[1].args), JSON.stringify({
      componentextensionId: 'sample',
      method: 'ping',
      payload: { ok: true },
    }));
  } finally {
    await rm(projectRoot, { recursive: true, force: true });
  }
});

test('enables Omni Theme on componentextension and DevTools pages', async () => {
  const extension = await loadExtension(process.cwd(), 'omni-theme');
  assert.equal(extension.targets.componentextensions, true);
  assert.equal(extension.targets.devtools, true);
});

test('componentextension settings use defaults without overriding saved false values', () => {
  assert.deepEqual(
    resolveSettingValues(
      [
        { key: 'encryptEnabled' },
        { key: 'decryptEnabled' },
        { key: 'encryptKey', type: 'string' },
      ],
      { encryptEnabled: false },
      { encryptEnabled: true, decryptEnabled: true, encryptKey: 'default-key' },
    ),
    {
      encryptEnabled: false,
      decryptEnabled: true,
      encryptKey: 'default-key',
    },
  );
});

test('video-tools context-menu message starts PiP for the nearest video', async () => {
  const source = await readFile(
    new URL('../componentextensions/video-tools/contents/video_search.js', import.meta.url),
    'utf8',
  );
  let onMessage;
  let nearestRequests = 0;
  let otherRequests = 0;
  const nearestVideo = {
    tagName: 'VIDEO',
    removeAttribute() {},
    requestPictureInPicture: async () => { nearestRequests += 1; },
  };
  const otherVideo = {
    tagName: 'VIDEO',
    removeAttribute() {},
    requestPictureInPicture: async () => { otherRequests += 1; },
  };
  const document = {
    pictureInPictureElement: null,
    querySelectorAll: () => [otherVideo, nearestVideo],
    createTreeWalker: () => ({ nextNode: () => false }),
  };
  const window = {
    extensionConfig: { enablePictureInPicture: true },
    lastContextMenuTarget: nearestVideo,
    findNearestVideo: (target) => target,
    addEventListener() {},
  };
  vm.runInNewContext(source, {
    window,
    document,
    Node: { ELEMENT_NODE: 1 },
    NodeFilter: { SHOW_ELEMENT: 1, FILTER_ACCEPT: 1, FILTER_SKIP: 2 },
    chrome: { runtime: { onMessage: { addListener: (listener) => { onMessage = listener; } } } },
    alert: () => {},
    console,
  });

  onMessage({ action: 'enablePip' });
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(nearestRequests, 1);
  assert.equal(otherRequests, 0);
});

test('routes callback-style message replies to their originating extension context', async () => {
  const runtimeTemplate = await readFile(
    new URL('../src-tauri/src/extension-runtime.js', import.meta.url),
    'utf8',
  );
  const extensions = [{
    id: 'runtime-test',
    targets: { webapps: true },
    preloads: [{ matches: ['<all_urls>'], css: [] }],
    contentScripts: [],
  }];
  const executorLiteral = `[{
    preloads: [[function(chrome) {
      window.__testExtensionApi = chrome;
      chrome.runtime.onMessage.addListener((message, sender, sendResponse) => {
        sendResponse({ action: message.action, tabId: sender.tab.id });
      });
    }]],
    contentScripts: [],
  }]`;
  const script = runtimeTemplate
    .replace('__OMNI_EXTENSION_CONFIG__', JSON.stringify(extensions))
    .replace('__OMNI_EXTENSION_EXECUTORS__', executorLiteral)
    .replace('__OMNI_EXTENSION_API_TOKEN__', '"test-token"')
    .replace('__OMNI_TARGET__', '"webapps"');
  const calls = [];
  const listeners = new Map();
  const window = {
    __TAURI__: {
      core: {
        invoke(command, args) {
          calls.push({ command, args });
          return Promise.resolve();
        },
      },
      event: {
        listen(name, listener) {
          listeners.set(name, listener);
          return Promise.resolve(() => {});
        },
      },
    },
    __TAURI_INTERNALS__: readyTauriInternals(),
    addEventListener(name, listener) {
      const subscribed = listeners.get(name) ?? [];
      subscribed.push(listener);
      listeners.set(name, subscribed);
    },
  };
  const document = {
    readyState: 'loading',
    head: { appendChild() {} },
    documentElement: {},
    createElement: () => ({ dataset: {} }),
    querySelector: () => null,
    addEventListener() {},
  };

  vm.runInNewContext(script, {
    window,
    document,
    location: { href: 'https://example.com/', origin: 'https://example.com', pathname: '/' },
    URL,
    console,
  });
  for (const listener of listeners.get('__omni_extension_event__')) {
    listener({
      detail: {
        name: 'extension-tab-message',
        payload: {
          extensionId: 'runtime-test',
          message: { action: 'ping' },
          messageId: 'request-1',
          responseTo: 'program-1000001',
          sender: { tab: { id: 1000002 } },
        },
      },
    });
  }
  await Promise.resolve();
  assert.deepEqual(JSON.parse(JSON.stringify(calls.at(-1))), {
    command: 'extension_runtime_respond_message',
    args: {
      extensionId: 'runtime-test',
      responseTo: 'program-1000001',
      messageId: 'request-1',
      response: { action: 'ping', tabId: 1000002 },
      responseIsUndefined: false,
      apiToken: 'test-token',
    },
  });
  const responsePromise = window.__testExtensionApi.runtime.sendMessage({ action: 'request' });
  const request = calls.at(-1);
  for (const listener of listeners.get('__omni_extension_event__')) {
    listener({
      detail: {
        name: 'extension-runtime-message-response',
        payload: {
          extensionId: 'runtime-test',
          messageId: request.args.messageId,
          response: { accepted: true },
          responseIsUndefined: false,
        },
      },
    });
  }
  assert.deepEqual(await responsePromise, { accepted: true });
});

test('starts MV3 module backgrounds with the scoped Chrome API surface', async () => {
  const runtimeTemplate = await readFile(
    new URL('../src-tauri/src/extension-runtime.js', import.meta.url),
    'utf8',
  );
  const extensions = [{
    id: 'legacy',
    version: '6.0.0',
    resourceBaseUrl: 'http://127.0.0.1:12345',
    permissions: ['tabs', 'scripting', 'contextMenus'],
    hostPermissions: ['<all_urls>'],
    background: { serviceWorker: 'background.js', type: 'module' },
    targets: { webapps: true },
    preloads: [],
    contentScripts: [],
  }];
  const script = runtimeTemplate
    .replace('__OMNI_EXTENSION_CONFIG__', JSON.stringify(extensions))
    .replace('__OMNI_EXTENSION_EXECUTORS__', '[{}]')
    .replace('__OMNI_EXTENSION_API_TOKEN__', '"test-token"')
    .replace('__OMNI_TARGET__', '"background"');
  const calls = [];
  const loadedScripts = [];
  const window = {
    __TAURI__: {
      core: {
        invoke(command, args) {
          calls.push({ command, args });
          return Promise.resolve({ id: 1000000 });
        },
      },
      event: { listen: () => Promise.resolve(() => {}) },
    },
    __TAURI_INTERNALS__: readyTauriInternals(),
    addEventListener() {},
  };
  const document = {
    readyState: 'complete',
    head: {
      appendChild(scriptElement) {
        loadedScripts.push(scriptElement);
      },
    },
    documentElement: {},
    createElement: () => ({ dataset: {} }),
    querySelector: () => null,
    addEventListener() {},
  };
  vm.runInNewContext(script, {
    window,
    document,
    location: {
      href: 'http://127.0.0.1:12345/extension-background.html?extension=legacy',
      origin: 'http://127.0.0.1:12345',
      pathname: '/extension-background.html',
    },
    URL,
    console,
  });

  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(loadedScripts.length, 1);
  assert.equal(loadedScripts[0].type, 'module');
  assert.equal(loadedScripts[0].src, 'http://127.0.0.1:12345/extensions/legacy/background.js');
  assert.equal(window.chrome.runtime.id, 'legacy');
  assert.equal(typeof window.chrome.tabs.create, 'function');
  assert.equal(typeof window.chrome.scripting.executeScript, 'function');
  assert.equal(window.chrome.scripting.ExecutionWorld.MAIN, 'MAIN');
  assert.equal(typeof window.chrome.tabs.onActivated.addListener, 'function');
  assert.equal(typeof window.chrome.contextMenus.create, 'function');
  await window.chrome.tabs.create({ url: './popups/media_mixer/viewer.html', active: true });
  assert.equal(calls[0].command, 'extension_tabs_create');
  assert.equal(
    calls[0].args.url,
    'http://127.0.0.1:12345/extensions/legacy/popups/media_mixer/viewer.html',
  );
  assert.equal(calls[0].args.apiToken, 'test-token');
  await window.chrome.tabs.query({});
  await window.chrome.scripting.executeScript({
    target: { tabId: '23' },
    files: ['/build/backendManager.js'],
    world: window.chrome.scripting.ExecutionWorld.MAIN,
  });
  assert.deepEqual(JSON.parse(JSON.stringify(calls[1])), {
    command: 'extension_tabs_query',
    args: {
      extensionId: 'legacy',
      queryInfo: {},
      apiToken: 'test-token',
    },
  });
  assert.deepEqual(JSON.parse(JSON.stringify(calls[2])), {
    command: 'extension_scripting_execute',
    args: {
      extensionId: 'legacy',
      tabId: 23,
      functionSource: null,
      files: ['/build/backendManager.js'],
      args: [],
      apiToken: 'test-token',
    },
  });
  await window.chrome.scripting.registerContentScripts([{
    id: 'react-hook',
    matches: ['<all_urls>'],
    js: ['build/installHook.js'],
    world: 'MAIN',
  }]);
  await window.chrome.scripting.unregisterContentScripts();
  assert.equal(calls[3].command, 'extension_scripting_register_content_scripts');
  assert.equal(calls[4].command, 'extension_scripting_unregister_content_scripts');
});

test('omni-theme safely skips foreign DOM elements without inline style support', async () => {
  const contentScript = await readFile(
    new URL('../extensions/omni-theme/content.js', import.meta.url),
    'utf8',
  );
  const root = { style: { setProperty() {} } };
  const foreignElement = {
    nodeType: 1,
    namespaceURI: 'http://www.w3.org/2000/svg',
  };
  const document = {
    documentElement: root,
    readyState: 'complete',
    querySelectorAll: () => [foreignElement],
    addEventListener() {},
  };
  class MutationObserver {
    observe() {}
  }

  vm.runInNewContext(contentScript, {
    window: { addEventListener() {} },
    document,
    localStorage: { getItem: () => null },
    getComputedStyle: () => ({
      backgroundColor: 'transparent',
      backgroundImage: 'none',
      color: 'black',
      boxShadow: 'none',
      webkitBackgroundClip: '',
      backgroundClip: '',
      mixBlendMode: 'normal',
    }),
    MutationObserver,
    console,
  });
});

test('omni-theme makes the DevTools base surface transparent and restores it when disabled', async () => {
  const contentScript = await readFile(
    new URL('../extensions/omni-theme/content.js', import.meta.url),
    'utf8',
  );
  const values = new Map();
  const priorities = new Map();
  const root = {
    style: {
      setProperty(name, value, priority) {
        values.set(name, value);
        priorities.set(name, priority);
      },
      getPropertyValue: (name) => values.get(name) || '',
      removeProperty(name) {
        values.delete(name);
        priorities.delete(name);
      },
    },
  };
  let settingsUpdated;
  const document = {
    documentElement: root,
    readyState: 'complete',
    querySelectorAll: () => [],
    addEventListener() {},
  };
  class MutationObserver {
    observe() {}
    disconnect() {}
  }

  vm.runInNewContext(contentScript, {
    window: {
      addEventListener(name, listener) {
        if (name === '__omni_settings_updated__') settingsUpdated = listener;
      },
    },
    document,
    location: { pathname: '/omniscience/devtools-frontend/devtools_app.html' },
    localStorage: { getItem: () => null },
    MutationObserver,
    console,
  });

  assert.equal(values.get('--sys-color-cdt-base-container'), 'transparent');
  assert.equal(priorities.get('--sys-color-cdt-base-container'), 'important');
  settingsUpdated({ detail: { enabled: false } });
  assert.equal(values.has('--sys-color-cdt-base-container'), false);
});

async function getAvailablePort() {
  const server = createServer();
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  const { port } = server.address();
  await new Promise((resolve) => server.close(resolve));
  return port;
}

test('resolves bundled public assets for Tauri without changing legacy file URLs', () => {
  const previousWindow = globalThis.window;
  try {
    globalThis.window = {
      __TAURI__: {
        core: {
          convertFileSrc: (filePath) => `asset://${filePath.replace(/\\/g, '/')}`,
        },
      },
    };
    assert.equal(
      resolveForDisplay('public/images/background.jpg', 'C:\\Omni'),
      '/images/background.jpg',
    );
    assert.equal(
      resolveForDisplay('C:\\Wallpapers\\night sky.jpg', null),
      'asset://C:/Wallpapers/night sky.jpg',
    );
    assert.equal(
      resolveForDisplay('https://example.com/background.jpg', null),
      'https://example.com/background.jpg',
    );

    globalThis.window = {};
    assert.equal(
      resolveForDisplay('public/images/background.jpg', 'C:\\Omni'),
      'file:///C:/Omni/public/images/background.jpg',
    );
    assert.equal(
      resolveForDisplay('C:\\Wallpapers\\night sky#1.jpg', null),
      'file:///C:/Wallpapers/night%20sky%231.jpg',
    );
    assert.equal(
      resolveForDisplay('\\\\server\\share\\night sky.jpg', null),
      'file://server/share/night%20sky.jpg',
    );
  } finally {
    if (previousWindow === undefined) delete globalThis.window;
    else globalThis.window = previousWindow;
  }
});

test('discovers Manifest V3 extensions and resolves local popup assets', async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'omni-extensions-'));
  const extensionDir = path.join(root, 'extensions', 'theme');
  const context = {
    projectRoot: root,
    fileServerUrl: null,
  };
  try {
    await mkdir(extensionDir, { recursive: true });
    await writeFile(path.join(extensionDir, 'manifest.json'), JSON.stringify({
      manifest_version: 3,
      name: 'Theme test',
      version: '1.0',
      action: { default_popup: 'popup.html' },
      devtools_page: 'devtools.html',
      content_scripts: [{
        matches: ['https://*.example.com/*'],
        js: ['content.js'],
        css: ['content.css'],
        run_at: 'document_start',
      }],
      omniscience: {
        preloads: [{
          matches: ['<all_urls>'],
          js: ['preload.js'],
        }],
        targets: { extensions: true },
      },
    }));
    await writeFile(path.join(extensionDir, 'popup.html'), '<html>popup</html>');
    await writeFile(path.join(extensionDir, 'devtools.html'), '<html>devtools</html>');
    await writeFile(path.join(extensionDir, 'content.js'), 'window.__extension_test__ = true;');
    await writeFile(path.join(extensionDir, 'content.css'), 'body { color: red; }');
    await writeFile(path.join(extensionDir, 'preload.js'), 'window.__preload_test__ = true;');

    const runtime = await handleRequest({ method: 'get-extension-runtime' }, context);
    assert.deepEqual(runtime[0].contentScripts, [{
      matches: ['https://*.example.com/*'],
      runAt: 'document_start',
      css: ['body { color: red; }'],
      js: ['window.__extension_test__ = true;'],
    }]);
    assert.deepEqual(runtime[0].preloads, [{
      matches: ['<all_urls>'],
      css: [],
      js: ['window.__preload_test__ = true;'],
    }]);
    assert.deepEqual(runtime[0].targets, {
      webapps: true,
      componentapps: true,
      extensions: true,
      componentextensions: false,
      shell: false,
      devtools: false,
    });
    assert.equal(runtime[0].popup, 'popup.html');
    assert.equal(runtime[0].devtoolsPage, 'devtools.html');

  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('loads a legacy MV3 worker, permissions, and multiple content scripts unchanged', async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'omni-legacy-extension-'));
  const extensionDir = path.join(root, 'extensions', 'legacy-under-rave');
  try {
    await mkdir(extensionDir, { recursive: true });
    await writeFile(path.join(extensionDir, 'manifest.json'), JSON.stringify({
      manifest_version: 3,
      name: 'Legacy extension fixture',
      version: '6.0.0',
      permissions: [
        'tabs',
        'scripting',
        'activeTab',
        'declarativeNetRequest',
        'storage',
        'contextMenus',
        'tabCapture',
        'desktopCapture',
        'windows',
        'unlimitedStorage',
      ],
      host_permissions: ['<all_urls>'],
      action: {},
      background: { service_worker: 'background.js', type: 'module' },
      content_scripts: ['contents/one.js', 'contents/two.js', 'contents/three.js'].map((js) => ({
        matches: ['<all_urls>'],
        js: [js],
        run_at: 'document_start',
        all_frames: true,
      })),
    }));
    await mkdir(path.join(extensionDir, 'contents'));
    await writeFile(path.join(extensionDir, 'background.js'), 'export {};');
    for (const name of ['one.js', 'two.js', 'three.js']) {
      await writeFile(path.join(extensionDir, 'contents', name), 'window.fixtureLoaded = true;');
    }

    const runtime = await handleRequest({
      method: 'get-extension-runtime',
    }, {
      projectRoot: root,
      fileServerUrl: 'http://127.0.0.1:12345',
    });
    const extension = runtime.find((item) => item.id === 'legacy-under-rave');
    assert.ok(extension);
    assert.deepEqual(extension.background, {
      serviceWorker: 'background.js',
      type: 'module',
    });
    assert.equal(extension.contentScripts.length, 3);
    assert.ok(extension.permissions.includes('tabs'));
    assert.ok(extension.permissions.includes('scripting'));
    assert.deepEqual(extension.hostPermissions, ['<all_urls>']);
    assert.match(extension.resourceBaseUrl, /^http:\/\/ext-[a-f0-9]{20}\.localhost:12345$/);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('loads the unmodified React DevTools package manifest', async () => {
  const extensions = await getExtensionRuntime(
    process.cwd(),
    'http://127.0.0.1:12345',
  );
  const reactDevtools = extensions.find((extension) => extension.id === 'react-devtools');
  assert.ok(reactDevtools);
  assert.equal(reactDevtools.version, '8.0.0');
  assert.equal(reactDevtools.devtoolsPage, 'main.html');
  assert.deepEqual(reactDevtools.background, {
    serviceWorker: 'build/background.js',
    type: 'classic',
  });
  assert.equal(reactDevtools.contentScripts.length, 1);
  assert.equal(reactDevtools.contentScripts[0].runAt, 'document_start');
  assert.match(reactDevtools.contentScripts[0].js[0], /react-devtools-hook/);
  assert.match(reactDevtools.resourceBaseUrl, /^http:\/\/ext-[a-f0-9]{20}\.localhost:12345$/);
});

test('starts the official React DevTools worker through the compatibility APIs', async () => {
  const extensions = await getExtensionRuntime(process.cwd(), 'http://127.0.0.1:12345');
  const extension = extensions.find((entry) => entry.id === 'react-devtools');
  assert.ok(extension);
  const runtimeTemplate = await readFile(
    new URL('../src-tauri/src/extension-runtime.js', import.meta.url),
    'utf8',
  );
  const runtimeScript = runtimeTemplate
    .replace('__OMNI_EXTENSION_CONFIG__', JSON.stringify([extension]))
    .replace('__OMNI_EXTENSION_EXECUTORS__', '[{}]')
    .replace('__OMNI_EXTENSION_API_TOKEN__', '"test-token"')
    .replace('__OMNI_TARGET__', '"background"');
  const calls = [];
  const backgroundScripts = [];
  const window = {
    __TAURI__: {
      core: {
        invoke(command, args) {
          calls.push({ command, args });
          if (command === 'extension_tabs_query') return Promise.resolve([]);
          if (command === 'extension_storage_get') return Promise.resolve({});
          return Promise.resolve();
        },
      },
      event: { listen: () => Promise.resolve(() => {}) },
    },
    __TAURI_INTERNALS__: readyTauriInternals(),
    addEventListener() {},
  };
  const document = {
    readyState: 'complete',
    head: {
      appendChild(script) {
        backgroundScripts.push(script);
      },
    },
    documentElement: {},
    createElement: () => ({ dataset: {} }),
    querySelector: () => null,
    addEventListener() {},
  };
  const context = {
    window,
    document,
    location: {
      href: `${extension.resourceBaseUrl}/extension-background.html?extension=${extension.id}`,
      origin: extension.resourceBaseUrl,
      pathname: '/extension-background.html',
    },
    URL,
    console,
    setTimeout,
  };
  vm.runInNewContext(runtimeScript, context);
  await new Promise((resolve) => setImmediate(resolve));
  assert.equal(backgroundScripts.length, 1);
  backgroundScripts[0].onload();
  context.chrome = window.chrome;
  const backgroundSource = await readFile(
    path.join(process.cwd(), 'extensions', 'react-devtools', extension.background.serviceWorker),
    'utf8',
  );
  vm.runInNewContext(backgroundSource, context);
  await new Promise((resolve) => setImmediate(resolve));

  const registration = calls.find(({ command }) =>
    command === 'extension_scripting_register_content_scripts');
  assert.ok(registration);
  assert.equal(registration.args.scripts.length, 5);
  assert.equal(
    registration.args.scripts.find((script) => script.id === '@react-devtools/hook').world,
    'MAIN',
  );
  assert.ok(calls.some(({ command }) => command === 'extension_scripting_unregister_content_scripts'));
});

test('reads extension resources through the internal extension-host route only', async () => {
  const projectRoot = await mkdtemp(path.join(os.tmpdir(), 'omni-extension-resource-'));
  const extensionDirectory = path.join(projectRoot, 'extensions', 'fixture');
  try {
    await mkdir(extensionDirectory, { recursive: true });
    await writeFile(path.join(extensionDirectory, 'injected.js'), 'window.__injected = true;');
    assert.equal(await handleRequest({
      method: 'get-extension-resource',
      payload: {
        directoryName: 'fixture',
        category: 'extensions',
        path: 'injected.js',
      },
    }, { projectRoot }), 'window.__injected = true;');
    await assert.rejects(handleRequest({
      method: 'get-extension-resource',
      payload: {
        directoryName: 'fixture',
        category: 'extensions',
        path: '../private.js',
      },
    }, { projectRoot }), /Invalid extension resource path/);
  } finally {
    await rm(projectRoot, { recursive: true, force: true });
  }
});

test('builds TypeScript componentapps from both roots without leaving generated source files', async () => {
  const root = await mkdtemp(path.join(
    process.cwd(),
    'node_modules',
    '.cache',
    'omni-componentapp-build-',
  ));
  const previousPaths = global.paths;
  const currentPath = path.join(root, 'componentapps', 'current-ts');
  const legacyPath = path.join(root, 'legacy', 'componentapps', 'legacy-ts');
  const encryptionPath = path.join(root, 'componentextensions', 'encryption');
  const generatedPublicPath = path.join(root, 'public', 'omniscience');
  const distPath = path.join(root, 'dist');
  try {
    for (const directory of [
      path.join(root, 'src'),
      path.join(root, 'public'),
      path.join(root, 'public', 'images'),
      generatedPublicPath,
      path.join(root, 'themes'),
      path.join(root, 'webapps'),
      encryptionPath,
      path.join(encryptionPath, 'contents'),
      currentPath,
      legacyPath,
    ]) {
      await mkdir(directory, { recursive: true });
    }
    await writeFile(
      path.join(currentPath, 'Index.ts'),
      'const label: string = "current"; document.body.textContent = label;',
    );
    await writeFile(
      path.join(legacyPath, 'Index.ts'),
      'const label: string = "legacy"; document.body.textContent = label;',
    );
    await writeFile(path.join(root, 'public', 'images', 'shell.svg'), '<svg/>');
    await writeFile(path.join(generatedPublicPath, 'stale-build.js'), 'stale');
    await writeFile(path.join(encryptionPath, 'manifest.json'), '{"manifest_version":3}');
    await writeFile(path.join(encryptionPath, 'index.html'), '<!doctype html><html></html>');
    await writeFile(
      path.join(encryptionPath, 'contents', 'encrypt.js'),
      'globalThis.encryptionBundleTest = true;',
    );
    global.paths = {
      projectRoot: root,
      srcDir: path.join(root, 'src'),
      publicDir: path.join(root, 'public'),
      distDir: distPath,
      componentappsDir: path.join(root, 'componentapps'),
      webappsDir: path.join(root, 'webapps'),
    };

    await buildComponentApps();

    for (const name of ['current-ts', 'legacy-ts']) {
      const html = await readFile(
        path.join(distPath, 'componentapps', name, 'index.html'),
        'utf8',
      );
      assert.match(html, /<script type="module"/);
    }
    assert.equal(
      await readFile(path.join(distPath, 'images', 'shell.svg'), 'utf8'),
      '<svg/>',
    );
    await assert.rejects(stat(path.join(distPath, 'omniscience', 'stale-build.js')));
    await assert.rejects(stat(path.join(
      distPath,
      'componentextensions',
      'encryption',
      'bundles',
      'omniscience',
      'stale-build.js',
    )));
    await stat(path.join(
      distPath,
      'componentextensions',
      'encryption',
      'bundles',
      'encrypt.js',
    ));
    await assert.rejects(stat(path.join(root, 'componentapps', 'legacy-ts')));
    await assert.rejects(stat(path.join(currentPath, 'index.html')));
  } finally {
    global.paths = previousPaths;
    await rm(root, { recursive: true, force: true });
  }
});

test('adapts NetworkManager Wi-Fi requests and reports unsupported Bluetooth explicitly', async () => {
  const calls = [];
  const context = {
    projectRoot: process.cwd(),
    wifi: {
      scan: async () => [{ ssid: 'Office', quality: 81 }],
      connect: async (connection) => calls.push(connection),
      disconnect: async () => undefined,
      getCurrentConnections: async () => [{ ssid: 'Office' }],
    },
  };
  const request = (channel, args = []) => handleRequest({
    method: 'componentapp-ipc',
    payload: { appId: 'NetworkManager', channel, args, windowId: 'component-network-test' },
  }, context);

  assert.deepEqual(await request('wifi:scan'), {
    success: true,
    data: [{ ssid: 'Office', quality: 81, displaySsid: 'Office' }],
  });
  assert.deepEqual(await request('wifi:connect', ['Office', 'secret']), { success: true });
  assert.deepEqual(calls, [{ ssid: 'Office', password: 'secret' }]);
  assert.deepEqual(await request('wifi:status'), {
    success: true,
    data: { ssid: 'Office' },
  });
  const bluetooth = await request('bluetooth:start-scan');
  assert.equal(bluetooth.success, false);
  assert.match(bluetooth.error, /Bluetooth/);
});

test('leaves Windows hotspot control to the Rust host', async () => {
  for (const channel of ['wifi:start-hotspot', 'wifi:stop-hotspot']) {
    await assert.rejects(
      handleRequest({
        method: 'componentapp-ipc',
        payload: {
          appId: 'NetworkManager',
          channel,
          args: [],
          windowId: 'component-network-test',
        },
      }, { projectRoot: process.cwd() }),
      /Unsupported NetworkManager channel/,
    );
  }
});

test('does not expose power actions through the Node componentapp fallback', async () => {
  await assert.rejects(handleRequest({
    method: 'componentapp-ipc',
    payload: {
      appId: 'power-menu',
      channel: 'power-menu:execute',
      args: [{ action: 'restart' }],
      windowId: 'component-power-menu-test',
    },
  }, 'C:\\Omniscience'), /Unsupported legacy IPC channel/);
});

test('starts and stops a Min WebSocket relay for an individual component window', async () => {
  const port = await getAvailablePort();
  const context = { projectRoot: process.cwd() };
  const request = (channel, args = []) => handleRequest({
    method: 'componentapp-ipc',
    payload: { appId: 'Min', channel, args, windowId: 'component-min-test' },
  }, context);
  let host;
  let peer;
  try {
    assert.deepEqual(await request('start-server', [port]), { success: true, port });
    host = new WebSocket(`ws://127.0.0.1:${port}`);
    peer = new WebSocket(`ws://127.0.0.1:${port}`);
    await Promise.all([
      new Promise((resolve, reject) => {
        host.once('open', resolve);
        host.once('error', reject);
      }),
      new Promise((resolve, reject) => {
        peer.once('open', resolve);
        peer.once('error', reject);
      }),
    ]);
    const received = new Promise((resolve) => peer.once('message', (message) => resolve(message.toString())));
    host.send('relay-check');
    assert.equal(await received, 'relay-check');
  } finally {
    await request('stop-server');
    host?.close();
    peer?.close();
  }
});

test('leaves archiver file helpers to the Rust host', async () => {
  for (const channel of [
    'omni-archiver:resolve-output-path',
    'omni-archiver:save-text-to-temp',
    'omni-archiver:enumerate',
  ]) {
    await assert.rejects(
      handleRequest({
        method: 'componentapp-ipc',
        payload: {
          appId: 'omni-archiver',
          channel,
          args: [],
          windowId: 'component-archiver-test',
        },
      }, { projectRoot: process.cwd() }),
      /Unsupported Omni Archiver channel/,
    );
  }
});

test('creates archive fragments with the bundled archiver backend', async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'omni-zip-test-'));
  try {
    const vhdPath = path.join(root, 'input.vhd');
    const outputDir = path.join(root, 'fragments');
    await writeFile(vhdPath, Buffer.alloc(1024, 7));
    await mkdir(outputDir, { recursive: true });
    const result = await zipAndSplit({
      vhdPath,
      outputDir,
      baseName: 'test',
      maxSizeBytes: 1024 * 1024,
      renameToTxt: false,
      onProgress: () => undefined,
      signal: new AbortController().signal,
    });
    assert.equal(result.count, 1);
    assert.equal(await stat(result.fragments[0].path).then((info) => info.isFile()), true);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('provides an isolated PTY session for the xterm component app', async () => {
  const instanceId = 'component-xterm-test';
  const request = (channel, args = []) => handleRequest({
    method: 'componentapp-ipc',
    payload: { appId: 'xterm', channel, args, windowId: instanceId },
  }, { projectRoot: process.cwd() });
  await request('terminal-start');
  try {
    await request('terminal-input', ['echo OMNI_PTY_OK\r']);
    let output = '';
    const deadline = Date.now() + 5000;
    while (!output.includes('OMNI_PTY_OK') && Date.now() < deadline) {
      const result = await request('terminal-poll');
      output += result.data.join('');
      if (!output.includes('OMNI_PTY_OK')) {
        await new Promise((resolve) => setTimeout(resolve, 50));
      }
    }
    assert.match(output, /OMNI_PTY_OK/);
  } finally {
    await request('terminal-exit');
  }
});

test('browser webapp redirects to Google', async () => {
  const redirectPage = await readFile(
    new URL('../webapps/browser/index.html', import.meta.url),
    'utf8',
  );
  assert.match(redirectPage, /window\.location\.href\s*=\s*['"]https:\/\/www\.google\.com['"]/);
});

test('reports the Node runtime through the sidecar health request', async () => {
  const health = await handleRequest({ method: 'health' }, 'C:\\Omniscience');
  assert.equal(health.nodeVersion, process.version);
  assert.equal(health.projectRoot, 'C:\\Omniscience');
});

test('serves local app pages without bypassing the extension content-script runtime', async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'omni-tauri-'));
  const dist = path.join(root, 'dist');
  const context = {
    projectRoot: root,
    fileServerUrl: null,
  };
  try {
    await mkdir(path.join(dist, 'webapps', 'music'), { recursive: true });
    await writeFile(
      path.join(dist, 'webapps', 'music', 'index.html'),
      '<!doctype html><html><head><title>Music</title></head><body></body></html>',
    );
    const { server, baseUrl } = await startFileServer(dist);
    try {
      const page = await fetch(`${baseUrl}/webapps/music/index.html`);
      const html = await page.text();
      assert.match(html, /<title>Music<\/title>/);
      assert.doesNotMatch(html, /__omniscience\/theme/);
      assert.equal(page.headers.get('content-type'), 'text/html; charset=utf-8');
    } finally {
      await new Promise((resolve, reject) => {
        server.close((error) => error ? reject(error) : resolve());
      });
    }
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('returns an explicit error for unknown sidecar methods', async () => {
  await assert.rejects(
    handleRequest({ method: 'delete-everything' }, 'C:\\Omniscience'),
    /Unknown Node\.js sidecar method/,
  );
});

test('leaves native app discovery and launch to the Rust host', async () => {
  for (const method of ['list-native-apps', 'launch-native-app']) {
    await assert.rejects(
      handleRequest({ method, payload: { id: 'native:example' } }, 'C:\\Omniscience'),
      /Unknown Node\.js sidecar method/,
    );
  }
});

test('does not expose filesystem methods now handled by the Rust host', async () => {
  for (const method of [
    'list-directory',
    'get-user-dirs',
    'read-desktop-directory',
    'create-folder',
    'create-file',
    'rename-path',
    'delete-path',
    'parent-directory',
    'get-apps-list',
    'list-programs',
    'get-extensions-list',
    'open-program',
    'open-everything',
    'open-extension-popup',
    'get-file-icon',
    'get-file-icons',
    'get-windows-file-icons',
    'format-native-windows',
    'open-path',
    'open-with',
    'reveal-path',
    'write-dropped-files',
    'drop-paths',
    'copy-files',
    'cut-files',
    'paste-files',
    'get-cut-paths',
    'clear-cut',
    'paste-files-with-clipboard',
    'validate-paste-destination',
    'validate-file-clipboard-paths',
    'open-windows-settings-category',
  ]) {
    await assert.rejects(
      handleRequest({ method, payload: {} }, 'C:\\Omniscience'),
      /Unknown Node\.js sidecar method/,
      `${method} should be routed by the Rust host`,
    );
  }
});

test('serves DevTools extension resources from the extension origin root', async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'omni-devtools-extension-'));
  const extension = path.join(root, 'extensions', 'react-devtools');
  try {
    await mkdir(path.join(extension, 'build'), { recursive: true });
    await writeFile(path.join(root, 'extension-background.html'), '<html>Extension background</html>');
    await writeFile(path.join(extension, 'manifest.json'), JSON.stringify({
      manifest_version: 3,
      name: 'React DevTools test',
      version: '1.0',
      devtools_page: 'main.html',
      web_accessible_resources: [{
        resources: ['panel.html', 'build/*.js'],
        matches: ['<all_urls>'],
      }],
    }));
    await writeFile(path.join(extension, 'main.html'), '<html>DevTools page</html>');
    await writeFile(path.join(extension, 'panel.html'), '<html>Panel page</html>');
    await writeFile(path.join(extension, 'build', 'panel.js'), 'window.panelLoaded = true;');

    const { server, baseUrl } = await startFileServer(root);
    try {
      const [runtimeExtension] = await getExtensionRuntime(root, baseUrl);
      const extensionOrigin = runtimeExtension.resourceBaseUrl;
      const devtoolsPageResponse = await fetch(
        `${extensionOrigin}/extensions/react-devtools/main.html?__omniscience_devtools_extension=1`,
        {
          headers: {
            Referer: `${baseUrl}/omniscience/devtools-frontend/devtools_app.html`,
            'Sec-Fetch-Dest': 'iframe',
          },
        },
      );
      assert.equal(devtoolsPageResponse.status, 200);
      assert.match(await devtoolsPageResponse.text(), /devtools-extension-bootstrap\.js/);

      const backgroundPageResponse = await fetch(
        `${extensionOrigin}/extension-background.html?extension=react-devtools`,
      );
      assert.equal(backgroundPageResponse.status, 200);
      assert.match(await backgroundPageResponse.text(), /Extension background/);

      const panelHeaders = {
        Referer: `${extensionOrigin}/extensions/react-devtools/main.html`,
      };

      const panelResponse = await fetch(`${extensionOrigin}/panel.html`, { headers: panelHeaders });
      assert.equal(panelResponse.status, 200);
      assert.match(await panelResponse.text(), /Panel page/);

      const scriptResponse = await fetch(`${extensionOrigin}/build/panel.js`, {
        headers: panelHeaders,
      });
      assert.equal(scriptResponse.status, 200);
      assert.match(await scriptResponse.text(), /panelLoaded/);
    } finally {
      await new Promise((resolve, reject) => {
        server.close((error) => error ? reject(error) : resolve());
      });
    }
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('serves built app files locally without exposing files outside dist', async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'omni-tauri-'));
  const dist = path.join(root, 'dist');
  try {
    await mkdir(path.join(dist, 'webapps', 'music'), { recursive: true });
    await writeFile(path.join(dist, 'webapps', 'music', 'index.html'), '<h1>Music</h1>');
    await writeFile(path.join(root, 'private.txt'), 'private');
    const { server, baseUrl } = await startFileServer(dist);
    try {
      const appResponse = await fetch(`${baseUrl}/webapps/music/index.html`);
      assert.equal(appResponse.status, 200);
      assert.match(await appResponse.text(), /<h1>Music<\/h1>/);

      const outsideResponse = await fetch(`${baseUrl}/%2e%2e%2fprivate.txt`);
      assert.notEqual(outsideResponse.status, 200);

      await mkdir(path.join(dist, 'extensions', 'sample'), { recursive: true });
      await writeFile(
        path.join(dist, 'extensions', 'sample', 'devtools.html'),
        '<html><head><script src="./build/main.js"></script></head><body></body></html>',
      );
      const devtoolsPage = await fetch(
        `${baseUrl}/extensions/sample/devtools.html?__omniscience_devtools_extension=1`,
        {
          headers: {
            Origin: 'http://127.0.0.1:1420',
            Referer: 'http://127.0.0.1:1420/omniscience/devtools-frontend/devtools_app.html',
            'Sec-Fetch-Dest': 'iframe',
          },
        },
      );
      assert.equal(devtoolsPage.status, 200);
      const devtoolsHtml = await devtoolsPage.text();
      assert.match(devtoolsHtml, /devtools-extension-bootstrap\.js/);
      assert.match(devtoolsHtml, /type="application\/x-omniscience-deferred"/);
      assert.doesNotMatch(devtoolsHtml, /src="\.\/build\/main\.js"/);

      const bootstrapResponse = await fetch(
        `${baseUrl}/__omniscience/devtools-extension-bootstrap.js`,
      );
      const bootstrap = await bootstrapResponse.text();
      const listeners = new Map();
      const loadedScripts = [];
      const placeholder = {
        dataset: {
          omniscienceDeferred: Buffer.from('<script src="./build/main.js"></script>').toString('base64'),
        },
        replaceWith(script) {
          loadedScripts.push(script);
          queueMicrotask(() => script.listeners.load());
        },
      };
      const document = {
        readyState: 'complete',
        querySelectorAll: () => [placeholder],
        createElement(tagName) {
          if (tagName === 'template') {
            return {
              set innerHTML(_html) {
                this.content = {
                  querySelector: () => ({
                    attributes: [{ name: 'src', value: './build/main.js' }],
                    async: false,
                    src: './build/main.js',
                    textContent: '',
                  }),
                };
              },
            };
          }
          return {
            listeners: {},
            setAttribute(name, value) {
              if (name === 'src') this.src = value;
            },
            addEventListener(name, listener) {
              this.listeners[name] = listener;
            },
          };
        },
      };
      const parent = { postMessage() {} };
      const window = {
        addEventListener(name, listener) {
          listeners.set(name, listener);
        },
      };
      vm.runInNewContext(bootstrap, {
        atob,
        document,
        location: { origin: 'http://ext-sample.localhost:12345' },
        parent,
        TextDecoder,
        Uint8Array,
        window,
      });
      assert.equal(loadedScripts.length, 0);
      await listeners.get('message')({
        source: parent,
        origin: 'http://ext-sample.localhost:12345',
        data: {
          type: '__omniscience_devtools_extension_api__',
          origin: 'http://ext-sample.localhost:12345',
          script: '(function(injectedScriptId) { window.__extensionApiReady = injectedScriptId; })',
          injectedScriptId: 37,
        },
      });
      assert.equal(window.__extensionApiReady, 37);
      assert.equal(loadedScripts.length, 1);
      assert.equal(loadedScripts[0].src, './build/main.js');
    } finally {
      await new Promise((resolve, reject) => {
        server.close((error) => error ? reject(error) : resolve());
      });

      test('serves only declared extension web-accessible resources cross-origin', async () => {
        const root = await mkdtemp(path.join(os.tmpdir(), 'omni-extension-resources-'));
        const dist = path.join(root, 'dist');
        const extension = path.join(dist, 'extensions', 'sample');
        try {
          await mkdir(extension, { recursive: true });
          await writeFile(path.join(extension, 'manifest.json'), JSON.stringify({
            manifest_version: 3,
            name: 'Sample',
            version: '1.0',
            web_accessible_resources: [{
              resources: ['settings.json'],
              matches: ['https://allowed.example/*'],
            }],
          }));
          await writeFile(path.join(extension, 'settings.json'), '{"enabled":true}');
          await writeFile(path.join(extension, 'private.js'), 'window.private = true;');
          const { server, baseUrl } = await startFileServer(dist);
          try {
            const allowed = await fetch(`${baseUrl}/extensions/sample/settings.json`, {
              headers: {
                Origin: 'https://allowed.example',
                Referer: 'https://allowed.example/page',
              },
            });
            assert.equal(allowed.status, 200);
            assert.equal(allowed.headers.get('access-control-allow-origin'), 'https://allowed.example');

            const undeclared = await fetch(`${baseUrl}/extensions/sample/private.js`, {
              headers: {
                Origin: 'https://allowed.example',
                Referer: 'https://allowed.example/page',
              },
            });
            assert.equal(undeclared.status, 403);

            const wrongHost = await fetch(`${baseUrl}/extensions/sample/settings.json`, {
              headers: {
                Origin: 'https://other.example',
                Referer: 'https://other.example/page',
              },
            });
            assert.equal(wrongHost.status, 403);
          } finally {
            await new Promise((resolve, reject) => {
              server.close((error) => error ? reject(error) : resolve());
            });
          }
        } finally {
          await rm(root, { recursive: true, force: true });
        }
      });

      test('does not handle extension storage or theme settings now owned by Rust', async () => {
        for (const method of [
          'extension-storage-get',
          'extension-storage-set',
          'get-theme',
          'set-theme',
        ]) {
          await assert.rejects(
            handleRequest({ method }, 'C:\\Omniscience'),
            /Unknown Node\.js sidecar method/,
          );
        }
      });
    }
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});
