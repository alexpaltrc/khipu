# Khipu

Expansor de texto para Windows (Rust + GPUI), con motor propio desde la 0.0.12: el paquete es un solo
programa, `Khipu.exe`. Hasta la 0.0.11 era una ventana para espanso; de eso solo quedan los
nombres heredados que lista `docs/arquitectura.md`.
El repo es `github.com/alexpaltrc/khipu`.

Estas son las reglas para trabajar en esta app. Las leen Claude Code (por `CLAUDE.md`, que solo
importa este archivo) y Codex, en el equipo del autor y en la nube.

## Dónde está cada cosa

- `docs/producto.md`: para quién es Khipu, qué hace y qué no hará.
- `docs/arquitectura.md`: cómo funciona, dónde se guarda cada cosa, los nombres heredados y el mapa del código.
- `docs/identidad.md`: el nombre y las palabras de la app. Se mira antes de escribir cualquier texto.
- `docs/decisions/`: lo que costó decidir y lo que se probó. Se mira antes de intentar algo, y se anota ahí
  también lo que falló: un archivo por tema, `AAAA-MM-DD-tema.md`.
- `docs/roadmap.md`: lo que falta y las ideas sin elegir. Nada de ahí se construye hasta que se elija.

Un dato vive en un solo documento, y se corrige en el mismo commit que lo vuelve falso.

## Convenciones

- Código, comentarios y commits en inglés; documentación en español; la app en cuatro idiomas
  (`crates/i18n`).
- **Lo que lee el usuario dice qué hay de nuevo y nada más**: novedades, notas de versión,
  consejos y mensajes, en palabras de quien usa la app. Nunca el porqué técnico ni cómo funciona
  por dentro. El detalle técnico va solo en `CHANGELOG.md`.
- Limpio desde el principio: sin archivos sobrantes, carpetas vacías ni código muerto.
- **Workspace de crates.** El `Cargo.toml` de la raíz es el workspace y la app es su primer
  miembro, en la misma raíz. Los demás crates viven en `crates/` (entran solos en
  `members`). Va a un crate lo que es Rust puro, para que sus pruebas corran también en
  Linux; lo que toca Windows se marca `#[cfg(windows)]`. Hoy: `khipu-i18n` (las cadenas),
  `khipu-datefmt` (las fechas: lo que escribe una expansión y su vista previa) y `khipu-typing`
  (reconocer un disparador al escribir). Y `khipu-kit`, la base de la interfaz en GPUI (colores,
  letra, movimiento y controles), que no sabe nada de expansiones. Los siguientes candidatos
  (`yaml/`, `folders.rs`) ya no dependen de pantallas, pero sí de módulos de la app (`native_insert.rs`, `settings.rs`).

## Decisiones de producto

- Sin panel de detalle: un clic en la fila abre el editor. Sin «Copiar texto». Soltar en carpeta
  con la isla que sale del «+» (`screens/island/`).
- Expansiones sin formato (negritas, listas): se probó y se descartó; el porqué, en
  `docs/decisions/2026-11-22-expansiones-sin-formato.md`.
- Sin fusionar carpetas arrastrando una sobre otra.
- Mica en la ventana principal (`Theme::backdrop`, en `crates/kit`); el tema oculto, «Ultra oscuro» y contraste alto
  siguen opacos.
- Los títulos de página miden 28/36, como en Windows (antes, 24), y el tema se elige en una lista, como el
  idioma (antes, un botón que iba pasando de uno a otro). Las dos cosas, desde el 29 de diciembre de 2026.
- Un fallo no deja ninguna nota técnica en disco: podría llevar algo de lo que se estaba escribiendo. Se
  propuso guardar una y se descartó el 29 de diciembre de 2026.
- **Pendiente**: cómo se elige la forma de la fecha y la hora dentro de una expansión (un solo
  sistema de «elementos»). Maquetas en `docs/disenos/elementos.html`, contexto en
  `docs/roadmap.md`. No se construye hasta que se decida.

## Estado

- **Última versión publicada: 0.0.13** (etiqueta `v0.0.13`, GitHub Releases). La Store la entrega
  cuando supera la certificación; hasta entonces sigue ahí la 0.0.12.
- Después de publicar, la siguiente se trabaja con `-dev` en la versión. El `-dev` se quita en el
  commit que publica, y ese commit lleva la etiqueta de la versión. Publicar (etiqueta, GitHub
  Releases, Store) solo cuando el autor lo decide.
- **Microsoft Store**: Store ID `9NXXV15RJ94T`. Cada actualización es un envío nuevo con versión
  mayor (cuarto número en 0).
