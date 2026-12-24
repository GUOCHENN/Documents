# photo-skills

Un solo programa para los skills de foto de GUOCHENN ([Documents](https://github.com/GUOCHENN/Documents), [oil-pencil-portrait](https://github.com/GUOCHENN/oil-pencil-portrait), [photo-folk-print](https://github.com/GUOCHENN/photo-folk-print) y [photo-shadow-puppet](https://github.com/GUOCHENN/photo-shadow-puppet)): los instala, los revisa, arma las comparaciones y hace los vídeos de dibujo simulado sin Python ni OpenCV.

一个程序管理全部照片技能：安装、检查、做对比图、排海报、生成模拟绘画视频，不需要 Python 和 OpenCV。界面自动使用中文、西班牙语或英语（`--lang zh`）。

![Original arriba, simulación abajo](docs/proceso.jpg)

## Órdenes · 命令

| | |
|---|---|
| `photo-skills install` | Baja los siete skills de GitHub y los copia a `~/.codex/skills` (`--to claude`, `--to carpeta`). Lo que cambiaste a mano no se toca. · 安装全部技能，你改过的文件会保留 |
| `photo-skills check <carpeta>` | Encabezados, enlaces rotos, imágenes dañadas, claves olvidadas, fotos con GPS. Sale con 1 si hay errores, útil en CI. · 检查技能 |
| `photo-skills look foto.jpg` | Tamaño, color de estructura, 2–3 colores del tema, luz, nitidez, GPS. · 分析照片 |
| `photo-skills prompt photo-folk-print foto.jpg` | El prompt del skill con los datos medidos de esa foto. · 输出提示词和照片实测信息 |
| `photo-skills poster foto.jpg grabado.png -o cartel.png` | 3:4, dos mitades exactas; la foto conserva cada píxel. · 上下严格各半，上半逐像素保留原照 |
| `photo-skills compare foto.jpg resultado.png -o c.jpg` | Original y resultado completos, sin recortes (`--beside`: lado a lado). · 对比图 |
| `photo-skills gallery -o sitio` | Una página con todos los skills y sus muestras. · 图库网页 |
| `photo-skills draw final.png -o proceso.mp4` | Vídeo de dibujo **simulado**. · **模拟**绘画视频 |

Donde se espera una carpeta también sirve un repositorio, por ejemplo `photo-skills check GUOCHENN/Documents`. Ninguna orden escribe sobre un archivo que ya existe.

Los skills siguen necesitando la herramienta de imágenes del agente: este programa no genera imágenes ni incluye modelos.

## El vídeo · 视频

```text
photo-skills draw final.png -o salida/proceso.mp4 --mask-only   # primero, mirar la máscara
photo-skills draw final.png -o salida/proceso.mp4 --preview
```

Hace falta [FFmpeg](https://ffmpeg.org) (`winget install Gyan.FFmpeg`). Valores de siempre: lado largo 3840, 60 fps, 16 s. Sale un MP4 H.264 con sus parámetros comprobados en un JSON, una hoja comparativa y las imágenes de evidencia.

Frente a `render_process.py`, en este equipo y con la muestra del repositorio (2880×3840, 960 fotogramas):

| | Python | Rust |
|---|---|---|
| Tiempo | 33 s | 25 s |
| Tamaño de trabajo | 768×1024 | 1086×1448 (todos los píxeles de la entrada) |
| Archivo | 12,3 MB | 4,1 MB |
| Líneas | contornos cortados | contornos unidos, con presión y grano |
| Color | sin espacio declarado | BT.709 declarado, igual en todos los reproductores |

Es una simulación: infiere contornos y revela el color. No es la grabación del trabajo de un artista, y el archivo, el JSON y la hoja lo dicen. La máscara automática funciona con un sujeto entero sobre un fondo tranquilo; para lo demás está `--mask`.

## Compilar · 编译

```text
cargo build --release
cargo test -- --include-ignored    # con FFmpeg instalado
```

Código: [MIT](LICENSE). Tipografía Inter: SIL Open Font License. Las fotografías de los skills conservan sus propias condiciones.
