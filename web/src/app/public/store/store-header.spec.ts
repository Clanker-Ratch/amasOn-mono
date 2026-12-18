import { TestBed } from '@angular/core/testing';
import { provideRouter } from '@angular/router';
import { CartService } from './cart.service';
import { StoreFooter } from './store-footer';
import { StoreHeader } from './store-header';

describe('Store header and footer', () => {
  beforeEach(() => TestBed.configureTestingModule({ providers: [provideRouter([])] }));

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

  it('shows the brand and a link to the catalogue in the footer', () => {
    const fixture = TestBed.createComponent(StoreFooter);
    fixture.detectChanges();
    const page = fixture.nativeElement as HTMLElement;

    expect(page.querySelector('app-brand-logo')).not.toBeNull();
    expect(page.querySelector('a')!.getAttribute('href')).toBe('/store/catalogue');
  });
});
