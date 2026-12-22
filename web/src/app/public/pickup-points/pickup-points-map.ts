import { Component, ElementRef, afterNextRender, inject, signal, viewChild } from '@angular/core';
import * as L from 'leaflet';
import { StoreHeader } from '../store/store-header';
import { PickupPoint, PickupPointsService } from './pickup-points.service';

/** Málaga, where the points are, until the points themselves set the view. */
const INITIAL_CENTER: L.LatLngTuple = [36.72, -4.42];
const INITIAL_ZOOM = 13;

const NO_HOURS = $localize`Opening hours not available`;

/**
 * Public map of the active pickup points with their opening hours (PUB-02).
 * The list under the map shows the same points for those who do not use it.
 */
@Component({
  selector: 'app-pickup-points-map',
  imports: [StoreHeader],
  template: `
    <main class="page">
      <app-store-header />
      <h1 i18n>Pickup points</h1>
      <p class="hint" i18n>
        Collect your parcel at any of these points during their opening hours.
      </p>
      @if (error(); as error) {
        <p class="error" role="alert">{{ error }}</p>
      }
      <div #map class="map"></div>
      @if (points(); as points) {
        @if (points.length === 0) {
          <p class="hint" i18n>There are no pickup points open yet.</p>
        }
        <ul class="points">
          @for (point of points; track point.id) {
            <li>
              <strong>{{ point.name }}</strong>
              <span>{{ point.address }}, {{ point.postal_code }} {{ point.city }}</span>
              <span>{{ point.opening_hours ?? noHours }}</span>
            </li>
          }
        </ul>
      } @else if (!error()) {
        <p class="hint" i18n>Loading the pickup points…</p>
      }
    </main>
  `,
  styles: `
    .page {
      max-width: 960px;
      margin: 0 auto;
      padding: 1.5rem 1rem;
    }
    .map {
      height: 60vh;
      min-height: 320px;
      border: 1px solid var(--border);
      border-radius: 10px;
    }
    .points {
      list-style: none;
      padding: 0;
      display: grid;
      gap: 0.75rem;
    }
    .points li {
      display: grid;
    }
  `,
  host: { class: 'brand-store' },
})
export class PickupPointsMap {
  private readonly container = viewChild.required<ElementRef<HTMLElement>>('map');

  protected readonly points = signal<PickupPoint[] | null>(null);
  protected readonly noHours = NO_HOURS;
  protected readonly error = signal<string | null>(null);

  constructor() {
    const loaded = inject(PickupPointsService).active();
    loaded.then(
      (points) => this.points.set(points),
      () => this.error.set($localize`Could not load the pickup points. Try again later.`),
    );
    // Leaflet needs the element in the DOM, so the map is created after the first render.
    afterNextRender(() => {
      const map = L.map(this.container().nativeElement).setView(INITIAL_CENTER, INITIAL_ZOOM);
      // OpenStreetMap requires this attribution on every map that uses its tiles.
      L.tileLayer('https://tile.openstreetmap.org/{z}/{x}/{y}.png', {
        maxZoom: 19,
        attribution: '&copy; <a href="https://www.openstreetmap.org/copyright">OpenStreetMap</a>',
      }).addTo(map);
      loaded.then((points) => showPoints(map, points)).catch(() => undefined);
    });
  }
}

function showPoints(map: L.Map, points: readonly PickupPoint[]): void {
  for (const point of points) {
    // A circle, as on the live map: Leaflet's default pin needs image files the build does not copy.
    L.circleMarker([point.latitude, point.longitude], {
      radius: 9,
      color: '#1f4e79',
      fillOpacity: 0.9,
    })
      .bindPopup(popup(point))
      .addTo(map);
  }
  if (points.length > 0) {
    map.fitBounds(L.latLngBounds(points.map((point) => [point.latitude, point.longitude])), {
      padding: [32, 32],
      maxZoom: 15,
    });
  }
}

/** Built as elements, not HTML text, so a point's name cannot inject markup. */
function popup(point: PickupPoint): HTMLElement {
  const content = document.createElement('div');
  const lines = [
    point.name,
    `${point.address}, ${point.postal_code} ${point.city}`,
    point.opening_hours ?? NO_HOURS,
  ];
  lines.forEach((text, index) => {
    const line = document.createElement(index === 0 ? 'strong' : 'div');
    line.textContent = text;
    content.append(line);
  });
  return content;
}
