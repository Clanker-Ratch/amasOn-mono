import { Component, OnInit, input, signal } from '@angular/core';
import { Terms, termsError } from '../sellers.service';

/**
 * The terms of one proposal: commission, payout day, start date and an
 * optional comment. Used to open a negotiation and to add a proposal.
 */
@Component({
  selector: 'app-terms-form',
  template: `
    <label i18n>
      Commission %
      <input
        name="commission_pct"
        type="number"
        min="0"
        max="100"
        step="0.01"
        required
        [value]="commission()"
        (input)="commission.set($any($event.target).value)"
      />
    </label>
    <label i18n>
      Payout day
      <input
        name="payout_day"
        type="number"
        min="1"
        max="31"
        step="1"
        required
        [value]="payoutDay()"
        (input)="payoutDay.set($any($event.target).value)"
      />
    </label>
    <label i18n>
      Start date
      <input
        name="start_date"
        type="date"
        required
        [value]="startDate()"
        (input)="startDate.set($any($event.target).value)"
      />
    </label>
    <label i18n class="wide">
      Comment
      <input
        name="comment"
        maxlength="500"
        [value]="comment()"
        (input)="comment.set($any($event.target).value)"
      />
    </label>
    @if (error(); as error) {
      <p class="error wide" role="alert">{{ error }}</p>
    }
  `,
  styleUrl: '../sellers.css',
  host: { class: 'terms-form' },
})
export class TermsForm implements OnInit {
  /** Fills the fields, for example with the last proposal. */
  readonly initial = input<Pick<Terms, 'commission_pct' | 'payout_day' | 'start_date'> | null>(
    null,
  );

  protected readonly commission = signal('');
  protected readonly payoutDay = signal('');
  protected readonly startDate = signal('');
  protected readonly comment = signal('');
  protected readonly error = signal<string | null>(null);

  ngOnInit(): void {
    const initial = this.initial();
    if (!initial) return;
    this.commission.set(String(initial.commission_pct));
    this.payoutDay.set(String(initial.payout_day));
    this.startDate.set(initial.start_date);
  }

  /** The terms typed, or null after showing what is wrong. */
  read(): Terms | null {
    const terms: Terms = {
      commission_pct: this.commission() === '' ? NaN : Number(this.commission()),
      payout_day: this.payoutDay() === '' ? NaN : Number(this.payoutDay()),
      start_date: this.startDate(),
      comment: this.comment(),
    };
    const error = termsError(terms);
    this.error.set(error);
    return error ? null : terms;
  }

  /** Empties the comment after a proposal is sent; the terms stay as a base. */
  clearComment(): void {
    this.comment.set('');
  }
}
