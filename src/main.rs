#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Aldo: herramientas de PDF sin subir nada (unir, dividir, extraer, quitar, reordenar, girar, numerar,
//! marca de agua, quitar metadatos, imágenes a PDF). Rust puro con `lopdf`.

mod logica;

use comun::{Aviso, Idioma, Marca, Paleta, eframe, egui, ic};
use egui::{Align, Color32, CornerRadius, Layout, RichText, Sense, Stroke, vec2};
use logica::InfoPagina;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};

const MARCA: Marca = Marca { nombre: "Aldo", id: "aldo", acento_claro: "#d92300", acento_oscuro: "#ff6b4a", icono_png: include_bytes!("../assets/icon.png") };

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
enum Herr {
    Unir,
    Extraer,
    Dividir,
    Quitar,
    Reordenar,
    Girar,
    Numerar,
    Marca,
    Metadatos,
    Imagenes,
}

const HERRAMIENTAS: [Herr; 10] = [Herr::Unir, Herr::Extraer, Herr::Dividir, Herr::Quitar, Herr::Reordenar, Herr::Girar, Herr::Numerar, Herr::Marca, Herr::Metadatos, Herr::Imagenes];

impl Herr {
    fn nombre(self, i: Idioma) -> &'static str {
        match self {
            Herr::Unir => i.t("Merge", "Unir"),
            Herr::Extraer => i.t("Extract pages", "Extraer páginas"),
            Herr::Dividir => i.t("Split", "Dividir"),
            Herr::Quitar => i.t("Remove pages", "Quitar páginas"),
            Herr::Reordenar => i.t("Reorder pages", "Reordenar páginas"),
            Herr::Girar => i.t("Rotate", "Girar"),
            Herr::Numerar => i.t("Number pages", "Numerar páginas"),
            Herr::Marca => i.t("Watermark", "Marca de agua"),
            Herr::Metadatos => i.t("Strip metadata", "Quitar metadatos"),
            Herr::Imagenes => i.t("Images to PDF", "Imágenes a PDF"),
        }
    }
    fn desc(self, i: Idioma) -> &'static str {
        match self {
            Herr::Unir => i.t("Several PDFs into one, in list order", "Varios PDF en uno, en el orden de la lista"),
            Herr::Extraer => i.t("The pages you choose, in a new PDF", "Las páginas que elijas, en un PDF nuevo"),
            Herr::Dividir => i.t("Every page in its own PDF", "Cada página en su propio PDF"),
            Herr::Quitar => i.t("Delete the pages you don't need", "Borra las páginas que sobran"),
            Herr::Reordenar => i.t("Type the new order, e.g. 3,1,2", "Escribe el nuevo orden, p. ej. 3,1,2"),
            Herr::Girar => i.t("Turn the whole document or some pages", "Gira todo el documento o algunas páginas"),
            Herr::Numerar => i.t("Adds 1/10 at the foot of each page", "Pone 1/10 al pie de cada página"),
            Herr::Marca => i.t("A faint diagonal text on every page", "Un texto tenue en diagonal en cada página"),
            Herr::Metadatos => i.t("Author, program and dates removed", "Autor, programa y fechas fuera"),
            Herr::Imagenes => i.t("JPG, PNG, WEBP… one per page", "JPG, PNG, WEBP… una por página"),
        }
    }
    fn usa_paginas(self) -> bool {
        matches!(self, Herr::Extraer | Herr::Quitar | Herr::Reordenar | Herr::Girar)
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq)]
#[serde(default)]
struct Ajustes {
    idioma: Option<Idioma>,
    herr: Herr,
    giro: i64,
    marca: String,
    salida: Option<PathBuf>,
}

impl Default for Ajustes {
    fn default() -> Self {
        Self { idioma: None, herr: Herr::Unir, giro: 90, marca: "DRAFT".into(), salida: None }
    }
}

type Info = (PathBuf, Result<Vec<InfoPagina>, String>);

