# Web application

Angular application for the management and public web.

- **Management web** (`/app`, WEB-01): login, header and a side menu that only
  shows the sections the employee has permission for. The sections are still
  placeholders; each issue replaces its own.
- **Mail** (`/app/mail`, WEB-02): inbox with unread messages highlighted,
  the full message (opening it marks it read) and a form to write to one or
  more colleagues. Until the mail API (#17) is merged it uses sample messages
  kept in the browser tab, shared by the sample employees that log in there.
- **External mail** (`/app/mail/new-external`, WEB-03): email to customers and
  suppliers outside the company. Only approved trusted contacts can be picked;
  typing an address that is not approved shows why (pending, rejected or
  unknown). Managers approve or reject the pending requests in
  `/app/mail/contacts`; in the development login that is
  `administration@amason.com`. Until the trusted contacts API (#26) and the
  external mail API (#27) exist, it uses sample contacts kept in the browser
  tab.
- **Documents** (`/app/documents`, WEB-04): the tree of folders the user can
  view and the documents of the open folder, with a download button. In folders
  the user can edit, files are uploaded by dragging them onto the page or
  choosing them. Until the documents API (#29) exists, it uses sample folders
  with per-department permissions (sales cannot see accounting's invoices), and
  uploaded files only last until the page is reloaded.
- **Live map** (`/app/tracking`, TRK-01): one marker per van on an
  OpenStreetMap map, moved as positions arrive from the API WebSocket
  `/ws/tracking`. Logistics and administration can open it.
- **Driver app** (`/driver`, APP-01): the progressive web app (PWA) drivers
  install from the phone's browser. It opens on today's route, still empty, with
  a log out button. Any logged-in employee can open it for now.
- **Client preview** (`/preview`, WEB-00): clickable sample pages to send a
  parcel, track a parcel and the driver view. They use sample data in memory,
  so nothing is saved.

## Requirements

- Node.js `^22.22.3`, `^24.15.0` or `>=26.0.0` (required by Angular 22)
- npm

## Start

From this directory:

```text
npm ci
npm start
```

Open http://localhost:4200. Until the login API exists (USR-01), the web uses
a development login: any department address, such as `sales@amason.com` or
`logistics@amason.com`, with any password. Each department sees different
sections. The preview pages are `/preview/send`, `/preview/track` and
`/preview/driver`; sample tracking codes go from `AMS-100001` to `AMS-100004`.

## Try the live map

The dev server forwards `/ws` to the API on `localhost:3000`
(`proxy.conf.json`). Until the login API exists (USR-01), the web sends the
development token `change-me`, so set `API_TRACKING_TOKEN=change-me` in the
API's `.env` (see [Run the API](../README.md#run-the-api)). From the repository
root, in two terminals:

```text
cargo run -p api
cargo run -p simulator -- --token change-me --speed 10
```

Then run `npm start` here, log in as `logistics@amason.com` and open
**Live map**.

## Try the driver app

The service worker that makes the web installable only runs in a production
build, never with `npm start`. Browsers only allow it over HTTPS or on
`localhost`. Build and serve the output locally:

```text
npm run build
npx http-server dist/amason-web/browser -p 8080 -c-1 --proxy http://localhost:8080?
```

Open http://localhost:8080/driver, log in as `delivery@amason.com` with any
password, and install the app from the browser menu. In the browser's
developer tools, **Application** shows the manifest and the service worker.
The `--proxy` option sends every page to `index.html`, as the server will.

The service worker caches the whole web, the management pages too. After a new
version is deployed, the next page load downloads it and the one after that
uses it.

## Add a section to the management web

Add one entry to `SECTIONS` in `src/app/management/sections.ts` with its path,
menu label, required permission and page component. The menu and the route
come from that entry, so removing it removes the section.

## Test and build

```text
npm test -- --watch=false
npm run build
```

The tests run with Vitest through the Angular CLI. The build output goes to
`dist/amason-web/`.
