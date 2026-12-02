(() => {
  const extensions = __OMNI_EXTENSION_CONFIG__;
  const executors = __OMNI_EXTENSION_EXECUTORS__;
  const apiToken = __OMNI_EXTENSION_API_TOKEN__;
  const target = __OMNI_TARGET__;
  if (document.__omniExtensionsInitialized) return;
  document.__omniExtensionsInitialized = true;

  const invoke = window.__TAURI__?.core?.invoke;
  const contextMenuEntries = new Map();

  function matches(pattern, href) {
    let url;
    try {
      url = new URL(href);
    } catch {
      return false;
    }
    if (pattern === '<all_urls>') {
      return ['http:', 'https:', 'file:', 'ftp:', 'tauri:', 'asset:'].includes(url.protocol);
    }

    const match = pattern.match(/^([^:]+):\/\/([^/]*)(\/.*)$/);
    if (!match) return false;
    const schemeMatches = match[1] === '*'
      ? ['http:', 'https:'].includes(url.protocol)
      : url.protocol === `${match[1]}:`;
    if (!schemeMatches) return false;

    const host = match[2].toLowerCase();
    const hostname = url.hostname.toLowerCase();
    if (host && host !== '*') {
      if (host.startsWith('*.')) {
        const suffix = host.slice(2);
        if (hostname !== suffix && !hostname.endsWith(`.${suffix}`)) return false;
      } else if (hostname !== host) {
        return false;
      }
    }

    const pathPattern = new RegExp(
      `^${match[3].replace(/[.+?^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*')}$`,
    );
    return pathPattern.test(url.pathname);
  }

  function eventFor(listeners) {
    return {
      addListener(listener) {
        if (typeof listener === 'function') listeners.add(listener);
      },
      removeListener(listener) {
        listeners.delete(listener);
      },
      hasListener(listener) {
        return listeners.has(listener);
      },
      dispatch(...args) {
        for (const listener of [...listeners]) {
          try {
            listener(...args);
          } catch (error) {
            console.error('[extensions] event listener failed:', error);
          }
        }
      },
    };
  }

  function createMessageId() {
    return globalThis.crypto?.randomUUID?.()
      || `${Date.now()}-${Math.random().toString(36).slice(2)}`;
  }

  function installContextMenuSupport(extension) {
    if (target !== 'webapps' || !extension.permissions?.includes('contextMenus')
      || !extension.hostPermissions?.some((pattern) => matches(pattern, location.href))) {
      return;
    }

    const refresh = () => invoke('extension_context_menus_get', {
      extensionId: extension.id,
      apiToken,
    }).then((items) => contextMenuEntries.set(extension.id, items))
      .catch((error) => console.error('[extensions] context menu load failed:', error));

    if (window.__TAURI__?.event?.listen) {
      window.__TAURI__.event.listen('extension-context-menus-changed', ({ payload }) => {
        if (payload?.extensionId === extension.id) void refresh();
      }).catch((error) =>
        console.error('[extensions] context menu subscription failed:', error));
    }
    void refresh();

    window.addEventListener('contextmenu', (event) => {
      const selectionText = String(window.getSelection?.() || '');
      const items = contextMenuEntries.get(extension.id) || [];
      const matchingItems = items.filter((item) => {
        const contexts = item.contexts || ['page'];
        return contexts.includes('all')
          || contexts.includes('page')
          || (selectionText && contexts.includes('selection'));
      });
      if (!matchingItems.length) return;
      event.preventDefault();

      document.querySelectorAll('[data-omni-extension-menu]').forEach((menu) => menu.remove());
      const menu = document.createElement('div');
      menu.dataset.omniExtensionMenu = extension.id;
      Object.assign(menu.style, {
        position: 'fixed',
        left: `${event.clientX}px`,
        top: `${event.clientY}px`,
        zIndex: '2147483647',
        minWidth: '180px',
        padding: '4px',
        border: '1px solid #777',
        borderRadius: '6px',
        background: '#252525',
        color: '#fff',
        boxShadow: '0 4px 16px #0008',
        font: '13px sans-serif',
      });
      for (const item of matchingItems) {
        const button = document.createElement('button');
        button.type = 'button';
        button.textContent = item.title;
        Object.assign(button.style, {
          display: 'block',
          width: '100%',
          padding: '7px 10px',
          border: '0',
          background: 'transparent',
          color: 'inherit',
          textAlign: 'left',
          cursor: 'pointer',
        });
        button.addEventListener('click', () => {
          void invoke('extension_context_menus_clicked', {
            extensionId: extension.id,
            info: {
              menuItemId: item.id,
              pageUrl: location.href,
              selectionText,
              linkUrl: event.target.closest?.('a')?.href || undefined,
              frameId: 0,
            },
            apiToken,
          }).catch((error) =>
            console.error('[extensions] context menu action failed:', error));
          menu.remove();
        });
        menu.appendChild(button);
      }
      document.body.appendChild(menu);
      const closeMenu = () => menu.remove();
      setTimeout(() => {
        window.addEventListener('click', closeMenu, { once: true });
        window.addEventListener('blur', closeMenu, { once: true });
      }, 0);
    });
  }

  function makeApi(id) {
    const storageListeners = new Set();
    const storageCache = { local: {}, sync: {} };
    const messageListeners = new Set();
    const pendingMessages = new Map();
    const fallbackKey = `__omniscience_extension_storage__${id}`;
    const fallbackRead = (area = 'local') => {
      try {
        return JSON.parse(localStorage.getItem(`${fallbackKey}:${area}`) || '{}');
      } catch {
        return {};
      }
    };
    const notifyStorageChanged = (changes, area) => {
      for (const listener of storageListeners) {
        try {
          listener(changes, area);
        } catch (error) {
          console.error('[extensions] storage listener failed:', error);
        }
      }
    };

    function updateStorageCache(values, keys, area) {
      const cache = storageCache[area];
      if (keys == null) {
        for (const key of Object.keys(cache)) delete cache[key];
      } else {
        const requestedKeys = typeof keys === 'string'
          ? [keys]
          : Array.isArray(keys)
            ? keys.map(String)
            : typeof keys === 'object'
              ? Object.keys(keys)
              : [];
        for (const key of requestedKeys) {
          if (!Object.hasOwn(values, key)) delete cache[key];
        }
      }
      Object.assign(cache, values);
      return values;
    }

    const readStorage = (keys, area) => {
      const result = invoke
        ? invoke('extension_storage_get', {
        extensionId: id,
        keys: keys ?? null,
        area,
        apiToken,
      })
        : Promise.resolve(readFallbackStorage(keys, area));
      return result.then((values) => updateStorageCache(values, keys, area));
    };

    const writeStorage = (payload, area) => {
      if (invoke) {
        return invoke('extension_storage_set', {
          extensionId: id,
          items: payload.items || {},
          removeKeys: payload.removeKeys || [],
          clear: payload.clear === true,
          area,
          apiToken,
        });
      }
      const previous = fallbackRead(area);
      const updated = payload.clear ? {} : { ...previous, ...(payload.items || {}) };
      for (const key of payload.removeKeys || []) delete updated[key];
      const changes = {};
      const changedKeys = new Set([
        ...Object.keys(payload.items || {}),
        ...(payload.removeKeys || []),
        ...(payload.clear ? Object.keys(previous) : []),
      ]);
      for (const key of changedKeys) {
        if (Object.hasOwn(previous, key)) changes[key] = { oldValue: previous[key] };
        if (Object.hasOwn(updated, key)) {
          changes[key] = { ...changes[key], newValue: updated[key] };
        }
      }
      localStorage.setItem(`${fallbackKey}:${area}`, JSON.stringify(updated));
      updateStorageCache(updated, null, area);
      notifyStorageChanged(changes, area);
      return Promise.resolve();
    };

    function readFallbackStorage(keys, area) {
      const values = fallbackRead(area);
      if (keys == null) return values;
      if (typeof keys === 'string') {
        return Object.hasOwn(values, keys) ? { [keys]: values[keys] } : {};
      }
      if (Array.isArray(keys)) {
        return Object.fromEntries(keys
          .filter((key) => Object.hasOwn(values, key))
          .map((key) => [key, values[key]]));
      }
      if (typeof keys === 'object') {
        return Object.fromEntries(Object.entries(keys)
          .map(([key, fallback]) => [key, Object.hasOwn(values, key) ? values[key] : fallback]));
      }
      return {};
    }

    function makeStorageArea(area) {
      return {
        get(keys, callback) {
          const promise = readStorage(keys, area);
          if (typeof callback === 'function') {
            promise.then(callback).catch((error) =>
              console.error(`[extensions] storage.${area}.get failed:`, error));
          }
          return promise;
        },
        set(items, callback) {
          const promise = writeStorage({ items }, area);
          if (typeof callback === 'function') {
            promise.then(() => callback()).catch((error) =>
              console.error(`[extensions] storage.${area}.set failed:`, error));
          }
          return promise;
        },
        remove(keys, callback) {
          const promise = writeStorage({
            removeKeys: Array.isArray(keys) ? keys : [keys],
          }, area);
          if (typeof callback === 'function') {
            promise.then(() => callback()).catch((error) =>
              console.error(`[extensions] storage.${area}.remove failed:`, error));
          }
          return promise;
        },
        clear(callback) {
          const promise = writeStorage({ clear: true }, area);
          if (typeof callback === 'function') {
            promise.then(() => callback()).catch((error) =>
              console.error(`[extensions] storage.${area}.clear failed:`, error));
          }
          return promise;
        },
      };
    }

    if (window.__TAURI__?.event?.listen) {
      window.__TAURI__.event.listen('extension-storage-changed', async ({ payload }) => {
        if (payload?.extensionId !== id) return;
        const area = payload.area || 'local';
        const keys = Array.isArray(payload.keys) ? payload.keys : [];
        const previous = { ...storageCache[area] };
        const current = await readStorage(keys, area);
        const changes = {};
        for (const key of keys) {
          const oldExists = Object.hasOwn(previous, key);
          const newExists = Object.hasOwn(current, key);
          if (oldExists && newExists && Object.is(previous[key], current[key])) continue;
          if (oldExists) changes[key] = { oldValue: previous[key] };
          if (newExists) changes[key] = { ...changes[key], newValue: current[key] };
        }
        notifyStorageChanged(changes, area);
      }).catch((error) =>
        console.error('[extensions] storage event subscription failed:', error));
    }

    const runtime = {
      id,
      getURL(path = '') {
        const cleanPath = String(path).replace(/^\/+/, '');
        const encodedPath = cleanPath.split('/').map(encodeURIComponent).join('/');
        const resourceBase = extensions.find((extension) => extension.id === id)?.resourceBaseUrl;
        const extensionPath = `/extensions/${encodeURIComponent(id)}/${encodedPath}`;
        if (resourceBase) return `${resourceBase}${extensionPath}`;
        const pagePath = location.pathname.match(
          new RegExp(`^(.*?/extensions/${id.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}/)`),
        );
        return pagePath
          ? `${location.origin}${pagePath[1]}${encodedPath}`
          : `${location.origin}${extensionPath}`;
      },
      onMessage: eventFor(messageListeners),
      sendMessage(message, callback) {
        const messageId = createMessageId();
        const responsePromise = new Promise((resolve) => {
          pendingMessages.set(messageId, { resolve });
        });
        const promise = invoke('extension_runtime_send_message', {
          extensionId: id,
          message,
          messageId,
          apiToken,
        }).then(() => responsePromise).catch((error) => {
          pendingMessages.delete(messageId);
          throw error;
        });
        if (typeof callback === 'function') {
          promise.then((response) => callback(response)).catch((error) =>
            console.error('[extensions] runtime.sendMessage failed:', error));
        }
        return promise;
      },
      onInstalled: eventFor(new Set()),
      onConnect: eventFor(new Set()),
      connect(options = {}) {
        const portId = globalThis.crypto?.randomUUID?.()
          || `${Date.now()}-${Math.random().toString(36).slice(2)}`;
        const port = makePort(id, portId, options.name || '', {});
        invoke('extension_runtime_connect', {
          extensionId: id,
          portId,
          name: options.name || '',
          apiToken,
        }).catch((error) => console.error('[extensions] runtime.connect failed:', error));
        return port;
      },
      lastError: null,
    };
    const local = makeStorageArea('local');
    const sync = makeStorageArea('sync');

    const storage = {
      local,
      sync,
      onChanged: eventFor(storageListeners),
    };
    const tabs = {
      create(properties, callback) {
        const promise = invoke('extension_tabs_create', {
          extensionId: id,
          url: new URL(properties.url, runtime.getURL('')).href,
          active: properties.active,
          apiToken,
        });
        if (typeof callback === 'function') {
          promise.then(callback).catch((error) =>
            console.error('[extensions] tabs.create failed:', error));
        }
        return promise;
      },
      update(tabId, properties, callback) {
        const promise = invoke('extension_tabs_update', {
          extensionId: id,
          tabId,
          active: properties.active,
          apiToken,
        });
        if (typeof callback === 'function') {
          promise.then(callback).catch((error) =>
            console.error('[extensions] tabs.update failed:', error));
        }
        return promise;
      },
      sendMessage(tabId, message, options = {}, callback) {
        if (typeof options === 'function') {
          callback = options;
          options = {};
        }
        const messageId = createMessageId();
        const responsePromise = new Promise((resolve) => {
          pendingMessages.set(messageId, { resolve });
        });
        const promise = invoke('extension_tabs_send_message', {
          extensionId: id,
          tabId,
          message,
          messageId,
          frameId: options.frameId,
          apiToken,
        }).then(() => responsePromise).catch((error) => {
          pendingMessages.delete(messageId);
          throw error;
        });
        if (typeof callback === 'function') {
          promise.then((response) => callback(response)).catch((error) =>
            console.error('[extensions] tabs.sendMessage failed:', error));
        }
        return promise;
      },
      onUpdated: eventFor(new Set()),
    };
    const scripting = {
      executeScript(details) {
        if (!details.target || !Number.isInteger(details.target.tabId)
          || typeof details.func !== 'function') {
          return Promise.reject(new Error('scripting.executeScript requires target.tabId and func'));
        }
        return invoke('extension_scripting_execute', {
          extensionId: id,
          tabId: details.target.tabId,
          functionSource: details.func.toString(),
          args: details.args || [],
          apiToken,
        });
      },
      insertCSS(details) {
        if (!details.target || !Number.isInteger(details.target.tabId)
          || typeof details.css !== 'string') {
          return Promise.reject(new Error('scripting.insertCSS requires target.tabId and css'));
        }
        return invoke('extension_scripting_insert_css', {
          extensionId: id,
          tabId: details.target.tabId,
          css: details.css,
          apiToken,
        });
      },
    };
    const contextMenus = {
      create(item, callback) {
        const promise = invoke('extension_context_menus_create', {
          extensionId: id,
          item,
          apiToken,
        });
        if (typeof callback === 'function') {
          promise.then(() => callback()).catch((error) =>
            console.error('[extensions] contextMenus.create failed:', error));
        }
        return promise;
      },
      remove(itemId, callback) {
        const promise = invoke('extension_context_menus_remove', {
          extensionId: id,
          itemId: String(itemId),
          apiToken,
        });
        if (typeof callback === 'function') {
          promise.then(() => callback()).catch((error) =>
            console.error('[extensions] contextMenus.remove failed:', error));
        }
        return promise;
      },
      onClicked: eventFor(new Set()),
    };
    const action = { onClicked: eventFor(new Set()) };

    function subscribe(name, listener) {
      if (!window.__TAURI__?.event?.listen) return;
      window.__TAURI__.event.listen(name, ({ payload }) => {
        if (payload?.extensionId === id) listener(payload);
      }).catch((error) =>
        console.error(`[extensions] ${name} subscription failed:`, error));
    }

    function dispatchMessage(message, sender, messageId, responseTo) {
      let responded = false;
      let listenerReturnedTrue = false;
      const sendResponse = (response) => {
        if (responded || !messageId || !responseTo) return;
        responded = true;
        void invoke('extension_runtime_respond_message', {
          extensionId: id,
          responseTo,
          messageId,
          response: response === undefined ? null : response,
          responseIsUndefined: response === undefined,
          apiToken,
        }).catch((error) =>
          console.error('[extensions] runtime message response failed:', error));
      };
      for (const listener of [...messageListeners]) {
        try {
          const result = listener(message, sender, sendResponse);
          if (result === true) {
            listenerReturnedTrue = true;
          } else if (result && typeof result.then === 'function') {
            listenerReturnedTrue = true;
            result.then(sendResponse).catch((error) =>
              console.error('[extensions] runtime message listener failed:', error));
          }
        } catch (error) {
          console.error('[extensions] runtime message listener failed:', error);
        }
      }
      if (!responded && !listenerReturnedTrue) sendResponse(undefined);
    }

    subscribe('extension-runtime-message', ({ message, sender, messageId, responseTo }) => {
      if (target === 'background') {
        dispatchMessage(message, sender, messageId, responseTo);
      }
    });
    subscribe('extension-tab-message', ({
      message, sender, messageId, responseTo,
    }) => dispatchMessage(message, sender || {}, messageId, responseTo));
    subscribe('extension-runtime-message-response', ({
      messageId, response, responseIsUndefined,
    }) => {
      const pending = pendingMessages.get(messageId);
      if (!pending) return;
      pendingMessages.delete(messageId);
      pending.resolve(responseIsUndefined ? undefined : response);
    });
    subscribe('extension-tabs-updated', ({ tabId, changeInfo, tab }) => {
      if (target === 'background') tabs.onUpdated.dispatch(tabId, changeInfo, tab);
    });
    subscribe('extension-context-menu-clicked', ({ info, tab }) => {
      if (target === 'background') contextMenus.onClicked.dispatch(info, tab);
    });
    subscribe('extension-action-clicked', ({ tab }) => {
      if (target === 'background') action.onClicked.dispatch(tab);
    });
    subscribe('extension-runtime-connect', ({ portId, name, sender }) => {
      runtime.onConnect.dispatch(makePort(id, portId, name, sender));
    });
    subscribe('extension-runtime-port-message', ({ portId, message }) => {
      dispatchPortMessage(id, portId, message);
    });
    subscribe('extension-runtime-port-disconnect', ({ portId }) => {
      disconnectPort(id, portId);
    });
    return {
      runtime,
      storage,
      tabs,
      scripting,
      contextMenus,
      action,
      webview: window.chrome?.webview,
    };
  }

  const ports = new Map();
  function makePort(id, portId, name, sender) {
    const messageListeners = new Set();
    const disconnectListeners = new Set();
    const port = {
      name,
      sender,
      onMessage: eventFor(messageListeners),
      onDisconnect: eventFor(disconnectListeners),
      postMessage(message) {
        return invoke('extension_runtime_port_message', {
          extensionId: id,
          portId,
          message,
          apiToken,
        });
      },
      disconnect() {
        return invoke('extension_runtime_disconnect', {
          extensionId: id,
          portId,
          apiToken,
        });
      },
    };
    ports.set(`${id}:${portId}`, port);
    window.addEventListener('beforeunload', () => {
      void port.disconnect().catch((error) =>
        console.error('[extensions] runtime port disconnect failed:', error));
    }, { once: true });
    return port;
  }

  function dispatchPortMessage(id, portId, message) {
    ports.get(`${id}:${portId}`)?.onMessage.dispatch(message);
  }

  function disconnectPort(id, portId) {
    const port = ports.get(`${id}:${portId}`);
    if (!port) return;
    ports.delete(`${id}:${portId}`);
    port.onDisconnect.dispatch(port);
  }

  const extensionPage = extensions.find((extension) => {
    if (extension.resourceBaseUrl) {
      try {
        const base = new URL(extension.resourceBaseUrl);
        return location.origin === base.origin
          && location.pathname.startsWith(`/extensions/${encodeURIComponent(extension.id)}/`);
      } catch {
        return false;
      }
    }
    return location.pathname.match(
      new RegExp(`(?:^|/)extensions/${extension.id.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}/`),
    );
  });
  if (extensionPage) {
    const extensionId = extensionPage.id;
    window.chrome = window.chrome || {};
    Object.assign(window.chrome, makeApi(extensionId));
  }

  const isExtensionPage = Boolean(extensionPage);
  for (const [extensionIndex, extension] of extensions.entries()) {
    if (target === 'background') {
      const backgroundId = new URL(location.href).searchParams.get('extension');
      if (extension.id !== backgroundId || !extension.background) continue;
      const startBackground = () => {
        const script = document.createElement('script');
        script.type = extension.background.type === 'module' ? 'module' : 'text/javascript';
        script.src = api.runtime.getURL(extension.background.serviceWorker);
        script.onload = () => {
          const versionKey = '__omniscience_installed_version';
          api.storage.local.get(versionKey, (stored) => {
            const previousVersion = stored[versionKey];
            const reason = previousVersion == null ? 'install'
              : previousVersion === extension.version ? null : 'update';
            api.storage.local.set({ [versionKey]: extension.version }, () => {
              if (reason) {
                api.runtime.onInstalled.dispatch({ reason, previousVersion });
              }
            });
          });
        };
        script.onerror = () => console.error(
          '[extensions] background script failed to load:',
          extension.id,
          extension.background.serviceWorker,
        );
        (document.head || document.documentElement).appendChild(script);
      };
      const api = extensionPage?.id === extension.id ? window.chrome : makeApi(extension.id);
      installContextMenuSupport(extension);
      Object.assign(window.chrome || (window.chrome = {}), api);
      if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', startBackground, { once: true });
      } else {
        startBackground();
      }
      continue;
    }
    if (extension.targets?.[target] !== true) continue;
    const api = makeApi(extension.id);

    const runEntry = (section, entry, entryIndex) => {
      if (!entry.matches.some((pattern) => matches(pattern, location.href))) return;
      for (const css of entry.css || []) {
        const style = document.createElement('style');
        style.dataset.omniExtension = extension.id;
        style.textContent = css;
        const appendStyle = () => {
          const parent = document.head || document.documentElement;
          if (!parent) return false;
          const nonce = document.querySelector('script[nonce]')?.nonce;
          if (nonce) style.nonce = nonce;
          parent.appendChild(style);
          return true;
        };
        if (!appendStyle()) {
          const observer = new MutationObserver(() => {
            if (appendStyle()) observer.disconnect();
          });
          observer.observe(document, { childList: true, subtree: true });
        }
      }
      const execute = executors[extensionIndex]?.[section]?.[entryIndex];
      if (typeof execute !== 'function') {
        console.error(`[extensions] ${section} executor is unavailable:`, extension.id, entryIndex);
        return;
      }
      const chromeApi = api;
      if (extensionPage?.id === extension.id) {
        window.chrome = window.chrome || {};
        Object.assign(window.chrome, api);
      }
      try {
        execute.call(window, chromeApi);
      } catch (error) {
        console.error(`[extensions] ${section} script failed:`, extension.id, error);
      }
    }

    for (const [entryIndex, entry] of (extension.preloads || []).entries()) {
      runEntry('preloads', entry, entryIndex);
    }

    if (isExtensionPage) continue;
    for (const [entryIndex, entry] of (extension.contentScripts || []).entries()) {
      const run = () => runEntry('contentScripts', entry, entryIndex);
      if (entry.runAt === 'document_start') {
        run();
      } else if (entry.runAt === 'document_end') {
        if (document.readyState === 'loading') {
          document.addEventListener('DOMContentLoaded', run, { once: true });
        } else {
          run();
        }
      } else if (document.readyState === 'complete') {
        setTimeout(run, 0);
      } else {
        window.addEventListener('load', run, { once: true });
      }
    }
  }
})();