- Tema oculto «I got chiiills», con dos L (↑ ↑ ↓ ↓ ← → ← → en Consejos; en disco va como `Light`
  + `khipu_theme`; tiñe la barra de título con `DWMWA_CAPTION_COLOR`). El README lo esconde tras
  dos spoilers `<details>`.

## Estable y Dev

Dos copias instaladas, ambas MSIX, con identidad y datos propios. Nunca se abre el exe suelto de
`target/`, y ninguna copia vive ni se abre desde esta carpeta.

- **Estable: «Khipu», la de la Microsoft Store.** Solo cambia cuando se publica una versión y la
  Store la entrega. Mientras se trabaja no se cierra, no se abre ni se toca.
- **Dev: «Khipu Dev»** (`AlexPalacios.Khipu.Dev`). Donde llega cada cambio, solo con datos de
  prueba. Lleva «DEV» en el icono (`src/icons.rs` y los logos de la MSIX en `build-msix.ps1`) y
  «Khipu Dev» en el título (`install::is_dev`). Se firma con un certificado de desarrollo confiado
  solo en el equipo del autor (`packaging/trust-dev-cert.ps1`); sin modo de desarrollador.
- **Pueden estar abiertas a la vez** desde la 0.0.12 (`coexist.rs`): mientras Dev está abierta,
  la estable se hace a un lado (no expande y suelta Alt + Espacio) y vuelve sola al cerrarse Dev.
  Junto a una estable 0.0.11, Dev no abre: esa no sabe hacerse a un lado, y la cierra quien la
  usa, no el asistente.
- **Actualizar Dev**: `packaging/update-dev.ps1` (`git pull`, compila, firma, instala encima con
  el cuarto número +1). Al terminar cualquier cambio en Windows, correrlo con `-NoPull`. No la
  abre; si el asistente la cerró y estaba abierta, la vuelve a abrir.

## Bajar y subir cambios

Hay una conversación en el equipo del autor (Windows) y otra en la nube. Para que no choquen:

- **Al empezar** (en Windows), antes de cualquier otra cosa: `git pull`, revisar las ramas de la
  nube cuya CI pasó y proponer cuáles unir, actualizar Khipu Dev, y decir en una línea qué llegó.
- **Antes de hacer cambios y antes de subirlos**: `git fetch` y mirar si `origin/main` va por
  delante o hay ramas sin unir. Si las hay, eso va primero. No con cada mensaje: una pregunta que
  no cambia archivos no dispara la revisión.
- **Unir una rama a `main` o borrar una rama, solo con la aprobación del autor.** Que pase la CI
  no sustituye el permiso.
- **Al terminar**, subir el trabajo: en Windows, `git push` a `main`; en la nube, a su rama propia
  con PR, sin tocar `main`.

## Dónde corre la sesión

Khipu es **solo para Windows**: el crate no compila para Linux, y sus pruebas tampoco corren ahí.

**En Windows:** todo. `cargo build --release`, `cargo test`, medir sobre el binario, actualizar
Khipu Dev, construir la MSIX de la Store.

**En la nube (Linux, `CLAUDE_CODE_REMOTE=true`):** el gancho de inicio de Claude Code
(`.claude/hooks/session-start.sh`) prepara el destino `x86_64-pc-windows-msvc` y lo que GPUI pide para
compilar su manifiesto (`clang` y `llvm`); en otra sesión Linux, los mismos pasos a mano. Con eso:

- `cargo wcheck` — compila (sin enlazar) todo el crate y sus pruebas para Windows: tipos,
  préstamos y warnings.
- `cargo test -p khipu-i18n -p khipu-datefmt -p khipu-typing` — las pruebas de `crates/`, que sí corren en
  Linux.
- No se puede: ejecutar las pruebas de la app, abrirla, medir, ni tomar capturas. Decirlo así,
  nunca darlo por probado.
- **GitHub Actions** (`.github/workflows/ci.yml`) compila en Windows, corre `cargo test` y deja
  `Khipu.exe` como artefacto. Es la prueba real: leerla con `gh run list` / `gh run view` antes de
  decir que pasó. Un cambio no está terminado si la CI falla.

## Organización

```
Khipu\                   este repo (solo código y documentos)
├─ src/                  la app (su mapa, en `docs/arquitectura.md`)
├─ crates/               Rust puro: i18n (las cadenas), datefmt (fechas) y typing (disparadores); y kit, la base de la interfaz
├─ assets/khipu/         el paquete de identidad, tal cual se entregó
├─ packaging/            MSIX (Store y Dev), certificado Dev, actualizar Dev, avisos de terceros
├─ docs/                 los documentos de arriba, capturas del README, maquetas pendientes (docs/disenos/) y Store (docs/store/)
└─ .github/ .claude/ .cargo/   CI, arranque en la nube, alias `cargo wcheck`
```

