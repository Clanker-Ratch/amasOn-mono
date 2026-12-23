import {
  Component,
  DestroyRef,
  ElementRef,
  Injector,
  afterNextRender,
  computed,
  inject,
  input,
  output,
  signal,
  viewChild,
} from '@angular/core';
import { errorMessage } from '../../api/api-error';
import {
  CollaboratorApplication,
  CollaboratorApplicationsService,
  CollaboratorService,
  PickupLocation,
  REASON_MAX,
} from './collaborator-applications.service';
import { StackedTable } from '../stacked-table/stacked-table';

/** A reject or revoke waiting for its reason. */
interface PendingDecision {
  readonly id: number;
  readonly action: 'reject' | 'revoke';
}

/**
 * Collaborators (COL-01): logistics approves or rejects the pending
 * applications of outside drivers and pickup points, and revokes approved
 * ones. It needs `logistics.collaborators.approve`; the API checks it again.
 * Where the pickup point list is on the same page, the approved pickup points
 * are revoked from their row there instead of from a second list here.
 */
@Component({
  selector: 'app-collaborators',
  imports: [StackedTable],
  templateUrl: './collaborators.html',
  styleUrl: './collaborators.css',
})
export class Collaborators {
  private readonly applications = inject(CollaboratorApplicationsService);
  private readonly injector = inject(Injector);
  private readonly destroyRef = inject(DestroyRef);
  private readonly reasonInput = viewChild<ElementRef<HTMLInputElement>>('reasonInput');

  /** The page also shows the pickup point list, which has their Revoke buttons. */
  readonly pointsElsewhere = input(false);
  /** A pickup point went in or out of service, so its list is out of date. */
  readonly pointsChanged = output<void>();

  protected readonly all = signal<CollaboratorApplication[]>([]);
  protected readonly loading = signal(true);
  protected readonly busy = signal(false);
  protected readonly error = signal<string | null>(null);
  protected readonly decision = signal<PendingDecision | null>(null);
  protected readonly reason = signal('');
  protected readonly reasonMax = REASON_MAX;
  protected readonly image = signal<string | null>(null);

  protected readonly pending = computed(() => this.all().filter((a) => a.status === 'pending'));
  protected readonly drivers = computed(() => this.approved('driver'));
  protected readonly pickupPoints = computed(() => this.approved('pickup_point'));
  protected readonly groups = computed(() => [
    { title: $localize`Drivers`, css: 'drivers', rows: this.drivers() },
    ...(this.pointsElsewhere()
      ? []
      : [{ title: $localize`Pickup points`, css: 'pickup-points', rows: this.pickupPoints() }]),
  ]);

  constructor() {
    this.destroyRef.onDestroy(() => this.closeImage());
    void this.load();
  }

  protected async viewImage(id: number): Promise<void> {
    this.busy.set(true);
    this.error.set(null);
    this.closeImage();
    try {
      const blob = await this.applications.idImage(id);
      if (!this.destroyRef.destroyed) this.image.set(URL.createObjectURL(blob));
    } catch (error) {
      this.error.set(errorMessage(error, $localize`Could not open the tax ID image.`));
    } finally {
      this.busy.set(false);
    }
  }

  protected closeImage(): void {
    const url = this.image();
    if (url !== null) URL.revokeObjectURL(url);
    this.image.set(null);
  }

  protected serviceLabel(service: CollaboratorService): string {
    return service === 'driver' ? $localize`Driver` : $localize`Pickup point`;
  }

  protected locationOf(location: PickupLocation): string {
    return `${location.address}, ${location.postal_code} ${location.city}`;
  }

  /** Whether the collaborator is approved as a pickup point, so it can be revoked. */
  isApprovedPoint(collaboratorId: number): boolean {
    return this.pickupPoints().some((a) => a.collaborator_id === collaboratorId);
  }

  /** Asks for the reason to revoke the collaborator of a pickup point's row. */
  revokePointOf(collaboratorId: number): void {
    const application = this.pickupPoints().find((a) => a.collaborator_id === collaboratorId);
    if (!application) return;
    this.ask(application.id, 'revoke');
    // The reason form is at the top of the page, far from the row that was clicked.
    afterNextRender(
      () => {
        const field = this.reasonInput()?.nativeElement;
        field?.scrollIntoView?.({ block: 'center' });
        field?.focus();
      },
      { injector: this.injector },
    );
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
      if (updated.service === 'pickup_point') this.pointsChanged.emit();
      return true;
    } catch (error) {
      this.error.set(errorMessage(error, fallback));
      return false;
    } finally {
      this.busy.set(false);
    }
  }
}
