//! Page **publique** du lien personnel de signature (`/web/signature-stage/{jeton}`) : lire la convention, recevoir un
//! code, signer ; ou déposer le document signé sur papier. Aucun compte n'est demandé.

use ent_types::stages::{LienSignatureDto, PapierLienBody, SignerLienBody};
use ent_web_ui::{Alerte, Bouton, ChampTexte, Niveau, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::{use_params_map, use_query_map};
use uuid::Uuid;

use super::fichier::lire_scan;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::telechargement::enregistrer_telechargement;
use crate::noyau::temps::date_longue;

/// Ce que la page dit quand il n'y a rien (ou plus rien) à faire.
pub fn phrase_etat(etat: &str) -> Option<&'static str> {
    match etat {
        "signe" => Some("Votre signature est enregistrée. Vous recevrez la convention complète par courriel."),
        "papier_recu" => Some("Votre document est bien arrivé : l'établissement va le contrôler."),
        "apres_les_autres" => Some("L'établissement signe en dernier : vous recevrez un courriel quand ce sera votre tour."),
        "clos" => Some("Cette signature n'est plus attendue."),
        _ => None,
    }
}

#[component]
pub fn PageSignatureLien() -> impl IntoView {
    let params = use_params_map();
    let requete = use_query_map();
    let jeton = StoredValue::new(params.read_untracked().get("jeton").unwrap_or_default());
    let etab = StoredValue::new(
        requete
            .read_untracked()
            .get("e")
            .and_then(|e| Uuid::parse_str(&e).ok()),
    );
    let page = LocalResource::new(move || async move {
        session::client_public()
            .stages_lien(&jeton.get_value(), etab.get_value())
            .await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| page.refetch()));
    view! {
        <Title text="Signer la convention de stage"/>
        <main class="stg-lien">
            <h1>"Convention de stage"</h1>
            <RetourEcriture ecriture=ecriture/>
            {move || match page.get() {
                None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! {
                    <p>"Ce lien n'est pas valable ou a expiré. Demandez à l'établissement de vous en renvoyer un."</p>
                    <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| page.refetch())/>
                }.into_any(),
                Some(Ok(p)) => view! { <Contenu p=p jeton=jeton etab=etab ecriture=ecriture/> }.into_any(),
            }}
        </main>
    }
}

#[component]
fn Contenu(
    p: LienSignatureDto,
    jeton: StoredValue<String>,
    etab: StoredValue<Option<Uuid>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let telecharger = move |_| {
        ecriture.lancer(async move {
            let octets = session::client_public()
                .stages_lien_pdf(&jeton.get_value(), etab.get_value())
                .await?;
            enregistrer_telechargement("convention-de-stage.pdf", "application/pdf", &octets)
                .map_err(ent_web_api::ApiError::Invalide)?;
            Ok("Convention téléchargée.".to_string())
        });
    };
    let a_signer = p.etat == "a_signer";
    view! {
        <p>{p.etablissement.clone()}</p>
        <p>
            {format!("Stage de {} chez {}, du {} au {}.", p.eleve, p.organisme, date_longue(p.du), date_longue(p.au))}
        </p>
        <p>{format!("Vous signez en tant que {} : {}.", p.role.to_lowercase(), p.signataire)}</p>
        <Bouton variante=Variante::Secondaire on_click=Callback::new(telecharger)>"Lire la convention (PDF)"</Bouton>
        {phrase_etat(&p.etat).map(|t| view! { <Alerte niveau=Niveau::Info titre=t/> })}
        {a_signer.then(|| view! {
            <Signer jeton=jeton etab=etab contact=p.contact.clone() ecriture=ecriture/>
            <Papier jeton=jeton etab=etab ecriture=ecriture/>
        })}
    }
}

