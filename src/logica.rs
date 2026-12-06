//! Lógica pura de PDF con `lopdf` (Rust puro, sin pdfium): unir, dividir, extraer, quitar, reordenar, girar,
//! numerar, marca de agua, quitar metadatos e imágenes a PDF.

use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use std::collections::BTreeSet;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

type R<T> = Result<T, String>;
const HEREDABLES: [&[u8]; 4] = [b"Resources", b"MediaBox", b"CropBox", b"Rotate"];

pub fn cargar(bytes: &[u8], nombre: &str) -> R<Document> {
    let d = Document::load_mem(bytes).map_err(|_| format!("{nombre}: not a valid PDF / no es un PDF válido"))?;
    if d.is_encrypted() {
        return Err(format!("{nombre}: password-protected / tiene contraseña"));
    }
    Ok(d)
}

pub fn guardar_bytes(d: &mut Document) -> R<Vec<u8>> {
    d.compress();
    let mut v = Vec::new();
    d.save_to(&mut v).map_err(|e| e.to_string())?;
    Ok(v)
}

/// "1-3, 5, 8-" → índices base 0 en el orden escrito. Errores con el texto a mostrar (inglés, español).
pub fn rango(texto: &str, total: usize) -> Result<Vec<usize>, (String, String)> {
    let mut out = vec![];
    for t in texto.split([',', ';', ' ']).filter(|s| !s.is_empty()) {
        let malo = || (format!("I don't understand \"{t}\". Example: 1-3, 5, 8-"), format!("No entiendo «{t}». Ejemplo: 1-3, 5, 8-"));
        let (a, b) = match t.split_once('-') {
            None => {
                let n: usize = t.parse().map_err(|_| malo())?;
                (n, n)
            }
            Some((a, b)) => {
                let a = if a.is_empty() { 1 } else { a.parse().map_err(|_| malo())? };
                let b = if b.is_empty() { total } else { b.parse().map_err(|_| malo())? };
                (a, b)
            }
        };
        if a < 1 || b > total || a > b {
            return Err((format!("\"{t}\" doesn't exist: the PDF has {total} pages"), format!("«{t}» no existe: el PDF tiene {total} páginas")));
        }
        out.extend(a - 1..b);
    }
    if out.is_empty() {
        return Err(("Enter the pages. Example: 1-3, 5, 8-".into(), "Indica las páginas. Ejemplo: 1-3, 5, 8-".into()));
    }
    Ok(out)
}

fn heredado(d: &Document, pagina: ObjectId, clave: &[u8]) -> Option<Object> {
    let mut id = pagina;
    for _ in 0..64 {
        let dic = d.get_dictionary(id).ok()?;
        if let Ok(v) = dic.get(clave) {
            return Some(d.dereference(v).ok().map(|(_, o)| o.clone()).unwrap_or_else(|| v.clone()));
        }
        id = dic.get(b"Parent").and_then(Object::as_reference).ok()?;
    }
    None
}

fn materializar(d: &mut Document, pagina: ObjectId) {
    for k in HEREDABLES {
        let propia = d.get_dictionary(pagina).is_ok_and(|p| p.has(k));
        if !propia && let Some(v) = heredado(d, pagina, k) && let Ok(p) = d.get_dictionary_mut(pagina) {
            p.set(k, v);
        }
    }
}

/// Reconstruye el árbol de páginas con exactamente `paginas` (en ese orden) y poda lo que sobra.
fn reconstruir(d: &mut Document, paginas: &[ObjectId]) -> R<()> {
    let raiz = d.trailer.get(b"Root").and_then(Object::as_reference).map_err(|e| e.to_string())?;
    let pages_id = d.get_dictionary(raiz).and_then(|c| c.get(b"Pages")).and_then(Object::as_reference).map_err(|e| e.to_string())?;
    for &p in paginas {
        materializar(d, p);
        d.get_dictionary_mut(p).map_err(|e| e.to_string())?.set("Parent", Object::Reference(pages_id));
    }
    let pd = d.get_dictionary_mut(pages_id).map_err(|e| e.to_string())?;
    pd.set("Kids", paginas.iter().map(|&p| Object::Reference(p)).collect::<Vec<_>>());
    pd.set("Count", paginas.len() as i64);
    let cat = d.get_dictionary_mut(raiz).map_err(|e| e.to_string())?;
    for k in [&b"Outlines"[..], b"Names", b"OpenAction", b"PageLabels", b"StructTreeRoot", b"Dests"] {
        cat.remove(k); // marcadores y destinos apuntarían a páginas que ya no están
    }
    d.prune_objects();
    Ok(())
}

