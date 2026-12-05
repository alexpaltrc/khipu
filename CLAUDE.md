# Khipu

GUI de escritorio (Rust + egui) para espanso en Windows. Convive con `espansod.exe`.
Antes se llamaba *Espanso Manager*; desde el 2026-10-05 es **Khipu** en todo (decisión de Alex).
El repo es `github.com/alexpaltrc/khipu` (GitHub redirige la dirección vieja `espanso-manager`).

Este archivo es la memoria del proyecto: lo leen las sesiones en el equipo de Alex y las de
Claude Code en la nube. Sigue el estándar personal de Alex (skill `alex-vibecode`) en todo el
proyecto y en cada conversación; cuando el skill cambia, manda su versión más reciente y el
proyecto se revisa para seguirla. La nube no ve ese skill, así que lo esencial va aquí.

## Cómo trabajar con Alex

- Alex no programa: usa cada día la versión más reciente (Khipu Dev) para encontrar bugs e ideas.
- Informes **en español**, resumidos, para alguien no técnico, y honestos: lo que no se pudo
  medir se dice que no se pudo medir. Al cerrar un cambio, decir exactamente qué probar.
- **Lo que lee el usuario dice qué hay de nuevo y nada más** (decisión de Alex, 2026-11-22):
  novedades, notas de versión, consejos y mensajes, en palabras de quien usa la app. Nunca el
  porqué técnico ni cómo funciona por dentro («ya se respetan las líneas en blanco entre
  párrafos», no «ya no se pegan al expandir»). El detalle técnico va solo en `CHANGELOG.md`.
- Prioridades, en orden: ultraminimalista, ultra simple, moderno, nativo de Windows 11,
  rendimiento medido, elegancia. Ante la duda, la opción más simple.
- Cada pantalla se sigue empujando a ser **más agradable a la vista, más satisfactoria de usar y
  más fácil de entender de un vistazo**; proponer ideas por iniciativa propia, y arreglar un
  detalle en todos los sitios que muestran lo mismo, sin esperar a que Alex lo note.
- **Que todo se sienta mágico** (el sello de Alex, skill `alex-vibecode` sección 2). La magia
  también es comportamiento, no solo animación:
  - Cero curva de aprendizaje, respuesta inmediata y un gesto discreto que confirma lo hecho.
  - Partir de la sensación; tocar la cosa real, no un símbolo; nada aparece de la nada ni se
    esfuma; el cambio fluye, no salta.
  - Una firma que se repite (la isla, sus colores de firma fijos, no el acento) y capas sutiles.
  - Más magia, menos interfaz: un gesto o una lógica que adivina antes que un botón nuevo; gestos
    que ya se saben en Windows; el trabajo nunca se pierde (todo se deshace).
  - Sutileza: antes de un efecto nuevo, mirar cuántos hay y si un buen comportamiento basta.
  - **Se elige viéndolo**: tres o cuatro caminos con nombre y vista previa, uno recomendado; el
    aspecto y el movimiento se eligen por separado.
  - **Al cerrar cada cambio o fase, dos ideas mágicas** para Khipu, una o dos líneas cada una,
    con recomendación. Se proponen, no se construyen, hasta que Alex elija.
- **Repositorio público con GPL**: Alex decidió dejarlo así (2026-11-23), aunque el estándar pide
  privado y sin licencia. No proponerlo de nuevo.
- **Mica: sí** (decisión de Alex, 2026-11-23; antes se había descartado el 2026-11-14 por coste y
  por cómo se ve con fondos llamativos). En la ventana principal desde el 2026-11-24
  (`app::page_fill`); el tema oculto, «Ultra oscuro» y contraste alto siguen opacos.
- **Workspace de crates: sí** (decisión de Alex, 2026-11-24), como pide el estándar. Desde ese día
  el `Cargo.toml` de la raíz es el workspace y la app es su primer miembro, en la misma raíz (las
  rutas de scripts, CI y nube no cambian); `vendor/` queda fuera. Los demás crates viven en
  `crates/` (entran solos en `members`). Va a un crate lo que es Rust puro, para que sus pruebas
  corran también en Linux; lo que toca Windows se marca `#[cfg(windows)]`. Desde el 2026-11-30:
  `khipu-i18n` (las cadenas) y `khipu-datefmt` (la vista previa de fechas). Los siguientes
  candidatos (`yaml/`, `folders.rs`) aún dependen de pantallas y hay que separarlos antes.
