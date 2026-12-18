# amaSón web

One Angular application for the management web, the public pages and the driver PWA. How to build, run and test it is in [docs/development.md](../docs/development.md).

## Brand

amaSón has two sibling brands. They share the Outfit typeface, the rounded square symbol, the yellow "S" in the name and the yellow accent; they differ in the symbol and the main colour.

| Brand            | Used in                                                       | Symbol                                         | Main colour        |
| ---------------- | ------------------------------------------------------------- | ---------------------------------------------- | ------------------ |
| amaSón Logistics | Management web (`/app`), login, driver PWA                    | The "S" drawn as a route, from a dot to a ring | Teal `--logistics` |
| amaSón store     | Public pages (the store, sending a parcel, the customer area) | A shopping bag whose handle is the same route  | Plum `--store`     |

### Colour tokens

All colours live once in [`src/styles.css`](src/styles.css). Components only read the generic tokens, never the raw brand colours:

| Token           | Logistics | Store     | Use                              |
| --------------- | --------- | --------- | -------------------------------- |
| `--brand`       | `#0d6e6e` | `#7b2d6b` | Top bar, buttons, links          |
| `--brand-dark`  | `#094f4f` | `#561d4b` | Hover, emphasised text           |
| `--brand-light` | `#e3f3f1` | `#f4e6f1` | Selected item, badges            |
| `--background`  | `#f5f7f6` | `#fcf8fb` | Page background                  |
| `--accent`      | `#ffb703` | `#ffb703` | Active item, main highlight      |
| `--accent-text` | `#14181d` | `#14181d` | Text on the accent (never white) |

The Logistics values are the default. A page switches to the store with the `brand-store` class on its root element (see `StoreHome`). Status colours (`--success`, `--danger`) are the same in both brands.

### Logo

- In a template, use `<app-brand-logo>` from `src/app/brand/`: `brand="store"` for the store, `[inverse]="true"` on a coloured bar, `[showLabel]="false"` to hide "Logistics" or "store".
- For anything outside the app (documents, slides, labels), use the files in [`public/brand/`](public/brand/): `*-logo.svg` on light backgrounds, `*-logo-inverse.svg` on the brand colour, and `*-symbol*.svg` for the symbol alone. The wordmark in these files is drawn as outlines, so they need no font.
- The favicon and the PWA icons (`public/icons/`) use the Logistics symbol. The PWA icons are maskable: the symbol sits inside the central safe zone on a full teal square.