pub fn num_paginas(d: &Document) -> usize {
    d.get_pages().len()
}

/// Deja solo las páginas indicadas (base 0), en ese orden y sin repetir.
pub fn seleccionar(d: &mut Document, indices: &[usize]) -> R<()> {
    let ids: Vec<ObjectId> = d.get_pages().values().copied().collect();
    let mut vistos = BTreeSet::new();
    let elegidas: Vec<ObjectId> = indices.iter().filter(|i| vistos.insert(**i)).filter_map(|&i| ids.get(i).copied()).collect();
    if elegidas.is_empty() {
        return Err("No pages left / No queda ninguna página".into());
    }
    reconstruir(d, &elegidas)
}

pub fn quitar(d: &mut Document, fuera: &[usize]) -> R<()> {
    let n = num_paginas(d);
    let fuera: BTreeSet<usize> = fuera.iter().copied().collect();
    let quedan: Vec<usize> = (0..n).filter(|i| !fuera.contains(i)).collect();
    if quedan.is_empty() {
        return Err("You can't remove every page / No puedes quitar todas las páginas".into());
    }
    seleccionar(d, &quedan)
}

/// El nuevo orden debe nombrar cada página exactamente una vez.
pub fn reordenar(d: &mut Document, orden: &[usize]) -> R<()> {
    let n = num_paginas(d);
    let set: BTreeSet<usize> = orden.iter().copied().collect();
    if orden.len() != n || set.len() != n {
        return Err(format!("The new order must list all {n} pages exactly once / El nuevo orden debe nombrar las {n} páginas una sola vez"));
    }
    seleccionar(d, orden)
}

pub fn unir(docs: Vec<Document>) -> R<Document> {
    let mut dest = Document::with_version("1.5");
    let mut max = 1u32;
    let mut paginas = vec![];
    for mut d in docs {
        d.renumber_objects_with(max);
        max = d.max_id + 1;
        let ids: Vec<ObjectId> = d.get_pages().values().copied().collect();
        for &p in &ids {
            materializar(&mut d, p);
        }
        paginas.extend(ids);
        dest.objects.extend(d.objects);
    }
    if paginas.is_empty() {
        return Err("Nothing to merge / Nada que unir".into());
    }
    dest.max_id = max;
    let pages_id = dest.new_object_id();
    for &p in &paginas {
        dest.get_dictionary_mut(p).map_err(|e| e.to_string())?.set("Parent", Object::Reference(pages_id));
    }
    dest.objects.insert(pages_id, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => paginas.iter().map(|&p| Object::Reference(p)).collect::<Vec<_>>(), "Count" => paginas.len() as i64 }));
    let cat = dest.add_object(dictionary! { "Type" => "Catalog", "Pages" => Object::Reference(pages_id) });
    dest.trailer.set("Root", Object::Reference(cat));
    dest.prune_objects();
    Ok(dest)
}

/// Gira las páginas indicadas (todas si `solo` es None) `grados` (90, 180, 270).
pub fn girar(d: &mut Document, grados: i64, solo: Option<&[usize]>) -> R<()> {
    let ids: Vec<ObjectId> = d.get_pages().values().copied().collect();
    for (i, id) in ids.into_iter().enumerate() {
        if solo.is_some_and(|s| !s.contains(&i)) {
            continue;
        }
        let actual = heredado(d, id, b"Rotate").and_then(|o| o.as_i64().ok()).unwrap_or(0);
        d.get_dictionary_mut(id).map_err(|e| e.to_string())?.set("Rotate", (actual + grados).rem_euclid(360));
    }
    Ok(())
}

pub fn quitar_metadatos(d: &mut Document) -> R<()> {
    if let Ok(Object::Reference(id)) = d.trailer.get(b"Info").cloned() {
        d.objects.remove(&id);
    }
    d.trailer.remove(b"Info");
    d.trailer.remove(b"ID");
    let raiz = d.trailer.get(b"Root").and_then(Object::as_reference).map_err(|e| e.to_string())?;
    d.get_dictionary_mut(raiz).map_err(|e| e.to_string())?.remove(b"Metadata");
    d.prune_objects();
    Ok(())
}

