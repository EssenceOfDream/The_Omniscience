import { createHash } from 'node:crypto';
import { createReadStream } from 'node:fs';
import { createServer } from 'node:http';
import { readFile, readdir, stat } from 'node:fs/promises';
import path from 'node:path';
import contentTypes from './contentTypes.mjs';

async function getDevtoolsExtensionRoots(distRoot) {
  const roots = new Map();
  for (const category of ['extensions', 'componentextensions']) {
    let entries;
    try {
      entries = await readdir(path.join(distRoot, category), { withFileTypes: true });
    } catch (error) {
      if (error.code === 'ENOENT') continue;
      throw error;
    }

    for (const entry of entries) {
      if (!entry.isDirectory() || entry.name.startsWith('.')) continue;
      const extensionDirectory = path.join(distRoot, category, entry.name);
      let manifest;
      try {
        manifest = JSON.parse(await readFile(path.join(extensionDirectory, 'manifest.json'), 'utf8'));
      } catch (error) {
        if (error.code === 'ENOENT') continue;
        if (error instanceof SyntaxError) {
          console.error(`[extension host] invalid manifest in ${category}/${entry.name}:`, error);
          continue;
        }
        throw error;
      }
      if (!manifest || typeof manifest !== 'object' || Array.isArray(manifest)
        || typeof manifest.devtools_page !== 'string' || !manifest.devtools_page) continue;

      const extensionId = category === 'componentextensions'
        ? `componentextension-${entry.name}`
        : entry.name;
      const hostId = createHash('sha256').update(extensionId).digest('hex').slice(0, 20);
      roots.set(`ext-${hostId}.localhost`, path.posix.join(category, entry.name));
    }
  }
  return roots;
}

const devtoolsExtensionBootstrap = `(() => {
  const extensionOrigin = location.origin;
  async function loadDeferredScripts() {
    if (document.readyState === 'loading') {
      await new Promise((resolve) => {
        document.addEventListener('DOMContentLoaded', resolve, { once: true });
      });
    }

    for (const placeholder of document.querySelectorAll('script[data-omniscience-deferred]')) {
      const binary = atob(placeholder.dataset.omniscienceDeferred);
      const bytes = Uint8Array.from(binary, (character) => character.charCodeAt(0));
      const template = document.createElement('template');
      template.innerHTML = new TextDecoder().decode(bytes);
      const original = template.content.querySelector('script');
      if (!original) {
        console.error('[extensions] invalid deferred DevTools extension script');
        continue;
      }

      const script = document.createElement('script');
      for (const attribute of original.attributes) {
        script.setAttribute(attribute.name, attribute.value);
      }
      script.async = original.async;
      script.textContent = original.textContent;
      if (original.src) {
        await new Promise((resolve, reject) => {
          script.addEventListener('load', resolve, { once: true });
          script.addEventListener('error', () => reject(
            new Error(\`Could not load DevTools extension script: \${script.src}\`),
          ), { once: true });
          placeholder.replaceWith(script);
        });
      } else {
        placeholder.replaceWith(script);
      }
    }
  }

  window.addEventListener('message', async (event) => {
    const message = event.data;
    if (event.source !== parent
      || message?.type !== '__omniscience_devtools_extension_api__'
      || message.origin !== extensionOrigin
      || typeof message.script !== 'string') return;
    if (!Number.isSafeInteger(message.injectedScriptId)) {
      console.error('[extensions] invalid DevTools extension API script id');
      return;
    }
    try {
      const installAPI = (0, eval)(message.script);
      if (typeof installAPI !== 'function') {
        throw new TypeError('DevTools extension API did not return an installer');
      }
      installAPI(message.injectedScriptId);
    } catch (error) {
      console.error('[extensions] DevTools extension API initialization failed:', error);
      return;
    }
    try {
      await loadDeferredScripts();
    } catch (error) {
      console.error('[extensions] DevTools extension startup failed:', error);
    }
  });
  parent.postMessage({
    type: '__omniscience_devtools_extension_ready__',
    origin: extensionOrigin,
  }, '*');
})();`;

