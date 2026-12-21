import { DestroyRef, Injectable, InjectionToken, effect, inject } from '@angular/core';
import { LiveSocket, LiveSocketConfig, liveSocketConfig } from '../../api/live-socket';

/** Where the notifications socket is and how to authenticate (ADR 0009). */
export const NOTIFICATIONS_CONFIG = new InjectionToken<LiveSocketConfig>('NOTIFICATIONS_CONFIG', {
  factory: () => liveSocketConfig('/ws/notifications'),
});

/** What the API tells the open web: only that a record of the user changed. */
export type NotificationType = 'alert.created' | 'mail.received';

const TYPES: readonly NotificationType[] = ['alert.created', 'mail.received'];

interface Watcher {
  readonly types: readonly NotificationType[];
  readonly refresh: () => void;
}

/**
 * The one `/ws/notifications` socket of the management web. Views watch the
 * types they show and reload over REST when one arrives. A socket that drops
 * may have missed some, so every view also reloads when it reconnects.
 * Provided by the management layout: logging out or leaving `/app` closes it.
 */
@Injectable()
export class LiveNotifications {
  private readonly watchers = new Set<Watcher>();
  private readonly socket = new LiveSocket(inject(NOTIFICATIONS_CONFIG), (data) => {
    const type = parseType(data);
    if (type) this.run((watcher) => watcher.types.includes(type));
  });
  private connectedBefore = false;

  readonly status = this.socket.status;

  constructor() {
    effect(() => {
      if (this.status() !== 'connected') return;
      // The first connection follows the views' own first load.
      if (this.connectedBefore) this.run(() => true);
      this.connectedBefore = true;
    });
    inject(DestroyRef).onDestroy(() => this.socket.close());
  }

  /**
   * Calls `refresh` for each notification of `types` and after each
   * reconnection. Returns the function that stops watching.
   */
  watch(types: readonly NotificationType[], refresh: () => void): () => void {
    const watcher = { types, refresh };
    this.watchers.add(watcher);
    return () => this.watchers.delete(watcher);
  }

  private run(matches: (watcher: Watcher) => boolean): void {
    for (const watcher of [...this.watchers]) {
      if (matches(watcher)) watcher.refresh();
    }
  }
}

/** The socket only carries what the API sends, but a bad frame must not break the page. */
export function parseType(data: unknown): NotificationType | null {
  if (typeof data !== 'string') return null;
  try {
    const message = JSON.parse(data) as Record<string, unknown>;
    const type = message['type'];
    return TYPES.includes(type as NotificationType) && typeof message['id'] === 'number'
      ? (type as NotificationType)
      : null;
  } catch {
    return null;
  }
}