struct Fichero {
    ruta: PathBuf,
    bytes: u64,
    /// None mientras se lee; Err con el mensaje si no es válido.
    paginas: Option<Result<Vec<InfoPagina>, String>>,
}

enum Msg {
    Progreso(usize, usize),
    Fin(Result<Vec<(PathBuf, u64)>, String>),
}

struct App {
    aj: Ajustes,
    guardado: Ajustes,
    idioma: Idioma,
    pdfs: Vec<Fichero>,
    imgs: Vec<Fichero>,
    sel: usize,
    texto_pag: String,
    aviso: Aviso,
    rx_info: Receiver<Info>,
    tx_info: Sender<Info>,
    rx_job: Option<Receiver<Msg>>,
    progreso: (usize, usize),
    resultado: Vec<(PathBuf, u64)>,
}

fn ejemplo_paginas(n: usize) -> Vec<InfoPagina> {
    (0..n)
        .map(|i| match i {
            5 => InfoPagina { w: 842.0, h: 595.0, rot: 0 },
            9 => InfoPagina { w: 612.0, h: 792.0, rot: 90 },
            _ => InfoPagina { w: 595.0, h: 842.0, rot: 0 },
        })
        .collect()
}

impl App {
    fn new(_cc: &eframe::CreationContext) -> Self {
        let captura = comun::captura_activa();
        let aj: Ajustes = if captura { Ajustes::default() } else { comun::cargar(MARCA.id, "ajustes.json") };
        let idioma = aj.idioma.unwrap_or_else(comun::idioma_inicial);
        let (tx_info, rx_info) = channel();
        let mut app = Self { guardado: aj.clone(), aj, idioma, pdfs: vec![], imgs: vec![], sel: 0, texto_pag: String::new(), aviso: Aviso::default(), rx_info, tx_info, rx_job: None, progreso: (0, 0), resultado: vec![] };
        if captura {
            let v = comun::vista_captura().unwrap_or_default();
            let f = |n: &str, b: u64, p: usize| Fichero { ruta: PathBuf::from(format!(r"C:\Docs\{n}")), bytes: b, paginas: Some(Ok(ejemplo_paginas(p))) };
            match v.as_str() {
                "vacio" => {}
                "unir" => {
                    app.pdfs = vec![f("contract-signed.pdf", 1_200_000, 8), f("annex-A.pdf", 340_000, 3), f("invoice-2026-114.pdf", 88_000, 1)];
                    app.resultado = vec![(PathBuf::from(r"C:\Docs\merged.pdf"), 1_600_000)];
                }
                _ => {
                    app.aj.herr = Herr::Extraer;
                    app.texto_pag = "2-4, 7".into();
                    app.pdfs = vec![f("annual-report.pdf", 4_300_000, 12)];
                }
            }
        }
        app
    }

    fn t<'a>(&self, en: &'a str, es: &'a str) -> &'a str {
        self.idioma.t(en, es)
    }

    fn corriendo(&self) -> bool {
        self.rx_job.is_some()
    }

    fn lista(&mut self) -> &mut Vec<Fichero> {
        if self.aj.herr == Herr::Imagenes { &mut self.imgs } else { &mut self.pdfs }
    }

