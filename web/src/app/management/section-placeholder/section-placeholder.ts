import { Component, input } from '@angular/core';

/** Stand-in page for a section whose issue is not done yet. */
@Component({
  selector: 'app-section-placeholder',
  template: `
    <h1>{{ label() }}</h1>
    <p i18n class="hint">This section is not built yet.</p>
  `,
})
export class SectionPlaceholder {
  /** From the route data. */
  readonly label = input('');
}
