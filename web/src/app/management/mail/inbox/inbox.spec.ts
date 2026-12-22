import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { MailService, MessageSummary } from '../mail.service';
import { LiveNotifications, NotificationType } from '../../notifications/live-notifications';
import { INBOX_REFRESH_MS, Inbox } from './inbox';

function summary(id: number, subject: string): MessageSummary {
  return {
    id,
    from: 'ana@amason.com',
    subject,
    sent_at: '2026-12-17T10:00:00Z',
    read: false,
  } as MessageSummary;
}

/** Stand-in for the notifications socket: the test says when mail arrives. */
class FakeLiveNotifications {
  readonly watchers = new Set<{ types: readonly NotificationType[]; refresh: () => void }>();

  watch(types: readonly NotificationType[], refresh: () => void): () => void {
    const watcher = { types, refresh };
    this.watchers.add(watcher);
    return () => this.watchers.delete(watcher);
  }

  push(type: NotificationType): void {
    for (const watcher of this.watchers) if (watcher.types.includes(type)) watcher.refresh();
  }
}

describe('Inbox live refresh', () => {
  let calls: number;
  let next: () => Promise<MessageSummary[]>;
  let live: FakeLiveNotifications;

  beforeEach(() => {
    calls = 0;
    next = async () => [summary(1, 'First')];
    live = new FakeLiveNotifications();
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        { provide: LiveNotifications, useValue: live },
        {
          provide: MailService,
          useValue: {
            inbox: () => {
              calls++;
              return next();
            },
          },
        },
      ],
    });
  });

  async function render() {
    const fixture = TestBed.createComponent(Inbox);
    await fixture.whenStable();
    fixture.detectChanges();
    return fixture;
  }

  it('shows a new message as soon as the API says it arrived', async () => {
    const fixture = await render();
    next = async () => [summary(2, 'Second'), summary(1, 'First')];

    live.push('mail.received');
    await fixture.whenStable();
    fixture.detectChanges();

    expect(calls).toBe(2);
    expect(fixture.nativeElement.textContent).toContain('Second');
  });

  it('does not reload for other notifications', async () => {
    await render();
    live.push('alert.created');
    expect(calls).toBe(1);
  });

  it('marks external mail and only warns about unverified identities', async () => {
    next = async () => [
      { ...summary(1, 'Internal') },
      { ...summary(2, 'Verified partner'), inbound_origin: 'verified' },
      { ...summary(3, 'Unknown external sender'), inbound_origin: 'unverified' },
      { ...summary(4, 'Unverified colleague address'), inbound_origin: 'unverified_identity' },
    ];
    const fixture = await render();
    const messages = Array.from(fixture.nativeElement.querySelectorAll('li')) as HTMLElement[];
    expect(messages.map((row) => row.querySelector('.mail-origin')?.textContent?.trim())).toEqual([
      undefined,
      'External',
      'External',
      'External',
    ]);
    expect(
      messages.map((row) => row.querySelector('.mail-unverified')?.textContent?.trim()),
    ).toEqual([undefined, undefined, undefined, 'Unverified']);
  });

  it('keeps the list when a refresh fails', async () => {
    const fixture = await render();
    next = async () => {
      throw new Error('offline');
    };
    live.push('mail.received');
    await fixture.whenStable();
    fixture.detectChanges();
    expect(fixture.nativeElement.textContent).toContain('First');
    expect(fixture.nativeElement.querySelector('[role="alert"]')).toBeNull();
  });

  it('stops listening once the inbox is left', async () => {
    const fixture = await render();
    fixture.destroy();
    live.push('mail.received');
    expect(live.watchers.size).toBe(0);
    expect(calls).toBe(1);
  });

  describe('periodic reload, for mail that does not go through the API', () => {
    beforeEach(() => vi.useFakeTimers());
    afterEach(() => {
      vi.restoreAllMocks();
      vi.useRealTimers();
    });

    async function tick(ms: number) {
      await vi.advanceTimersByTimeAsync(ms);
    }

    it('shows new messages after each interval', async () => {
      const fixture = TestBed.createComponent(Inbox);
      await tick(0);
      next = async () => [summary(2, 'From a mail client'), summary(1, 'First')];
      await tick(INBOX_REFRESH_MS);
      fixture.detectChanges();
      expect(calls).toBe(2);
      expect(fixture.nativeElement.textContent).toContain('From a mail client');
    });

    it('skips reloads while the tab is hidden', async () => {
      TestBed.createComponent(Inbox);
      await tick(0);
      vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
      await tick(INBOX_REFRESH_MS);
      expect(calls).toBe(1);
    });

    it('stops once the inbox is left', async () => {
      const fixture = TestBed.createComponent(Inbox);
      await tick(0);
      fixture.destroy();
      await tick(INBOX_REFRESH_MS * 3);
      expect(calls).toBe(1);
    });
  });
});
