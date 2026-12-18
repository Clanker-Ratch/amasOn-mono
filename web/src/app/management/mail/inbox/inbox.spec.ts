import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { MailService, MessageSummary } from '../mail.service';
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

describe('Inbox auto-refresh', () => {
  let calls: number;
  let next: () => Promise<MessageSummary[]>;

  beforeEach(() => {
    vi.useFakeTimers();
    calls = 0;
    next = async () => [summary(1, 'First')];
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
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

  afterEach(() => vi.useRealTimers());

  async function tick(ms: number) {
    await vi.advanceTimersByTimeAsync(ms);
    TestBed.inject(MailService);
  }

  it('shows new messages after each interval', async () => {
    const fixture = TestBed.createComponent(Inbox);
    await tick(0);
    fixture.detectChanges();
    next = async () => [summary(2, 'Second'), summary(1, 'First')];
    await tick(INBOX_REFRESH_MS);
    fixture.detectChanges();
    expect(calls).toBe(2);
    expect(fixture.nativeElement.textContent).toContain('Second');
  });

  it('marks external mail and only warns about unverified identities', async () => {
    next = async () => [
      { ...summary(1, 'Internal') },
      { ...summary(2, 'Verified partner'), inbound_origin: 'verified' },
      { ...summary(3, 'Unknown external sender'), inbound_origin: 'unverified' },
      { ...summary(4, 'Unverified colleague address'), inbound_origin: 'unverified_identity' },
    ];
    const fixture = TestBed.createComponent(Inbox);
    await tick(0);
    fixture.detectChanges();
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
    const fixture = TestBed.createComponent(Inbox);
    await tick(0);
    next = async () => {
      throw new Error('offline');
    };
    await tick(INBOX_REFRESH_MS);
    fixture.detectChanges();
    expect(fixture.nativeElement.textContent).toContain('First');
    expect(fixture.nativeElement.querySelector('[role="alert"]')).toBeNull();
  });

  it('skips refreshes while the tab is hidden', async () => {
    const fixture = TestBed.createComponent(Inbox);
    await tick(0);
    vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('hidden');
    await tick(INBOX_REFRESH_MS);
    expect(calls).toBe(1);
    fixture.destroy();
  });

  it('stops polling once the inbox is left', async () => {
    const fixture = TestBed.createComponent(Inbox);
    await tick(0);
    fixture.destroy();
    await tick(INBOX_REFRESH_MS * 3);
    expect(calls).toBe(1);
  });
});
