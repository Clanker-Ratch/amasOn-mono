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
          <strong [attr.lang]="language.code" aria-current="true">{{ language.label }}</strong>
        } @else {
          <a
            [href]="urlFor(language.code)"
            [attr.lang]="language.code"
            [attr.hreflang]="language.code"
            (click)="remember(language.code)"
            >{{ language.label }}</a
          >
        }
      }
    </nav>
  `,
  styles: `
    .languages {
      display: flex;
      justify-content: flex-end;
      gap: 0.35rem;
      font-size: 0.9rem;
    }
    a,
    strong {
      padding: 0.3rem 0.7rem;
      border: 1px solid var(--brand);
      border-radius: 999px;
      line-height: 1.2;
    }
    a {
      color: var(--brand);
      text-decoration: none;
    }
    a:hover {
      background: var(--brand-light);
    }
    a:focus-visible {
      outline: 3px solid var(--accent);
      outline-offset: 2px;
    }
    strong {
      background: var(--brand);
      color: #fff;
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
