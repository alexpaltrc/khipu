# Revisión de Khipu Dev · 27 de diciembre de 2026

Partí de `a902420` en la rama `mejoras-autonomas-2026-12-27`. La copia de prueba inicial fue Khipu Dev 0.0.14.2. La edición de uso diario quedó intacta.

## Guardado

Al guardar una biblioteca o exportar a un archivo, Khipu podía vaciar otro archivo que tuviera el mismo nombre con la terminación adicional `.tmp`. Ahora reserva un archivo propio para cada escritura y solo limpia el que consiguió crear. Si el destino está bloqueado, ambos originales se conservan. La prueba comprueba los contenidos y el número de archivos tras guardar dos veces y provocar un bloqueo.

## Revisión inicial

La migración a GPUI ya se completó. Revisé el historial, el código y las dependencias sin encontrar egui activo. También revisé el cierre de ventanas, la espera del portapapeles, el aviso entre hilos, los diálogos de archivos y las solicitudes de dibujo en reposo. El guardado sigue esperando a que el disco confirme la escritura. Queda por medir esa espera en unidades lentas.

Primera comprobación completada con 506 pruebas superadas, 13 omitidas y ningún fallo. Compilación y análisis sin avisos. Windows volvió a abrir Khipu Dev 0.0.14.3.
