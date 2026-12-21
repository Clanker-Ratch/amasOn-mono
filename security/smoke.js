// Security smoke test of a deployed environment (dev by default): HTTPS,
// browser security headers, authentication of the API and the sockets, and
// that hostile input gets a clean 4xx instead of a crash or a leak.
// Read-only and light: a few dozen requests, no login with a real account,
// so it can run after every deploy. See docs/testing.md.
import http from 'k6/http';
import encoding from 'k6/encoding';
import { check, group } from 'k6';
import { WebSocket } from 'k6/websockets';

const BASE_URL = (__ENV.BASE_URL || 'https://dev.amas0n.me').replace(/\/$/, '');
const HOST = BASE_URL.replace(/^https:\/\//, '');

export const options = {
  vus: 1,
  iterations: 1,
  // Every check is a requirement: one failure fails the run.
  thresholds: { checks: ['rate==1'] },
};

// Routes that must refuse a request without a valid access token. One per
// area, plus the administrator-only ones.
const PROTECTED = [
  '/api/v1/auth/me',
  '/api/v1/users',
  '/api/v1/roles',
  '/api/v1/audit-log',
  '/api/v1/dashboard/today',
  '/api/v1/shipments',
  '/api/v1/messages',
  '/api/v1/folders',
  '/api/v1/seller-payouts/pending',
  '/api/v1/simulator/routes',
];

// Tokens an attacker could try: garbage, an unsigned JWT ("alg": "none") and
// a JWT signed with a key the API does not have.
const FORGED_TOKENS = {
  garbage: 'not-a-token',
  'alg none': `${b64url({ alg: 'none', typ: 'JWT' })}.${b64url({ sub: '1', exp: 4102444800 })}.`,
  'wrong key': `${b64url({ alg: 'HS256', typ: 'JWT' })}.${b64url({ sub: '1', exp: 4102444800 })}.c2lnbmF0dXJl`,
};

// Text that must never reach a client: stack traces, SQL and driver errors.
const LEAK = /panicked|stack backtrace|sqlx|SQLSTATE|syntax error|mysql|mariadb|DATABASE_URL/i;

const noRedirect = { redirects: 0 };

function b64url(value) {
  return encoding.b64encode(JSON.stringify(value), 'rawurl');
}

function clean(response) {
  return response.status < 500 && !LEAK.test(response.body || '');
}

export default function () {
  group('transport', () => {
    const plain = http.get(`http://${HOST}/`, noRedirect);
    check(plain, {
      'http redirects to https': (r) =>
        [301, 302, 307, 308].includes(r.status) &&
        (r.headers.Location || '').startsWith('https://'),
    });
  });

  group('browser headers', () => {
    const page = http.get(`${BASE_URL}/es/`, noRedirect);
    const csp = page.headers['Content-Security-Policy'] || '';
    const scriptSrc = (csp.match(/script-src([^;]*)/) || ['', ''])[1];
    const hsts = page.headers['Strict-Transport-Security'] || '';
    check(page, {
      'web page answers 200': (r) => r.status === 200,
      'HSTS for at least 180 days': () =>
        Number((hsts.match(/max-age=(\d+)/) || [0, 0])[1]) >= 15552000,
      nosniff: (r) => r.headers['X-Content-Type-Options'] === 'nosniff',
      'cannot be framed': (r) =>
        r.headers['X-Frame-Options'] === 'DENY' || /frame-ancestors 'none'/.test(csp),
      'CSP blocks inline and remote scripts': () =>
        csp.includes("default-src 'self'") &&
        !/'unsafe-inline'|'unsafe-eval'|\*|https?:/.test(scriptSrc),
      'CSP blocks plugins and base hijacking': () =>
        csp.includes("object-src 'none'") && /base-uri '(self|none)'/.test(csp),
      'referrer policy set': (r) => Boolean(r.headers['Referrer-Policy']),
      'server version hidden': (r) => !/\d/.test(r.headers.Server || ''),
    });
  });

  group('api authentication', () => {
    for (const path of PROTECTED) {
      const anonymous = http.get(`${BASE_URL}${path}`);
      check(anonymous, { [`${path} refuses no token`]: (r) => r.status === 401 && clean(r) });
    }
    for (const [name, token] of Object.entries(FORGED_TOKENS)) {
      const forged = http.get(`${BASE_URL}/api/v1/auth/me`, {
        headers: { Authorization: `Bearer ${token}` },
      });
      check(forged, { [`refuses a forged token (${name})`]: (r) => r.status === 401 && clean(r) });
    }
    // An unknown email: never a real account, so the run cannot lock one.
    const login = http.post(
      `${BASE_URL}/api/v1/auth/login`,
      JSON.stringify({
        email: 'nobody@example.invalid',
        password: 'not-the-password',
        client: 'mobile',
      }),
      { headers: { 'Content-Type': 'application/json' } },
    );
    check(login, {
      'unknown user gets 401 without a token': (r) =>
        r.status === 401 && clean(r) && !/token/i.test(r.body),
    });
    // The browser sends the refresh cookie with an empty body.
    const refresh = http.post(`${BASE_URL}/api/v1/auth/refresh`, null, {
      headers: { Cookie: 'amason_refresh=forged' },
    });
    check(refresh, { 'forged refresh cookie refused': (r) => r.status === 401 && clean(r) });
  });

  group('hostile input', () => {
    const injected = http.get(
      `${BASE_URL}/api/v1/public/tracking/${encodeURIComponent("' OR '1'='1")}`,
    );
    check(injected, { 'SQL in tracking code gets 404': (r) => r.status === 404 && clean(r) });

    const search = http.get(
      `${BASE_URL}/api/v1/store/products?q=${encodeURIComponent("' OR 1=1 --")}`,
    );
    check(search, { 'SQL in store search is harmless': (r) => clean(r) });

    const broken = http.post(`${BASE_URL}/api/v1/auth/login`, '{"email":', {
      headers: { 'Content-Type': 'application/json' },
    });
    check(broken, { 'malformed JSON gets 4xx': (r) => r.status >= 400 && clean(r) });

    // 2 MB: over any JSON body the API accepts.
    const huge = http.post(`${BASE_URL}/api/v1/auth/login`, 'a'.repeat(2 * 1024 * 1024), {
      headers: { 'Content-Type': 'application/json' },
    });
    check(huge, { 'oversized body gets 4xx': (r) => r.status >= 400 && clean(r) });

    const trace = http.request('TRACE', `${BASE_URL}/api/v1/store/products`);
    check(trace, { 'TRACE is not echoed': (r) => r.status !== 200 || !/TRACE/.test(r.body) });
  });

  group('cross-origin and files', () => {
    const cors = http.get(`${BASE_URL}/api/v1/store/products`, {
      headers: { Origin: 'https://evil.example' },
    });
    const allowed = cors.headers['Access-Control-Allow-Origin'];
    check(cors, { 'no CORS for other origins': () => !allowed });

    for (const path of ['/.env', '/.git/config', '/es/.env', '/api/.env', '/Caddyfile']) {
      const response = http.get(`${BASE_URL}${path}`);
      check(response, {
        [`${path} is not served`]: (r) =>
          clean(r) && !/\[core\]|PASSWORD=|SECRET|reverse_proxy/.test(r.body || ''),
      });
    }
  });

  group('sockets', () => {
    for (const path of ['/ws/tracking', '/ws/positions', '/ws/driver']) {
      socketRefuses(path);
    }
  });
}

// Opens the socket, sends a forged token and expects the API to close it
// with the policy code (1008) without sending any data.
function socketRefuses(path) {
  const socket = new WebSocket(`wss://${HOST}${path}`);
  let data = false;
  let closedWith = null;
  socket.onopen = () => socket.send(JSON.stringify({ token: FORGED_TOKENS['wrong key'] }));
  socket.onmessage = () => {
    data = true;
  };
  socket.onclose = (event) => {
    closedWith = event.code;
    check(null, {
      [`${path} closes on a forged token`]: () => closedWith === 1008 && !data,
    });
  };
  socket.onerror = () => {};
  // Fail instead of hanging if the server never closes.
  setTimeout(() => {
    if (closedWith === null) {
      check(null, { [`${path} closes on a forged token`]: () => false });
      socket.close();
    }
  }, 10000);
}
