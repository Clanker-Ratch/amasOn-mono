// Public tracking page (PUB-01): plain JavaScript with no build step, served
// as a static folder (see docs/specification.md). It only reads
// GET /api/v1/public/tracking/{code}, which answers without a login.

/** How often an open result is refreshed (specification: every 30 seconds). */
export const REFRESH_MS = 30_000;

export const STATUS_LABELS = {
  registered: 'Registered',
  paid: 'Paid',
  in_warehouse: 'In the warehouse',
  assigned: 'Assigned to a van',
  out_for_delivery: 'Out for delivery',
  delivered: 'Delivered',
  at_pickup_point: 'At a pickup point',
  cancelled: 'Cancelled',
  incident: 'Incident',
};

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

const dateFormat = new Intl.DateTimeFormat('en-GB', {
  timeZone: 'Europe/Madrid',
  day: 'numeric',
  month: 'short',
  year: 'numeric',
  hour: '2-digit',
  minute: '2-digit',
});

/** Shows an API date (ISO 8601 with the Madrid offset) in Madrid time. */
export function formatDate(iso) {
  const date = new Date(iso);
  return Number.isNaN(date.getTime()) ? String(iso) : dateFormat.format(date);
}

export function statusLabel(status) {
  return STATUS_LABELS[status] ?? status;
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
export function render(container, result, code) {
  const doc = container.ownerDocument;
  container.replaceChildren();

  if (result.kind === 'invalid') {
    container.append(
      message(
        doc,
        'Enter a valid tracking code: letters, digits and dashes, such as AMS-000123.',
        true,
      ),
    );
    return;
  }
  if (result.kind === 'not_found') {
    container.append(
      message(
        doc,
        `We could not find a parcel with the code ${code}. Check the code on your receipt and try again.`,
        true,
      ),
    );
    return;
  }
  if (result.kind === 'error') {
    container.append(
      message(doc, 'Tracking is not available right now. Please try again in a few minutes.', true),
    );
    return;
  }

  const { tracking } = result;
  const card = element(doc, 'article', 'card');
  card.append(element(doc, 'h2', '', `Parcel ${tracking.tracking_code}`));
  card.append(element(doc, 'span', `status ${tracking.status}`, statusLabel(tracking.status)));

  const facts = element(doc, 'dl', 'facts');
  const fact = (term, value) => {
    if (!value) return;
    facts.append(element(doc, 'dt', '', term), element(doc, 'dd', '', value));
  };
  if (!FINAL_STATUSES.has(tracking.status)) {
    fact(
      'Estimated delivery',
      tracking.estimated_delivery && formatDate(tracking.estimated_delivery),
    );
  }
  fact('Approximate location', tracking.approximate_location);
  if (facts.childElementCount > 0) card.append(facts);

  const history = Array.isArray(tracking.history) ? tracking.history : [];
  if (history.length > 0) {
    const list = element(doc, 'ol', 'history');
    list.setAttribute('aria-label', 'Shipment history, newest first');
    // The API sends the history oldest first; people read the latest first.
    for (const change of [...history].reverse()) {
      const item = element(doc, 'li');
      item.append(element(doc, 'strong', '', statusLabel(change.status)));
      item.append(element(doc, 'span', 'when', formatDate(change.at)));
      if (change.location) item.append(element(doc, 'span', 'where', change.location));
      list.append(item);
    }
    card.append(list);
  }

  card.append(element(doc, 'p', 'updated', `Updated ${formatDate(new Date().toISOString())}`));
  container.append(card);
}

/**
 * Wires the page: the search form, the `?code=` link and the refresh while
 * the shipment can still change. Returns a function that stops the refresh.
 */
export function start(doc = document, win = window, fetchImpl = win.fetch.bind(win)) {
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
      render(container, { kind: 'invalid' });
      return;
    }
    const url = new URL(win.location.href);
    url.searchParams.set('code', code);
    win.history.replaceState(null, '', url);

    if (!quiet) {
      button.disabled = true;
      container.replaceChildren(message(doc, 'Searching…', false));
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
    render(container, result, code);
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

if (typeof document !== 'undefined' && document.querySelector('[data-track-app]')) {
  start();
}