- **Fusionar carpetas arrastrando una sobre otra: no** (2026-11-24). Hay pocas formas de ver
  carpetas y se volvería un problema. No proponerlo de nuevo.
- Expansiones con formato (negritas, listas) se probaron y se descartaron (2026-11-22): mucho
  trabajo y una experiencia que no se puede asegurar. El porqué, en `docs/roadmap.md` («Decidido:
  expansiones sin formato»). No proponerlo de nuevo salvo que Alex lo pida.
- Código, comentarios y commits en inglés; documentación en español; la app en cuatro idiomas.

## Estado

- **Última versión publicada: 0.0.11** (etiqueta `v0.0.11`, GitHub Releases el 2026-12-02; el
  paquete de la Store lo sube Alex).
- **Pendiente de Alex**: cómo se crean la fecha y la hora dentro de una expansión (un solo sistema
  de «elementos»). Alex prefiere de momento el 9 · Piezas sueltas (ronda 3); la ronda 4, arriba de todo en `docs/disenos/elementos.html`, pule sus detalles, contexto en `docs/roadmap.md`. No
  construir hasta que decida; recordárselo cuando venga al caso.
- Decidido el 2026-11-22: sin panel de detalle (clic en la fila abre el editor), sin «Copiar
  texto» (fue un error añadirlo; no proponerlo de nuevo) y soltar en carpeta con la isla que sale
  del «+» (`ui/drop_island.rs`).
- **En curso: `0.0.12-dev`**. Sin publicar hasta que Alex lo pida. El
  `-dev` se quita en el commit que publica, y ese commit lleva la etiqueta de la versión.
- **Microsoft Store**: Store ID `9NXXV15RJ94T`, `https://apps.microsoft.com/detail/9NXXV15RJ94T`.
  Pública desde que se aprobó el envío 2 (0.0.6). Cada actualización es un envío nuevo con
  versión mayor (cuarto número en 0). Lo de Partner Center lo hace Alex (`docs/store/GUIA.md`).
- En uso diario por compañeros de trabajo de Alex.
- Tema oculto «I got chiiills», con dos L, desde 0.0.6 (↑ ↑ ↓ ↓ ← → ← → en Consejos; en disco
  va como `Light` + `khipu_theme`; tiñe la barra de título con `DWMWA_CAPTION_COLOR`). El README
  lo esconde tras dos spoilers `<details>`.

## Estable y Dev

Dos copias instaladas, ambas MSIX, con identidad y datos propios. Nunca se abre el exe suelto de
`target/`.

- **Estable: «Khipu», la de la Microsoft Store.** La que Alex usa a diario, como cualquier
  usuario, con sus ajustes y expansiones de verdad. Siempre instalada: si falta (p. ej. tras
  formatear), se resuelve antes que nada abriendo su página de la Store para que Alex la instale;
  Claude no la instala a mano. Solo cambia cuando se publica una versión y la Store la entrega.
  Mientras se trabaja no se cierra, no se abre ni se toca.
- **Dev: «Khipu Dev»** (`AlexPalacios.Khipu.Dev`, publicador `CN=Alex Palacios Dev`). Donde
  llega cada cambio y donde Alex lo prueba cuando quiere, solo con datos de prueba: nunca los
  ajustes ni las expansiones de Alex. Lleva «DEV» en el icono (pastilla ámbar, `src/icons.rs` y
  los logos de la MSIX en `build-msix.ps1`) y «Khipu Dev» en el título (`install::is_dev`).
  Firmada con un certificado de desarrollo creado en el equipo de Alex (`CurrentUser\My`) y confiado solo ahí
  (`LocalMachine\TrustedPeople`, `packaging/trust-dev-cert.ps1`, una vez, con UAC). Sin modo de
  desarrollador. Sus datos: `%LOCALAPPDATA%\Packages\AlexPalacios.Khipu.Dev_6pha5dhx37rs8\LocalState`.
