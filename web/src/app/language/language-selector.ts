import { DOCUMENT } from '@angular/common';
import { Component, LOCALE_ID, inject } from '@angular/core';
import { LANGUAGES, Language, languageCookie, languageOf, languageUrl } from './language';

/**
 * Language links of the public web. Each language is another build, so the
 * link is a full page load, not a router navigation; the click only stores
 * the choice first so that `/` opens it on the next visit.
 */
@Component({
  selector: 'app-language-selector',
  template: `
    <nav class="languages" aria-label="Language" i18n-aria-label>
      @for (language of languages; track language.code) {
        @if (language.code === current) {
          <span
            [attr.lang]="language.code"
            [attr.aria-label]="language.label"
            aria-current="true"
            >{{ language.code }}</span
          >
        } @else {
          <a
            [href]="urlFor(language.code)"
            [attr.lang]="language.code"
            [attr.hreflang]="language.code"
            [attr.aria-label]="language.label"
            [title]="language.label"
            (click)="remember(language.code)"
            >{{ language.code }}</a
          >
        }
      }
    </nav>
  `,
  styles: `
    .languages {
      display: flex;
      gap: 0.25rem;
      font-size: 0.8rem;
      text-transform: uppercase;
    }
    a,
    span {
      padding: 0.35rem 0.25rem;
      color: var(--muted);
    }
    a {
      text-decoration: none;
    }
    a:hover {
      color: var(--brand);
      text-decoration: underline;
    }
    a:focus-visible {
      outline: 2px solid var(--brand);
    }
    span {
      color: var(--text);
      font-weight: 600;
    }
  `,
})
export class LanguageSelector {
  private readonly document = inject(DOCUMENT);

  protected readonly languages = LANGUAGES;
  protected readonly current = languageOf(inject(LOCALE_ID));

  protected urlFor(language: Language): string {
    return languageUrl(language, this.document.location);
  }

  protected remember(language: Language): void {
    this.document.cookie = languageCookie(language, this.document.location.protocol === 'https:');
  }
}
