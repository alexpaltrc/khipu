# Relevo para Claude Code · motor propio de Khipu

**Dev 0.0.12.28 · Motor y prueba de migración.** La opción de Cargo `native-dev`
permite ejecutar el mismo motor en las pruebas fuera del paquete. El
ejecutable con esta opción comprueba la identidad Dev antes de determinar
las rutas. No se debe usar como ejecutable portable o de la Store.
La compilación de Dev deja de buscar un proceso externo y el empaquetado
comprueba que solo se incluye el programa de Khipu. Los nombres heredados
que identifican las Preguntas de versiones anteriores y la ubicación de la
biblioteca siguen siendo necesarios para leer los datos existentes.

Al cambiar el activador o un prefijo, las Preguntas antiguas se validan con
el activador original y se mantienen como datos independientes del nombre
nuevo. La prueba comprueba el índice en memoria, la reapertura, la etiqueta,
la fecha, el campo multilínea, las opciones y la exportación. Si el argumento
pertenece a otro activador, guardar otra expansión no lo hace ejecutable.

Para validar en Windows sin instalar ni abrir la estable, usar
`cargo test --workspace --locked --features native-dev` y
`cargo test -p khipu --release --locked --features native-dev desktop_round_trip -- --ignored --test-threads=1`.
La segunda orden requiere un escritorio interactivo. Un proceso hijo simula
la interrupción de un hilo y verifica que reanudar no oculte el fallo y que
el buscador siga independiente. No se escriben pulsaciones ni respuestas en
los registros. El canal de la Store conserva su motor hasta autorizar la
transición. No se ha preparado un envío.

En Windows pasaron 200 pruebas del motor propio y las dos de escritorio
en desarrollo y en release. El ejecutable instalado coincidió con el de
release. La actualización de .27 a .28 conservó las seis comprobaciones de
la biblioteca, los ajustes y su respaldo. El paquete firmado pasó de
4 029 028 a 3 982 684 bytes. Solo incluye Khipu.exe como programa.
En la .28 se abrió el buscador sobre el diálogo de Brave, se comprobó la
lista de cinco expansiones y la vista previa de Preguntas con fecha y se
canceló. La comprobación física del activador corresponde a la .27.

**Dev 0.0.12.27 · Foco inicial en Guardar como.** El ensayo de la .26 indicaba al motor
que el nombre ya tenía el foco cuando la selección estaba lista. Al sustituir
ese aviso por los eventos reales de Windows, la .26 perdió el primer atajo.
Se observaron siete avisos, incluidos los de un botón previo al campo.
Ahora el motor ignora los botones estándar y espera la comprobación de
accesibilidad antes de contar las teclas pendientes. De esta forma también
cuenta las letras que llegaron durante la consulta.

La prueba `desktop_round_trip_save_as` observa el foco únicamente en el
proceso auxiliar. Usa la distribución de teclado activa para clasificar las
teclas de un atajo ficticio y envía los caracteres directamente al campo
del ensayo. Empieza sobre la selección original, separa las dos primeras
teclas 65 ms y termina en ráfaga. No instala un gancho de teclado ni modifica
el rechazo de teclas simuladas en la aplicación. Se ejecuta con la misma
orden de pruebas interactivas indicada más abajo.

Pasaron las 198 pruebas ordinarias y ambas de escritorio en desarrollo y
release. Se repitió el diálogo tres veces más en release. En Brave, con la
.27 instalada, se comprobó que Alt + Espacio sustituyera el nombre sugerido
por la fecha exacta y que Ctrl + Z recuperara el nombre anterior. Se verificó
la firma, la coincidencia con el ejecutable compilado y las seis comprobaciones
de integridad de Dev. Alex confirmó con teclado físico en el diálogo de
Brave que `;pedido` abrió Preguntas y reemplazó el activador correctamente.

**Dev 0.0.12.26 · Guardar como.** En la .25 el campo de nombre podía recibir texto
desde el buscador, pero el detector dependía de un patrón de accesibilidad
que faltaba en el control clásico de Windows. Ahora registra las posiciones
de la selección antes de consultar accesibilidad. Esto importa si el usuario
empieza a escribir de inmediato sobre el nombre sugerido. En una medición
la consulta tardó 316 ms y el primer carácter llegó a los 180 ms.

Al volver de Preguntas el diálogo puede seleccionar el nombre completo,
incluida la extensión. Solo se recupera el cursor anterior en el mismo
control, en un diálogo de Windows y tras comparar una huella temporal del
nombre completo. Si cambia incluso la extensión, se descarta la respuesta.
La selección final debe coincidir con el activador. La sustitución se puede
deshacer y no usa el portapapeles. No se alteran automáticamente los
formatos de fecha u hora. Para nombres de archivo sirven, por ejemplo,
`%Y-%m-%d` y `%H-%M`.

