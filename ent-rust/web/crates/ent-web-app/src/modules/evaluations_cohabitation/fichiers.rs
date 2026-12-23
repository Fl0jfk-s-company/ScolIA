//! Lecture des fichiers choisis dans un champ `<input type="file" multiple>`. Hors navigateur (rendu serveur, tests
//! natifs), rien n'est lu. Seuls le nom et la taille sont contrôlés ici ; le type réel (PDF) est contrôlé par le serveur.

/// Taille maximale d'un bulletin (le serveur reste juge).
pub const BULLETIN_MAX_OCTETS: usize = 10 * 1024 * 1024;

/// Fichier lu, ou refus (nom du fichier, raison).
pub type FichierLu = Result<(String, Vec<u8>), (String, String)>;

/// Contrôle de forme du nom et de la taille.
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn valider_fichier(nom: &str, taille: usize) -> Result<String, String> {
    let nom = nom.trim();
    if nom.is_empty() || nom.chars().count() > 200 || nom.contains(['/', '\\', '\0']) {
        return Err("nom de fichier non accepté".into());
    }
    if taille == 0 {
        return Err("fichier vide".into());
    }
    if taille > BULLETIN_MAX_OCTETS {
        return Err("fichier de plus de 10 Mo".into());
    }
    Ok(nom.to_string())
}

#[cfg(target_arch = "wasm32")]
pub async fn lire_fichiers(input: &web_sys::HtmlInputElement) -> Vec<FichierLu> {
    let mut sortie = Vec::new();
    let Some(liste) = input.files() else {
        return sortie;
    };
    for i in 0..liste.length() {
        let Some(f) = liste.get(i) else { continue };
        let nom_brut = f.name();
        let nom = match valider_fichier(&nom_brut, f.size() as usize) {
            Ok(n) => n,
            Err(m) => {
                sortie.push(Err((nom_brut, m)));
                continue;
            }
        };
        match wasm_bindgen_futures::JsFuture::from(f.array_buffer()).await {
            Ok(tampon) => {
                let octets = web_sys::js_sys::Uint8Array::new(&tampon).to_vec();
                sortie.push(Ok((nom, octets)));
            }
            Err(_) => sortie.push(Err((nom, "fichier illisible".into()))),
        }
    }
    sortie
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn lire_fichiers(_input: &web_sys::HtmlInputElement) -> Vec<FichierLu> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_nom_et_la_taille_sont_controles() {
        assert!(valider_fichier("", 10).is_err());
        assert!(valider_fichier("a/b.pdf", 10).is_err());
        assert!(valider_fichier("a\\b.pdf", 10).is_err());
        assert!(valider_fichier("a.pdf", 0).is_err());
        assert!(valider_fichier("a.pdf", BULLETIN_MAX_OCTETS + 1).is_err());
        assert_eq!(valider_fichier(" a.pdf ", 10).unwrap(), "a.pdf");
    }
}
