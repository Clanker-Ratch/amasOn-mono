import { FakePickupPointsService } from './fake-pickup-points.service';

describe('FakePickupPointsService', () => {
  it('returns only the active points, without the active flag', async () => {
    const points = await new FakePickupPointsService().active();

    expect(points.map((point) => point.name)).not.toContain('Ferretería Cerrada');
    expect(points.length).toBeGreaterThan(0);
    expect(points.every((point) => !('active' in point))).toBe(true);
  });
});
