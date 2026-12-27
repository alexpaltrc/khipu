# Revisión de Khipu Dev · 27 de diciembre de 2026

Partí de `a902420` en la rama `mejoras-autonomas-2026-12-27`. La copia de prueba inicial fue Khipu Dev 0.0.14.2. La edición de uso diario quedó intacta.

## Guardado

Al guardar una biblioteca o exportar a un archivo, Khipu podía vaciar otro archivo que tuviera el mismo nombre con la terminación adicional `.tmp`. Ahora reserva un archivo propio para cada escritura y solo limpia el que consiguió crear. Si el destino está bloqueado, ambos originales se conservan. La prueba comprueba los contenidos y el número de archivos tras guardar dos veces y provocar un bloqueo.

## Revisión inicial

La migración a GPUI ya se completó. Revisé el historial, el código y las dependencias sin encontrar egui activo. También revisé el cierre de ventanas, la espera del portapapeles, el aviso entre hilos, los diálogos de archivos y las solicitudes de dibujo en reposo. El guardado sigue esperando a que el disco confirme la escritura. Queda por medir esa espera en unidades lentas.

Primera comprobación completada con 506 pruebas superadas, 13 omitidas y ningún fallo. Compilación y análisis sin avisos. Windows volvió a abrir Khipu Dev 0.0.14.3.

## Búsqueda y lectura

El buscador deja de revisar textos que ya no pueden aparecer entre los primeros 200 resultados. Si hay una coincidencia mejor al final de la biblioteca, conserva su prioridad. Para dibujar cinco filas ya no prepara todas las coincidencias una y otra vez.

Medí la parte que ordena los resultados con 10.000 expansiones ficticias, cada una con «Saludos cordiales» repetido veinte veces y un activador que comienza por «;firma». Usé la mediana de nueve rondas de cien búsquedas, con la versión anterior y la nueva seguidas. Los tiempos no incluyen abrir ni dibujar la ventana.

| Consulta | Antes | Después |
| --- | ---: | ---: |
| Sin escribir | 9,05 µs | 0,15 µs |
| firma | 529 µs | 9,93 µs |
| saludos | 1.424 µs | 580 µs |
| zzz | 2.494 µs | 2.197 µs |

En la biblioteca y el buscador, la fecha distingue ahora la parte que se buscó. El resaltado también reconoce la sigma al final de una palabra griega. Una prueba compara la misma fecha al escribir «dic» y «diciembre». Comprobé las capturas al 100 %, 125 %, 150 % y 200 %, el subrayado en alto contraste y una línea con hindi, acentos y un emoji en color. Las 22 capturas previas del buscador coincidieron con las nuevas en los casos sin cambios visuales.

Segunda comprobación completada con 507 pruebas superadas, 13 omitidas y ningún fallo. Compilación y análisis sin avisos. Windows volvió a abrir Khipu Dev 0.0.14.4.

## Selección y listas grandes

Al elegir varias expansiones, la biblioteca aprovecha las posiciones que ya conoce. Cambiar de carpeta, buscar o filtrar por favoritos sigue actualizando la lista. En una biblioteca de 2.000 expansiones, 100 cambios seguidos de selección pasaron de 55 a 1,4 milisegundos. Esta prueba mide el trabajo de la lista sin incluir el tiempo entre clics.

Mostrar u ocultar la última fecha ya no obliga a preparar la lista dos veces. Probé la misma consulta dentro de un minuto y al pasar al siguiente, con fechas y sin ellas. Para acortar las vistas previas largas, Khipu deja de contar al llegar al límite. Comprobé ese corte justo después de un emoji.

## Alcance de las comprobaciones

Revisé la elección de fuentes de Windows y sus alternativas, la alineación de las mayúsculas y los iconos, el fondo Mica, los temas opacos, la barra de título y el ajuste al espacio disponible. Conservé los efectos y los bordes de Windows. Queda por observar el traslado entre monitores físicos con escalas distintas. Tampoco se simuló una interrupción eléctrica ni se escribieron expansiones con el teclado real en programas de uso diario.

## Resultado final en el equipo

Khipu Dev 0.0.14.5 quedó instalada y Windows la volvió a abrir. La revisión de código y la compilación terminaron sin avisos. La tanda general terminó con 510 pruebas superadas y 13 omitidas. De esas 13 ejecuté tres por separado y pasaron las tres. Probé la inserción en campos de prueba, el cuadro «Guardar como» y dos aperturas y cierres de una ventana oculta con los gráficos de Windows. Las otras diez incluyen procesos auxiliares, pruebas con teclado real y un ejemplo de documentación.

En la bandeja, Windows registró 0 milisegundos de procesador en ocho segundos tanto en la 0.0.14.4 como en la 0.0.14.5. La memoria observada fue de 31,9 y 32,0 MB, respectivamente. La muestra es breve y no demuestra un ahorro en reposo.

## Segunda revisión · Copias de seguridad

Reproduje una pérdida de archivos con una biblioteca ficticia. En una carpeta con 23 copias puse además dos archivos sueltos y una carpeta con dos archivos de prueba. Al conservar las últimas 20 copias, la versión anterior borró los cuatro archivos de prueba. Tras el cambio, los cuatro conservaron su contenido y quedaron 20 copias. No usé la biblioteca personal.

La limpieza reconoce las copias por su nombre y contenido. Deja en paz las carpetas con otros archivos y evita recorrer enlaces a otras carpetas. La copia recién hecha siempre conserva su sitio, aunque el reloj del equipo se atrase. Una copia nueva solo aparece como terminada cuando se han guardado todos sus archivos. Simulé el fallo del segundo y comprobé que el primero seguía intacto y que no quedó una copia a medias en la lista.

En Khipu Dev 0.0.14.6 pasaron 512 pruebas y se omitieron 13. La compilación y el análisis terminaron sin avisos. Windows volvió a abrir la aplicación.

## Segunda revisión · Importar y exportar

Los nombres largos de carpeta podían parecer iguales si solo se diferenciaban al final. Ahora se ve el nombre completo al dejar el puntero sobre el texto recortado. También se pueden leer así los activadores largos de la lista de expansiones que no se importarán. Verifiqué que Windows sigue recibiendo el nombre completo para Narrador. No escuché la lectura en voz alta.

Comparé 58 capturas en reposo con las anteriores. En 46 no cambió ningún píxel y en las 12 de hindi cambiaron dos o tres píxeles por captura, sin desplazamiento apreciable. Comprobé la aparición de la ayuda al 100 %, 125 %, 150 % y 200 %.

Con 10.000 expansiones ficticias distribuidas entre 1.000 carpetas, elegir la mitad de las carpetas dejó exactamente 5.000 expansiones en el mismo orden. El filtrado pasó de 79,3 a 4,4 milisegundos en la primera comparación y tardó 5,1 en la repetición. La medición excluye la escritura en disco.

Khipu Dev 0.0.14.7 quedó instalada y abierta. Pasaron las 514 pruebas generales y tres adicionales de Windows, sin fallos. Las otras diez quedaron fuera por los motivos indicados antes. La compilación y el análisis terminaron sin avisos.
