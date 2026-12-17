// Tests for the plain JavaScript of the public tracking page (PUB-01), which
// lives in public/track/ because it has no build step.
import en from '../../../public/track/en.json';
import es from '../../../public/track/es.json';
import {
  REFRESH_MS,
  boot,
  fetchTracking,
  formatDate,
  languageUrl,
  normalizeCode,
  pageLanguage,
  render,
  start,
  translatePage,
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

function page(search = '', path = '/en/track/'): { doc: Document; win: PageWindow } {
  const doc = document.implementation.createHTMLDocument('track');
  doc.head.innerHTML = '<meta name="description" content="" />';
  doc.body.innerHTML = `
    <nav aria-label="Language" data-text-aria-label="languages">
      <a data-language="es">Español</a><a data-language="en">English</a>
    </nav>
    <main data-track-app>
      <h1 data-text="heading">Track your parcel</h1>
      <form data-track-form><input name="code" /><button type="submit" data-text="button">Track</button></form>
      <section data-track-result></section>
    </main>`;
  const url = new URL(`https://example.test${path}${search}`);
  const location = {
    href: url.href,
    pathname: url.pathname,
    search: url.search,
    hash: url.hash,
    protocol: url.protocol,
  };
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
    expect(formatDate('2026-12-17T07:30:00Z', 'es')).toMatch(
      /^17 dic 2026, 8:30$|^17 dic 2026, 08:30$/,
    );
  });

  it('takes the language from the path, then the cookie, then Spanish', () => {
    expect(pageLanguage('/en/track/', 'lang=es')).toBe('en');
    expect(pageLanguage('/es/track/', 'lang=en')).toBe('es');
    expect(pageLanguage('/track/', 'theme=dark; lang=en')).toBe('en');
    expect(pageLanguage('/track/', '')).toBe('es');
    expect(pageLanguage('/track/', 'lang=fr')).toBe('es');
  });

  it('links to the same address in the other language', () => {
    const at = { pathname: '/es/track/', search: '?code=AMS-1', hash: '' };
    expect(languageUrl('en', at)).toBe('/en/track/?code=AMS-1');
    expect(languageUrl('es', { ...at, pathname: '/track/' })).toBe('/es/track/?code=AMS-1');
  });

  it('has the same texts and statuses in Spanish and English', () => {
    expect(Object.keys(es).sort()).toEqual(Object.keys(en).sort());
    expect(Object.keys(es.statuses).sort()).toEqual(Object.keys(en.statuses).sort());
  });

  it('translates the static page', () => {
    const { doc } = page();
    translatePage(doc, 'es', es);
    expect(doc.documentElement.lang).toBe('es');
    expect(doc.title).toBe(es.title);
    expect(doc.querySelector('h1')?.textContent).toBe('Sigue tu paquete');
    expect(doc.querySelector('nav')?.getAttribute('aria-label')).toBe('Idioma');
  });

  it('loads the texts of the path language and shows results in it', async () => {
    const { doc, win } = page('?code=AMS-100001', '/es/track/');
    const fetchImpl = vi.fn(async (url: RequestInfo | URL) =>
      String(url) === 'es.json' ? response(200, es) : response(200, TRACKING),
    );
    await boot(doc, win, fetchImpl);
    await flush();
    expect(doc.querySelector('h1')?.textContent).toBe('Sigue tu paquete');
    expect(doc.querySelector('.status')?.textContent).toBe('En reparto');
    const english = doc.querySelector<HTMLAnchorElement>('[data-language="en"]');
    expect(english?.getAttribute('href')).toBe('/en/track/?code=AMS-100001');
    expect(doc.querySelector('[data-language="es"]')?.getAttribute('aria-current')).toBe('true');
  });

  it('falls back to English when the texts of the language cannot be read', async () => {
    const { doc, win } = page('', '/es/track/');
    const fetchImpl = vi.fn(async (url: RequestInfo | URL) =>
      String(url) === 'en.json' ? response(200, en) : response(404),
    );
    await boot(doc, win, fetchImpl);
    expect(doc.documentElement.lang).toBe('en');
    expect(doc.title).toBe(en.title);
  });

  it('shows the status, the facts and the history newest first', () => {
    const container = document.createElement('section');
    render(container, { kind: 'found', tracking: TRACKING }, 'AMS-100001', en);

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
    render(container, { kind: 'found', tracking }, 'AMS-100001', en);
    expect(container.querySelector('img')).toBeNull();
  });

  it('shows a clear message for an unknown or invalid code', () => {
    const container = document.createElement('section');
    render(container, { kind: 'not_found' }, 'AMS-999999', en);
    expect(container.textContent).toContain('could not find a parcel with the code AMS-999999');
    render(container, { kind: 'invalid' }, undefined, en);
    expect(container.textContent).toContain('Enter a valid tracking code');
  });

  it('searches from the form and keeps the code in the address', async () => {
    const { doc, win } = page();
    const fetchImpl = vi.fn(async () => response(200, { ...TRACKING, status: 'delivered' }));
    start(en, 'en', doc, win, fetchImpl);

    doc.querySelector<HTMLInputElement>('input')!.value = 'ams-100001';
    doc.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true }));
    await flush();

    expect(fetchImpl).toHaveBeenCalledTimes(1);
    expect(win.location.href).toBe('https://example.test/en/track/?code=AMS-100001');
    expect(doc.querySelector('.status')?.textContent).toBe('Delivered');
  });

  it('does not call the API for an invalid code', async () => {
    const { doc, win } = page();
    const fetchImpl = vi.fn();
    start(en, 'en', doc, win, fetchImpl);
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
    start(en, 'en', doc, win, fetchImpl);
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
