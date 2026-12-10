# Cómo contribuir

## Preparar tu equipo (una sola vez)

```powershell
git config --global user.name "Nombre Apellido"
git config --global user.email "el-correo-de-tu-cuenta-de-github"
```

- El correo tiene que ser el de tu cuenta de GitHub, o tus commits no se asociarán a tu usuario.
- Autentícate con `gh auth login` o con una clave SSH.
- Activa la verificación en dos pasos (2FA) en GitHub: la organización la exige.
- Los saltos de línea los controla `.gitattributes` (LF en el repo). No hace falta tocar `core.autocrlf`.

## Flujo de trabajo

1. **Issue.** Todo trabajo parte de una issue del tablero SCRUM, creada con su plantilla. Sin issue, no hay rama.
2. **Asignación.** Te asignas tú la issue que vas a empezar y la mueves a `In progress`. No asignes tareas a otros sin hablarlo.
3. **Rama** desde `main` actualizado:
   ```powershell
   git switch main
   git pull
   git switch -c feat/42-product-favorites
   ```
   Formato: `tipo/<numero-issue>-descripcion-corta`.
4. **Commits** pequeños con [Conventional Commits](https://www.conventionalcommits.org/), en inglés: `feat(web): add favorites page`.
5. **PR.** Ábrela como *Draft* si aún no está lista. Rellena la plantilla, incluye `Closes #N` y mueve la tarjeta a `In review` cuando pidas revisión.
6. **Revisión.** Necesita 1 aprobación, el CI en verde y todas las conversaciones resueltas. Si la PR toca rutas con dueño en `.github/CODEOWNERS` (reglas para la IA, configuración, ADRs), la aprobación tiene que ser de ese equipo, y GitHub se la pide automáticamente.
7. **Merge.** Lo hace el autor con *Squash and merge*. El título de la PR será el commit en `main`, así que también sigue Conventional Commits. La rama se borra sola y la tarjeta pasa a `Done`.

## Trabajar con IA

- Las reglas para la IA están en `AGENTS.md` (Claude Code las carga a través de `CLAUDE.md`). Son las mismas para todo el equipo.
- **Eres responsable de todo el código de tu PR**, lo hayas escrito tú o no. Si no puedes explicar una línea, no la subas.
- Si descubres que la IA hace algo mal de forma repetida, la solución es una PR que mejore `AGENTS.md`, no un arreglo en tu configuración personal.
- Los prompts y trucos que funcionen se comparten en `#ia` de Discord.

## Code review

**Como autor:**

- Revisa tu propio diff antes de pedir revisión.
- PRs pequeñas: menos de unas 400 líneas. Si es más grande, divídela.
- Responde a cada comentario o márcalo como resuelto.

**Como revisor:**

- Revisa en menos de 24 h.
- En *Files changed*, comenta con **Start a review**, no con comentarios sueltos, y termina con *Comment*, *Approve* o *Request changes*.
- Marca el peso de cada comentario: `nit:` (detalle, no bloquea), `question:` (pregunta) o `blocker:` (hay que cambiarlo).
- Comenta el código, no a la persona.
- Qué mirar: que haga lo que pide la issue y nada más; que se entienda; casos límite; seguridad; tests.
- En código generado por IA, además: funciones o librerías inventadas o desactualizadas, código duplicado que ya existía, código de más, y que respete `AGENTS.md` y los ADRs.
- La IA puede ayudarte a revisar, pero **la aprobación es tuya**: respondes de ese código igual que el autor.

## Decisiones de arquitectura

Las decisiones importantes se documentan como ADR en `docs/adr/`. Para proponer una, abre una PR con el ADR en estado *Propuesto* y debatidla en la propia PR. Si en Discord se acuerda algo, alguien lo pasa a un ADR o a una issue: lo que no está en el repo, no está decidido.

## Comunicación

- **Discord**: coordinación del día a día. `#github` y `#ci` reciben avisos automáticos.
- **GitHub**: tareas (issues y tablero), código (PRs) y decisiones (ADRs).
