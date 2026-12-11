import { Injectable, computed, signal } from '@angular/core';

// Sample data for the client preview (WEB-00). Nothing here talks to the API:
// the real screens replace this store when the shipment endpoints exist.

/** Shipment states proposed in the technical specification. */
export type ShipmentStatus =
  | 'registered'
  | 'paid'
  | 'in_warehouse'
  | 'assigned'
  | 'out_for_delivery'
  | 'delivered'
  | 'at_pickup_point'
  | 'cancelled'
  | 'incident';

export const STATUS_LABELS: Record<ShipmentStatus, string> = {
  registered: 'Registered',
  paid: 'Paid',
  in_warehouse: 'In the warehouse',
  assigned: 'Assigned to a van',
  out_for_delivery: 'Out for delivery',
  delivered: 'Delivered',
  at_pickup_point: 'At a pickup point',
  cancelled: 'Cancelled',
  incident: 'Incident',
};

/** States a driver can set from the van. */
export const DRIVER_STATUSES: readonly ShipmentStatus[] = [
  'out_for_delivery',
  'delivered',
  'at_pickup_point',
  'incident',
];

/** Approximate locations a driver can report. Public tracking never shows exact addresses. */
export const SAMPLE_LOCATIONS: readonly string[] = [
  'Central warehouse',
  'City centre',
  'North district',
  'South district',
  'East industrial park',
  'West residential area',
];

export type ShipmentType = 'letter' | 'parcel';

export interface Rate {
  readonly type: ShipmentType;
  readonly name: string;
  readonly maxWeightKg: number;
  readonly priceEur: number;
}

/** Sample rates. The real ones are configured by an administrator. */
export const SAMPLE_RATES: readonly Rate[] = [
  { type: 'letter', name: 'Letter', maxWeightKg: 0.5, priceEur: 1.5 },
  { type: 'parcel', name: 'Small parcel', maxWeightKg: 2, priceEur: 4.9 },
  { type: 'parcel', name: 'Medium parcel', maxWeightKg: 10, priceEur: 8.9 },
  { type: 'parcel', name: 'Large parcel', maxWeightKg: 30, priceEur: 14.9 },
];

/** Returns the cheapest rate that accepts the weight, or undefined if none does. */
export function quote(type: ShipmentType, weightKg: number): Rate | undefined {
  if (!Number.isFinite(weightKg) || weightKg <= 0) {
    return undefined;
  }
  return SAMPLE_RATES.find((rate) => rate.type === type && weightKg <= rate.maxWeightKg);
}

export interface Party {
  readonly name: string;
  readonly address: string;
}

export interface StatusEvent {
  readonly status: ShipmentStatus;
  readonly at: Date;
  readonly location: string;
}

export interface Shipment {
  readonly trackingCode: string;
  readonly type: ShipmentType;
  readonly sender: Party;
  readonly recipient: Party;
  readonly weightKg: number;
  readonly priceEur: number;
  readonly estimatedDelivery: string;
  readonly history: readonly StatusEvent[];
}

export interface ShipmentDraft {
  readonly type: ShipmentType;
  readonly sender: Party;
  readonly recipient: Party;
  readonly weightKg: number;
}

export function currentStatus(shipment: Shipment): StatusEvent {
  return shipment.history[shipment.history.length - 1];
}

@Injectable({ providedIn: 'root' })
export class ShipmentStore {
  private readonly shipments = signal<readonly Shipment[]>(createSampleShipments());

  readonly all = this.shipments.asReadonly();

  /** Today's route of the sample driver: every shipment already handed to the van. */
  readonly driverRoute = computed(() =>
    this.shipments().filter((shipment) =>
      (['assigned', ...DRIVER_STATUSES] as ShipmentStatus[]).includes(
        currentStatus(shipment).status,
      ),
    ),
  );

  find(trackingCode: string): Shipment | undefined {
    const code = trackingCode.trim().toUpperCase();
    return this.shipments().find((shipment) => shipment.trackingCode === code);
  }

