import { TestBed } from '@angular/core/testing';
import {
  TRACKING_CONFIG,
  TrackingService,
  VehiclePosition,
  RouteDeviation,
  parseDeviation,
  parsePosition,
} from './tracking.service';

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

const POSITION: VehiclePosition = {
  vehicle: 'van-1',
  lat: 36.7213,
  lon: -4.4214,
  speed: 32.5,
  timestamp: '2026-12-11T11:46:00+01:00',
};

const DEVIATION: RouteDeviation = {
  vehicle: 'van-1',
  route_id: 7,
  distance_m: 2350,
  threshold_m: 2000,
  timestamp: '2026-12-11T11:48:00+01:00',
};

function deviationEvent(deviation: object): string {
  return JSON.stringify({ type: 'deviation', ...deviation });
}

function event(position: object): string {
  return JSON.stringify({ type: 'position', ...position });
}

describe('TrackingService', () => {
  let renew: ReturnType<typeof vi.fn<() => Promise<boolean>>>;

  beforeEach(() => {
    renew = vi.fn(async () => false);
    FakeSocket.instances = [];
    vi.stubGlobal('WebSocket', FakeSocket);
    vi.useFakeTimers();
    TestBed.configureTestingModule({
      providers: [
        TrackingService,
        {
          provide: TRACKING_CONFIG,
          useValue: { url: 'ws://test/ws/tracking', token: () => 'dev', renew: () => renew() },
        },
      ],
    });
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  function connect() {
    const service = TestBed.inject(TrackingService);
    const socket = FakeSocket.latest();
    socket.onopen!();
    return { service, socket };
  }

  it('authenticates with the token as the first message', () => {
    const { service, socket } = connect();
    expect(socket.url).toBe('ws://test/ws/tracking');
    expect(socket.sent).toEqual([JSON.stringify({ token: 'dev' })]);
    expect(service.status()).toBe('connected');
  });

  it('keeps the latest position of each vehicle', () => {
    const { service, socket } = connect();
    socket.onmessage!({ data: event(POSITION) });
    socket.onmessage!({ data: event({ ...POSITION, vehicle: 'van-2' }) });
    socket.onmessage!({ data: event({ ...POSITION, lat: 36.73 }) });

    expect(service.positions().size).toBe(2);
    expect(service.positions().get('van-1')!.lat).toBe(36.73);
  });

  it('keeps the deviation alarms newest first without taking them for positions', () => {
    const { service, socket } = connect();
    socket.onmessage!({ data: deviationEvent(DEVIATION) });
    socket.onmessage!({ data: deviationEvent({ ...DEVIATION, vehicle: 'van-2' }) });

    expect(service.positions().size).toBe(0);
    expect(service.deviations().map((d) => d.vehicle)).toEqual(['van-2', 'van-1']);
  });

  it('keeps at most 50 deviation alarms', () => {
    const { service, socket } = connect();
    for (let i = 0; i < 60; i++) {
      socket.onmessage!({ data: deviationEvent({ ...DEVIATION, distance_m: 2000 + i }) });
    }

    expect(service.deviations()).toHaveLength(50);
    expect(service.deviations()[0].distance_m).toBe(2059);
  });

  it('reconnects with a growing delay after the connection drops', () => {
    const { service, socket } = connect();
    socket.onclose!({ code: 1006 });
    expect(service.status()).toBe('reconnecting');

    vi.advanceTimersByTime(1_000);
    expect(FakeSocket.instances).toHaveLength(2);
    FakeSocket.latest().onclose!({ code: 1006 });

    vi.advanceTimersByTime(1_999);
    expect(FakeSocket.instances).toHaveLength(2);
    vi.advanceTimersByTime(1);
    expect(FakeSocket.instances).toHaveLength(3);
  });

  it('stops retrying when the token is rejected and the session is over', async () => {
    const { service, socket } = connect();
    socket.onclose!({ code: 1008 });
    await vi.advanceTimersByTimeAsync(60_000);

    expect(renew).toHaveBeenCalledTimes(1);
    expect(service.status()).toBe('unauthorized');
    expect(FakeSocket.instances).toHaveLength(1);
  });

  it('renews an expired token once and reconnects', async () => {
    renew.mockResolvedValue(true);
    const { service, socket } = connect();
    socket.onclose!({ code: 1008 });
    await vi.advanceTimersByTimeAsync(0);

    expect(FakeSocket.instances).toHaveLength(2);
    FakeSocket.latest().onopen!();
    FakeSocket.latest().onclose!({ code: 1008 });
    await vi.advanceTimersByTimeAsync(60_000);

    // Rejected again with a fresh token: the user lacks the permission.
    expect(renew).toHaveBeenCalledTimes(1);
    expect(service.status()).toBe('unauthorized');
    expect(FakeSocket.instances).toHaveLength(2);
  });

  it('closes the socket and stops retrying when destroyed', () => {
    const { socket } = connect();
    TestBed.resetTestingModule();
    socket.onclose!({ code: 1006 });

    vi.advanceTimersByTime(60_000);
    expect(socket.closed).toBe(true);
    expect(FakeSocket.instances).toHaveLength(1);
  });
});

describe('parsePosition', () => {
  it('reads a position event', () => {
    expect(parsePosition(event(POSITION))).toEqual(POSITION);
  });

  it.each([
    ['not JSON', 'nope'],
    ['another event type', JSON.stringify({ ...POSITION, type: 'deviation_alarm' })],
    ['an empty vehicle', event({ ...POSITION, vehicle: '' })],
    ['a latitude out of range', event({ ...POSITION, lat: 123 })],
    ['a longitude as text', event({ ...POSITION, lon: '-4.42' })],
    ['a negative speed', event({ ...POSITION, speed: -1 })],
    ['an invalid timestamp', event({ ...POSITION, timestamp: 'yesterday' })],
    ['a binary message', new ArrayBuffer(4)],
  ])('ignores %s', (_case, data) => {
    expect(parsePosition(data)).toBeNull();
  });
});

describe('parseDeviation', () => {
  it('reads a deviation alarm', () => {
    expect(parseDeviation(deviationEvent(DEVIATION))).toEqual(DEVIATION);
  });

  it.each([
    ['not JSON', 'nope'],
    ['a position', event(POSITION)],
    ['an empty vehicle', deviationEvent({ ...DEVIATION, vehicle: '' })],
    ['a route id that is not a whole number', deviationEvent({ ...DEVIATION, route_id: 1.5 })],
    ['a negative distance', deviationEvent({ ...DEVIATION, distance_m: -1 })],
    ['a missing threshold', deviationEvent({ ...DEVIATION, threshold_m: undefined })],
    ['a bad timestamp', deviationEvent({ ...DEVIATION, timestamp: 'yesterday' })],
  ])('ignores %s', (_, data) => {
    expect(parseDeviation(data)).toBeNull();
  });
});
