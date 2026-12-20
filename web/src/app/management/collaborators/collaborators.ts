import { Component, computed, inject, signal } from '@angular/core';
import { errorMessage } from '../../api/api-error';
import {
  CollaboratorApplication,
  CollaboratorApplicationsService,
  CollaboratorService,
  REASON_MAX,
} from './collaborator-applications.service';

/** A reject or revoke waiting for its reason. */
interface PendingDecision {
  readonly id: number;
  readonly action: 'reject' | 'revoke';
}

/**
 * Collaborators (COL-01): logistics approves or rejects the pending
 * applications of outside drivers and pickup points, and revokes approved
 * ones. It needs `logistics.collaborators.approve`; the API checks it again.
 */
@Component({
  selector: 'app-collaborators',
  templateUrl: './collaborators.html',
  styleUrl: './collaborators.css',
})
export class Collaborators {
  private readonly applications = inject(CollaboratorApplicationsService);

  protected readonly driversTitle = $localize`Drivers`;
  protected readonly pickupPointsTitle = $localize`Pickup points`;
  protected readonly all = signal<CollaboratorApplication[]>([]);
  protected readonly loading = signal(true);
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly decision = signal<PendingDecision | null>(null);
  protected readonly reason = signal('');
  protected readonly reasonMax = REASON_MAX;

  protected readonly pending = computed(() => this.all().filter((a) => a.status === 'pending'));
  protected readonly drivers = computed(() => this.approved('driver'));
  protected readonly pickupPoints = computed(() => this.approved('pickup_point'));

  constructor() {
    void this.load();
  }

  protected serviceLabel(service: CollaboratorService): string {
    return service === 'driver' ? $localize`Driver` : $localize`Pickup point`;
  }

  protected async approve(id: number): Promise<void> {
    await this.run(
      () => this.applications.approve(id),
      $localize`Could not approve the application.`,
    );
  }

  protected ask(id: number, action: PendingDecision['action']): void {
    this.decision.set({ id, action });
    this.reason.set('');
    this.error.set(null);
  }

  protected cancel(): void {
    this.decision.set(null);
  }

  protected async confirm(): Promise<void> {
    const decision = this.decision();
    const reason = this.reason().trim();
    if (!decision) return;
    if (!reason) {
      this.error.set($localize`Write a reason.`);
      return;
    }
    const done =
      decision.action === 'reject'
        ? await this.run(
            () => this.applications.reject(decision.id, reason),
            $localize`Could not reject the application.`,
          )
        : await this.run(
            () => this.applications.revoke(decision.id, reason),
            $localize`Could not revoke the collaborator.`,
          );
    if (done) this.decision.set(null);
  }

  private approved(service: CollaboratorService): CollaboratorApplication[] {
    return this.all().filter((a) => a.status === 'approved' && a.service === service);
  }

  private async load(): Promise<void> {
    this.loading.set(true);
    try {
      this.all.set(await this.applications.list());
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not load the applications. Try again.`));
    } finally {
      this.loading.set(false);
    }
  }

  /** Sends one decision and puts the answer in place of the old row. */
  private async run(
    call: () => Promise<CollaboratorApplication>,
    fallback: string,
  ): Promise<boolean> {
    this.busy.set(true);
    this.error.set(null);
    try {
      const updated = await call();
      this.all.update((rows) => rows.map((row) => (row.id === updated.id ? updated : row)));
      return true;
    } catch (error) {
      this.error.set(errorMessage(error, fallback));
      return false;
    } finally {
      this.busy.set(false);
    }
  }
}
