# Khipu · Roadmap

Puesto al día el 12 de diciembre de 2026, sobre `0.0.12-dev`. La propuesta original (7 de octubre,
sobre la 0.0.6) tenía diez puntos; la mayoría ya está hecha, a veces por otro camino. Aquí queda
qué se hizo, qué falta de cada uno y si vale la pena. Nada de lo que falta se construye hasta que
se elija.

## Motor propio en Dev

El [relevo del motor para Claude Code](relevo-motor-dev.md) recoge la compilación instalada,
las pruebas realizadas y el próximo experimento en Brave.

El buscador, el editor, los respaldos y los archivos de expansiones ya son de Khipu.
Dev también puede resolver el texto, las fechas admitidas y los formularios creados por
Khipu. Para el primer destino se usa la inserción de Windows en un control de edición:
respeta la selección, permite deshacer y deja disponible lo que se había copiado. La
identidad del control se toma al recibir el atajo. Al cerrar el buscador, Windows debe
devolver el foco a ese mismo control. En editores web, Dev comprueba otra vez la ventana y
el foco justo antes de pegar y después restaura el portapapeles.

### Expansión al escribir en Dev

Al recibir [un aviso de foco de Windows](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwineventhook),
Dev busca el cursor vacío del campo permitido. No lee el texto que ya estaba ahí.
Si el primer carácter llega antes de ubicar el cursor, se descarta esa observación
para evitar sustituir contenido anterior. El espacio que llega junto con la última
letra se conserva. Probar ambos casos con teclado físico, también tras cambiar de
campo dentro de una ventana y después de deshacer.

- En Dev, Ajustes → Al escribir permite probar atajos de texto y fecha con la biblioteca
  actual. El texto del campo se descarta al cerrar Ajustes. Un espacio confirma un atajo
  que también inicia otro más largo. La conexión a editores externos está en pruebas.
- Probar primero en Brave con disparadores ficticios, en una sesión aislada de la
  estable. Después comprobar en Teams y Outlook la selección, el texto multilínea
  largo, deshacer y el cambio de ventana justo antes de insertar.
