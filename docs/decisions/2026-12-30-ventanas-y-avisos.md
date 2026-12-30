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

## La barra rápida, las preguntas y su aviso

- La ventana es de acrílico, que es lo que Windows pone en lo que aparece y se va (su búsqueda, sus menús);
  Mica queda para la ventana principal. Lleva también el borde fino del sistema, que GPUI quita. GPUI no
  ofrece acrílico: se pide a Windows en `shell/launcher.rs`.
- El acrílico solo no basta: con el tema oscuro sobre una página blanca queda un gris medio (`#8A8483`), y
  las palabras no se leen. Encima va un 85 % del color de la página (`Theme::floating`). Con 80 %, el texto
  secundario de una fila elegida se quedaba en 4,48:1 en el tema claro. Lo vigila una prueba con los colores
  medidos en ventanas reales, sobre blanco, negro y colores fuertes.
- El `Blurred` de GPUI se descartó: es el desenfoque de Windows 10.
- En ultra oscuro, contraste alto, el tema oculto y un Windows sin Mica sigue siendo de un solo color.
- Los botones van en la misma franja que en los diálogos. El título de las preguntas sigue en 14, porque sale
  volando de la fila elegida, que tiene ese tamaño.

## Lo demás

- Las etiquetas que salen al pasar el ratón tienen el aire de las de Windows: 9 a los lados y 30 de alto. Los
  6 de arriba y 8 de abajo de Windows son aquí 7 y 7, porque `Label` ya centra las mayúsculas en su línea.
- Los menús, los globos del editor y los mensajes junto al «+» se revisaron y ya estaban al nivel: siguen opacos,
  porque viven dentro de la ventana. Los avisos de que Khipu no pudo abrir son los del propio Windows.
