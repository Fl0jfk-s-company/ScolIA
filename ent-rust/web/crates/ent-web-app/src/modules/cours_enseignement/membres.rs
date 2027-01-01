//! STR-102 : élèves ajoutés à un cours ou retirés de son public (inclusion, exclusion), datés. Motifs en liste fermée.

use ent_web_api::MembreCoursSaisie;
use ent_web_ui::{Bouton, ChampTexte, Dialogue, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use crate::composants_metier::recherche_eleve::RechercheEleve;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::aujourdhui;

const MOTIFS: [(&str, &str); 10] = [
    ("ulis", "ULIS"),
    ("upe2a", "UPE2A"),
    ("decloisonnement", "Décloisonnement"),
    ("avance", "Élève avancé"),
    ("parcours_amenage", "Parcours aménagé"),
    ("scolarite_partagee", "Scolarité partagée"),
    ("echange", "Échange"),
    ("accueil_temporaire", "Accueil temporaire"),
    ("dispense_cours", "Dispense de cours"),
    ("autre", "Autre"),
];

fn libelle_motif(code: &str) -> &str {
    MOTIFS
        .iter()
        .find(|(c, _)| *c == code)
        .map_or(code, |(_, l)| *l)
}

#[component]
pub(super) fn DialogueElevesAPart(
    ouvert: RwSignal<bool>,
    cours: Signal<Option<(Uuid, String)>>,
) -> impl IntoView {
    let liste = LocalResource::new(move || {
        let (o, c) = (ouvert.get(), cours.get());
        async move {
            match (o, c) {
                (true, Some((id, _))) => Some(session::client().membres_cours(id).await),
                _ => None,
            }
        }
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let nature = RwSignal::new("inclusion".to_string());
    let motif = RwSignal::new("autre".to_string());
    let du = RwSignal::new(String::new());
    let au = RwSignal::new(String::new());
    let date = |t: &str| chrono::NaiveDate::parse_from_str(t.trim(), "%Y-%m-%d").ok();
    let ajouter = Callback::new(move |(eleve, nom): (Uuid, String)| {
        let Some((id, _)) = cours.get_untracked() else {
            return;
        };
        let s = MembreCoursSaisie {
            eleve_id: eleve,
            nature: nature.get_untracked(),
            motif_code: motif.get_untracked(),
            du: date(&du.get_untracked()).unwrap_or_else(aujourdhui),
            au: date(&au.get_untracked()),
        };
        ecriture.lancer_unique("Vérifiez la liste avant de recommencer.", async move {
            session::client().membre_cours_ajouter(id, &s).await?;
            Ok(format!("{nom} : enregistré."))
        });
    });
    let motifs: Vec<(String, String)> = MOTIFS
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    view! {
        <Dialogue ouvert=ouvert titre="Élèves à part" id="dlg-cours-membres">
            <p>{move || cours.get().map(|(_, l)| l).unwrap_or_default()}</p>
            {move || match liste.get().flatten() {
                None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.iter().all(|m| m.annulee) => view! { <EtatVide titre="Aucun élève à part" message="Le public du cours est celui de sa classe ou de son groupe."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="ui-liste">
                        {l.into_iter().filter(|m| !m.annulee).map(|m| {
                            let id = m.id;
                            let sens = if m.nature == "exclusion" { "retiré du cours" } else { "ajouté au cours" };
                            let fin = m.au.map(|j| format!(" au {}", j.format("%d/%m/%Y"))).unwrap_or_default();
                            let libelle = format!("Annuler la ligne de {}", m.eleve_nom);
                            view! {
                                <li class="ui-liste__element">
                                    <span class="ui-liste__titre">{format!("{} : {sens}", m.eleve_nom)}</span>
                                    <span class="texte-attenue">{format!("{}, du {}{fin}", libelle_motif(&m.motif_code), m.du.format("%d/%m/%Y"))}</span>
                                    <Bouton variante=Variante::Discret libelle_accessible=libelle
                                        desactive=Signal::derive(move || ecriture.en_cours.get())
                                        on_click=Callback::new(move |_| ecriture.lancer(async move {
                                            session::client().membre_cours_annuler(id).await?;
                                            Ok("Ligne annulée.".to_string())
                                        }))>"Annuler"</Bouton>
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <RetourEcriture ecriture=ecriture/>
            <h3>"Ajouter ou retirer un élève"</h3>
            <Selection id="cm-nature" libelle="Action" valeur=nature
                options=vec![("inclusion".to_string(), "Ajouter au cours".to_string()), ("exclusion".to_string(), "Retirer du cours".to_string())]/>
            <Selection id="cm-motif" libelle="Motif" valeur=motif
                options=motifs/>
            <ChampTexte id="cm-du" libelle="À partir du (vide : aujourd'hui)" valeur=du genre="date"/>
            <ChampTexte id="cm-au" libelle="Jusqu'au (facultatif)" valeur=au genre="date"/>
            <RechercheEleve id="cm-eleve" libelle="Nom de l'élève" action="Valider" on_choisir=ajouter/>
            <div class="ra-actions">
                <Bouton variante=Variante::Discret on_click=Callback::new(move |_| ouvert.set(false))>"Retour"</Bouton>
            </div>
        </Dialogue>
    }
}
