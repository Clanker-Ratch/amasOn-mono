import { Injectable, inject } from '@angular/core';
import { ApiError } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import { PickupPointsService } from '../../public/pickup-points/pickup-points.service';
import {
  AWAITING_DROP_OFF,
  Customer,
  isAwaitingDropOff,
  NewShipment,
  Rate,
  rateFor,
  Shipment,
  ShipmentFilter,
  ShipmentNotFoundError,
  ShipmentPayment,
  ShipmentPickupPoint,
  ShipmentStatus,
  ShipmentsService,
  ShipmentSummary,
} from './shipments.service';

// TODO(#32, #33): replace with an implementation that calls /api/v1/shipments
// once ENV-01 and ENV-02 are merged. TODO(#25): customers come from MAE-01.

const STORAGE_KEY = 'amason.fake-shipments';

const RATES: readonly Rate[] = [
  rate(1, 'letter', 'Letter', 500, 35, 25, 3, 150),
  rate(2, 'parcel', 'Small parcel', 2_000, 40, 30, 20, 490),
  rate(3, 'parcel', 'Medium parcel', 10_000, 60, 40, 40, 890),
  rate(4, 'parcel', 'Large parcel', 30_000, 100, 60, 60, 1_490),
];

const CUSTOMERS: readonly Customer[] = [
  { id: 1, name: 'Ferretería López' },
  { id: 2, name: 'Bodegas Jerez' },
  { id: 3, name: 'Librería Central' },
];

/** The transitions of the API (`ShipmentStatus::allows`). */
const NEXT_STATUSES: Readonly<Record<ShipmentStatus, readonly ShipmentStatus[]>> = {
  registered: ['paid', 'cancelled', 'incident'],
  paid: ['in_warehouse', 'cancelled', 'incident'],
  in_warehouse: ['assigned', 'cancelled', 'incident'],
  assigned: ['out_for_delivery', 'cancelled', 'incident'],
  out_for_delivery: ['at_pickup_point', 'delivered', 'cancelled', 'incident'],
  at_pickup_point: ['delivered', 'cancelled', 'incident'],
  delivered: [],
  cancelled: [],
  incident: ['cancelled'],
};

function rate(
  id: number,
  type: Rate['type'],
  name: string,
  max_weight_grams: number,
  max_length_cm: number,
  max_width_cm: number,
  max_height_cm: number,
  price_cents: number,
): Rate {
  return {
    id,
    type,
    name,
    max_weight_grams,
    max_length_cm,
    max_width_cm,
    max_height_cm,
    price_cents,
  };
}

const PICKUP_POINT: ShipmentPickupPoint = {
  id: 1,
  code: 'P-1',
  name: 'amaSón Málaga Centro',
  address: 'Calle Larios 10',
  postal_code: '29005',
  city: 'Málaga',
};

function sample(
  id: number,
  customer: Customer,
  recipient_name: string,
  recipient_city: string,
  history: Shipment['history'],
  prepaid: {
    drop_off_point: ShipmentPickupPoint;
    payment: ShipmentPayment;
  } | null = null,
): Shipment {
  const tracking_code = `AMS-${100000 + id}`;
  const paid = history.find((change) => change.status === 'paid');
  const status = history[history.length - 1].status;
  return {
    id,
    tracking_code,
    qr_code: tracking_code,
    customer,
    status,
    next_statuses: NEXT_STATUSES[status],
    order_id: null,
    order_status: null,
    created_at: history[0].changed_at,
    rate: RATES[1],
    amount_cents: RATES[1].price_cents,
    type: 'parcel',
    weight_grams: 1_200,
    length_cm: 30,
    width_cm: 20,
    height_cm: 10,
    sender_name: customer.name,
    sender_address: 'Calle Larga 12',
    sender_postal_code: '41001',
    sender_city: 'Sevilla',
    recipient_name,
    recipient_phone: '600 000 000',
    recipient_email: null,
    recipient_address: 'Avenida de Andalucía 5',
    recipient_postal_code: '41001',
    recipient_city,
    collect_at_sender: false,
    drop_off_point: prepaid?.drop_off_point ?? null,
    delivery_point: null,
    point_number: null,
    payment:
      prepaid?.payment ??
      (paid ? { status: 'collected', method: 'card', paid_at: paid.changed_at } : null),
    history,
  };
}

