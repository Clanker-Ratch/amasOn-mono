import { RouteStop, moveStop } from './delivery-routes.service';

const stop = (id: number): RouteStop => ({
  id,
  order: id,
  type: 'delivery',
  status: 'pending',
  shipment_id: id,
  tracking_code: `AMS-${id}`,
  name: null,
  address: null,
  city: null,
});

describe('moveStop', () => {
  const stops = [stop(1), stop(2), stop(3)];

  it('swaps a stop with the one before or after it', () => {
    expect(moveStop(stops, 1, -1)).toEqual([2, 1, 3]);
    expect(moveStop(stops, 1, 1)).toEqual([1, 3, 2]);
  });

  it('leaves the order as it is at either end', () => {
    expect(moveStop(stops, 0, -1)).toEqual([1, 2, 3]);
    expect(moveStop(stops, 2, 1)).toEqual([1, 2, 3]);
  });
});
