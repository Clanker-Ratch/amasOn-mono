import { TestBed } from '@angular/core/testing';
import { CartProduct, CartService, MAX_QUANTITY } from './cart.service';

const MUG: CartProduct = { id: 1, name: 'Mug', price_cents: 1000, vat_rate: 21 };
const BOOK: CartProduct = { id: 2, name: 'Book', price_cents: 500, vat_rate: 4 };

describe('CartService', () => {
  beforeEach(() => localStorage.clear());
  afterEach(() => localStorage.clear());

  function cart(): CartService {
    TestBed.resetTestingModule();
    return TestBed.inject(CartService);
  }

  it('adds products, adds up repeated ones and totals with VAT', () => {
    const service = cart();
    service.add(MUG);
    service.add(MUG, 2);
    service.add(BOOK);

    expect(service.lines().map((line) => [line.product.id, line.quantity])).toEqual([
      [1, 3],
      [2, 1],
    ]);
    expect(service.count()).toBe(4);
    expect(service.total()).toBe(3 * 1210 + 520);
  });

  it('changes and removes lines', () => {
    const service = cart();
    service.add(MUG);
    service.add(BOOK);
    service.setQuantity(MUG, 4);
    expect(service.lines()[0].quantity).toBe(4);
    service.setQuantity(MUG, 0);
    expect(service.lines().map((line) => line.product.id)).toEqual([2]);
    service.setQuantity(BOOK, MAX_QUANTITY + 5);
    expect(service.lines()[0].quantity).toBe(MAX_QUANTITY);
    service.remove(2);
    expect(service.lines()).toEqual([]);
  });

  it('keeps the cart after a reload and only the product fields it needs', () => {
    cart().add({ ...MUG, seller: 'Barro Fino' } as CartProduct, 2);

    const reloaded = cart();
    expect(reloaded.lines()).toEqual([{ product: MUG, quantity: 2 }]);
    reloaded.clear();
    expect(cart().lines()).toEqual([]);
  });

  it('ignores a damaged saved cart', () => {
    localStorage.setItem(
      'amason.cart',
      JSON.stringify([
        { product: MUG, quantity: 0 },
        { product: { id: 'x' }, quantity: 1 },
        'junk',
      ]),
    );
    expect(cart().lines()).toEqual([]);
    localStorage.setItem('amason.cart', '{not json');
    expect(cart().lines()).toEqual([]);
  });
});
