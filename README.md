# Terminal Zero

Terminal para Linux con Wayland nativo, pestañas y renderizado por software en Rust. Cada pestaña utiliza una PTY y el emulador de alacritty_terminal. El motor gráfico se incluye en este repositorio.

![Terminal Zero con Bash, archivos del proyecto y el historial de Git](capturas/terminal.png)

## Instalación

Necesitas una sesión Wayland y una fuente monoespaciada como Adwaita Mono o DejaVu Sans Mono. Puedes indicar una fuente con la variable ZERO_FONT.

Desde el código fuente, instala Rust estable y ejecuta `./install.sh`. Para probar sin instalar, ejecuta `cargo run --release --locked`. Con un paquete Linux x86_64, verifica el archivo con `sha256sum -c SHA256SUMS`, descomprímelo y ejecuta `./install.sh` dentro de la carpeta extraída.

El instalador usa el nombre **Terminal**, el comando `~/.local/bin/term` y el identificador `term.desktop`. Si ya existe un ejecutable diferente, guarda una copia y muestra su ruta. Para recuperarlo, usa `install -m755 /ruta/de/la/copia/term ~/.local/bin/term`. Los lanzadores e iconos existentes se conservan. Para usar la aplicación con xdg-terminal-exec, coloca `term.desktop` al principio de la lista de terminales de tu escritorio.

```sh
term
term --working-directory=/tmp
term -d /tmp -e bash -c 'ls && exec bash'
term -- top
```

## Uso

El atajo Ctrl+Q envía la interrupción. Ctrl+C copia la selección y Ctrl+V pega. Ctrl+T hereda el directorio activo, Ctrl+W cierra la pestaña y Ctrl+Tab, Ctrl+Mayús+Tab o Alt+1…9 permiten navegar. El zoom es independiente por pestaña. Shift+RePág y Shift+AvPág recorren el historial.
- El cliente tiene sus propios controles de ventana, pestañas e indicadores de proceso. Conserva el fondo #181818, la paleta de 16 colores, Adwaita Mono y la consulta del grupo en primer plano del PTY cada 250 ms. La detección de contraseña es heurística.
- Cada pestaña usa un PTY del sistema y la máquina de estados en Rust de alacritty_terminal. Interpreta las secuencias ANSI, pantalla alternativa, caracteres de ancho doble, selección, ratón e historial. El dibujo de celdas, cursor, controles e iconos se implementa en draw.rs con el [motor local](engine/src/lib.rs).
- Los cambios de contenido se registran para cada uno de los dos búferes. La UI solo pinta al cambiar y cuando el compositor lo permite. La salida se procesa aunque la pestaña esté oculta.


## Compatibilidad

Esta versión experimental requiere Wayland. Usa escalado entero y atajos por posición física. La selección y el pegado admiten texto UTF-8 de hasta 16 MiB por transferencia. Algunas extensiones de VTE, IME, accesibilidad por lector de pantalla y emoji en color quedan pendientes.

## Pruebas y distribución

```sh
cargo test --release --locked
./package.sh
python3 tests/protocol.py
tests/desktop python3 tests/keys.py
tests/desktop python3 tests/repeated.py
tests/desktop python3 tests/windows.py
```

Las tres últimas pruebas usan Mutter en una sesión privada con D-Bus, PyGObject, wl-clipboard y top. El empaquetado genera un archivo comprimido y SHA256SUMS en dist. GitHub Actions prepara un borrador de release al subir una etiqueta vX.Y.Z que coincide con la versión de Cargo.toml.

## Licencia

GPL-3.0-or-later. La gestión de superficies, el rasterizador y parte de las pruebas se adaptaron de Mission Center Zero. La interfaz y el lanzador se basan en [Terminal](https://github.com/Maxdesigna7x/Terminal).
