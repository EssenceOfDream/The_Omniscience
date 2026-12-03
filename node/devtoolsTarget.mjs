function isLoopbackHostname(hostname) {
  return hostname === '127.0.0.1' || hostname === 'localhost' || hostname === '[::1]';
}

export function resolveDevtoolsTarget(entries, targetUrl, expectedPort) {
  if (!Array.isArray(entries)) {
    throw new Error('WebView2 returned an invalid DevTools target list');
  }
  const matches = entries.filter((entry) => entry?.type === 'page' && entry.url === targetUrl);
  if (matches.length === 0) {
    throw new Error('Could not find the selected window in the WebView2 DevTools targets');
  }
  if (matches.length > 1) {
    throw new Error('Multiple WebView2 targets match this window URL; close duplicate pages and retry');
  }

  const target = matches[0];
  if (typeof target.id !== 'string' || !target.id) {
    throw new Error('WebView2 returned a DevTools target without an id');
  }
  let debuggerUrl;
  try {
    debuggerUrl = new URL(target.webSocketDebuggerUrl);
  } catch {
    throw new Error('WebView2 returned an invalid DevTools WebSocket URL');
  }
  if (debuggerUrl.protocol !== 'ws:'
    || !isLoopbackHostname(debuggerUrl.hostname)
    || Number(debuggerUrl.port) !== expectedPort
    || !debuggerUrl.pathname.startsWith('/devtools/page/')) {
    throw new Error('WebView2 returned an unsafe DevTools WebSocket URL');
  }

  return {
    id: target.id,
    websocketPath: `${debuggerUrl.host}${debuggerUrl.pathname}${debuggerUrl.search}`,
  };
}

export default async function getDevtoolsTarget(port, targetUrl) {
  if (!Number.isInteger(port) || port < 1 || port > 65535) {
    throw new Error('Invalid WebView2 DevTools port');
  }
  if (typeof targetUrl !== 'string' || !targetUrl) {
    throw new Error('A target window URL is required');
  }

  let response;
  try {
    response = await fetch(`http://127.0.0.1:${port}/json/list`, {
      signal: AbortSignal.timeout(3000),
    });
  } catch (error) {
    throw new Error(`Could not connect to the local WebView2 DevTools endpoint: ${error.message}`);
  }
  if (!response.ok) {
    throw new Error(`WebView2 DevTools returned HTTP ${response.status}`);
  }

  let entries;
  try {
    entries = await response.json();
  } catch (error) {
    throw new Error(`WebView2 DevTools returned invalid JSON: ${error.message}`);
  }
  return resolveDevtoolsTarget(entries, targetUrl, port);
}