const SAMPLE_SHIPMENTS: readonly Shipment[] = [
  sample(1, CUSTOMERS[0], 'Ana García', 'Sevilla', [
    step('registered', '2026-12-11T09:10:00+01:00', 'logistics@amason.com', 'Central warehouse'),
    step('paid', '2026-12-11T09:12:00+01:00', 'logistics@amason.com', 'Central warehouse'),
    step('in_warehouse', '2026-12-11T12:00:00+01:00', 'logistics@amason.com', 'Central warehouse'),
    step('out_for_delivery', '2026-12-12T08:30:00+01:00', 'delivery@amason.com', 'City centre'),
    step('delivered', '2026-12-12T11:05:00+01:00', 'delivery@amason.com', 'City centre'),
  ]),
  sample(2, CUSTOMERS[1], 'Luis Pérez', 'Dos Hermanas', [
    step('registered', '2026-12-12T10:00:00+01:00', 'logistics@amason.com', 'Central warehouse'),
    step('paid', '2026-12-12T10:01:00+01:00', 'logistics@amason.com', 'Central warehouse'),
    step('in_warehouse', '2026-12-12T16:20:00+01:00', 'logistics@amason.com', 'Central warehouse'),
  ]),
  sample(3, CUSTOMERS[2], 'Carmen Díaz', 'Alcalá de Guadaíra', [
    step('registered', '2026-12-13T09:00:00+01:00', 'logistics@amason.com', 'Central warehouse'),
    step('paid', '2026-12-13T09:02:00+01:00', 'logistics@amason.com', 'Central warehouse'),
    step('out_for_delivery', '2026-12-13T12:30:00+01:00', 'delivery@amason.com', 'South district'),
    step(
      'incident',
      '2026-12-13T13:15:00+01:00',
      'delivery@amason.com',
      'South district',
      'Nobody at home.',
    ),
  ]),
  sample(4, CUSTOMERS[0], 'Jorge Martín', 'Sevilla', [
    step('registered', '2026-12-14T08:45:00+01:00', 'logistics@amason.com', 'Central warehouse'),
  ]),
  // Prepaid by the customer and not yet dropped at the point (ENV-05, ENV-06).
  sample(
    5,
    CUSTOMERS[2],
    'Marta Ruiz',
    'Málaga',
    [
      step('registered', '2026-12-15T10:00:00+01:00', 'customer@example.com', 'Online'),
      step('paid', '2026-12-15T10:03:00+01:00', 'customer@example.com', 'Online'),
    ],
    {
      drop_off_point: PICKUP_POINT,
      payment: { status: 'collected', method: 'redsys', paid_at: '2026-12-15T10:03:00+01:00' },
    },
  ),
  // Prepaid, but the customer has not finished paying yet.
  sample(
    6,
    CUSTOMERS[1],
    'Pedro Gil',
    'Málaga',
    [step('registered', '2026-12-16T17:20:00+01:00', 'customer@example.com', 'Online')],
    {
      drop_off_point: PICKUP_POINT,
      payment: { status: 'pending', method: 'redsys', paid_at: null },
    },
  ),
];

function step(
  status: ShipmentStatus,
  changed_at: string,
  changed_by: string,
  location: string,
  comment: string | null = null,
) {
  return { status, changed_at, changed_by, location, comment };
}

/**
 * Shipments kept in session storage, so a new shipment survives a page reload
 * and is seen by the sample employees that log in on the same tab.
 */
@Injectable()
export class FakeShipmentsService extends ShipmentsService {
  private readonly auth = inject(AuthService);
  private readonly points = inject(PickupPointsService);

