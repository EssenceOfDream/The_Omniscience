import { useCallback, useEffect, useMemo, useRef, useState, type FormEvent } from 'react';
import type { CdpClient } from './cdp';
import { CodeEditor, type CodeLanguage } from './CodeEditor';

type Props = { client: CdpClient };

type RemoteObject = {
  type?: string;
  subtype?: string;
  value?: unknown;
  description?: string;
  unserializableValue?: string;
};

type ConsoleEntry = {
  id: number;
  level: string;
  text: string;
  timestamp: number;
};

type NetworkRequest = {
  id: string;
  method: string;
  url: string;
  status?: number;
  type?: string;
  size?: number;
  duration?: number;
  error?: string;
  startedAt: number;
};

type DomNode = {
  nodeId: number;
  nodeName: string;
  localName?: string;
  nodeValue?: string;
  attributes?: string[];
  childNodeCount?: number;
  children?: DomNode[];
  nodeType?: number;
};

type ScriptInfo = {
  scriptId: string;
  url: string;
  hash?: string;
};

function record(value: unknown): Record<string, unknown> {
  return value !== null && typeof value === 'object'
    ? value as Record<string, unknown>
    : {};
}

function stringValue(value: unknown, fallback = '') {
  return typeof value === 'string' ? value : fallback;
}

function numberValue(value: unknown, fallback = 0) {
  return typeof value === 'number' && Number.isFinite(value) ? value : fallback;
}

async function revealNodeOnPage(client: CdpClient, nodeId: number) {
  await client.call('DOM.scrollIntoViewIfNeeded', { nodeId });
  await highlightNodeOnPage(client, nodeId);
}

async function highlightNodeOnPage(client: CdpClient, nodeId: number) {
  await client.call('Overlay.highlightNode', {
    nodeId,
    highlightConfig: {
      showInfo: true,
      contentColor: { r: 135, g: 97, b: 224, a: 0.18 },
      borderColor: { r: 191, g: 161, b: 255, a: 0.9 },
    },
  });
}

function formatRemoteObject(value: unknown): string {
  const object = record(value) as RemoteObject;
  if (object.unserializableValue) return object.unserializableValue;
  if (object.value !== undefined) {
    if (typeof object.value === 'string') return object.value;
    try {
      return JSON.stringify(object.value);
    } catch {
      return String(object.value);
    }
  }
  return object.description ?? object.type ?? String(value);
}

function useCdpEvent<T>(client: CdpClient, method: string, handler: (params: T) => void) {
  const handlerRef = useRef(handler);
  handlerRef.current = handler;
  useEffect(
    () => client.on(method, (params) => handlerRef.current(params as T)),
    [client, method],
  );
}

function PanelError({ children }: { children: string }) {
  return children ? <div className="panel-error" role="alert">{children}</div> : null;
}

export function ConsolePanel({ client }: Props) {
  const [entries, setEntries] = useState<ConsoleEntry[]>([]);
  const [input, setInput] = useState('');
  const [error, setError] = useState('');
  const sequence = useRef(0);

  const addEntry = useCallback((entry: Omit<ConsoleEntry, 'id'>) => {
    setEntries((current) => [...current.slice(-499), { ...entry, id: ++sequence.current }]);
  }, []);

  useCdpEvent<Record<string, unknown>>(client, 'Runtime.consoleAPICalled', (event) => {
    const args = Array.isArray(event.args) ? event.args : [];
    addEntry({
      level: stringValue(event.type, 'log'),
      text: args.map(formatRemoteObject).join(' '),
      timestamp: numberValue(event.timestamp, Date.now()),
    });
  });
  useCdpEvent<Record<string, unknown>>(client, 'Runtime.exceptionThrown', (event) => {
    const details = record(event.exceptionDetails);
    const exception = record(details.exception);
    addEntry({
      level: 'error',
      text: stringValue(details.text, stringValue(exception.description, 'Unhandled exception')),
      timestamp: numberValue(details.timestamp, Date.now()),
    });
  });

  useEffect(() => {
    void client.call('Runtime.enable').catch((reason: unknown) => setError(String(reason)));
  }, [client]);

  const evaluate = async (command = input) => {
    const expression = command.trim();
    if (!expression) return;
    setInput('');
    addEntry({ level: 'command', text: `› ${expression}`, timestamp: Date.now() });
    try {
      const response = record(await client.call('Runtime.evaluate', {
        expression,
        awaitPromise: true,
        returnByValue: true,
        generatePreview: true,
      }));
      const exception = record(response.exceptionDetails);
      if (Object.keys(exception).length) {
        addEntry({
          level: 'error',
          text: stringValue(exception.text, 'Evaluation failed'),
          timestamp: Date.now(),
        });
        return;
      }
      const result = record(response.result);
      if (result.type !== 'undefined') {
        addEntry({
          level: 'result',
          text: formatRemoteObject(response.result),
          timestamp: Date.now(),
        });
      }
      setError('');
    } catch (reason) {
      setError(String(reason));
    }
  };

  return (
    <div className="console-panel">
      <div className="console-toolbar">
        <button className="subtle-button" onClick={() => setEntries([])}>Очистить</button>
        <span className="muted">{entries.length} сообщений</span>
      </div>
      <div className="console-output" role="log" aria-live="polite">
        {entries.map((entry) => (
          <div className={`console-entry level-${entry.level}`} key={entry.id}>
            <span className="console-level">{entry.level}</span>
            <pre>{entry.text}</pre>
          </div>
        ))}
        {!entries.length && <div className="empty-state">Сообщений пока нет</div>}
      </div>
      <PanelError>{error}</PanelError>
      <form
        className="console-input-row"
        onSubmit={(event) => {
          event.preventDefault();
          void evaluate();
        }}
      >
        <span className="prompt">&gt;</span>
        <CodeEditor
          className="console-code-input"
          value={input}
          language="javascript"
          submitOnEnter
          onChange={setInput}
          onSubmit={(command) => void evaluate(command)}
          ariaLabel="Выполнить выражение в окне приложения"
        />
        <button type="submit">Выполнить</button>
      </form>
    </div>
  );
}