Para repetir en un escritorio interactivo, ejecutar
`cargo test -p khipu --release --locked desktop_round_trip -- --ignored --test-threads=1`.
El proceso auxiliar abre el diálogo nativo con datos ficticios. El ensayo
envía caracteres solo al control propio, avisa al motor y simula la respuesta
de Preguntas. Incluye cancelar, cambiar de ventana, modificar el nombre o la
extensión, deshacer y comprobar el contador del portapapeles. Nunca pulsa
Guardar. No prueba el teclado físico ni todas las variantes de diálogos.

Pasaron 198 pruebas ordinarias en desarrollo y en release. Una ejecución
interactiva se interrumpió porque Rich Edit aún no ofrecía el cursor antes
de abrir el diálogo. Después pasaron tres ejecuciones completas consecutivas
en release. En Brave se comprobó con la .26 instalada el contenido del campo
de nombre tras insertar fecha, texto simple y Preguntas desde Alt + Espacio.
Se canceló el guardado. La firma es válida, el ejecutable instalado coincide
con release y no había ningún proceso de Espanso. Las seis comprobaciones
de archivos de Dev y de su copia de recuperación coinciden con la .25.

Referencias de Microsoft sobre [consultar la selección](https://learn.microsoft.com/windows/win32/controls/em-getsel),
[seleccionar un intervalo](https://learn.microsoft.com/windows/win32/controls/em-setsel)
y [sustituirlo con Deshacer](https://learn.microsoft.com/windows/win32/controls/em-replacesel).

**Dev 0.0.12.25 · comprobación del destino en Brave.** La .24 insertó ocho
caracteres en el campo B de una página local que pasó el foco de A a B al
recuperar la ventana. Los dos campos compartían el mismo identificador de
Windows. La .25 vincula Alt + Espacio al elemento enfocado antes de abrir
el buscador, en un hilo independiente. Compara de nuevo el elemento después
de la activación y antes de pegar. Si la captura no termina en 250 ms o no se
puede confirmar el destino, no hay vía alternativa de pegado en ese control.

La prueba se repitió en la misma pestaña, con una expansión de texto elegida
con clic y una fecha elegida con Enter. Ambos cambios de campo cancelaron la
inserción. Sin redirección, A pasó de 10 a 18 caracteres y B conservó sus 8.
Con fecha y Preguntas, A pasó de 18 a 47 y un solo Ctrl + Z lo dejó en 18.
Cancelar descartó la opción elegida y al volver a abrirla apareció la inicial.
Una expansión de dos líneas dejó un salto. Al abandonar Preguntas se cerró
sin insertar. La página local se retiró tras las mediciones.

Se comprobó la firma del paquete instalado, su único ejecutable, la coincidencia
con release y la ausencia de procesos de Espanso. Las huellas de la biblioteca
y del respaldo de Dev se conservaron. No se usaron datos de la instalación de
la Store. El canal de distribución todavía mantiene la integración anterior.

**Dev 0.0.12.24 · protección de datos y de destino.** La instalación se hizo
con Dev cerrada. La firma es válida y el ejecutable coincide con el de release.
Se comprobaron por separado biblioteca, ajustes y archivo de desactivadas
tanto en uso como en la copia de recuperación. Se conservaron las huellas
y la ausencia de los dos archivos de desactivadas. No se cerró la estable.

198 pruebas ordinarias en Windows. Se simularon bloqueos exclusivos de ajustes
y desactivadas, archivos dañados e imposibilidad de crear una copia. Dev no
acepta una edición o un cambio de activador si no logra guardar sus asignaciones.
El buscador invalida una elección al pausar, reanudar o cambiar las exclusiones.

La prueba interactiva se ejecuta aparte con
`cargo test -p khipu --locked desktop_round_trip -- --ignored --test-threads=1`.
Solo llama al ejecutable de pruebas. Un proceso hijo crea dos ventanas de
Windows y tres controles Rich Edit. La prueba no instala ganchos ni registra
atajos. Se escribe en los controles ficticios por mensaje directo y se usan
las rutas reales de detección, Preguntas, comprobación de selección e inserción.
Se verificaron fecha, respuesta, dos líneas, 8.000 caracteres, campos idénticos,
cambio de ventana, cambio de cursor o contenido, pausa, cancelación, exclusión
y secuencia del portapapeles. No sustituye al teclado físico ni prueba el pegado
en cada editor web. No se debe ejecutar en un escritorio desatendido sin sesión.

**Dev 0.0.12.23 · actualización en el mismo equipo.** Se cotejaron las rutas
de la etiqueta 0.0.11. La aplicación abre la misma biblioteca. La actualización
no exige exportar ni importar. Antes de crear archivos o cargar los ajustes,
Dev conserva una copia de los archivos existentes en
`LocalState/.khipu/before-native-v1`. Se verifican los bytes y se publica el
directorio completo mediante un cambio de nombre. Si falla, el arranque se
detiene. No restaurar automáticamente una copia antigua sobre cambios nuevos.
La copia está fuera de la rotación de guardados. Sigue dentro de los datos
locales del paquete y no protege frente a desinstalarlo o restablecerlo.

Se comprobó en Windows la actualización de Dev .22 a .23. Las huellas de
`base.yml` y `settings.json` antes y después coincidieron con sus copias.
No existía `_disabled.yml` en esa instalación. En la prueba aislada sí se
incluyó, junto con Preguntas antiguas sin `inject_vars`, una fecha apagada,
texto en varias líneas, etiquetas, favoritos, una carpeta vacía, otra con
asignaciones y dos reglas incompatibles. Tras 23 guardados y un segundo
arranque, las tres copias iniciales seguían idénticas. Un fallo provocado al
copiar el segundo archivo no publicó un respaldo parcial.

La pantalla «Expansiones por revisar» aparece si se encuentran incidencias
y se puede volver a abrir desde Ajustes. No ejecuta comandos. Se comprobaron
las dimensiones con 30 incidencias a 620 × 540 en claro y oscuro y los cuatro
idiomas. Pasaron 196 pruebas locales. La actualización de una instalación
de la Store y su certificación quedan fuera de estas pruebas.

**Dev 0.0.12.22.** La revisión de importación utiliza la misma clave NFD
que el detector. Dos grafías equivalentes de café se señalan como duplicado.
Se conserva la escritura original aceptada y se distinguen cafe y CAFÉ.
Si el activador empieza o termina en un espacio, se explica en los cuatro
idiomas y se omite esa entrada para evitar que la mezcla v1 la recorte.
El archivo de origen se conserva. 192 pruebas en Windows. La misma comparación
se aplica en Dev al editar, renombrar y cambiar prefijos. Falta comprobar
colisiones en bibliotecas anteriores sin reescribirlas y repetir el cambio de
campo durante Preguntas con teclado físico.

**Dev 0.0.12.21.** Alex confirmó en la .20 que Teams abrió Preguntas pero
dejó el activador intacto y sin selección. En una prueba de foco con una
ventana temporal sin interacción física, Windows denegó la solicitud de
activación y quedó delante otro proceso. Se canceló sin insertar.
La .21 pide volver al anfitrión al pulsar Insertar, solo si Preguntas aún
está delante y el anfitrión original sigue visible y sin minimizar. Solo
afecta a Preguntas al escribir en editores de otro proceso. Antes de validar
el campo y el activador exige cuatro muestras de foco separadas por 10 ms.
No fuerza la activación. El resultado de la solicitud nunca autoriza pegar.
190 pruebas locales. Alex confirmó con teclado físico en Teams que las
Preguntas de pedido se abrieron y el resultado sustituyó al activador.

**Dev 0.0.12.20.** El aviso de foco se separó de las teclas de navegación.
Antes se esperaban 25 ms al recibirlo y se descartaban las teclas que llegaban
en ese intervalo. Ahora se consulta el cursor de inmediato y se deja la primera
tecla en la cola. Si el editor aún no ofrece cursor se reintenta una vez. Nunca
se interpreta el texto que ya estaba en el campo al tomar la referencia.
190 pruebas en Windows. La prueba de cola cubre foco antes de la escritura,
cambio de foco durante la escritura y navegación. Queda por validar con teclado
físico la secuencia completa en Teams, tanto en un borrador vacío como con
texto previo. No se ha demostrado que la pérdida del primer carácter explique
todos los casos.

**Dev 0.0.12.19.** Al volver de Preguntas se espera dentro del plazo de 600 ms
si Windows aún no identifica el editor. Una ventana ajena o un destino distinto
cancelan la operación. Tras seleccionar en un editor de otro proceso se conceden
16 ms para el repintado. Se vuelve a consultar el elemento original y se exigen
los dos extremos y el contenido exacto de la selección. Se retiró la medición
temporal. Pasaron 189 pruebas en Windows. El ejecutable instalado coincidió
con el compilado y la huella de la biblioteca de prueba se conservó.
Alex confirmó la fecha en Teams. En ese intento no se abrieron las Preguntas.
Una prueba con una ventana temporal no recuperó el destino original y se
canceló sin pegar. No se tomó como evidencia de inserción.

Comparación de los MSIX locales de Dev, sin instalar la versión anterior.
La .9 ocupaba 11.878.579 bytes e incluía dos ejecutables y nueve DLL. La .19
ocupa 4.017.902 bytes, con un ejecutable y cero DLL adicionales. El paquete
es un 66,2 % menor. La cifra mide los paquetes completos y no predice el
consumo de memoria ni el tamaño de una actualización diferencial de la Store.

**Dev 0.0.12.18.** Alex confirmó que en Teams aparecían las preguntas y quedaba
seleccionado el activador. La medición temporal de un dígito indicó que el motor
se detuvo al verificar la selección, antes del portapapeles. Al repetir solo la
selección con el editor ya activo, las nueve muestras coincidieron.

**Dev 0.0.12.17.** Se confirmó el foco en Teams con el código de Khipu en
una prueba temporal. La ventana y el editor pertenecen a procesos e hilos
diferentes. La primera escritura elimina la indicación del campo, que Windows
exponía como texto. Se midió el cambio de posición del cursor respecto al
final del documento, de −1 a +1, y un desplazamiento negativo respecto al
cursor anterior. La recuperación del inicio exige que el texto completo quepa
en las pulsaciones observadas y coincida con el texto a la izquierda del cursor.
188 pruebas pasaron. El paquete de Dev contiene un único ejecutable, Khipu.

**Dev 0.0.12.16.** La bienvenida ya usa el detector local. No crea una regla
oculta. Dev omite la configuración del servicio, los reinicios, el ayudante y
el archivo de exclusiones externo. El informe de soporte se limita a versiones,
estado y cantidades. No abre registros históricos.

187 pruebas pasaron en Windows. Se midió el selector de importación con 30
incidencias, cero, una y doce carpetas, en los cuatro idiomas, en claro y oscuro
a 620 × 540. La prueba de intercambio v1 usa un documento fijo independiente
del exportador. Verifica la conservación del original, los duplicados, el rechazo
de comandos, las carpetas y los favoritos en la mezcla, y la reapertura del
texto, la fecha desactivada y la pregunta con fecha, opción y varias líneas.

**Pruebas con teclado físico.** Alex confirmó Preguntas en Outlook clásico.
En Teams la ventana empezó a abrirse en la .17. Dev comprueba ahora
el foco de la ventana principal y del editor integrado cuando pertenecen a
hilos diferentes. La prueba de ventanas ocultas cubre el rechazo de un foco
incorrecto. La detección del foco real se verificó después en Teams.

En la .14 se abrió un archivo ficticio con una expansión normal, un formato
incompatible y un comando sin contenido. El aviso identificó las dos últimas.
Tras cancelar, la huella SHA-256 de la biblioteca de Dev seguía idéntica.

**Control de importación en Dev.** Se comprueban las entradas del archivo v1 en
memoria antes de contar los duplicados o de mostrar las carpetas. Los comandos,
activadores no válidos y formatos incompatibles se muestran por separado.
El número corresponde a la posición en el archivo. Cancelar descarta la copia.
Una versión de archivo desconocida o una propiedad desconocida en una entrada
rechazan el archivo completo. Esta comprobación no examina la biblioteca de
la Store. El buscador de Dev también comprueba la visibilidad de cada entrada.

**Dev 0.0.12.13.** Las Preguntas creadas o editadas en Dev se guardan como
`khipu.questions`. Las anteriores se leen donde están sin convertir la biblioteca
al iniciar. La exportación v1 conserva la compatibilidad con Khipu anterior.
Se cotejó la escritura de las etiquetas 0.0.7 a 0.0.11. La primera no incluía
`inject_vars`. Se probaron ambas variantes con ejemplos ficticios.

181 pruebas en Windows. El ejecutable instalado coincidió con el de release.
En el atlas de glifos se midió la proporción Σα(1−α)/Σα en ocho tamaños de
tres familias. Al 100, 125, 150 y 200 % pasó de 0,1232, 0,1035, 0,0891 y
0,0712 a 0,1102, 0,0912, 0,0800 y 0,0634. Es una medida de cobertura parcial,
no una puntuación de legibilidad. Se revisaron la lista y el editor en Dev.

**Dev 0.0.12.12 · Preguntas al escribir.** Alex confirmó con teclado físico en
Brave, Teams, Outlook y ChatGPT que la versión anterior resolvía texto y fechas.
La .12 incorpora las preguntas al mismo índice. El activador queda intacto
mientras se responde. Al volver se comprueban ventana, control, posición y texto
antes de sustituirlo. Si se cancela, el canal se cierra sin enviar una respuesta.
No usar las pulsaciones simuladas como evidencia de escritura física.

El archivo de expansiones de Dev conservó la misma huella SHA-256 tras instalar
la .12. El ejecutable instalado coincidió con release y no había espansod.
Pasaron 180 pruebas locales, entre ellas la lectura de preguntas antiguas sin
la marca de inyección y la importación de una biblioteca ficticia con carpetas,
favoritos, texto, fecha y reglas apagadas. No se ejecutaron comandos. En Brave,
desde Alt + Espacio, una pregunta con dos líneas cambió su vista previa, llegó al
campo local sin línea extra y se deshizo con un solo Ctrl + Z.

Alex probó además el activador de pedido en Brave con el **teclado físico**
y confirmó que se abren las preguntas y el resultado sustituye al activador.
En la .12 se revisaron Todas las carpetas, el desplazamiento de Consejos y
abrir y cerrar una respuesta. El paso entre títulos pasó de 62 a 42 píxeles
en la misma ventana. Quedan por probar preguntas al escribir en Teams y
Outlook, y el cambio de campo mientras se responde con el teclado físico.

En esta PC se retiraron de Dev dos pruebas Markdown que la lista nunca mostraba.
Se verificó la igualdad del resto del documento y se revirtió el cambio de avisos
de prefijo. Fue una limpieza puntual. No se debe aplicar a otras bibliotecas.

**12 de diciembre de 2026 · Dev 0.0.12.11.** La 0.0.12.10 reprodujo el fondo
negro con texto oscuro. En la .11 se verificaron la huella SHA-256, la ausencia
de procesos espansod y el fondo claro después de pasar por oscuro, ultra oscuro,
violeta y sistema. Se recorrieron las tres vistas con el botón junto a Pausa
y se dejó Compacta y Claro. No se cambiaron los ajustes globales de Windows.
El cambio de preferencia del sistema y el contraste se cubrieron con valores
simulados. Falta el cambio real de Windows con Dev abierta.

177 pruebas locales. El campo de Ajustes sustituyó el atajo de fecha al llegar la
última tecla. La ruta externa ahora fija el cursor al recibir el foco y conserva
un espacio recibido junto a la última letra. No confundir la prueba de Ajustes
con el teclado físico en una aplicación externa. Probar el primer atajo en un
campo nuevo, otro inmediatamente después, cambio de foco, pausa, exclusiones y
Deshacer. No habilitar teclas inyectadas para simular la prueba.

Se verificó la conservación semántica de un YAML ficticio con importación,
expresión regular y variable de comando, incluidos sus saltos finales. Ningún
comando se ejecutó. Esto no cubre la migración completa ni promete conservar
comentarios o formato al serializar. Quedan la evaluación por entrada, los
formularios al escribir, las pruebas externas y el retiro de las integraciones
heredadas. No cambiar el paquete de distribución hasta verificar la migración.

**12 de diciembre de 2026 · Dev 0.0.12.10 instalada.** La compilación de Dev
ya no consulta GitHub para obtener el ZIP ni incluye espansod, DLL o configuración
inicial de Espanso. El MSIX contiene un único ejecutable. Se comprobó su SHA-256
contra release y no había procesos espansod. El paquete pasó de 11.878.579 a
3.995.970 bytes. La estable y su empaquetado conservan el motor anterior.

Pasaron 172 pruebas. El arranque con biblioteca vacía y la conservación de un
archivo preexistente se probaron en un directorio temporal. En este equipo se
actualizó Dev sobre la versión anterior, sin borrar su perfil. Siguen las rutas
compatibles con YAML y el código de integración para otros canales. Falta auditar
la importación sin pérdidas, sobre todo las reglas avanzadas. No ejecutar comandos
importados. Los formularios se resuelven desde Alt + Espacio.

Se probó Alt + Espacio con una fecha en un editor local de Brave y en el cuerpo
HTML de un correo de Outlook Classic sin destinatarios. En Teams se abrió un
formulario con fecha y se canceló sin insertar. Pendientes el pegado en Teams,
los párrafos en los tres editores y la escritura física. La prueba de saltos
usó un control EDIT de Windows, con CR duplicado y una línea en blanco intencional.

**12 de diciembre de 2026. Dev 0.0.12.9 instalada y reabierta por Windows.**
SHA-256 del ejecutable idéntico al de release, sin procesos espansod. El binario
pasó de 7.323.136 a 7.326.208 bytes. CPU del proceso en ventanas de 10 segundos
sin interacción del asistente con Dev, 0 ms en una muestra de .8 y 109, 125,
94 y 109 ms en .9. Actividad del equipo sin controlar. Repetir con ambas versiones
en las mismas condiciones antes de atribuir el consumo a un cambio.

En la expansión al escribir, comprobar solo el texto
seleccionado podía dar por buena otra aparición del mismo atajo. Dev comprueba
también el campo, el cursor y los extremos de la selección, incluso después de
preparar el portapapeles. Pausar, reanudar o actualizar la biblioteca o las
exclusiones invalida lo pendiente. Se conservan los espacios de confirmación.

Pasaron 169 pruebas locales de Windows. Sonda independiente con dos controles
TextBox ocultos y dos apariciones del mismo atajo ficticio por control, 100 vueltas.
Comparar solo texto aceptó la otra posición 100 veces. Comparar los extremos con
[Compare](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextrange-compare)
la rechazó en las 100 y confirmó la correcta en las 100. Es una medición de la
API de Windows. Falta medir la app instalada y la latencia en editores reales.

Al retomar, probar en Brave local dos campos con la misma abreviatura y dos
apariciones en el mismo campo. Cambiar de campo o de ventana, pausar y cambiar
exclusiones durante la operación. Confirmar que nada se inserta en otro destino
y comprobar el portapapeles y Deshacer. Repetir en borradores ficticios de
Teams y Outlook sin enviar. No usar Bloc de notas. Revisar además el primer
atajo tras cambiar de campo o reiniciar el reconocimiento. La primera observación
fija la posición del cursor y podría omitir el primer carácter del atajo.

**Punto de reanudación, 8 de diciembre de 2026.** Khipu Dev **0.0.12.8** ya expande al escribir en otros programas ([`src/typing_watch.rs`](../src/typing_watch.rs)), sin espansod, con el diseño comprobado en Brave (resumen abajo). Alex pidió **dejar para más adelante su prueba manual escribiendo en Brave**. Las pulsaciones sintéticas no sirven para probarlo: el gancho ignora a propósito las teclas inyectadas. Pasaron 165 pruebas y la compilación release salió sin warnings. En reposo, los hilos `typing-hook` y `typing-watch` gastaron 0 ms de CPU en 20 s.

**Hallazgo por revisar, ajeno a este cambio.** Con Dev oculta en la bandeja y sin teclado ni ratón durante más de 30 minutos, el proceso gastó unos 300–400 ms de CPU cada 30 s, casi todo en el hilo `main` y en otro sin nombre. La referencia de `tray.rs` es de unos 50 ms en diez minutos. No se midió la 0.0.12.6 en las mismas condiciones, así que no se sabe desde qué cambio pasa.

**Pendientes para el final del proyecto** (decisión de Alex del 8 de diciembre):
- Sus pruebas manuales en Brave y en otros programas.
- Comprobar que una expansión deshecha con Ctrl + Z no se vuelve a expandir sola. La idea se rechazó porque debería funcionar ya así, pero hay que verificarlo.
- La idea de heredar la sangría o la viñeta de la línea queda en espera hasta entonces.

**Antes, 7 de diciembre de 2026 (tarde).** Alt + Espacio funciona con el motor propio en Dev, y el reconocimiento al escribir funciona en el campo de prueba de Ajustes. En Brave ya se comprobó, con una sonda fuera de la app, la mitad de la sustitución: encontrar el campo, verificar el atajo antes del cursor, seleccionarlo y reemplazarlo. Ver «Experimento en Brave: resultados». Faltan dos piezas: sustituir texto largo de una vez y observar lo que se escribe fuera de Khipu.

Alex autorizó usar su Brave y su perfil para estas pruebas, con páginas locales en tema oscuro y datos ficticios.

## Qué abrir

Trabaja en el checkout local de Windows `C:\Users\Alex\Documents\Vibecode\Khipu`, rama **`codex/dev-native-launcher`**. Lee primero [AGENTS.md](../AGENTS.md) y «Mi metodología», disponible en este PC en `%USERPROFILE%\.claude\skills\mi-metodologia\SKILL.md`. Los commits del motor solo están en este equipo.

| Commit | Incremento |
|---|---|
| `db65f85` | Buscador Dev, fechas y campos resueltos por Khipu, inserción directa en controles de edición compatibles. Dev bloquea el lanzamiento de espansod y las peticiones a su proceso. |
| `681d2f1` | Pegado en editores como Brave, comprobación del destino y versión completa de Dev en Ajustes. |
| `9d1c880` | Reconocedor de atajos y campo de prueba en Ajustes. Es la compilación instalada como **Khipu Dev 0.0.12.6**. |

Al entregar, comprobé la coincidencia SHA-256 entre el ejecutable instalado y el de la compilación. Había una instancia Dev y cero procesos `espansod`. Vuelve a consultar el estado al retomar: la estable puede volver a abrirse al iniciar Windows. Las pruebas se hacen con la MSIX Dev instalada y datos ficticios. Alex se ocupa de cerrar la estable si está abierta.

**Decisión de Alex sobre Git.** Continuar el motor en esta rama por separado. Hay una edición local ajena en `web/Abrir-vista-previa.ps1`. El `origin/main` observado en `c4a7628` eliminó esa web. La integración se aplazó expresamente, incluida la rama `origin/codex/localize-export-filenames`, cuya CI pasó en `047f5f5`. Conserva esa edición. Publicar, subir cambios a GitHub, integrar ramas o preparar un envío a la Store requiere autorización separada.

## Qué está probado

| Dónde | Resultado observado |
|---|---|
| Alt + Espacio, Dev 0.0.12.5 y dos ventanas locales de Brave | El pedido con fecha y un campo llegó completo en un solo pegado a la ventana original. También llegó la expansión simple. Escape y el cambio de ventana descartaron el formulario. La lista de archivos que había en el portapapeles coincidía después de pegar. Alex confirmó fechas, campos y texto simple en su uso. |
| Dev 0.0.12.6 instalada, Ajustes → Al escribir | Pulsando las teclas de `;date` en el campo nuevo apareció `2026-12-07`. Para repetirlo con otro teclado, escribe el prefijo configurado. Pegar la abreviatura la deja como texto. El campo se vacía al cerrar Ajustes. |
| Pruebas locales de Windows del commit `9d1c880` | Compilación release sin warnings. Pasaron **164 pruebas**: 144 de la app, 9 de fechas, 8 de idiomas y 3 del reconocedor. Se probaron prefijos compartidos, acentos compuestos y descompuestos, colisiones equivalentes, reinicio del contexto, pausa, pegado y una sustitución larga con salto de línea y otra abreviatura dentro. |

No hay CI remota de estos commits locales. Para repetir las comprobaciones usa `cargo test --workspace --locked` y `cargo build --release --locked`. El script `packaging/update-dev.ps1 -NoPull` incrementa la revisión instalada. En este PC, Windows también reabrió Dev con `--tray` tras actualizar y apareció un aviso de segunda instancia. Comprueba la identidad del proceso antes de volver a abrir Dev.

## Código que conviene reutilizar

- [Reconocimiento](../crates/typing/src/lib.rs). `Triggers::new` indexa los atajos. `Run::push` recibe caracteres confirmados y devuelve la identidad de la regla, la escritura original que hay que reemplazar y la longitud del separador. `Run::reset` corta la continuidad. Si un atajo es prefijo de otro, un espacio confirma el corto y se conserva en el documento. Los equivalentes Unicode duplicados se dejan escritos.
- [Campo de prueba](../src/ui/typing_trial.rs). Es la primera integración con un editor. Reutiliza la biblioteca activa, comprueba que el texto original aún coincide antes de sustituirlo y deja intactos los datos importados. Solo resuelve texto simple y fechas admitidas. Los formularios ya funcionan en el buscador.
- [Destino de Windows](../src/native_insert.rs) y [pegado](../src/paste.rs). El buscador recuerda la ventana y el control enfocado. Usa inserción directa para ciertos controles Win32 y pegado comprobado para otros. Un navegador puede compartir el mismo control nativo entre varios campos web: la identidad de ventana **no basta para borrar un atajo previamente escrito**.
- [Estado y guardado](../src/app.rs), [pausa](../src/tray.rs) y [exclusiones](../src/exclusions.rs). `touch_list` invalida el índice actual. La pausa de bandeja ya se prueba en el campo de Ajustes. El futuro adaptador externo deberá comprobar las exclusiones por ejecutable antes de observar texto.

## Próximo experimento en Brave

1. Abre una página **local** con dos campos editables y una segunda ventana como destino alternativo. Alex pidió evitar Bloc de notas. Usa texto ficticio y un atajo corto junto a otro más largo.
2. Comprueba primero si Windows permite identificar el **campo y el rango de texto confirmado** en Brave. Antes de cambiar el documento, verifica el foco, la selección y la escritura original devuelta por el reconocedor. Si el contexto cambió, conserva lo que la persona escribió. Evita borrar por número de pulsaciones.
3. Text Services Framework es una opción por evaluar. La notificación `OnEndEdit` solo da acceso de lectura, y Microsoft recomienda que un servicio modifique el texto de su propia composición. Verifica esa restricción antes de elegir la arquitectura. [Sesiones de edición](https://learn.microsoft.com/en-us/windows/win32/tsf/edit-sessions) · [OnEndEdit](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nf-msctf-itftexteditsink-onendedit).
4. Para dar el experimento por comprobado, el atajo debe sustituirse una sola vez y Deshacer debe recuperar el texto. Repite con pausa, exclusión, cambio de campo en la misma ventana, cambio de ventana, acentos y texto largo. Mantén el contenido escrito, copiado y pegado fuera de los registros. Teams y Outlook quedan para después de Brave.

## Experimento en Brave: resultados (7 de diciembre)

Se hizo con una sonda de UI Automation de unas 150 líneas, que usaba solo la crate `windows` 0.62.2 con las mismas características que la app más `Win32_UI_Input_KeyboardAndMouse`. Vivía en la carpeta temporal de la sesión, no en el repo. Trabajó con dos páginas locales: una con un `textarea` y un `input`, y otra en una segunda ventana. La sonda nunca tomó el foco ni usó el portapapeles.

| Caso | Resultado |
|---|---|
| Encontrar el campo | `ElementFromHandle` de la ventana y luego el campo con su `id` HTML, en unos 10 ms. Brave enciende su árbol accesible con la primera consulta, que puede tardar unos segundos. |
| Ventana de atrás | Una ventana tapada **no expone la página**: no hay documento ni selección. Hay que trabajar solo con la ventana de delante, que es donde se escribe. |
| Comprobar antes de tocar | Tres condiciones: la ventana está delante, `GetFocusedElement` es el campo y el cursor está vacío. Después, `GetSelection` → `Clone` → `MoveEndpointByUnit(Start, Character, -n)` devuelve el texto antes del cursor, unos 14 ms en total. La selección es del documento, no del campo: sin comparar con el elemento enfocado, otro campo devuelve el texto equivocado. |
| Rechazos | Atajo distinto, campo sin foco y ventana de atrás: no se tocó nada. Un error al leer cuenta como «no apto». |
| Seleccionar el atajo | `Select()` se aplica un momento después. Se espera, como mucho 300 ms, a que la selección sea exactamente el atajo; llegó en unos 6 ms. |
| Atajo corto | Pulsaciones Unicode (`SendInput` + `KEYEVENTF_UNICODE`) sobre la selección: `;fe` → `2026-12-07` en unos 18 ms. **Un Ctrl + Z devolvió `;fe`**, seleccionado. |
| Texto largo tecleado (≈600 caracteres, acentos, ñ, emoji y saltos) | Acentos, ñ y emoji llegaron bien. **Falló**: tardó más de 1 s, los saltos de línea no entraron y Ctrl + Z solo quitó el último trozo. |
| Texto largo pegado con `paste.rs` (659 caracteres, 3 saltos) | Con autorización de Alex para usar su portapapeles. La sonda incluyó el `src/paste.rs` real con `#[path]`, sin cambios. **Funcionó**: llegó completo con sus saltos, y **un Ctrl + Z devolvió `;fe`**. `paste()` tarda unos 314 ms, porque espera a que Brave lea y luego deja 300 ms de margen antes de restaurar. No se midió aparte cuándo aparece el texto. |
| Portapapeles de Alex | En la segunda vuelta, las 11 huellas por formato (SHA-256, sin leer contenidos) quedaron idénticas antes y después. La primera vuelta pasó de 8 a 11 formatos. Los 3 nuevos son las marcas que `paste.rs` añade a propósito al restaurar (`ExcludeClipboardContentFromMonitorProcessing`, `CanIncludeInClipboardHistory` y `CanUploadToCloudClipboard`), para que lo restaurado no vuelva a entrar en el historial de Win + V. No quedó constancia de las 8 huellas originales de esa primera vuelta. |

**Conclusión de arquitectura, ya comprobada en Brave.** El atajo se verifica y se selecciona con UI Automation, y después se pega **de una vez** con `paste.rs`: un solo paso de Deshacer, saltos intactos y el portapapeles devuelto. Las pulsaciones Unicode quedan solo como opción para un reemplazo corto sin espacios. Text Services Framework queda descartado de momento.

**Siguiente:**
1. Llevar la sonda a la app. Habría que añadir a `native_insert.rs` la verificación y la selección por UI Automation. La sonda trabajaba con el `id` HTML de la página de prueba; la app debe partir del elemento enfocado, con `GetFocusedElement`.
2. Elegir cómo observar lo que se escribe fuera de Khipu. Hay dos opciones: un gancho de teclado de bajo nivel que alimente `Run::push`, o leer el texto con UI Automation al cambiar. Hay que respetar la pausa y las exclusiones antes de observar.
3. Repetir los casos de cambio de campo, de ventana y de acentos ya dentro de Dev.

**Ideas pendientes de decisión del autor** (no construir hasta que se elijan):
- *El atajo se ilumina antes de transformarse*: durante una fracción de segundo se ve el atajo seleccionado y el texto aparece en su lugar, para que se note qué cambió y que Ctrl + Z lo devuelve.
- *Nunca escribe sobre lo que no es suyo*: si el texto antes del cursor ya no coincide exactamente, no se hace nada. La sonda ya lo cumple; falta decidir si se presenta como promesa de la app.

## Beneficios que interesa seguir midiendo

Alex quiere conocer el beneficio de cada incremento. Informa qué puede usar ya, dónde se probó y qué cifra sigue siendo una estimación. El buscador ya resuelve fechas y campos con Espanso detenido. El campo nuevo permite ensayar los atajos sin arriesgar un documento.

El MSIX Dev pasó de **11.805.688** a **11.867.511 bytes** entre las revisiones 5 y 6 (+61.823 bytes). El ejecutable de Espanso y sus nueve DLL representaban **7.671.393 bytes comprimidos**, el 65 % del paquete de referencia. Es una oportunidad futura. Queda medir el ahorro neto después de verificar la migración, además de latencia, memoria y consumo en reposo en condiciones comparables. [Registro de beneficios](roadmap.md#beneficios-y-medidas-de-referencia).

**Antes de distribuir:** comprobar importación con copias ficticias, conservar originales avanzados y explicar por entrada cualquier incompatibilidad. Los comandos importados requieren autorización. Mantener Espanso en el paquete distribuible hasta verificar el motor y la migración. La estable del PC de Alex solo se actualizará desde Microsoft Store después de la certificación.
