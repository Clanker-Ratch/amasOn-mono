import { TestBed } from '@angular/core/testing';
import { FakePickupPointsService } from '../../public/pickup-points/fake-pickup-points.service';
import { PickupPointsService } from '../../public/pickup-points/pickup-points.service';
import { AuthService } from '../../auth/auth.service';
import { FakeAuthService } from '../../auth/fake-auth.service';
import { FakeShipmentsService } from './fake-shipments.service';
import {
  formatPrice,
  isAwaitingDropOff,
  manualStatuses,
  NewShipment,
  Rate,
  rateFor,
  ShipmentNotFoundError,
} from './shipments.service';

const RATES: Rate[] = [
  {
    id: 1,
    type: 'letter',
    name: 'Letter',
    max_weight_grams: 500,
    max_length_cm: 35,
    max_width_cm: 25,
    max_height_cm: 3,
    price_cents: 150,
  },
  {
    id: 2,
    type: 'parcel',
    name: 'Small',
    max_weight_grams: 2_000,
    max_length_cm: 40,
    max_width_cm: 30,
    max_height_cm: 20,
    price_cents: 490,
  },
  {
    id: 3,
    type: 'parcel',
    name: 'Medium',
    max_weight_grams: 10_000,
    max_length_cm: 60,
    max_width_cm: 40,
    max_height_cm: 40,
    price_cents: 890,
  },
];

const parcel = (weight_grams: number, length_cm: number, width_cm: number, height_cm: number) => ({
  type: 'parcel' as const,
  weight_grams,
  length_cm,
  width_cm,
  height_cm,
});

describe('rateFor', () => {
  it('picks the cheapest rate that takes the weight and size', () => {
    expect(rateFor(RATES, parcel(1_500, 30, 20, 10))?.name).toBe('Small');
    expect(rateFor(RATES, parcel(2_500, 30, 20, 10))?.name).toBe('Medium');
    expect(rateFor(RATES, parcel(1_500, 50, 20, 10))?.name).toBe('Medium');
  });

  it('accepts a parcel however it is turned', () => {
    expect(rateFor(RATES, parcel(1_500, 10, 20, 40))?.name).toBe('Small');
  });

  it('only uses rates of the type asked for', () => {
    expect(rateFor(RATES, { ...parcel(100, 30, 20, 1), type: 'letter' })?.name).toBe('Letter');
  });

  it.each([
    ['too heavy', parcel(20_000, 30, 20, 10)],
    ['too big', parcel(1_000, 90, 20, 10)],
    ['no weight', parcel(0, 30, 20, 10)],
    ['no size', parcel(1_000, 0, 20, 10)],
  ])('finds no rate when %s', (_case, input) => {
    expect(rateFor(RATES, input)).toBeUndefined();
  });
});

describe('formatPrice', () => {
  it('shows cents as euros', () => {
    expect(formatPrice(490)).toBe('€4.90');
  });
});

describe('manualStatuses', () => {
  const next_statuses = ['paid', 'cancelled', 'incident'] as const;

  it('offers what the API allows, without the statuses the routes set', () => {
    expect(
      manualStatuses({ next_statuses, order_id: null, order_status: null, payment: null }),
    ).toEqual(['paid', 'incident', 'cancelled']);
    expect(
      manualStatuses({
        next_statuses: ['assigned', 'cancelled'],
        order_id: null,
        order_status: null,
        payment: null,
      }),
    ).toEqual(['cancelled']);
  });

  it('leaves the payment of an order or a prepaid shipment to Redsys', () => {
    const payment = { status: 'pending', method: 'redsys', paid_at: null } as const;

    const order = { next_statuses, order_id: 3, payment: null };
    expect(manualStatuses({ ...order, order_status: 'registered' })).not.toContain('paid');
    expect(manualStatuses({ ...order, order_status: 'cancelled' })).not.toContain('paid');
    expect(
      manualStatuses({ next_statuses, order_id: null, order_status: null, payment }),
    ).not.toContain('paid');
  });
});