  async rates(): Promise<Rate[]> {
    return [...RATES];
  }

  async customers(): Promise<Customer[]> {
    return [...CUSTOMERS];
  }

  async list(filter?: ShipmentFilter): Promise<ShipmentSummary[]> {
    return load()
      .filter((shipment) =>
        filter === AWAITING_DROP_OFF
          ? isAwaitingDropOff(shipment)
          : !filter || shipment.status === filter,
      )
      .sort((a, b) => Date.parse(b.created_at) - Date.parse(a.created_at))
      .map(
        ({ id, tracking_code, customer, recipient_name, recipient_city, status, created_at }) => ({
          id,
          tracking_code,
          customer,
          recipient_name,
          recipient_city,
          status,
          created_at,
        }),
      );
  }

  async shipment(id: number): Promise<Shipment> {
    const shipment = load().find((candidate) => candidate.id === id);
    if (!shipment) throw new ShipmentNotFoundError();
    // Spec, department rule: accounting sees whether it was delivered, not the route.
    if (this.auth.user()?.department === 'accounting') {
      return {
        ...shipment,
        history: shipment.history.map((change) => ({ ...change, location: null })),
      };
    }
    return shipment;
  }

  async create(shipment: NewShipment): Promise<Shipment> {
    const chosen = rateFor(RATES, shipment);
    const customer = CUSTOMERS.find((candidate) => candidate.id === shipment.customer_id);
    if (!chosen || !customer) throw new Error('No rate takes this shipment.');
    const shipments = load();
    const id = Math.max(0, ...shipments.map((other) => other.id)) + 1;
    const tracking_code = `AMS-${100000 + id}`;
    const now = new Date().toISOString();
    const { customer_id: _customer, drop_off_point_id, delivery_point_id, ...fields } = shipment;
    const points = await this.points.active();
    const point = (id: number | null): ShipmentPickupPoint | null => {
      const found = points.find((candidate) => candidate.id === id);
      return found ? { ...found, code: `P-${found.id}` } : null;
    };
    const created: Shipment = {
      ...fields,
      id,
      tracking_code,
      qr_code: tracking_code,
      customer,
      rate: chosen,
      amount_cents: chosen.price_cents,
      drop_off_point: point(drop_off_point_id),
      delivery_point: point(delivery_point_id),
      point_number: null,
      payment: null,
      order_id: null,
      order_status: null,
      status: 'registered',
      next_statuses: NEXT_STATUSES.registered,
      created_at: now,
      history: [step('registered', now, this.auth.user()!.email, 'Central warehouse')],
    };
    shipments.push(created);
    sessionStorage.setItem(STORAGE_KEY, JSON.stringify(shipments));
    return created;
  }

  async changeStatus(id: number, status: ShipmentStatus, comment?: string): Promise<Shipment> {
    const shipments = load();
    const index = shipments.findIndex((candidate) => candidate.id === id);
    if (index < 0) throw new ShipmentNotFoundError();
    const current = shipments[index];
    if (!current.next_statuses.includes(status)) {
      throw new ApiError(409, 'INVALID_SHIPMENT_TRANSITION', 'Shipment cannot move to this status');
    }
    const change = step(
      status,
      new Date().toISOString(),
      this.auth.user()!.email,
      'Central warehouse',
      comment ?? null,
    );
    const changed: Shipment = {
      ...current,
      status,
      next_statuses: NEXT_STATUSES[status],
      history: [...current.history, change],
    };
    shipments[index] = changed;
    sessionStorage.setItem(STORAGE_KEY, JSON.stringify(shipments));
    return changed;
  }
}

function load(): Shipment[] {
  try {
    const stored = JSON.parse(sessionStorage.getItem(STORAGE_KEY) ?? 'null') as Shipment[] | null;
    return Array.isArray(stored) ? stored : structuredClone([...SAMPLE_SHIPMENTS]);
  } catch {
    return structuredClone([...SAMPLE_SHIPMENTS]);
  }
}
