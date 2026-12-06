<p align="center"><img src="assets/icon.png" width="96" alt="Icono de Aldo"></p>

# Aldo

**Herramientas PDF para Windows que nunca suben tus archivos.**

[Web](https://eyversp.github.io/aldo/) · [Descarga](https://github.com/eyversp/aldo/releases/latest) · [English](README.md)

![Aldo extrayendo páginas de un PDF](assets/screenshots/extraer-claro-es.png)

## Qué hace

Aldo es un conjunto de herramientas PDF a nivel de página en una sola ventana, escrito en Rust puro con [`lopdf`](https://crates.io/crates/lopdf) y sin bibliotecas nativas. Elige una herramienta a la izquierda, suelta tus archivos y el resultado se escribe en tu disco. No se envía nada a ningún servidor, que es la gran diferencia con los editores de PDF en línea.

- Unir, extraer páginas, dividir (un PDF por página), quitar páginas, reordenar páginas, girar (todo o algunas páginas), numerar páginas, añadir marca de agua y quitar metadatos.
- Imágenes a PDF: JPG, PNG, WEBP, BMP, GIF o TIFF, una imagen por página.
- Rangos de páginas como `1-3, 5, 8-`; la lista resalta lo que seleccionaste.
- Salida junto al original o en la carpeta que elijas. Los originales nunca se sobrescriben (`nombre (1).pdf`).
- Arrastra y suelta PDF o imágenes, reordena la lista con las flechas y cambia entre español e inglés. Tema claro y oscuro.

Límites: Aldo trabaja con páginas enteras. No edita texto, no hace OCR, no rellena formularios ni firma documentos. No hay miniaturas de página (requerirían un motor nativo como pdfium), así que la lista muestra número, tamaño y orientación. Los PDF protegidos con contraseña se rechazan y al extraer, quitar o reordenar páginas se pierden los marcadores.

![Unir tres PDF](assets/screenshots/unir-oscuro-es.png)

## Por qué Aldo

Las herramientas en línea suben tu archivo a un servidor. [iLovePDF](https://www.ilovepdf.com/help/terms) indica que borra los archivos dos horas después de procesarlos, y [Smallpdf](https://smallpdf.com/support) los elimina al cabo de una hora aproximadamente y limita las cuentas gratuitas a dos conversiones al día. [Adobe Acrobat Pro](https://www.adobe.com/products/acrobat-pro-cc) es una suscripción de pago con muchas más funciones, como edición de texto, OCR y firmas. Aldo cubre las tareas por página que casi todos necesitan, funciona en local y es gratuito con licencia MIT y sin límite diario.

## Privacidad y datos

Aldo no tiene cuenta y no se conecta a ningún servidor. Lee los PDF que eliges y escribe los resultados donde indicas. Lo único que guarda son tus ajustes en `%APPDATA%\aldo\ajustes.json`.

## Ejecutar

Descarga el zip de la [última versión](https://github.com/eyversp/aldo/releases/latest), descomprímelo y abre `aldo.exe`. No hay instalador. Para ejecutar desde el código, haz doble clic en `start.bat` o usa `cargo run --release`.

Atajos: `Ctrl+O` añade archivos, `Ctrl+Enter` ejecuta la herramienta.

## Compilar y probar

```
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```

Requiere Rust estable en Windows 10 u 11.

## Licencia

MIT. Consulta [LICENSE](LICENSE).