#[component]
fn Signer(
    jeton: StoredValue<String>,
    etab: StoredValue<Option<Uuid>>,
    contact: Option<String>,
    ecriture: Ecriture,
) -> impl IntoView {
    // Le code demandé survit aux rafraîchissements de la page parente : il n'est pas effacé par un envoi.
    let defi = RwSignal::new(None::<Uuid>);
    let envoye_a = RwSignal::new(String::new());
    let code = RwSignal::new(String::new());
    let accord = RwSignal::new(false);
    let en_cours = RwSignal::new(false);
    let demander = move |_| {
        en_cours.set(true);
        ecriture.erreur.set(None);
        leptos::task::spawn_local(async move {
            match session::client_public()
                .stages_lien_code(&jeton.get_value(), etab.get_value())
                .await
            {
                Ok(c) => {
                    envoye_a.set(c.contact);
                    defi.set(Some(c.defi_id));
                }
                Err(e) => ecriture.erreur.set(Some(e.message_utilisateur())),
            }
            en_cours.set(false);
        });
    };
    let signer = move |_| {
        let Some(defi_id) = defi.get() else { return };
        if !accord.get() {
            ecriture
                .erreur
                .set(Some("Cochez la case « J'ai lu la convention ».".into()));
            return;
        }
        let corps = SignerLienBody {
            defi_id,
            code: code.get().trim().to_string(),
        };
        ecriture.lancer(async move {
            session::client_public()
                .stages_lien_signer(&jeton.get_value(), etab.get_value(), &corps)
                .await?;
            Ok("Convention signée.".to_string())
        });
    };
    view! {
        <section class="stg-groupe">
            <h2>"Signer en ligne"</h2>
            <p>{match contact {
                Some(c) => format!("Un code de confirmation sera envoyé à {c}."),
                None => "Aucun courriel n'est connu pour vous : signez sur papier.".to_string(),
            }}</p>
            <Bouton variante=Variante::Secondaire en_cours=en_cours on_click=Callback::new(demander)>"Recevoir le code"</Bouton>
            {move || defi.get().map(|_| view! {
                <p>{format!("Code envoyé à {}. Il est valable quelques minutes.", envoye_a.get())}</p>
                <ChampTexte id="stg-code" libelle="Code à six chiffres" valeur=code inputmode="numeric" autocomplete="one-time-code"/>
                <ent_web_ui::Case id="stg-accord" libelle="J'ai lu la convention et je l'accepte." coche=accord/>
                <Bouton en_cours=ecriture.en_cours on_click=Callback::new(signer)>"Signer"</Bouton>
            })}
        </section>
    }
}

#[component]
fn Papier(
    jeton: StoredValue<String>,
    etab: StoredValue<Option<Uuid>>,
    ecriture: Ecriture,
) -> impl IntoView {
    let champ: NodeRef<leptos::html::Input> = NodeRef::new();
    let deposer = move |_| {
        let Some(input) = champ.get() else { return };
        ecriture.lancer(async move {
            let fichier_base64 = lire_scan(input)
                .await
                .map_err(ent_web_api::ApiError::Invalide)?;
            session::client_public()
                .stages_lien_papier(
                    &jeton.get_value(),
                    etab.get_value(),
                    &PapierLienBody { fichier_base64 },
                )
                .await?;
            Ok("Document envoyé à l'établissement.".to_string())
        });
    };
    view! {
        <section class="stg-groupe">
            <h2>"Ou signer sur papier"</h2>
            <p>"Imprimez la convention, signez-la, puis envoyez-en le scan ou la photo."</p>
            <label for="stg-scan-lien">"Document signé (PDF, JPEG ou PNG, 15 Mo au plus)"</label>" "
            <input type="file" id="stg-scan-lien" accept="application/pdf,image/jpeg,image/png" node_ref=champ/>
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(deposer)>"Envoyer le document signé"</Bouton>
        </section>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rien_a_dire_quand_il_reste_a_signer() {
        assert!(phrase_etat("a_signer").is_none());
        assert!(phrase_etat("signe").is_some());
    }
}
