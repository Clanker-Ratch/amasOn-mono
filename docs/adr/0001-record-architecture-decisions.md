# 0001. Registrar las decisiones de arquitectura

- **Estado:** Aceptado
- **Fecha:** 2026-12-10

## Contexto

Somos un equipo de 7 personas y todos trabajamos con IA. Cada IA solo conoce lo que hay en el repositorio: las decisiones tomadas en Discord, en reuniones o en un chat personal no le llegan. Si no quedan escritas en el repo, cada IA genera código siguiendo criterios distintos, y en unas semanas nadie recuerda por qué se eligió algo.

## Decisión

Las decisiones de arquitectura se registran como ADR (*Architecture Decision Records*) en `docs/adr/`, con la plantilla de `docs/adr/template.md`. Un ADR se propone y se debate en una PR, y se acepta al hacer merge.

Se escribe un ADR cuando se decide sobre: el stack o una librería principal, la estructura del repo, un patrón que deben seguir todas las apps, la integración con sistemas externos (como el ERP), o una convención del equipo que no sea evidente.

## Alternativas consideradas

- **Documentar en una wiki o en Discord**: la IA no lo lee y se desincroniza del código. Descartado.
- **No documentar las decisiones**: la IA de cada persona sigue sus propios criterios. Descartado.

## Consecuencias

- Las decisiones tienen historial, autor y debate, porque viven en las PRs.
- `AGENTS.md` obliga a las IAs a leer los ADRs antes de trabajar y a parar si una tarea los contradice.
- Cuesta unos minutos por decisión. Las decisiones pequeñas o fáciles de revertir no necesitan ADR.
