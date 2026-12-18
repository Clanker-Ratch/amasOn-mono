import { TestBed } from '@angular/core/testing';
import { BrandLogo, Brand } from './brand-logo';

describe('BrandLogo', () => {
  async function render(inputs: {
    brand?: Brand;
    inverse?: boolean;
    showLabel?: boolean;
    general?: boolean;
  }) {
    const fixture = TestBed.createComponent(BrandLogo);
    for (const [name, value] of Object.entries(inputs)) {
      fixture.componentRef.setInput(name, value);
    }
    await fixture.whenStable();
    return fixture.nativeElement as HTMLElement;
  }

  it('shows the logistics brand by default', async () => {
    const element = await render({});

    expect(element.getAttribute('aria-label')).toBe('amaSón Logistics');
    expect(element.querySelector('img')!.getAttribute('src')).toBe('/brand/logistics-symbol.svg');
    expect(element.querySelector('.label')!.textContent).toBe('Logistics');
  });

  it('shows the store brand with its white symbol on a coloured bar', async () => {
    const element = await render({ brand: 'store', inverse: true });

    expect(element.getAttribute('aria-label')).toBe('amaSón store');
    expect(element.querySelector('img')!.getAttribute('src')).toBe(
      '/brand/store-symbol-inverse.svg',
    );
  });

  it('shows only the name for the general brand', async () => {
    const element = await render({ general: true });

    expect(element.getAttribute('aria-label')).toBe('amaSón');
    expect(element.querySelector('.label')).toBeNull();
  });

  it('can hide the label under the name', async () => {
    const element = await render({ showLabel: false });

    expect(element.querySelector('.label')).toBeNull();
    expect(element.textContent!.trim()).toBe('amaSón');
  });
});
