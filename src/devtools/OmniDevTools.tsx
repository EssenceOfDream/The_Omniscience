import { useEffect, useMemo, useState } from 'react';
import { CdpClient } from './cdp';
import {
  ConsolePanel,
  ElementsPanel,
  AccessibilityPanel,
  NetworkPanel,
  PerformancePanel,
  SourcesPanel,
  StoragePanel,
} from './panels';

declare global {
  interface Window {
    __OMNI_DEVTOOLS__?: {
      targetLabel: string;
      targetTitle: string;
      targetUrl: string;
    };
    __OMNI_DEVTOOLS_PANELS__?: CustomPanelDefinition[];
    omniDevTools?: {
      registerPanel: (panel: CustomPanelDefinition) => () => void;
    };
  }
}

export type CustomPanelDefinition = {
  id: string;
  title: string;
  mount: (container: HTMLElement, context: { targetLabel: string; call: CdpClient['call'] }) => void | (() => void);
};

const BUILT_IN_PANELS = [
  { id: 'elements', title: 'Элементы' },
  { id: 'console', title: 'Консоль' },
  { id: 'network', title: 'Сеть' },
  { id: 'sources', title: 'Источники' },
  { id: 'storage', title: 'Хранилище' },
  { id: 'performance', title: 'Производительность' },
  { id: 'accessibility', title: 'Доступность' },
] as const;

type PanelId = (typeof BUILT_IN_PANELS)[number]['id'] | `custom:${string}`;

export default function OmniDevTools() {
  const config = window.__OMNI_DEVTOOLS__;
  const client = useMemo(() => new CdpClient(config?.targetLabel ?? ''), [config?.targetLabel]);
  const [activePanel, setActivePanel] = useState<PanelId>('elements');
  const [customPanels, setCustomPanels] = useState<CustomPanelDefinition[]>(
    () => window.__OMNI_DEVTOOLS_PANELS__ ?? [],
  );
  const [bridgeError, setBridgeError] = useState('');
  const activeCustomPanel = customPanels.find((panel) => `custom:${panel.id}` === activePanel);

  useEffect(() => {
    let active = true;
    client.onError = (error) => setBridgeError(error.message);
    const stop = client.start();
    void client.call('Browser.getVersion')
      .then(() => {
        if (active) setBridgeError('');
      })
      .catch((reason: unknown) => {
        if (active) setBridgeError(String(reason));
      });
    return () => {
      active = false;
      stop();
      client.onError = undefined;
    };
  }, [client]);

  useEffect(() => {
    const syncPanels = () => setCustomPanels([...(window.__OMNI_DEVTOOLS_PANELS__ ?? [])]);
    window.addEventListener('__omni-devtools-panels-changed', syncPanels);
    syncPanels();
    return () => window.removeEventListener('__omni-devtools-panels-changed', syncPanels);
  }, []);

  useEffect(() => {
    if (typeof activePanel === 'string' && activePanel.startsWith('custom:')
      && !customPanels.some((panel) => `custom:${panel.id}` === activePanel)) {
      setActivePanel('elements');
    }
  }, [activePanel, customPanels]);

  const customPanelContext = useMemo(
    () => ({ targetLabel: client.targetLabel, call: client.call.bind(client) }),
    [client],
  );

  return (
    <main className="devtools">
      <nav className="panel-tabs" aria-label="Панели инструментов">
        {BUILT_IN_PANELS.map((panel) => (
          <button
            className={activePanel === panel.id ? 'panel-tab active' : 'panel-tab'}
            key={panel.id}
            onClick={() => setActivePanel(panel.id)}
          >
            {panel.title}
          </button>
        ))}
        {customPanels.map((panel) => (
          <button
            className={activePanel === `custom:${panel.id}` ? 'panel-tab active custom-tab' : 'panel-tab custom-tab'}
            key={panel.id}
            onClick={() => setActivePanel(`custom:${panel.id}`)}
            title="Пользовательская панель"
          >
            {panel.title}
          </button>
        ))}
        <span className="tabs-spacer" />
        <span className={bridgeError ? 'connection-state error' : 'connection-state'}>
          <i />
          {bridgeError ? 'Ошибка CDP' : 'Подключено'}
        </span>
      </nav>

      {bridgeError && <div className="bridge-error" role="alert">{bridgeError}</div>}

      <section className="panel-content">
        {activePanel === 'elements' && <ElementsPanel client={client} />}
        {activePanel === 'console' && <ConsolePanel client={client} />}
        {activePanel === 'network' && <NetworkPanel client={client} />}
        {activePanel === 'sources' && <SourcesPanel client={client} />}
        {activePanel === 'storage' && <StoragePanel client={client} targetUrl={config?.targetUrl ?? ''} />}
        {activePanel === 'performance' && <PerformancePanel client={client} />}
        {activePanel === 'accessibility' && <AccessibilityPanel client={client} />}
        {activeCustomPanel && (
          <CustomPanel panel={activeCustomPanel} context={customPanelContext} />
        )}
      </section>
    </main>
  );
}

function CustomPanel({
  panel,
  context,
}: {
  panel: CustomPanelDefinition;
  context: { targetLabel: string; call: CdpClient['call'] };
}) {
  const [error, setError] = useState('');
  useEffect(() => {
    const container = document.getElementById(`custom-panel-${panel.id}`);
    if (!container) return;
    try {
      const cleanup = panel.mount(container, context);
      return () => cleanup?.();
    } catch (reason) {
      setError(String(reason));
    }
  }, [context, panel]);

  return (
    <div className="custom-panel">
      {error && <div className="panel-error" role="alert">{error}</div>}
      <div id={`custom-panel-${panel.id}`} className="custom-panel-host" />
    </div>
  );
}