describe('manualStatuses of an order already in logistics', () => {
  it('lets a shipment left in registered be marked as paid', () => {
    expect(
      manualStatuses({
        next_statuses: ['paid', 'cancelled', 'incident'],
        order_id: 3,
        order_status: 'in_logistics',
        payment: null,
      }),
    ).toContain('paid');
  });
});

describe('isAwaitingDropOff', () => {
  const point = {
    code: 'P-1',
    id: 1,
    name: 'Kiosk',
    address: 'Calle 1',
    postal_code: '29005',
    city: 'Málaga',
  };

  it('is true for a paid shipment with a drop-off point', () => {
    expect(isAwaitingDropOff({ status: 'paid', drop_off_point: point })).toBe(true);
  });

  it('is false before the payment, after the drop-off and without a drop-off point', () => {
    expect(isAwaitingDropOff({ status: 'registered', drop_off_point: point })).toBe(false);
    expect(isAwaitingDropOff({ status: 'in_warehouse', drop_off_point: point })).toBe(false);
    expect(isAwaitingDropOff({ status: 'paid', drop_off_point: null })).toBe(false);
  });
});

describe('FakeShipmentsService', () => {
  let auth: AuthService;
  let shipments: FakeShipmentsService;

  const newShipment: NewShipment = {
    customer_id: 2,
    ...parcel(1_200, 30, 20, 10),
    sender_name: 'Bodegas Jerez',
    sender_address: 'Calle Larga 12',
    sender_postal_code: '11401',
    sender_city: 'Jerez',
    collect_at_sender: true,
    drop_off_point_id: null,
    delivery_point_id: null,
    recipient_name: 'Rosa Vega',
    recipient_phone: '600 111 222',
    recipient_email: null,
    recipient_address: 'Calle Feria 3',
    recipient_postal_code: '41003',
    recipient_city: 'Sevilla',
  };

  beforeEach(async () => {
    sessionStorage.clear();
    TestBed.configureTestingModule({
      providers: [
        { provide: AuthService, useClass: FakeAuthService },
        { provide: PickupPointsService, useClass: FakePickupPointsService },
        FakeShipmentsService,
      ],
    });
    auth = TestBed.inject(AuthService);
    shipments = TestBed.inject(FakeShipmentsService);
    await auth.login('logistics@amason.com', 'secret');
  });

  it('filters the list by status', async () => {
    const delivered = await shipments.list('delivered');

    expect(delivered.map((shipment) => shipment.tracking_code)).toEqual(['AMS-100001']);
    expect(await shipments.list()).toHaveLength(6);
  });

  it('filters the prepaid shipments awaiting drop-off', async () => {
    const awaiting = await shipments.list('awaiting_drop_off');

    expect(awaiting.map((shipment) => shipment.tracking_code)).toEqual(['AMS-100005']);
  });

  it('gives the drop-off point and the payment of a prepaid shipment', async () => {
    expect(await shipments.shipment(5)).toMatchObject({
      drop_off_point: { name: 'amaSón Málaga Centro', city: 'Málaga' },
      payment: { status: 'collected', method: 'redsys', paid_at: '2026-12-15T10:03:00+01:00' },
    });
    expect(await shipments.shipment(4)).toMatchObject({ drop_off_point: null, payment: null });
  });

  it('registers a shipment with its rate, code and first status', async () => {
    const created = await shipments.create(newShipment);

    expect(created).toMatchObject({
      tracking_code: 'AMS-100007',
      qr_code: 'AMS-100007',
      customer: { id: 2, name: 'Bodegas Jerez' },
      status: 'registered',
      amount_cents: 490,
    });
    expect(created.history.map((change) => change.changed_by)).toEqual(['logistics@amason.com']);
    expect((await shipments.list())[0].id).toBe(created.id);
  });

  it('hides the route from accounting', async () => {
    await auth.login('accounting@amason.com', 'secret');

    const shipment = await shipments.shipment(1);

    expect(shipment.status).toBe('delivered');
    expect(shipment.history.every((change) => !change.location)).toBe(true);
  });

  it('answers that a missing shipment does not exist', async () => {
    await expect(shipments.shipment(99)).rejects.toBeInstanceOf(ShipmentNotFoundError);
  });
});
