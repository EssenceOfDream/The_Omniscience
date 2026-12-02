import test from 'node:test';
import assert from 'node:assert/strict';
import { createServer } from 'node:net';
import { mkdtemp, mkdir, readFile, rm, stat, writeFile } from 'node:fs/promises';
import vm from 'node:vm';
import os from 'node:os';
import path from 'node:path';
import { WebSocket } from 'ws';
import { handleRequest, startFileServer } from './bridge.mjs';
import getExtensionRuntime from './getExtensionRuntime.mjs';
import loadExtension from './loadExtension.mjs';
import { resolveSettingValues } from '../src/componentextensions/shared/settingValues.js';
import { zipAndSplit } from '../componentapps/omni-archiver/zip.js';
import buildComponentApps from '../main/vite_build.js';
import { resolveForDisplay } from '../src/viewRuntime/paths.js';
import shortcutFromKeyboardEvent from '../componentapps/desktop/components/FileView/shortcutFromKeyboardEvent.mjs';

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
        href: 'http://127.0.0.1:12345/componentextensions/sample/index.html',
        origin: 'http://127.0.0.1:12345',
        pathname: '/componentextensions/sample/index.html',
      },
      URL,
      console,
    });

    assert.equal(
      window.chrome.runtime.getURL('icons/icon.png'),
      'http://127.0.0.1:12345/componentextensions/sample/icons/icon.png',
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

test('enables Omni Theme on componentextension pages', async () => {
  const extension = await loadExtension(process.cwd(), 'omni-theme');
  assert.equal(extension.targets.componentextensions, true);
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

  assert.equal(loadedScripts.length, 1);
  assert.equal(loadedScripts[0].type, 'module');
  assert.equal(loadedScripts[0].src, 'http://127.0.0.1:12345/extensions/legacy/background.js');
  assert.equal(window.chrome.runtime.id, 'legacy');
  assert.equal(typeof window.chrome.tabs.create, 'function');
  assert.equal(typeof window.chrome.scripting.executeScript, 'function');
  assert.equal(typeof window.chrome.contextMenus.create, 'function');
  await window.chrome.tabs.create({ url: './popups/media_mixer/viewer.html', active: true });
  assert.equal(calls[0].command, 'extension_tabs_create');
  assert.equal(
    calls[0].args.url,
    'http://127.0.0.1:12345/extensions/legacy/popups/media_mixer/viewer.html',
  );
  assert.equal(calls[0].args.apiToken, 'test-token');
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
    assert.equal(extension.resourceBaseUrl, 'http://127.0.0.1:12345');
  } finally {
    await rm(root, { recursive: true, force: true });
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
  const distPath = path.join(root, 'dist');
  try {
    for (const directory of [
      path.join(root, 'src'),
      path.join(root, 'public'),
      path.join(root, 'themes'),
      path.join(root, 'webapps'),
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

test('provides archiver enumeration and safely removes output-path probes', async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'omni-archiver-ipc-'));
  const sourcePath = path.join(root, 'sample.txt');
  const outputPath = path.join(root, 'output');
  try {
    await writeFile(sourcePath, 'archive input');
    const context = { projectRoot: process.cwd() };
    const request = (channel, args = []) => handleRequest({
      method: 'componentapp-ipc',
      payload: { appId: 'omni-archiver', channel, args, windowId: 'component-archiver-test' },
    }, context);

    const listing = await request('enumerate', [[sourcePath]]);
    assert.equal(listing.ok, true);
    assert.deepEqual(listing.files.map(({ source, size }) => ({ source, size })), [
      { source: sourcePath, size: Buffer.byteLength('archive input') },
    ]);

    const resolved = await request('resolve-output-path', [outputPath]);
    assert.deepEqual(resolved, { ok: true, path: outputPath });
    assert.deepEqual(await (await import('node:fs/promises')).readdir(outputPath), []);
  } finally {
    await rm(root, { recursive: true, force: true });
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

test('copies, cuts, and pastes desktop files without overwriting existing entries', async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'omni-desktop-clipboard-'));
  const source = path.join(root, 'source');
  const destination = path.join(root, 'destination');
  try {
    await mkdir(source);
    await mkdir(destination);
    await writeFile(path.join(source, 'sample.txt'), 'copied');
    const sourcePath = path.join(source, 'sample.txt');

    await handleRequest({ method: 'copy-files', payload: { paths: [sourcePath] } }, root);
    const copied = await handleRequest({
      method: 'paste-files',
      payload: { dir: destination },
    }, root);
    assert.equal(copied.success, true);
    assert.equal(await readFile(path.join(destination, 'sample.txt'), 'utf8'), 'copied');

    await handleRequest({ method: 'cut-files', payload: { paths: [sourcePath] } }, root);
    assert.deepEqual(await handleRequest({ method: 'get-cut-paths' }, root), [sourcePath]);
    const moved = await handleRequest({
      method: 'paste-files',
      payload: { dir: destination },
    }, root);
    assert.equal(moved.success, false);
    assert.equal(moved.results[0].success, false);
    assert.equal(await readFile(sourcePath, 'utf8'), 'copied');

    await handleRequest({ method: 'clear-cut' }, root);
    assert.deepEqual(await handleRequest({ method: 'get-cut-paths' }, root), []);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
});

test('pastes from a Rust-provided Windows file clipboard snapshot', async () => {
  const root = await mkdtemp(path.join(os.tmpdir(), 'omni-desktop-os-clipboard-'));
  const source = path.join(root, 'source.txt');
  const destination = path.join(root, 'destination');
  const context = {
    platform: 'win32',
    projectRoot: root,
    nativeWindowHost: {
      async request() {
        throw new Error('Windows clipboard access must be handled by Rust');
      },
    },
  };
  try {
    await writeFile(source, 'clipboard');
    await mkdir(destination);
    const result = await handleRequest({
      method: 'paste-files-with-clipboard',
      payload: {
        dir: destination,
        clipboard: { paths: [source], isCut: true },
      },
    }, context);
    assert.equal(result.success, true);
    assert.equal(await readFile(path.join(destination, 'source.txt'), 'utf8'), 'clipboard');
    assert.deepEqual(result.cutPaths, []);
  } finally {
    await rm(root, { recursive: true, force: true });
  }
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
    'open-windows-settings-category',
  ]) {
    await assert.rejects(
      handleRequest({ method, payload: {} }, 'C:\\Omniscience'),
      /Unknown Node\.js sidecar method/,
      `${method} should be routed by the Rust host`,
    );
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
