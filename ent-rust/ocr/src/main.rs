//! `ent-ocr <fichier>` : lit un scan (PDF, PNG, JPEG, WebP) et écrit sur la sortie standard une ligne par boîte de texte :
//! `page <TAB> x <TAB> y <TAB> hauteur <TAB> pente <TAB> texte`. Le serveur (`ent-db`, `comptabilite_ocr`) reconstitue les lignes.
//!
//! Programme **isolé** : aucun réseau, aucun secret, aucune base. Modèles lus dans `ENT_OCR_MODELES` (`det.onnx`, `rec.onnx`,
//! `dict.txt`), ONNX Runtime dans `ORT_DYLIB_PATH`. Dix pages au plus. Tout échec sort en code non nul avec un message court.

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{render, PixmapSettings, RenderCache, RenderSettings};
use image::RgbImage;
use oar_ocr::oarocr::OAROCRBuilder;

const PAGES_MAX: usize = 10;
/// Plus grand côté d'une page envoyée au moteur.
const COTE_MAX: u32 = 3000;
const OCTETS_MAX: u64 = 30 * 1024 * 1024;

fn pages_pdf(octets: Vec<u8>) -> Result<Vec<RgbImage>, String> {
    let pdf = Pdf::new(octets).map_err(|_| "PDF illisible".to_string())?;
    let cache = RenderCache::new();
    let interpreteur = InterpreterSettings::default();
    let rendu = RenderSettings::default();
    let mut pages = Vec::new();
    for page in pdf.pages().iter().take(PAGES_MAX) {
        let (l, h) = page.render_dimensions();
        if !(l > 0.0 && h > 0.0) {
            continue;
        }
        // 200 points par pouce, sans dépasser le plus grand côté.
        let echelle = (200.0 / 72.0_f32).min(COTE_MAX as f32 / l.max(h));
        let image = render(page, &cache, &interpreteur, &rendu, &PixmapSettings { x_scale: echelle, y_scale: echelle, bg_color: WHITE });
        let png = image.into_png().map_err(|_| "rendu impossible".to_string())?;
        pages.push(image::load_from_memory(&png).map_err(|_| "rendu impossible".to_string())?.to_rgb8());
    }
    Ok(pages)
}

fn page_image(octets: &[u8]) -> Result<RgbImage, String> {
    let mut limites = image::Limits::default();
    limites.max_image_width = Some(12_000);
    limites.max_image_height = Some(12_000);
    limites.max_alloc = Some(512 * 1024 * 1024);
    let mut lecteur = image::ImageReader::new(std::io::Cursor::new(octets)).with_guessed_format().map_err(|_| "image illisible".to_string())?;
    lecteur.limits(limites);
    let img = lecteur.decode().map_err(|_| "image illisible".to_string())?;
    let img = if img.width().max(img.height()) > COTE_MAX { img.resize(COTE_MAX, COTE_MAX, image::imageops::FilterType::Triangle) } else { img };
    Ok(img.to_rgb8())
}

fn lire() -> Result<(), String> {
    let chemin = std::env::args_os().nth(1).map(PathBuf::from).ok_or("usage : ent-ocr <fichier>")?;
    let modeles = std::env::var_os("ENT_OCR_MODELES").map(PathBuf::from).ok_or("ENT_OCR_MODELES non défini")?;
    let taille = std::fs::metadata(&chemin).map_err(|_| "fichier introuvable")?.len();
    if taille > OCTETS_MAX {
        return Err("fichier trop grand".into());
    }
    let octets = std::fs::read(&chemin).map_err(|_| "fichier illisible")?;
    let pages = if octets.starts_with(b"%PDF-") { pages_pdf(octets)? } else { vec![page_image(&octets)?] };
    let moteur = OAROCRBuilder::new(modeles.join("det.onnx"), modeles.join("rec.onnx"), modeles.join("dict.txt"))
        .build()
        .map_err(|e| format!("moteur indisponible : {e}"))?;
    let sortie = std::io::stdout();
    let mut sortie = sortie.lock();
    for (k, page) in pages.into_iter().enumerate() {
        let resultat = moteur.predict(&[page]).map_err(|e| format!("lecture impossible : {e}"))?;
        for zone in resultat.first().map(|r| r.text_regions.as_slice()).unwrap_or_default() {
            let Some(texte) = zone.text.as_ref() else { continue };
            let points = &zone.bounding_box.points;
            if points.is_empty() {
                continue;
            }
            let n = points.len() as f32;
            let cx = points.iter().map(|p| p.x).sum::<f32>() / n;
            let cy = points.iter().map(|p| p.y).sum::<f32>() / n;
            // Hauteur du texte : le côté gauche de la boîte (la hauteur du rectangle englobant grandit avec l'inclinaison).
            let haut = match (points.first(), points.get(3)) {
                (Some(a), Some(b)) => (b.x - a.x).hypot(b.y - a.y),
                _ => points.iter().map(|p| p.y).fold(f32::MIN, f32::max) - points.iter().map(|p| p.y).fold(f32::MAX, f32::min),
            };
            // Pente du bord supérieur, seulement pour une boîte assez large pour la mesurer.
            let pente = match (points.first(), points.get(1)) {
                (Some(a), Some(b)) if (b.x - a.x).abs() > 20.0 => (b.y - a.y) / (b.x - a.x),
                _ => f32::NAN,
            };
            let texte: String = texte.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
            writeln!(sortie, "{}\t{cx:.1}\t{cy:.1}\t{haut:.1}\t{pente:.4}\t{texte}", k + 1).map_err(|_| "écriture impossible")?;
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    match lire() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("ent-ocr : {e}");
            ExitCode::FAILURE
        }
    }
}
