// Tests for the plain JavaScript of the public tracking page (PUB-01), which
// lives in public/track/ because it has no build step.
import {
  REFRESH_MS,
  fetchTracking,
  formatDate,
  normalizeCode,
  render,
  start,
} from '../../../public/track/track.js';

const TRACKING = {
  tracking_code: 'AMS-100001',
  status: 'out_for_delivery',
  estimated_delivery: '2026-12-18T14:00:00+01:00',
  approximate_location: 'Sevilla',
  history: [
    { status: 'registered', at: '2026-12-16T09:00:00+01:00', location: null },
    { status: 'out_for_delivery', at: '2026-12-17T08:30:00+01:00', location: 'Sevilla' },
  ],
};

function response(status: number, body?: unknown): Response {
  return new Response(body === undefined ? null : JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });
}

type PageWindow = Window & typeof globalThis;

function page(search = ''): { doc: Document; win: PageWindow } {
  const doc = document.implementation.createHTMLDocument('track');
  doc.body.innerHTML = `
    <main data-track-app>
      <form data-track-form><input name="code" /><button type="submit">Track</button></form>
      <section data-track-result></section>
    </main>`;
  const location = { href: `https://example.test/track/${search}` };
  const win = {
    location,
    history: { replaceState: (_: unknown, __: string, url: URL) => (location.href = url.href) },
    setTimeout: (fn: () => void, ms: number) => setTimeout(fn, ms),
    clearTimeout: (id: number) => clearTimeout(id),
  } as unknown as PageWindow;
  return { doc, win };
}

const flush = () => new Promise((resolve) => setTimeout(resolve));

describe('public tracking page', () => {
  afterEach(() => vi.useRealTimers());

  it('normalizes codes like the API and rejects anything else', () => {
    expect(normalizeCode('  ams-100001 ')).toBe('AMS-100001');
    expect(normalizeCode('')).toBeNull();
    expect(normalizeCode('AMS 100001')).toBeNull();
    expect(normalizeCode('<script>')).toBeNull();
    expect(normalizeCode('A'.repeat(21))).toBeNull();
  });

  it('maps the API answers to found, not found and error', async () => {
    const calls: string[] = [];
    const found = await fetchTracking('AMS-100001', async (url: RequestInfo | URL) => {
      calls.push(String(url));
      return response(200, TRACKING);
    });
    expect(calls).toEqual(['/api/v1/public/tracking/AMS-100001']);
    expect(found).toEqual({ kind: 'found', tracking: TRACKING });

    const notFound = { code: 'not_found', message: 'Shipment not found' };
    expect(await fetchTracking('AMS-0', async () => response(404, notFound))).toEqual({
      kind: 'not_found',
    });
    expect(await fetchTracking('AMS-0', async () => response(500))).toEqual({ kind: 'error' });
    expect(
      await fetchTracking('AMS-0', async () => {
        throw new TypeError('offline');
      }),
    ).toEqual({ kind: 'error' });
  });

  it('shows dates in Madrid time', () => {
    expect(formatDate('2026-12-17T07:30:00Z')).toBe('17 Dec 2026, 08:30');
  });

  it('shows the status, the facts and the history newest first', () => {
    const container = document.createElement('section');
    render(container, { kind: 'found', tracking: TRACKING }, 'AMS-100001');

    expect(container.querySelector('h2')?.textContent).toBe('Parcel AMS-100001');
    expect(container.querySelector('.status')?.textContent).toBe('Out for delivery');
    expect(container.querySelector('.facts')?.textContent).toContain('18 Dec 2026, 14:00');
    expect(container.querySelector('.facts')?.textContent).toContain('Sevilla');
    const steps = [...container.querySelectorAll('.history li strong')].map((n) => n.textContent);
    expect(steps).toEqual(['Out for delivery', 'Registered']);
  });

  it('never parses API text as HTML', () => {
    const container = document.createElement('section');
    const tracking = { ...TRACKING, approximate_location: '<img src=x onerror=alert(1)>' };
    render(container, { kind: 'found', tracking }, 'AMS-100001');
    expect(container.querySelector('img')).toBeNull();
  });

  it('shows a clear message for an unknown or invalid code', () => {
    const container = document.createElement('section');
    render(container, { kind: 'not_found' }, 'AMS-999999');
    expect(container.textContent).toContain('could not find a parcel with the code AMS-999999');
    render(container, { kind: 'invalid' });
    expect(container.textContent).toContain('Enter a valid tracking code');
  });

  it('searches from the form and keeps the code in the address', async () => {
    const { doc, win } = page();
    const fetchImpl = vi.fn(async () => response(200, { ...TRACKING, status: 'delivered' }));
    start(doc, win, fetchImpl);

    doc.querySelector<HTMLInputElement>('input')!.value = 'ams-100001';
    doc.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true }));
    await flush();

    expect(fetchImpl).toHaveBeenCalledTimes(1);
    expect(win.location.href).toBe('https://example.test/track/?code=AMS-100001');
    expect(doc.querySelector('.status')?.textContent).toBe('Delivered');
  });

  it('does not call the API for an invalid code', async () => {
    const { doc, win } = page();
    const fetchImpl = vi.fn();
    start(doc, win, fetchImpl);
    doc.querySelector<HTMLInputElement>('input')!.value = 'not a code!';
    doc.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true }));
    await flush();
    expect(fetchImpl).not.toHaveBeenCalled();
    expect(doc.querySelector('.message.error')).not.toBeNull();
  });

  it('opens a shared link and refreshes every 30 seconds until delivery', async () => {
    vi.useFakeTimers();
    const { doc, win } = page('?code=AMS-100001');
    const fetchImpl = vi
      .fn()
      .mockResolvedValueOnce(response(200, TRACKING))
      .mockResolvedValueOnce(response(503))
      .mockResolvedValueOnce(response(200, { ...TRACKING, status: 'delivered' }));
    start(doc, win, fetchImpl);
    await vi.advanceTimersByTimeAsync(0);
    expect(doc.querySelector('.status')?.textContent).toBe('Out for delivery');

    // A failed refresh keeps the last result on screen.
    await vi.advanceTimersByTimeAsync(REFRESH_MS);
    expect(fetchImpl).toHaveBeenCalledTimes(2);
    expect(doc.querySelector('.status')?.textContent).toBe('Out for delivery');

    await vi.advanceTimersByTimeAsync(REFRESH_MS);
    expect(doc.querySelector('.status')?.textContent).toBe('Delivered');

    // Delivered is final: no more requests.
    await vi.advanceTimersByTimeAsync(REFRESH_MS * 3);
    expect(fetchImpl).toHaveBeenCalledTimes(3);
  });
});
