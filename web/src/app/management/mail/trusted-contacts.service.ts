/**
 * Trusted contacts (COM-02): the external customers and suppliers employees
 * may write to. In the shape of `trusted_contact` in `docs/data-model.md` and
 * the `/api/v1/trusted-contacts` routes in `docs/specification.md`.
 * Components depend on this class only; `app.config.ts` decides which
 * implementation runs.
 */
export abstract class TrustedContactsService {
  /** Every contact, with any status, sorted by name. */
  abstract list(): Promise<TrustedContact[]>;

  /**
   * Approves or rejects a pending request (`PATCH /trusted-contacts/{id}`).
   * Only a manager may do it; the API checks it again.
   */
  abstract review(id: number, status: 'approved' | 'rejected'): Promise<void>;
}

export type TrustedContactStatus = 'pending' | 'approved' | 'rejected';

export interface TrustedContact {
  readonly id: number;
  readonly email: string;
  readonly name: string;
  /** Every contact belongs to a customer or a supplier. */
  readonly company: { readonly kind: 'customer' | 'supplier'; readonly name: string };
  readonly status: TrustedContactStatus;
}

/** Permission to approve or reject contact requests. */
export const REVIEW_CONTACTS_PERMISSION = 'trusted-contacts.review';
