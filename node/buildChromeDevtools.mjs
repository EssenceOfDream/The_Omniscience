import { existsSync } from 'node:fs';
import { cp, mkdir, readFile, rm, stat, writeFile } from 'node:fs/promises';
import path from 'node:path';
import process from 'node:process';
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';
import patchChromeDevtoolsCsp from './patchChromeDevtoolsCsp.mjs';
import patchChromeDevtoolsExtensionApi from './patchChromeDevtoolsExtensionApi.mjs';
import patchChromeDevtoolsExtensionServer from './patchChromeDevtoolsExtensionServer.mjs';
import patchChromeDevtoolsHost from './patchChromeDevtoolsHost.mjs';

const projectRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const forceRebuild = process.argv.includes('--rebuild');
const frontendRoot = process.env.CHROME_DEVTOOLS_FRONTEND_ROOT;
if (!frontendRoot) {
  throw new Error(
    'Set CHROME_DEVTOOLS_FRONTEND_ROOT to an official devtools-frontend checkout '
      + 'after running gclient sync.',
  );
}

const sourceRoot = path.resolve(frontendRoot);
const sourceManifest = JSON.parse(
  await readFile(path.join(sourceRoot, 'package.json'), 'utf8'),
);
if (sourceManifest.name !== 'chrome-devtools-frontend') {
  throw new Error('CHROME_DEVTOOLS_FRONTEND_ROOT is not an official DevTools frontend checkout');
}

const generatedFrontend = path.join(sourceRoot, 'out', 'Default', 'gen', 'front_end');
const inspectorPage = path.join(generatedFrontend, 'inspector.html');
const devtoolsAppPage = path.join(generatedFrontend, 'devtools_app.html');
let inspectorExists = false;
let devtoolsAppExists = false;
try {
  inspectorExists = (await stat(inspectorPage)).isFile();
  devtoolsAppExists = (await stat(devtoolsAppPage)).isFile();
} catch (error) {
  if (error.code !== 'ENOENT') throw error;
}

if (forceRebuild || !inspectorExists || !devtoolsAppExists) {
  const buildEnvironment = { ...process.env };
  if (process.platform === 'win32') {
    const home = process.env.USERPROFILE || process.env.HOME;
    const depotToolsCandidates = [
      process.env.DEPOT_TOOLS_DIR,
      process.env.DEPOT_TOOLS,
      home ? path.join(home, 'depot_tools') : null,
      path.resolve(sourceRoot, '..', 'depot_tools'),
    ].filter(Boolean);
    const depotToolsRoot = depotToolsCandidates.find((candidate) =>
      existsSync(path.join(candidate, 'vpython3.bat')));
    if (!depotToolsRoot) {
      throw new Error(
        'Could not find vpython3.bat. Set DEPOT_TOOLS_DIR or install depot_tools in your user profile.',
      );
    }
    const pathKey = Object.keys(buildEnvironment).find((key) => key.toLowerCase() === 'path') || 'PATH';
    buildEnvironment[pathKey] =
      `${depotToolsRoot}${path.delimiter}${buildEnvironment[pathKey] || ''}`;
    console.log(`[devtools] using depot_tools at ${depotToolsRoot}`);
  }

  const build = spawnSync('npm', ['run', 'build'], {
    cwd: sourceRoot,
    env: buildEnvironment,
    stdio: 'inherit',
    shell: process.platform === 'win32',
  });
  if (build.error) throw build.error;
  if (build.status !== 0) {
    throw new Error(`Chrome DevTools frontend build failed with exit code ${build.status}`);
  }
}

for (const page of [inspectorPage, devtoolsAppPage]) {
  try {
    if (!(await stat(page)).isFile()) {
      throw new Error(`Chrome DevTools build did not produce ${page}`);
    }
  } catch (error) {
    if (error.code === 'ENOENT') {
      throw new Error(`Chrome DevTools build did not produce ${page}`);
    }
    throw error;
  }
}

const destinations = [
  path.join(projectRoot, 'public', 'omniscience', 'devtools-frontend'),
  path.join(projectRoot, 'dist', 'omniscience', 'devtools-frontend'),
];
const layoutFiles = [
  path.join('panels', 'emulation', 'AdvancedApp.js'),
  path.join('panels', 'emulation', 'emulation.js'),
];
const patchedFiles = [
  path.join('entrypoints', 'main', 'MainImpl.js'),
  path.join('entrypoints', 'main', 'main.js'),
];
const hostPaths = [
  path.join('core', 'host', 'InspectorFrontendHostStub.js'),
  path.join('core', 'host', 'host.js'),
];
const extensionApiPaths = [
  path.join('models', 'extensions', 'ExtensionAPI.js'),
  path.join('models', 'extensions', 'extensions.js'),
];
const extensionServerPath = path.join('panels', 'common', 'ExtensionServer.js');
const sourceFiles = [
  'inspector.html',
  'devtools_app.html',
  ...layoutFiles,
  ...patchedFiles,
  ...hostPaths,
  ...extensionApiPaths,
  extensionServerPath,
];
const destinationsToRefresh = [];

