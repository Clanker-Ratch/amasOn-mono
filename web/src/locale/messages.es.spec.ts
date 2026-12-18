import messages from './messages.es.json';

/**
 * The build fails on a missing translation, so these only check that the
 * Spanish of one text of each view of the driver, pickup point, collaborate and
 * seller views is the intended one, and not left in English.
 */
describe('Spanish messages of the collaborator views', () => {
  const spanish = Object.values(messages.translations);

  it.each([
    ['driver app', 'Ruta de hoy'],
    ['pickup point', 'Recibir un paquete prepagado'],
    ['become a collaborator', 'Solicitar ser conductor'],
    ['seller panel', 'Mis productos'],
    ['seller agreement', 'Mi acuerdo'],
  ])('has the text of the %s', (_view, text) => {
    expect(spanish).toContain(text);
  });
});