    fn agregar(&mut self, rutas: Vec<PathBuf>) {
        let imagenes = self.aj.herr == Herr::Imagenes;
        let mut rechazados = 0;
        for r in rutas {
            let ext = r.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
            let ok = if imagenes { ["jpg", "jpeg", "png", "webp", "bmp", "gif", "tif", "tiff"].contains(&ext.as_str()) } else { ext == "pdf" };
            if !ok {
                rechazados += 1;
                continue;
            }
            if self.lista().iter().any(|f| f.ruta == r) {
                continue;
            }
            let bytes = std::fs::metadata(&r).map(|m| m.len()).unwrap_or(0);
            let paginas = if imagenes { Some(Ok(vec![])) } else { None };
            if !imagenes {
                let (tx, ruta) = (self.tx_info.clone(), r.clone());
                std::thread::spawn(move || {
                    let nombre = ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let res = std::fs::read(&ruta).map_err(|e| e.to_string()).and_then(|b| logica::cargar(&b, &nombre)).map(|d| logica::info_paginas(&d));
                    let _ = tx.send((ruta, res));
                });
            }
            self.lista().push(Fichero { ruta: r, bytes, paginas });
        }
        if rechazados > 0 {
            let m = if imagenes { self.t("This tool only takes images.", "Esta herramienta solo acepta imágenes.") } else { self.t("This tool only takes PDF files.", "Esta herramienta solo acepta archivos PDF.") };
            self.aviso.error(m);
        }
    }

    fn elegir(&mut self) {
        let d = rfd::FileDialog::new();
        let d = if self.aj.herr == Herr::Imagenes { d.add_filter(self.t("Images", "Imágenes"), &["jpg", "jpeg", "png", "webp", "bmp", "gif", "tif", "tiff"]) } else { d.add_filter("PDF", &["pdf"]) };
        if let Some(f) = d.pick_files() {
            self.agregar(f);
        }
    }

    fn sondear(&mut self) {
        while let Ok((r, res)) = self.rx_info.try_recv() {
            if let Some(f) = self.pdfs.iter_mut().find(|f| f.ruta == r) {
                f.paginas = Some(res);
            }
        }
        let mut fin = None;
        if let Some(rx) = &self.rx_job {
            while let Ok(m) = rx.try_recv() {
                match m {
                    Msg::Progreso(a, b) => self.progreso = (a, b),
                    Msg::Fin(r) => fin = Some(r),
                }
            }
        }
        if let Some(r) = fin {
            self.rx_job = None;
            match r {
                Ok(v) => {
                    let total: u64 = v.iter().map(|x| x.1).sum();
                    self.aviso.ok(format!("{} {} · {}", v.len(), self.t("file(s) created", "archivo(s) creado(s)"), logica::tamano_legible(total)));
                    self.resultado = v;
                }
                Err(e) => self.aviso.error(e),
            }
        }
    }

    fn rango_actual(&self) -> Option<Result<Vec<usize>, (String, String)>> {
        let f = self.pdfs.get(self.sel)?;
        let Some(Ok(p)) = &f.paginas else { return None };
        Some(logica::rango(&self.texto_pag, p.len()))
    }

    fn ejecutar(&mut self) {
        let herr = self.aj.herr;
        let imagenes = herr == Herr::Imagenes;
        let rutas: Vec<PathBuf> = if imagenes { self.imgs.iter().map(|f| f.ruta.clone()).collect() } else { self.pdfs.iter().map(|f| f.ruta.clone()).collect() };
        if rutas.is_empty() {
            self.aviso.error(self.t("Add the files first.", "Primero añade los archivos."));
            return;
        }
        if let Some(Err(e)) = self.pdfs.iter().filter(|_| !imagenes).find_map(|f| f.paginas.as_ref().filter(|p| p.is_err())) {
            self.aviso.error(e.clone());
            return;
        }
        let texto = self.texto_pag.clone();
        if herr.usa_paginas() && texto.trim().is_empty() && herr != Herr::Girar {
            self.aviso.error(self.t("Type the pages first. Example: 1-3, 5, 8-", "Escribe las páginas. Ejemplo: 1-3, 5, 8-"));
            return;
        }
        let (giro, marca, salida, ingles) = (self.aj.giro, self.aj.marca.clone(), self.aj.salida.clone(), self.idioma == Idioma::En);
        let (tx, rx) = channel();
        self.rx_job = Some(rx);
        self.progreso = (0, rutas.len());
        self.resultado.clear();
        std::thread::spawn(move || {
            let r = trabajo(herr, &rutas, &texto, giro, &marca, salida.as_deref(), ingles, &tx);
            let _ = tx.send(Msg::Fin(r));
        });
    }
}

