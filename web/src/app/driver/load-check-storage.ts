/**
 * Parcels already scanned while loading the vehicle, kept on the phone so that
 * a reload in the middle does not make the driver scan them again.
 */
const STORAGE_KEY = 'amason.load-check';

export function savedScans(routeId: number): readonly string[] {
  try {
    const saved = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? 'null');
    return saved?.route === routeId && Array.isArray(saved.codes) ? saved.codes : [];
  } catch {
    return [];
  }
}

/** Only one route is loaded at a time, so it replaces the one of another day. */
export function saveScans(routeId: number, codes: readonly string[]): void {
  localStorage.setItem(STORAGE_KEY, JSON.stringify({ route: routeId, codes }));
}

export function clearScans(): void {
  localStorage.removeItem(STORAGE_KEY);
}
