//! Pont étroit vers l'îlot JavaScript (`/web/visio-lib/ilot.js`, `window.entVisio`). Hors navigateur : sans effet.

#[cfg(target_arch = "wasm32")]
mod navigateur {
    use wasm_bindgen::prelude::*;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(catch, js_namespace = ["window", "entVisio"], js_name = essayer)]
        pub async fn essayer(camera: bool, micro: bool) -> Result<JsValue, JsValue>;
        #[wasm_bindgen(catch, js_namespace = ["window", "entVisio"], js_name = arreterEssai)]
        pub fn arreter_essai() -> Result<(), JsValue>;
        #[wasm_bindgen(catch, js_namespace = ["window", "entVisio"], js_name = connecter)]
        pub async fn connecter(
            url: String,
            jeton: String,
            micro: bool,
            camera: bool,
        ) -> Result<JsValue, JsValue>;
        #[wasm_bindgen(catch, js_namespace = ["window", "entVisio"], js_name = micro)]
        pub fn micro(actif: bool) -> Result<(), JsValue>;
        #[wasm_bindgen(catch, js_namespace = ["window", "entVisio"], js_name = camera)]
        pub fn camera(actif: bool) -> Result<(), JsValue>;
        #[wasm_bindgen(catch, js_namespace = ["window", "entVisio"], js_name = partage)]
        pub fn partage(actif: bool) -> Result<(), JsValue>;
        #[wasm_bindgen(catch, js_namespace = ["window", "entVisio"], js_name = ecouter)]
        pub fn ecouter() -> Result<(), JsValue>;
        #[wasm_bindgen(catch, js_namespace = ["window", "entVisio"], js_name = lire)]
        pub fn lire() -> Result<String, JsValue>;
        #[wasm_bindgen(catch, js_namespace = ["window", "entVisio"], js_name = quitter)]
        pub fn quitter() -> Result<(), JsValue>;
    }
}

/// Essai du matériel : rend le code d'erreur (vide si tout va).
pub async fn essayer(camera: bool, micro: bool) -> String {
    #[cfg(target_arch = "wasm32")]
    {
        match navigateur::essayer(camera, micro).await {
            Ok(v) => v.as_string().unwrap_or_default(),
            Err(_) => "indisponible".to_string(),
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (camera, micro);
        String::new()
    }
}

/// Le jeton est consommé ici : il n'est gardé nulle part côté Leptos.
pub async fn connecter(url: String, jeton: String, micro: bool, camera: bool) {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = navigateur::connecter(url, jeton, micro, camera).await;
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (url, jeton, micro, camera);
    }
}

pub fn lire() -> String {
    #[cfg(target_arch = "wasm32")]
    {
        navigateur::lire().unwrap_or_default()
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        String::new()
    }
}

pub fn micro(actif: bool) {
    #[cfg(target_arch = "wasm32")]
    let _ = navigateur::micro(actif);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = actif;
}

pub fn camera(actif: bool) {
    #[cfg(target_arch = "wasm32")]
    let _ = navigateur::camera(actif);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = actif;
}

/// Montrer son écran : le navigateur demande quoi montrer, le serveur média vérifie le droit.
pub fn partage(actif: bool) {
    #[cfg(target_arch = "wasm32")]
    let _ = navigateur::partage(actif);
    #[cfg(not(target_arch = "wasm32"))]
    let _ = actif;
}

pub fn ecouter() {
    #[cfg(target_arch = "wasm32")]
    let _ = navigateur::ecouter();
}

pub fn arreter_essai() {
    #[cfg(target_arch = "wasm32")]
    let _ = navigateur::arreter_essai();
}

/// Coupe tout : essai, micro, caméra, liaison.
pub fn quitter() {
    arreter_essai();
    #[cfg(target_arch = "wasm32")]
    let _ = navigateur::quitter();
}