- Nada personal entra a git: las expansiones de verdad viven fuera del repositorio.
- Versiones publicadas: GitHub Releases, etiquetas `v0.0.1` a `v0.0.13`. Desde la 0.0.5 el ZIP se
  sube como `Khipu-Portable-<versión>.zip`, con guiones. Lleva una carpeta `Khipu <versión>/` con
  solo `Khipu.exe` y `Program Files/`.
- `PRIVACY.md` en `main` es la política de privacidad de la Store: no moverlo.
- Datos: `.khipu/`.
- **MSIX**: `packaging/build-msix.ps1` (`-Channel Store` por defecto, `-Channel Dev` para Khipu
  Dev). Sale en `target\msix\out\`. Las dos llevan solo `Khipu.exe`, `LICENSE.txt` y
  `THIRD-PARTY-NOTICES.txt` (`packaging/third-party-notices.ps1`, rehacerlo si cambia `Cargo.lock`); el
  script se niega a empaquetar otro programa. El runtime de C va enlazado (`.cargo/config.toml`). La de la Store va sin firmar
  (la firma la Store); no instalarla en un equipo que la vaya a recibir de la Store. Canales:
  Store, winget (solo fuente msstore) y el ZIP.
- **Icono**: el paquete de identidad vive tal cual en `assets/khipu/` (su `README.md` e
  `inventario.json` describen cada archivo; no reordenarlo). El exe toma `app/Khipu.ico`; la MSIX
  copia `msix/Assets/*.png`; bandeja, ventana y bienvenida los dibuja `src/icons.rs` desde el
  vector, y sus pruebas los comparan con los PNG del paquete.

## Reglas técnicas

- **Alineación al píxel.** Todo texto se dibuja con `Label` (`crates/kit`), que pone las mayúsculas en el
  centro de su línea con las medidas de la propia fuente. Dos tipos de letra en una línea (Cascadia
  Mono junto a Segoe UI) van en una fila `items_baseline()`, nunca centrados. Lo vigilan las pruebas de
  `crates/kit/src/shots.rs`, a varias escalas y sin ventana; no se apagan. En las capturas se mide con
  palabras de solo mayúsculas (la tinta de una «H»), no a ojo.
- **GPUI va fijado a un commit** (`rev`, el mismo en `Cargo.toml` y en `crates/kit`). Se sube a propósito, con las
  pruebas, y sus firmas se miran en `%USERPROFILE%\.cargo\git\checkouts\gpui-*\`, no de memoria.
- **Nada quieto gasta.** Sin ventana no hay tarjeta gráfica tomada ni temporizador; con ella, un fotograma se
  pide solo mientras algo se mueve.
- **Ninguna versión sale sin su tarjeta de «Novedades» renovada.** El commit que publica pone
  `RELEASE` (`app/news.rs`) en la versión nueva y cambia ahí los elementos de la tarjeta por lo
  nuevo que vale la pena probar, revisados con capturas en claro y oscuro y en los cuatro idiomas. La prueba
  `a_release_carries_its_own_card` falla si la versión deja de ser `-dev` y `RELEASE` no coincide;
  nunca se apaga ni se esquiva.
- Las fichas de la Store y su guía viven solo en `docs/store/`.

## Flujo por cada cambio

1. **Verificar** contra las fuentes reales de los crates (en Windows, en
   `%USERPROFILE%\.cargo\registry\src\index.crates.io-*\`).
2. En Windows: `cargo build --release` y `cargo test`, sin warnings. En la nube: `cargo wcheck`
   sin warnings, y después la CI de la rama en verde.
3. En Windows: **probarlo por medición sobre el binario real**, contra el build del commit anterior
   (o el ZIP de la última versión en GitHub Releases), mismo escenario antes y después. Si toca la
   interfaz, revisar con capturas ampliadas la alineación (línea base entre fuentes, iconos junto a
   texto, márgenes y centrados, al píxel). En la nube no se puede: dejarlo anotado como pendiente.
4. En Windows: actualizar Khipu Dev (`packaging/update-dev.ps1 -NoPull`).
5. Commit con la sección *Unreleased* de `CHANGELOG.md` al día.
6. Informar qué quedó sin probar y por qué.

## Entorno de Windows

- Rust estable con `rustup`, edición 2024. La versión exacta está en `rust-toolchain.toml` y se sube a propósito,
  con las pruebas; la CI y la nube usan esa misma.
- Windows en español: Ctrl+A es *Abrir*, no *Seleccionar todo*.
- Al probar con gestos sintéticos, re-enfocar la ventana antes de cada gesto y de cada captura:
  `PrintWindow` devuelve un fotograma viejo si la ventana no está al frente.