- **No corren las dos a la vez**: comparten el mutex de instancia única (dos espanso escribirían
  doble). Para probar Dev, Alex cierra la estable; Claude no la cierra por él.
- **Actualizar Dev**: `packaging/update-dev.ps1` (`git pull`, compila, firma, instala encima con
  el cuarto número +1). Al terminar cualquier cambio en el equipo de Alex, correrlo con
  `-NoPull` y decir en una línea que ya está actualizada. No la abre: la abre Alex cuando quiera
  probar. Si Claude la cerró y estaba abierta, la vuelve a abrir.

## Bajar y subir cambios

Hay una conversación en el equipo de Alex y otra en la nube (celular). Para que no choquen:

- **Al empezar** (en el equipo de Alex), antes de cualquier otra cosa: `git pull`, unir a `main`
  las ramas de la nube cuya CI pasó, actualizar Khipu Dev, y decir en una línea qué llegó.
- **Con cada mensaje** (en el equipo de Alex), `.claude/hooks/cloud-check.sh` baja en silencio lo
  nuevo de GitHub (como mucho cada 10 minutos) y avisa si `origin/main` va por delante o hay ramas
  de la nube sin unir. Cuando avisa, eso va primero, igual que al empezar.
- **Al terminar**, subir el trabajo: en el equipo de Alex, `git push` a `main`; en la nube, a su
  rama propia con PR, sin tocar `main`.

## Dónde corre la sesión

Khipu es **solo para Windows**: el crate no compila para Linux, y sus pruebas tampoco corren ahí.

**En el equipo de Alex (Windows):** todo. `cargo build --release`, `cargo test`, medir sobre el
binario, actualizar Khipu Dev, construir la MSIX de la Store.

**En la nube (Linux, `CLAUDE_CODE_REMOTE=true`):** el gancho de inicio instala el destino
`x86_64-pc-windows-msvc`, y con eso:

- `cargo wcheck` — compila (sin enlazar) todo el crate y sus pruebas para Windows. Es la
  verificación que sí se puede hacer en la nube: tipos, préstamos y warnings.
- `cargo test -p khipu-i18n -p khipu-datefmt` — las pruebas de los crates de `crates/`, que sí
  corren en Linux.
- No se puede: ejecutar las pruebas de la app, abrirla, medir, ni tomar capturas. Decirlo así en
  el informe, nunca darlo por probado.
- **GitHub Actions** (`.github/workflows/ci.yml`) compila en Windows, corre `cargo test` y deja
  `Khipu.exe` como artefacto. Es la prueba real: leerla con `gh run list` / `gh run view` antes
  de decir que pasó. Un cambio no está terminado si la CI falla.
- Al terminar, el trabajo llega a Khipu Dev la próxima vez que Alex abra la conversación de su
  equipo. Decírselo en el informe.

## Organización

```
Vibecode\Khipu\          este repo (solo código y documentos)
├─ src/                  la app (mapa abajo)
├─ crates/               lo que es Rust puro: i18n (las cadenas) y datefmt (fechas)
├─ assets/khipu/         el paquete de identidad, tal cual se entregó
├─ vendor/               eframe y epaint con un cambio cada uno (vendor/README.md)
├─ packaging/            MSIX (Store y Dev), certificado Dev, actualizar Dev, avisos de terceros
├─ docs/                 capturas del README, roadmap, maquetas pendientes (docs/disenos/) y Store (docs/store/)
├─ web/                  el sitio de presentación, estático (web/README.md)
└─ .github/ .claude/ .cargo/   CI, arranque en la nube, alias `cargo wcheck`
```

