//! Engagements de scolarisation (socle 24, F4) : `/web/comptabilite/engagements`. Qui a signé le contrat et avec quelle
//! clause de solidarité ; la liste montre les contrats jamais lus. La répartition des factures ne change pas ici.

use ent_web_api::types_finances::{EngagementDto, EnregistrerEngagementBody};
use ent_web_ui::{
    AccesRefuse, Alerte, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Squelette, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_ENGAGEMENTS: &str = "/web/comptabilite/engagements";

fn annee_lisible(a: &str) -> bool {
    a.len() == 9
        && a.as_bytes()[4] == b'-'
        && a[..4]
            .parse::<u16>()
            .ok()
            .and_then(|x| a[5..].parse::<u16>().ok().map(|y| y == x + 1))
            == Some(true)
}

#[component]
pub fn PageEngagements() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Contrats signés"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Signataires des contrats".to_string()
            sous_titre="Qui s'est engagé, avec quelle clause. Sans contrat lu, aucun recours contre un co-signataire n'est proposé.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !moteur.get().peut_gerer_engagements() => view! { <AccesRefuse message="Cette page est réservée à la gestion des engagements."/> }.into_any(),
            Some(Ok(_)) => view! { <Liste/> }.into_any(),
        }}
        <p><a href="/web/comptabilite">"← Comptabilité"</a></p>
    }
}

#[component]
fn Liste() -> impl IntoView {
    let saisie = RwSignal::new(String::new());
    let annee = RwSignal::new(None::<String>);
    let erreur = RwSignal::new(None::<String>);
    let file = LocalResource::new(move || {
        let a = annee.get();
        async move {
            match a {
                None => Ok(None),
                Some(a) => session::client().engagements_a_verifier(&a).await.map(Some),
            }
        }
    });
    view! {
        <form class="pile" on:submit=move |ev| {
            ev.prevent_default();
            let a = saisie.get_untracked().trim().to_string();
            if annee_lisible(&a) { erreur.set(None); annee.set(Some(a)); }
            else { erreur.set(Some("Année scolaire au format AAAA-AAAA.".into())); }
        }>
            <ChampTexte id="eng-annee" libelle="Année scolaire" valeur=saisie placeholder="2026-2027" requis=true/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Bouton variante=Variante::Primaire soumettre=true>"Voir les contrats à vérifier"</Bouton>
        </form>
        {move || match file.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| file.refetch())/> }.into_any(),
            Some(Ok(None)) => ().into_any(),
            Some(Ok(Some(l))) if l.is_empty() => view! { <EtatVide titre="Rien à vérifier" message="Tous les contrats des élèves inscrits sont renseignés."/> }.into_any(),
            Some(Ok(Some(l))) => view! {
                <p>{format!("{} élève(s) à vérifier (200 affichés au plus).", l.len())}</p>
                <ul class="pile">{l.into_iter().map(|e| view! { <li class="carte"><Fiche engagement=e apres=Callback::new(move |_| file.refetch())/></li> }).collect_view()}</ul>
            }.into_any(),
        }}
    }
}

#[component]
fn Fiche(engagement: EngagementDto, apres: Callback<()>) -> impl IntoView {
    let choisis = RwSignal::new(
        engagement
            .signataires
            .iter()
            .map(|s| s.personne_id)
            .collect::<Vec<Uuid>>(),
    );
    let clause = RwSignal::new(if engagement.clause == "a_verifier" {
        "solidaire".to_string()
    } else {
        engagement.clause.clone()
    });
    let champ = NodeRef::<leptos::html::Input>::new();
    let ecriture = Ecriture::nouveau(apres);
    let eleve = engagement.eleve_id;
    let annee = engagement.annee_scolaire.clone();
    let id = eleve.simple().to_string();
    let a_un_document = engagement.a_un_document;
    let envoyer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let fichier = champ
            .get_untracked()
            .and_then(|c| c.files())
            .and_then(|l| l.get(0));
        let annee = annee.clone();
        let mut b = EnregistrerEngagementBody {
            annee_scolaire: annee,
            clause: clause.get_untracked(),
            signataires: choisis.get_untracked(),
            nom_fichier: None,
            contenu_base64: None,
        };
        ecriture.lancer(async move {
            if let Some(f) = fichier {
                let octets = lire(&f).await.map_err(ent_web_api::ApiError::Decodage)?;
                use base64::Engine;
                b.nom_fichier = Some(f.name());
                b.contenu_base64 = Some(base64::engine::general_purpose::STANDARD.encode(octets));
            }
            session::client().enregistrer_engagement(eleve, &b).await?;
            Ok("Contrat enregistré.".to_string())
        });
    };
    let id_clause = format!("eng-clause-{id}");
    let id_fichier = format!("eng-fichier-{id}");
    view! {
        <form on:submit=envoyer novalidate=true>
            <h2>{engagement.eleve.clone()}</h2>
            <fieldset>
                <legend>"Signataires"</legend>
                {engagement.candidats.into_iter().map(|c| {
                    let p = c.personne_id;
                    view! {
                        <label class="ui-case">
                            <input type="checkbox" prop:checked=move || choisis.with(|v| v.contains(&p))
                                on:change=move |_| choisis.update(|v| if let Some(i) = v.iter().position(|x| *x == p) { v.remove(i); } else { v.push(p); })/>
                            {c.nom}
                        </label>
                    }
                }).collect_view()}
            </fieldset>
            <label class="ui-champ__libelle" for=id_clause.clone()>"Clause du contrat"</label>
            <select id=id_clause class="ui-champ__controle" on:change=move |e| clause.set(event_target_value(&e))
                prop:value=move || clause.get()>
                <option value="solidaire">"Solidaire (au moins deux signataires)"</option>
                <option value="non_solidaire">"Non solidaire"</option>
                <option value="a_verifier">"À vérifier"</option>
            </select>
            <label class="ui-champ__libelle" for=id_fichier.clone()>
                {if a_un_document { "Remplacer le contrat signé (facultatif)" } else { "Contrat signé (PDF ou image)" }}
            </label>
            <input id=id_fichier class="ui-champ__controle" type="file" accept=".pdf,image/*" node_ref=champ/>
            <RetourEcriture ecriture=ecriture/>
            <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Enregistrer"</Bouton>
        </form>
    }
}

#[cfg(target_arch = "wasm32")]
async fn lire(f: &web_sys::File) -> Result<Vec<u8>, String> {
    if f.size() > 8.0 * 1024.0 * 1024.0 {
        return Err("Ce fichier dépasse 8 Mo.".into());
    }
    let tampon = wasm_bindgen_futures::JsFuture::from(f.array_buffer())
        .await
        .map_err(|_| "Ce fichier n'a pas pu être lu.".to_string())?;
    Ok(web_sys::js_sys::Uint8Array::new(&tampon).to_vec())
}

#[cfg(not(target_arch = "wasm32"))]
async fn lire(_f: &web_sys::File) -> Result<Vec<u8>, String> {
    Ok(Vec::new())
}

#[cfg(test)]
mod tests {
    use super::annee_lisible;

    #[test]
    fn annee_scolaire() {
        assert!(annee_lisible("2026-2027"));
        for faux in ["2026", "2026-2028", "abcd-efgh", "2026/2027"] {
            assert!(!annee_lisible(faux), "{faux}");
        }
    }
}
