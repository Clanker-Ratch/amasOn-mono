import { Injectable } from '@angular/core';
import { PickupPoint, PickupPointsService } from './pickup-points.service';

/** Made-up points in Málaga, with the `active` flag the API filters on. */
const SAMPLE_POINTS: readonly (PickupPoint & { readonly active: boolean })[] = [
  {
    id: 1,
    name: 'amaSón Málaga Centro',
    address: 'Calle Larios 10',
    postal_code: '29005',
    city: 'Málaga',
    latitude: 36.7196,
    longitude: -4.4214,
    opening_hours: 'Mon-Fri 9:00-20:00, Sat 10:00-14:00',
    active: true,
  },
  {
    id: 2,
    name: 'Kiosco El Palo',
    address: 'Avenida Salvador Allende 150',
    postal_code: '29018',
    city: 'Málaga',
    latitude: 36.7213,
    longitude: -4.3653,
    opening_hours: 'Mon-Sat 8:00-14:00',
    active: true,
  },
  {
    id: 3,
    name: 'Papelería Teatinos',
    address: 'Bulevar Louis Pasteur 25',
    postal_code: '29010',
    city: 'Málaga',
    latitude: 36.7158,
    longitude: -4.4705,
    opening_hours: null,
    active: true,
  },
  {
    id: 4,
    name: 'Ferretería Cerrada',
    address: 'Calle Mármoles 40',
    postal_code: '29007',
    city: 'Málaga',
    latitude: 36.7224,
    longitude: -4.4329,
    opening_hours: 'Mon-Fri 10:00-13:00',
    active: false,
  },
];

// TODO: add the API implementation once the API has GET /api/v1/public/pickup-points.
/** Sample points until the public pickup points route exists in the API. */
@Injectable()
export class FakePickupPointsService extends PickupPointsService {
  async active(): Promise<PickupPoint[]> {
    return SAMPLE_POINTS.filter((point) => point.active).map(
      ({ active: _active, ...point }) => point,
    );
  }
}
