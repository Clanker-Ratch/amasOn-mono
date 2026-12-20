import {
  Component,
  DestroyRef,
  ElementRef,
  afterNextRender,
  computed,
  effect,
  inject,
  signal,
  viewChild,
} from '@angular/core';
import * as L from 'leaflet';
import { Alert, AlertsService } from '../alerts/alerts.service';
import { RouteDeviation, TrackingService, VehiclePosition } from './tracking.service';

/** Málaga, where the vans start. */
const INITIAL_CENTER: L.LatLngTuple = [36.72, -4.42];
const INITIAL_ZOOM = 13;

/**
 * Cancellations reach the panel as alerts (NOT-01), not on `/ws/tracking`, so
 * the list is read again this often while the map is open.
 */
export const CANCELLATIONS_REFRESH_MS = 30_000;

// Leaflet needs literal colours: these are --logistics and --danger from styles.css.
const VEHICLE_COLOR = '#0d6e6e';
const DEVIATED_COLOR = '#b3261e';

const timeFormat = new Intl.DateTimeFormat('en-GB', {
  timeStyle: 'medium',
  timeZone: 'Europe/Madrid',
});

/**
 * Live map of the fleet for logistics (TRK-01), with the deviation alarms on
 * the map and the urgent cancellations received beside it (TRK-04).
 */
@Component({
  selector: 'app-tracking-map',
  providers: [TrackingService],
  template: `
    <h1 i18n>Live map</h1>
    <p class="hint" role="status">{{ statusText() }}</p>
    <div class="layout">
      <div #map class="map"></div>
      <aside class="panel">
        <section aria-labelledby="deviations-title">
          <h2 i18n id="deviations-title">Deviation alerts</h2>
          @if (deviations().length === 0) {
            <p i18n class="hint">No vehicle has left its route since the map opened.</p>
          } @else {
            <ul class="alerts">
              @for (deviation of deviations(); track $index) {
                <li i18n class="deviation">
                  <strong>{{ deviation.vehicle }}</strong> is
                  {{ distance(deviation.distance_m) }} off route {{ deviation.route_id }} (limit
                  {{ distance(deviation.threshold_m) }})
                  <time [attr.datetime]="deviation.timestamp">{{ time(deviation.timestamp) }}</time>
                </li>
              }
            </ul>
          }
        </section>
        <section aria-labelledby="cancellations-title">
          <h2 i18n id="cancellations-title">Urgent cancellations</h2>
          @if (cancellationsError()) {
            <p i18n class="error" role="alert">Could not load the cancellations. Retrying…</p>
          }
          @if (cancellations().length === 0) {
            <p i18n class="hint">No shipment has been cancelled while out for delivery.</p>
          } @else {
            <ul class="alerts">
              @for (alert of cancellations(); track alert.id) {
                <li class="cancellation" [class.unread]="!alert.is_read">
                  {{ alert.message }}
                  <time [attr.datetime]="alert.created_at">{{ time(alert.created_at) }}</time>
                </li>
              }
            </ul>
          }
        </section>
      </aside>
    </div>
  `,
  styles: `
    .layout {
      display: grid;
      grid-template-columns: minmax(0, 1fr) 320px;
      gap: 16px;
    }
    @media (max-width: 900px) {
      .layout {
        grid-template-columns: 1fr;
      }
    }
    .map {
      height: 70vh;
      min-height: 320px;
      border: 1px solid var(--border);
      border-radius: 10px;
    }
    .panel {
      max-height: 70vh;
      overflow-y: auto;
    }
    h2 {
      font-size: 1rem;
      margin: 0 0 8px;
    }
    section + section {
      margin-top: 20px;
    }
    .alerts {
      list-style: none;
      margin: 0;
      padding: 0;
    }
    .alerts li {
      padding: 8px 10px;
      margin-bottom: 6px;
      border: 1px solid var(--border);
      border-left: 4px solid var(--danger);
      border-radius: 6px;
      background: var(--surface);
    }
    .alerts li.cancellation:not(.unread) {
      border-left-color: var(--border);
    }
    time {
      display: block;
      color: var(--muted);
      font-size: 0.85rem;
    }
    .error {
      color: var(--danger);
    }
  `,
})
export class TrackingMap {
  private readonly tracking = inject(TrackingService);
  private readonly alerts = inject(AlertsService);
  private readonly container = viewChild.required<ElementRef<HTMLElement>>('map');
  private readonly markers = new Map<string, L.CircleMarker>();
  private map?: L.Map;

