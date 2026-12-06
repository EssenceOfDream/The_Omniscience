# The Omniscience — Tauri

This is the standalone Tauri 2 project. The Node.js sidecar is part of the
project.

## Run

Requirements: Node.js, Rust, and the platform build tools required by Tauri.

```powershell
npm install
npm start
npm run tauri -- dev
```

The Tauri command rebuilds local app assets, serves the Tauri frontend from
`dist`, and then launches the app. Opening the frontend alone does not provide
the Tauri or Node.js APIs.

`npm run tauri -- dev` selects an available loopback port for the preview
server and configures Tauri to use that same port. To create a standalone
Windows executable, run `npm run build`; the resulting
`src-tauri/target/release/The_Omniscience.exe` includes the Node.js sidecar and
its runtime files. On first launch, the sidecar is extracted under the app's
local AppData directory. WebView2 remains a Windows system requirement.

The app builds the copied web assets, starts a persistent Node.js sidecar for
the remaining Node-backed services, and creates three separate workspace
windows: a full-screen desktop, a top panel, and a window-control pad at the
left edge. On Windows the 28-pixel panel
shows **Menu**, windows hidden from the taskbar, the clock, and search, settings,
development, and power controls. Selecting a window brings it forward;
middle-click closes it. Menu opens a separate overview window, leaving the panel
at a fixed size. Closing any of the three workspace windows exits the whole
workspace.

The overview lists programs found in the local `componentapps` and `webapps`
directories. Componentapps are collected from both `componentapps` and
`legacy/componentapps`; files in the current directory override files of the
same name from `legacy`, while legacy-only apps and resources remain available.
`Index.tsx`, `Index.ts`, `Index.jsx`, and `Index.js` can be used as frontend
entrypoints when an app does not provide `index.html`. On Windows it also lists
Start Menu shortcuts and installed UWP apps, which launch through Explorer or
the Windows activation API.
Standalone webapps open in separate Tauri windows.
The sidecar communicates with the Rust host over newline-delimited JSON on stdin
and stdout and serves built webapp files from a loopback-only HTTP server.
The overview's **Open windows** section lets you bring program windows forward,
minimize them, or close them. The separate window-control pad uses the original
5-by-3 cross: its center moves the active window, surrounding cells resize it,
and the right column maximizes, minimizes, or closes it. It can also focus,
minimize, maximize, or close native windows hidden from the taskbar; moving,
resizing, and settings for native windows are not yet migrated. The
window-settings panel can change the layer of Tauri app windows, reload them, and
open Omni DevTools. The **Windows Settings** component app opens the same Control
Panel categories as the Electron version. Opacity controls are not
yet migrated. On Windows, **Hidden processes** lists native windows omitted from
the taskbar and can focus or close them.
The desktop window lists the user's Desktop directory and supports folder
navigation, file/folder creation, renaming, and opening files through the OS.
On Windows, file icons are extracted through a persistent, prewarmed helper and
cached for the lifetime of the sidecar, avoiding a PowerShell startup for every
icon batch.
The **Files** section uses the Rust host for directory navigation and listing,
user-directory lookup, file/folder creation, rename, delete, parent path
resolution, opening and revealing paths, and writing dropped file data without
overwriting existing entries. It can also open componentapps with the supported
frontend entrypoints in frameless Tauri windows. Creation and rename refuse to
replace existing entries.
The **Appearance** section configures the bundled `omni-theme` extension. Its
Manifest V3 content scripts apply the existing color-processing engine to the
shell and matching program windows.

## Chromium extensions

Manifest V3 extensions placed in `extensions/<extension-id>` are discovered
at startup; restart the app after adding or changing one. The app injects
matching `content_scripts` through its document-created preload and schedules
them according to `run_at`. The app also supports its own top-level
`omniscience` manifest object: `preloads` has `matches`, `css`, and `js` (no
`run_at`; it runs immediately at preload), while `targets` enables application
areas. Target defaults are `webapps: true`, `componentapps: true`,
`extensions: false`, `shell: false`, and `devtools: false`. `omni-theme`
enables all targets and uses `omniscience.preloads`.

