# Khipu

Expansor de texto para Windows (Rust + GPUI), con motor propio desde la 0.0.12: el paquete es un solo
programa, `Khipu.exe`. Hasta la 0.0.11 era una ventana para espanso; de eso solo quedan los
nombres heredados que se listan en «Nombres heredados».
El repo es `github.com/alexpaltrc/khipu`.

Estas son las reglas para trabajar en esta app. Las leen Claude Code (por `CLAUDE.md`, que solo
importa este archivo) y Codex, en el equipo del autor y en la nube.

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
  `docs/roadmap.md` («Decidido: expansiones sin formato»).
- Sin fusionar carpetas arrastrando una sobre otra.
- Mica en la ventana principal (`Theme::backdrop`, en `crates/kit`); el tema oculto, «Ultra oscuro» y contraste alto
  siguen opacos.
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
├─ src/                  la app (mapa abajo)
├─ crates/               Rust puro: i18n (las cadenas), datefmt (fechas) y typing (disparadores); y kit, la base de la interfaz
├─ assets/khipu/         el paquete de identidad, tal cual se entregó
├─ packaging/            MSIX (Store y Dev), certificado Dev, actualizar Dev, avisos de terceros
├─ docs/                 capturas del README, roadmap, maquetas pendientes (docs/disenos/) y Store (docs/store/)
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

## Nombres heredados

Todo lo de Khipu vive en `.khipu/`: la biblioteca en `.khipu/library/` (`expansions.yml` y
`expansions-off.yml`), `settings.json` y `backups/`. Lo que todavía dice «espanso» es solo el
paso desde la 0.0.11:

- `.espanso/`: la carpeta de la 0.0.11. La 0.0.12 copia su biblioteca a `.khipu/library/` una vez,
  al arrancar (`install.rs`, único sitio que conoce esas rutas), y no la vuelve a leer, cambiar ni
  borrar, para que volver a la 0.0.11 funcione. Con ella se avisa de otros `.yml` que había ahí.
- `.khipu/before-native-v1/`: la copia intacta de antes del primer arranque de la 0.0.12. No rota.
- `espanso_manager_export` en `transfer.rs`: las exportaciones antiguas siguen importándose.
- Preguntas de la 0.0.11 (`script` con `khipu-form.cmd`): se reescriben como datos al arrancar
  (`yaml/form.rs`, `upgrade_questions`); nunca se ejecutan. La exportación v1 las sigue
  escribiendo así para versiones viejas.

**Se quedan** el paso de `.espanso/` a `.khipu/library/` y la lectura del formato viejo de preguntas:
quien salta directamente desde la 0.0.11 trae las dos cosas, y sin la segunda sus preguntas dejarían de
funcionar. `.espanso/` misma no se borra nunca desde la app.

Desde la 0.0.14 ya no se busca el motor que una copia de la 0.0.11 dejara abierto ni su entrada de
inicio con el nombre viejo («Espanso Manager»): quien salte desde ahí con la portable cierra antes la
versión vieja.

## Mapa del código

Cada archivo de `src/` abre con una cabecera `//!` que dice qué le toca decidir, qué invariante
sostiene y qué **no** va ahí. Léela antes de editar el archivo; esta tabla es solo el índice.

**Arranque y estado**

