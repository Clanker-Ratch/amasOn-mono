import { Directive, ElementRef, afterEveryRender, inject } from '@angular/core';

/**
 * A table that turns each row into a block on a phone (`.stacked` in
 * `styles.css`). The header is hidden there, so every cell carries the text of
 * its own column header in `data-label`, in the language of the page.
 */
@Directive({ selector: 'table[appStacked]', host: { class: 'stacked' } })
export class StackedTable {
  private readonly table = inject<ElementRef<HTMLTableElement>>(ElementRef).nativeElement;

  constructor() {
    afterEveryRender({ write: () => this.labelCells() });
  }

  private labelCells(): void {
    const labels = Array.from(this.table.tHead?.rows[0]?.cells ?? []).map((header) =>
      // A header only for screen readers, such as "Actions", needs no label.
      header.querySelector('.visually-hidden') ? '' : header.textContent.trim(),
    );
    const sections = [...Array.from(this.table.tBodies), this.table.tFoot];
    for (const row of sections.flatMap((section) => Array.from(section?.rows ?? []))) {
      let column = 0;
      for (const cell of Array.from(row.cells)) {
        const label = labels[column];
        if (cell.tagName === 'TD' && label && cell.dataset['label'] !== label) {
          cell.dataset['label'] = label;
        }
        column += cell.colSpan;
      }
    }
  }
}