export function NetworkPanel({ client }: Props) {
  const [requests, setRequests] = useState<NetworkRequest[]>([]);
  const [error, setError] = useState('');

  useCdpEvent<Record<string, unknown>>(client, 'Network.requestWillBeSent', (event) => {
    const request = record(event.request);
    const id = stringValue(event.requestId);
    if (!id) return;
    const row: NetworkRequest = {
      id,
      method: stringValue(request.method, 'GET'),
      url: stringValue(request.url),
      type: stringValue(event.type),
      startedAt: numberValue(event.timestamp, performance.now()),
    };
    setRequests((current) => [...current.filter((item) => item.id !== id), row].slice(-1000));
  });
  useCdpEvent<Record<string, unknown>>(client, 'Network.responseReceived', (event) => {
    const response = record(event.response);
    const id = stringValue(event.requestId);
    setRequests((current) => current.map((item) => item.id === id ? {
      ...item,
      status: numberValue(response.status),
      type: stringValue(event.type, item.type),
      size: numberValue(response.encodedDataLength, item.size ?? 0),
    } : item));
  });
  useCdpEvent<Record<string, unknown>>(client, 'Network.loadingFinished', (event) => {
    const id = stringValue(event.requestId);
    const timestamp = numberValue(event.timestamp, performance.now());
    setRequests((current) => current.map((item) => item.id === id ? {
      ...item,
      duration: Math.max(0, timestamp - item.startedAt) * 1000,
      size: numberValue(event.encodedDataLength, item.size ?? 0),
    } : item));
  });
  useCdpEvent<Record<string, unknown>>(client, 'Network.loadingFailed', (event) => {
    const id = stringValue(event.requestId);
    setRequests((current) => current.map((item) => item.id === id ? {
      ...item,
      error: stringValue(event.errorText, 'Request failed'),
    } : item));
  });

  useEffect(() => {
    void client.call('Network.enable', {
      maxTotalBufferSize: 20_000_000,
      maxResourceBufferSize: 5_000_000,
    }).catch((reason: unknown) => setError(String(reason)));
  }, [client]);

  return (
    <div className="network-panel">
      <div className="panel-toolbar">
        <button className="subtle-button" onClick={() => setRequests([])}>Очистить</button>
        <span className="muted">{requests.length} запросов</span>
      </div>
      <PanelError>{error}</PanelError>
      <div className="network-table-wrap">
        <table className="network-table">
          <thead>
            <tr><th>Метод</th><th>URL</th><th>Статус</th><th>Тип</th><th>Размер</th><th>Время</th></tr>
          </thead>
          <tbody>
            {requests.map((request) => (
              <tr className={request.error ? 'failed' : ''} key={request.id}>
                <td>{request.method}</td>
                <td className="request-url" title={request.url}>{request.url}</td>
                <td>{request.error ?? request.status ?? '…'}</td>
                <td>{request.type ?? '—'}</td>
                <td>{request.size ? `${(request.size / 1024).toFixed(1)} KB` : '—'}</td>
                <td>{request.duration === undefined ? '—' : `${request.duration.toFixed(0)} ms`}</td>
              </tr>
            ))}
          </tbody>
        </table>
        {!requests.length && <div className="empty-state">Запросы появятся после загрузки страницы</div>}
      </div>
    </div>
  );
}

