# amaSón web

One Angular application for the management web, the public pages and the driver PWA. How to build, run and test it is in [docs/development.md](../docs/development.md).

## Brand

The whole web uses the official amaSón logo: a gear with a growth arrow, the name in capitals and "Management department" under it. It uses the Outfit typeface for the name and headings.

### Colour tokens

All colours live once in [`src/styles.css`](src/styles.css), taken from the logo. Components only read these tokens, never raw colours:

| Token           | Value     | Use                              |
| --------------- | --------- | -------------------------------- |
| `--brand`       | `#213b89` | Top bar, buttons, links (blue)   |
| `--brand-dark`  | `#152c54` | Hover, emphasised text (navy)    |
| `--brand-light` | `#e8ecf7` | Selected item, badges            |
| `--background`  | `#f5f6fa` | Page background                  |
| `--accent`      | `#f49e10` | Active item, main highlight      |
| `--accent-text` | `#14181d` | Text on the accent (never white) |

Store pages add the `brand-store` class on their root element (see `StoreHome`) only for their link and form styles. Status colours (`--success`, `--danger`) are separate from the brand.

### Logo

- In a template, use `<app-brand-logo>` from `src/app/brand/`: `[inverse]="true"` on a coloured bar, `[showLabel]="true"` to add "Management department" under the name.
- For anything outside the app (documents, slides, labels), use the files in [`public/brand/`](public/brand/): `logistics-logo.svg` on light backgrounds, `logistics-logo-inverse.svg` on the brand colour, and `logistics-symbol*.svg` for the symbol alone. The symbol is traced from the official logo into flat blue, navy and orange shapes, and the wordmark is drawn as outlines, so they need no font.
- The favicon and the PWA icons (`public/icons/`) use the symbol. The PWA icons are maskable: the symbol sits inside the central safe zone on a full blue square.
