# Khipu · Cómo funciona

Khipu vive en la bandeja, sin ventana. Mientras escribes en cualquier programa recuerda solo las últimas
letras; cuando forman uno de tus activadores, comprueba que de verdad están ahí y las cambia por tu texto.
La ventana, el buscador y las preguntas se abren solo cuando hacen falta y al cerrarse no dejan nada
encendido. Todo se guarda en archivos de tu computadora, y no hay nada que se conecte a internet.

## El camino de una expansión

1. `typing_watch/keyboard.rs` descifra cada tecla y `crates/typing` reconoce el activador en la última.
2. `typing_watch/field.rs` mira el campo y confirma que el activador está ahí. Si dice otra cosa, no se toca nada.
3. Si la expansión pregunta, `typing_watch/questions.rs` lo pide en su ventana y vuelve al mismo campo.
4. `crates/datefmt` resuelve la fecha y `typing_watch/field/put.rs` pone el texto. Lo que se tecleó mientras
   tanto espera y cae después, en orden.

Un cambio hecho en la ventana va siempre por el mismo sitio: la pantalla se lo pide a `AppState`
(`app/state.rs`), que lo guarda con `yaml/io.rs`, y este deja antes una copia de seguridad.

## Lo que nunca debe romperse

- Lo que se escribe no se guarda ni se registra en ningún sitio.
- Un archivo se reemplaza entero o no se toca (`disk.rs`). Lo que Khipu no entiende de la biblioteca se conserva.
- Una biblioteca dañada no se guarda encima: se vuelve a la última copia sana, y lo dañado se aparta (`yaml/recover.rs`).
- Un fallo no deja a nadie sin expansiones: Khipu vuelve a la bandeja (`crash.rs`).
- Sin ventana no hay tarjeta gráfica tomada ni temporizador.

El porqué de lo que costó decidir está en [`decisions/`](decisions/).

## Dónde se guarda cada cosa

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

### Arranque y estado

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

### Expandir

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

### Los datos del usuario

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

### Pantallas

(`screens/`, ninguna toca el disco ni abre ventanas: todas llaman a `AppState`)

Cómo llega una pantalla al modelo, qué sobrevive al cierre de la ventana, y cómo van las teclas, los
diálogos y el foco está en la cabecera de `screens/mod.rs`.

| Archivo | Qué manda |
|---|---|
| `main_window.rs` | El marco, el icono y el nombre, la página que toca, los mensajes de arriba y lo que va encima |
| `keys.rs` | Todos los atajos de teclado en una tabla |
| `tokens.rs` | Las etiquetas de lo que filtra una búsqueda, iguales en el campo de la ventana principal y en el del launcher |
| `library/` | La pantalla principal: `header.rs` la barra, `filter.rs` el campo de buscar y lo que ofrece, `rows.rs` y `face.rs` las filas y tarjetas, `plan.rs` dónde va cada una, `travel.rs` cómo viajan, `drag.rs` arrastrar, `pair.rs` juntar dos, `marquee.rs` elegir varias, `menu.rs` y `dialogs.rs` |
| `editor/` | Crear y editar una expansión: `writing.rs` el texto con sus píldoras, `question.rs` y `date.rs` sus burbujas, `blocks.rs` la fecha por bloques, `preview.rs` la vista previa, `foot.rs` lo de abajo |
| `island/` | La isla del pie: el «+», los mensajes con Deshacer o con ✕, las acciones sobre lo elegido y las carpetas donde soltar. Un solo cuerpo cuyo contenido cambia |
| `folder/` | Las opciones de una carpeta: renombrar, borrar |
| `settings/` · `tips/` · `welcome/` · `news.rs` | Ajustes, Consejos, la primera vez y «Novedades» (no es el changelog) |
| `trial.rs` | El campo para probar un activador, en Ajustes y en la bienvenida |
| `transfer.rs` | Elegir qué se exporta o se importa, y revisar lo que no se puede usar |
| `launcher.rs` · `questions.rs` | El launcher y las preguntas de una expansión |
| `shots.rs` · `journey.rs` | Las capturas y películas de las pruebas (`SHOTS=<carpeta>` las guarda), y Khipu recorrido de principio a fin en una prueba |

### La base de la interfaz

`crates/kit`: los colores y la letra (`theme.rs`, `label.rs`), las medidas
(`metrics.rs`), el movimiento (`motion.rs`, `glide.rs`, `letters.rs`, `unfold.rs`, y `turn.rs` el paso de un tema a otro) y cada control. `shots.rs` los
dibuja con el renderizador de verdad y sin ventana.
