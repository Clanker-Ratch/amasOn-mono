import { TestBed } from '@angular/core/testing';
import { DRIVER_ALERTS_CONFIG, DriverAlerts, PLAY_ALARM } from './driver-alerts.service';

/** Stand-in for the browser WebSocket, driven by the test. */
class FakeSocket {
  static latest: FakeSocket;
  static count = 0;
  readonly sent: string[] = [];
  onopen?: () => void;
  onmessage?: (event: { data: unknown }) => void;
  onclose?: (event: { code: number }) => void;
  closed = false;

  constructor(readonly url: string) {
    FakeSocket.latest = this;
    FakeSocket.count++;
  }

  send(data: string) {
    this.sent.push(data);
  }

  close() {
    this.closed = true;
  }

  receive(message: object | string) {
    this.onmessage!({ data: typeof message === 'string' ? message : JSON.stringify(message) });
  }
}

describe('DriverAlerts', () => {
  const alarm = vi.fn();

  beforeEach(() => {
    vi.clearAllMocks();
    FakeSocket.count = 0;
    vi.stubGlobal('WebSocket', FakeSocket);
    TestBed.configureTestingModule({
      providers: [
        DriverAlerts,
        { provide: PLAY_ALARM, useValue: alarm },
        {
          provide: DRIVER_ALERTS_CONFIG,
          useValue: { url: 'ws://test/ws/driver', token: () => 'dev', renew: async () => false },
        },
      ],
    });
  });

  afterEach(() => {
    TestBed.resetTestingModule();
    vi.unstubAllGlobals();
  });

  function start() {
    const alerts = TestBed.inject(DriverAlerts);
    alerts.start();
    FakeSocket.latest.onopen!();
    return alerts;
  }

  it('opens one socket with the token first', () => {
    const alerts = start();
    alerts.start();
    expect(FakeSocket.count).toBe(1);
    expect(FakeSocket.latest.url).toBe('ws://test/ws/driver');
    expect(FakeSocket.latest.sent).toEqual(['{"token":"dev"}']);
  });

  it('keeps a cancellation until the driver reads it, sounds the alarm and blocks its QR', () => {
    const alerts = start();

    FakeSocket.latest.receive({ type: 'shipment_cancelled', shipment_id: 42, qr_code: 'AMS-2' });

    expect(alerts.cancelled()).toEqual([{ shipment_id: 42, qr_code: 'AMS-2' }]);
    expect(alerts.blocked().has('AMS-2')).toBe(true);
    expect(alarm).toHaveBeenCalledOnce();

    alerts.acknowledge();
    expect(alerts.cancelled()).toEqual([]);
    // Read or not, that parcel is still never delivered.
    expect(alerts.blocked().has('AMS-2')).toBe(true);
  });

  it('ignores messages that are not a cancellation', () => {
    const alerts = start();

    FakeSocket.latest.receive('not json');
    FakeSocket.latest.receive({ type: 'something_else', shipment_id: 1 });
    FakeSocket.latest.receive({ type: 'shipment_cancelled', shipment_id: 'x' });

    expect(alerts.cancelled()).toEqual([]);
    expect(alarm).not.toHaveBeenCalled();
  });

  it('closes the socket when the driver leaves the page', () => {
    start();
    TestBed.resetTestingModule();
    expect(FakeSocket.latest.closed).toBe(true);
  });
});