  create(draft: ShipmentDraft): Shipment {
    const rate = quote(draft.type, draft.weightKg);
    if (!rate) {
      throw new Error(`No rate accepts a ${draft.type} of ${draft.weightKg} kg`);
    }
    const shipment: Shipment = {
      ...draft,
      trackingCode: this.nextTrackingCode(),
      priceEur: rate.priceEur,
      estimatedDelivery: 'In 2 working days',
      history: [{ status: 'registered', at: new Date(), location: 'Online' }],
    };
    this.shipments.update((list) => [...list, shipment]);
    return shipment;
  }

  updateStatus(trackingCode: string, status: ShipmentStatus, location: string): void {
    const shipment = this.find(trackingCode);
    if (!shipment) {
      throw new Error(`Unknown tracking code ${trackingCode}`);
    }
    const updated: Shipment = {
      ...shipment,
      history: [...shipment.history, { status, at: new Date(), location }],
    };
    this.shipments.update((list) =>
      list.map((item) => (item.trackingCode === shipment.trackingCode ? updated : item)),
    );
  }

  private nextTrackingCode(): string {
    return `AMS-${100001 + this.shipments().length}`;
  }
}

function createSampleShipments(): Shipment[] {
  const today = (hours: number, minutes: number) => {
    const date = new Date();
    date.setHours(hours, minutes, 0, 0);
    return date;
  };
  const ordered = (statuses: [ShipmentStatus, string, Date][]): StatusEvent[] =>
    statuses.map(([status, location, at]) => ({ status, location, at }));

  return [
    {
      trackingCode: 'AMS-100001',
      type: 'parcel',
      sender: { name: 'Bookshop Lumen', address: '12 Market Street' },
      recipient: { name: 'Laura Gómez', address: '4 Olive Avenue, 2B' },
      weightKg: 1.2,
      priceEur: 4.9,
      estimatedDelivery: 'Today, 10:00-12:00',
      history: ordered([
        ['registered', 'Online', today(7, 5)],
        ['paid', 'Online', today(7, 6)],
        ['in_warehouse', 'Central warehouse', today(7, 40)],
        ['assigned', 'Central warehouse', today(8, 0)],
        ['out_for_delivery', 'City centre', today(9, 15)],
      ]),
    },
    {
      trackingCode: 'AMS-100002',
      type: 'letter',
      sender: { name: 'City Council', address: '1 Main Square' },
      recipient: { name: 'Marcos Ruiz', address: '27 River Road' },
      weightKg: 0.1,
      priceEur: 1.5,
      estimatedDelivery: 'Today, 12:00-14:00',
      history: ordered([
        ['registered', 'Online', today(7, 10)],
        ['paid', 'Online', today(7, 10)],
        ['in_warehouse', 'Central warehouse', today(7, 45)],
        ['assigned', 'Central warehouse', today(8, 0)],
      ]),
    },
    {
      trackingCode: 'AMS-100003',
      type: 'parcel',
      sender: { name: 'Green Garden Shop', address: '8 Industrial Way' },
      recipient: { name: 'Ana Torres', address: '15 Hill Lane' },
      weightKg: 7.5,
      priceEur: 8.9,
      estimatedDelivery: 'Delivered',
      history: ordered([
        ['registered', 'Online', today(6, 50)],
        ['paid', 'Online', today(6, 51)],
        ['in_warehouse', 'Central warehouse', today(7, 30)],
        ['assigned', 'Central warehouse', today(8, 0)],
        ['out_for_delivery', 'North district', today(8, 45)],
        ['delivered', 'North district', today(9, 20)],
      ]),
    },
    {
      trackingCode: 'AMS-100004',
      type: 'parcel',
      sender: { name: 'TechStore', address: '3 Commerce Avenue' },
      recipient: { name: 'Pablo Díaz', address: '61 Sea View Street' },
      weightKg: 12,
      priceEur: 14.9,
      estimatedDelivery: 'Tomorrow',
      history: ordered([
        ['registered', 'Online', today(9, 0)],
        ['paid', 'Online', today(9, 2)],
      ]),
    },
  ];
}