  protected readonly deviations = this.tracking.deviations;
  protected readonly cancellations = signal<readonly Alert[]>([]);
  protected readonly cancellationsError = signal(false);

  /** The latest alarm of each vehicle; the marker stays red while the page is open. */
  private readonly deviatedVehicles = computed(() => {
    const latest = new Map<string, RouteDeviation>();
    for (const deviation of this.deviations()) {
      if (!latest.has(deviation.vehicle)) latest.set(deviation.vehicle, deviation);
    }
    return latest;
  });

  protected readonly statusText = computed(() => {
    const vans = this.tracking.positions().size;
    switch (this.tracking.status()) {
      case 'connecting':
        return $localize`Connecting…`;
      case 'connected':
        return vans === 1 ? $localize`Live · 1 vehicle` : $localize`Live · ${vans} vehicles`;
      case 'reconnecting':
        return $localize`Connection lost. Reconnecting… The positions shown may be out of date.`;
      case 'unauthorized':
        return $localize`The tracking service rejected the session. Log in again.`;
    }
  });

  constructor() {
    // Leaflet needs the element in the DOM, so the map is created after the first render.
    afterNextRender(() => {
      this.map = L.map(this.container().nativeElement).setView(INITIAL_CENTER, INITIAL_ZOOM);
      // OpenStreetMap requires this attribution on every map that uses its tiles.
      L.tileLayer('https://tile.openstreetmap.org/{z}/{x}/{y}.png', {
        maxZoom: 19,
        attribution: '&copy; <a href="https://www.openstreetmap.org/copyright">OpenStreetMap</a>',
      }).addTo(this.map);
      this.showPositions(this.tracking.positions(), this.deviatedVehicles());
    });
    effect(() => this.showPositions(this.tracking.positions(), this.deviatedVehicles()));

    void this.loadCancellations();
    const refresh = setInterval(() => void this.loadCancellations(), CANCELLATIONS_REFRESH_MS);
    inject(DestroyRef).onDestroy(() => clearInterval(refresh));
  }

  protected time(timestamp: string): string {
    return timeFormat.format(new Date(timestamp));
  }

  protected distance(metres: number): string {
    return metres >= 1000 ? `${(metres / 1000).toFixed(1)} km` : `${Math.round(metres)} m`;
  }

  private async loadCancellations(): Promise<void> {
    try {
      const { alerts } = await this.alerts.list();
      this.cancellations.set(alerts.filter((alert) => alert.type === 'delivery_cancellation'));
      this.cancellationsError.set(false);
    } catch {
      // The previous list stays on screen until the next refresh works.
      this.cancellationsError.set(true);
    }
  }

  /**
   * Moves each vehicle's marker, creating it the first time the vehicle
   * appears, and paints it red once it has raised a deviation alarm.
   */
  private showPositions(
    positions: ReadonlyMap<string, VehiclePosition>,
    deviated: ReadonlyMap<string, RouteDeviation>,
  ): void {
    const map = this.map;
    if (!map) return;
    for (const position of positions.values()) {
      let marker = this.markers.get(position.vehicle);
      if (!marker) {
        marker = L.circleMarker([position.lat, position.lon], {
          radius: 8,
          color: VEHICLE_COLOR,
          fillOpacity: 0.9,
        })
          .bindTooltip(escapeHtml(position.vehicle), {
            permanent: true,
            direction: 'top',
            offset: [0, -8],
          })
          .bindPopup('')
          .addTo(map);
        this.markers.set(position.vehicle, marker);
      }
      const deviation = deviated.get(position.vehicle);
      marker.setStyle({ color: deviation ? DEVIATED_COLOR : VEHICLE_COLOR });
      marker.getElement()?.classList.toggle('deviated', !!deviation);
      // setPopupContent keeps an open popup open while the van moves.
      marker
        .setLatLng([position.lat, position.lon])
        .setPopupContent(
          `<strong>${escapeHtml(position.vehicle)}</strong><br>` +
            `${Math.round(position.speed)} km/h · ${timeFormat.format(new Date(position.timestamp))}` +
            (deviation
              ? `<br>Off route: ${this.distance(deviation.distance_m)} at ` +
                timeFormat.format(new Date(deviation.timestamp))
              : ''),
        );
    }
  }
}

/** Leaflet renders tooltips and popups as HTML, and vehicle ids come from devices. */
function escapeHtml(text: string): string {
  const span = document.createElement('span');
  span.textContent = text;
  return span.innerHTML;
}
