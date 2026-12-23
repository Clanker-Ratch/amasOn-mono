import spanish from './messages.es.json';
import italian from './messages.it.json';

/**
 * The build fails on a missing translation, so these only check that the
 * Italian file covers the same texts as the Spanish one and that a text of
 * each block is the intended Italian, and not left in English.
 */
describe('Italian messages', () => {
  const texts = Object.values(italian.translations);

  it('translates every text that the Spanish file translates', () => {
    expect(Object.keys(italian.translations).sort()).toEqual(
      Object.keys(spanish.translations).sort(),
    );
  });

  it.each([
    ['management menu', 'Spedizioni'],
    ['documents', 'Il mio Drive'],
    ['mail', 'Nuovo messaggio'],
    ['users', 'Nuovo utente'],
    ['store', 'Aggiungi al carrello'],
    ['driver app', 'Percorso di oggi'],
  ])('has the text of the %s', (_view, text) => {
    expect(texts).toContain(text);
  });
});
