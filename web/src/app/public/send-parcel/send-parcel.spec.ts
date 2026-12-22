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

const OTHER_POINT: PickupPoint = {
  ...POINT,
  id: 8,
  name: 'Kiosco El Palo',
  address: 'Avenida Salvador Allende 150',
  postal_code: '29018',
};

const QUOTE = { price_cents: 650, rate: { id: 1, type: 'parcel', name: 'Standard' } };

describe('SendParcel', () => {
  function setUp(user: SessionUser | null = CUSTOMER) {
    const shipments = {
      quote: vi.fn().mockResolvedValue(QUOTE),
      prepay: vi.fn().mockResolvedValue({
        tracking_code: 'AMS-000123',
        amount_cents: 650,
        payment_url: 'https://example.test/pay',
      }),
      receipt: vi.fn(),
    };
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        { provide: AuthService, useValue: { user: signal(user) } },
        { provide: PickupPointsService, useValue: { active: async () => [POINT, OTHER_POINT] } },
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
    const choose = async (name: string, value: string) => {
      page
        .querySelector<HTMLInputElement>(`[formcontrolname="${name}"][value="${value}"]`)!
        .click();
      await fixture.whenStable();
    };
    /** The lists of points on the page: the drop-off one first when both are shown. */
    const list = (index: number) =>
      Array.from(page.querySelectorAll('.points')[index].querySelectorAll('.point'));
    const nameOf = (point: Element) => point.querySelector('strong')!.textContent!.trim();
    const pointsOf = (index: number) => list(index).map(nameOf);
    const pickPoint = async (index: number, name: string) => {
      list(index)
        .find((point) => nameOf(point) === name)!
        .querySelector('input')!
        .click();
      await fixture.whenStable();
    };
    return { fixture, page, shipments, type, press, choose, pointsOf, pickPoint };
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

  async function senderAndRecipient(test: ReturnType<typeof setUp>) {
    await quoted(test);
    await test.type('sender_name', 'Ana');
    await test.type('sender_address', 'Calle Mayor 1');
    await test.type('sender_postal_code', '29005');
    await test.type('sender_city', 'Málaga');
    await test.type('recipient_name', 'Luis');
  }

  async function recipientAddress(test: ReturnType<typeof setUp>) {
    await test.type('recipient_address', 'Avenida de la Constitución 2');
    await test.type('recipient_postal_code', '41001');
    await test.type('recipient_city', 'Sevilla');
  }

  it('prepays a parcel collected at the sender and opens the receipt', async () => {
    const test = setUp();
    const navigate = vi.spyOn(TestBed.inject(Router), 'navigate').mockResolvedValue(true);
    await senderAndRecipient(test);
    await recipientAddress(test);
    await test.press('Pay');

    // The API refuses unknown fields, so the whole request is compared.
    expect(test.shipments.prepay).toHaveBeenCalledWith({
      type: 'parcel',
      weight_grams: 2500,
      length_cm: 30,
      width_cm: 20,
      height_cm: 10,
      sender_name: 'Ana',
      sender_address: 'Calle Mayor 1',
      sender_postal_code: '29005',
      sender_city: 'Málaga',
      collect_at_sender: true,
      drop_off_point_id: null,
      delivery_point_id: null,
      recipient_name: 'Luis',
      recipient_phone: null,
      recipient_email: null,
      recipient_address: 'Avenida de la Constitución 2',
      recipient_postal_code: '41001',
      recipient_city: 'Sevilla',
    });
    expect(navigate).toHaveBeenCalledWith(['/send', 'AMS-000123'], {
      state: { paymentUrl: 'https://example.test/pay' },
    });
  });

  it('prepays a parcel dropped at one point and delivered to another', async () => {
    const test = setUp();
    vi.spyOn(TestBed.inject(Router), 'navigate').mockResolvedValue(true);
    await senderAndRecipient(test);
    await test.choose('collection', 'point');
    await test.pickPoint(0, 'Papelería Teatinos');
    await test.choose('delivery', 'point');

    expect(test.page.querySelector('[formcontrolname="recipient_address"]')).toBeNull();
    // Never delivered back to the point where it is dropped off.
    expect(test.pointsOf(1)).toEqual(['Kiosco El Palo']);
    await test.pickPoint(1, 'Kiosco El Palo');
    await test.press('Pay');

    expect(test.shipments.prepay).toHaveBeenCalledWith(
      expect.objectContaining({
        collect_at_sender: false,
        drop_off_point_id: 7,
        delivery_point_id: 8,
        recipient_address: 'Avenida Salvador Allende 150',
        recipient_postal_code: '29018',
        recipient_city: 'Málaga',
      }),
    );
  });

  it('asks for the delivery point again when the parcel is dropped at that one', async () => {
    const test = setUp();
    await senderAndRecipient(test);
    await test.choose('delivery', 'point');
    await test.pickPoint(0, 'Papelería Teatinos');
    await test.choose('collection', 'point');
    await test.pickPoint(0, 'Papelería Teatinos');
    await test.press('Pay');

    expect(test.shipments.prepay).not.toHaveBeenCalled();
    expect(test.page.querySelector('.error')!.textContent).toContain('pick the pickup points');
  });

  it('does not prepay without the drop-off point', async () => {
    const test = setUp();
    await senderAndRecipient(test);
    await recipientAddress(test);
    await test.choose('collection', 'point');
    await test.press('Pay');

    expect(test.shipments.prepay).not.toHaveBeenCalled();
    expect(test.page.querySelector('.error')!.textContent).toContain('pick the pickup points');
  });
});
