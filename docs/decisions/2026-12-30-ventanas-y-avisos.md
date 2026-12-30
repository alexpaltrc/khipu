# Todas las ventanas y los avisos, al nivel de la ventana principal

- Estado: vigente
- Fecha: 30 de diciembre de 2026

Con Mica en la ventana principal, los avisos y Ajustes se veían de otra época: títulos del mismo tamaño que el
texto, botones de anchos distintos pegados a la derecha y todo sobre un mismo color.

## Los avisos y diálogos

Siguen las medidas de los diálogos de Windows 11 (`crates/kit/src/dialog.rs`), en un solo sitio para todos:

- Título de 20/28 en todos, también «Novedades», que era el único a 28.
- Los botones van en una franja propia al pie, todos del mismo ancho. Uno solo ocupa la mitad derecha. Si las
  palabras de alguno no caben en su parte (otro idioma, letra más grande), van uno sobre otro.
- Lo que se desplaza llega hasta la franja, sin un hueco en medio.
- «Ajustes» tiene el fondo de una página y no el de una tarjeta: en oscuro, sus tarjetas casi no se
  distinguían de él. En ultra oscuro y en el tema oculto sigue como estaba, porque ahí la página es casi del
  color de lo que hay detrás.
- Las listas dentro de un diálogo van hundidas, como la del cambio de prefijo.

El tamaño del título ya no se elige en cada diálogo (`heading` se quitó).
