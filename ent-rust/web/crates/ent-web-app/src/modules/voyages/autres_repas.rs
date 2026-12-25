//! Repas au self, boissons et goûters d'une sortie : lignes ajoutées à la commande à la cuisine. Les
//! paniers calculés et les convives extérieurs sont conservés ; rien ne part sans confirmation (bouton
//! d'envoi de la section).

use ent_types::voyages::SortieDetailDto;
use ent_web_api::{LigneRepasDto, RepasDto};
use ent_web_ui::{Bouton, ChampTexte, Selection, Variante};
use leptos::prelude::*;
use serde_json::json;

use super::modele_cuisine::VARIANTES;
use super::modele_equipe::{
    jours, libelle_categorie_repas, lire_quantite, poser_ligne, CATEGORIES_REPAS,
};
use crate::noyau::ecriture::Ecriture;
use crate::noyau::session;
use crate::noyau::temps::a_paris;

#[component]
pub fn AutresRepas(d: SortieDetailDto, r: RepasDto, ecriture: Ecriture) -> impl IntoView {
    let id = d.sortie.id;
    let liste_jours = jours(a_paris(d.sortie.debut).date(), a_paris(d.sortie.fin).date());
    let jour = RwSignal::new(
        liste_jours
            .first()
            .map(|j| j.to_string())
            .unwrap_or_default(),
    );
    let categorie = RwSignal::new("self_eleve".to_string());
    let variante = RwSignal::new("standard".to_string());
    let quantite = RwSignal::new(String::new());
    let options_jour: Vec<(String, String)> = liste_jours
        .iter()
        .map(|j| (j.to_string(), j.format("%d/%m/%Y").to_string()))
        .collect();
    let options = |l: &[(&str, &str)]| -> Vec<(String, String)> {
        l.iter()
            .map(|(c, l)| ((*c).to_string(), (*l).to_string()))
            .collect()
    };
    let lignes = StoredValue::new(r.lignes.clone());
    let externes = StoredValue::new(r.externes.clone());
    let (rev, heure, lieu) = r
        .commande
        .as_ref()
        .map(|c| {
            (
                Some(c.rev),
                c.livraison_heure.clone(),
                c.livraison_lieu.clone(),
            )
        })
        .unwrap_or_default();
    let livraison = StoredValue::new((heure, lieu));
    let ecrire = Callback::new(move |nouvelles: Vec<LigneRepasDto>| {
        let (heure, lieu) = livraison.get_value();
        let corps = json!({
            "rev": rev,
            "livraison_heure": heure,
            "livraison_lieu": lieu,
            "lignes": nouvelles,
            "externes": externes.get_value(),
        });
        ecriture.lancer(async move {
            session::client()
                .voyage_repas_ecrire(id, corps)
                .await
                .map(|_| {
                    "Commande enregistrée : relisez le message avant de l'envoyer.".to_string()
                })
        });
    });
    let presentes: Vec<LigneRepasDto> = r
        .lignes
        .iter()
        .filter(|l| l.categorie != "panier")
        .cloned()
        .collect();
    view! {
        <details class="voy-registre">
            <summary>"Self, boissons et goûters"</summary>
            {(!presentes.is_empty()).then(|| view! {
                <ul class="voy-liste voy-liste--simple">
                    {presentes.into_iter().map(|l| {
                        let texte = format!("{} · {} : {}{}", l.jour, libelle_categorie_repas(&l.categorie), l.quantite,
                            if l.variante == "standard" { String::new() } else { format!(" ({})", l.variante.replace('_', " ")) });
                        let retiree = StoredValue::new(LigneRepasDto { quantite: 0, ..l });
                        view! {
                            <li class="voy-ligne">
                                <span>{texte.clone()}</span>
                                <Bouton variante=Variante::Discret libelle_accessible=format!("Retirer {texte}") en_cours=ecriture.en_cours
                                    on_click=Callback::new(move |_| ecrire.run(poser_ligne(&lignes.get_value(), retiree.get_value())))>"Retirer"</Bouton>
                            </li>
                        }
                    }).collect_view()}
                </ul>
            })}
            <Selection id="voy-self-jour" libelle="Jour" valeur=jour options=options_jour/>
            <Selection id="voy-self-categorie" libelle="Quoi" valeur=categorie options=options(&CATEGORIES_REPAS)/>
            <Selection id="voy-self-variante" libelle="Régime" valeur=variante options=options(&VARIANTES.iter().filter(|(c, _)| *c != super::modele_cuisine::SANS).map(|(c, l)| (*c, *l)).collect::<Vec<_>>())/>
            <ChampTexte id="voy-self-quantite" libelle="Quantité" valeur=quantite genre="number" aide="Saisir la même ligne la remplace."/>
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| match lire_quantite(&quantite.get_untracked()) {
                Err(m) => ecriture.erreur.set(Some(m)),
                Ok(q) => ecrire.run(poser_ligne(&lignes.get_value(), LigneRepasDto {
                    jour: jour.get_untracked(),
                    categorie: categorie.get_untracked(),
                    variante: variante.get_untracked(),
                    quantite: q,
                })),
            })>"Ajouter à la commande"</Bouton>
        </details>
    }
}