function patternMatches(pattern, url) {
  if (pattern === '<all_urls>') {
    return ['http:', 'https:'].includes(url.protocol);
  }
  const match = pattern.match(/^([^:]+):\/\/([^/]+)(\/.*)$/);
  if (!match) return false;
  const schemeMatches = match[1] === '*'
    ? ['http:', 'https:'].includes(url.protocol)
    : url.protocol === `${match[1]}:`;
  if (!schemeMatches) return false;
  const host = match[2].toLowerCase();
  const hostname = url.hostname.toLowerCase();
  if (host !== '*' && host.startsWith('*.')) {
    const suffix = host.slice(2);
    if (hostname !== suffix && !hostname.endsWith(`.${suffix}`)) return false;
  } else if (host !== '*' && hostname !== host) {
    return false;
  }
  const pathPattern = new RegExp(
    `^${match[3].replace(/[.+?^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*')}$`,
  );
  return pathPattern.test(url.pathname);
}

async function isWebAccessibleResource(distRoot, pathname, pageUrl) {
  const resourceMatch = pathname.match(/^\/(extensions|componentextensions)\/([^/]+)\/(.+)$/);
  if (!resourceMatch) return false;
  const [, category, extensionId, resourcePath] = resourceMatch;
  let manifest;
  try {
    manifest = JSON.parse(await readFile(
      path.join(distRoot, category, extensionId, 'manifest.json'),
      'utf8',
    ));
  } catch {
    return false;
  }
  return (manifest.web_accessible_resources || []).some((entry) => {
    if (!Array.isArray(entry.resources) || !Array.isArray(entry.matches)) return false;
    const resourceAllowed = entry.resources.some((resource) => {
      const regex = new RegExp(
        `^${resource.replace(/[.+?^${}()|[\]\\]/g, '\\$&').replace(/\*/g, '.*')}$`,
      );
      return regex.test(resourcePath);
    });
    return resourceAllowed && entry.matches.some((pattern) => patternMatches(pattern, pageUrl));
  });
}

