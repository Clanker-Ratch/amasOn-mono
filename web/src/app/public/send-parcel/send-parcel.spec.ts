import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { Router, provideRouter } from '@angular/router';
import { ApiError } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import { SessionUser } from '../../auth/session-user';
import { PickupPoint, PickupPointsService } from '../pickup-points/pickup-points.service';
import { PrepaidShipmentsService } from './prepaid-shipments.service';
import { SendParcel } from './send-parcel';

const CUSTOMER: SessionUser = {
  email: 'ana@example.com',
  department: null,
  is_department_head: false,
  type: 'customer',
  permissions: [],
};

const POINT: PickupPoint = {
  id: 7,
  name: 'Papelería Teatinos',
  address: 'Bulevar Louis Pasteur 25',
  postal_code: '29010',
  city: 'Málaga',
  latitude: 36.7158,
  longitude: -4.4705,
  opening_hours: null,
};

const QUOTE = { price_cents: 650, rate: { id: 1, type: 'parcel', name: 'Standard' } };

describe('SendParcel', () => {
  function setUp(user: SessionUser | null = CUSTOMER) {
    const shipments = {
      quote: vi.fn().mockResolvedValue(QUOTE),
      prepay: vi.fn().mockResolvedValue({
        tracking_code: 'AMS-000123',
        amount_cents: 650,
        pickup_point_id: 7,
        payment_url: 'https://example.test/pay',
      }),
      receipt: vi.fn(),
    };
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        { provide: AuthService, useValue: { user: signal(user) } },
        { provide: PickupPointsService, useValue: { active: async () => [POINT] } },
        { provide: PrepaidShipmentsService, useValue: shipments },
      ],
    });
    const fixture = TestBed.createComponent(SendParcel);
    const page = fixture.nativeElement as HTMLElement;
    const type = async (name: string, value: string) => {
      const field = page.querySelector<HTMLInputElement>(`[formcontrolname="${name}"]`)!;
      field.value = value;
      field.dispatchEvent(new Event('input'));
      await fixture.whenStable();
    };
    const press = async (text: string) => {
      const button = Array.from(page.querySelectorAll('button')).find((b) =>
        b.textContent!.includes(text),
      )!;
      button.click();
      await fixture.whenStable();
    };
    return { fixture, page, shipments, type, press };
  }

  async function quoted(test: ReturnType<typeof setUp>) {
    await test.fixture.whenStable();
    await test.type('weight_kg', '2.5');
    await test.type('length_cm', '30');
    await test.type('width_cm', '20');
    await test.type('height_cm', '10');
    await test.press('Calculate price');
  }

  it('asks for a customer account to anyone else', async () => {
    const { fixture, page } = setUp({ ...CUSTOMER, type: 'employee' });
    await fixture.whenStable();

    expect(page.textContent).toContain('needs a customer account');
    expect(page.querySelector('form')).toBeNull();
  });

  it('quotes the parcel in grams and shows the price', async () => {
    const test = setUp();
    await quoted(test);

    expect(test.shipments.quote).toHaveBeenCalledWith({
      type: 'parcel',
      weight_grams: 2500,
      length_cm: 30,
      width_cm: 20,
      height_cm: 10,
    });
    expect(test.page.querySelector('.price')!.textContent).toContain('Standard');
    expect(test.page.querySelector('.price')!.textContent).toContain('6.50');
  });

  it('does not ask the API for a parcel without weight', async () => {
    const test = setUp();
    await test.fixture.whenStable();
    await test.press('Calculate price');

    expect(test.shipments.quote).not.toHaveBeenCalled();
    expect(test.page.querySelector('.error')!.textContent).toContain('weight and the size');
  });

  it('explains a parcel that no rate takes', async () => {
    const test = setUp();
    test.shipments.quote.mockRejectedValue(
      new ApiError(422, 'NO_APPLICABLE_RATE', 'No active rate fits this shipment'),
    );
    await quoted(test);

    expect(test.page.querySelector('.error')!.textContent).toContain('We do not take a parcel');
    expect(test.page.querySelector('.details')).toBeNull();
  });

  it('drops the price when the parcel changes', async () => {
    const test = setUp();
    await quoted(test);
    await test.type('weight_kg', '4');

    expect(test.page.querySelector('.price')).toBeNull();
    expect(test.page.querySelector('.details')).toBeNull();
  });

  it('prepays with the pickup point and opens the receipt', async () => {
    const test = setUp();
    const navigate = vi.spyOn(TestBed.inject(Router), 'navigate').mockResolvedValue(true);
    await quoted(test);
    await test.type('sender_name', 'Ana');
    await test.type('sender_address', 'Calle Mayor 1, Málaga');
    await test.type('recipient_name', 'Luis');
    await test.type('recipient_address', 'Avenida de la Constitución 2');
    await test.type('recipient_postal_code', '41001');
    await test.type('recipient_city', 'Sevilla');
    test.page.querySelector<HTMLInputElement>('input[type="radio"]')!.click();
    await test.press('Pay');

    expect(test.shipments.prepay).toHaveBeenCalledWith(
      expect.objectContaining({
        weight_grams: 2500,
        recipient_phone: null,
        recipient_email: null,
        pickup_point_id: 7,
      }),
    );
    expect(navigate).toHaveBeenCalledWith(['/send', 'AMS-000123'], {
      state: { paymentUrl: 'https://example.test/pay' },
    });
  });

  it('does not prepay without a pickup point', async () => {
    const test = setUp();
    await quoted(test);
    await test.type('sender_name', 'Ana');
    await test.type('sender_address', 'Calle Mayor 1, Málaga');
    await test.type('recipient_name', 'Luis');
    await test.type('recipient_address', 'Avenida de la Constitución 2');
    await test.type('recipient_postal_code', '41001');
    await test.type('recipient_city', 'Sevilla');
    await test.press('Pay');

    expect(test.shipments.prepay).not.toHaveBeenCalled();
    expect(test.page.querySelector('.error')!.textContent).toContain('pick a pickup point');
  });
});
