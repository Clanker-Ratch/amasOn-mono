import {
  Component,
  ElementRef,
  afterNextRender,
  computed,
  effect,
  inject,
  viewChild,
} from '@angular/core';
import * as L from 'leaflet';
import { TrackingService, VehiclePosition } from './tracking.service';

/** Málaga, where the vans start. */
const INITIAL_CENTER: L.LatLngTuple = [36.72, -4.42];
const INITIAL_ZOOM = 13;

const timeFormat = new Intl.DateTimeFormat('en-GB', {
  timeStyle: 'medium',
  timeZone: 'Europe/Madrid',
});

/** Live map of the fleet for logistics (TRK-01). */
@Component({
  selector: 'app-tracking-map',
  providers: [TrackingService],
  template: `
    <h1>Live map</h1>
    <p class="hint" role="status">{{ statusText() }}</p>
    <div #map class="map"></div>
  `,
  styles: `
    .map {
      height: 70vh;
      min-height: 320px;
      border: 1px solid var(--border);
      border-radius: 10px;
    }
  `,
})
export class TrackingMap {
  private readonly tracking = inject(TrackingService);
  private readonly container = viewChild.required<ElementRef<HTMLElement>>('map');
  private readonly markers = new Map<string, L.CircleMarker>();
  private map?: L.Map;

  protected readonly statusText = computed(() => {
    const vans = this.tracking.positions().size;
    switch (this.tracking.status()) {
      case 'connecting':
        return 'Connecting…';
      case 'connected':
        return `Live · ${vans} ${vans === 1 ? 'vehicle' : 'vehicles'}`;
      case 'reconnecting':
        return 'Connection lost. Reconnecting… The positions shown may be out of date.';
      case 'unauthorized':
        return 'The tracking service rejected the session. Log in again.';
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
      this.showPositions(this.tracking.positions());
    });
    effect(() => this.showPositions(this.tracking.positions()));
  }

  /** Moves each vehicle's marker, creating it the first time the vehicle appears. */
  private showPositions(positions: ReadonlyMap<string, VehiclePosition>): void {
    const map = this.map;
    if (!map) return;
    for (const position of positions.values()) {
      let marker = this.markers.get(position.vehicle);
      if (!marker) {
        marker = L.circleMarker([position.lat, position.lon], {
          radius: 8,
          // Leaflet needs a literal colour: this is --logistics from styles.css.
          color: '#0d6e6e',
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
      // setPopupContent keeps an open popup open while the van moves.
      marker
        .setLatLng([position.lat, position.lon])
        .setPopupContent(
          `<strong>${escapeHtml(position.vehicle)}</strong><br>` +
            `${Math.round(position.speed)} km/h · ${timeFormat.format(new Date(position.timestamp))}`,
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
