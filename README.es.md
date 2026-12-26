<div align="center">
<img src="data/icons/256x256/io.github.irondead5.Vetrata.png" width="128" alt="">

# Vetrata

**Todas tus fotos y videos a la vez**

[English](README.md) · Español
</div>

![Vetrata con varias fotos y videos](data/screenshots/mosaic.png)

Visor de imágenes y videos para GNOME que muestra muchos archivos a la vez, en
mosaico, al estilo de bspwm. *Vetrata* es «vidriera» en italiano. Hecho con
[gtk-rs](https://gtk-rs.org/) (GTK 4 y libadwaita).

```sh
vetrata foto.heic video.mkv ~/Imágenes   # archivos y carpetas mezclados
```

También se puede arrastrar desde Archivos o usar «Abrir con». Solo hay una ventana:
lo que se abra después se suma al mosaico.

## Cómo se reparte

- Un archivo nuevo divide la celda enfocada por su lado más largo, como en bspwm.
- Si se abren varios juntos, se divide siempre la celda mayor, para que ninguna quede diminuta.
- Una carpeta abre sus 12 primeros archivos; con `N` y `P` se recorre el resto.
- Cada video tiene su propio volumen y silencio; cambiar el foco no los toca. `Mayús+M`
  deja sonando solo el enfocado.
- Los videos se repiten en bucle.

## Atajos

| Tecla | Acción |
| --- | --- |
| Flechas o `H J K L` | Enfocar la celda vecina |
| `Mayús` + flechas | Intercambiar con la vecina |
| `Ctrl` + flechas | Cambiar tamaño |
| `Tab` / `Mayús+Tab` | Celda siguiente / anterior |
| `F` o doble clic | Monóculo: solo la celda enfocada |
| `T` / `B` | Girar la división / igualar tamaños |
| `Q` o `Ctrl+W` | Cerrar la celda (no borra el archivo) |
| `N` / `P` | Archivo siguiente / anterior de la carpeta |
| Rueda, `+`, `-`, `0` | Zoom |
| `C` / `R` | Llenar la celda / girar 90° |
| `Espacio` / `Mayús+Espacio` | Pausar uno / todos |
| `,` / `.` | Retroceder / avanzar 5 s |
| `M` / `Mayús+M` / `A` | Silenciar / oír solo este / silenciar u oír todos |
| `Ctrl+O` / `Ctrl+Mayús+O` | Abrir archivos / carpeta |
| `F11`, `?` | Pantalla completa, ayuda |

## Acomodar con el ratón

Al arrastrar una celda, una vista previa muestra dónde quedará:

| Soltar en… | Resultado |
| --- | --- |
| El centro de otra celda | Se intercambian |
| Arriba o abajo de otra celda | Se coloca ahí, ocupando 1 columna |
| A un lado de otra celda | Se coloca ahí, ocupando 1 fila |
| El borde de la ventana | Ocupa la fila o la columna completa |

Sin soltar, la rueda, `+`/`-` o un número del 1 al 9 cambian cuántas columnas (o filas)
ocupa. Puede abarcar celdas contiguas cuyo borde esté alineado. `Esc` cancela.

Arrastrar una separación cambia el tamaño. Con zoom, arrastrar desplaza la imagen; para
mover la celda, agárrala por la barra del título.

## Formatos

- **Video y audio:** GStreamer con el complemento de FFmpeg (`gst-libav`), la misma
  biblioteca de códecs que usa VLC, y decodificación por GPU cuando la hay.
- **Imágenes:** glycin, el cargador de GNOME. Lo que no reconoce pasa a FFmpeg y, por
  último, a ImageMagick (RAW de cámaras, XCF…).

## Instalar

```sh
./install.sh
```

Copia el programa a `~/.local`, sin sudo. No cambia tus aplicaciones predeterminadas.

## Compilar

En Fedora o Nobara:

```sh
sudo dnf install cargo make gettext gtk4-devel libadwaita-devel gstreamer1-devel \
    lcms2-devel libseccomp-devel
make
sudo make install      # en /usr/local; PREFIX y DESTDIR se pueden cambiar
```

Para ejecutarlo hacen falta `glycin-loaders`, `gstreamer1-plugin-gtk4`,
`gstreamer1-plugin-libav`, `gstreamer1-plugins-bad-free` y
`gstreamer1-plugins-ugly-free`; `ffmpeg` e `ImageMagick` son opcionales. En Fedora,
H.264 y HEVC necesitan además `libavcodec-freeworld`, de
[RPM Fusion](https://rpmfusion.org/Configuration).

La aplicación usa el renderizador OpenGL de GTK, porque el de Vulkan se cae en NVIDIA
con muchos videos. Se puede cambiar con la variable `GSK_RENDERER`.

## Traducir

Está en alemán, catalán, chino simplificado, español, francés, inglés, italiano,
japonés y portugués (de Brasil y de Portugal). Para corregir un idioma, edita
`po/<idioma>.po`. Para añadir otro, inclúyelo en `po/LINGUAS`, créalo con
`msginit -i po/vetrata.pot -l <idioma> -o po/<idioma>.po` y prueba con `make data`.
Tras cambiar textos en el código, `make pot` actualiza todos los catálogos.

## Licencia

[GPL-3.0-or-later](LICENSE). Las fotos y videos de las capturas son de la NASA; ver
[sus créditos](data/screenshots/CREDITS.md).