export default async function (distRoot) {
  const devtoolsExtensionRoots = await getDevtoolsExtensionRoots(distRoot);
  const server = createServer(async (request, response) => {
    if (request.method !== 'GET' && request.method !== 'HEAD') {
      response.writeHead(405, { Allow: 'GET, HEAD' }).end();
      return;
    }

    let requestUrl;
    try {
      requestUrl = new URL(request.url, 'http://127.0.0.1');
    } catch {
      response.writeHead(400).end('Invalid URL');
      return;
    }
    let pathname;
    try {
      pathname = decodeURIComponent(requestUrl.pathname);
    } catch {
      response.writeHead(400).end('Invalid URL');
      return;
    }

    if (pathname === '/__omniscience/devtools-extension-bootstrap.js') {
      response.writeHead(200, {
        'Content-Type': 'text/javascript; charset=utf-8',
        'Content-Length': Buffer.byteLength(devtoolsExtensionBootstrap),
        'X-Content-Type-Options': 'nosniff',
      });
      response.end(devtoolsExtensionBootstrap);
      return;
    }

    let requestHost;
    try {
      requestHost = new URL(`http://${request.headers.host}`).hostname.toLowerCase();
    } catch {
      response.writeHead(400).end('Invalid host');
      return;
    }
    const extensionRoot = devtoolsExtensionRoots.get(requestHost);
    if (extensionRoot && !pathname.startsWith('/extensions/')
      && !pathname.startsWith('/componentextensions/')) {
      const extensionPath = path.posix.normalize(
        `${extensionRoot}/${pathname.replace(/^\/+/, '')}`,
      );
      if (extensionPath !== extensionRoot && !extensionPath.startsWith(`${extensionRoot}/`)) {
        response.writeHead(403).end('Forbidden');
        return;
      }
      pathname = `/${extensionPath}`;
    }

    const origin = request.headers.origin;
    const referer = request.headers.referer;
    let requestOrigin = origin;
    if (!requestOrigin && referer) {
      try {
        requestOrigin = new URL(referer).origin;
      } catch {
        response.writeHead(403).end('Invalid extension resource referrer');
        return;
      }
    }
    const serverOrigin = `http://${request.headers.host}`;
    const corsHeaders = {};
    if (requestOrigin && requestOrigin !== serverOrigin) {
      let pageUrl;
      try {
        pageUrl = new URL(referer || `${requestOrigin}/`);
      } catch {
        response.writeHead(403).end('Extension resource is not web accessible');
        return;
      }
      const devtoolsFrameNavigation = request.headers['sec-fetch-dest'] === 'iframe'
        && pageUrl.pathname.startsWith('/omniscience/devtools-frontend/');
      if (!devtoolsFrameNavigation
        && !(await isWebAccessibleResource(distRoot, pathname, pageUrl))) {
        response.writeHead(403).end('Extension resource is not web accessible');
        return;
      }
      corsHeaders['Access-Control-Allow-Origin'] = requestOrigin;
      corsHeaders.Vary = 'Origin';
    }

    const filePath = path.resolve(distRoot, `.${pathname}`);
    const relativePath = path.relative(distRoot, filePath);
    if (relativePath.startsWith('..') || path.isAbsolute(relativePath)) {
      response.writeHead(403).end('Forbidden');
      return;
    }

    try {
      const info = await stat(filePath);
      if (!info.isFile()) {
        if (requestUrl.searchParams.get('__omniscience_devtools_extension') === '1') {
          console.error(
            `[extension host] DevTools page is not a file: ${request.headers.host}${requestUrl.pathname}`,
          );
        }
        response.writeHead(404).end('Not found');
        return;
      }

      const isDevtoolsExtensionPage = requestUrl.searchParams.get('__omniscience_devtools_extension') === '1'
        && path.extname(filePath).toLowerCase() === '.html';
      let contents;
      if (isDevtoolsExtensionPage) {
        contents = await readFile(filePath, 'utf8');
        contents = contents.replace(/<script\b[\s\S]*?<\/script\s*>/gi, (script) => {
          const encodedScript = Buffer.from(script, 'utf8').toString('base64');
          return `<script type="application/x-omniscience-deferred" data-omniscience-deferred="${encodedScript}"></script>`;
        });
        const bootstrapTag = '<script src="/__omniscience/devtools-extension-bootstrap.js"></script>';
        const headIndex = contents.toLowerCase().indexOf('</head>');
        contents = headIndex < 0
          ? `${bootstrapTag}${contents}`
          : `${contents.slice(0, headIndex)}${bootstrapTag}${contents.slice(headIndex)}`;
      }
      const bodyLength = isDevtoolsExtensionPage
        ? Buffer.byteLength(contents)
        : info.size;
      response.writeHead(200, {
        'Content-Length': bodyLength,
        'Content-Type': contentTypes.get(path.extname(filePath).toLowerCase())
          || 'application/octet-stream',
        'X-Content-Type-Options': 'nosniff',
        ...corsHeaders,
      });
      if (request.method === 'HEAD') {
        response.end();
        return;
      }
      if (isDevtoolsExtensionPage) {
        response.end(contents);
      } else {
        createReadStream(filePath).pipe(response);
      }
    } catch (error) {
      if (error.code === 'ENOENT' || error.code === 'ENOTDIR') {
        if (requestUrl.searchParams.get('__omniscience_devtools_extension') === '1') {
          console.error(
            `[extension host] DevTools page not found: ${request.headers.host}${requestUrl.pathname}`,
          );
        }
        response.writeHead(404).end('Not found');
        return;
      }
      response.writeHead(500).end('Could not read requested file');
    }
  });

  await new Promise((resolve, reject) => {
    server.once('error', reject);
    server.listen(0, '127.0.0.1', resolve);
  });
  const address = server.address();
  if (!address || typeof address === 'string') {
    server.close();
    throw new Error('Node.js file server did not bind to a TCP port');
  }
  return {
    server,
    baseUrl: `http://127.0.0.1:${address.port}`,
  };
}