| Archivo | Qué manda |
|---|---|
| `main.rs` | El orden del arranque: idioma → vuelta tras un fallo → mutex de instancia única → biblioteca → icono de la bandeja → `shell::run` |
| `install.rs` | Portable o instalada (MSIX): dónde están los recursos y los datos, la copia `before-native-v1` y la mudanza de la biblioteca desde la 0.0.11, y los archivos de expansiones que no se mudan |
| `crash.rs` | Volver a la bandeja tras un fallo, tres veces como mucho. No escribe nada |
| `instance.rs` | Una sola copia a la vez, y la segunda le pide a la primera que se muestre |
| `coexist.rs` | Khipu y Khipu Dev abiertas a la vez: la estable se hace a un lado mientras Dev está abierta |
| `shell.rs` | La vida del proceso en GPUI: arranca sin ventana ni tarjeta gráfica, un solo bucle recoge lo que dejan los hilos y hace lo que el modelo pide |
| `shell/main_window.rs` · `place.rs` · `icons.rs` | Abrir, traer al frente y cerrar la ventana principal; dónde estaba (`.khipu/window.json`); los iconos que lleva |
| `shell/launcher.rs` | La ventana del launcher y de las preguntas: que abra rápido, que no se pierda una letra y que el teclado vuelva |
| `shell/graphics.rs` | La tarjeta gráfica: se toma para las ventanas, se suelta a los diez minutos, y si deja de dibujar se vuelve a empezar |
| `shell/appearance.rs` · `files.rs` | Qué tema se lleva puesto, leyendo Windows; los diálogos de archivos de Windows |
| `shell/tests.rs` | La vida del proceso probada sin ventanas ni motor, con un reloj que se mueve a mano |
| `app/state.rs` | `AppState`: lo que Khipu sabe mientras está abierto, y cómo se guarda. Todo cambio pasa por él |
| `app/state/` | Esos cambios, por tema: `library.rs` las expansiones y sus carpetas, `history.rs` deshacer y rehacer, `list.rs` la lista ya hecha, `selection.rs` lo que se ve y lo elegido, `prefix.rs` los prefijos, `preferences.rs` los ajustes, `transfer.rs` exportar, importar y los registros, `notes.rs` los mensajes |
| `app/words.rs` | Lo que se dice con el idioma y el número delante: lo usan el estado y las pantallas |
| `app/draft.rs` · `app/guess.rs` · `app/markers.rs` | La expansión que se está escribiendo: sus campos y las formas de abrir el editor (`draft/date.rs` su fecha, `draft/problem.rs` qué impide guardarla); qué palabra o pregunta propone un texto; las preguntas y la fecha como píldoras |
| `app/launcher.rs` · `app/search.rs` | Una apertura del launcher de principio a fin: qué lleva a qué, cuándo se cierra y qué se le debe al programa de donde vino; qué encuentra y en qué orden |
| `app/trial.rs` · `app/welcome.rs` · `app/news.rs` · `app/secret.rs` | Probar un activador dentro de Khipu; los ejemplos de la bienvenida; lo que dice «Novedades» y de qué versión es (`RELEASE`); las flechas del tema oculto |
| `settings.rs` | `settings.json`. Las carpetas son asignaciones **por disparador**, no contenedores |
| `theme.rs` · `sysevents.rs` | Qué lleva puesto Windows, y enterarse de que cambió sin preguntárselo en bucle |
| `hook.rs` | Los ganchos de teclado y ratón, puestos otra vez por si Windows los quitó: al cambiar de ventana (una vez por minuto como mucho), al despertar el equipo y al desbloquear la sesión |
| `wake.rs` | Cómo un hilo del motor avisa de que hay algo que recoger, sin saber quién lo recoge |
| `display.rs` | Que la ventana quepa en la pantalla en la que abre, no en la que la guardó; cuánto encoge la letra en una pantalla baja |
| `crates/i18n` | Las cadenas en cuatro idiomas, un archivo por idioma; `lib.rs` dice cuáles hay |
| `autostart.rs` · `hotkey.rs` | Iniciar con Windows, encendido desde el primer arranque y sin casilla: se apaga en Windows (clave Run en la portable, StartupTask en la instalada); el atajo global del launcher y su captura en Ajustes (`hotkey/shortcut.rs`: qué atajos valen y cómo se nombran) |

**Expandir**

| Archivo | Qué manda |
|---|---|
| `typing_watch.rs` · `crates/typing` | Expandir al escribir en otros programas: de la tecla al texto puesto. Nada de lo escrito se guarda |
| `typing_watch/questions.rs` · `pick.rs` | Las preguntas de una expansión escrita, de mostrarlas a poner la respuesta; lo elegido en el launcher, puesto en el campo desde el que se abrió |
| `typing_watch/keyboard.rs` | El gancho del teclado: descifra cada tecla, reconoce el disparador en la última, retiene las que siguen mientras se expande y envía las propias |
| `typing_watch/field.rs` · `classic.rs` | El campo: confirma el disparador donde se puede leer, decide si se selecciona o se borra con el teclado, y no toca nada si ahí dice otra cosa. `field/put.rs` pone el texto |
| `typing_watch/bench.rs` · `desktop_test.rs` | Las pruebas con teclas de verdad, un programa de cada clase (se corren a mano, con el equipo libre) |
| `native_insert.rs` | Dónde va el texto: el destino capturado, la edición directa en controles EDIT y la vuelta tras las preguntas |
| `support.rs` | El archivo de «Registros», en Ajustes › Ayuda: versión, edición, Windows y conteos; nunca texto del usuario |
| `exclusions.rs` | «No expandir en»: los programas abiertos para elegir |
| `tray.rs` | Icono, menú y los dos hilos que siguen vivos cuando no hay ventana |
| `icons.rs` | El pájaro de Khipu rasterizado desde el vector al tamaño de cada superficie, y sus tonos |
| `paste.rs` | Pegar un texto en la ventana de enfrente como Win+V: portapapeles, Ctrl+V y devolverlo como estaba |
| `textdrop.rs` | Texto soltado desde otro programa: el destino OLE de la ventana, que lo guarda hasta que `shell.rs` lo recoge |

