import { inject, signal } from '@angular/core';
import { ApiSession } from '../auth/api-session';

export type LiveSocketStatus = 'connecting' | 'connected' | 'reconnecting' | 'unauthorized';

export interface LiveSocketConfig {
  readonly url: string;
  /** The user's access token, read at each connection because it changes. */
  readonly token: () => string | null;
  /** Gets a new access token; false when the session is over. */
  readonly renew: () => Promise<boolean>;
}

/**
 * Where a WebSocket of the API is and how to authenticate. In development the
 * Angular dev server proxies `/ws` to the API (see `proxy.conf.json`).
 */
export function liveSocketConfig(path: string): LiveSocketConfig {
  const session = inject(ApiSession);
  return {
    url: `${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}${path}`,
    token: () => session.accessToken(),
    renew: () => session.refresh(),
  };
}

/** Close code the API uses for a missing or wrong token (ADR 0003). */
const POLICY_VIOLATION = 1008;
/** The API rejects a token at once: a socket open for longer had a good one. */
const ACCEPTED_AFTER_MS = 10_000;
const FIRST_RETRY_MS = 1_000;
const MAX_RETRY_MS = 30_000;

/**
 * A WebSocket of the API that stays open: it sends the token first (ADR 0003),
 * renews it when it expires and reconnects when the connection drops.
 */
export class LiveSocket {
  private readonly state = signal<LiveSocketStatus>('connecting');
  private socket?: WebSocket;
  private openedAt = 0;
  private retryTimer?: ReturnType<typeof setTimeout>;
  private retryMs = FIRST_RETRY_MS;
  private stopped = false;
  /** One new token per rejection, so a user without the permission is not retried forever. */
  private renewed = false;

  readonly status = this.state.asReadonly();

  constructor(
    private readonly config: LiveSocketConfig,
    private readonly onMessage?: (data: unknown) => void,
  ) {
    this.connect();
  }

  /** Sends one message, or drops it while there is no connection. */
  send(message: object): void {
    if (this.state() === 'connected') this.socket?.send(JSON.stringify(message));
  }

  close(): void {
    this.stopped = true;
    clearTimeout(this.retryTimer);
    this.socket?.close();
  }

  private connect(): void {
    const socket = new WebSocket(this.config.url);
    this.socket = socket;
    socket.onopen = () => {
      socket.send(JSON.stringify({ token: this.config.token() }));
      this.openedAt = Date.now();
      this.state.set('connected');
      this.retryMs = FIRST_RETRY_MS;
    };
    socket.onmessage = (event) => this.onMessage?.(event.data);
    socket.onclose = (event) => {
      if (this.stopped) return;
      // The access token lasts 15 minutes and these sockets stay open all day:
      // an expired token is renewed once. Retrying with the same one would be
      // rejected again.
      if (event.code === POLICY_VIOLATION) {
        const accepted =
          this.state() === 'connected' && Date.now() - this.openedAt >= ACCEPTED_AFTER_MS;
        if (this.renewed && !accepted) {
          this.state.set('unauthorized');
          return;
        }
        this.renewed = true;
        this.state.set('reconnecting');
        void this.config.renew().then((renewed) => {
          if (this.stopped) return;
          if (renewed) this.connect();
          else this.state.set('unauthorized');
        });
        return;
      }
      this.state.set('reconnecting');
      // Back off so a stopped API is not hammered, but keep trying: the page
      // stays open all day and must recover from API restarts.
      this.retryTimer = setTimeout(() => this.connect(), this.retryMs);
      this.retryMs = Math.min(this.retryMs * 2, MAX_RETRY_MS);
    };
  }
}
