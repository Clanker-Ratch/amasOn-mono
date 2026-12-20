// Public tracking page (PUB-01): plain JavaScript with no build step, served
// as a static folder (see docs/specification.md). It only reads
// GET /api/v1/public/tracking/{code}, which answers without a login.
// Its texts come from es.json or en.json next to it (ADR 0009): the API only
// sends status codes, and this page translates them.
//
// Security rule: API data is only ever written with textContent (never
// innerHTML), so nothing coming from the API can inject HTML into the page.

export const CONFIG = {
  API_URL: '/api/v1/public/tracking/', // the code is appended, URL-encoded
  REFRESH_MS: 30000, // auto-refresh interval (30 s, as the specification says)
  TIMEOUT_MS: 10000, // give up on a request after 10 s
  TIME_ZONE: 'Europe/Madrid',
  CODE_MAX_LENGTH: 100, // sanity limit; the API decides if a code exists
  MAX_BYTES: 1000000, // responses bigger than this (~1 MB) are rejected
  MAX_HISTORY: 5000, // most recent history entries kept (the page says if there are more)
  PAGE_SIZE: 50, // history rows drawn at a time ("Show more" adds more)
};

export const LANGUAGES = ['es', 'en'];

/** Shared with the Angular store (web/src/app/language/language.ts) and web/Caddyfile. */
const LANGUAGE_COOKIE = 'lang';
const ONE_YEAR_SECONDS = 365 * 24 * 60 * 60;

/** Locale of the dates in each language, always in Madrid time. */
const DATE_LOCALES = { es: 'es-ES', en: 'en-GB' };

/** Statuses of the progress track, in order. The others hide the track. */
const FLOW = ['registered', 'paid', 'in_warehouse', 'assigned', 'out_for_delivery', 'delivered'];
/** States after which the shipment no longer changes, so refreshing stops. */
const FINAL = ['delivered', 'cancelled'];

// Own-property check, so 'constructor', '__proto__'... are not taken as statuses.
const isKnown = (texts, status) =>
  typeof status === 'string' && Object.prototype.hasOwnProperty.call(texts.statuses, status);

/**
 * The page's language: the `/es/`, `/en/` or `/it/` prefix of the path, then
 * the cookie the language links set, then Spanish. The rest of the web is
 * also in Italian, but this page is not translated yet, so Italian shows the
 * Spanish texts.
 */
export function pageLanguage(pathname, cookie = '') {
  const prefix = /^\/(es|en|it)(?=\/|$)/.exec(pathname);
  const stored = /(?:^|;\s*)lang=(es|en|it)(?:;|$)/.exec(cookie);
  const language = prefix?.[1] ?? stored?.[1] ?? 'es';
  return language === 'it' ? 'es' : language;
}

/** The same address in another language, swapping or adding the prefix. */
export function languageUrl(language, location) {
  const path = location.pathname.replace(/^\/(es|en|it)(?=\/|$)/, '') || '/';
  return `/${language}${path}${location.search}${location.hash}`;
}

/** Fetches the texts of a language, resolving to null when they cannot be read. */
export async function loadTexts(language, fetchImpl = fetch) {
  try {
    const response = await fetchImpl(`${language}.json`, {
      headers: { Accept: 'application/json' },
    });
    return response.ok ? await response.json() : null;
  } catch {
    return null;
  }
}

/** Replaces each `{name}` in a text with its value. */
function fill(text, values) {
  return text.replace(/\{(\w+)\}/g, (match, name) => values[name] ?? match);
}

/** Puts the texts of the language into the static part of the page. */
export function translatePage(doc, language, texts) {
  doc.documentElement.lang = language;
  doc.title = texts.title;
  doc.querySelector('meta[name="description"]')?.setAttribute('content', texts.description);
  for (const node of doc.querySelectorAll('[data-text]')) {
    node.textContent = texts[node.dataset.text] ?? node.textContent;
  }
  for (const attribute of ['alt', 'placeholder', 'aria-label']) {
    const key = `data-text-${attribute}`;
    for (const node of doc.querySelectorAll(`[${key}]`)) {
      const text = texts[node.getAttribute(key)];
      if (text) node.setAttribute(attribute, text);
    }
  }
}

/**
 * Points the language links at this same address in each language and marks
 * the current one. A click stores the choice so that `/` opens it next time.
 */
export function wireLanguageLinks(doc, win, language) {
  for (const link of doc.querySelectorAll('[data-language]')) {
    const target = link.dataset.language;
    link.href = languageUrl(target, win.location);
    if (target === language) link.setAttribute('aria-current', 'true');
    else link.removeAttribute('aria-current');
    link.addEventListener('click', () => {
      const secure = win.location.protocol === 'https:' ? '; Secure' : '';
      doc.cookie = `${LANGUAGE_COOKIE}=${target}; path=/; max-age=${ONE_YEAR_SECONDS}; SameSite=Lax${secure}`;
    });
  }
}

