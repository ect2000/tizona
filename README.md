# Tizona

Lector de PDF en Rust, sin MuPDF, PDFium ni ninguna otra dependencia: solo la biblioteca estándar. Dibuja páginas a PPM con el
protocolo de [PDF Arena](https://pdf-arena.com/).

**Deriva de [GraimitoPDF](https://github.com/frank-graimito/GraimitoPDF) 0.1.4**; su versión anterior, la 0.1.3, encabezaba la clasificación
al empezar Tizona (27-12-2026). Lo que cambia y de dónde sale cada cosa está en [NOTICE.md](NOTICE.md).

```sh
cargo build --release
target/release/tizona fichero.pdf 1008 salida 1 2   # páginas 1 y 2, con 1008 px de lado mayor: salida_p1.ppm y salida_p2.ppm
```

Hace falta Rust 1.100 o posterior. La contraseña de un PDF que la pida va en la variable de entorno `TIZONA_CLAVE`.

## Qué mejora

Medido el 27-12-2026 en un i9-13900K con Linux (WSL2), 8 hilos y los tres binarios en `--release`. Las notas son una réplica de la fórmula de
la arena con sus tiempos de referencia, que son de un M1 Pro: sirven para comparar entre columnas, no como nota oficial. Son de la 0.1.0;
la 0.1.3 tarda lo mismo, salvo en mapas con muchas rayas finas (un 12 % menos en el medido) y al abrir (entre un 1 y un 3 % más).

| | GraimitoPDF 0.1.3 | GraimitoPDF 0.1.4 | Tizona |
|---|---:|---:|---:|
| Pasar página, 575 páginas reales: suma | 2.180 ms | 2.210 ms | **1.694 ms** |
| — nota | 0,976 | 0,974 | **0,999** |
| Abrir, 57 documentos: suma | 380 ms | 382 ms | **327 ms** |
| — nota | 0,988 | 0,990 | **1,000** |
| Ampliar a 4.000 px, 60 páginas: suma | 588 ms | 582 ms | **522 ms** |
| — nota | 0,985 | 0,990 | **0,997** |
| Documento gigante (abismo) | 520 ms | 579 ms | **429 ms** |

| Lo demás, con los PDFs de la arena (semilla 20261227) | Tizona |
|---|---:|
| Monstruos | 16 de 16 |
| Páginas corrientes | 320 de 320 |
| Conformidad | 101 de 101 |
| Hostiles y mutaciones | 302 de 302 sin caídas ni cuelgues |
| Fidelidad, 14 vistas | 99,2 % |

El dibujo es el mismo con cualquier número de hilos.

También dibuja lo que otros visores enseñan aunque el fichero no traiga hecho el dibujo: los campos de formulario, los resaltados,
subrayados, líneas, figuras y notas; y el chino, japonés y coreano sin fuente incrustada, con las del sistema. Con los 1.497 PDFs de
prueba de pdf.js y hayro no se cierra ni se cuelga. No compone árabe ni otras escrituras que enlazan letras en los campos y notas que
llegan sin dibujo.

**Sin ejecutar**: macOS y ARM, que es donde mide la arena; solo se ha comprobado que compila (`cargo check`), igual que en
Windows. El código para NEON es el de GraimitoPDF.

## Pruebas

```sh
cargo test --workspace                                    # 447
TIZONA_PY=python TIZONA_JBIG2=pdf-arena/jbig2 \
  cargo test -p gr-codecs -- --ignored                    # otras 23: Python con Pillow y la carpeta jbig2 de la arena
```

Para presentarlo a la arena: [arena/README.md](arena/README.md).

## Licencia

MIT o Apache-2.0, a elegir, como GraimitoPDF.