function setChildren(root: DomNode, parentId: number, children: DomNode[]): DomNode {
  if (root.nodeId === parentId) return { ...root, children };
  if (!root.children) return root;
  return {
    ...root,
    children: root.children.map((child) => setChildren(child, parentId, children)),
  };
}

function parseDomNode(value: unknown): DomNode | null {
  const item = record(value);
  const nodeId = numberValue(item.nodeId, -1);
  if (nodeId < 0 || typeof item.nodeName !== 'string') return null;
  return {
    nodeId,
    nodeName: item.nodeName,
    nodeType: numberValue(item.nodeType, -1),
    localName: stringValue(item.localName),
    nodeValue: stringValue(item.nodeValue),
    attributes: Array.isArray(item.attributes)
      ? item.attributes.filter((attribute): attribute is string => typeof attribute === 'string')
      : [],
    childNodeCount: numberValue(item.childNodeCount),
    children: Array.isArray(item.children)
      ? item.children.map(parseDomNode).filter((node): node is DomNode => node !== null)
      : undefined,
  };
}

function findDomNode(root: DomNode | null, nodeId: number): DomNode | null {
  if (!root) return null;
  if (root.nodeId === nodeId) return root;
  for (const child of root.children ?? []) {
    const match = findDomNode(child, nodeId);
    if (match) return match;
  }
  return null;
}

