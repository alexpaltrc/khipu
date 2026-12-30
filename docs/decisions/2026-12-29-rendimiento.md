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
| Dejar fuera del programa los lectores de JPEG, WebP, TIFF, EXR y demás formatos, que GPUI trae por defecto y Khipu no usa (`default-features = false`) | 10,09 MB | 8,45 MB | Se queda. La ventana sale idéntica punto por punto |
| Avisar a la app solo del clic en el icono de la bandeja, y no de cada paso del puntero | se despertaba en cada paso | dormida | Se queda. Comprobado con una prueba de cada tipo de aviso; el gasto no se midió |
| Adelantar el respaldo o la revisión de copias viejas en otro hilo | unos 11 ms por guardado con 100 expansiones | — | Descartado sin construir: es casi todo disco (copiar y asegurar el respaldo, revisar las 20 copias, reemplazar el archivo), no se percibe y es lo que protege el trabajo |
| Compilar GPUI, la letra y el dibujo para velocidad (`opt-level = 3`) en vez de para tamaño | 283 ms al abrir, 891 ms de procesador | 282 ms, 938 ms | Descartado: no se nota y pesa 0,74 MB más |
| Respaldar con un enlace al archivo en vez de una copia | — | — | Descartado sin construir: una edición a mano del original podría cambiar también el respaldo, y no existe en FAT |

Ya estaban bien y no se tocaron: buscar (0,2 ms con 100 expansiones, 2,4 con 1000), abrir la lista de la
barra rápida (0,1 y 1,2 ms), cada tecla que se escribe en otros programas (unos 5 µs), abrir la ventana
(283 ms desde cero, 60 ms al volver) y el reposo (0 ms de procesador en 3 s con la ventana abierta).

Abrir y cerrar la ventana 261 veces seguidas no hizo crecer nada: 80 → 82 MB y 554 → 555 identificadores, y
volver tardó lo mismo al principio que al final (47 ms).
