// Tests for the plain JavaScript of the public tracking page (PUB-01), which
// lives in public/track/ because it has no build step.
import en from '../../../public/track/en.json';
import es from '../../../public/track/es.json';
import {
  CONFIG,
  boot,
  formatDate,
  languageUrl,
  normalizeCode,
  pageLanguage,
  parseDate,
  start,
  translatePage,
} from '../../../public/track/app.js';

const TRACKING = {
  tracking_code: 'AM26000010',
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
    <h1 data-text="heading">Where is my order?</h1>
    <form id="form"><input id="code" name="code" data-text-placeholder="placeholder" />
      <button type="submit" id="go" data-text="button">Track</button></form>
    <div id="notice" hidden></div>
    <section id="result" hidden>
      <p id="r-code"></p><h2 id="r-status"></h2><p id="r-desc"></p>
      <ol id="track"></ol><dd id="r-eta"></dd><dd id="r-loc"></dd>
      <ul id="history"></ul><p id="updated"></p>
    </section>`;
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
    history: { replaceState: (_: unknown, __: string, query: string) => (location.search = query) },
    setTimeout: (fn: () => void, ms: number) => setTimeout(fn, ms),
    clearTimeout: (id: number) => clearTimeout(id),
    setInterval: (fn: () => void, ms: number) => setInterval(fn, ms),
    clearInterval: (id: number) => clearInterval(id),
  } as unknown as PageWindow;
  return { doc, win };
}

const flush = () => new Promise((resolve) => setTimeout(resolve));
const text = (doc: Document, selector: string) => doc.querySelector(selector)?.textContent;
const search = (doc: Document, code: string) => {
  doc.querySelector<HTMLInputElement>('#code')!.value = code;
  doc.querySelector('form')!.dispatchEvent(new Event('submit', { cancelable: true }));
};

describe('public tracking page', () => {
  afterEach(() => vi.useRealTimers());

  it('normalizes codes and rejects the ones that cannot be valid', () => {
    expect(normalizeCode('  am26 000010 ')).toBe('AM26000010');
    expect(normalizeCode('')).toBeNull();
    expect(normalizeCode('   ')).toBeNull();
    expect(normalizeCode('..')).toBeNull();
    expect(normalizeCode('AB\u0007C')).toBeNull();
    expect(normalizeCode('A'.repeat(CONFIG.CODE_MAX_LENGTH + 1))).toBeNull();
  });

  it('shows dates in Madrid time and rejects the ones with another offset', () => {
    expect(formatDate('2026-12-17T08:30:00+01:00', 'en')).toBe('Thu 17 Dec, 08:30');
    // Summer time: the offset must be +02:00.
    expect(formatDate('2026-07-17T08:30:00+02:00', 'en')).toBe('Fri 17 Jul, 08:30');
    expect(parseDate('2026-07-17T08:30:00+01:00')).toBeNull();
    expect(parseDate('2026-12-17T07:30:00Z')).toBeNull();
    expect(parseDate('2026-12-17T08:30:00')).toBeNull();
    expect(parseDate('2026-02-30T08:30:00+01:00')).toBeNull();
    expect(formatDate('nonsense')).toBeNull();
  });

  it('takes the language from the path, then the cookie, then Spanish', () => {
    expect(pageLanguage('/en/track/', 'lang=es')).toBe('en');
    expect(pageLanguage('/es/track/', 'lang=en')).toBe('es');
    expect(pageLanguage('/track/', 'theme=dark; lang=en')).toBe('en');
    expect(pageLanguage('/track/', '')).toBe('es');
    expect(pageLanguage('/track/', 'lang=fr')).toBe('es');
    // The page has no Italian texts yet: the Italian build shows the Spanish ones.
    expect(pageLanguage('/it/track/', 'lang=en')).toBe('es');
    expect(pageLanguage('/track/', 'lang=it')).toBe('es');
  });

  it('links to the same address in the other language', () => {
    const at = { pathname: '/es/track/', search: '?code=AM26000010', hash: '' };
    expect(languageUrl('en', at)).toBe('/en/track/?code=AM26000010');
    expect(languageUrl('es', { ...at, pathname: '/track/' })).toBe('/es/track/?code=AM26000010');
    expect(languageUrl('en', { ...at, pathname: '/it/track/' })).toBe('/en/track/?code=AM26000010');
  });

  it('has the same texts and statuses in Spanish and English', () => {
    expect(Object.keys(es).sort()).toEqual(Object.keys(en).sort());
    expect(Object.keys(es.statuses).sort()).toEqual(Object.keys(en.statuses).sort());
    for (const key of Object.keys(es.statuses) as (keyof typeof es.statuses)[]) {
      expect(Object.keys(es.statuses[key]).sort()).toEqual(Object.keys(en.statuses[key]).sort());
    }
  });

  it('translates the static page', () => {
    const { doc } = page();
    translatePage(doc, 'es', es);
    expect(doc.documentElement.lang).toBe('es');
    expect(doc.title).toBe(es.title);
    expect(text(doc, 'h1')).toBe(es.heading);
    expect(doc.querySelector('nav')?.getAttribute('aria-label')).toBe('Idioma');
    expect(doc.querySelector('#code')?.getAttribute('placeholder')).toBe(es.placeholder);
  });

  it('loads the texts of the path language and shows the shipment in it', async () => {
    const { doc, win } = page('?code=am26000010', '/es/track/');
    const fetchImpl = vi.fn(async (url: RequestInfo | URL) =>
      String(url) === 'es.json' ? response(200, es) : response(200, TRACKING),
    );
    await boot(doc, win, fetchImpl);
    await flush();
    expect(text(doc, 'h1')).toBe(es.heading);
    expect(text(doc, '#r-status')).toBe('En reparto');
    expect(text(doc, '#r-code')).toBe('Código de seguimiento AM26000010');
    const english = doc.querySelector<HTMLAnchorElement>('[data-language="en"]');
    expect(english?.getAttribute('href')).toBe('/en/track/?code=am26000010');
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

  it('shows the progress, the facts and the history newest first', async () => {
    const { doc, win } = page();
    const fetchImpl = vi.fn(async () => response(200, TRACKING));
    start(en, 'en', doc, win, fetchImpl);
    search(doc, 'am26000010');
    await flush();

    expect(text(doc, '#r-status')).toBe('Out for delivery');
    expect(text(doc, '#r-eta')).toBe('Fri 18 Dec, 14:00');
    expect(text(doc, '#r-loc')).toBe('Sevilla');
    expect(doc.querySelectorAll('#track li.done')).toHaveLength(5);
    expect(doc.querySelector('#track li.now')?.getAttribute('aria-current')).toBe('step');
    const rows = [...doc.querySelectorAll('#history li strong')].map((n) => n.textContent);
    expect(rows).toEqual(['Out for delivery', 'Order registered']);
    expect(doc.querySelector('#result')?.hasAttribute('hidden')).toBe(false);
  });

  it('never parses API text as HTML', async () => {
    const { doc, win } = page();
    const tracking = { ...TRACKING, approximate_location: '<img src=x onerror=alert(1)>' };
    start(
      en,
      'en',
      doc,
      win,
      vi.fn(async () => response(200, tracking)),
    );
    search(doc, 'AM26000010');
    await flush();
    expect(doc.querySelector('img')).toBeNull();
    expect(text(doc, '#r-loc')).toContain('<img');
  });

  it('shows a clear message for an invalid code without calling the API', async () => {
    const { doc, win } = page();
    const fetchImpl = vi.fn();
    start(es, 'es', doc, win, fetchImpl);
    search(doc, '..');
    await flush();
    expect(fetchImpl).not.toHaveBeenCalled();
    expect(text(doc, '#notice')).toBe(es.invalid);
    expect(doc.querySelector('#notice')?.className).toContain('error');
  });

  it('shows "not found" on a 404 and an error on any other failure', async () => {
    const { doc, win } = page();
    const fetchImpl = vi
      .fn()
      .mockResolvedValueOnce(response(404, { code: 'not_found', message: 'Shipment not found' }))
      .mockResolvedValueOnce(response(500))
      .mockRejectedValueOnce(new TypeError('offline'))
      .mockResolvedValueOnce(response(200, { ...TRACKING, tracking_code: 'OTHER' }));
    start(en, 'en', doc, win, fetchImpl);

    search(doc, 'AM26000099');
    await flush();
    expect(text(doc, '#notice')).toBe(en.notFound);
    expect(fetchImpl.mock.calls[0][0]).toBe('/api/v1/public/tracking/AM26000099');

    for (const code of ['AM26000098', 'AM26000097', 'AM26000096']) {
      search(doc, code);
      await flush();
      expect(text(doc, '#notice')).toBe(en.error);
      expect(doc.querySelector('#result')?.hasAttribute('hidden')).toBe(true);
    }
  });

  it('opens a shared link and refreshes every 30 seconds until delivery', async () => {
    vi.useFakeTimers();
    const { doc, win } = page('?code=AM26000010');
    const fetchImpl = vi
      .fn()
      .mockResolvedValueOnce(response(200, TRACKING))
      .mockResolvedValueOnce(response(503))
      .mockResolvedValueOnce(response(200, { ...TRACKING, status: 'delivered' }));
    start(en, 'en', doc, win, fetchImpl);
    await vi.advanceTimersByTimeAsync(0);
    expect(text(doc, '#r-status')).toBe('Out for delivery');
    expect(text(doc, '#updated')).toContain('refreshes itself every 30 seconds');

    // A failed refresh keeps the last result on screen.
    await vi.advanceTimersByTimeAsync(CONFIG.REFRESH_MS);
    expect(fetchImpl).toHaveBeenCalledTimes(2);
    expect(text(doc, '#r-status')).toBe('Out for delivery');

    await vi.advanceTimersByTimeAsync(CONFIG.REFRESH_MS);
    expect(text(doc, '#r-status')).toBe('Delivered');
    expect(text(doc, '#updated')).toContain('will not change any more');

    // Delivered is final: no more requests.
    await vi.advanceTimersByTimeAsync(CONFIG.REFRESH_MS * 3);
    expect(fetchImpl).toHaveBeenCalledTimes(3);
  });

  it('stops refreshing a cancelled shipment too', async () => {
    vi.useFakeTimers();
    const { doc, win } = page('?code=AM26000010');
    const fetchImpl = vi.fn(async () => response(200, { ...TRACKING, status: 'cancelled' }));
    start(en, 'en', doc, win, fetchImpl);
    await vi.advanceTimersByTimeAsync(CONFIG.REFRESH_MS * 3);
    expect(fetchImpl).toHaveBeenCalledTimes(1);
    expect(doc.querySelector('#track')?.hasAttribute('hidden')).toBe(true);
  });
});