**Los datos del usuario**

| Archivo | Qué manda |
|---|---|
| `yaml/model.rs` | La forma de `expansions.yml` y la promesa impresa arriba: lo que no se puede mostrar se conserva |
| `disk.rs` | Reemplazar un archivo entero o no tocarlo: lo usa todo lo que guarda |
| `yaml/io.rs` | Cargar, validar, respaldar y guardar. **Nada aquí escribe a consola: no hay** |
| `yaml/recover.rs` | Si al arrancar la biblioteca está dañada, volver a la última copia sana y apartar lo dañado con otro nombre |
| `yaml/presets.rs` · `crates/datefmt` | Los cuatro formatos de fecha, y la vista previa en vivo de cualquier formato |
| `yaml/date_blocks.rs` | Un formato de fecha como bloques, ida y vuelta |
| `yaml/form.rs` | Expansiones con preguntas (`khipu.questions`), y la lectura sin ejecutar del formato de la 0.0.11 |
| `folders.rs` | Carpetas, a dónde se puede mover y cambios de prefijo, derivados de los disparadores reales; los planes no tocan disco |
| `transfer.rs` | Exportar e importar entre máquinas |

**Pantallas** (`screens/`, ninguna toca el disco ni abre ventanas: todas llaman a `AppState`)

Cómo llega una pantalla al modelo, qué sobrevive al cierre de la ventana, y cómo van las teclas, los
diálogos y el foco está en la cabecera de `screens/mod.rs`.

| Archivo | Qué manda |
|---|---|
| `main_window.rs` | El marco, el icono y el nombre, la página que toca, los mensajes de arriba y lo que va encima |
| `keys.rs` | Todos los atajos de teclado en una tabla |
| `library/` | La pantalla principal: `header.rs` la barra, `rows.rs` y `face.rs` las filas y tarjetas, `plan.rs` dónde va cada una, `travel.rs` cómo viajan, `drag.rs` arrastrar, `pair.rs` juntar dos, `marquee.rs` elegir varias, `menu.rs` y `dialogs.rs` |
| `editor/` | Crear y editar una expansión: `writing.rs` el texto con sus píldoras, `question.rs` y `date.rs` sus burbujas, `blocks.rs` la fecha por bloques, `preview.rs` la vista previa, `foot.rs` lo de abajo |
| `island/` | La isla del pie: el «+», los mensajes con Deshacer o con ✕, las acciones sobre lo elegido y las carpetas donde soltar. Un solo cuerpo cuyo contenido cambia |
| `folder/` | Las opciones de una carpeta: renombrar, borrar |
| `settings/` · `tips/` · `welcome/` · `news.rs` | Ajustes, Consejos, la primera vez y «Novedades» (no es el changelog) |
| `trial.rs` | El campo para probar un activador, en Ajustes y en la bienvenida |
| `transfer.rs` | Elegir qué se exporta o se importa, y revisar lo que no se puede usar |
| `launcher.rs` · `questions.rs` | El launcher y las preguntas de una expansión |
| `shots.rs` · `journey.rs` | Las capturas y películas de las pruebas (`SHOTS=<carpeta>` las guarda), y Khipu recorrido de principio a fin en una prueba |

**La base de la interfaz** (`crates/kit`): los colores y la letra (`theme.rs`, `label.rs`), las medidas
(`metrics.rs`), el movimiento (`motion.rs`, `glide.rs`, `letters.rs`, `unfold.rs`, y `turn.rs` el paso de un tema a otro) y cada control. `shots.rs` los
dibuja con el renderizador de verdad y sin ventana.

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

- Rust estable con `rustup`, edición 2024.
- Windows en español: Ctrl+A es *Abrir*, no *Seleccionar todo*.
- Al probar con gestos sintéticos, re-enfocar la ventana antes de cada gesto y de cada captura:
  `PrintWindow` devuelve un fotograma viejo si la ventana no está al frente.
