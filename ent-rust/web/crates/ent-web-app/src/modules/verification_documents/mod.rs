//! `/web/verifier` et `/web/verifier/:code` (socle 7, lot D3) : la page **publique** qu'ouvre le QR code d'un document.
//! Sans compte : un code, ou le PDF reçu. Le serveur décide de ce qui se montre selon la nature du document.

use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;
use serde_json::Value;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::session;

/// La phrase principale d'un résultat et son niveau.
pub fn phrase_resultat(r: &Value) -> (&'static str, Niveau) {
    let etat = r["etat"]["code"].as_str().unwrap_or_default();
    match r["resultat"].as_str().unwrap_or_default() {
        "inconnu" => ("Aucun document ne correspond à ce code.", Niveau::Erreur),
        "different" => (
            "Ce fichier ne correspond à aucun document émis : il a peut-être été modifié.",
            Niveau::Erreur,
        ),
        _ if etat == "annule" => (
            "Ce document a été annulé par l'établissement.",
            Niveau::Avertissement,
        ),
        _ if etat == "remplace" => (
            "Ce document a été remplacé par une version plus récente.",
            Niveau::Avertissement,
        ),
        _ => (
            "Ce document a bien été émis par l'établissement.",
            Niveau::Succes,
        ),
    }
}

/// Les lignes de détail lisibles (libellé, valeur), dans l'ordre d'affichage.
pub fn details(r: &Value) -> Vec<(&'static str, String)> {
    [
        ("Établissement", "emetteur"),
        ("Nature", "nature"),
        ("Titulaire", "titulaire"),
        ("Émis le", "emis_le"),
        ("Signatures", "nb_signatures"),
        ("Signé le", "complet_le"),
        ("Empreinte", "empreinte_sha256"),
    ]
    .into_iter()
    .filter_map(|(libelle, cle)| {
        let v = &r[cle];
        let texte = v
            .as_str()
            .map(str::to_string)
            .or_else(|| v.as_i64().map(|n| n.to_string()))?;
        (!texte.is_empty()).then_some((libelle, texte))
    })
    .collect()
}

/// Le PDF choisi, 10 Mio au plus (la même limite que le serveur).
#[cfg(target_arch = "wasm32")]
async fn lire_pdf(input: web_sys::HtmlInputElement) -> Result<Vec<u8>, String> {
    let fichier = input
        .files()
        .and_then(|l| l.get(0))
        .ok_or("Choisissez le PDF reçu.")?;
    if fichier.size() > 10.0 * 1024.0 * 1024.0 {
        return Err("Ce fichier est trop volumineux (10 Mio au plus).".into());
    }
    let tampon = wasm_bindgen_futures::JsFuture::from(fichier.array_buffer())
        .await
        .map_err(|_| "Ce fichier n'a pas pu être lu.")?;
    Ok(web_sys::js_sys::Uint8Array::new(&tampon).to_vec())
}

#[cfg(not(target_arch = "wasm32"))]
async fn lire_pdf(_input: web_sys::HtmlInputElement) -> Result<Vec<u8>, String> {
    Err("Le choix d'un fichier se fait dans le navigateur.".into())
}

#[component]
pub fn PageVerifierDocument() -> impl IntoView {
    let params = use_params_map();
    let code = RwSignal::new(params.read_untracked().get("code").unwrap_or_default());
    let resultat = RwSignal::new(None::<Value>);
    let ecriture = Ecriture::nouveau(Callback::new(|_| {}));
    let verifier = move || {
        let c = code.get_untracked().trim().to_string();
        if c.is_empty() {
            ecriture.manque("Saisissez le code du document.");
            return;
        }
        ecriture.lancer(async move {
            resultat.set(Some(session::client_public().verifier_par_code(&c).await?));
            Ok("Vérification faite.".to_string())
        });
    };
    // Arrivée par le QR code : la vérification part toute seule.
    Effect::new(move |deja: Option<()>| {
        if deja.is_none() {
            verifier();
        }
    });
    let fichier = NodeRef::<leptos::html::Input>::new();
    view! {
        <Title text="Vérifier un document"/>
        <main class="stg-lien">
            <h1>"Vérifier un document"</h1>
            <p>"Saisissez le code imprimé sur le document, ou déposez le PDF reçu. Rien n'est conservé."</p>
            <RetourEcriture ecriture=ecriture/>
            <form class="ra-formulaire" novalidate on:submit=move |ev: leptos::ev::SubmitEvent| {
                ev.prevent_default();
                verifier();
            }>
                <ChampTexte id="vd-code" libelle="Code de vérification" valeur=code/>
                <Bouton soumettre=true en_cours=ecriture.en_cours>"Vérifier le code"</Bouton>
            </form>
            <p>
                <label for="vd-pdf">"Ou le fichier PDF"</label>
                <input id="vd-pdf" type="file" accept="application/pdf" node_ref=fichier on:change=move |_| {
                    let Some(input) = fichier.get_untracked() else { return };
                    ecriture.lancer(async move {
                        let octets = lire_pdf(input).await.map_err(ent_web_api::ApiError::Invalide)?;
                        resultat.set(Some(session::client_public().verifier_par_depot(octets).await?));
                        Ok("Vérification faite.".to_string())
                    });
                }/>
            </p>
            {move || resultat.get().map(|r| {
                let (phrase, niveau) = phrase_resultat(&r);
                view! {
                    <Alerte niveau=niveau titre=phrase.to_string()/>
                    <dl>
                        {details(&r).into_iter().map(|(l, v)| view! { <dt>{l}</dt><dd>{v}</dd> }).collect_view()}
                    </dl>
                }
            })}
        </main>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn les_resultats_sont_dits_clairement() {
        assert!(matches!(
            phrase_resultat(&json!({"resultat": "inconnu"})).1,
            Niveau::Erreur
        ));
        assert!(matches!(
            phrase_resultat(&json!({"resultat": "authentique", "etat": {"code": "annule"}})).1,
            Niveau::Avertissement
        ));
        assert!(matches!(
            phrase_resultat(&json!({"resultat": "identique", "etat": {"code": "valide"}})).1,
            Niveau::Succes
        ));
    }

    #[test]
    fn seuls_les_champs_presents_sont_montres() {
        let d = details(&json!({"emetteur": "Collège", "nb_signatures": 2, "titulaire": null}));
        assert_eq!(
            d,
            vec![
                ("Établissement", "Collège".to_string()),
                ("Signatures", "2".to_string())
            ]
        );
    }
}
