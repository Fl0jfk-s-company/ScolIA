//! Lignes en attente (socle 24, F4, FAC-153) : ce que portent les brouillons, avec l'origine de chaque ligne.
//! `/web/comptabilite/lignes-en-attente`.

use ent_web_api::types_finances::LigneEnAttenteDto;
use ent_web_ui::{AccesRefuse, ChampTexte, EnTetePage, EtatVide, Squelette};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::modules::finances::modele::euros;
use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

pub const ADRESSE_ATTENTE: &str = "/web/comptabilite/lignes-en-attente";

/// Lignes dont le compte, l'élève, le libellé ou l'origine contient le texte cherché, et leur total.
pub(crate) fn filtrer(
    lignes: &[LigneEnAttenteDto],
    cherche: &str,
) -> (Vec<LigneEnAttenteDto>, i64) {
    let c = cherche.trim().to_lowercase();
    let gardees: Vec<LigneEnAttenteDto> = lignes
        .iter()
        .filter(|l| {
            c.is_empty()
                || [
                    l.compte.as_str(),
                    l.eleve.as_deref().unwrap_or(""),
                    l.libelle.as_str(),
                    l.explication.as_str(),
                ]
                .iter()
                .any(|t| t.to_lowercase().contains(&c))
        })
        .cloned()
        .collect();
    let total = gardees.iter().map(|l| l.total_centimes).sum();
    (gardees, total)
}

#[component]
pub fn PageLignesEnAttente() -> impl IntoView {
    let moteur = use_droits_moteur();
    let ctx = session::use_session();
    view! {
        <Title text="Lignes en attente"/>
        <EnTetePage
            surtitre="Comptabilité".to_string()
            titre="Lignes en attente".to_string()
            sous_titre="Les lignes des brouillons, pas encore émises, avec l'origine de chacune.".to_string()
        />
        {move || match ctx.moi.get() {
            None => view! { <Squelette lignes=3 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| ctx.moi.refetch())/> }.into_any(),
            Some(Ok(_)) if !moteur.get().peut_lire_facturation() => view! { <AccesRefuse message="Cette page est réservée à la lecture de la facturation."/> }.into_any(),
            Some(Ok(_)) => view! { <Liste/> }.into_any(),
        }}
        <p><a href="/web/comptabilite">"← Comptabilité"</a></p>
    }
}

#[component]
fn Liste() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().lignes_en_attente().await });
    let cherche = RwSignal::new(String::new());
    view! {
        <ChampTexte id="attente-cherche" libelle="Chercher (compte, élève, libellé, origine)" valeur=cherche/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) => {
                let (gardees, total) = filtrer(&l, &cherche.get());
                if gardees.is_empty() {
                    view! { <EtatVide titre="Aucune ligne" message="Aucune ligne en attente."/> }.into_any()
                } else {
                    view! {
                        <p role="status">{format!("{} ligne(s), total {}", gardees.len(), euros(total))}</p>
                        <ul class="pile">
                            {gardees.into_iter().map(|l| view! {
                                <li class="carte">
                                    <p><strong>{l.compte}</strong>{l.eleve.map(|e| format!(" · {e}"))}{format!(" · {}", euros(l.total_centimes))}</p>
                                    <p>{l.libelle}</p>
                                    <p class="texte-attenue">{l.explication}</p>
                                </li>
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }
            }
        }}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filtre_et_total() {
        let ligne = |compte: &str, total| LigneEnAttenteDto {
            facture_id: Default::default(),
            compte: compte.into(),
            eleve: None,
            libelle: "Cantine".into(),
            total_centimes: total,
            explication: "Repas pris".into(),
        };
        let l = [ligne("Durand", 500), ligne("Martin", 300)];
        assert_eq!(filtrer(&l, "").1, 800);
        assert_eq!(filtrer(&l, " mart ").1, 300);
        assert_eq!(filtrer(&l, "repas").0.len(), 2);
    }
}
