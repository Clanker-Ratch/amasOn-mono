import { Component, computed, inject, signal } from '@angular/core';
import { NonNullableFormBuilder, ReactiveFormsModule, Validators } from '@angular/forms';
import { ApiError, errorMessage } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import {
  ApplicationStatus,
  CollaboratorApplication,
  CollaboratorService,
} from '../../management/collaborators/collaborator-applications.service';
import { CollaboratorType, MyApplicationsService } from './my-applications.service';

/** What a customer can apply for; `seller` waits for the database. */
export type Offer = CollaboratorService | 'seller';

const SERVICE_LABELS: Record<CollaboratorService, string> = {
  driver: 'Driver',
  pickup_point: 'Pickup point',
};

const STATUS_LABELS: Record<ApplicationStatus, string> = {
  pending: 'Pending review',
  approved: 'Approved',
  rejected: 'Rejected',
  revoked: 'Revoked',
};

// Our words for the API's conflicts; anything else shows the API's message.
const CONFLICTS: Record<string, string> = {
  APPLICATION_ALREADY_OPEN: 'You already have a pending or approved application for this service.',
  TAX_ID_TAKEN: 'Another collaborator is already registered with this tax ID.',
  COLLABORATOR_INACTIVE: 'Your collaborator account is deactivated. Contact amaSón.',
};

/**
 * "Become a collaborator" (PUB-09): a customer applies to be a driver or a
 * pickup point and sees the status of their applications. The first
 * application also registers the person or company as a collaborator, so it
 * carries their details; later ones only name the service. Seller
 * applications wait for the database team (no table for them yet).
 */
@Component({
  selector: 'app-become-collaborator',
  imports: [ReactiveFormsModule],
  templateUrl: './become-collaborator.html',
  styleUrl: './become-collaborator.css',
  host: { class: 'brand-store' },
})
export class BecomeCollaborator {
  private readonly applications = inject(MyApplicationsService);
  private readonly fb = inject(NonNullableFormBuilder);
  private readonly auth = inject(AuthService);

  protected readonly isCustomer = computed(() => this.auth.user()?.type === 'customer');

  protected readonly mine = signal<CollaboratorApplication[] | null>(null);
  protected readonly offer = signal<Offer | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly sent = signal<string | null>(null);
  protected readonly busy = signal(false);

  /** Anyone with an application is a collaborator already: the API refuses new details. */
  protected readonly needsDetails = computed(() => this.mine()?.length === 0);

  // Limits of the collaborator table, which the API checks again.
  protected readonly details = this.fb.group({
    type: ['individual' as CollaboratorType],
    tax_id: ['', [Validators.required, Validators.pattern(/^[A-Za-z0-9\s-]{1,20}$/)]],
    legal_name: ['', [Validators.required, Validators.maxLength(150)]],
    trade_name: ['', Validators.maxLength(150)],
    email: ['', [Validators.email, Validators.maxLength(150)]],
    phone: ['', Validators.maxLength(20)],
    address: ['', Validators.maxLength(200)],
    postal_code: ['', Validators.pattern(/^\d{5}$/)],
    city: ['', Validators.maxLength(80)],
  });

  protected readonly serviceLabels = SERVICE_LABELS;
  protected readonly statusLabels = STATUS_LABELS;

  constructor() {
    if (this.isCustomer()) void this.load();
  }

  /** Whether the customer already has a pending or approved application for the service. */
  protected isOpen(service: CollaboratorService): boolean {
    return (this.mine() ?? []).some(
      (a) => a.service === service && (a.status === 'pending' || a.status === 'approved'),
    );
  }

  protected choose(offer: Offer): void {
    this.offer.set(offer);
    this.error.set(null);
    this.sent.set(null);
  }

  protected async submit(): Promise<void> {
    const service = this.offer();
    if (service === null || service === 'seller') return;
    if (this.needsDetails() && this.details.invalid) {
      this.details.markAllAsTouched();
      this.error.set('Fill in the fields marked in red.');
      return;
    }
    this.busy.set(true);
    this.error.set(null);
    try {
      await this.applications.apply(
        this.needsDetails() ? { service, collaborator: this.detailsValue() } : { service },
      );
      this.sent.set(
        `Your application to be a ${SERVICE_LABELS[service].toLowerCase()} was sent. ` +
          'Logistics will review it.',
      );
      this.offer.set(null);
      await this.load();
    } catch (error) {
      const known = error instanceof ApiError ? CONFLICTS[error.code] : undefined;
      this.error.set(known ?? errorMessage(error, 'Something went wrong. Try again.'));
    } finally {
      this.busy.set(false);
    }
  }

  private async load(): Promise<void> {
    try {
      this.mine.set(await this.applications.mine());
    } catch (error) {
      this.error.set(errorMessage(error, 'Could not load your applications. Reload the page.'));
    }
  }

  private detailsValue() {
    const value = this.details.getRawValue();
    const optional = (text: string) => text.trim() || null;
    return {
      type: value.type,
      tax_id: value.tax_id.trim(),
      legal_name: value.legal_name.trim(),
      trade_name: optional(value.trade_name),
      email: optional(value.email),
      phone: optional(value.phone),
      address: optional(value.address),
      postal_code: optional(value.postal_code),
      city: optional(value.city),
    };
  }
}
