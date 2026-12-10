# amasOn

Monorepo del proyecto amasOn: web, app, app móvil e integración con un ERP.

> **Estado:** configuración inicial. El stack está pendiente de decidir (ADR 0002).

## Estructura prevista

```
apps/           Aplicaciones que se despliegan (web, app, móvil, API)
packages/       Código compartido entre apps (tipos, cliente de API, UI, config)
integrations/   Conexión con sistemas externos (ERP)
infra/          Despliegue y servicios locales (Docker, configuración del ERP)
docs/           Documentación y decisiones de arquitectura (docs/adr/)
```

## Documentación

- [Cómo contribuir](CONTRIBUTING.md): flujo de trabajo, commits, PRs y code review.
- [Reglas para la IA](AGENTS.md): instrucciones comunes para todas las herramientas de IA.
- [Decisiones de arquitectura](docs/adr/README.md).