- Evaluar Text Services Framework para observar texto confirmado, incluidas vocales con
  acento y composición, y sustituir el rango exacto del atajo en una sola edición.
  La captura de teclas físicas pierde información con teclas muertas e IME. Si el editor
  no ofrece un rango comprobable, conservar el texto escrito. [Sesiones de edición de Windows](https://learn.microsoft.com/en-us/windows/win32/tsf/edit-sessions).
- Conservar en memoria solo el sufijo necesario para los disparadores activos. Comparar
  en Unicode normalizado, preservando mayúsculas y acentos. Medir el rango de sustitución
  sobre el texto original. Cuando un disparador también es prefijo de otro, esperar el
  carácter siguiente: con un separador se usa el corto y se conserva el separador.
  Si hay varios sufijos completos al mismo tiempo, elegir el más largo.
- Pausar desde la bandeja y respetar las exclusiones por ejecutable antes de observar
  texto. Descartar el sufijo al pausar, cambiar de control o ventana, mover el cursor
  o iniciar una composición. Reanudar desde vacío. Excluir campos de contraseña.
  Los diagnósticos solo cuentan resultados y tiempos.
- Antes de distribuir, importar copias de prueba y comparar originales y resultados.
  Informar por entrada qué se admite y qué exige un formato, variable o comando pendiente.
  Conservar íntegros los originales. Ninguna prueba de importación debe ejecutar comandos.
  La retirada del runtime del paquete depende de verificar esa migración y las aplicaciones.

### Beneficios y medidas de referencia

- **En uso.** En Dev, Alt + Espacio permite responder campos, resolver fechas y pegar
  en Brave sin un proceso de Espanso. En las pruebas de dos ventanas, cancelar o cambiar
  de ventana dejó ambos editores intactos. La lista de archivos copiados se conservó.
- **A corto plazo.** Un mismo conjunto de pruebas puede definir cuándo disparar atajos
  parecidos y cómo contar acentos antes de conectar cada editor. El campo de Ajustes
  permite ensayar estos comportamientos sin escribir en un documento de trabajo.
- **Comprobado en Brave, aún sin construir en la app** (7 de diciembre). Khipu puede
  reconocer el campo donde se escribe y leer el texto justo antes del cursor, en unos
  14 ms. Solo actúa si el atajo sigue ahí. Un atajo corto se sustituyó en unos 40 ms, y un
  solo Ctrl + Z lo recuperó. Por esta vía no hace falta contar pulsaciones para borrar.
  Rechazó la ventana de atrás, otro campo y un texto distinto sin tocarlos. Un texto largo
  con saltos de línea, pegado de una vez, llegó completo en unos 0,3 s. Un solo Ctrl + Z lo
  recuperó, y el portapapeles quedó igual.
- **En Dev desde la 0.0.12.8, sin probar todavía escribiendo** (8 de diciembre). Las
  expansiones de texto y fecha funcionan al escribir en otros programas sin Espanso,
  respetando la pausa y «No expandir en». Lo nuevo no gasta nada en reposo: 0 ms de CPU.
- **12 de diciembre.** Si el mismo atajo aparece dos veces, Dev comprueba cuál se
  seleccionó. Pausar o cambiar las exclusiones invalida la expansión pendiente.
  Falta probar estas protecciones al escribir en las aplicaciones de uso diario.
- **Por medir.** La prueba escribiendo en Brave y en otros programas. También cuánto tarda
  en aparecer la expansión, cuánto gasta Brave con su accesibilidad encendida, y la memoria
  y el consumo en reposo comparados con Espanso. En reposo, Dev oculta gasta más CPU de la
  esperada en su hilo principal, por un motivo ajeno a este cambio; falta saber desde cuándo.
- **Paquete Dev.** De la 0.0.12.9 a la 0.0.12.10 pasó de 11.878.579 a
  3.995.970 bytes (66,4 % menos). La nueva Dev ya se construye sin el ZIP
  portable. La Store conserva el motor anterior hasta validar la migración. Faltan
  mediciones comparables de memoria, latencia y consumo en reposo.

## Estado de la propuesta de octubre

| # | Propuesta | Estado | Lo que falta |
|---|---|---|---|
| 1 | Accesibilidad comprobada | En parte | AccessKit está encendido y ya no hay cierre con lector de pantalla (0.0.10). Falta una pasada completa con teclado, Narrador y escalado a 150 y 200 %. |
| 2 | Deshacer y recuperar | Casi todo | La isla con Deshacer (0.0.8) y Ctrl+Z / Ctrl+Y hasta 50 pasos (0.0.10). Falta «Recuperar» desde un respaldo. |
| 3 | Nombres, favoritas y búsqueda | Casi todo | Nombre opcional, favoritas y búsqueda por disparador, nombre y texto. Falta que la búsqueda ignore acentos («reunion» encuentra «Reunión») y acepte palabras en otro orden. |
| 4 | Refinar la biblioteca | Hecho, por otro camino | Sin panel de detalle: un clic abre el editor (0.0.10); el «+» se quedó, con la isla. |
| 5 | Campos rellenables | Hecho | Preguntas en el editor (0.0.9) y la ventana propia de Khipu para responderlas. |
| 6 | Fecha dentro del texto y cursor | En parte | La fecha va dentro del texto como píldora. Pendiente cómo se elige su forma (ver «Pendiente: elementos»). No hay «Dejar el cursor aquí». |
| 7 | Crear desde texto copiado | Hecho | Ctrl+V en la lista crea una expansión con lo copiado, y soltar texto de otro programa también (0.0.11). |
| 8 | Buscador global más rico | En parte | El buscador muestra lo que escribe cada una, fechas con su valor de hoy, y crea la que no encuentra (0.0.11). Falta responder preguntas dentro del propio buscador. |
| 9 | Importar con revisión de cambios | No | Importar sigue saltándose los disparadores que ya existen. |
| 10 | No expandir en ciertos programas | Hecho | Ajustes › «No expandir en», con los programas abiertos para elegir. |

## Lo que queda, con opinión

De más a menos útil para quien usa Khipu cada día:

1. **Búsqueda que perdona** (de 3). «reunion» encuentra «Reunión», y «propuesta seguimiento»
   encuentra «Seguimiento de propuesta». Es pequeño, no añade nada a la pantalla y se nota cada
   día: es magia de la buena, de la que no se ve. **Recomendado.**
2. **Dejar el cursor aquí** (de 6). Que la expansión deje el cursor en medio del texto, donde se
   sigue escribiendo («Hola |, te escribo por…»). Encaja como un elemento más, junto a la pregunta y
   la fecha, así que conviene decidirlo con los elementos. Riesgo: en algunos editores con sangría
   automática puede fallar; hay que probarlo en Brave, Outlook y Teams antes de prometerlo.
3. **Pasada de accesibilidad** (de 1). Recorrer crear, buscar, editar, pausar y usar con solo el
   teclado y con Narrador, y a 150 y 200 %. No es una función nueva, pero lo que encuentre suele
   mejorar la app para todos. Medio día de pruebas y luego arreglos uno por uno.
4. **Responder preguntas dentro del buscador** (de 8). Hoy, elegir en el buscador una expansión
   con preguntas abre la ventana del formulario. Hacerlo en el mismo buscador ahorra una ventana,
   pero es mucho trabajo de foco y de pegar en el programa correcto. Lo veo poco probable.
5. **Importar con revisión** (9) y **Recuperar desde un respaldo** (de 2). Sirven sobre todo si
   un equipo comparte plantillas o si alguien pierde mucho de golpe; con Deshacer de 50 pasos
   y los respaldos automáticos, hoy casi nadie lo necesita. Esperaría a que alguien lo pida.

Lo que la propuesta dejaba fuera sigue fuera: cuentas, nube propia, IA, estadísticas, rachas y
editor de texto enriquecido.

## Pendiente: elementos (fecha y hora)

La idea es que una expansión se entienda como **normal o con elementos**: una pregunta, la
fecha, la hora o una combinación, en vez de tres sistemas distintos. Falta decidir cómo se elige
la forma de la fecha y la hora. Las primeras maquetas (botones con píldora, elegir entre ejemplos,
escribirla y que Khipu la reconozca) no convencieron. En `docs/disenos/elementos.html` hay siete
caminos y un añadido, los cinco últimos (2026-12-04) con el gesto para probar en la propia página:

1. **La píldora se toca por piezas**: cada pieza (día, mes, año) cambia al tocarla.
2. **Escribe «/» donde la quieres**: un menú con los valores reales, sin botones.
3. **Sin elegir nada**: el formato de Windows; otras formas con clic derecho.
4. **Estira la píldora** (recomendado): un asa en su borde; más larga, más detalle, y al final
   la hora.
5. **La rueda del ratón** sobre la píldora pasa por las formas.
6. **Quita lo que sobra**: empieza completa y se tacha lo que no se quiere.
7. **Cuatro interruptores**: día de la semana, mes en letras, año y hora.
8. **Además: ¿qué día?**: hoy, mañana o en una semana; se suma a cualquiera.

**Ronda 3 (2026-12-04), al principio del documento:** la fecha se suelta en piezas (día de la
semana, día, mes, año, hora) dentro de la frase, con las palabras de cada quien entre ellas, y
cada pieza cambia de forma con un clic. Tres maneras de ponerlas: **9 · Piezas sueltas**
(recomendada), **10 · La píldora se abre** y **11 · Solo el teclado de hoy**.

**Ronda 4 (2026-12-04), arriba de todo:** de momento, el preferido es el 9. Se eligen por separado
sus detalles: cómo cambia una pieza (A1 clic, A2 menú con todas las formas, A3 mantener y soltar,
A4 arrastrar), qué pone «Fecha» (B1 la de Windows, B2 la última que armaste, B3 completa) y
piezas nuevas (C: saludo según la hora, día y año en palabras, otro día). Y un camino distinto:
**12 · Edita lo que saldrá**. Recomendado: A2 + B2.

No construir nada de esto hasta que se decida.

## Decidido: expansiones sin formato (2026-11-22)

Se probó en un experimento (21 y 22 de noviembre de 2026) que una expansión llevara negritas,
cursivas y listas, escritas como `**así**`, `*así*` y `- `, y que pegar en el editor un texto
copiado de Word, Google Docs o Teams conservara ese formato. **Se decidió no hacerlo**: mucho
trabajo y no se puede asegurar una buena experiencia. Si vuelve la idea, esto es lo que se aprendió:

- **espanso decide el resultado, no Khipu.** Con formato, espanso siempre pega (nunca escribe
  tecla por tecla) y pone en el portapapeles dos versiones: con formato y sin él. La versión sin
  formato la arma espanso y quita viñetas, números y negritas, y añade líneas en blanco alrededor
  de cada lista. WhatsApp, por ejemplo, recibió esa.
- **Cada aplicación lo muestra distinto.** Google Docs aceptaba negritas y listas; Gemini quitaba
  la negrita y el espacio entre párrafos; WhatsApp recibía el texto plano sin viñetas. El
  subrayado no tiene forma de escribirse.
- **Leer lo que se pega es frágil.** Word, Google Docs y Teams copian el formato cada uno a su
  manera (Docs, por ejemplo, mete cada elemento de lista en su propio párrafo), y cada caso
  necesita su arreglo.
- **Los asteriscos chocan con el uso real**: `*8374` (número censurado) tenía que seguir siendo un
  asterisco, y cada símbolo que el formato interpreta (`_`, `#`, `<`…) obligaba a protegerlo.
- **La única salida completa era cambiar espanso** (que la versión sin formato conserve viñetas y
  números), con nuestra propia copia o mandándoles el cambio. espanso sí tiene mantenimiento
  (2.4.1, septiembre de 2026) y comparte la licencia GPL-3 de Khipu.

Lo que sí se quedó: las líneas en blanco entre párrafos se respetan al usar la expansión, y el
cursor termina justo después de la última palabra.
