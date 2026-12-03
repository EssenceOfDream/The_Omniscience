const originalConnectSource = "connect-src data: https://chromeuxreport.googleapis.com 'self' devtools:";
const patchedConnectSource = "connect-src data: https://chromeuxreport.googleapis.com 'self' http://ipc.localhost devtools:";

export default function patchChromeDevtoolsCsp(html) {
  if (html.includes(patchedConnectSource)) return html;
  const first = html.indexOf(originalConnectSource);
  if (first < 0 || html.indexOf(originalConnectSource, first + originalConnectSource.length) >= 0) {
    throw new Error('Could not allow Tauri IPC in the DevTools content security policy');
  }
  return html.slice(0, first)
    + patchedConnectSource
    + html.slice(first + originalConnectSource.length);
}