for (const destination of destinations) {
  let isCurrent = false;
  if (!forceRebuild) {
    try {
      const [
        advancedApp,
        emulation,
        sourceAdvancedApp,
        sourceEmulation,
        mainImpl,
        main,
        hostStub,
        hostBundle,
        extensionApiSource,
        extensionApiBundle,
        extensionServer,
        devtoolsAppHtml,
      ] = await Promise.all([
        ...layoutFiles.map((relativePath) => readFile(path.join(destination, relativePath), 'utf8')),
        ...layoutFiles.map((relativePath) => readFile(path.join(generatedFrontend, relativePath), 'utf8')),
        ...patchedFiles.map((relativePath) => readFile(path.join(destination, relativePath), 'utf8')),
        ...hostPaths.map((relativePath) => readFile(path.join(destination, relativePath), 'utf8')),
        ...extensionApiPaths.map((relativePath) =>
          readFile(path.join(destination, relativePath), 'utf8')),
        readFile(path.join(destination, extensionServerPath), 'utf8'),
        readFile(path.join(destination, 'devtools_app.html'), 'utf8'),
      ]);
      isCurrent = advancedApp === sourceAdvancedApp
        && emulation === sourceEmulation
        && mainImpl.includes('const canDock = false;')
        && main.includes('const canDock = false;')
        && hostStub.includes('__OMNI_DEVTOOLS_EXTENSION_BRIDGE_VERSION__ = 7')
        && hostBundle.includes('__OMNI_DEVTOOLS_EXTENSION_BRIDGE_VERSION__ = 7')
        && extensionApiSource.includes('globalThis.__OMNI_DEVTOOLS_INSPECTED_TAB_ID__')
        && extensionApiBundle.includes('globalThis.__OMNI_DEVTOOLS_INSPECTED_TAB_ID__')
        && extensionServer.includes('window.__OMNI_DEVTOOLS_INSPECTED_TAB_ID__')
        && devtoolsAppHtml.includes("http://ipc.localhost devtools:");
      if (isCurrent) {
        for (const relativePath of sourceFiles) {
          const source = await stat(path.join(generatedFrontend, relativePath));
          const output = await stat(path.join(destination, relativePath));
          if (source.mtimeMs > output.mtimeMs) {
            isCurrent = false;
            break;
          }
        }
      }
    } catch (error) {
      if (error.code !== 'ENOENT') throw error;
    }
  }
  if (isCurrent) continue;

  await mkdir(path.dirname(destination), { recursive: true });
  await rm(destination, { recursive: true, force: true });
  await cp(generatedFrontend, destination, { recursive: true });
  await cp(path.join(sourceRoot, 'LICENSE'), path.join(destination, 'LICENSE'));
  destinationsToRefresh.push(destination);
}

for (const destination of destinationsToRefresh) {
  for (const [relativePath, needle] of [
    [
      path.join('entrypoints', 'main', 'MainImpl.js'),
      "const canDock = Boolean(Root.Runtime.Runtime.queryParam('can_dock'));",
    ],
    [
      path.join('entrypoints', 'main', 'main.js'),
      'const canDock = Boolean(Root2.Runtime.Runtime.queryParam("can_dock"));',
    ],
  ]) {
    const file = path.join(destination, relativePath);
    let contents = await readFile(file, 'utf8');
    const first = contents.indexOf(needle);
    if (first < 0 || contents.indexOf(needle, first + needle.length) >= 0) {
      throw new Error(`Could not disable docked DevTools mode in ${relativePath}`);
    }
    contents = contents.slice(0, first) + 'const canDock = false;' + contents.slice(first + needle.length);
    await writeFile(file, contents);
  }

  for (const relativePath of hostPaths) {
    const hostFile = path.join(destination, relativePath);
    const hostContents = await readFile(hostFile, 'utf8');
    await writeFile(hostFile, patchChromeDevtoolsHost(hostContents));
  }

  for (const relativePath of extensionApiPaths) {
    const extensionApiFile = path.join(destination, relativePath);
    const extensionApi = await readFile(extensionApiFile, 'utf8');
    await writeFile(extensionApiFile, patchChromeDevtoolsExtensionApi(extensionApi));
  }

  const extensionServerFile = path.join(destination, extensionServerPath);
  const extensionServer = await readFile(extensionServerFile, 'utf8');
  await writeFile(
    extensionServerFile,
    patchChromeDevtoolsExtensionServer(extensionServer),
  );

  const devtoolsAppFile = path.join(destination, 'devtools_app.html');
  const devtoolsAppHtml = await readFile(devtoolsAppFile, 'utf8');
  await writeFile(devtoolsAppFile, patchChromeDevtoolsCsp(devtoolsAppHtml));
}

if (destinationsToRefresh.length > 0) {
  console.log(`[devtools] refreshed official frontend in ${destinationsToRefresh.join(' and ')}`);
} else {
  console.log('[devtools] official frontend is current in public and dist');
}
