// Public tracking page (PUB-01): plain JavaScript with no build step, served
// as a static folder (see docs/specification.md). It only reads
// GET /api/v1/public/tracking/{code}, which answers without a login.
// Its texts come from es.json or en.json next to it (ADR 0009): the API only
// sends status codes, and this page translates them.

/** How often an open result is refreshed (specification: every 30 seconds). */
export const REFRESH_MS = 30_000;

export const LANGUAGES = ['es', 'en'];

/** Shared with the Angular store (web/src/app/language/language.ts) and web/Caddyfile. */
const LANGUAGE_COOKIE = 'lang';
const ONE_YEAR_SECONDS = 365 * 24 * 60 * 60;

/** Locale of the dates in each language, always in Madrid time. */
const DATE_LOCALES = { es: 'es-ES', en: 'en-GB' };

/**
 * The page's language: the `/es/` or `/en/` prefix of the path, then the
 * cookie the language links set, then Spanish.
 */
export function pageLanguage(pathname, cookie = '') {
  const prefix = /^\/(es|en)(?=\/|$)/.exec(pathname);
  if (prefix) return prefix[1];
  const stored = /(?:^|;\s*)lang=(es|en)(?:;|$)/.exec(cookie);
  return stored ? stored[1] : 'es';
}

/** The same address in another language, swapping or adding the prefix. */
export function languageUrl(language, location) {
  const path = location.pathname.replace(/^\/(es|en)(?=\/|$)/, '') || '/';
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

/** States after which the shipment no longer changes, so polling stops. */
const FINAL_STATUSES = new Set(['delivered', 'cancelled']);

// Same rule as the API: up to 20 letters, digits or dashes.
const CODE_PATTERN = /^[A-Z0-9-]{1,20}$/;

/** Returns the code as the API stores it, or null when it cannot be valid. */
export function normalizeCode(raw) {
  const code = String(raw ?? '')
    .trim()
    .toUpperCase();
  return CODE_PATTERN.test(code) ? code : null;
}

/**
 * Asks the API for a shipment. Resolves to one of
 * `{ kind: 'found', tracking }`, `{ kind: 'not_found' }` or `{ kind: 'error' }`.
 */
export async function fetchTracking(code, fetchImpl = fetch) {
  try {
    const response = await fetchImpl(`/api/v1/public/tracking/${encodeURIComponent(code)}`, {
      headers: { Accept: 'application/json' },
      cache: 'no-store',
    });
    if (response.status === 404) return { kind: 'not_found' };
    if (!response.ok) return { kind: 'error' };
    return { kind: 'found', tracking: await response.json() };
  } catch {
    return { kind: 'error' };
  }
}

/** Shows an API date (ISO 8601 with the Madrid offset) in Madrid time. */
export function formatDate(iso, language = 'en') {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return String(iso);
  return new Intl.DateTimeFormat(DATE_LOCALES[language] ?? DATE_LOCALES.es, {
    timeZone: 'Europe/Madrid',
    day: 'numeric',
    month: 'short',
    year: 'numeric',
    hour: '2-digit',
    minute: '2-digit',
  }).format(date);
}

/** The translated status, or its code when the texts do not know it yet. */
export function statusLabel(status, texts) {
  return texts.statuses?.[status] ?? status;
}

/** Puts the texts of the language into the static part of the page. */
export function translatePage(doc, language, texts) {
  doc.documentElement.lang = language;
  doc.title = texts.title;
  doc.querySelector('meta[name="description"]')?.setAttribute('content', texts.description);
  for (const node of doc.querySelectorAll('[data-text]')) {
    node.textContent = texts[node.dataset.text] ?? node.textContent;
  }
  for (const node of doc.querySelectorAll('[data-text-alt]')) {
    node.setAttribute('alt', texts[node.dataset.textAlt] ?? node.alt);
  }
  for (const node of doc.querySelectorAll('[data-text-aria-label]')) {
    const text = texts[node.dataset.textAriaLabel];
    if (text) node.setAttribute('aria-label', text);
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

function element(doc, tag, className, text) {
  const node = doc.createElement(tag);
  if (className) node.className = className;
  // textContent only: nothing from the API is ever parsed as HTML.
  if (text !== undefined) node.textContent = text;
  return node;
}

function message(doc, text, isError) {
  return element(doc, 'p', isError ? 'message error' : 'message', text);
}

/** Replaces the content of `container` with the view of a lookup result. */
export function render(container, result, code, texts, language = 'en') {
  const doc = container.ownerDocument;
  container.replaceChildren();

  if (result.kind === 'invalid') {
    container.append(message(doc, texts.invalid, true));
    return;
  }
  if (result.kind === 'not_found') {
    container.append(message(doc, fill(texts.notFound, { code }), true));
    return;
  }
  if (result.kind === 'error') {
    container.append(message(doc, texts.error, true));
    return;
  }

  const { tracking } = result;
  const card = element(doc, 'article', 'card');
  card.append(element(doc, 'h2', '', fill(texts.parcel, { code: tracking.tracking_code })));
  card.append(
    element(doc, 'span', `status ${tracking.status}`, statusLabel(tracking.status, texts)),
  );

  const facts = element(doc, 'dl', 'facts');
  const fact = (term, value) => {
    if (!value) return;
    facts.append(element(doc, 'dt', '', term), element(doc, 'dd', '', value));
  };
  if (!FINAL_STATUSES.has(tracking.status)) {
    fact(
      texts.estimatedDelivery,
      tracking.estimated_delivery && formatDate(tracking.estimated_delivery, language),
    );
  }
  fact(texts.approximateLocation, tracking.approximate_location);
  if (facts.childElementCount > 0) card.append(facts);

  const history = Array.isArray(tracking.history) ? tracking.history : [];
  if (history.length > 0) {
    const list = element(doc, 'ol', 'history');
    list.setAttribute('aria-label', texts.history);
    // The API sends the history oldest first; people read the latest first.
    for (const change of [...history].reverse()) {
      const item = element(doc, 'li');
      item.append(element(doc, 'strong', '', statusLabel(change.status, texts)));
      item.append(element(doc, 'span', 'when', formatDate(change.at, language)));
      if (change.location) item.append(element(doc, 'span', 'where', change.location));
      list.append(item);
    }
    card.append(list);
  }

  card.append(
    element(
      doc,
      'p',
      'updated',
      fill(texts.updated, { date: formatDate(new Date().toISOString(), language) }),
    ),
  );
  container.append(card);
}

/**
 * Wires the page: the search form, the `?code=` link and the refresh while
 * the shipment can still change, with the texts of `language`. Returns a
 * function that stops the refresh.
 */
export function start(
  texts,
  language,
  doc = document,
  win = window,
  fetchImpl = win.fetch.bind(win),
) {
  const form = doc.querySelector('[data-track-form]');
  const input = form.querySelector('input[name="code"]');
  const button = form.querySelector('button');
  const container = doc.querySelector('[data-track-result]');
  let timer;
  let lookup = 0;

  const stopRefresh = () => win.clearTimeout(timer);

  async function track(raw, { quiet = false } = {}) {
    stopRefresh();
    const id = ++lookup;
    const code = normalizeCode(raw);
    if (!code) {
      render(container, { kind: 'invalid' }, undefined, texts, language);
      return;
    }
    const url = new URL(win.location.href);
    url.searchParams.set('code', code);
    win.history.replaceState(null, '', url);

    if (!quiet) {
      button.disabled = true;
      container.replaceChildren(message(doc, texts.searching, false));
    }
    const result = await fetchTracking(code, fetchImpl);
    button.disabled = false;
    // A newer search started while this one was waiting: drop this answer.
    if (id !== lookup) return;
    // A refresh that fails keeps the last good result on screen.
    if (quiet && result.kind === 'error') {
      timer = win.setTimeout(() => track(code, { quiet: true }), REFRESH_MS);
      return;
    }
    render(container, result, code, texts, language);
    if (result.kind === 'found' && !FINAL_STATUSES.has(result.tracking.status)) {
      timer = win.setTimeout(() => track(code, { quiet: true }), REFRESH_MS);
    }
  }

  form.addEventListener('submit', (event) => {
    event.preventDefault();
    track(input.value);
  });

  const linked = new URL(win.location.href).searchParams.get('code');
  if (linked) {
    input.value = linked;
    track(linked);
  }
  return stopRefresh;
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

if (typeof document !== 'undefined' && document.querySelector('[data-track-app]')) {
  boot();
}
