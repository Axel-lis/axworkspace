# WSX — Agentic Workspace Manager

Capa de orquestación local y determinística escrita en Rust para administrar workspaces Git, skills, servidores MCP, runtimes de agentes y contexto de sesión. No es otro agente de IA ni modifica las configuraciones globales de las herramientas que detecta.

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
wsx context <workspace> [--json] [--task ...] [--complexity fast|standard|deep] [--profile ...] [--runtime opencode|codex|hermes]
wsx go <workspace> [--print]
wsx launch <workspace> --agent opencode [--task ...] [--complexity ...] [--profile ...]
wsx gui
```

La GUI incluye Workspaces, Skills, MCPs, Runtimes, Sesiones, Diagnóstico y Configuración, con apertura de terminal/carpeta, preview del manifiesto de contexto y lanzamiento de agentes.

## Configuración y estado

La configuración personal vive fuera del repositorio, por defecto en `%USERPROFILE%\.local\share\wsx\config.toml` (se puede sobrescribir con `WSX_CONFIG`). Sin archivo se usan defaults genéricos e inferidos del entorno. El estado local vive en `%USERPROFILE%\.local\state\wsx` (sesiones y manifiestos de contexto).

No se almacenan credenciales, tokens ni claves privadas. Los manifiestos de contexto se guardan en disco para cada lanzamiento.

## Desarrollo

```powershell
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
```

La GUI usa `egui` + `eframe`; la CLI usa `clap`. No se usa Electron, React ni frontend JavaScript. El registro ODD del proyecto está en `odd/tasks/wsx.md`.
