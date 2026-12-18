import { Component, computed, input } from '@angular/core';

/** The two sibling brands of amaSón. */
export type Brand = 'logistics' | 'store';

const LABELS: Record<Brand, string> = {
  logistics: 'Logistics',
  store: 'store',
};

/**
 * Brand symbol plus wordmark. The wordmark is live text (not the SVG logo) so
 * it stays sharp at any size and screen readers read the name once.
 */
@Component({
  selector: 'app-brand-logo',
  template: `
    <img [src]="symbol()" alt="" width="64" height="64" />
    <span class="name">ama<span class="s">S</span>ón</span>
    @if (showLabel() && !general()) {
      <span class="label">{{ label() }}</span>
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
      grid-row: span 2;
      width: 1.75em;
      height: 1.75em;
    }

    .name {
      font-weight: 800;
      letter-spacing: -0.02em;
    }

    .s {
      color: var(--accent);
    }

    .label {
      font-size: 0.5em;
      font-weight: 600;
    }
  `,
  host: { role: 'img', '[attr.aria-label]': 'accessibleName()' },
})
export class BrandLogo {
  readonly brand = input<Brand>('logistics');
  /** Shows "Logistics" or "store" under the name. */
  readonly showLabel = input(true);
  /** The brand of the whole platform, for pages shared by every account type: just "amaSón". */
  readonly general = input(false);
  /** On a brand-coloured background the symbol is drawn white. */
  readonly inverse = input(false);

  protected readonly label = computed(() => LABELS[this.brand()]);
  protected readonly accessibleName = computed(() =>
    this.general() ? 'amaSón' : `amaSón ${this.label()}`,
  );
  protected readonly symbol = computed(
    () => `/brand/${this.brand()}-symbol${this.inverse() ? '-inverse' : ''}.svg`,
  );
}
