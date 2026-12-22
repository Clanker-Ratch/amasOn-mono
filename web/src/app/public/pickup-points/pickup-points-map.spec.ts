import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { AuthService } from '../../auth/auth.service';
import { PickupPointsMap } from './pickup-points-map';
import { PickupPoint, PickupPointsService } from './pickup-points.service';

const POINTS: PickupPoint[] = [
  {
    id: 1,
    name: 'Kiosco <b>El Palo</b>',
    address: 'Avenida Salvador Allende 150',
    postal_code: '29018',
    city: 'Málaga',
    latitude: 36.7213,
    longitude: -4.3653,
    opening_hours: 'Mon-Sat 8:00-14:00',
  },
  {
    id: 2,
    name: 'Papelería Teatinos',
    address: 'Bulevar Louis Pasteur 25',
    postal_code: '29010',
    city: 'Málaga',
    latitude: 36.7158,
    longitude: -4.4705,
    opening_hours: null,
  },
];

describe('PickupPointsMap', () => {
  async function render(active: () => Promise<PickupPoint[]>) {
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        { provide: AuthService, useValue: { user: () => null } },
        { provide: PickupPointsService, useValue: { active } },
      ],
    });
    const fixture = TestBed.createComponent(PickupPointsMap);
    await fixture.whenStable();
    await vi.waitFor(() =>
      expect(fixture.nativeElement.textContent).not.toContain('Loading the pickup points'),
    );
    await fixture.whenStable();
    return fixture.nativeElement as HTMLElement;
  }

  it('lists every active point with its address and opening hours', async () => {
    const page = await render(async () => POINTS);

    const items = Array.from(page.querySelectorAll('.points li')).map((li) => li.textContent!);
    expect(items).toHaveLength(2);
    expect(items[0]).toContain('Avenida Salvador Allende 150, 29018 Málaga');
    expect(items[0]).toContain('Mon-Sat 8:00-14:00');
    expect(items[1]).toContain('Opening hours not available');
  });

  it('puts one marker per point on the map, with the name as text', async () => {
    const page = await render(async () => POINTS);

    await vi.waitFor(() =>
      expect(page.querySelectorAll('path.leaflet-interactive')).toHaveLength(2),
    );
    page
      .querySelector<SVGPathElement>('path.leaflet-interactive')!
      .dispatchEvent(new MouseEvent('click', { bubbles: true }));
    const popup = page.querySelector('.leaflet-popup-content')!;
    expect(popup.textContent).toContain('Kiosco <b>El Palo</b>');
    expect(popup.querySelector('b')).toBeNull();
  });

  it('says when there are no points', async () => {
    const page = await render(async () => []);

    expect(page.textContent).toContain('There are no pickup points open yet.');
  });

  it('says when the points cannot be loaded', async () => {
    const page = await render(() => Promise.reject(new Error('offline')));

    expect(page.querySelector('[role=alert]')!.textContent).toContain(
      'Could not load the pickup points',
    );
  });
});
