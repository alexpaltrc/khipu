# Buscar, carpetas, tipos y favoritas van en un solo campo

- Estado: vigente
- Fecha: 29 de diciembre de 2026

Encima de la lista había un buscador, un selector de carpetas y una estrella, y faltaba filtrar por tipo.
Ahora hay un campo: al entrar en él se ofrecen debajo las carpetas y los filtros, y lo elegido se queda
dentro como una etiqueta. Está en `src/screens/library/filter.rs`.

## Por qué

- La ventana principal queda con un solo control encima de la lista.
- Aguanta muchas carpetas y nombres largos: lo que se ofrece se desplaza, y se encuentra escribiendo.
- Filtrar y buscar son lo mismo, encontrar, y ya se sabe dónde está lo uno por lo otro.

## Lo que se descartó

Se eligió entre cuatro, probándolas en una página (está en el historial de Git, en
`docs/disenos/carpetas-y-pausa.html`):

- **Cuerdas**: cada carpeta es una cuerda y cada nudo, una expansión.
- **Alejar**: la lista va por carpetas y, al tocar un título, se aleja hasta verlas todas.
- **Adelanto**: carpetas y tipos a la vista; al pasar el puntero, sus expansiones suben.

## Cómo se comporta

- Hay sitio para una carpeta, un tipo y la estrella, y se suman. Elegir otra carpeta cambia la que había.
- No se ofrece un filtro que no dejaría ninguna o las dejaría todas.
- Al escribir se ofrece lo que se llama así (dos letras o más, el comienzo de cualquier palabra); Intro toma
  el primero.
- Se borra con la tacha del campo o con Esc, y nada más. Se probó otro botón después de lo último encontrado
  y se quitó: con el campo siempre a la vista, repetía lo mismo.
- Con poco sitio pierden el nombre primero la estrella y luego el tipo, que se entienden por su icono. La
  carpeta lo conserva, recortado.
- Lo recién guardado se ve siempre: si el filtro lo dejaría fuera, se quita el filtro.

## En el buscador de Alt + Espacio

Al escribir el nombre de una carpeta, de un tipo o «favoritas», el final del campo lo ofrece y Tab lo toma:
queda dentro como la misma etiqueta y se busca solo ahí. Se suman igual que en la ventana principal, con las
mismas palabras y los mismos iconos (`src/screens/tokens.rs`). Retroceso, sin nada escrito, quita la última
etiqueta; un clic quita la que se toque. Lo que se crea desde ahí va a la carpeta elegida, con su prefijo si
todos sus activadores lo comparten.

- Se ofrece uno solo: el que se llama justo así o, si no, el primero entre las carpetas, los tipos y las
  favoritas. Una lista ahí movería los resultados.
- Intro sigue siendo del resultado marcado, y por eso lo ofrecido se toma con otra tecla.
- Las etiquetas miden lo mismo con algo ofrecido y sin nada: no se mueven mientras se escribe.
- Los tipos y las favoritas estuvieron primero solo en la ventana principal. Se añadieron el mismo día para
  que los dos buscadores funcionen igual.

## La pausa

El mismo día, pausar pasó a «Más opciones» y dejó de decirse encima de la lista: casi nunca se usa. Sigue
en la bandeja, cuyo icono dice si está en pausa. Mientras lo está, y solo entonces, el título de la ventana
dice «Khipu · En pausa», también en la barra de tareas.