/// Parte del mensaje bilingüe «English / Español» que toca.
fn lado(m: &str, ingles: bool) -> String {
    match m.split_once(" / ") {
        Some((en, es)) => if ingles { en } else { es }.to_string(),
        None => m.to_string(),
    }
}

#[allow(clippy::too_many_arguments)]
fn trabajo(herr: Herr, rutas: &[PathBuf], texto: &str, giro: i64, marca: &str, salida: Option<&Path>, ingles: bool, tx: &Sender<Msg>) -> Result<Vec<(PathBuf, u64)>, String> {
    let l = |m: String| lado(&m, ingles);
    let carpeta = |p: &Path| salida.map(Path::to_path_buf).or_else(|| p.parent().map(Path::to_path_buf)).unwrap_or_default();
    let mut fuera = vec![];
    let mut escribir = |dir: &Path, nombre: String, d: &mut lopdf::Document| -> Result<(), String> {
        let bytes = logica::guardar_bytes(d)?;
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let ruta = logica::escribir_libre(&dir.join(nombre), &bytes)?;
        fuera.push((ruta, bytes.len() as u64));
        Ok(())
    };
    let leer = |p: &Path| -> Result<lopdf::Document, String> {
        let n = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        logica::cargar(&std::fs::read(p).map_err(|e| format!("{n}: {e}"))?, &n).map_err(&l)
    };
    let base = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    match herr {
        Herr::Unir => {
            if rutas.len() < 2 {
                return Err(l("Add at least two PDFs to merge / Añade al menos dos PDF para unir".into()));
            }
            let docs = rutas.iter().map(|p| leer(p)).collect::<Result<Vec<_>, _>>()?;
            let mut d = logica::unir(docs).map_err(&l)?;
            escribir(&carpeta(&rutas[0]), "merged.pdf".into(), &mut d)?;
        }
        Herr::Imagenes => {
            let mut d = logica::imagenes_a_pdf(rutas).map_err(&l)?;
            escribir(&carpeta(&rutas[0]), "images.pdf".into(), &mut d)?;
        }
        _ => {
            for (n, p) in rutas.iter().enumerate() {
                let _ = tx.send(Msg::Progreso(n, rutas.len()));
                let dir = carpeta(p);
                let mut d = leer(p)?;
                let total = logica::num_paginas(&d);
                let nombre = base(p);
                let pags = || logica::rango(texto, total).map_err(|(en, es)| if ingles { en } else { es });
                match herr {
                    Herr::Extraer => {
                        logica::seleccionar(&mut d, &pags()?).map_err(&l)?;
                        escribir(&dir, format!("{nombre}-extract.pdf"), &mut d)?;
                    }
                    Herr::Quitar => {
                        logica::quitar(&mut d, &pags()?).map_err(&l)?;
                        escribir(&dir, format!("{nombre}-trimmed.pdf"), &mut d)?;
                    }
                    Herr::Reordenar => {
                        logica::reordenar(&mut d, &pags()?).map_err(&l)?;
                        escribir(&dir, format!("{nombre}-reordered.pdf"), &mut d)?;
                    }
                    Herr::Girar => {
                        let sel = if texto.trim().is_empty() { None } else { Some(pags()?) };
                        logica::girar(&mut d, giro, sel.as_deref()).map_err(&l)?;
                        escribir(&dir, format!("{nombre}-rotated.pdf"), &mut d)?;
                    }
                    Herr::Numerar => {
                        logica::numerar(&mut d).map_err(&l)?;
                        escribir(&dir, format!("{nombre}-numbered.pdf"), &mut d)?;
                    }
                    Herr::Marca => {
                        logica::marca_agua(&mut d, marca).map_err(&l)?;
                        escribir(&dir, format!("{nombre}-watermark.pdf"), &mut d)?;
                    }
                    Herr::Metadatos => {
                        logica::quitar_metadatos(&mut d).map_err(&l)?;
                        escribir(&dir, format!("{nombre}-clean.pdf"), &mut d)?;
                    }
                    Herr::Dividir => {
                        let ancho = total.to_string().len().max(3);
                        for i in 0..total {
                            let mut parte = leer(p)?;
                            logica::seleccionar(&mut parte, &[i]).map_err(&l)?;
                            escribir(&dir, format!("{nombre}-{:0ancho$}.pdf", i + 1), &mut parte)?;
                        }
                    }
                    Herr::Unir | Herr::Imagenes => unreachable!(),
                }
            }
        }
    }
    Ok(fuera)
}

