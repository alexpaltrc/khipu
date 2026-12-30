# Qué se ha intentado para que Khipu responda antes y pese menos

- Estado: vigente
- Fecha: 29 de diciembre de 2026

## Por qué hizo falta

Un solo sitio para las cifras de cada intento, también de los que no sirvieron, para no repetirlos.

## Cómo se midió

Ryzen 5 5600G, RTX 5060, Windows 11 Pro (26300), pantalla de 2560 px a 200 Hz. Compilación optimizada
(sin LTO en las cifras de cada gesto), biblioteca inventada de 100, 1000 y 5000 expansiones, mediana de
10 a 20 repeticiones sin contar la primera. Base: `56a0843`.

## Intentos

| Intento | Antes | Después | Resultado |
|---|---|---|---|
| Leer cada expansión del archivo sin copiarla antes | 0,85 / 10,3 / 47,2 ms | 0,73 / 6,3 / 33,5 ms | Se queda |
| Al guardar, comprobar a la vez lo que se va a escribir y lo que se reemplaza (con lo anterior) | 13,3 / 34,7 / 114 ms | 11,2 / 19,9 / 79,6 ms | Se queda |
| Respaldar con un enlace al archivo en vez de una copia | — | — | Descartado sin construir: una edición a mano del original podría cambiar también el respaldo, y no existe en FAT |

Ya estaban bien y no se tocaron: buscar (0,2 ms con 100 expansiones, 2,4 con 1000), abrir la lista del
launcher (0,1 y 1,2 ms), cada tecla que se escribe en otros programas (unos 5 µs), abrir la ventana
(283 ms desde cero, 60 ms al volver) y el reposo (0 ms de procesador en 3 s con la ventana abierta).
