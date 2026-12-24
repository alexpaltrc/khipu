# ¿Pasar la interfaz de Khipu a GPUI?

Etapa 1, 24 de diciembre de 2026: un prototipo de la ventana principal en GPUI, para compararlo con la
de egui. La interfaz actual sigue siendo la de Khipu; nada se migra hasta que se decida.

- **Dónde está.** `prototypes/gpui/`, un workspace aparte. No toca `src/`. Está fijado a un commit de la
  rama principal de GPUI (`cdd4e3f`), porque la 0.3.0 publicada no descansa nunca en reposo.
- **Cómo se abre.** Khipu Dev lo instala como una segunda app, «Khipu Dev GPUI». El paquete de la Store
  nunca lo lleva.
- **Qué tiene.** Ventana, barra, búsqueda, lista, fechas y preguntas, carpetas, menús, «+», resaltado,
  Mica, todos los temas y un editor con campos de texto. Datos inventados y sin motor: no expande.
- **Cómo se quita.** Borrar `prototypes/`; `packaging/build-msix.ps1` lo detecta solo.

## Lo medido

Mismo equipo (RTX 5060, 2560 × 1440 a 200 Hz, escala 100 %), mismo tamaño (1000 × 700), mismas
expansiones, compilaciones optimizadas y de fondo, alternando una y otra. Los fotogramas se cuentan en
el compositor de Windows.

| | egui | GPUI |
|---|---|---|
| De abrir a verse (mediana de 9) | 286 ms | 286 ms |
| Memoria privada, 16 expansiones | 66–71 MB | 70–71 MB |
| Memoria privada, 5000 expansiones | 87 MB | 73 MB |
| Resaltado: del movimiento al primer cambio | 15,6 ms | 8,4 ms |
| Resaltado: hasta quedar quieto | 191 ms | 178 ms |
| Resaltado, pasada rápida: fotogramas tardíos | 5,1–5,4 % | 5,2 % |
| Rueda con 5000: fotogramas tardíos | 0,6 % | 0,9 % |
| CPU al mover o desplazar (de un núcleo) | 16–25 % | 14–23 % |
| GPU al mover o desplazar | 1,9 % | 1,9 % |
| Ventana abierta y quieta, apps instaladas (millones de ciclos por segundo) | 0,7–2,1 | 1,8 |
| Ejecutable | 7,6 MB, con todo | 5,0 MB, sin motor ni las demás pantallas |
| Crates enlazados | 135 | 249 |

- La ventaja del primer cambio del resaltado sale de adelantar su primer paso, no de GPUI: antes de ese
  ajuste GPUI daba 14,7 ms. Lo mismo debería poder hacerse en egui.
- Con 16 expansiones, la rueda da en GPUI más pausas (4 %): llega antes al final de la lista y espera
  ahí. Por eso la comparación justa es la de 5000.
- **Nitidez a 100 %**, tinta maciza sobre el total (más es más nítido): cuerpo 35 % en egui y 28 % en
  GPUI; nombres 44 y 43 %; título 60 y 61 %. En oscuro, 52 y 41 %, 62 y 59 %, 67 y 72 %.
- **Alineación en GPUI**: mayúsculas centradas a un píxel o menos y una sola línea base entre nombre y
  activador, a 100, 125, 150 y 200 %, en `prototypes/gpui/src/shots.rs`.

## Lo observado en capturas

- Las dos ventanas son casi iguales. En GPUI las letras quedan repartidas con más regularidad; en egui
  los trazos verticales son más firmes.
- GPUI dibuja los emojis en color y usa Cascadia Mono. egui los dibuja en un tono y, en un Windows donde
  `CascadiaMono.ttf` no está en su carpeta de fuentes, cae a Consolas.
- Con la ventana opaca GPUI usa ClearType, más nítido y con bordes de color. Con Mica no puede.

## Sin comprobar

Narrador, contraste alto real de Windows (solo se simuló), escalas distintas de 100 % en un monitor de
verdad (solo capturas sin ventana), otras tarjetas gráficas, Escritorio remoto, Windows 10, consumo de
energía y días seguidos abierta.

## Lo que pesa en contra

- GPUI no ha llegado a la 1.0: entre la 0.3.0 y el commit usado hay 384 commits, 55 con cambios que
  rompen.
- Si la tarjeta gráfica se pierde y no vuelve, GPUI cierra el programa, y con él las expansiones. Se
  resolvería separando el motor en su propio proceso.
- Los menús no pueden salir de la ventana, no hay campo de texto propio (el del prototipo está hecho
  aquí), no se oculta una ventana sin cerrarla y soltar texto desde otro programa hay que hacerlo aparte.
- La interfaz de hoy son unas 24 000 líneas; el prototipo, unas 4000 para una parte.

## A favor

- Sobran las copias de `eframe` y `epaint` en `vendor/`.
- El texto lo compone el motor de Windows, en cualquier idioma y con emojis en color.
- Trae capturas automáticas a cualquier escala sin abrir una ventana.

## Recomendación

No migrar todavía. En lo que se nota al usarla no hay una mejora que compense rehacer una interfaz
terminada, y el texto pequeño a 100 % sale algo menos nítido. Volver a mirarlo cuando GPUI publique su
siguiente versión, si esa versión descansa en reposo, no cierra el programa al perder la gráfica y pasa
la prueba con Narrador. Mientras tanto, llevar a la interfaz actual lo que el prototipo enseñó: la
respuesta más rápida del resaltado y Cascadia Mono donde Windows la tenga en otro sitio.
