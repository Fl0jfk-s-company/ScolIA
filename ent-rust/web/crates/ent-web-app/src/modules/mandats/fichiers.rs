//! Accès navigateur : lecture du scan d'un mandat papier. Hors navigateur (rendu serveur, tests natifs) la lecture ne
//! fait rien. Le type réel du fichier est contrôlé par le serveur, jamais par la page.

/// Taille maximale du scan (alignée sur la limite du serveur, qui reste juge).
const SCAN_MAX_OCTETS: usize = 10 * 1024 * 1024;

/// Scan lu en mémoire. Pas de `Debug` : la pièce porte des coordonnées bancaires.
#[derive(Clone, PartialEq, Eq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub struct Scan {
    pub nom: String,
    pub mime: String,
    pub octets: Vec<u8>,
}

/// Lit le premier fichier du champ `<input type="file">` ; `Ok(None)` si la sélection est vide.
#[cfg(target_arch = "wasm32")]
pub async fn lire_scan(input: &web_sys::HtmlInputElement) -> Result<Option<Scan>, String> {
    let Some(fichier) = input.files().and_then(|l| l.get(0)) else {
        return Ok(None);
    };
    if fichier.size() as usize > SCAN_MAX_OCTETS {
        return Err("Ce fichier dépasse 10 Mo.".into());
    }
    let Ok(tampon) = wasm_bindgen_futures::JsFuture::from(fichier.array_buffer()).await else {
        return Err("Ce fichier n'a pas pu être lu.".into());
    };
    let octets = web_sys::js_sys::Uint8Array::new(&tampon).to_vec();
    if octets.is_empty() {
        return Err("Ce fichier est vide.".into());
    }
    Ok(Some(Scan {
        nom: fichier.name(),
        mime: fichier.type_(),
        octets,
    }))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn lire_scan(_input: &web_sys::HtmlInputElement) -> Result<Option<Scan>, String> {
    let _ = SCAN_MAX_OCTETS;
    Ok(None)
}