/// (ancho, alto) en puntos tras aplicar la rotación, y los grados de rotación.
pub fn medidas(d: &Document, pagina: ObjectId) -> (f64, f64, i64) {
    let caja = heredado(d, pagina, b"MediaBox").and_then(|o| o.as_array().ok().cloned()).unwrap_or_default();
    let n: Vec<f64> = caja.iter().filter_map(|o| o.as_float_f64().ok()).collect();
    let (w, h) = if n.len() == 4 { ((n[2] - n[0]).abs(), (n[3] - n[1]).abs()) } else { (612.0, 792.0) };
    let rot = heredado(d, pagina, b"Rotate").and_then(|o| o.as_i64().ok()).unwrap_or(0).rem_euclid(360);
    if rot % 180 == 90 { (h, w, rot) } else { (w, h, rot) }
}

pub fn nombre_papel(w: f64, h: f64) -> Option<&'static str> {
    let (a, b) = if w < h { (w, h) } else { (h, w) };
    let casi = |x: f64, y: f64| (a - x).abs() < 3.0 && (b - y).abs() < 3.0;
    [("A3", 841.9, 1190.6), ("A4", 595.3, 841.9), ("A5", 419.5, 595.3), ("Letter", 612.0, 792.0), ("Legal", 612.0, 1008.0)].into_iter().find(|(_, x, y)| casi(*x, *y)).map(|(n, _, _)| n)
}

pub struct InfoPagina {
    pub w: f64,
    pub h: f64,
    pub rot: i64,
}

pub fn info_paginas(d: &Document) -> Vec<InfoPagina> {
    d.get_pages().values().map(|&p| {
        let (w, h, rot) = medidas(d, p);
        InfoPagina { w, h, rot }
    }).collect()
}

fn escapar(t: &str) -> Vec<u8> {
    // WinAnsi aproximado: lo que no cabe en Latin-1 pasa a «?»
    let mut v = vec![];
    for c in t.chars() {
        let b = if (c as u32) < 256 { c as u8 } else { b'?' };
        if matches!(b, b'(' | b')' | b'\\') {
            v.push(b'\\');
        }
        v.push(b);
    }
    v
}

/// Añade a cada página un trozo de contenido (entre q/Q para no heredar estado gráfico) y los recursos que use.
fn pintar(d: &mut Document, contenido: impl Fn(usize, usize, f64, f64, f64, f64) -> Vec<u8>, fuente: &str, grafico: Option<Dictionary>) -> R<()> {
    let ids: Vec<ObjectId> = d.get_pages().values().copied().collect();
    let total = ids.len();
    let font = d.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => fuente, "Encoding" => "WinAnsiEncoding" });
    let q = d.add_object(Stream::new(Dictionary::new(), b"q".to_vec()));
    for (i, id) in ids.into_iter().enumerate() {
        materializar(d, id);
        let mut res = match d.get_dictionary(id).and_then(|p| p.get(b"Resources")).ok() {
            Some(Object::Reference(r)) => d.get_dictionary(*r).cloned().unwrap_or_default(),
            Some(Object::Dictionary(x)) => x.clone(),
            _ => Dictionary::new(),
        };
        let sub = |res: &Dictionary, k: &[u8], d: &Document| match res.get(k) {
            Ok(Object::Reference(r)) => d.get_dictionary(*r).cloned().unwrap_or_default(),
            Ok(Object::Dictionary(x)) => x.clone(),
            _ => Dictionary::new(),
        };
        let mut fonts = sub(&res, b"Font", d);
        fonts.set("FAldo", Object::Reference(font));
        res.set("Font", fonts);
        if let Some(g) = &grafico {
            let mut gs = sub(&res, b"ExtGState", d);
            gs.set("GAldo", g.clone());
            res.set("ExtGState", gs);
        }
        let (w, h, rot) = medidas(d, id);
        let _ = rot;
        let caja = heredado(d, id, b"MediaBox").and_then(|o| o.as_array().ok().cloned()).unwrap_or_default();
        let n: Vec<f64> = caja.iter().filter_map(|o| o.as_float_f64().ok()).collect();
        let (x0, y0) = if n.len() == 4 { (n[0].min(n[2]), n[1].min(n[3])) } else { (0.0, 0.0) };
        let mut c = b"Q\nq\n".to_vec();
        c.extend(contenido(i, total, w, h, x0, y0));
        c.extend(b"\nQ");
        let propio = d.add_object(Stream::new(Dictionary::new(), c));
        let previo: Vec<Object> = match d.get_dictionary(id).and_then(|p| p.get(b"Contents")).ok().cloned() {
            Some(Object::Reference(r)) => match d.get_object(r) {
                Ok(Object::Array(a)) => a.clone(),
                _ => vec![Object::Reference(r)],
            },
            Some(Object::Array(a)) => a,
            _ => vec![],
        };
        let mut lista = vec![Object::Reference(q)];
        lista.extend(previo);
        lista.push(Object::Reference(propio));
        let p = d.get_dictionary_mut(id).map_err(|e| e.to_string())?;
        p.set("Contents", lista);
        p.set("Resources", res);
    }
    Ok(())
}

