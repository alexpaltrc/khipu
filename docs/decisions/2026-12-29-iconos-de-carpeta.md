# Lo que se hace con una carpeta sale al pasar por ella

- Estado: vigente
- Fecha: 29 de diciembre de 2026

Con [un solo campo de búsqueda](2026-12-29-un-solo-campo.md), las opciones de una carpeta quedaron
escondidas. Ahora, al detenerse sobre una carpeta de las que ofrece el campo, salen junto a ella cuatro
iconos: cambiar nombre, prefijo de carpeta, apagar o encender, y eliminar. Está en
`src/screens/library/bar.rs`.

## Lo que se descartó

Se eligió entre cuatro, probándolas en una página (está en el historial de Git, en
`docs/disenos/carpetas.html`):

- **El título**: dentro de una carpeta, su nombre arriba se cambia con un clic y una flecha abre lo demás.
- **La etiqueta**: el menú sale de la etiqueta de la carpeta, dentro del campo.
- **Editar**: un botón deja cambiar o eliminar todas a la vez.

La página «Opciones de carpeta» se quitó: con los iconos no queda nada que solo se pueda hacer ahí. Exportar
una sola carpeta ya estaba en Ajustes.

## Cómo se comporta

- Salen tras un instante quieto, para que cruzar la lista no los encienda; con clic derecho, al momento.
- Salen a la derecha de la carpeta y sin mover nada; si no caben, por el otro lado o encima.
- Con el teclado: flechas hasta la carpeta, Tab para entrar en los iconos, Esc para volver. F2 y Suprimir
  valen sin entrar.
- Eliminar no pregunta: la isla ofrece Deshacer.
- El prefijo se aplica con su botón, que dice cuántos activadores cambian.
- Una carpeta vacía solo tiene cambiar nombre y eliminar.
