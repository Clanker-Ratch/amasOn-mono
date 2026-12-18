# Load tests

[k6](https://k6.io) scripts that check the performance targets of the
[specification](../docs/specification.md) ([ADR 0010](../docs/adr/0010-browser-and-load-tests.md)).

`api.js` runs two groups of virtual users for one minute by default:

- **300 customers** browsing the catalogue and the pickup point map and checking tracking, no login.
- **50 employees** logging in and opening the dashboard and the shipments, only if
  `LOAD_EMAIL` and `LOAD_PASSWORD` are set.

It fails when 95 % of the requests are not under 200 ms or more than 1 % fail.

## Run it

Against a local API (see [development.md](../docs/development.md)), with Docker:

```text
docker run --rm -i --network host -e BASE_URL=http://localhost:3000 grafana/k6 run - < load/api.js
```

Or with k6 installed: `k6 run -e BASE_URL=http://localhost:3000 load/api.js`.

| Variable | Default | Meaning |
|---|---|---|
| `BASE_URL` | `http://localhost:3000` | API to test |
| `LOAD_EMAIL`, `LOAD_PASSWORD` | unset | Test employee; without them only the customers run |
| `LOAD_CUSTOMERS`, `LOAD_EMPLOYEES` | 300, 50 | Virtual users |
| `LOAD_DURATION` | `1m` | Length |
| `LOAD_TRACKING_CODE` | `AMS-UNKNOWN` | A real code measures the found case |

The variables start with `LOAD_` because k6 reads `K6_*` ones itself (`K6_DURATION` would replace the scenarios).

Use a disposable database or `dev`, never `prod`: the employee group logs in
many times, and the fifth wrong password locks an account.
