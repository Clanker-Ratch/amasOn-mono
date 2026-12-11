import { TestBed } from '@angular/core/testing';
import { ShipmentStore, currentStatus, quote } from './shipment-store';

describe('quote', () => {
  it('picks the cheapest rate that accepts the weight', () => {
    expect(quote('parcel', 1)?.name).toBe('Small parcel');
    expect(quote('parcel', 2.5)?.name).toBe('Medium parcel');
    expect(quote('letter', 0.2)?.name).toBe('Letter');
  });

  it('rejects weights no rate accepts', () => {
    expect(quote('letter', 1)).toBeUndefined();
    expect(quote('parcel', 31)).toBeUndefined();
    expect(quote('parcel', 0)).toBeUndefined();
    expect(quote('parcel', Number.NaN)).toBeUndefined();
  });
});

describe('ShipmentStore', () => {
  let store: ShipmentStore;

  beforeEach(() => {
    store = TestBed.inject(ShipmentStore);
  });

  it('finds a shipment ignoring case and spaces', () => {
    expect(store.find('  ams-100001 ')?.trackingCode).toBe('AMS-100001');
    expect(store.find('AMS-999999')).toBeUndefined();
  });

  it('creates a registered shipment with a new tracking code and its price', () => {
    const shipment = store.create({
      type: 'parcel',
      sender: { name: 'Sender', address: 'Street 1' },
      recipient: { name: 'Recipient', address: 'Street 2' },
      weightKg: 5,
    });

    expect(shipment.priceEur).toBe(8.9);
    expect(currentStatus(shipment).status).toBe('registered');
    expect(store.find(shipment.trackingCode)).toEqual(shipment);
    expect(store.all().filter((s) => s.trackingCode === shipment.trackingCode)).toHaveLength(1);
  });

  it('refuses a shipment without a rate', () => {
    expect(() =>
      store.create({
        type: 'letter',
        sender: { name: 'Sender', address: 'Street 1' },
        recipient: { name: 'Recipient', address: 'Street 2' },
        weightKg: 3,
      }),
    ).toThrow();
  });

  it('records a driver update in the history', () => {
    store.updateStatus('AMS-100002', 'out_for_delivery', 'South district');

    const event = currentStatus(store.find('AMS-100002')!);
    expect(event.status).toBe('out_for_delivery');
    expect(event.location).toBe('South district');
  });

  it('lists only shipments handed to the van on the driver route', () => {
    const codes = store.driverRoute().map((s) => s.trackingCode);
    expect(codes).toEqual(['AMS-100001', 'AMS-100002', 'AMS-100003']);
  });
});
