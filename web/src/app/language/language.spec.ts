import { languageCookie, languageOf, languageUrl } from './language';

describe('languageOf', () => {
  it('keeps the language of the build', () => {
    expect(languageOf('es')).toBe('es');
    expect(languageOf('en-US')).toBe('en');
    expect(languageOf('it')).toBe('it');
  });

  it('falls back to Spanish', () => {
    expect(languageOf('fr')).toBe('es');
  });
});

describe('languageUrl', () => {
  const at = (pathname: string, search = '', hash = '') => ({ pathname, search, hash });

  it('swaps the language prefix and keeps the rest of the address', () => {
    expect(languageUrl('en', at('/es/store/catalogue', '?q=mug', '#top'))).toBe(
      '/en/store/catalogue?q=mug#top',
    );
    expect(languageUrl('es', at('/en/'))).toBe('/es/');
    expect(languageUrl('es', at('/en'))).toBe('/es/');
    expect(languageUrl('it', at('/es/app/mail'))).toBe('/it/app/mail');
    expect(languageUrl('en', at('/it/app'))).toBe('/en/app');
  });

  it('adds the prefix when the page has none', () => {
    expect(languageUrl('en', at('/store'))).toBe('/en/store');
  });

  it('does not take a path that only starts with the letters for a prefix', () => {
    expect(languageUrl('es', at('/english-shop'))).toBe('/es/english-shop');
  });
});

describe('languageCookie', () => {
  it('lasts a year for the whole site', () => {
    expect(languageCookie('en', true)).toBe(
      'lang=en; path=/; max-age=31536000; SameSite=Lax; Secure',
    );
    expect(languageCookie('es', false)).toBe('lang=es; path=/; max-age=31536000; SameSite=Lax');
  });
});
