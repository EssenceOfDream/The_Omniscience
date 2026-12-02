import { createReadStream } from 'node:fs';
import { createServer } from 'node:http';
import { readFile, stat } from 'node:fs/promises';
import path from 'node:path';
import contentTypes from './contentTypes.mjs';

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
  const server = createServer(async (request, response) => {
    if (request.method !== 'GET' && request.method !== 'HEAD') {
      response.writeHead(405, { Allow: 'GET, HEAD' }).end();
      return;
    }

    let pathname;
    try {
      pathname = decodeURIComponent(new URL(request.url, 'http://127.0.0.1').pathname);
    } catch {
      response.writeHead(400).end('Invalid URL');
      return;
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
      if (!(await isWebAccessibleResource(distRoot, pathname, pageUrl))) {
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
        response.writeHead(404).end('Not found');
        return;
      }

      const contentType = contentTypes.get(path.extname(filePath).toLowerCase())
        || 'application/octet-stream';
      response.writeHead(200, {
        'Content-Length': info.size,
        'Content-Type': contentTypes.get(path.extname(filePath).toLowerCase())
          || 'application/octet-stream',
        'X-Content-Type-Options': 'nosniff',
        ...corsHeaders,
      });
      if (request.method === 'HEAD') {
        response.end();
        return;
      }
      createReadStream(filePath).pipe(response);
    } catch (error) {
      if (error.code === 'ENOENT' || error.code === 'ENOTDIR') {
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