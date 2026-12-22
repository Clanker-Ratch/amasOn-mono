import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import {
  CustomerShipment,
  PrepaidShipmentsService,
} from '../public/send-parcel/prepaid-shipments.service';
import { MyShipments } from './my-shipments';

const PREPAID: CustomerShipment = {
  tracking_code: 'AMS-000123',
  status: 'awaiting_drop_off',
  created_at: '2026-12-17T12:00:00+01:00',
  recipient_name: 'Luis',
  recipient_city: 'Sevilla',
  prepaid: true,
};

describe('MyShipments', () => {
  async function render(mine: () => Promise<CustomerShipment[]>) {
    TestBed.configureTestingModule({
      providers: [provideRouter([]), { provide: PrepaidShipmentsService, useValue: { mine } }],
    });
    const fixture = TestBed.createComponent(MyShipments);
    await fixture.whenStable();
    return fixture.nativeElement as HTMLElement;
  }

  it('lists each shipment with its status, and the receipt only of the prepaid ones', async () => {
    const page = await render(async () => [
      PREPAID,
      { ...PREPAID, tracking_code: 'AMS-000124', status: 'delivered', prepaid: false },
    ]);

    const [prepaid, order] = [...page.querySelectorAll('li')];
    const links = (item: Element) =>
      [...item.querySelectorAll('a')].map((link) => link.getAttribute('href'));
    expect(prepaid.textContent).toContain('Waiting for you to drop it off');
    expect(prepaid.textContent).toContain('Luis, Sevilla');
    expect(links(prepaid)).toEqual(['/send/AMS-000123', 'track/?code=AMS-000123']);
    expect(order.textContent).toContain('Delivered');
    expect(links(order)).toEqual(['track/?code=AMS-000124']);
  });

  it('says when there are none', async () => {
    const page = await render(async () => []);
    expect(page.textContent).toContain('You have no shipments yet.');
  });

  it('says when they cannot be loaded', async () => {
    const page = await render(() => Promise.reject(new Error('offline')));
    expect(page.querySelector('[role=alert]')).not.toBeNull();
  });
});
