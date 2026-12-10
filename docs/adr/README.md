# Architecture Decision Records (ADR)

Cada fichero documenta una decisión de arquitectura: el contexto, la decisión, las alternativas descartadas y sus consecuencias. Ver el [ADR 0001](0001-record-architecture-decisions.md) para saber por qué y cómo los usamos.

## Crear un ADR

1. Copia [`template.md`](template.md) como `NNNN-titulo-en-kebab-case.md`, con el siguiente número libre.
2. Ábrelo en una PR con estado **Propuesto**. El debate se hace en la PR.
3. Al aprobar la PR, cambia el estado a **Aceptado** y añádelo al índice.

Un ADR aceptado no se edita para cambiar la decisión: se crea uno nuevo que lo **sustituye** y se marca el antiguo como *Sustituido por NNNN*.

## Índice

| Nº | Título | Estado |
|---|---|---|
| [0001](0001-record-architecture-decisions.md) | Registrar las decisiones de arquitectura | Aceptado |
