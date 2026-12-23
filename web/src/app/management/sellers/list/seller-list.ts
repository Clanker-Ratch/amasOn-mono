import { Component, inject, signal, viewChild } from '@angular/core';
import { Router, RouterLink } from '@angular/router';
import { errorMessage } from '../../../api/api-error';
import {
  AGREEMENT_STATUSES,
  Agreement,
  AgreementStatus,
  SellerOption,
  SellersService,
  STATUS_LABELS,
} from '../sellers.service';
import { TermsForm } from '../terms-form/terms-form';
import { StackedTable } from '../../stacked-table/stacked-table';

/**
 * The sellers of the marketplace and their agreements (MKT-05): pending
 * negotiations first, then every agreement with its status. Opening one
 * shows its negotiation and the actions its status allows.
 */
@Component({
  selector: 'app-seller-list',
  imports: [RouterLink, TermsForm, StackedTable],
  templateUrl: './seller-list.html',
  styleUrl: '../sellers.css',
})
export class SellerList {
  protected readonly aria = {
    choose: $localize`Choose a seller`,
    loading: $localize`Loading the sellers…`,
  };

  private readonly service = inject(SellersService);
  private readonly router = inject(Router);
  private readonly termsForm = viewChild(TermsForm);

  protected readonly statuses = AGREEMENT_STATUSES;
  protected readonly labels = STATUS_LABELS;
  /** Pending negotiations are what administration acts on first. */
  protected readonly status = signal<AgreementStatus | ''>('negotiating');
  protected readonly agreements = signal<Agreement[] | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly opening = signal(false);
  protected readonly collaborator = signal('');
  protected readonly sellers = signal<SellerOption[] | null>(null);
  protected readonly openError = signal<string | null>(null);
  protected readonly saving = signal(false);

  constructor() {
    void this.load();
  }

  protected filter(status: AgreementStatus | ''): void {
    this.status.set(status);
    void this.load();
  }

  /** Shows or hides the form. The sellers are read again each time it opens. */
  protected async toggle(): Promise<void> {
    this.opening.set(!this.opening());
    if (!this.opening()) return;
    this.collaborator.set('');
    this.openError.set(null);
    this.sellers.set(null);
    try {
      this.sellers.set(await this.service.sellers());
    } catch (error) {
      this.openError.set(errorMessage(error, $localize`Could not load the sellers. Try again.`));
    }
  }

  /** Starts a negotiation with a seller and opens it. */
  protected async open(): Promise<void> {
    const id = Number(this.collaborator());
    if (!id) {
      this.openError.set($localize`Choose a seller.`);
      return;
    }
    const terms = this.termsForm()?.read();
    if (!terms) return;
    this.openError.set(null);
    this.saving.set(true);
    try {
      const agreement = await this.service.open(id, terms);
      await this.router.navigate(['/app/sellers', agreement.id]);
    } catch (error) {
      this.openError.set(
        errorMessage(error, $localize`Could not open the negotiation. Try again.`),
      );
    } finally {
      this.saving.set(false);
    }
  }

  private async load(): Promise<void> {
    this.agreements.set(null);
    this.error.set(null);
    try {
      this.agreements.set(await this.service.agreements(this.status() || undefined));
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not load the agreements. Try again.`));
      this.agreements.set([]);
    }
  }
}
