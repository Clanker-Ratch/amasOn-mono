import { LiveSocket } from './live-socket';

/** Stand-in for the browser WebSocket, driven by the test. */
class FakeSocket {
  static instances: FakeSocket[] = [];
  readonly sent: string[] = [];
  onopen?: () => void;
  onclose?: (event: { code: number }) => void;

  constructor() {
    FakeSocket.instances.push(this);
  }

  send(data: string) {
    this.sent.push(data);
  }

  close() {}
}

// The reconnection is tested through TrackingService, which was its first user.
describe('LiveSocket', () => {
  beforeEach(() => {
    FakeSocket.instances = [];
    vi.stubGlobal('WebSocket', FakeSocket);
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
  });

  function open(renew = async () => true) {
    return new LiveSocket({ url: 'ws://test', token: () => 'dev', renew });
  }

  it('sends messages only while it is connected', () => {
    const live = open();
    const [socket] = FakeSocket.instances;
    live.send({ lost: true });
    socket.onopen!();
    live.send({ sent: true });
    socket.onclose!({ code: 1006 });
    live.send({ lost: true });

    expect(socket.sent).toEqual(['{"token":"dev"}', '{"sent":true}']);
  });

  it('renews the token every time it expires during the day', async () => {
    const renew = vi.fn(async () => true);
    const live = open(renew);

    for (let expired = 1; expired <= 3; expired++) {
      const socket = FakeSocket.instances[expired - 1];
      socket.onopen!();
      await vi.advanceTimersByTimeAsync(15 * 60_000);
      socket.onclose!({ code: 1008 });
      await vi.advanceTimersByTimeAsync(0);
      expect(renew).toHaveBeenCalledTimes(expired);
    }
    FakeSocket.instances[3].onopen!();

    expect(live.status()).toBe('connected');
  });
});