Omni DevTools is a separate, themed Tauri window backed by WebView2's DevTools
Protocol. Press **Ctrl+Shift+I** or choose **Проверить** from a supported
window's context menu to open it; the same shortcuts and menu item work inside
Omni DevTools to inspect the DevTools window itself. On Windows, Console has
JavaScript highlighting and autocomplete; Elements supports editing markup and
computed CSS values (as inline overrides) and highlights selected nodes without
changing the inspected DOM. Accessibility nodes with DOM mappings can be clicked
to scroll to and highlight their elements. Other panels include Network, Sources
with basic breakpoints and stepping, Web Storage, and performance metrics. This
is an active implementation, not yet feature-equivalent to Chrome DevTools.

Extensions can add a panel by enabling the `devtools` target and registering a
mount function from a matching content script:

```js
window.omniDevTools?.registerPanel({
  id: 'sample',
  title: 'Sample',
  mount(container, { call }) {
    const button = document.createElement('button');
    button.textContent = 'Get browser version';
    button.onclick = async () => {
      const result = await call('Browser.getVersion');
      container.textContent = JSON.stringify(result, null, 2);
    };
    container.append(button);
    return () => button.remove();
  },
});
```

The panel `id` must be unique and contain only letters, numbers, `_`, or `-`.
The `call` function sends a DevTools Protocol method to the inspected WebView2.

The app runs Manifest V3 background module scripts in a hidden, persistent
WebView host. It provides the compatibility APIs used by the migrated
UnderRave componentextensions: `chrome.runtime` messaging and ports, `chrome.storage`
local/sync, `chrome.tabs` create/update/sendMessage/onUpdated,
`chrome.scripting` executeScript/insertCSS, `chrome.contextMenus`, and
`chrome.action.onClicked`. Action popups open as extension pages; actions
without a popup dispatch `onClicked`. Extension resources are served from the
local app server, with cross-origin access limited by
`web_accessible_resources`. Backend calls use a per-run token rather than
exposing privileged extension methods on host pages.

This is a purpose-built compatibility host, not a full Chromium extension
implementation. Background scripts run persistently rather than with Chrome's
service-worker lifecycle. Content scripts run in the page's JavaScript world,
but receive the extension API through a private script closure instead of
`window.chrome`. Chrome APIs not listed above—including
`declarativeNetRequest`, `chrome.windows`, `chrome.tabCapture`, and
`chrome.desktopCapture`—are not implemented. Standard media APIs such as
`getDisplayMedia()` still follow WebView2's permission and user-gesture
requirements.

## Componentextensions

Manifest V3 componentextensions live in `componentextensions/<id>` and are
discovered separately from `extensions/<id>`. They use the same extension
manifest and Chrome compatibility APIs, but only componentextensions receive
the additional `chrome.omniscience.node.request(method, payload)` and
`chrome.omniscience.rust.invoke(method, payload)` bridges. Ordinary extensions
do not receive these Node.js or Rust APIs.

A componentextension can provide `backend.rs` with the same `invoke(method,
payload) -> Result<Value, String>` signature documented for componentapp
backends below. Its backend is compiled into the Tauri host. The encryption
content script's npm dependencies are bundled into `bundles/encrypt.js` by
`npm run build:project`; the checked-in source imports those packages from
`package.json` rather than loading vendored files from a local `libs` folder.

## Componentapp backends

A componentapp can provide `backend.rs` to register a native Tauri backend.
The module is compiled into the host and must export:

```rust
pub fn invoke(
    method: &str,
    payload: serde_json::Value,
) -> Result<serde_json::Value, String>
```

The frontend calls it through the compatibility API
`window.electron_componentapp_API.invoke(channel, ...args)`. The method name is
passed as `channel`, and the arguments are passed to Rust as a JSON array.
Existing JavaScript and JSX application files do not need to be changed to use
the catalog or frontend-entrypoint support.

## Current scope

This migration slice validates the three-window Tauri shell, Node bridge,
program catalog, filesystem workflows, the extension-based theme, Manifest V3
content scripts, the supported extension runtime APIs, desktop file grid, and
standalone webapp windows with basic lifecycle controls. Other app-specific
legacy Electron IPC handlers still require a Tauri backend before their
IPC-dependent features can work. The desktop grid does not yet have media
previews or context-menu/drag integrations. A customizable desktop window layout, Windows desktop
integration, broader Chromium API compatibility, and app-specific Electron IPC
are still future work. Componentapps other than `create-item`, `rename`, and
`windows-settings` are shown in the catalog but are not yet launchable. The
file-dialog componentapps support only the file operations needed by those
dialogs.