function sourceLanguageFor(url: string): CodeLanguage {
  const path = url.toLowerCase().split(/[?#]/, 1)[0];
  if (path.endsWith('.css')) return 'css';
  if (path.endsWith('.html') || path.endsWith('.htm')) return 'html';
  if (path.endsWith('.json')) return 'json';
  return 'javascript';
}

export function ElementsPanel({ client }: Props) {
  const [root, setRoot] = useState<DomNode | null>(null);
  const [selectedNode, setSelectedNode] = useState<number | null>(null);
  const [styles, setStyles] = useState<Array<{ name: string; value: string }>>([]);
  const [styleDrafts, setStyleDrafts] = useState<Record<string, string>>({});
  const [styleFilter, setStyleFilter] = useState('');
  const [markup, setMarkup] = useState('');
  const [inspectorTab, setInspectorTab] = useState<'styles' | 'markup'>('styles');
  const [expanded, setExpanded] = useState<Set<number>>(() => new Set());
  const [error, setError] = useState('');
  const highlightTimer = useRef<number | null>(null);
  const selectedDomNode = findDomNode(root, selectedNode ?? -1);

  const loadDocument = useCallback(async () => {
    try {
      const response = record(await client.call('DOM.getDocument', { depth: 1, pierce: true }));
      const documentNode = parseDomNode(response.root);
      setRoot(documentNode);
      setSelectedNode(null);
      if (documentNode) setExpanded(new Set([documentNode.nodeId]));
      setError('');
    } catch (reason) {
      setError(String(reason));
    }
  }, [client]);

  useCdpEvent<Record<string, unknown>>(client, 'DOM.setChildNodes', (event) => {
    if (!root || !Array.isArray(event.nodes)) return;
    const children = event.nodes.map(parseDomNode).filter((node): node is DomNode => node !== null);
    setRoot((current) => current
      ? setChildren(current, numberValue(event.parentId, -1), children)
      : current);
  });
  useCdpEvent<Record<string, unknown>>(client, 'DOM.documentUpdated', () => void loadDocument());

  useEffect(() => {
    void Promise.all([
      client.call('DOM.enable'),
      client.call('CSS.enable'),
      client.call('Overlay.enable'),
    ])
      .then(loadDocument)
      .catch((reason: unknown) => setError(String(reason)));
  }, [client, loadDocument]);

  useEffect(() => {
    if (selectedNode === null) {
      setStyles([]);
      setStyleDrafts({});
      setMarkup('');
      return;
    }
    if (selectedDomNode?.nodeType === 1) {
      void client.call('CSS.getComputedStyleForNode', { nodeId: selectedNode })
        .then((response) => {
          const computed = record(response).computedStyle;
          setStyles(Array.isArray(computed)
            ? computed.map((item) => record(item))
              .filter((item) => typeof item.name === 'string' && typeof item.value === 'string')
              .map((item) => ({ name: stringValue(item.name), value: stringValue(item.value) }))
            : []);
        })
        .catch((reason: unknown) => setError(String(reason)));
    } else {
      setStyles([]);
      setStyleDrafts({});
    }
    if (selectedDomNode?.nodeType === 3) {
      setMarkup(selectedDomNode.nodeValue ?? '');
    } else if (selectedDomNode?.nodeType === 9) {
      setMarkup('');
    } else {
      void client.call('DOM.getOuterHTML', { nodeId: selectedNode })
        .then((response) => setMarkup(stringValue(record(response).outerHTML)))
        .catch((reason: unknown) => setError(String(reason)));
    }
  }, [client, selectedDomNode?.nodeType, selectedDomNode?.nodeValue, selectedNode]);

  const showNode = useCallback((node: DomNode) => {
    if (node.nodeType === 3 || node.nodeType === 9) return;
    if (highlightTimer.current !== null) window.clearTimeout(highlightTimer.current);
    highlightTimer.current = window.setTimeout(() => {
      void highlightNodeOnPage(client, node.nodeId).catch((reason: unknown) => setError(String(reason)));
    }, 60);
  }, [client]);

  const hideHighlight = useCallback(() => {
    if (highlightTimer.current !== null) {
      window.clearTimeout(highlightTimer.current);
      highlightTimer.current = null;
    }
    void client.call('Overlay.hideHighlight').catch((reason: unknown) => setError(String(reason)));
  }, [client]);

  const selectNode = (node: DomNode) => {
    setSelectedNode(node.nodeId);
    if (node.nodeType === 3 || node.nodeType === 9 || node.nodeName === '#document') return;
    void revealNodeOnPage(client, node.nodeId).catch((reason: unknown) => setError(String(reason)));
  };

  const applyStyle = async (name: string) => {
    if (selectedNode === null || selectedDomNode?.nodeType !== 1) return;
    const value = styleDrafts[name] ?? styles.find((style) => style.name === name)?.value ?? '';
    try {
      const resolved = record(await client.call('DOM.resolveNode', { nodeId: selectedNode }));
      const objectId = stringValue(record(resolved.object).objectId);
      if (!objectId) throw new Error('CDP did not return an object for the selected element');
      try {
        const result = record(await client.call('Runtime.callFunctionOn', {
          objectId,
          functionDeclaration: 'function(property, value) { this.style.setProperty(property, value); }',
          arguments: [{ value: name }, { value }],
          returnByValue: true,
        }));
        const exception = record(result.exceptionDetails);
        if (Object.keys(exception).length) {
          throw new Error(stringValue(exception.text, 'Could not apply the inline style override'));
        }
      } finally {
        await client.call('Runtime.releaseObject', { objectId });
      }
      const response = record(await client.call('CSS.getComputedStyleForNode', { nodeId: selectedNode }));
      const computed = Array.isArray(response.computedStyle) ? response.computedStyle : [];
      setStyles(computed.map((item) => record(item))
        .filter((item) => typeof item.name === 'string' && typeof item.value === 'string')
        .map((item) => ({ name: stringValue(item.name), value: stringValue(item.value) })));
      setStyleDrafts((current) => {
        const next = { ...current };
        delete next[name];
        return next;
      });
      setError('');
    } catch (reason) {
      setError(String(reason));
    }
  };

  const applyMarkup = async () => {
    if (!selectedDomNode || selectedDomNode.nodeName === '#document') return;
    try {
      if (selectedDomNode.nodeType === 3 || selectedDomNode.nodeName === '#text') {
        await client.call('DOM.setNodeValue', { nodeId: selectedDomNode.nodeId, value: markup });
      } else {
        await client.call('DOM.setOuterHTML', {
          nodeId: selectedDomNode.nodeId,
          outerHTML: markup,
        });
      }
      setError('');
      await loadDocument();
    } catch (reason) {
      setError(String(reason));
    }
  };

  const toggleNode = async (node: DomNode) => {
    if (expanded.has(node.nodeId)) {
      setExpanded((current) => {
        const next = new Set(current);
        next.delete(node.nodeId);
        return next;
      });
      return;
    }
    setExpanded((current) => new Set(current).add(node.nodeId));
    if (node.childNodeCount && !node.children?.length) {
      try {
        await client.call('DOM.requestChildNodes', {
          nodeId: node.nodeId,
          depth: 1,
          pierce: true,
        });
      } catch (reason) {
        setError(String(reason));
      }
    }
  };

  return (
    <div className="elements-panel">
      <div className="dom-tree">
        <div className="panel-toolbar">
          <button className="subtle-button" onClick={() => void loadDocument()}>Обновить DOM</button>
        </div>
        <PanelError>{error}</PanelError>
        {root ? (
          <DomTree
            node={root}
            depth={0}
            expanded={expanded}
            selectedNode={selectedNode}
            onToggle={(node) => void toggleNode(node)}
            onSelect={selectNode}
            onHover={showNode}
            onLeave={hideHighlight}
          />
        ) : <div className="empty-state">Загрузка DOM…</div>}
      </div>
      <aside className="computed-styles">
        <div className="inspector-tabs">
          <button
            className={inspectorTab === 'styles' ? 'inspector-tab active' : 'inspector-tab'}
            onClick={() => setInspectorTab('styles')}
          >
            Стили
          </button>
          <button
            className={inspectorTab === 'markup' ? 'inspector-tab active' : 'inspector-tab'}
            onClick={() => setInspectorTab('markup')}
          >
            HTML
          </button>
        </div>
        {selectedNode === null ? (
          <div className="empty-state">Выберите элемент</div>
        ) : inspectorTab === 'styles' ? (
          <>
            <div className="style-panel-heading">
              <strong>Вычисленные стили</strong>
              <span>Изменения добавляют inline-переопределение</span>
            </div>
            <input
              className="style-filter"
              value={styleFilter}
              onChange={(event) => setStyleFilter(event.target.value)}
              placeholder="Фильтр свойств"
              aria-label="Фильтр CSS-свойств"
            />
            <div className="style-list">
              {selectedDomNode?.nodeType !== 1 ? (
                <div className="empty-state">Выберите HTML-элемент для редактирования стилей</div>
              ) : styles.filter((style) => style.name.toLowerCase().includes(styleFilter.trim().toLowerCase())).map((style) => (
                <div className="style-row" key={style.name}>
                  <span title={style.name}>{style.name}</span>
                  <input
                    value={styleDrafts[style.name] ?? style.value}
                    onChange={(event) => setStyleDrafts((current) => ({
                      ...current,
                      [style.name]: event.target.value,
                    }))}
                    aria-label={`Значение CSS-свойства ${style.name}`}
                  />
                  {styleDrafts[style.name] !== undefined
                    && styleDrafts[style.name] !== style.value && (
                    <button className="subtle-button" onClick={() => void applyStyle(style.name)}>
                      Применить
                    </button>
                  )}
                </div>
              ))}
            </div>
          </>
        ) : (
          <>
            <div className="markup-toolbar">
              <span>Редактирование HTML выбранного узла</span>
              <button
                className="subtle-button"
                disabled={!selectedDomNode || selectedDomNode.nodeName === '#document'}
                onClick={() => void applyMarkup()}
              >
                Применить
              </button>
            </div>
            <CodeEditor
              className="markup-code-editor"
              language="html"
              value={markup}
              onChange={setMarkup}
              readOnly={!selectedDomNode || selectedDomNode.nodeName === '#document'}
              ariaLabel="Редактирование HTML выбранного узла"
            />
          </>
        )}
      </aside>
    </div>
  );
}

function DomTree({
  node,
  depth,
  expanded,
  selectedNode,
  onToggle,
  onSelect,
  onHover,
  onLeave,
}: {
  node: DomNode;
  depth: number;
  expanded: Set<number>;
  selectedNode: number | null;
  onToggle: (node: DomNode) => void;
  onSelect: (node: DomNode) => void;
  onHover: (node: DomNode) => void;
  onLeave: () => void;
}) {
  const hasChildren = (node.childNodeCount ?? node.children?.length ?? 0) > 0;
  const attributes = node.attributes ?? [];
  const summary = attributes.reduce<string[]>((result, value, index) => {
    if (index % 2 === 0 && attributes[index + 1] !== undefined) {
      result.push(`${value}="${attributes[index + 1]}"`);
    }
    return result;
  }, []);
  const name = node.localName || node.nodeName.toLowerCase();

  return (
    <div className="dom-node">
      <div
        className={selectedNode === node.nodeId ? 'dom-line selected' : 'dom-line'}
        style={{ paddingLeft: `${depth * 14 + 4}px` }}
        onMouseEnter={() => onHover(node)}
        onMouseLeave={onLeave}
      >
        <button
          className="tree-toggle"
          onClick={() => hasChildren && onToggle(node)}
          aria-label={expanded.has(node.nodeId) ? 'Свернуть узел' : 'Развернуть узел'}
        >
          {hasChildren ? (expanded.has(node.nodeId) ? '▾' : '▸') : ''}
        </button>
        <button className="dom-label" onClick={() => onSelect(node)}>
          <span className="tag-name">&lt;{name}</span>
          {summary.map((attribute) => <span className="tag-attribute" key={attribute}> {attribute}</span>)}
          {hasChildren ? <span className="tag-name">&gt;</span> : <span className="tag-name"> /&gt;</span>}
        </button>
      </div>
      {expanded.has(node.nodeId) && node.children?.map((child) => (
        <DomTree
          key={child.nodeId}
          node={child}
          depth={depth + 1}
          expanded={expanded}
          selectedNode={selectedNode}
          onToggle={onToggle}
          onSelect={onSelect}
          onHover={onHover}
          onLeave={onLeave}
        />
      ))}
    </div>
  );
}

export function StoragePanel({ client, targetUrl }: Props & { targetUrl: string }) {
  const [storageType, setStorageType] = useState<'local' | 'session'>('local');
  const [items, setItems] = useState<Array<[string, string]>>([]);
  const [key, setKey] = useState('');
  const [value, setValue] = useState('');
  const [error, setError] = useState('');
  const origin = useMemo(() => {
    try {
      const url = new URL(targetUrl);
      return url.origin === 'null' ? '' : url.origin;
    } catch {
      return '';
    }
  }, [targetUrl]);

  const storageId = { securityOrigin: origin, isLocalStorage: storageType === 'local' };
  const refresh = useCallback(async () => {
    if (!origin) {
      setError('Для этого окна нельзя определить origin Web Storage.');
      return;
    }
    try {
      const response = record(await client.call('DOMStorage.getDOMStorageItems', { storageId }));
      const entries = Array.isArray(response.entries) ? response.entries : [];
      setItems(entries.filter((entry): entry is [string, string] =>
        Array.isArray(entry) && typeof entry[0] === 'string' && typeof entry[1] === 'string',
      ));
      setError('');
    } catch (reason) {
      setError(String(reason));
    }
  }, [client, origin, storageType]);

  useEffect(() => {
    void client.call('DOMStorage.enable').then(refresh).catch((reason: unknown) => setError(String(reason)));
  }, [client, refresh]);

  const saveItem = async (event: FormEvent) => {
    event.preventDefault();
    if (!key.trim()) return;
    try {
      await client.call('DOMStorage.setDOMStorageItem', {
        storageId,
        key,
        value,
      });
      setKey('');
      setValue('');
      await refresh();
    } catch (reason) {
      setError(String(reason));
    }
  };

  const deleteItem = async (itemKey: string) => {
    try {
      await client.call('DOMStorage.removeDOMStorageItem', { storageId, key: itemKey });
      await refresh();
    } catch (reason) {
      setError(String(reason));
    }
  };

  return (
    <div className="storage-panel">
      <div className="panel-toolbar">
        <select value={storageType} onChange={(event) => setStorageType(event.target.value as 'local' | 'session')}>
          <option value="local">localStorage</option>
          <option value="session">sessionStorage</option>
        </select>
        <span className="muted">{origin || 'origin недоступен'}</span>
        <button className="subtle-button" onClick={() => void refresh()}>Обновить</button>
      </div>
      <PanelError>{error}</PanelError>
      <div className="storage-table-wrap">
        <table className="storage-table">
          <thead><tr><th>Ключ</th><th>Значение</th><th /></tr></thead>
          <tbody>
            {items.map(([itemKey, itemValue]) => (
              <tr key={itemKey}>
                <td>{itemKey}</td>
                <td><code>{itemValue}</code></td>
                <td><button className="icon-button" onClick={() => void deleteItem(itemKey)} aria-label={`Удалить ${itemKey}`}>×</button></td>
              </tr>
            ))}
          </tbody>
        </table>
        {!items.length && <div className="empty-state">Нет записей в выбранном хранилище</div>}
      </div>
      <form className="storage-add" onSubmit={(event) => void saveItem(event)}>
        <input value={key} onChange={(event) => setKey(event.target.value)} placeholder="Ключ" aria-label="Ключ" />
        <input value={value} onChange={(event) => setValue(event.target.value)} placeholder="Значение" aria-label="Значение" />
        <button type="submit">Добавить / изменить</button>
      </form>
    </div>
  );
}

export function SourcesPanel({ client }: Props) {
  const [scripts, setScripts] = useState<ScriptInfo[]>([]);
  const [activeScript, setActiveScript] = useState<ScriptInfo | null>(null);
  const [source, setSource] = useState('');
  const [line, setLine] = useState('1');
  const [breakpoints, setBreakpoints] = useState<Array<{ id: string; url: string; line: number }>>([]);
  const [paused, setPaused] = useState(false);
  const [callFrames, setCallFrames] = useState<Array<{ functionName: string; url: string; line: number }>>([]);
  const [error, setError] = useState('');
  const sourceLanguage = sourceLanguageFor(activeScript?.url ?? '');

  useCdpEvent<Record<string, unknown>>(client, 'Debugger.scriptParsed', (event) => {
    const scriptId = stringValue(event.scriptId);
    if (!scriptId) return;
    const item = {
      scriptId,
      url: stringValue(event.url, '(inline script)'),
      hash: stringValue(event.hash),
    };
    setScripts((current) => current.some((script) => script.scriptId === scriptId)
      ? current
      : [...current, item]);
  });
  useCdpEvent<Record<string, unknown>>(client, 'Debugger.paused', (event) => {
    setPaused(true);
    const frames = Array.isArray(event.callFrames) ? event.callFrames : [];
    setCallFrames(frames.map((frame) => {
      const item = record(frame);
      const location = record(item.location);
      return {
        functionName: stringValue(item.functionName, '(anonymous)'),
        url: stringValue(item.url),
        line: numberValue(location.lineNumber) + 1,
      };
    }));
  });
  useCdpEvent(client, 'Debugger.resumed', () => {
    setPaused(false);
    setCallFrames([]);
  });

  useEffect(() => {
    void client.call('Debugger.enable').catch((reason: unknown) => setError(String(reason)));
  }, [client]);

  const loadScript = async (script: ScriptInfo) => {
    setActiveScript(script);
    try {
      const response = record(await client.call('Debugger.getScriptSource', { scriptId: script.scriptId }));
      setSource(stringValue(response.scriptSource));
      setError('');
    } catch (reason) {
      setError(String(reason));
    }
  };

  const setBreakpoint = async () => {
    if (!activeScript?.url) {
      setError('Для выбранного скрипта нельзя установить breakpoint по URL.');
      return;
    }
    const lineNumber = Math.max(1, Number.parseInt(line, 10) || 1);
    try {
      const response = record(await client.call('Debugger.setBreakpointByUrl', {
        url: activeScript.url,
        lineNumber: lineNumber - 1,
        columnNumber: 0,
      }));
      const breakpointId = stringValue(response.breakpointId);
      if (breakpointId) {
        setBreakpoints((current) => [...current, {
          id: breakpointId,
          url: activeScript.url,
          line: lineNumber,
        }]);
      }
      setError('');
    } catch (reason) {
      setError(String(reason));
    }
  };

  const clearBreakpoint = async (breakpointId: string) => {
    try {
      await client.call('Debugger.removeBreakpoint', { breakpointId });
      setBreakpoints((current) => current.filter((item) => item.id !== breakpointId));
    } catch (reason) {
      setError(String(reason));
    }
  };

  const step = async (method: 'Debugger.resume' | 'Debugger.stepOver' | 'Debugger.stepInto' | 'Debugger.stepOut') => {
    try {
      await client.call(method);
    } catch (reason) {
      setError(String(reason));
    }
  };

  return (
    <div className="sources-panel">
      <aside className="source-list">
        <div className="panel-toolbar"><strong>Скрипты</strong><span className="muted">{scripts.length}</span></div>
        {scripts.map((script) => (
          <button
            className={activeScript?.scriptId === script.scriptId ? 'source-item active' : 'source-item'}
            key={script.scriptId}
            onClick={() => void loadScript(script)}
            title={script.url}
          >
            {script.url || '(inline script)'}
          </button>
        ))}
      </aside>
      <div className="source-editor">
        <div className="panel-toolbar source-actions">
          <div className="debug-controls">
            <button disabled={!paused} onClick={() => void step('Debugger.resume')}>Продолжить</button>
            <button disabled={!paused} onClick={() => void step('Debugger.stepOver')}>Шаг через</button>
            <button disabled={!paused} onClick={() => void step('Debugger.stepInto')}>Шаг внутрь</button>
            <button disabled={!paused} onClick={() => void step('Debugger.stepOut')}>Шаг наружу</button>
          </div>
          <input
            aria-label="Строка breakpoint"
            className="line-number-input"
            value={line}
            onChange={(event) => setLine(event.target.value)}
            inputMode="numeric"
          />
          <button className="subtle-button" disabled={!activeScript} onClick={() => void setBreakpoint()}>
            Поставить breakpoint
          </button>
        </div>
        {paused && (
          <div className="call-frames">
            <strong>Выполнение приостановлено</strong>
            {callFrames.map((frame, index) => (
              <div key={`${frame.url}:${frame.line}:${index}`}>
                {frame.functionName} — {frame.url}:{frame.line}
              </div>
            ))}
          </div>
        )}
        <PanelError>{error}</PanelError>
        {breakpoints.length > 0 && (
          <div className="breakpoint-list">
            {breakpoints.map((breakpoint) => (
              <button key={breakpoint.id} onClick={() => void clearBreakpoint(breakpoint.id)}>
                {breakpoint.url}:{breakpoint.line} <span>×</span>
              </button>
            ))}
          </div>
        )}
        {activeScript ? <CodeEditor
          className="source-code-editor"
          value={source}
          language={sourceLanguage}
          readOnly
          ariaLabel="Исходный код выбранного скрипта"
        /> : <div className="empty-state">Выберите скрипт для просмотра</div>}
      </div>
    </div>
  );
}

export function PerformancePanel({ client }: Props) {
  const [metrics, setMetrics] = useState<Array<{ name: string; value: number }>>([]);
  const [error, setError] = useState('');

  const refresh = useCallback(async () => {
    try {
      await client.call('Performance.enable');
      const response = record(await client.call('Performance.getMetrics'));
      const values = Array.isArray(response.metrics) ? response.metrics : [];
      setMetrics(values.map((metric) => record(metric))
        .filter((metric) => typeof metric.name === 'string' && typeof metric.value === 'number')
        .map((metric) => ({ name: metric.name as string, value: metric.value as number })));
      setError('');
    } catch (reason) {
      setError(String(reason));
    }
  }, [client]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  return (
    <div className="performance-panel">
      <div className="panel-toolbar">
        <strong>Снимок метрик WebView2</strong>
        <button className="subtle-button" onClick={() => void refresh()}>Обновить</button>
      </div>
      <PanelError>{error}</PanelError>
      <div className="metric-grid">
        {metrics.map((metric) => (
          <div className="metric-card" key={metric.name}>
            <span>{metric.name}</span>
            <strong>{metric.value.toLocaleString(undefined, { maximumFractionDigits: 3 })}</strong>
          </div>
        ))}
      </div>
      <p className="muted">Это снимок доступных метрик. Запись и анализ профиля загрузки добавим отдельным этапом.</p>
    </div>
  );
}

export function AccessibilityPanel({ client }: Props) {
  const [nodes, setNodes] = useState<Array<{
    role: string;
    name: string;
    ignored: boolean;
    backendDOMNodeId?: number;
  }>>([]);
  const [error, setError] = useState('');

  const jumpToNode = async (node: (typeof nodes)[number]) => {
    if (node.backendDOMNodeId === undefined) return;
    try {
      const response = record(await client.call('DOM.pushNodesByBackendIdsToFrontend', {
        backendNodeIds: [node.backendDOMNodeId],
      }));
      const nodeIds = Array.isArray(response.nodeIds) ? response.nodeIds : [];
      const nodeId = numberValue(nodeIds[0], -1);
      if (nodeId < 0) throw new Error('CDP could not resolve the accessibility node to a DOM node');
      await revealNodeOnPage(client, nodeId);
      setError('');
    } catch (reason) {
      setError(String(reason));
    }
  };

  const refresh = useCallback(async () => {
    try {
      await Promise.all([
        client.call('Accessibility.enable'),
        client.call('DOM.enable'),
        client.call('Overlay.enable'),
      ]);
      const response = record(await client.call('Accessibility.getFullAXTree'));
      const values = Array.isArray(response.nodes) ? response.nodes : [];
      setNodes(values.map((value) => {
        const node = record(value);
        const role = record(node.role);
        const name = record(node.name);
        return {
          role: stringValue(role.value, 'unknown'),
          name: stringValue(name.value),
          ignored: node.ignored === true,
          backendDOMNodeId: typeof node.backendDOMNodeId === 'number'
            ? node.backendDOMNodeId
            : undefined,
        };
      }).filter((node) => !node.ignored));
      setError('');
    } catch (reason) {
      setError(String(reason));
    }
  }, [client]);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  return (
    <div className="accessibility-panel">
      <div className="panel-toolbar">
        <strong>Дерево доступности</strong>
        <button className="subtle-button" onClick={() => void refresh()}>Обновить</button>
      </div>
      <PanelError>{error}</PanelError>
      <div className="ax-tree">
        {nodes.map((node, index) => (
          <button
            className="ax-node"
            key={`${node.role}:${node.name}:${index}`}
            disabled={node.backendDOMNodeId === undefined}
            onClick={() => void jumpToNode(node)}
            title={node.backendDOMNodeId === undefined
              ? 'Для этого узла DOM-элемент недоступен'
              : 'Прокрутить страницу к узлу и подсветить его'}
          >
            <span>{node.role}</span>{node.name && <strong>{node.name}</strong>}
          </button>
        ))}
        {!nodes.length && <div className="empty-state">Нет доступных узлов</div>}
      </div>
    </div>
  );
}
