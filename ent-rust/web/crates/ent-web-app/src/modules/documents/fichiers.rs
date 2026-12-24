//! Lecture des fichiers choisis (navigateur). Hors navigateur, ne fait rien.

/// Fichiers lus, ou message pour la personne.
pub type Lus = Vec<Result<(String, String, Vec<u8>), String>>;

#[cfg(target_arch = "wasm32")]
pub async fn lire_fichiers(input: &web_sys::HtmlInputElement) -> Lus {
    let mut sortie = Vec::new();
    let Some(liste) = input.files() else {
        return sortie;
    };
    for i in 0..liste.length() {
        let Some(f) = liste.get(i) else { continue };
        let nom = f.name();
        if let Err(e) = super::modele::controler_fichier(&nom, f.size() as usize) {
            sortie.push(Err(e));
            continue;
        }
        match wasm_bindgen_futures::JsFuture::from(f.array_buffer()).await {
            Ok(t) => sortie.push(Ok((
                nom,
                f.type_(),
                web_sys::js_sys::Uint8Array::new(&t).to_vec(),
            ))),
            Err(_) => sortie.push(Err(format!("« {nom} » n'a pas pu être lu."))),
        }
    }
    sortie
}

#[cfg(not(target_arch = "wasm32"))]
pub async fn lire_fichiers(_input: &web_sys::HtmlInputElement) -> Lus {
    Vec::new()
}
