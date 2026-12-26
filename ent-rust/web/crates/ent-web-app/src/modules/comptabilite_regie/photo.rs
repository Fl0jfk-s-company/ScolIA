//! Choix de la photo du justificatif (navigateur). Hors navigateur (rendu serveur, tests natifs) ces fonctions ne font rien. Seuls le
//! nom et la taille sont contrôlés ici ; le type réel est décidé par le serveur (signature binaire).

/// Taille maximale d'une photo (alignée sur la limite du serveur, qui reste juge).
pub const PHOTO_MAX_OCTETS: usize = 10 * 1024 * 1024;

#[derive(Clone, PartialEq, Eq)]
pub struct Photo {
    pub nom: String,
    pub mime: String,
    pub octets: Vec<u8>,
}

impl std::fmt::Debug for Photo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Photo")
            .field("nom", &self.nom)
            .field("taille", &self.octets.len())
            .finish()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub enum Lecture {
    Aucun,
    Fichier(Photo),
    Refuse(String),
}

#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub fn valider_photo(nom: &str, taille: usize) -> Result<String, String> {
    let nom = nom.trim();
    if nom.is_empty() || nom.chars().count() > 120 || nom.contains(['/', '\\', '\0']) {
        return Err("Ce nom de fichier n'est pas accepté.".into());
    }
    if taille == 0 {
        return Err("Ce fichier est vide.".into());
    }
    if taille > PHOTO_MAX_OCTETS {
        return Err("Ce fichier dépasse 10 Mo.".into());
    }
    Ok(nom.to_string())
}

#[cfg(target_arch = "wasm32")]
pub async fn lire_photo(input: &web_sys::HtmlInputElement) -> Lecture {
    let Some(fichier) = input.files().and_then(|l| l.get(0)) else {
        return Lecture::Aucun;
    };
    let nom = match valider_photo(&fichier.name(), fichier.size() as usize) {
        Ok(n) => n,
        Err(e) => return Lecture::Refuse(e),
    };
    let Ok(tampon) = wasm_bindgen_futures::JsFuture::from(fichier.array_buffer()).await else {
        return Lecture::Refuse("Ce fichier n'a pas pu être lu.".into());
    };
    let octets = web_sys::js_sys::Uint8Array::new(&tampon).to_vec();
    if octets.is_empty() || octets.len() > PHOTO_MAX_OCTETS {
        return Lecture::Refuse("Ce fichier est vide ou trop volumineux.".into());
    }
    Lecture::Fichier(Photo {
        nom,
        mime: fichier.type_(),
        octets,
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn lire_photo(_input: &web_sys::HtmlInputElement) -> Lecture {
    Lecture::Aucun
}

/// Ouvre une adresse signée (le serveur impose `Content-Disposition: attachment`).
#[cfg(target_arch = "wasm32")]
pub fn ouvrir_adresse(adresse: &str) -> Result<(), String> {
    use leptos::wasm_bindgen::JsCast;
    let echec = || "L'ouverture du justificatif a échoué.".to_string();
    let doc = leptos::prelude::document();
    let lien: web_sys::HtmlAnchorElement = doc
        .create_element("a")
        .map_err(|_| echec())?
        .dyn_into()
        .map_err(|_| echec())?;
    lien.set_href(adresse);
    lien.set_rel("external noopener noreferrer");
    let corps = doc.body().ok_or_else(echec)?;
    let _ = corps.append_child(&lien);
    lien.click();
    lien.remove();
    Ok(())
}

#[cfg(not(target_arch = "wasm32"))]
pub fn ouvrir_adresse(_adresse: &str) -> Result<(), String> {
    Err("Ouverture indisponible ici.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_photo_vide_trop_grosse_ou_au_nom_douteux_est_refusee() {
        assert!(valider_photo("ticket.jpg", 1200).is_ok());
        assert!(valider_photo("", 10).is_err());
        assert!(valider_photo("../ticket.jpg", 10).is_err());
        assert!(valider_photo("t.jpg", 0).is_err());
        assert!(valider_photo("t.jpg", PHOTO_MAX_OCTETS + 1).is_err());
    }
}
