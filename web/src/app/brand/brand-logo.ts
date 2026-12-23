import { Component, input } from '@angular/core';

/**
 * The amaSón logo: the gear symbol plus the wordmark. The wordmark is live text
 * (not the SVG logo) so it stays sharp at any size and screen readers read the
 * name once.
 */
@Component({
  selector: 'app-brand-logo',
  template: `
    <img [src]="symbol()" alt="" width="64" height="64" />
    <span class="name">amaSón</span>
    @if (showLabel()) {
      <span class="label">Management department</span>
    }
  `,
  styles: `
    :host {
      display: inline-grid;
      grid-template-columns: auto auto;
      align-items: center;
      column-gap: 0.5em;
      font-family: Outfit, system-ui, sans-serif;
      line-height: 1;
    }

    img {
      width: 1.75em;
      height: 1.75em;
    }

    /* With the label the symbol sits beside both lines; alone it would push the name to the top. */
    :host(.with-label) img {
      grid-row: span 2;
    }

    /* The official logo writes the name in capitals; the text keeps the real spelling. */
    .name {
      font-weight: 800;
      letter-spacing: 0.01em;
      text-transform: uppercase;
    }

    .label {
      font-size: 0.32em;
      font-weight: 600;
      letter-spacing: 0.08em;
      text-transform: uppercase;
    }
  `,
  host: { role: 'img', 'aria-label': 'amaSón', '[class.with-label]': 'showLabel()' },
})
export class BrandLogo {
  /** Shows "Management department" under the name, as in the official logo. */
  readonly showLabel = input(false);
  /** On a brand-coloured background the symbol is drawn white. */
  readonly inverse = input(false);

  protected symbol() {
    return `/brand/logistics-symbol${this.inverse() ? '-inverse' : ''}.svg`;
  }
}
