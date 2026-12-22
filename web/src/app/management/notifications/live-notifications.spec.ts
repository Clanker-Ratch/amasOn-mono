import { TestBed } from '@angular/core/testing';
import { LiveSocketConfig } from '../../api/live-socket';
import { LiveNotifications, NOTIFICATIONS_CONFIG, parseType } from './live-notifications';

/** Stand-in for the browser WebSocket, driven by the test. */
class FakeSocket {
  static instances: FakeSocket[] = [];
  readonly sent: string[] = [];
  onopen?: () => void;
  onmessage?: (event: { data: unknown }) => void;
  onclose?: (event: { code: number }) => void;
  closed = false;

  constructor(readonly url: string) {
    FakeSocket.instances.push(this);
  }

  send(data: string) {
    this.sent.push(data);
  }

  close() {
    this.closed = true;
  }

  static latest(): FakeSocket {
    return FakeSocket.instances[FakeSocket.instances.length - 1];
  }
}

const CONFIG: LiveSocketConfig = {
  url: 'ws://test/ws/notifications',
  token: () => 'token-1',
  renew: async () => true,
};

describe('LiveNotifications', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    FakeSocket.instances = [];
    vi.stubGlobal('WebSocket', FakeSocket);
    TestBed.configureTestingModule({
      providers: [LiveNotifications, { provide: NOTIFICATIONS_CONFIG, useValue: CONFIG }],
    });
  });

  afterEach(() => {
    vi.unstubAllGlobals();
    vi.useRealTimers();
  });

  function open(): LiveNotifications {
    const service = TestBed.inject(LiveNotifications);
    FakeSocket.latest().onopen?.();
    TestBed.tick();
    return service;
  }

  function push(data: unknown) {
    FakeSocket.latest().onmessage?.({ data });
  }

  it('authenticates with the token first', () => {
    open();
    expect(FakeSocket.latest().url).toBe('ws://test/ws/notifications');
    expect(FakeSocket.latest().sent).toEqual([JSON.stringify({ token: 'token-1' })]);
  });

  it('runs only the watchers of the type that arrived', () => {
    const service = open();
    const alerts = vi.fn();
    const mail = vi.fn();
    service.watch(['alert.created'], alerts);
    service.watch(['mail.received'], mail);

    push(JSON.stringify({ type: 'mail.received', id: 4 }));

    expect(mail).toHaveBeenCalledTimes(1);
    expect(alerts).not.toHaveBeenCalled();
  });

  it('ignores frames it does not understand', () => {
    const service = open();
    const refresh = vi.fn();
    service.watch(['alert.created', 'mail.received'], refresh);

    for (const data of ['not json', '{"type":"other","id":1}', '{"type":"alert.created"}', 7]) {
      push(data);
    }

    expect(refresh).not.toHaveBeenCalled();
  });

  it('reloads every view after a reconnection, not after the first connection', async () => {
    const service = open();
    const refresh = vi.fn();
    service.watch(['mail.received'], refresh);
    expect(refresh).not.toHaveBeenCalled();

    FakeSocket.latest().onclose?.({ code: 1006 });
    TestBed.tick();
    await vi.advanceTimersByTimeAsync(1_000);
    FakeSocket.latest().onopen?.();
    TestBed.tick();

    expect(FakeSocket.instances.length).toBe(2);
    expect(refresh).toHaveBeenCalledTimes(1);
  });

  it('stops calling a view that stopped watching', () => {
    const service = open();
    const refresh = vi.fn();
    const stop = service.watch(['alert.created'], refresh);
    stop();

    push(JSON.stringify({ type: 'alert.created', id: 1 }));

    expect(refresh).not.toHaveBeenCalled();
  });

  it('closes the socket with its provider', () => {
    open();
    TestBed.resetTestingModule();
    expect(FakeSocket.latest().closed).toBe(true);
  });
});

describe('parseType', () => {
  it('accepts the documented notifications', () => {
    expect(parseType('{"type":"alert.created","id":3}')).toBe('alert.created');
    expect(parseType('{"type":"mail.received","id":9}')).toBe('mail.received');
  });
});
