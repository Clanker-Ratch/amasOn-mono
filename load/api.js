// Load test of the API against the targets of the specification
// ("Performance targets"): 95 % of the normal requests under 200 ms with
// 50 employees and 300 customers checking tracking. See load/README.md.
import http from 'k6/http';
import { check, sleep } from 'k6';

const BASE_URL = __ENV.BASE_URL || 'http://localhost:3000';
const EMAIL = __ENV.LOAD_EMAIL;
const PASSWORD = __ENV.LOAD_PASSWORD;
const TRACKING_CODE = __ENV.LOAD_TRACKING_CODE || 'AMS-UNKNOWN';

// A 404 for an unknown tracking code is the normal answer, not a failure.
const trackingOk = http.expectedStatuses(200, 404);
const loginRefused = http.expectedStatuses(401);

export const options = {
  scenarios: {
    // Customers checking a parcel: public, no login.
    customers: {
      executor: 'constant-vus',
      vus: Number(__ENV.LOAD_CUSTOMERS || 300),
      duration: __ENV.LOAD_DURATION || '1m',
      exec: 'customer',
    },
    // Employees working: login once, then the pages they use all day.
    // Only when LOAD_EMAIL and LOAD_PASSWORD are set (a test account).
    ...(EMAIL && PASSWORD
      ? {
          employees: {
            executor: 'constant-vus',
            vus: Number(__ENV.LOAD_EMPLOYEES || 50),
            duration: __ENV.LOAD_DURATION || '1m',
            exec: 'employee',
          },
        }
      : {}),
  },
  thresholds: {
    // The target of the specification, for every request.
    http_req_duration: ['p(95)<200'],
    // Less than 1 % of the requests may fail.
    http_req_failed: ['rate<0.01'],
    checks: ['rate>0.99'],
  },
};

export function customer() {
  const catalogue = http.get(`${BASE_URL}/api/v1/store/products`);
  check(catalogue, { 'catalogue answers 200': (r) => r.status === 200 });

  const points = http.get(`${BASE_URL}/api/v1/public/pickup-points`);
  check(points, { 'pickup points answer 200': (r) => r.status === 200 });

  const tracking = http.get(`${BASE_URL}/api/v1/public/tracking/${TRACKING_CODE}`, {
    responseCallback: trackingOk,
  });
  check(tracking, { 'tracking answers 200 or 404': (r) => r.status === 200 || r.status === 404 });
  sleep(1);
}

export function employee() {
  const login = http.post(
    `${BASE_URL}/api/v1/auth/login`,
    JSON.stringify({ email: EMAIL, password: PASSWORD, client: 'mobile' }),
    { headers: { 'Content-Type': 'application/json' } },
  );
  if (!check(login, { 'login answers 200': (r) => r.status === 200 })) {
    sleep(5);
    return;
  }
  const headers = { Authorization: `Bearer ${login.json('access_token')}` };
  for (const path of ['/api/v1/auth/me', '/api/v1/dashboard/today', '/api/v1/shipments']) {
    const response = http.get(`${BASE_URL}${path}`, { headers });
    check(response, { [`${path} answers 200`]: (r) => r.status === 200 });
    sleep(1);
  }
}

// Not used by a scenario: documents what a refused login looks like, for a
// quick check that the API answers fast when the credentials are wrong.
export function wrongPassword() {
  const response = http.post(
    `${BASE_URL}/api/v1/auth/login`,
    JSON.stringify({ email: 'nobody@example.com', password: 'wrong', client: 'mobile' }),
    { headers: { 'Content-Type': 'application/json' }, responseCallback: loginRefused },
  );
  check(response, { 'wrong password answers 401': (r) => r.status === 401 });
}
