<p align="center"><img src="assets/icon.png" width="96" alt="Aldo icon"></p>

# Aldo

**PDF tools for Windows that never upload your files.**

[Website](https://eyversp.github.io/aldo/) · [Download](https://github.com/eyversp/aldo/releases/latest) · [Español](README-ES.md)

![Aldo extracting pages from a PDF](assets/screenshots/extraer-claro-en.png)

## What it does

Aldo is a set of page-level PDF tools in one window, written in pure Rust with [`lopdf`](https://crates.io/crates/lopdf) and no native libraries. Choose a tool on the left, drop your files, and the result is written to your disk. Nothing is sent to any server, which is the main difference from online PDF editors.

- Merge, extract pages, split (one PDF per page), remove pages, reorder pages, rotate (all or some pages), number pages, add a watermark and strip metadata.
- Images to PDF: JPG, PNG, WEBP, BMP, GIF or TIFF, one image per page.
- Page ranges like `1-3, 5, 8-`; the page list highlights what you selected.
- Output next to the original or in a folder you pick. Originals are never overwritten (`name (1).pdf`).
- Drag and drop PDFs or images, reorder the list with the arrows, and switch between English and Spanish. Light and dark themes.

Limits: Aldo works on whole pages. It does not edit text, run OCR, fill forms or sign documents. There are no page thumbnails (that needs a native engine such as pdfium), so the page list shows number, size and orientation. Password-protected PDFs are refused, and extracting, removing or reordering pages drops bookmarks.

![Merging three PDFs](assets/screenshots/unir-oscuro-en.png)

## Why Aldo

Online tools upload your file to a server. [iLovePDF](https://www.ilovepdf.com/help/terms) states that it deletes files two hours after processing, and [Smallpdf](https://smallpdf.com/support) removes them after about an hour and limits free accounts to two conversions per day. [Adobe Acrobat Pro](https://www.adobe.com/products/acrobat-pro-cc) is a paid subscription with far more features, including text editing, OCR and signatures. Aldo covers the page-level jobs that most people need, runs locally, and is free under the MIT license with no daily limit.

## Privacy and data

Aldo has no account and does not connect to a server. It reads the PDFs you choose and writes results where you say. The only thing it saves is your settings in `%APPDATA%\aldo\ajustes.json`.

## Run

Download the zip from the [latest release](https://github.com/eyversp/aldo/releases/latest), unzip it and open `aldo.exe`. There is no installer. To run from source, double-click `start.bat` or use `cargo run --release`.

Shortcuts: `Ctrl+O` adds files, `Ctrl+Enter` runs the tool.

## Build and test

```
cargo test
cargo clippy --all-targets -- -D warnings
cargo build --release
```

Requires stable Rust on Windows 10 or 11.

## License

MIT. See [LICENSE](LICENSE).
