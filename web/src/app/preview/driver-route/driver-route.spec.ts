import { TestBed } from '@angular/core/testing';
import { DriverRoute } from './driver-route';
import { ShipmentStore, currentStatus } from '../shipment-store';

describe('DriverRoute', () => {
  async function render() {
    await TestBed.configureTestingModule({ imports: [DriverRoute] }).compileComponents();
    const fixture = TestBed.createComponent(DriverRoute);
    await fixture.whenStable();
    return fixture;
  }

  it("lists the stops on today's route", async () => {
    const fixture = await render();
    const element = fixture.nativeElement as HTMLElement;

    expect(element.querySelectorAll('.stops > li')).toHaveLength(3);
  });

  it('updates the status and location of a stop', async () => {
    const fixture = await render();
    const element = fixture.nativeElement as HTMLElement;
    const stop = element.querySelector<HTMLElement>('[data-testid="AMS-100001"]')!;
    const [status, location] = Array.from(stop.querySelectorAll('select'));

    status.value = 'delivered';
    location.value = 'East industrial park';
    stop.querySelector('button')!.click();
    await fixture.whenStable();

    const event = currentStatus(TestBed.inject(ShipmentStore).find('AMS-100001')!);
    expect(event.status).toBe('delivered');
    expect(event.location).toBe('East industrial park');
    expect(stop.querySelector('.badge')?.textContent).toContain('Delivered');
  });
});
