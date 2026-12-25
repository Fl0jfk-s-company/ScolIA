//! Lecture du scan choisi (papier signé) et encodage pour l'envoi. Le type réel est contrôlé par le serveur.

/// 15 Mio : la limite du serveur.
#[cfg(any(target_arch = "wasm32", test))]
const OCTETS_MAX: usize = 15 * 1024 * 1024;

#[cfg(any(target_arch = "wasm32", test))]
pub fn valider_scan(taille: usize) -> Result<(), &'static str> {
    match taille {
        0 => Err("Ce fichier est vide."),
        t if t > OCTETS_MAX => Err("Ce fichier dépasse 15 Mo."),
        _ => Ok(()),
    }
}

/// Lit le premier fichier d'un champ `<input type="file">` et le rend en base64.
#[cfg(target_arch = "wasm32")]
pub async fn lire_scan(input: web_sys::HtmlInputElement) -> Result<String, String> {
    use base64::Engine as _;
    let fichier = input
        .files()
        .and_then(|l| l.get(0))
        .ok_or("Choisissez le scan signé.")?;
    valider_scan(fichier.size() as usize)?;
    let tampon = wasm_bindgen_futures::JsFuture::from(fichier.array_buffer())
        .await
        .map_err(|_| "Ce fichier n'a pas pu être lu.")?;
    let octets = web_sys::js_sys::Uint8Array::new(&tampon).to_vec();
    Ok(base64::engine::general_purpose::STANDARD.encode(octets))
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn lire_scan(_input: web_sys::HtmlInputElement) -> Result<String, String> {
    Err("Le choix d'un fichier se fait dans le navigateur.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taille_bornee() {
        assert!(valider_scan(0).is_err());
        assert!(valider_scan(OCTETS_MAX + 1).is_err());
        assert!(valider_scan(1000).is_ok());
    }
}
