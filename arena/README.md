# Presentarlo a PDF Arena

Antes: tener publicada la etiqueta `v0.1.3` en <https://github.com/ect2000/tizona>, que es la que descarga la arena.

1. **Ficha**: copiar `tizona.json` a `medir/contrincantes/tizona.json`.

2. **Cómo se compila**, en `medir/arena.py`. La etiqueta, junto a las demás:

   ```python
   # Etiqueta de Tizona que se compila (ver compilar); su binario `tizona` ya es el adaptador.
   TIZONA_TAG = 'v0.1.3'
   ```

   Y la receta, en `compilar()`, detrás de la de GraimitoPDF:

   ```python
           # Tizona: motor en Rust derivado de GraimitoPDF; su binario `tizona` ya es el adaptador.
           dir_tizona = os.path.join(LECT, 'tizona')
           trabajos.append(('tizona', ['sh', '-c', shlex.join([
               'env', f'CARGO_HOME={os.path.join(LECT, "rust", "cargo")}',
               f'RUSTC={os.path.join(os.path.dirname(cargo), "rustc")}', cargo, 'install',
               '--git', 'https://github.com/ect2000/tizona.git', '--tag', TIZONA_TAG,
               '--locked', '--force', '--root', dir_tizona, '--bin', 'tizona', 'tizona']) + ' && ' +
               shlex.join(['cp', os.path.join(dir_tizona, 'bin', 'tizona'), os.path.join(BIN, 'tizona')])]))
   ```

3. **Párrafo para `TEXTO_LECTORES`**:

   > - **[Tizona](https://github.com/ect2000/tizona)** (MIT o Apache-2.0): motor en Rust sin dependencias, **obra derivada de
   > [GraimitoPDF](https://github.com/frank-graimito/GraimitoPDF) 0.1.4, de frank-graimito**: suyos son el analizador, el intérprete, las
   > fuentes, los códecs, el color y el rasterizador. Cambia el reparto entre hilos: bandas más bajas, trabajo anidado que también se reparte,
   > JPEG grandes partidos aunque haya otras imágenes, y un inflado en paralelo que empieza con trozos pequeños. El dibujo es el mismo con
   > cualquier número de hilos. Cargo lo descarga en la etiqueta fijada en `medir/arena.py`; su binario `tizona` ya es el adaptador.
