# Diseño de Khipu

Todo lo gráfico y todo lo de la tienda. El nombre, el carácter y las palabras, en
[`docs/identidad.md`](../docs/identidad.md). El violeta es `#A99BE7` y la tinta, `#211B37`.

## `icon/`: el pájaro en la percha anudada

| Pieza | Dónde se usa |
|---|---|
| `symbol.svg` | El dibujo maestro, en 40 unidades; `src/icons.rs` lo repite punto por punto |
| `symbol-small.svg` | El mismo, con ojo, cuerda y nudos más gruesos, para 24 px o menos |
| `app.svg` | El icono sobre su cuadrado violeta; lo lee la galería de `crates/kit` |
| `khipu.ico` | El icono de `Khipu.exe` (`build.rs`) |
| `khipu-256.png` | El del README |
| `tray/` | La bandeja: tema claro y oscuro, activo y en pausa. Las pruebas comparan con ellos lo que dibuja la app |
| `msix/` | Los logos del paquete (`packaging/build-msix.ps1`) |

Todo sale de `icon/generate.mjs`: `node generate.mjs`, con `sharp`.

## `store/`: lo publicado en Microsoft Store

| Pieza | Casilla de la ficha |
|---|---|
| `icon-300.png` | Icono de la app, 1:1 |
| `poster.png`, `box-art.png`, `super-hero.png` | Arte de 1440×2160, 2160×2160 y 3840×2160 |
| `trailer.mp4`, `trailer-thumbnail.png` | El video y su miniatura |
| `es-mx/`, `en-us/`, `fil-ph/`, `hi-in/` | La ficha y las cuatro capturas de cada idioma |
| `guia.md` | Cómo se hace un envío |

- **Las capturas** son ilustraciones con los textos de la app. Se rehacen con
  `source/screenshots/render.ps1` (Edge): los textos en `strings.js`, los cuatro dibujos en `p1.html` a `p4.html`.
- **El video** se rehace en `source/trailer/`: `python score.py` (música, con `numpy`) y luego
  `node render.mjs` (con Playwright y `ffmpeg`). Se ve y se edita abriendo `motion.html`.
- El arte y la miniatura no tienen receta: el PNG es el original.
