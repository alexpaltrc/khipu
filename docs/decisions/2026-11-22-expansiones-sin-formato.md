# Las expansiones no llevan formato

- Estado: vigente
- Fecha: 22 de noviembre de 2026

Se probó en un experimento (21 y 22 de noviembre de 2026) que una expansión llevara negritas,
cursivas y listas, escritas como `**así**`, `*así*` y `- `, y que pegar en el editor un texto
copiado de Word, Google Docs o Teams conservara ese formato. **Se decidió no hacerlo**: mucho
trabajo y no se puede asegurar una buena experiencia. Si vuelve la idea, esto es lo que se aprendió:

- **Entonces espanso decidía el resultado, no Khipu** (hasta la 0.0.11). Con formato, espanso siempre pegaba (nunca escribe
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
- **La única salida completa entonces era cambiar espanso.** Desde la 0.0.12 el motor es de Khipu;
  la decisión se mantiene.

Lo que sí se quedó: las líneas en blanco entre párrafos se respetan al usar la expansión, y el
cursor termina justo después de la última palabra.
