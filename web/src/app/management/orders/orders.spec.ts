import { TestBed } from '@angular/core/testing';
import { DocumentsService } from '../documents/documents.service';
import { ReportsService } from '../reports/reports.service';
import { Orders } from './orders';
import { ManualOrder, OrdersService, PlacedOrder, ProductChoice } from './orders.service';

const MUG: ProductChoice = {
  id: 7,
  reference: 'HOME-1',
  name: 'Mug',
  price_cents: 1000,
  vat_rate: 21,
  seller: 'Barro Fino',
};

const PLACED: PlacedOrder = {
  order: {
    id: 1,
    number: 'M-ABC',
    customer: { id: 3, name: 'Acme' },
    order_date: '2026-12-17',
    channel: 'phone',
    status: 'in_logistics',
    base_cents: 2000,
    tax_cents: 420,
    total_cents: 2420,
  },
  shipment: { tracking_code: 'AMS123', amount_cents: 290 },
  invoice: { document_id: 9, name: 'Invoice M-ABC.pdf', total_cents: 2771 },
  invoice_emailed: true,
};

describe('Orders', () => {
  let place: ReturnType<typeof vi.fn<(order: ManualOrder) => Promise<PlacedOrder>>>;
  let recent: ReturnType<typeof vi.fn>;

  async function open() {
    TestBed.configureTestingModule({
      providers: [
        {
          provide: OrdersService,
          useValue: {
            customers: () =>
              Promise.resolve([
                { id: 3, name: 'Acme', tax_id: 'B1', email: 'a@acme.test', can_ship: true },
                { id: 4, name: 'Nowhere', tax_id: 'B2', email: null, can_ship: false },
              ]),
            products: () => Promise.resolve([MUG]),
            place,
          },
        },
        { provide: ReportsService, useValue: { orders: recent } },
        { provide: DocumentsService, useValue: { download: vi.fn() } },
      ],
    });
    const fixture = TestBed.createComponent(Orders);
    await fixture.whenStable();
    fixture.detectChanges();
    return fixture;
  }

  async function click(fixture: Awaited<ReturnType<typeof open>>, text: string, index = 0) {
    const buttons = [...fixture.nativeElement.querySelectorAll('button')].filter(
      (button: HTMLButtonElement) => button.textContent!.trim() === text,
    );
    buttons[index].click();
    await fixture.whenStable();
    fixture.detectChanges();
  }

  beforeEach(() => {
    place = vi.fn().mockResolvedValue(PLACED);
    recent = vi.fn().mockResolvedValue([PLACED.order]);
  });

  it('places the order of the chosen customer and shows its tracking code', async () => {
    const fixture = await open();
    const root: HTMLElement = fixture.nativeElement;
    expect(root.textContent).toContain('M-ABC');

    await click(fixture, 'Search customers');
    await click(fixture, 'Choose');
    await click(fixture, 'Search products');
    await click(fixture, 'Add');
    await click(fixture, 'Add');
    expect(root.textContent).toContain('24.20');

    root.querySelector('form')!.dispatchEvent(new Event('submit'));
    await fixture.whenStable();
    fixture.detectChanges();
    expect(place).toHaveBeenCalledWith({
      customer_id: 3,
      channel: 'phone',
      lines: [{ product_id: 7, quantity: 2 }],
    });
    expect(root.textContent).toContain('AMS123');
    expect(root.textContent).toContain('emailed to the customer');
    expect(recent).toHaveBeenCalledTimes(2);
  });

  it('does not send an order for a customer without address', async () => {
    const fixture = await open();
    await click(fixture, 'Search customers');
    await click(fixture, 'Choose', 1);
    await click(fixture, 'Search products');
    await click(fixture, 'Add');
    fixture.nativeElement.querySelector('form')!.dispatchEvent(new Event('submit'));
    await fixture.whenStable();
    fixture.detectChanges();
    expect(place).not.toHaveBeenCalled();
    expect(fixture.nativeElement.querySelector('[role="alert"]').textContent).toContain(
      'no full address',
    );
  });
});
