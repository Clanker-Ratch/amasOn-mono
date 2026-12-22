import { Component, signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { StackedTable } from './stacked-table';

@Component({
  imports: [StackedTable],
  template: `
    <table appStacked>
      <thead>
        <tr>
          <th>Name</th>
          <th>City</th>
          <th>Total</th>
          <th><span class="visually-hidden">Actions</span></th>
        </tr>
      </thead>
      <tbody>
        @for (name of names(); track name) {
          <tr>
            <th>{{ name }}</th>
            <td>Madrid</td>
            <td>1</td>
            <td><button type="button">Edit</button></td>
          </tr>
        }
      </tbody>
      <tfoot>
        <tr>
          <td colspan="2">Sum</td>
          <td>1</td>
        </tr>
      </tfoot>
    </table>
  `,
})
class Host {
  readonly names = signal(['Ana']);
}

describe('StackedTable', () => {
  const setup = async () => {
    const fixture = TestBed.createComponent(Host);
    await fixture.whenStable();
    const table = (fixture.nativeElement as HTMLElement).querySelector('table')!;
    const labels = (row: HTMLTableRowElement) =>
      Array.from(row.cells).map((cell) => cell.dataset['label']);
    return { fixture, table, labels };
  };

  it('labels each cell with its column, but not headers or actions', async () => {
    const { table, labels } = await setup();
    expect(table.classList).toContain('stacked');
    expect(labels(table.tBodies[0].rows[0])).toEqual([undefined, 'City', 'Total', undefined]);
  });

  it('counts the columns a wide cell covers', async () => {
    const { table, labels } = await setup();
    expect(labels(table.tFoot!.rows[0])).toEqual(['Name', 'Total']);
  });

  it('labels the rows that arrive later', async () => {
    const { fixture, table, labels } = await setup();
    fixture.componentInstance.names.set(['Ana', 'Luis']);
    await fixture.whenStable();
    expect(labels(table.tBodies[0].rows[1])).toEqual([undefined, 'City', 'Total', undefined]);
  });
});
