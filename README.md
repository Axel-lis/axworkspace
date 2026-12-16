# AXWorkspace — Agentic Workspace Manager (`wsx`)

AXWorkspace es la interfaz gráfica nativa de WSX, una capa de orquestación local y determinística escrita en Rust para administrar workspaces Git, skills, servidores MCP, runtimes de agentes y contexto de sesión. No es otro agente de IA ni modifica las configuraciones globales de las herramientas que detecta. El comando de CLI sigue siendo `wsx`.

## Uso

Construir y ejecutar:

```powershell
cargo build --release
.\target\release\wsx.exe             # GUI nativa, sin consola
.\target\release\wsx-cli.exe status  # CLI síncrona
```

`wsx.exe` es el binario GUI (subsistema Windows, sin consola). `wsx-cli.exe` es el binario de consola para scripts y terminal. Para instalarlo en `%USERPROFILE%\.local\bin`, copiar `wsx.exe` como `wsx.exe` y `wsx-cli.exe` como `wsx.com`: así `wsx` (sin extensión) resuelve la CLI por `PATHEXT` y el acceso directo usa `wsx.exe` sin abrir consola.

Comandos principales:

```text
wsx                                  # GUI nativa
wsx list                             # workspaces Git detectados
wsx status                           # estado general
wsx doctor                           # diagnóstico sin secretos
wsx skills list
wsx skills show <skill>
wsx mcp list [--json]
wsx runtimes list [--json]
wsx sessions list [--json]
wsx context <workspace> [--json] [--task ...] [--complexity fast|standard|deep] [--profile ...] [--runtime opencode|codex|hermes] [--worktree <ruta>]
wsx go <workspace> [--print]
wsx launch <workspace> --agent opencode [--task ...] [--complexity ...] [--profile ...] [--worktree <ruta>]
wsx gui
```

La GUI de AXWorkspace incluye siete pantallas con tema oscuro propio e iconografía vectorial:

- **Workspaces**: resumen, búsqueda (Ctrl+F), favoritos persistentes, recientes desde el historial real, detalle con Git/worktrees reales enumerados vía `git worktree list --porcelain` (ruta, rama y estado; se puede elegir uno como directorio efectivo de la sesión — las skills se heredan del proyecto principal y nunca se crean, borran ni cambian ramas), skills/MCPs/infraestructura y acciones de terminal, carpeta, VS Code, GitHub. El lanzamiento vive en un footer fijo del panel derecho (runtime, complejidad, perfil y tarea siempre visibles; el contexto del proyecto scrollea de forma independiente) con preview del manifiesto.
- **Skills**: biblioteca buscable con filtros por categoría, documentación `SKILL.md` renderizada y asociaciones por proyecto (`required`, `on-demand`, `disabled`) guardadas solo en la configuración de AXWorkspace.
- **MCPs**: grilla adaptable de tarjetas compactas con los detalles técnicos expandibles; estado verificado contra OpenCode distinguiendo disponibilidad, conexión efectiva y aplicación en sesión. La política `disabled` se aplica efectivamente a las sesiones OpenCode vía un archivo de configuración de sesión generado en el directorio de estado y pasado por `OPENCODE_CONFIG` (sin tocar `opencode.json` global ni el repo); en Codex/Hermes la política queda registrada en el manifiesto (pendiente, etiquetado como tal).
- **Runtimes**: OpenCode, Codex y Hermes con versión, ruta, runtime predeterminado configurable y una matriz de verificación por capacidad que distingue capacidad detectada, contexto preparado, contexto reconocido por el runtime e integración verificada. Ninguna integración se etiqueta como completa si tiene capacidades pendientes.
- **Sesiones**: tabla real de lanzamientos (fecha, proyecto —con worktree si difiere—, runtime, complejidad, perfil y resultado con PID), consulta del manifiesto y preparación de una nueva sesión con la misma configuración (sin reanudar la conversación). Toda la fila es seleccionable.
- **Diagnóstico**: grupos visuales colapsables de entorno, herramientas, configuración, repositorios, skills, MCPs y runtimes (los grupos con fallas nacen abiertos), con la salida técnica completa de `doctor` disponible para ver y copiar.
- **Configuración**: formularios agrupados por tema para rutas personales, aliases, asociaciones de skills, políticas MCP, runtime predeterminado, densidad visual, confirmación de perfiles sensibles y favoritos, con selectores de directorio, validación, confirmación y guardado seguro (temporal + `config.toml.bak`); el botón de guardado vive en un footer fijo. La edición manual del TOML queda como opción avanzada.

Al lanzar una sesión, AXWorkspace entrega el contexto real al runtime: cwd = directorio efectivo (workspace o worktree elegido), prompt inicial construido desde el manifiesto (`opencode --prompt …` / argumento posicional de Codex; Hermes queda pendiente, solo manifiesto), variables `WSX_*` y, para OpenCode, la config de sesión por `OPENCODE_CONFIG` cuando hay MCPs deshabilitados. Las skills requeridas y bajo demanda viajan en ese prompt (el runtime las descubre globalmente; su uso depende del modelo) y la complejidad FAST/STANDARD/DEEP se entrega como directiva textual en el prompt — OpenCode no expone un parámetro nativo de esfuerzo por sesión —, igual que las restricciones operativas, que son instrucciones y no garantías técnicas de seguridad. Engram y Serena operan sobre el cwd de la sesión (Serena usa `--project-from-cwd`); su reconocimiento por parte del modelo no se verifica.

Atajos: Ctrl+F busca, Ctrl+1..7 cambia de pantalla, Ctrl+R/F5 actualiza y ←/→/↑/↓ se mueven en las listas. El tamaño y la posición de la ventana se recuerdan en `state/ui.json`.

## Configuración y estado

La configuración personal vive fuera del repositorio, por defecto en `%USERPROFILE%\.local\share\wsx\config.toml` (se puede sobrescribir con `WSX_CONFIG`). Sin archivo se usan defaults genéricos e inferidos del entorno. Además de rutas, aliases, políticas MCP y asignaciones, la GUI persiste ahí mismo `favorites`, `default_runtime` y `[preferences]` (densidad visual y confirmación de lanzamientos sensibles), y cada asignación admite `mode = "required" | "on-demand" | "disabled"`. Al guardar desde la GUI se conserva la versión anterior como `config.toml.bak`; como el guardado serializa el TOML canónico, los comentarios manuales solo quedan en esa copia. El estado local vive en `%USERPROFILE%\.local\state\wsx` (sesiones, manifiestos de contexto y geometría de ventana en `ui.json`).

No se almacenan credenciales, tokens ni claves privadas. Los manifiestos de contexto se guardan en disco para cada lanzamiento.

## Desarrollo

```powershell
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

La GUI usa `egui` + `eframe`; la CLI usa `clap`. No se usa Electron, React ni frontend JavaScript. El registro ODD del proyecto está en `odd/tasks/wsx.md`.