- Fuera del repo, en `Documentos\Vibecode Archivos\Khipu Archivos\`: el material de marca
  (videos, campaña e imágenes de la Store, paleta). No es código; no traerlo de vuelta.
- Nada personal entra a git: las expansiones de Alex viven en el LocalState de Khipu Dev.
- Versiones publicadas: GitHub Releases, etiquetas `v0.0.1` a `v0.0.11`. Desde la 0.0.5 el ZIP se
  sube como `Khipu-Portable-<versión>.zip`, con guiones (GitHub cambia los espacios por puntos).
  Lleva una carpeta `Khipu <versión>/` con solo `Khipu.exe` y `Program Files/`.
- `PRIVACY.md` en `main` es la política de privacidad de la Store: no moverlo.
- Datos: `.khipu/` (era `.espanso-manager/` hasta 0.0.4; sin migración).
- **MSIX**: `packaging/build-msix.ps1` (`-Channel Store` por defecto, `-Channel Dev` para Khipu
  Dev). Sale en `target\msix\out\`. Toma espanso del ZIP portable de la última versión de GitHub
  Releases (se baja una vez a `target\msix\`), o de `-RuntimeZip`. La de la Store va sin firmar
  (la firma la Store) con `AlexPalacios.Khipu` / `CN=A3B4D4CD-AECB-4B6D-9268-AEAB19F8F17B`; no
  instalarla en un equipo que la vaya a recibir de la Store. Canales: Store, winget (solo fuente
  msstore) y el ZIP.
- **Icono**: el paquete de identidad (2026-10-05) vive tal cual en `assets/khipu/` (su
  `README.md` e `inventario.json` describen cada archivo; no reordenarlo). El exe toma
  `app/Khipu.ico`; la MSIX copia `msix/Assets/*.png`; bandeja, ventana y bienvenida los dibuja
  `src/icons.rs` desde el vector, y sus pruebas los comparan con los PNG del paquete.

## Mapa del código

Cada archivo de `src/` abre con una cabecera `//!` que dice qué le toca decidir, qué
invariante sostiene y qué **no** va ahí. Léela antes de editar el archivo; esta tabla es
solo el índice para saber cuál abrir.

**Arranque y estado**

| Archivo | Qué manda |
|---|---|
| `main.rs` | El orden del arranque: idioma → hook de pánico → mutex de instancia única → ventana |
| `install.rs` | Portable o instalada (MSIX): dónde están los recursos, dónde los datos, y la semilla del primer arranque |
| `app.rs` | Cuatro barrios: `AppState` (toda mutación y todo guardado), la paleta de Windows 11, la geometría de ventana y el `App` de eframe |
| `settings.rs` | `settings.json`. Las carpetas son asignaciones **por disparador**, no contenedores |
| `theme.rs` · `sysevents.rs` | Qué lleva puesto Windows, y enterarse de que cambió sin preguntárselo en bucle |
| `display.rs` | Que la ventana quepa en la pantalla en la que abre, no en la que la guardó |
| `pacing.rs` | Dónde espera cada fotograma: en el compositor (`DwmFlush`), no dentro del driver (vsync apagado) |
| `reload.rs` | Reiniciar espanso tras guardar en otro hilo: uno a la vez, y Pausa y Salir lo esperan |
| `fonts.rs` · `crates/i18n` | Las caras del sistema (Segoe UI Variable, Cascadia Mono, iconos); las cadenas en cuatro idiomas |
| `autostart.rs` · `hotkey.rs` | Iniciar con Windows, encendido desde el primer arranque y sin casilla: se apaga en Windows (clave Run en la portable, StartupTask en la instalada); el atajo global del launcher y su captura en Ajustes (encendido desde 0.0.4; su historia: `git show 58753f7:LAUNCHER-BACKUP.txt`) |

**Espanso**

| Archivo | Qué manda |
|---|---|
| `espanso_ctl.rs` | Todo lo que se le dice a `espansod`. Todo bloquea el hilo de la interfaz: nada sin plazo |
| `espanso_log.rs` · `support.rs` | El último error de espanso, guardado antes de cada arranque; el archivo de registros de Ajustes › Ayuda |
| `config_patch.rs` | Retoques quirúrgicos al `default.yml` de espanso, que es archivo ajeno |
| `exclusions.rs` | «No expandir en»: el único archivo propio en la carpeta `config` de espanso (`enable: false` por programa) y los programas abiertos para elegir |
| `tray.rs` | Icono, menú y los dos hilos que siguen vivos cuando no hay ventana |
| `icons.rs` | El pájaro de Khipu rasterizado desde el vector al tamaño de cada superficie, y sus tonos |
| `paste.rs` | Pegar un texto en la ventana de enfrente como Win+V: portapapeles, Ctrl+V y devolverlo como estaba |
| `textdrop.rs` | Texto soltado desde otro programa: el destino OLE de la ventana, que lo guarda para el siguiente fotograma de la lista |

**Los datos del usuario**

| Archivo | Qué manda |
|---|---|
| `yaml/model.rs` | La forma de `base.yml` y la promesa impresa arriba: lo que no se puede mostrar se conserva |
| `yaml/io.rs` | Cargar, validar, respaldar y guardar. **Nada aquí escribe a consola: no hay** |
| `yaml/presets.rs` · `crates/datefmt` | Los cuatro formatos de fecha, y la vista previa en vivo de cualquier formato |
| `yaml/form.rs` | Expansiones con campos por rellenar, y el ayudante que hace que espanso abra la ventana de Khipu |
| `folders.rs` | Carpetas y cambios de prefijo, derivados de los disparadores reales; los planes no tocan disco |
| `transfer.rs` | Exportar e importar entre máquinas |

**Pantallas** (`ui/`, ninguna toca el disco: todas llaman a `AppState`)

| Archivo | Qué manda |
|---|---|
| `list_view.rs` | La pantalla principal: virtualización, resaltado a un fotograma, clic que abre el editor, menú del clic derecho, arrastrar y soltar |
| `edit_form.rs` · `date_blocks.rs` | Crear y editar una expansión; armar un formato de fecha por bloques |
| `settings_view.rs` · `tips_view.rs` · `onboarding_view.rs` | Ajustes, consejos, primera vez |
| `folder_view.rs` | Las opciones de una carpeta: renombrar, borrar |
| `search_view.rs` · `controls.rs` | El launcher de expansiones; los controles compartidos |
| `form_view.rs` | La ventana que abre un formulario (`Khipu.exe --form`): sus campos y el texto resultante |
| `island.rs` | La píldora del pie: cada mensaje de Khipu, con Deshacer o con ✕; sale del «+» (que se queda al lado) o sube desde el borde de Ajustes |
| `selection_island.rs` | La píldora de elegir varias: casilla con el número, y las acciones sobre lo elegido |
| `drop_island.rs` | La píldora de soltar: al levantar una expansión sale del «+» con las carpetas como destinos |
| `whats_new_view.rs` | «Novedades»: la tarjeta que sale una vez tras actualizar; no es el changelog |
| `studio.rs` · `glide.rs` | Piezas compartidas (iconos dibujados, filtro de carpetas); el resaltado que se desliza entre controles |
| `keys.rs` · `glyphs.rs` | Todos los atajos de teclado en una tabla; los iconos Segoe Fluent |

## Reglas permanentes

- Ninguna copia de Khipu vive ni se abre desde esta carpeta: la estable viene de la Store y Khipu
  Dev se instala con su MSIX.
- Limpio desde el principio: sin archivos sobrantes, carpetas vacías ni código muerto.
- **Si un cambio hace algo más feo, no lo hagas.** La interfaz está terminada y aprobada.
- Animaciones al nivel de la isla de «Deshacer» (`ui/island.rs`): coreografiadas, con
  resortes, transformando en vez de reemplazar, revisadas cuadro a cuadro en claro y oscuro, e
  iteradas hasta que cada fotograma se vea bien (skill `alex-vibecode`, sección 2).
- El texto cortado en el borde de la ventana quita elegancia, prestigio y belleza.
- **Alineación al píxel** (revisión del 2026-11-22). Toda la letra se dibuja `fonts::TEXT_LIFT`
  más arriba de donde egui la coloca, para que quede al centro de su caja: lo que se centre en las
  letras (no en la caja) le resta esa elevación. Dos tipos de letra en una línea (Cascadia Mono
  junto a Segoe UI) van sobre la misma línea base con `controls::baseline_drop`, nunca centrados.
  Las pruebas `capitals_stand_in_the_middle_of_their_line` y `code_beside_words_shares_their_baseline`
  lo vigilan; no se apagan. En las capturas se mide con palabras de solo mayúsculas
  (la tinta de una «H»), no a ojo.
- **Nada de subagentes ni workflows.** Son lo más caro del plan. Verifica tú mismo.
- Los hallazgos de la revisión se trabajan **uno por uno**, para llevar el control del
  uso del plan. No adelantarse al lote que el usuario pidió.
- Los informes al usuario van **en español**, y son honestos: lo que no se pudo medir
  se dice que no se pudo medir.
- Cada conversación termina subiendo su trabajo («Bajar y subir cambios»). Publicar una versión
  (etiqueta, GitHub Releases, Store) solo cuando Alex lo decide.
- **Las novedades de la Store van en el chat** (decisión de Alex, 2026-12-02). Al publicar una
  versión, el informe trae las «Novedades de esta versión» de los cuatro idiomas, listas para
  copiar y pegar en Partner Center. Las fichas y la guía viven solo en `docs/store/`: nunca una
  copia en `Khipu Archivos` (ahí quedaron las de la 0.0.7 y Alex pegó novedades viejas).
- **Ninguna versión sale sin su tarjeta de «Novedades» renovada** (decisión de Alex, 2026-10-29).
  Una tarjeta vieja dice a quien actualiza que no cuidamos los detalles ni usamos nuestra propia
  app. El commit que publica pone `RELEASE` (`ui/whats_new_view.rs`) en la versión nueva y
  cambia sus elementos por lo nuevo que vale la pena probar, revisados con capturas en claro y
  oscuro y en los cuatro idiomas. La prueba `a_release_carries_its_own_card` falla si la versión
  deja de ser `-dev` y `RELEASE` no coincide; nunca se apaga ni se esquiva.

## Flujo por cada cambio

1. **Verificar personalmente** contra las fuentes reales de los crates (los hallazgos de
   revisores, humanos o no, casi siempre resultan "confirmado-*con corrección*").
2. Si viene de una revisión, decir en qué se equivocó y aplicar la corrección propia.
3. Local: `cargo build --release` y `cargo test`, sin warnings.
   Nube: `cargo wcheck` sin warnings, y después el CI de la rama en verde.
4. Local: **probarlo por medición sobre el binario real**, contra el build del commit anterior
   (o el ZIP de la última versión en GitHub Releases), mismo escenario antes y después. En la
   nube no se puede: dejarlo anotado como pendiente.
   Si toca la interfaz, revisar con capturas ampliadas **alineación** (línea base entre fuentes,
   iconos junto a texto, márgenes y centrados, al píxel), **optimización** (medida) y
   **belleza** (igual o mejor que antes). Lo desalineado que se vea de paso, se dice y se arregla.
5. Local: actualizar Khipu Dev (`packaging/update-dev.ps1 -NoPull`).
6. Commit con la sección *Unreleased* de `CHANGELOG.md` al día.
7. Informar en español, incluyendo lo que quedó sin probar y por qué.

## Entorno local (Windows)

- Git en `C:\Program Files\Git\cmd`; GitHub CLI (`gh`) con la sesión de `alexpaltrc`.
- Rust estable con `rustup`, edición 2024 (desde el 2026-11-24); fuentes de los crates para verificar en
  `%USERPROFILE%\.cargo\registry\src\index.crates.io-*\`.
- Windows en español: Ctrl+A es *Abrir*, no *Seleccionar todo*.
- Las expansiones se prueban en **Brave**, nunca en el Bloc de notas, y con un disparador que
  Alex tenga de verdad (p. ej. `;fecha`).
- Al probar con gestos sintéticos, re-enfocar la ventana antes de cada gesto y de cada
  captura: `PrintWindow` devuelve un fotograma viejo si la ventana no está al frente.