/** Madrid's UTC offset in minutes at that instant (60 or 120), or null if the browser cannot tell. */
function madridOffset(ms) {
  try {
    // en-GB on purpose: it gives offsets as "GMT+01:00", which is parsed below.
    const part = new Intl.DateTimeFormat('en-GB', {
      timeZone: CONFIG.TIME_ZONE,
      timeZoneName: 'longOffset',
    })
      .formatToParts(new Date(ms))
      .find((x) => x.type === 'timeZoneName');
    const m = part && /^GMT(?:([+-])(\d{1,2})(?::(\d{2}))?)?$/.exec(part.value);
    return m ? (m[1] === '-' ? -1 : 1) * ((Number(m[2]) || 0) * 60 + (Number(m[3]) || 0)) : null;
  } catch {
    return null;
  }
}

// Strict ISO 8601 parser. Returns UTC milliseconds, or null if the value is not a real date
// WITH Madrid's offset (+01:00 winter, +02:00 summer; "Z" or any other offset is rejected).
// A date without an offset is rejected on purpose: guessing would show wrong hours.
const ISO_RE =
  /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})(?::(\d{2})(?:\.\d+)?)?(?:(Z)|([+-])(\d{2}):?(\d{2}))$/;
export function parseDate(value) {
  const m = typeof value === 'string' ? ISO_RE.exec(value.trim()) : null;
  if (!m) return null;
  const [y, mo, d, h, mi, sec] = [m[1], m[2], m[3], m[4], m[5], m[6] || '0'].map(Number);
  const utc = Date.UTC(y, mo - 1, d, h, mi, sec);
  const c = new Date(utc);
  if (
    c.getUTCFullYear() !== y ||
    c.getUTCMonth() !== mo - 1 ||
    c.getUTCDate() !== d ||
    h > 23 ||
    mi > 59 ||
    sec > 59
  ) {
    return null; // e.g. 30 Feb, 25:00
  }
  let off = 0;
  if (!m[7]) {
    const oh = Number(m[9]);
    const om = Number(m[10]);
    if (oh > 14 || om > 59) return null;
    off = (m[8] === '-' ? -1 : 1) * (oh * 60 + om);
  }
  const ms = utc - off * 60000;
  const expected = madridOffset(ms);
  return expected === null || expected === off ? ms : null; // the offset must be Madrid's
}

/** Shows an API date in Madrid time, or null when it is not a valid Madrid date. */
export function formatDate(value, language = 'es') {
  const ms = parseDate(value);
  if (ms === null) return null;
  return new Intl.DateTimeFormat(DATE_LOCALES[language] ?? DATE_LOCALES.es, {
    timeZone: CONFIG.TIME_ZONE,
    weekday: 'short',
    day: 'numeric',
    month: 'short',
    hour: '2-digit',
    minute: '2-digit',
  }).format(new Date(ms));
}

/**
 * Returns the code as the API expects it (uppercase, no spaces), or null when
 * it cannot be valid: empty, huge, with control characters or only dots (which
 * would change the URL path). The API decides whether the code exists.
 */
export function normalizeCode(raw) {
  const code = String(raw ?? '')
    .normalize('NFC')
    .replace(/\s+/g, '')
    .toUpperCase();
  const valid =
    code.length > 0 &&
    code.length <= CONFIG.CODE_MAX_LENGTH &&
    !/[\u0000-\u001f\u007f]/.test(code) &&
    !/^\.+$/.test(code);
  return valid ? code : null;
}

const text = (value, fallback) =>
  typeof value === 'string' && value.trim() ? value.trim().slice(0, 120) : fallback;

/** Reads the JSON body but never more than CONFIG.MAX_BYTES. Resolves to null if it is not JSON. */
async function readJson(res) {
  const declared = Number(res.headers.get('Content-Length'));
  if (declared > CONFIG.MAX_BYTES) throw new Error('response too large');
  let raw;
  if (res.body && res.body.getReader) {
    const reader = res.body.getReader();
    const chunks = [];
    let size = 0;
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      size += value.length;
      if (size > CONFIG.MAX_BYTES) {
        reader.cancel();
        throw new Error('response too large');
      }
      chunks.push(value);
    }
    raw = await new Blob(chunks).text();
  } else {
    raw = await res.text();
    if (raw.length > CONFIG.MAX_BYTES) throw new Error('response too large');
  }
  try {
    return JSON.parse(raw);
  } catch {
    return null;
  }
}

