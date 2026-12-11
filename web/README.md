# Web application

Angular application for the management and public web. For now it holds the
clickable client preview (WEB-00, #4): send a parcel, track a parcel and the
driver view. The preview uses sample data in memory and does not call the API,
so nothing is saved and a page reload starts again from the sample data.

WEB-01 builds the management web on top of this project.

## Requirements

- Node.js `^22.22.3`, `^24.15.0` or `>=26.0.0` (required by Angular 22)
- npm

## Start

From this directory:

```text
npm ci
npm start
```

Open http://localhost:4200. The preview pages are `/send`, `/track` and
`/driver`. Sample tracking codes go from `AMS-100001` to `AMS-100004`.

## Test and build

```text
npm test -- --watch=false
npm run build
```

The tests run with Vitest through the Angular CLI. The build output goes to
`dist/amason-web/`.
