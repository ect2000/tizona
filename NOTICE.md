# Procedencia

**Tizona deriva de [GraimitoPDF](https://github.com/frank-graimito/GraimitoPDF) 0.1.4** (commit `73aef83`; MIT o Apache-2.0,
Copyright (c) 2026 GraimitoPDF contributors). Casi todo el código es suyo: analizador, Deflate, intérprete, fuentes, códecs, color,
transparencia y rasterizador. Los crates conservan su prefijo `gr-` y sus avisos.

## Qué cambia respecto a GraimitoPDF

Cada fichero cambiado lo dice en su primera línea. Lo que se ha hecho:

- `crates/base/src/pool.rs`, reescrito: el trabajo repartido dentro de otro reparto también se reparte (antes iba en serie), y un hilo
  espera despierto 50 µs antes de dormirse.
- `crates/render/src/tape.rs`: bandas de 16 filas como mucho (antes, 64), para que una página pequeña dé trabajo a todos los hilos.
  Cambia el suavizado de unos pocos píxeles sueltos en algunas páginas.
- `crates/render/src/image.rs`, `crates/codecs/src/dct.rs`: un JPEG que tarda más que los demás juntos se parte entre los hilos.
- `crates/base/src/limits.rs`, `crates/codecs`, `crates/filters/src/predict.rs`: los planos de las imágenes se piden ya a cero, sin
  recorrerlos.
- `crates/paint/src/color.rs`: en los fondos lisos de una imagen, el color se convierte una vez cada ocho muestras.
- `crates/paint/src/image.rs`: filas de imagen repartidas en tareas más pequeñas.
- `crates/filters/src/deflate`: el inflado en paralelo empieza con trozos pequeños y compensa desde 128 KB.
- `crates/render/src/marks.rs`: clasificación del texto con SSE2 en x86-64 y cifras leídas de ocho en ocho donde no hay NEON.
- `crates/comp/src/track.rs`, `crates/render/src/tape.rs` (0.1.1): una raya más fina que el píxel repasada varias veces se oscurece en cada
  pasada, como en los demás visores; antes se repasaba por muestras y quedaba como pintada una sola vez, casi invisible.
- `crates/render/src/invent.rs`, nuevo (este punto y los cuatro siguientes, 0.1.2): el dibujo de los campos de formulario y de las
  anotaciones que llegan sin /AP.
- `crates/render/src/annot.rs`: con NoRotate, el giro va después de llevar la apariencia a su sitio.
- `crates/crypt`, `crates/doc`, `crates/cli`: contraseñas de usuario y de propietario (`TIZONA_CLAVE`).
- `crates/font`: chino, japonés y coreano con las fuentes del sistema en Linux y Windows, formas verticales (GSUB `vert`), y Symbol y
  ZapfDingbats con su propia codificación aunque el PDF les ponga una latina.
- `crates/raster/src/stroke.rs`, `crates/render/src/image.rs`, `crates/render/src/text/type3.rs`: guiones, claves abreviadas de las
  imágenes en línea y color de los glifos `d1`, según los casos de pdf-differences de la PDF Association.
- De GraimitoPDF 0.1.5 (commit `c6a509d`; añadido en la 0.1.3), en `crates/render/src/samples.rs`, `crates/render/src/shading.rs`, `crates/render/src/lib.rs` y
  `crates/paint/src/shade.rs`, con sus pruebas: la raya rellena repetida no pierde tinta, y el centro del píxel en los sombreados de función
  se mide desde el borde de la página antes de redondear la escala.
- Nombre del programa (`tizona`) y de sus variables de entorno (`TIZONA_*`).

De goPDF, Fiuu-Boom, PelicanoPDF, H1st0ry PDF y centollo-pdf se leyó el código para comparar; no se ha copiado código suyo.

## Procedencia que declara GraimitoPDF

Lo que sigue es su `NOTICE.md`, íntegro. `DECISIONS.md` está en su repositorio.

GraimitoPDF es código propio. Aquí se apunta toda idea, tabla o dato tomado de otros.

- **PDF Arena** (MIT): el protocolo del adaptador y el banco de pruebas. La resolución de las texturas de formularios repetidos
  (4 muestras por píxel, potencia de dos) coincide con la de su cálculo de respuestas.
  Las notas de Oráculo de otros lectores que cita `DECISIONS.md` salen de sus resultados públicos (`medir/resultados.jsonl` y `docs/datos.js`, 3377830).
- **H1st0ry PDF** (MIT o Apache-2.0): leído como referencia de arquitectura; sin código copiado. Ideas: composición por
  bandas y repetición a 4 × 4 cuando coinciden muchos bordes. De su inflado en paralelo se leyeron las cabeceras (qué reparte y cómo) para comparar.
- **RFC 1950, 1951 y 7932** (IETF): formatos zlib, DEFLATE y Brotli, con el diccionario y las tablas normativas de Brotli.
  Detalle y sumas de control en `crates/filters/NOTICE.md`.
- **ISO 32000-1:2008, §§ 11.3–11.6** (Adobe, edición de libre descarga): fórmulas de fusión, grupos y máscaras. Detalle en
  `crates/comp/NOTICE.md`.
- **PDF Arena** (MIT), otra vez: la idea de medir los paths masivos con sublíneas en las dos direcciones y ponderarlas por su
  varianza. Implementación propia en `crates/raster/src/dense.rs`.
- **Fuentes y tablas de texto** (`crates/font`): Liberation 2.1.5 y Noto (SIL OFL 1.1), Adobe Glyph List y CMaps de Adobe
  (BSD), datos de fontTools (MIT) y ReportLab (BSD). Autores, versiones y licencias íntegras en `crates/font/NOTICE.md` y
  `crates/font/data/*.txt`; van con el binario.
- **Color** (`crates/paint`): perfiles ICC.1:2010, sRGB, Bradford y una tabla CMYK calculada de un perfil SWOP con licencia CC0
  (saucecontrol/Compact-ICC-Profiles). Detalle en `crates/paint/NOTICE.md`.
- **stb_image** (Sean Barrett, dominio público o MIT): la forma sin valores absolutos del predictor Paeth, que compara `3c − a − b`
  con el menor y el mayor de `a` y `b`. Escrita de nuevo en `crates/filters/src/predictor_neon.rs`.
- **simdjson** (Geoff Langdale y Daniel Lemire, «Parsing Gigabytes of JSON per Second»): la idea de clasificar el texto en mapas
  de un bit por byte y buscar en ellos antes de leer nada. Implementación propia en `crates/render/src/marks.rs`.

- **Huffman en paralelo por autosincronización** (Klein y Wiseman, «Parallel Huffman Decoding with Applications to JPEG Files»,
  2003): la idea de empezar a leer un JPEG por varios sitios. Implementación propia en `crates/codecs/src/dct.rs`.
- **Retículas de rango uno** (Korobov; método de dominio público): el reparto de los puntos con que se reduce una imagen
  girada. El tamaño y el salto, 29 y 12, salen de un barrido propio.
- **OpenJPEG** (BSD-2): el dato de que no admite más de 32 cambios de progresión (POC) por tesela, para elegir nuestro tope de
  64. Sin código suyo.
