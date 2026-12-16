import { TestBed } from '@angular/core/testing';
import { POSITIONS_CONFIG, PositionSender } from './position-sender.service';

/** Stand-in for the browser WebSocket, driven by the test. */
class FakeSocket {
  static latest: FakeSocket;
  readonly sent: string[] = [];
  onopen?: () => void;
  onclose?: (event: { code: number }) => void;
  closed = false;

  constructor(readonly url: string) {
    FakeSocket.latest = this;
  }

  send(data: string) {
    this.sent.push(data);
  }

  close() {
    this.closed = true;
  }
}

const TOKEN = '{"token":"dev"}';

describe('PositionSender', () => {
  let found: (position: object) => void;
  let failed: (error: object) => void;
  const geolocation = { watchPosition: vi.fn(), clearWatch: vi.fn() };
  const lock = { release: vi.fn(async () => undefined) };
  const wakeLock = { request: vi.fn(async () => lock) };

  beforeEach(() => {
    vi.clearAllMocks();
    geolocation.watchPosition.mockImplementation((success, error) => {
      found = success;
      failed = error;
      return 7;
    });
    vi.stubGlobal('WebSocket', FakeSocket);
    Object.defineProperty(navigator, 'geolocation', { value: geolocation, configurable: true });
    Object.defineProperty(navigator, 'wakeLock', { value: wakeLock, configurable: true });
    vi.useFakeTimers();
    TestBed.configureTestingModule({
      providers: [
        PositionSender,
        {
          provide: POSITIONS_CONFIG,
          useValue: { url: 'ws://test/ws/positions', token: () => 'dev', renew: async () => false },
        },
      ],
    });
  });

  afterEach(() => {
    TestBed.resetTestingModule();
    vi.useRealTimers();
    vi.unstubAllGlobals();
    Reflect.deleteProperty(navigator, 'geolocation');
    Reflect.deleteProperty(navigator, 'wakeLock');
  });

  function start() {
    const sender = TestBed.inject(PositionSender);
    sender.start('1234LMN');
    FakeSocket.latest.onopen!();
    return sender;
  }

  const fix = (latitude: number, speed: number | null = null) => ({
    coords: { latitude, longitude: -4.4214, speed },
    timestamp: Date.parse('2026-12-11T10:46:00Z'),
  });

  it('asks for nothing until the route starts', () => {
    expect(TestBed.inject(PositionSender).status()).toBe('off');
    expect(geolocation.watchPosition).not.toHaveBeenCalled();
  });

  it('sends the latest position every 5 seconds in the agreed format', () => {
    const sender = start();
    expect(sender.status()).toBe('locating');
    vi.advanceTimersByTime(5_000);
    expect(FakeSocket.latest.sent).toEqual([TOKEN]);

    found(fix(36.7));
    found(fix(36.7213, 10));
    expect(sender.status()).toBe('sending');
    vi.advanceTimersByTime(4_999);
    expect(FakeSocket.latest.sent).toEqual([TOKEN]);
    vi.advanceTimersByTime(1);

    expect(JSON.parse(FakeSocket.latest.sent[1])).toEqual({
      vehicle: '1234LMN',
      lat: 36.7213,
      lon: -4.4214,
      speed: 36,
      timestamp: '2026-12-11T11:46:00+01:00',
    });
    vi.advanceTimersByTime(10_000);
    expect(FakeSocket.latest.sent).toHaveLength(4);
  });

  it('sends speed 0 when the phone does not give one', () => {
    start();
    found(fix(36.7213));
    vi.advanceTimersByTime(5_000);

    expect(JSON.parse(FakeSocket.latest.sent[1]).speed).toBe(0);
  });

  it('tells a blocked location apart from a lost signal', () => {
    const sender = start();
    failed({ code: 2, PERMISSION_DENIED: 1 });
    expect(sender.status()).toBe('locating');
    failed({ code: 1, PERMISSION_DENIED: 1 });
    expect(sender.status()).toBe('blocked');
  });

  it('says so when the connection drops', () => {
    const sender = start();
    found(fix(36.7213));
    FakeSocket.latest.onclose!({ code: 1006 });

    expect(sender.status()).toBe('reconnecting');
  });

  it('keeps the screen on, also after coming back from another app', () => {
    start();
    expect(wakeLock.request).toHaveBeenCalledWith('screen');
    document.dispatchEvent(new Event('visibilitychange'));
    expect(wakeLock.request).toHaveBeenCalledTimes(2);
  });

  it('stops everything when the driver leaves the page', async () => {
    start();
    await vi.advanceTimersByTimeAsync(0);
    const socket = FakeSocket.latest;
    found(fix(36.7213));
    TestBed.resetTestingModule();
    vi.advanceTimersByTime(60_000);

    expect(socket.closed).toBe(true);
    expect(socket.sent).toEqual([TOKEN]);
    expect(geolocation.clearWatch).toHaveBeenCalledWith(7);
    expect(lock.release).toHaveBeenCalled();
  });
});
