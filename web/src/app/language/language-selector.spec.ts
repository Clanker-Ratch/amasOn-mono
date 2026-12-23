import { LOCALE_ID } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { LanguageSelector } from './language-selector';

describe('LanguageSelector', () => {
  function render(locale: string): HTMLElement {
    TestBed.configureTestingModule({ providers: [{ provide: LOCALE_ID, useValue: locale }] });
    const fixture = TestBed.createComponent(LanguageSelector);
    fixture.detectChanges();
    return fixture.nativeElement as HTMLElement;
  }

  it('marks the language of the build and links to the other ones', () => {
    const element = render('es');
    expect(element.querySelector('[aria-current]')?.getAttribute('aria-label')).toBe('Español');
    const links = [...element.querySelectorAll('a')];
    expect(links.map((link) => link.getAttribute('aria-label'))).toEqual(['English', 'Italiano']);
    expect(links[0].getAttribute('href')).toMatch(/^\/en\//);
    expect(links[1].getAttribute('href')).toMatch(/^\/it\//);
  });

  it('remembers the choice in the cookie before leaving', () => {
    const element = render('en');
    const spanish = element.querySelector<HTMLAnchorElement>('a[hreflang="es"]')!;
    // The page load itself is not part of the test.
    spanish.addEventListener('click', (event) => event.preventDefault());
    spanish.click();
    expect(document.cookie).toContain('lang=es');
  });
});