/** Valid = an object for the code we asked for, with a text status. Rejects {}, other codes, arrays... */
function isValid(data, code) {
  return (
    !!data &&
    typeof data === 'object' &&
    !Array.isArray(data) &&
    typeof data.status === 'string' &&
    typeof data.tracking_code === 'string' &&
    data.tracking_code.trim().toUpperCase() === code
  );
}

/**
 * Wires the page: the search form, the `?code=` link and the refresh while the
 * shipment can still change, with the texts of `language`. Returns a function
 * that stops the refresh.
 */
export function start(
  texts,
  language,
  doc = document,
  win = window,
  fetchImpl = win.fetch.bind(win),
) {
  const $ = (id) => doc.getElementById(id);
  const el = {
    form: $('form'),
    input: $('code'),
    go: $('go'),
    notice: $('notice'),
    result: $('result'),
    code: $('r-code'),
    status: $('r-status'),
    desc: $('r-desc'),
    track: $('track'),
    eta: $('r-eta'),
    loc: $('r-loc'),
    history: $('history'),
    updated: $('updated'),
  };

  let currentCode = null; // code being followed
  let timer = null; // auto-refresh timer
  let requestId = 0; // ignores answers from outdated requests
  let controller = null; // cancels the previous request
  let historyRows = []; // history entries, newest first (null = the API sent a non-list)
  let historyShown = CONFIG.PAGE_SIZE; // how many rows are drawn
  let historyOmitted = 0; // older entries beyond CONFIG.MAX_HISTORY (not shown)

  const moreBtn = doc.createElement('button');
  moreBtn.type = 'button';
  moreBtn.className = 'more';
  moreBtn.hidden = true;
  el.history.insertAdjacentElement('afterend', moreBtn);
  moreBtn.addEventListener('click', () => {
    historyShown += CONFIG.PAGE_SIZE;
    drawHistory();
  });

  // Writes only when the text changed, so screen readers do not re-announce identical content.
  const setText = (node, value) => {
    if (node.textContent !== value) node.textContent = value;
  };

  function showNotice(message, isError) {
    setText(el.notice, message);
    el.notice.className = 'notice' + (isError ? ' error' : '');
    el.notice.hidden = false;
  }
  const hideNotice = () => {
    el.notice.hidden = true;
  };

  /** Safe against any shape of data: unknown fields are ignored, bad ones replaced by defaults. */
  function render(data) {
    const key = isKnown(texts, data.status) ? data.status : null;
    const info = key ? texts.statuses[key] : texts.unknownStatus;

    el.result.className = key ? 'is-' + key : '';
    el.code.textContent = fill(texts.trackingCode, { code: currentCode });
    setText(el.status, info.label);
    setText(el.desc, info.text);
    el.eta.textContent = formatDate(data.estimated_delivery, language) || texts.unavailable;
    el.loc.textContent = text(data.approximate_location, texts.unavailable);

    // Progress track (only for the normal flow; cancelled, incident and unknown hide it).
    el.track.replaceChildren();
    const steps = key === 'at_pickup_point' ? FLOW.slice(0, 5).concat(key) : FLOW;
    const index = steps.indexOf(key);
    el.track.hidden = index < 0;
    if (index >= 0) {
      steps.forEach((step, i) => {
        const li = doc.createElement('li');
        const span = doc.createElement('span');
        span.textContent = texts.statuses[step].label;
        li.appendChild(span);
        if (i <= index) li.classList.add('done');
        if (i === index) {
          li.classList.add('now');
          li.setAttribute('aria-current', 'step');
        }
        el.track.appendChild(li);
      });
    }

    // History: newest first. Entries with an invalid date go last, keeping their original order.
    historyRows = Array.isArray(data.history)
      ? data.history
          .filter((h) => h && typeof h === 'object')
          .map((h) => ({ t: parseDate(h.at), h }))
          .sort((a, b) => {
            const x = a.t ?? -Infinity;
            const y = b.t ?? -Infinity;
            return x === y ? 0 : y > x ? 1 : -1;
          })
      : null;
    historyOmitted = 0;
    if (historyRows && historyRows.length > CONFIG.MAX_HISTORY) {
      historyOmitted = historyRows.length - CONFIG.MAX_HISTORY; // keep only the most recent
      historyRows = historyRows.slice(0, CONFIG.MAX_HISTORY);
    }
    drawHistory();

    const time = new Date().toLocaleTimeString(DATE_LOCALES[language], {
      timeZone: CONFIG.TIME_ZONE,
    });
    el.updated.textContent = fill(
      FINAL.includes(data.status) ? texts.updatedFinal : texts.updatedLive,
      { time },
    );
    el.result.hidden = false;
  }

  /** Draws the first historyShown rows; "Show more" reveals the rest in chunks (small DOM). */
  function drawHistory() {
    el.history.replaceChildren();
    if (historyRows === null || !historyRows.length) {
      const li = doc.createElement('li');
      li.textContent = historyRows === null ? texts.historyUnavailable : texts.historyEmpty;
      el.history.appendChild(li);
      moreBtn.hidden = true;
      return;
    }
    const frag = doc.createDocumentFragment();
    historyRows.slice(0, historyShown).forEach(({ h }) => {
      const li = doc.createElement('li');
      const strong = doc.createElement('strong');
      const span = doc.createElement('span');
      strong.textContent = isKnown(texts, h.status)
        ? texts.statuses[h.status].label
        : texts.unknownUpdate;
      span.textContent = [formatDate(h.at, language), text(h.location, '')]
        .filter(Boolean)
        .join(' – ');
      li.append(strong, span);
      frag.appendChild(li);
    });
    const left = historyRows.length - historyShown;
    if (left <= 0 && historyOmitted > 0) {
      const note = doc.createElement('li');
      note.textContent = fill(texts.historyLast, {
        shown: historyRows.length,
        total: historyRows.length + historyOmitted,
      });
      frag.appendChild(note);
    }
    el.history.appendChild(frag);
    moreBtn.hidden = left <= 0;
    if (left > 0) moreBtn.textContent = fill(texts.showMore, { count: left });
  }

  async function load(code, silent) {
    const id = ++requestId;
    if (controller) controller.abort();
    const ctrl = (controller = new AbortController()); // own copy: the timer cancels only ITS request
    const timeout = win.setTimeout(() => ctrl.abort(), CONFIG.TIMEOUT_MS);
    if (!silent) el.go.disabled = true;

    try {
      const res = await fetchImpl(CONFIG.API_URL + encodeURIComponent(code), {
        headers: { Accept: 'application/json' },
        cache: 'no-store', // the 30 s refresh must never get a cached answer
        signal: ctrl.signal,
      });
      const body = res.status === 404 || !res.ok ? null : await readJson(res); // size-limited
      if (id !== requestId) return; // a newer request replaced this one

      if (res.status === 404) {
        stop();
        el.result.hidden = true;
        showNotice(texts.notFound, true);
      } else if (res.ok && isValid(body, code)) {
        hideNotice();
        render(body);
        if (FINAL.includes(body.status)) stop(); // delivered or cancelled: it will not change
      } else {
        throw new Error('bad response');
      }
    } catch (err) {
      if (id !== requestId) return;
      if (!silent) el.result.hidden = true; // on a silent refresh the old data stays visible
      showNotice(err && err.name === 'AbortError' ? texts.timeout : texts.error, true);
    } finally {
      win.clearTimeout(timeout);
      if (id === requestId) el.go.disabled = false;
    }
  }

  function stop() {
    win.clearInterval(timer);
    timer = null;
  }

  function follow(code) {
    stop();
    if (code !== currentCode) historyShown = CONFIG.PAGE_SIZE;
    currentCode = code;
    load(code, false);
    timer = win.setInterval(() => load(code, true), CONFIG.REFRESH_MS); // also in background tabs
  }

  function submit(raw) {
    const code = normalizeCode(raw);
    el.input.value = code ?? String(raw).trim();
    if (!code) {
      stop();
      requestId++;
      if (controller) controller.abort();
      el.go.disabled = false;
      el.result.hidden = true;
      showNotice(texts.invalid, true);
      return;
    }
    try {
      win.history.replaceState(null, '', '?code=' + encodeURIComponent(code));
    } catch {
      /* file:// and the like */
    }
    follow(code);
  }

  el.form.addEventListener('submit', (event) => {
    event.preventDefault();
    submit(el.input.value);
  });
  doc.addEventListener('visibilitychange', () => {
    if (!doc.hidden && currentCode && timer) load(currentCode, true); // catch up on return
  });

  // Open with ?code=XXXX to share a direct link.
  const linked = new URL(win.location.href).searchParams.get('code');
  if (linked) submit(linked);
  return stop;
}

/**
 * Loads the texts of the page's language and starts the page. When they
 * cannot be read, the English texts are tried, so the search still works.
 */
export async function boot(doc = document, win = window, fetchImpl = win.fetch.bind(win)) {
  let language = pageLanguage(win.location.pathname, doc.cookie);
  let texts = await loadTexts(language, fetchImpl);
  if (!texts && language !== 'en') {
    language = 'en';
    texts = await loadTexts(language, fetchImpl);
  }
  wireLanguageLinks(doc, win, language);
  if (!texts) return () => undefined;
  translatePage(doc, language, texts);
  return start(texts, language, doc, win, fetchImpl);
}

if (typeof document !== 'undefined' && document.getElementById('form')) {
  boot();
}