fn recortar(p: &egui::Painter, t: String, f: egui::FontId, c: Color32, w: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(t, f, c);
    job.wrap = egui::text::TextWrapping { max_width: w.max(8.0), max_rows: 1, break_anywhere: true, overflow_character: Some('…') };
    p.layout_job(job)
}

fn tinte(c: Color32, a: u8) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a)
}

impl App {
    fn barra_superior(&mut self, ui: &mut egui::Ui) {
        let p = Paleta::actual(ui.ctx());
        let mut idioma = self.idioma;
        let lema = self.idioma.t("Nothing leaves your PC", "Nada sale de tu PC");
        egui::Panel::top("barra").exact_size(48.0).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                ui.add_space(8.0);
                ui.label(comun::icono(ic::ARCHIVO, 22.0).color(p.acento));
                ui.label(RichText::new(MARCA.nombre).heading());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add_space(8.0);
                    ui.selectable_value(&mut idioma, Idioma::Es, "ES");
                    ui.selectable_value(&mut idioma, Idioma::En, "EN");
                    ui.label(RichText::new(lema).color(p.texto2).size(12.0));
                });
            });
        });
        if idioma != self.idioma {
            self.idioma = idioma;
            self.aj.idioma = Some(idioma);
        }
    }

    fn lateral(&mut self, ui: &mut egui::Ui) {
        let p = Paleta::actual(ui.ctx());
        let idioma = self.idioma;
        let bloqueado = self.corriendo();
        egui::Panel::left("herr").default_size(210.0).size_range(170.0..=260.0).resizable(true).show(ui, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.set_width(ui.available_width());
                for h in HERRAMIENTAS {
                    let activo = self.aj.herr == h;
                    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 50.0), Sense::click());
                    if activo || resp.hovered() {
                        ui.painter().rect_filled(r, CornerRadius::same(8), if activo { tinte(p.acento, 38) } else { p.tenue() });
                    }
                    let g1 = recortar(ui.painter(), h.nombre(idioma).into(), egui::FontId::proportional(14.5), if activo { p.acento } else { p.texto }, r.width() - 20.0);
                    let g2 = recortar(ui.painter(), h.desc(idioma).into(), egui::FontId::proportional(11.5), p.texto2, r.width() - 20.0);
                    ui.painter().galley(r.min + vec2(10.0, 6.0), g1, p.texto);
                    ui.painter().galley(r.min + vec2(10.0, 27.0), g2, p.texto2);
                    if resp.clicked() && !bloqueado && !activo {
                        self.aj.herr = h;
                        self.sel = 0;
                    }
                }
            });
        });
    }

    fn central(&mut self, ui: &mut egui::Ui) {
        let p = Paleta::actual(ui.ctx());
        let idioma = self.idioma;
        let herr = self.aj.herr;
        let imagenes = herr == Herr::Imagenes;
        let bloqueado = self.corriendo();
        let (mut anadir, mut quitar, mut subir, mut bajar, mut vaciar) = (false, None, None, None, false);
        let mut elegido = None;
        let hover = ui.ctx().input(|i| !i.raw.hovered_files.is_empty());
        let marcadas: Vec<usize> = self.rango_actual().and_then(Result::ok).unwrap_or_default();
        let error_rango = if self.texto_pag.trim().is_empty() { None } else { self.rango_actual().and_then(Result::err) };
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(herr.nombre(idioma)).heading());
                ui.label(RichText::new(herr.desc(idioma)).color(p.texto2));
            });
            let lista = if imagenes { &self.imgs } else { &self.pdfs };
            comun::tarjeta(ui, |ui| {
                ui.set_width(ui.available_width());
                if hover {
                    ui.painter().rect_stroke(ui.max_rect().expand(8.0), CornerRadius::same(12), Stroke::new(2.0, p.acento), egui::StrokeKind::Outside);
                }
                if lista.is_empty() {
                    ui.vertical_centered(|ui| {
                        ui.add_space(6.0);
                        ui.label(comun::icono(ic::SUBIR, 30.0).color(p.texto2));
                        ui.label(RichText::new(if imagenes { idioma.t("Drop images here", "Suelta aquí las imágenes") } else { idioma.t("Drop PDF files here", "Suelta aquí los PDF") }).strong());
                        ui.label(RichText::new(idioma.t("Next step: add the files you want to work on.", "Siguiente paso: añade los archivos con los que quieres trabajar.")).color(p.texto2));
                        if ui.button(idioma.t("Choose files…", "Elegir archivos…")).clicked() {
                            anadir = true;
                        }
                        ui.add_space(6.0);
                    });
                    return;
                }
                for (i, f) in lista.iter().enumerate() {
                    ui.horizontal(|ui| {
                        let activo = !imagenes && i == self.sel;
                        let detalle = match &f.paginas {
                            None => idioma.t("reading…", "leyendo…").to_string(),
                            Some(Ok(pg)) if !imagenes => format!("{} {} · {}", pg.len(), idioma.t(if pg.len() == 1 { "page" } else { "pages" }, "págs."), logica::tamano_legible(f.bytes)),
                            Some(Ok(_)) => logica::tamano_legible(f.bytes),
                            Some(Err(_)) => idioma.t("unreadable", "ilegible").to_string(),
                        };
                        let botones = 3.0 * 40.0 + 4.0 * 8.0;
                        let (r, resp) = ui.allocate_exact_size(vec2((ui.available_width() - botones).max(60.0), 34.0), Sense::click());
                        if activo {
                            ui.painter().rect_filled(r, CornerRadius::same(8), tinte(p.acento, 30));
                        }
                        let col = if matches!(f.paginas, Some(Err(_))) { p.peligro } else { p.texto };
                        let nombre = f.ruta.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                        let gd = ui.painter().layout_no_wrap(detalle, egui::FontId::proportional(12.0), p.texto2);
                        let gn = recortar(ui.painter(), nombre, egui::FontId::proportional(14.0), col, r.width() - gd.size().x - 24.0);
                        ui.painter().galley(r.min + vec2(8.0, 8.0), gn, col);
                        ui.painter().galley(egui::pos2(r.right() - 8.0 - gd.size().x, r.min.y + 9.0), gd, p.texto2);
                        if resp.clicked() && !imagenes {
                            elegido = Some(i);
                        }
                        if let Some(Err(e)) = &f.paginas {
                            resp.on_hover_text(e.clone());
                        }
                        ui.add_enabled_ui(!bloqueado, |ui| {
                            if ui.add_enabled(i > 0, egui::Button::new(comun::icono('\u{E08E}', 14.0))).on_hover_text(idioma.t("Move up", "Subir")).clicked() {
                                subir = Some(i);
                            }
                            if ui.add_enabled(i + 1 < lista.len(), egui::Button::new(comun::icono('\u{E03E}', 14.0))).on_hover_text(idioma.t("Move down", "Bajar")).clicked() {
                                bajar = Some(i);
                            }
                            if ui.button(comun::icono(ic::CERRAR, 14.0)).on_hover_text(idioma.t("Remove from list (file is not deleted)", "Quitar de la lista (no borra el archivo)")).clicked() {
                                quitar = Some(i);
                            }
                        });
                    });
                }
                ui.horizontal(|ui| {
                    anadir = ui.button(idioma.t("Add files…", "Añadir archivos…")).clicked();
                    vaciar = ui.button(idioma.t("Clear list", "Vaciar lista")).clicked();
                });
            });
            if herr.usa_paginas() || herr == Herr::Marca {
                comun::tarjeta(ui, |ui| {
                    ui.set_width(ui.available_width());
                    if herr == Herr::Marca {
                        ui.label(RichText::new(idioma.t("Watermark text", "Texto de la marca")).strong());
                        ui.add(egui::TextEdit::singleline(&mut self.aj.marca).desired_width(f32::INFINITY));
                    } else {
                        let etiqueta = match herr {
                            Herr::Reordenar => idioma.t("New order (every page once)", "Nuevo orden (cada página una vez)"),
                            Herr::Girar => idioma.t("Pages to rotate (empty = all)", "Páginas a girar (vacío = todas)"),
                            _ => idioma.t("Pages", "Páginas"),
                        };
                        ui.label(RichText::new(etiqueta).strong());
                        ui.add(egui::TextEdit::singleline(&mut self.texto_pag).hint_text("1-3, 5, 8-").desired_width(f32::INFINITY));
                        if let Some((en, es)) = &error_rango {
                            ui.label(RichText::new(idioma.t(en, es)).color(p.peligro).size(12.5));
                        }
                    }
                    if herr == Herr::Girar {
                        ui.horizontal(|ui| {
                            for (g, t) in [(90, "90° →"), (180, "180°"), (270, "270° ←")] {
                                ui.selectable_value(&mut self.aj.giro, g, t);
                            }
                        });
                    }
                });
            }
            comun::tarjeta(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(idioma.t("Save to", "Guardar en")).strong());
                ui.horizontal_wrapped(|ui| {
                    if ui.selectable_label(self.aj.salida.is_none(), idioma.t("Next to the original", "Junto al original")).clicked() {
                        self.aj.salida = None;
                    }
                    let t = match &self.aj.salida {
                        Some(d) => format!("{}: {}", idioma.t("Folder", "Carpeta"), d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()),
                        None => idioma.t("Choose a folder…", "Elegir carpeta…").to_string(),
                    };
                    if ui.selectable_label(self.aj.salida.is_some(), t).clicked() && let Some(d) = rfd::FileDialog::new().pick_folder() {
                        self.aj.salida = Some(d);
                    }
                });
                ui.label(RichText::new(idioma.t("Originals are never overwritten: name (1).pdf is used if needed.", "Nunca se sobrescribe un original: si hace falta se usa nombre (1).pdf.")).color(p.texto2).size(12.0));
            });
            if !imagenes && herr != Herr::Unir && let Some(Fichero { paginas: Some(Ok(pg)), .. }) = self.pdfs.get(self.sel) {
                ui.label(RichText::new(format!("{} ({})", idioma.t("Pages", "Páginas"), pg.len())).strong());
                let alto = 30.0;
                egui::Frame::new().fill(p.superficie).stroke(Stroke::new(1.0, p.separador)).corner_radius(CornerRadius::same(10)).inner_margin(egui::Margin::same(6)).show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("paginas").max_height(260.0).auto_shrink([false, true]).show_rows(ui, alto, pg.len(), |ui, rango| {
                        for i in rango {
                            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), alto), Sense::hover());
                            if marcadas.contains(&i) {
                                ui.painter().rect_filled(r, CornerRadius::same(6), tinte(p.acento, 38));
                            }
                            let q = &pg[i];
                            let orient = if (q.w - q.h).abs() < 1.0 { idioma.t("square", "cuadrada") } else if q.w > q.h { idioma.t("landscape", "horizontal") } else { idioma.t("portrait", "vertical") };
                            let papel = logica::nombre_papel(q.w, q.h).map(|s| format!(" · {s}")).unwrap_or_default();
                            let rot = if q.rot != 0 { format!(" · {}°", q.rot) } else { String::new() };
                            ui.painter().text(egui::pos2(r.left() + 10.0, r.center().y), egui::Align2::LEFT_CENTER, format!("{}", i + 1), egui::FontId::monospace(13.0), p.acento);
                            let g = recortar(ui.painter(), format!("{:.0} × {:.0} pt · {orient}{papel}{rot}", q.w, q.h), egui::FontId::proportional(13.0), p.texto, r.width() - 60.0);
                            ui.painter().galley(egui::pos2(r.left() + 52.0, r.center().y - 8.0), g, p.texto);
                        }
                    });
                });
                ui.label(RichText::new(idioma.t("Page previews would need a native renderer (pdfium); this list shows number, size and orientation.", "Las miniaturas pedirían un motor nativo (pdfium); esta lista muestra número, tamaño y orientación.")).color(p.texto2).size(11.5));
            }
        });
        if let Some(i) = elegido {
            self.sel = i;
        }
        if anadir {
            self.elegir();
        }
        if vaciar && !bloqueado {
            self.lista().clear();
            self.sel = 0;
        }
        if let Some(i) = quitar {
            self.lista().remove(i);
            self.sel = self.sel.min(self.pdfs.len().saturating_sub(1));
        }
        if let Some(i) = subir {
            self.lista().swap(i, i - 1);
        }
        if let Some(i) = bajar {
            self.lista().swap(i, i + 1);
        }
    }

    fn pie(&mut self, ui: &mut egui::Ui) {
        let p = Paleta::actual(ui.ctx());
        let idioma = self.idioma;
        let corriendo = self.corriendo();
        let progreso = format!("{} {} / {}", idioma.t("Working…", "Procesando…"), self.progreso.0, self.progreso.1);
        let hay = !self.resultado.is_empty();
        let vacia = (if self.aj.herr == Herr::Imagenes { &self.imgs } else { &self.pdfs }).is_empty();
        let etiqueta = self.aj.herr.nombre(idioma).to_string();
        let (mut ir, mut abrir) = (false, false);
        let aviso = &mut self.aviso;
        egui::Panel::bottom("pie").show(ui, |ui| {
            egui::Sides::new().shrink_left().show(
                ui,
                |ui| {
                    if corriendo {
                        ui.spinner();
                        ui.label(RichText::new(progreso).color(p.texto2));
                    } else {
                        aviso.mostrar(ui);
                    }
                },
                |ui| {
                    if vacia || corriendo {
                        ui.add_enabled(false, egui::Button::new(&etiqueta));
                    } else {
                        ir = comun::boton_primario(ui, &etiqueta).on_hover_text("Ctrl+Enter").clicked();
                    }
                    if hay {
                        abrir = ui.button(idioma.t("Open folder", "Abrir carpeta")).clicked();
                    }
                },
            );
        });
        if (ir || ui.ctx().input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter))) && !vacia && !corriendo {
            self.ejecutar();
        }
        if abrir && let Some((r, _)) = self.resultado.first() {
            let _ = std::process::Command::new("explorer.exe").arg(format!("/select,{}", r.display())).spawn();
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.sondear();
        let soltados: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        if !soltados.is_empty() && !self.corriendo() {
            self.agregar(soltados);
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::O)) {
            self.elegir();
        }
        self.barra_superior(ui);
        self.pie(ui);
        self.lateral(ui);
        egui::CentralPanel::default().show(ui, |ui| self.central(ui));
        if self.aj != self.guardado {
            let _ = comun::guardar(MARCA.id, "ajustes.json", &self.aj);
            self.guardado = self.aj.clone();
        }
    }
}

fn main() -> eframe::Result {
    comun::ejecutar(MARCA, App::new)
}
