import { priceWithVat } from './catalogue.service';

describe('priceWithVat', () => {
  it('adds the VAT to the net price and rounds to the cent', () => {
    expect(priceWithVat({ price_cents: 1000, vat_rate: 21 })).toBe(1210);
    expect(priceWithVat({ price_cents: 850, vat_rate: 4 })).toBe(884);
    expect(priceWithVat({ price_cents: 999, vat_rate: 21 })).toBe(1209);
  });
});
