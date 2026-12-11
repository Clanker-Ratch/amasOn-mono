import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { SendShipment } from './send-shipment';
import { ShipmentStore } from '../shipment-store';

describe('SendShipment', () => {
  async function render() {
    await TestBed.configureTestingModule({
      imports: [SendShipment],
      providers: [provideRouter([])],
    }).compileComponents();
    const fixture = TestBed.createComponent(SendShipment);
    await fixture.whenStable();
    return fixture;
  }

  function fill(element: HTMLElement, name: string, value: string) {
    const input = element.querySelector<HTMLInputElement | HTMLSelectElement>(
      `[formcontrolname="${name}"]`,
    )!;
    input.value = value;
    input.dispatchEvent(new Event(input instanceof HTMLSelectElement ? 'change' : 'input'));
  }

  it('shows the price for the weight', async () => {
    const fixture = await render();
    const element = fixture.nativeElement as HTMLElement;

    fill(element, 'weightKg', '5');
    await fixture.whenStable();

    expect(element.querySelector('[data-testid="price"]')?.textContent).toContain('Medium parcel');
  });

  it('registers the shipment and shows its tracking code', async () => {
    const fixture = await render();
    const element = fixture.nativeElement as HTMLElement;

    fill(element, 'senderName', 'Shop');
    fill(element, 'senderAddress', 'Street 1');
    fill(element, 'recipientName', 'Customer');
    fill(element, 'recipientAddress', 'Street 2');
    element.querySelector<HTMLButtonElement>('button[type="submit"]')!.click();
    await fixture.whenStable();

    const code = element.querySelector('[data-testid="tracking-code"]')?.textContent?.trim();
    expect(code).toMatch(/^AMS-\d{6}$/);
    expect(TestBed.inject(ShipmentStore).find(code!)).toBeDefined();
  });

  it('does not register an incomplete form', async () => {
    const fixture = await render();
    const element = fixture.nativeElement as HTMLElement;
    const before = TestBed.inject(ShipmentStore).all().length;

    element.querySelector<HTMLButtonElement>('button[type="submit"]')!.click();
    await fixture.whenStable();

    expect(element.querySelector('[role="alert"]')).not.toBeNull();
    expect(TestBed.inject(ShipmentStore).all()).toHaveLength(before);
  });
});