/// «3/10» centrado al pie. Los dígitos y «/» de Helvetica miden 0,556 y 0,278 em: ancho exacto.
pub fn numerar(d: &mut Document) -> R<()> {
    pintar(d, |i, n, w, _h, x0, y0| {
        let t = format!("{}/{}", i + 1, n);
        let ancho: f64 = t.chars().map(|c| if c == '/' { 0.278 } else { 0.556 }).sum::<f64>() * 9.0;
        format!("BT /FAldo 9 Tf 0.18 g {:.2} {:.2} Td ({t}) Tj ET", x0 + w / 2.0 - ancho / 2.0, y0 + 18.0).into_bytes()
    }, "Helvetica", None)
}

/// Texto diagonal translúcido. Ancho estimado (0,6 em por carácter): el centrado es aproximado.
pub fn marca_agua(d: &mut Document, texto: &str) -> R<()> {
    let texto = texto.trim();
    if texto.is_empty() {
        return Err("Type the watermark text / Escribe el texto de la marca".into());
    }
    let t = escapar(texto);
    let n = texto.chars().count().max(1) as f64;
    let gs = dictionary! { "Type" => "ExtGState", "ca" => 0.18, "CA" => 0.18 };
    pintar(d, move |_, _, w, h, x0, y0| {
        let tam = (w * 1.0 / (n * 0.6)).min(60.0);
        let largo = n * 0.6 * tam;
        let (c, s) = (std::f64::consts::FRAC_1_SQRT_2, std::f64::consts::FRAC_1_SQRT_2);
        let mut v = format!("/GAldo gs 1 0.14 0 rg BT /FAldo {tam:.1} Tf {c:.4} {s:.4} {:.4} {c:.4} {:.2} {:.2} Tm (", -s, x0 + w / 2.0 - largo / 2.0 * c, y0 + h / 2.0 - largo / 2.0 * s).into_bytes();
        v.extend(&t);
        v.extend(b") Tj ET");
        v
    }, "Helvetica-Bold", Some(gs))
}

/// Imágenes (una por página, del tamaño de la imagen en puntos) a un PDF nuevo.
pub fn imagenes_a_pdf(rutas: &[PathBuf]) -> R<Document> {
    use image::{ImageDecoder, ImageReader};
    let mut d = Document::with_version("1.5");
    let pages_id = d.new_object_id();
    let mut kids = vec![];
    for r in rutas {
        let nombre = r.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let err = |e: &dyn std::fmt::Display| format!("{nombre}: {e}");
        let mut dec = ImageReader::open(r).map_err(|e| err(&e))?.with_guessed_format().map_err(|e| err(&e))?.into_decoder().map_err(|e| err(&e))?;
        let o = dec.orientation().map_err(|e| err(&e))?;
        let es_jpeg = matches!(r.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).as_deref(), Some("jpg" | "jpeg"));
        let color = dec.color_type();
        let crudo = es_jpeg && o == image::metadata::Orientation::NoTransforms && matches!(color, image::ColorType::Rgb8 | image::ColorType::L8);
        let (w, h) = dec.dimensions();
        let (stream, ancho, alto) = if crudo {
            let gris = color == image::ColorType::L8;
            let dic = dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => w as i64, "Height" => h as i64, "ColorSpace" => if gris { "DeviceGray" } else { "DeviceRGB" }, "BitsPerComponent" => 8, "Filter" => "DCTDecode" };
            (Stream::new(dic, std::fs::read(r).map_err(|e| err(&e))?), w, h)
        } else {
            let mut img = image::DynamicImage::from_decoder(dec).map_err(|e| err(&e))?;
            img.apply_orientation(o);
            let rgba = img.to_rgba8();
            let mut rgb = Vec::with_capacity(rgba.len() / 4 * 3);
            for p in rgba.pixels() {
                let a = p[3] as u32;
                rgb.extend(p.0[..3].iter().map(|&c| ((c as u32 * a + 255 * (255 - a) + 127) / 255) as u8));
            }
            let dic = dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => rgba.width() as i64, "Height" => rgba.height() as i64, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 };
            let mut s = Stream::new(dic, rgb);
            let _ = s.compress();
            (s, rgba.width(), rgba.height())
        };
        let im = d.add_object(stream);
        let cont = d.add_object(Stream::new(Dictionary::new(), format!("q {ancho} 0 0 {alto} 0 0 cm /Im0 Do Q").into_bytes()));
        let pagina = d.add_object(dictionary! { "Type" => "Page", "Parent" => Object::Reference(pages_id), "MediaBox" => vec![0.into(), 0.into(), (ancho as i64).into(), (alto as i64).into()], "Resources" => dictionary! { "XObject" => dictionary! { "Im0" => Object::Reference(im) } }, "Contents" => Object::Reference(cont) });
        kids.push(Object::Reference(pagina));
    }
    if kids.is_empty() {
        return Err("No images / Sin imágenes".into());
    }
    let n = kids.len() as i64;
    d.objects.insert(pages_id, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => n }));
    let cat = d.add_object(dictionary! { "Type" => "Catalog", "Pages" => Object::Reference(pages_id) });
    d.trailer.set("Root", Object::Reference(cat));
    Ok(d)
}

