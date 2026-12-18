import { Component, computed, inject, signal } from '@angular/core';
import { NonNullableFormBuilder, ReactiveFormsModule, Validators } from '@angular/forms';
import { ApiError, errorMessage } from '../../api/api-error';
import { AuthService } from '../../auth/auth.service';
import { ApplicationStatus } from '../../management/collaborators/collaborator-applications.service';
import {
  ApplicantService,
  CollaboratorDetails,
  CollaboratorType,
  MyApplicationList,
  MyApplicationsService,
} from './my-applications.service';

const SERVICE_LABELS: Record<ApplicantService, string> = {
  driver: 'Driver',
  pickup_point: 'Pickup point',
  seller: 'Seller',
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
  SELLER_APPLICATIONS_UNAVAILABLE:
    'Seller applications are temporarily unavailable. Try again later or contact amaSón.',
};

/**
 * "Become a collaborator" (PUB-09): a customer applies to be a driver or a
 * pickup point or seller and sees the status of their applications. The first
 * application also registers the person or company as a collaborator, so it
 * carries their details; later ones only name the service.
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

  protected readonly applicationList = signal<MyApplicationList | null>(null);
  protected readonly mine = computed(() => this.applicationList()?.applications ?? null);
  protected readonly offer = signal<ApplicantService | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly sent = signal<string | null>(null);
  protected readonly busy = signal(false);

  /** The saved details of a customer who is already a collaborator. */
  protected readonly saved = signal<CollaboratorDetails | null>(null);
  protected readonly confirmed = signal(false);

  protected readonly needsDetails = computed(
    () => this.applicationList()?.hasCollaborator === false,
  );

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
  protected isOpen(service: ApplicantService): boolean {
    return (this.mine() ?? []).some(
      (a) => a.service === service && (a.status === 'pending' || a.status === 'approved'),
    );
  }

  protected choose(offer: ApplicantService): void {
    this.offer.set(offer);
    this.error.set(null);
    this.sent.set(null);
    this.confirmed.set(false);
    if (this.applicationList()?.hasCollaborator) void this.loadSaved();
  }

  protected async submit(): Promise<void> {
    const service = this.offer();
    if (service === null || this.applicationList() === null || this.busy()) return;
    if (this.needsDetails() && this.details.invalid) {
      this.details.markAllAsTouched();
      this.error.set('Fill in the fields marked in red.');
      return;
    }
    // A returning collaborator confirms the saved details before anything is sent.
    if (!this.needsDetails() && !this.confirmed()) {
      this.error.set('Confirm that your details are correct.');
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
          (service === 'seller' ? 'Administration will review it.' : 'Logistics will review it.'),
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

  protected addressOf(details: CollaboratorDetails): string {
    return [details.address, details.postal_code, details.city].filter(Boolean).join(', ');
  }

  private async loadSaved(): Promise<void> {
    if (this.saved() !== null) return;
    try {
      this.saved.set(await this.applications.details());
    } catch (error) {
      this.error.set(errorMessage(error, 'Could not load your details. Try again.'));
    }
  }

  private async load(): Promise<void> {
    try {
      this.applicationList.set(await this.applications.mine());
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
