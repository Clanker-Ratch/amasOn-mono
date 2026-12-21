import { signal } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { Router, provideRouter } from '@angular/router';
import { ApiError } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import { SessionUser } from '../../auth/session-user';
import { CartPage } from './cart-page';
import { CartService } from './cart.service';
import { StoreOrdersService } from './store-orders.service';

const CUSTOMER: SessionUser = {
  email: 'ana@example.com',
  department: null,
  is_department_head: false,
  type: 'customer',
  permissions: [],
};

const COMPLETE = {
  address: 'Calle Mayor 1',
  postal_code: '29001',
  city: 'Málaga',
  complete: true,
};
const MISSING = { address: 'Calle Mayor 1', postal_code: null, city: null, complete: false };

const PLACED = {
  order: { id: 5, number: 'W-ABC123', status: 'registered', total_cents: 2420 },
  shipment: { tracking_code: 'AMS-000123', amount_cents: 290 },
  shipping_cents: 351,
  total_cents: 2771,
};

describe('CartPage', () => {
  beforeEach(() => localStorage.clear());
  afterEach(() => localStorage.clear());

  async function setUp(
    user: SessionUser | null,
    place = vi.fn().mockResolvedValue(PLACED),
    stored: object = COMPLETE,
  ) {
    const address = vi.fn().mockResolvedValue(stored);
    const saveAddress = vi.fn().mockResolvedValue(COMPLETE);
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        { provide: AuthService, useValue: { user: signal(user) } },
        { provide: StoreOrdersService, useValue: { place, address, saveAddress } },
      ],
    });
    const cart = TestBed.inject(CartService);
    cart.add({ id: 1, name: 'Mug', price_cents: 1000, vat_rate: 21 }, 2);
    const fixture = TestBed.createComponent(CartPage);
    const page = fixture.nativeElement as HTMLElement;
    await fixture.whenStable();
    fixture.detectChanges();
    const press = async () => {
      page.querySelector<HTMLButtonElement>('main > button')!.click();
      await fixture.whenStable();
      fixture.detectChanges();
    };
    await fixture.whenStable();
    fixture.detectChanges();
    const type = async (name: string, value: string) => {
      const input = page.querySelector<HTMLInputElement>(`input[formControlName="${name}"]`)!;
      input.value = value;
      input.dispatchEvent(new Event('input'));
      await fixture.whenStable();
    };
    return { cart, fixture, page, place, press, saveAddress, type };
  }

  it('shows the lines and the total with VAT', async () => {
    const { page } = await setUp(null);

    expect(page.textContent).toContain('Mug');
    expect(page.querySelector('p.total')!.textContent).toContain('€24.20');
  });

  it('sends a visitor to log in and back to the cart', async () => {
    const { page, press, place } = await setUp(null);
    const navigate = vi.spyOn(TestBed.inject(Router), 'navigate').mockResolvedValue(true);

    expect(page.querySelector('main > button')!.textContent).toContain('Log in');
    await press();

    expect(navigate).toHaveBeenCalledWith(['/login'], {
      queryParams: { returnUrl: '/store/cart' },
    });
    expect(place).not.toHaveBeenCalled();
  });

  it('places the order of a customer and empties the cart', async () => {
    const { page, press, place, cart, saveAddress } = await setUp(CUSTOMER);
    const navigate = vi.spyOn(TestBed.inject(Router), 'navigate').mockResolvedValue(true);
    expect(page.querySelector('fieldset.address')).toBeNull();
    await press();

    expect(saveAddress).not.toHaveBeenCalled();
    expect(place).toHaveBeenCalledWith([{ product_id: 1, quantity: 2 }]);
    expect(cart.lines()).toEqual([]);
    expect(navigate).toHaveBeenCalledWith(['/store/orders', 5], { state: { placed: PLACED } });
  });

  it('asks for a missing address on pressing the button, saves it and then places the order', async () => {
    const { page, press, place, saveAddress, type } = await setUp(CUSTOMER, undefined, MISSING);
    const navigate = vi.spyOn(TestBed.inject(Router), 'navigate').mockResolvedValue(true);
    const field = (name: string) =>
      page.querySelector<HTMLInputElement>(`input[formControlName="${name}"]`)!;

    expect(page.querySelector('fieldset.address')).toBeNull();
    await press();
    expect(place).not.toHaveBeenCalled();
    expect(page.querySelector('fieldset.address')).not.toBeNull();
    expect(field('address').value).toBe('Calle Mayor 1');
    await press();
    expect(page.querySelector('[role="alert"]')!.textContent).toContain('postal code');
    expect(saveAddress).not.toHaveBeenCalled();

    await type('postal_code', ' 29001 ');
    await type('city', 'Málaga');
    await press();

    expect(saveAddress).toHaveBeenCalledWith({
      address: 'Calle Mayor 1',
      postal_code: '29001',
      city: 'Málaga',
    });
    expect(place).toHaveBeenCalledOnce();
    expect(navigate).toHaveBeenCalledWith(['/store/orders', 5], { state: { placed: PLACED } });
  });

  it('opens the address form when the order is refused for it, and keeps the cart', async () => {
    const refusal = new ApiError(422, 'ADDRESS_REQUIRED', 'Complete your address');
    const { page, press, cart } = await setUp(CUSTOMER, vi.fn().mockRejectedValue(refusal));
    await press();

    expect(page.querySelector('[role="alert"]')!.textContent).toContain('address');
    expect(page.querySelector('fieldset.address')).not.toBeNull();
    expect(cart.count()).toBe(2);
  });

  it('does not ask a visitor for an address', async () => {
    const { page } = await setUp(null, undefined, MISSING);

    expect(page.querySelector('fieldset.address')).toBeNull();
  });

  it('does not let another kind of account buy', async () => {
    const { page } = await setUp({ ...CUSTOMER, type: 'employee' });

    expect(page.querySelector('main > button')).toBeNull();
    expect(page.textContent).toContain('Only a customer account can buy');
  });
});
