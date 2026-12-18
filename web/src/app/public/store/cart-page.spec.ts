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

const PLACED = {
  order: { id: 5, number: 'W-ABC123', status: 'registered', total_cents: 2420 },
  shipment: { tracking_code: 'AMS-000123', amount_cents: 290 },
  shipping_cents: 351,
  total_cents: 2771,
};

describe('CartPage', () => {
  beforeEach(() => localStorage.clear());
  afterEach(() => localStorage.clear());

  async function setUp(user: SessionUser | null, place = vi.fn().mockResolvedValue(PLACED)) {
    TestBed.configureTestingModule({
      providers: [
        provideRouter([]),
        { provide: AuthService, useValue: { user: signal(user) } },
        { provide: StoreOrdersService, useValue: { place } },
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
    return { cart, fixture, page, place, press };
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
    const { page, press, place, cart } = await setUp(CUSTOMER);
    await press();

    expect(place).toHaveBeenCalledWith([{ product_id: 1, quantity: 2 }]);
    expect(cart.lines()).toEqual([]);
    expect(page.querySelector('h1')!.textContent).toBe('Order placed');
    expect(page.textContent).toContain('W-ABC123');
    expect(page.textContent).toContain('AMS-000123');
    expect(page.textContent).toContain('€3.51');
    expect(page.textContent).toContain('€27.71');
  });

  it('explains a refusal and keeps the cart', async () => {
    const refusal = new ApiError(422, 'ADDRESS_REQUIRED', 'Complete your address');
    const { page, press, cart } = await setUp(CUSTOMER, vi.fn().mockRejectedValue(refusal));
    await press();

    expect(page.querySelector('[role="alert"]')!.textContent).toContain('My account');
    expect(cart.count()).toBe(2);
  });

  it('does not let another kind of account buy', async () => {
    const { page } = await setUp({ ...CUSTOMER, type: 'employee' });

    expect(page.querySelector('main > button')).toBeNull();
    expect(page.textContent).toContain('Only a customer account can buy');
  });
});
