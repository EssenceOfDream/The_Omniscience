import { invoke } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';

type CdpPayload = {
  requestId?: string;
  result?: unknown;
  error?: string;
  method?: string;
  params?: unknown;
};

type PendingRequest = {
  resolve: (value: unknown) => void;
  reject: (reason: Error) => void;
  timeout: number;
};

export class CdpClient {
  private readonly pending = new Map<string, PendingRequest>();
  private readonly listeners = new Map<string, Set<(params: unknown) => void>>();
  private readonly subscribed = new Map<string, Promise<void>>();
  private unlistenResponse?: UnlistenFn;
  private unlistenEvent?: UnlistenFn;
  private unlistenError?: UnlistenFn;
  private readyPromise?: Promise<void>;
  private disposed = false;
  private generation = 0;
  private requestSequence = 0;
  onError?: (error: Error) => void;

  constructor(readonly targetLabel: string) {}

  start() {
    void this.ensureReady().catch((reason: unknown) => this.onError?.(new Error(String(reason))));
    return () => this.stop();
  }

  private ensureReady() {
    if (this.readyPromise) return this.readyPromise;
    this.disposed = false;
    const generation = ++this.generation;
    this.readyPromise = (async () => {
      const unlistenResponse = await listen<CdpPayload>('omni-devtools:cdp-response', ({ payload }) => {
        if (!payload.requestId) return;
        const pending = this.pending.get(payload.requestId);
        if (!pending) return;
        clearTimeout(pending.timeout);
        this.pending.delete(payload.requestId);
        if (payload.error) pending.reject(new Error(payload.error));
        else pending.resolve(payload.result);
      });
      let unlistenError: UnlistenFn | undefined;
      try {
        unlistenError = await listen<CdpPayload>('omni-devtools:cdp-error', ({ payload }) => {
          this.onError?.(new Error(
            `Could not subscribe to ${payload.method ?? 'CDP event'}: ${payload.error ?? 'unknown error'}`,
          ));
        });
        const unlistenEvent = await listen<CdpPayload>('omni-devtools:cdp-event', ({ payload }) => {
          if (!payload.method) return;
          for (const listener of this.listeners.get(payload.method) ?? []) {
            try {
              listener(payload.params);
            } catch (reason) {
              this.onError?.(new Error(String(reason)));
            }
          }
        });
        if (this.disposed || generation !== this.generation) {
          unlistenResponse();
          unlistenError();
          unlistenEvent();
          return;
        }
        this.unlistenResponse = unlistenResponse;
        this.unlistenEvent = unlistenEvent;
        this.unlistenError = unlistenError;
      } catch (reason) {
        unlistenResponse();
        unlistenError?.();
        throw reason;
      }
    })();
    return this.readyPromise;
  }

  private stop() {
    this.disposed = true;
    this.generation += 1;
    this.unlistenResponse?.();
    this.unlistenEvent?.();
    this.unlistenError?.();
    this.unlistenResponse = undefined;
    this.unlistenEvent = undefined;
    this.unlistenError = undefined;
    this.readyPromise = undefined;
    this.subscribed.clear();
    for (const [requestId, pending] of this.pending) {
      clearTimeout(pending.timeout);
      pending.reject(new Error('DevTools window closed'));
      this.pending.delete(requestId);
    }
  }

  async call<T = unknown>(method: string, params: Record<string, unknown> = {}) {
    await this.ensureReady();

    const requestId = `${Date.now()}-${++this.requestSequence}`;
    const result = new Promise<T>((resolve, reject) => {
      const timeout = window.setTimeout(() => {
        this.pending.delete(requestId);
        reject(new Error(`CDP request timed out: ${method}`));
      }, 20_000);
      this.pending.set(requestId, {
        resolve: resolve as (value: unknown) => void,
        reject,
        timeout,
      });
    });

    try {
      await invoke('devtools_cdp_command', {
        targetLabel: this.targetLabel,
        requestId,
        method,
        params,
      });
    } catch (reason) {
      const pending = this.pending.get(requestId);
      if (pending) {
        clearTimeout(pending.timeout);
        this.pending.delete(requestId);
        pending.reject(new Error(String(reason)));
      }
    }

    return result;
  }

  on(method: string, listener: (params: unknown) => void) {
    const listeners = this.listeners.get(method) ?? new Set();
    listeners.add(listener);
    this.listeners.set(method, listeners);

    if (!this.subscribed.has(method)) {
      const subscription = this.ensureReady().then(async () => {
        await invoke('devtools_cdp_subscribe', {
          targetLabel: this.targetLabel,
          eventName: method,
        });
      });
      this.subscribed.set(method, subscription);
      void subscription.catch((reason: unknown) => {
        this.subscribed.delete(method);
        this.onError?.(new Error(String(reason)));
      });
    }

    return () => {
      listeners.delete(listener);
      if (!listeners.size) this.listeners.delete(method);
    };
  }
}
