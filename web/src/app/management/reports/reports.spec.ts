import { TestBed } from '@angular/core/testing';
import { ShipmentsService } from '../shipments/shipments.service';
import { OrderFilters, OrderRow, REPORT_PAGE_SIZE, ReportsService } from './reports.service';
import { Reports } from './reports';

function order(id: number, status: OrderRow['status'] = 'registered'): OrderRow {
  return {
    id,
    number: `P-${id}`,
    customer: { id: 1, name: 'Acme' },
    order_date: '2026-12-17',
    channel: 'phone',
    status,
    base_cents: 1000,
    tax_cents: 210,
    total_cents: 1210,
  };
}

describe('Reports', () => {
  let orders: ReturnType<typeof vi.fn<(filters: OrderFilters) => Promise<OrderRow[]>>>;

  async function open(customers: Promise<{ id: number; name: string }[]>) {
    TestBed.configureTestingModule({
      providers: [
        { provide: ReportsService, useValue: { orders } },
        { provide: ShipmentsService, useValue: { customers: () => customers } },
      ],
    });
    const fixture = TestBed.createComponent(Reports);
    await fixture.whenStable();
    fixture.detectChanges();
    return fixture;
  }

  beforeEach(() => {
    orders = vi.fn().mockResolvedValue([order(1), order(2, 'cancelled')]);
  });

  it('lists the orders and leaves cancelled ones out of the totals', async () => {
    const fixture = await open(Promise.resolve([{ id: 1, name: 'Acme' }]));
    const text: string = fixture.nativeElement.textContent;
    expect(text).toContain('P-1');
    expect(text).toContain('P-2');
    // The footer adds one order (12.10), not the two listed.
    const footer = fixture.nativeElement.querySelector('tfoot').textContent;
    expect(footer).toContain('12.10');
    expect(footer).not.toContain('24.20');
  });

  it('sends the customer and dates, with the end date made exclusive', async () => {
    const fixture = await open(Promise.resolve([{ id: 1, name: 'Acme' }]));
    const root: HTMLElement = fixture.nativeElement;
    const select = root.querySelector<HTMLSelectElement>('select')!;
    select.value = '1';
    select.dispatchEvent(new Event('change'));
    for (const [name, value] of [
      ['from', '2026-12-01'],
      ['to', '2026-12-31'],
    ]) {
      const input = root.querySelector<HTMLInputElement>(`input[name="${name}"]`)!;
      input.value = value;
      input.dispatchEvent(new Event('input'));
    }
    root.querySelector('form')!.dispatchEvent(new Event('submit'));
    await fixture.whenStable();
    expect(orders).toHaveBeenLastCalledWith({
      customer_id: 1,
      from: '2026-12-01',
      before: '2027-01-01',
      limit: REPORT_PAGE_SIZE,
      offset: 0,
    });
  });

  it('still works when the user cannot read the customers', async () => {
    const fixture = await open(Promise.reject(new Error('403')));
    expect(fixture.nativeElement.querySelector('select')).toBeNull();
    expect(fixture.nativeElement.textContent).toContain('P-1');
  });

  it('exports every page as CSV', async () => {
    const page = Array.from({ length: REPORT_PAGE_SIZE }, (_, i) => order(i + 1));
    orders.mockReset();
    orders.mockResolvedValueOnce(page.slice(0, 50)).mockResolvedValueOnce([order(500)]);
    const fixture = await open(Promise.resolve([]));
    orders.mockReset();
    orders.mockResolvedValueOnce(page).mockResolvedValueOnce([order(500)]);
    let blob: Blob | undefined;
    vi.spyOn(URL, 'createObjectURL').mockImplementation((value) => {
      blob = value as Blob;
      return 'blob:x';
    });
    vi.spyOn(URL, 'revokeObjectURL').mockReturnValue();
    vi.spyOn(HTMLAnchorElement.prototype, 'click').mockReturnValue();

    const button = Array.from<HTMLButtonElement>(
      fixture.nativeElement.querySelectorAll('button'),
    ).find((b) => b.textContent!.includes('Export CSV'))!;
    button.click();
    await vi.waitFor(() => expect(blob).toBeDefined());

    expect(orders.mock.calls.map(([f]) => f.offset)).toEqual([0, REPORT_PAGE_SIZE]);
    expect((await blob!.text()).split('\r\n')).toHaveLength(REPORT_PAGE_SIZE + 1 + 2);
  });
});
