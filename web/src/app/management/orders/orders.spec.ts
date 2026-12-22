import { TestBed } from '@angular/core/testing';
import { PickupPointsService } from '../../public/pickup-points/pickup-points.service';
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
  let updatePoints: ReturnType<typeof vi.fn>;
  const points = [
    {
      id: 10,
      name: 'Origin',
      address: 'Street',
      postal_code: '29001',
      city: 'Malaga',
      latitude: 36.7,
      longitude: -4.4,
      opening_hours: null,
    },
    {
      id: 20,
      name: 'Destination',
      address: 'Street',
      postal_code: '28001',
      city: 'Madrid',
      latitude: 40.4,
      longitude: -3.7,
      opening_hours: null,
    },
  ];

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
            updatePoints,
          },
        },
        { provide: ReportsService, useValue: { orders: recent } },
        { provide: DocumentsService, useValue: { download: vi.fn() } },
        { provide: PickupPointsService, useValue: { active: () => Promise.resolve(points) } },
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
    updatePoints = vi.fn().mockResolvedValue(PLACED.order);
  });

  it('selects distinct points on creation and changes points of a registered order', async () => {
    recent.mockResolvedValue([
      {
        ...PLACED.order,
        status: 'registered',
        origin_pickup_point_id: 10,
        destination_pickup_point_id: 20,
      },
    ]);
    const fixture = await open();
    const root: HTMLElement = fixture.nativeElement;
    await click(fixture, 'Search customers');
    await click(fixture, 'Choose');
    await click(fixture, 'Search products');
    await click(fixture, 'Add');
    function choose(name: string, value: string) {
      const select = root.querySelector<HTMLSelectElement>(`select[name="${name}"]`)!;
      select.value = value;
      select.dispatchEvent(new Event('change'));
      fixture.detectChanges();
    }
    choose('origin_pickup_point_id', '10');
    choose('destination_pickup_point_id', '10');
    root.querySelector('form')!.dispatchEvent(new Event('submit'));
    await fixture.whenStable();
    fixture.detectChanges();
    expect(place).not.toHaveBeenCalled();
    expect(root.textContent).toContain('Choose different origin and destination');
    choose('destination_pickup_point_id', '20');
    root.querySelector('form')!.dispatchEvent(new Event('submit'));
    await fixture.whenStable();
    fixture.detectChanges();
    expect(place).toHaveBeenCalledWith(
      expect.objectContaining({ origin_pickup_point_id: 10, destination_pickup_point_id: 20 }),
    );
    await click(fixture, 'Edit points');
    choose('edit_destination', '');
    await click(fixture, 'Save pickup points');
    expect(updatePoints).toHaveBeenCalledWith(1, 10, null);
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
