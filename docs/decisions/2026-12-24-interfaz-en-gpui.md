# La interfaz de Khipu es GPUI

- Estado: vigente
- Fecha: 24 de diciembre de 2026

La interfaz pasa entera a GPUI, escrita desde cero y no traducida
de la de egui. El motor no cambia. Ya no queda egui en Khipu: la app es `src/shell.rs`, las pantallas de
`src/screens/` y los controles de `crates/kit`. Este documento guarda la comparación que lo decidió, hecha
con un prototipo que ya se borró (está en el historial de Git). GPUI está fijado a un commit de su rama
principal (`cdd4e3f`), porque la 0.3.0 publicada no descansa nunca en reposo.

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
- **Nitidez.** El texto de GPUI es el de Windows: contra las mismas líneas dibujadas con Direct2D, ningún
  píxel se aparta más de 2 niveles de 255 (escala 100 %, claro y oscuro, nombre y cuerpo). egui se aparta
  hasta 155, porque encaja cada letra en píxeles enteros: los trazos salen más firmes y el espacio entre
  letras, desigual. La primera lectura de esta comparación contaba solo píxeles de color pleno, premiaba
  ese ajuste y daba a GPUI por menos nítido; era un error de la medida.
- **Alineación en GPUI**: mayúsculas centradas a un píxel o menos y una sola línea base entre nombre y
  activador, a 100, 125, 150 y 200 %.

## Lo observado en capturas

- Las dos ventanas son casi iguales. En GPUI las letras quedan repartidas con más regularidad; en egui
  los trazos verticales son más firmes.
- GPUI dibuja los emojis en color y usa Cascadia Mono. egui los dibuja en un tono y, en un Windows donde
  `CascadiaMono.ttf` no está en su carpeta de fuentes, cae a Consolas.
- Con la ventana opaca GPUI usa ClearType, con bordes de color. Con Mica usa grises, y así se queda: es el
  mismo texto que Direct2D dibuja en grises.

## Sin comprobar

Narrador, contraste alto real de Windows (solo se simuló), escalas distintas de 100 % en un monitor de
verdad (solo capturas sin ventana), otras tarjetas gráficas, Escritorio remoto, Windows 10, consumo de
energía y días seguidos abierta.

## Lo que la migración tenía que resolver

- GPUI no ha llegado a la 1.0: queda fijado a un commit y se sube de versión a propósito, con las pruebas.
- Si la tarjeta gráfica se pierde y no vuelve, GPUI cierra el programa, o se queda quieto sin decirlo.
  Khipu lo nota (`src/shell/graphics.rs`) y vuelve a la bandeja, donde sigue expandiendo (`src/crash.rs`).
- Una ventana no se oculta: se cierra. Lo que tiene que seguir ahí vive fuera de ella (`src/screens/mod.rs`).
- El campo de texto es propio (`crates/kit`) y soltar texto desde otro programa también (`src/textdrop.rs`).

## A favor

- El texto lo compone el motor de Windows, en cualquier idioma y con emojis en color.
- Trae capturas automáticas a cualquier escala sin abrir una ventana.
