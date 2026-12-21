import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { AuthService } from '../../auth/auth.service';
import { CartService } from './cart.service';
import { StoreFooter } from './store-footer';
import { StoreHeader } from './store-header';

describe('Store header and footer', () => {
  let user: object | null;

  beforeEach(() => {
    user = null;
    TestBed.configureTestingModule({
      providers: [provideRouter([]), { provide: AuthService, useValue: { user: () => user } }],
    });
  });

  it.each([
    [null, '/login', 'Log in'],
    [{ type: 'customer', permissions: [] }, '/account', 'My account'],
    [{ type: 'collaborator', permissions: [] }, '/account', 'My account'],
    [{ type: 'collaborator', services: ['seller'], permissions: [] }, '/seller', 'My account'],
    [{ type: 'admin', permissions: [] }, '/app', 'My account'],
  ])('links to the login or to the view of the account', (account, url, text) => {
    user = account;
    const fixture = TestBed.createComponent(StoreHeader);
    fixture.detectChanges();
    const link = (fixture.nativeElement as HTMLElement).querySelector('a.account')!;

    expect(link.getAttribute('href')).toBe(url);
    expect(link.textContent).toBe(text);
  });

  it('links the brand to the store and the cart button shows its counter', () => {
    const fixture = TestBed.createComponent(StoreHeader);
    fixture.detectChanges();
    const page = fixture.nativeElement as HTMLElement;

    expect(page.querySelector('a.logo')!.getAttribute('href')).toBe('/store');
    expect(page.querySelector('app-brand-logo')).not.toBeNull();
    const cart = page.querySelector('a.cart')!;
    expect(cart.getAttribute('href')).toBe('/store/cart');
    expect(cart.textContent).toContain('Cart (0)');
    expect(TestBed.inject(CartService)).toBeTruthy();
  });

  it('shows the brand and the links in the footer', () => {
    const fixture = TestBed.createComponent(StoreFooter);
    fixture.detectChanges();
    const page = fixture.nativeElement as HTMLElement;

    expect(page.querySelector('app-brand-logo')).not.toBeNull();
    expect([...page.querySelectorAll('a')].map((link) => link.getAttribute('href'))).toEqual([
      '/store/catalogue',
      '/pickup-points',
      '/help',
      '/legal',
      '/privacy',
      '/cookies',
    ]);
  });
});
