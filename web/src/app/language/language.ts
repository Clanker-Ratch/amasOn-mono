/**
 * Languages of the web (ADR 0009): each one is a compiled build served
 * under its own path prefix, and the visitor's choice is kept in a cookie that
 * the web server reads on later visits to `/`.
 */
export const LANGUAGES = [
  { code: 'es', label: 'Español' },
  { code: 'en', label: 'English' },
  { code: 'it', label: 'Italiano' },
] as const;

export type Language = (typeof LANGUAGES)[number]['code'];

/** Read by the web server (web/Caddyfile) and by the /track page. */
export const LANGUAGE_COOKIE = 'lang';

const ONE_YEAR_SECONDS = 365 * 24 * 60 * 60;

/** The language of a locale id such as `en-US`; Spanish when it is not one of ours. */
export function languageOf(locale: string): Language {
  const code = locale.toLowerCase().split('-')[0];
  return LANGUAGES.some((language) => language.code === code) ? (code as Language) : 'es';
}

/**
 * The same page in another language: the `/es/`, `/en/` or `/it/` prefix of the path
 * is swapped, or added when the page has none (the development server).
 */
export function languageUrl(
  language: Language,
  location: Pick<Location, 'pathname' | 'search' | 'hash'>,
): string {
  const path = location.pathname.replace(/^\/(es|en|it)(?=\/|$)/, '') || '/';
  return `/${language}${path}${location.search}${location.hash}`;
}

/** The cookie that remembers the choice, readable by the server and by /track. */
export function languageCookie(language: Language, secure: boolean): string {
  const attributes = [`path=/`, `max-age=${ONE_YEAR_SECONDS}`, 'SameSite=Lax'];
  if (secure) attributes.push('Secure');
  return `${LANGUAGE_COOKIE}=${language}; ${attributes.join('; ')}`;
}
