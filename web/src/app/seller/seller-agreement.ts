import { Component, inject, signal } from '@angular/core';
import { errorMessage, hasStatus } from '../api/api-error';
import { SellerAgreement as Agreement, SellerPanelService } from './seller-panel.service';

const STATUS: Record<Agreement['status'], string> = {
  negotiating: $localize`Being negotiated`,
  agreed: $localize`Agreed`,
  rejected: $localize`Rejected`,
  suspended: $localize`Suspended`,
  terminated: $localize`Terminated`,
};

/** The seller's agreement and its negotiation (SEL-02). */
@Component({
  selector: 'app-seller-agreement',
  templateUrl: './seller-agreement.html',
  styleUrl: './seller-panel.css',
})
export class SellerAgreement {
  private readonly panel = inject(SellerPanelService);

  protected readonly agreement = signal<Agreement | null>(null);
  /** The seller has never had an agreement. */
  protected readonly none = signal(false);
  protected readonly you = $localize`You`;
  protected readonly error = signal<string | null>(null);
  protected readonly statusText = (status: Agreement['status']) => STATUS[status];

  constructor() {
    void this.load();
  }

  private async load(): Promise<void> {
    try {
      this.agreement.set(await this.panel.agreement());
    } catch (error) {
      if (hasStatus(error, 404)) this.none.set(true);
      else
        this.error.set(errorMessage(error, $localize`Could not load your agreement. Try again.`));
    }
  }
}