/// Crea `base`, `base (1)`… sin pisar nada y escribe los bytes. Devuelve la ruta final.
pub fn escribir_libre(base: &Path, datos: &[u8]) -> R<PathBuf> {
    let stem = base.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = base.extension().map(|s| format!(".{}", s.to_string_lossy())).unwrap_or_default();
    for n in 0..10_000u32 {
        let ruta = if n == 0 { base.to_path_buf() } else { base.with_file_name(format!("{stem} ({n}){ext}")) };
        match OpenOptions::new().write(true).create_new(true).open(&ruta) {
            Ok(mut f) => {
                if let Err(e) = f.write_all(datos) {
                    drop(f);
                    let _ = std::fs::remove_file(&ruta);
                    return Err(e.to_string());
                }
                return Ok(ruta);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err("no free name".into())
}

pub fn tamano_legible(b: u64) -> String {
    if b >= 1 << 20 { format!("{:.1} MB", b as f64 / 1048576.0) } else { format!("{} KB", (b / 1024).max(1)) }
}

#[cfg(test)]
mod pruebas {
    use super::*;

    /// PDF de n páginas con un texto distinto en cada una (el número, para reconocerlas).
    fn pdf(n: usize) -> Document {
        let mut d = Document::with_version("1.5");
        let pages = d.new_object_id();
        let font = d.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" });
        let mut kids = vec![];
        for i in 1..=n {
            let c = d.add_object(Stream::new(Dictionary::new(), format!("BT /F1 24 Tf 50 700 Td (Page {i}) Tj ET").into_bytes()));
            let p = d.add_object(dictionary! { "Type" => "Page", "Parent" => Object::Reference(pages), "Contents" => Object::Reference(c) });
            kids.push(Object::Reference(p));
        }
        // MediaBox y recursos heredados del nodo Pages: caso real que hay que sobrevivir
        d.objects.insert(pages, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => n as i64, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Resources" => dictionary! { "Font" => dictionary! { "F1" => Object::Reference(font) } } }));
        let cat = d.add_object(dictionary! { "Type" => "Catalog", "Pages" => Object::Reference(pages) });
        d.trailer.set("Root", Object::Reference(cat));
        let info = d.add_object(dictionary! { "Author" => Object::string_literal("Alguien"), "Producer" => Object::string_literal("X") });
        d.trailer.set("Info", Object::Reference(info));
        d
    }

    fn recargar(d: &mut Document) -> Document {
        cargar(&guardar_bytes(d).unwrap(), "t.pdf").unwrap()
    }

    fn textos(d: &Document) -> Vec<String> {
        d.get_pages().values().map(|&p| String::from_utf8_lossy(&d.get_page_content(p)).to_string()).collect()
    }

    #[test]
    fn rangos() {
        assert_eq!(rango("1-3, 5, 8-", 9).unwrap(), vec![0, 1, 2, 4, 7, 8]);
        assert_eq!(rango("3,1", 5).unwrap(), vec![2, 0]);
        assert!(rango("0", 5).is_err());
        assert!(rango("6", 5).is_err());
        assert!(rango("a", 5).is_err());
        assert!(rango("", 5).is_err());
        assert!(rango("4-2", 5).is_err());
    }

    #[test]
    fn extraer_conserva_orden_tamano_heredado_y_texto() {
        let mut d = pdf(5);
        seleccionar(&mut d, &[3, 0, 3]).unwrap();
        let d = recargar(&mut d);
        assert_eq!(num_paginas(&d), 2);
        let t = textos(&d);
        assert!(t[0].contains("Page 4") && t[1].contains("Page 1"));
        let i = info_paginas(&d);
        assert_eq!((i[0].w, i[0].h), (595.0, 842.0));
        assert_eq!(nombre_papel(i[0].w, i[0].h), Some("A4"));
        assert!(d.get_page_fonts(*d.get_pages().values().next().unwrap()).is_ok());
    }

    #[test]
    fn quitar_y_reordenar() {
        let mut d = pdf(4);
        quitar(&mut d, &[1, 2]).unwrap();
        assert_eq!(num_paginas(&recargar(&mut d)), 2);
        assert!(quitar(&mut pdf(2), &[0, 1]).is_err());
        let mut d = pdf(3);
        reordenar(&mut d, &[2, 0, 1]).unwrap();
        let d = recargar(&mut d);
        assert!(textos(&d)[0].contains("Page 3"));
        assert!(reordenar(&mut pdf(3), &[0, 1]).is_err());
        assert!(reordenar(&mut pdf(3), &[0, 0, 1]).is_err());
    }

    #[test]
    fn unir_en_orden() {
        let mut m = unir(vec![pdf(2), pdf(3)]).unwrap();
        let m = recargar(&mut m);
        assert_eq!(num_paginas(&m), 5);
        let t = textos(&m);
        assert!(t[1].contains("Page 2") && t[2].contains("Page 1"));
        assert!(m.get_page_fonts(*m.get_pages().values().nth(4).unwrap()).is_ok(), "recursos heredados sobreviven");
    }

    #[test]
    fn girar_acumula() {
        let mut d = pdf(2);
        girar(&mut d, 90, Some(&[0])).unwrap();
        girar(&mut d, 270, Some(&[1])).unwrap();
        girar(&mut d, 90, Some(&[0])).unwrap();
        let d = recargar(&mut d);
        let i = info_paginas(&d);
        assert_eq!((i[0].rot, i[1].rot), (180, 270));
        assert_eq!((i[1].w, i[1].h), (842.0, 595.0));
    }

    #[test]
    fn numerar_y_marca_no_rompen_el_contenido() {
        let mut d = pdf(3);
        numerar(&mut d).unwrap();
        marca_agua(&mut d, "DRAFT (v1)").unwrap();
        let d = recargar(&mut d);
        let t = textos(&d);
        assert!(t[2].contains("Page 3") && t[2].contains("(3/3) Tj") && t[2].contains("DRAFT \\(v1\\)"));
        assert!(marca_agua(&mut pdf(1), "  ").is_err());
    }

    #[test]
    fn metadatos_fuera() {
        let mut d = pdf(1);
        quitar_metadatos(&mut d).unwrap();
        let d = recargar(&mut d);
        assert!(d.trailer.get(b"Info").is_err());
        assert!(!d.objects.values().any(|o| matches!(o, Object::Dictionary(x) if x.has(b"Author"))));
    }

    #[test]
    fn imagenes_a_pdf_y_nombres_libres() {
        let dir = std::env::temp_dir().join(format!("aldo-prueba-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("a.png");
        let b = dir.join("b.jpg");
        image::RgbaImage::from_pixel(40, 20, image::Rgba([255, 0, 0, 128])).save(&a).unwrap();
        image::RgbImage::from_pixel(10, 30, image::Rgb([0, 255, 0])).save(&b).unwrap();
        let mut d = imagenes_a_pdf(&[a, b]).unwrap();
        let d = recargar(&mut d);
        let i = info_paginas(&d);
        assert_eq!((i.len(), i[0].w, i[1].h), (2, 40.0, 30.0));
        let p1 = escribir_libre(&dir.join("x.pdf"), b"1").unwrap();
        let p2 = escribir_libre(&dir.join("x.pdf"), b"2").unwrap();
        assert_eq!(p2.file_name().unwrap(), "x (1).pdf");
        assert_eq!(std::fs::read(p1).unwrap(), b"1");
        assert!(cargar(b"no soy pdf", "z.pdf").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
