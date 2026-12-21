import { TestBed } from '@angular/core/testing';
import { BrandLogo } from './brand-logo';

describe('BrandLogo', () => {
  async function render(inputs: { inverse?: boolean; showLabel?: boolean }) {
    const fixture = TestBed.createComponent(BrandLogo);
    for (const [name, value] of Object.entries(inputs)) {
      fixture.componentRef.setInput(name, value);
    }
    await fixture.whenStable();
    return fixture.nativeElement as HTMLElement;
  }

  it('shows the symbol and the name only by default', async () => {
    const element = await render({});

    expect(element.getAttribute('aria-label')).toBe('amaSón');
    expect(element.querySelector('img')!.getAttribute('src')).toBe('/brand/logistics-symbol.svg');
    expect(element.querySelector('.label')).toBeNull();
    expect(element.textContent!.trim()).toBe('amaSón');
  });

  it('shows the white symbol and the department on a coloured bar', async () => {
    const element = await render({ inverse: true, showLabel: true });

    expect(element.querySelector('img')!.getAttribute('src')).toBe(
      '/brand/logistics-symbol-inverse.svg',
    );
    expect(element.querySelector('.label')!.textContent).toBe('Management department');
  });
});
