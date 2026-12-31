//! Enveloppes par pôle, discipline, séjour ou projet (socle 48, lot CG2). L'écran n'ajoute aucune règle : droits, disponible,
//! virements et autorisations de dépassement sont ceux du serveur.

use ent_types::comptabilite::{
    CreerEnveloppeBody, DeciderDepassementBody, DepassementEnveloppeBody, EnveloppeDto,
    EnveloppesDto, PosteEnveloppeBody, RattacherDemandeBody, VirementEnveloppeBody,
};
use ent_web_ui::{Bouton, ChampTexte, Selection, Squelette, Variante, ZoneTexte};
use leptos::prelude::*;
use uuid::Uuid;

use crate::modules::finances::modele::{centimes_depuis_saisie, euros};
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Une ligne par poste, « nom;montant ».
pub fn postes_depuis_saisie(texte: &str) -> Result<Vec<PosteEnveloppeBody>, String> {
    let mut postes = Vec::new();
    for ligne in texte.lines().filter(|l| !l.trim().is_empty()) {
        let (nom, montant) = ligne
            .rsplit_once(';')
            .ok_or_else(|| format!("Poste attendu sous la forme « nom;montant » : {ligne}"))?;
        postes.push(PosteEnveloppeBody {
            poste: nom.trim().to_string(),
            montant_centimes: centimes_depuis_saisie(montant)
                .map_err(|_| format!("Montant illisible : {montant}"))?,
        });
    }
    if postes.is_empty() {
        return Err("Indiquez au moins un poste.".to_string());
    }
    Ok(postes)
}

pub fn phrase_enveloppe(e: &EnveloppeDto) -> String {
    let responsable = e
        .responsable
        .as_ref()
        .map(|p| format!(", responsable {}", p.nom))
        .unwrap_or_default();
    format!(
        "{}{responsable} : {} de crédits, {} engagés, {} disponibles",
        e.libelle,
        euros(e.credits_centimes),
        euros(e.engage_centimes),
        euros(e.disponible_centimes)
    )
}

#[component]
pub fn Enveloppes() -> impl IntoView {
    let donnees = LocalResource::new(|| async { session::client().cg_enveloppes().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| donnees.refetch()));
    view! {
        <section aria-labelledby="ac-enveloppes">
            <h2 id="ac-enveloppes" class="vs-section-titre">"Enveloppes budgétaires"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match donnees.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement des enveloppes…"/> }.into_any(),
                // Comptabilité non ouverte ou droit absent : rien à montrer.
                Some(Err(ent_web_api::ApiError::Interdit(_) | ent_web_api::ApiError::Introuvable(_))) => ().into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
                Some(Ok(d)) => view! { <Liste d=d ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Liste(d: EnveloppesDto, ecriture: Ecriture) -> impl IntoView {
    let demandes: Vec<(String, String)> = d
        .mes_demandes
        .iter()
        .map(|m| {
            (
                m.demande_id.to_string(),
                format!("{} · {}", m.objet, euros(m.montant_centimes)),
            )
        })
        .collect();
    let toutes: Vec<(String, String)> = d
        .enveloppes
        .iter()
        .map(|e| (e.id.to_string(), e.libelle.clone()))
        .collect();
    let (peut_creer, peut_decider) = (d.peut_creer, d.peut_decider);
    let vide = d.enveloppes.is_empty();
    view! {
        {vide.then(|| view! { <p class="texte-attenue">"Aucune enveloppe pour l'exercice ouvert."</p> })}
        {d.enveloppes.into_iter().map(|e| view! {
            <Carte e=e demandes=demandes.clone() toutes=toutes.clone() peut_creer=peut_creer peut_decider=peut_decider ecriture=ecriture/>
        }).collect_view()}
        {d.exercice_id.filter(|_| peut_creer).map(|exercice| view! {
            <Creer exercice=exercice possibles=d.possibles.iter().map(|p| (p.user_id.to_string(), p.nom.clone())).collect() ecriture=ecriture/>
        })}
    }
}

#[component]
fn Carte(
    e: EnveloppeDto,
    demandes: Vec<(String, String)>,
    toutes: Vec<(String, String)>,
    peut_creer: bool,
    peut_decider: bool,
    ecriture: Ecriture,
) -> impl IntoView {
    let id = e.id;
    let titre = phrase_enveloppe(&e);
    let participe = e.est_responsable || peut_creer;
    let demande = RwSignal::new(String::new());
    let poste = RwSignal::new(
        e.postes
            .first()
            .map(|p| p.poste.clone())
            .unwrap_or_default(),
    );
    let cible = RwSignal::new(id.to_string());
    let cible_poste = RwSignal::new(String::new());
    let montant = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let options_postes: Vec<(String, String)> = e
        .postes
        .iter()
        .map(|p| (p.poste.clone(), p.poste.clone()))
        .collect();
    let cibles = if peut_creer {
        toutes
    } else {
        vec![(id.to_string(), e.libelle.clone())]
    };
    let saisie = move || -> Result<(i64, String), String> {
        let m = centimes_depuis_saisie(&montant.get_untracked())
            .map_err(|_| "Montant obligatoire.".to_string())?;
        let t = motif.get_untracked().trim().to_string();
        if t.is_empty() {
            return Err("Motif obligatoire.".to_string());
        }
        Ok((m, t))
    };
    view! {
        <details>
            <summary>{titre}</summary>
            <ul class="voy-liste voy-liste--simple">
                {e.postes.iter().map(|p| view! { <li class="voy-ligne">{format!("{} : {}", p.poste, euros(p.montant_centimes))}</li> }).collect_view()}
                {e.demandes.iter().map(|m| view! { <li class="voy-ligne">{format!("Demande « {} » ({}) : {}", m.objet, m.etat, euros(m.montant_centimes))}</li> }).collect_view()}
            </ul>
            {e.depassements.iter().map(|p| {
                let pid = p.id;
                let texte = format!("Dépassement demandé par {} : {} sur « {} » ({})", p.demandeur, euros(p.montant_centimes), p.poste, p.motif);
                view! {
                    <p>{texte}</p>
                    {peut_decider.then(|| view! {
                        <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().cg_decider_depassement(pid, &DeciderDepassementBody { accorde: true }).await?;
                                Ok("Dépassement autorisé.".to_string())
                            })
                        })>"Autoriser"</Bouton>
                        <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().cg_decider_depassement(pid, &DeciderDepassementBody { accorde: false }).await?;
                                Ok("Dépassement refusé.".to_string())
                            })
                        })>"Refuser"</Bouton>
                    })}
                }
            }).collect_view()}
            {(!demandes.is_empty()).then(|| {
                let options: Vec<(String, String)> = std::iter::once((String::new(), "Choisir ma demande".to_string())).chain(demandes).collect();
                view! {
                    <Selection id=format!("env-dem-{id}") libelle="Imputer ma demande d'achat" valeur=demande options=options/>
                    <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                        let Ok(demande_id) = Uuid::parse_str(&demande.get_untracked()) else { return };
                        ecriture.lancer(async move {
                            session::client().cg_rattacher_demande_enveloppe(id, &RattacherDemandeBody { demande_id }).await?;
                            Ok("Demande imputée sur l'enveloppe.".to_string())
                        })
                    })>"Imputer"</Bouton>
                }
            })}
            <Selection id=format!("env-poste-{id}") libelle="Poste" valeur=poste options=options_postes/>
            <ChampTexte id=format!("env-montant-{id}") libelle="Montant en euros" valeur=montant/>
            <ChampTexte id=format!("env-motif-{id}") libelle="Motif" valeur=motif/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match saisie() {
                    Err(m) => erreur.set(Some(m)),
                    Ok((montant_centimes, motif)) => {
                        erreur.set(None);
                        let b = DepassementEnveloppeBody { poste: poste.get_untracked(), montant_centimes, motif };
                        ecriture.lancer(async move {
                            session::client().cg_demander_depassement(id, &b).await?;
                            Ok("Demande envoyée à la direction.".to_string())
                        })
                    }
                }
            })>"Demander un dépassement"</Bouton>
            {participe.then(|| view! {
                <Selection id=format!("env-cible-{id}") libelle="Virer vers l'enveloppe" valeur=cible options=cibles/>
                <ChampTexte id=format!("env-cible-poste-{id}") libelle="Poste d'arrivée" valeur=cible_poste/>
                <Bouton variante=Variante::Discret en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    match saisie() {
                        Err(m) => erreur.set(Some(m)),
                        Ok((montant_centimes, motif)) => {
                            let Ok(cible_enveloppe_id) = Uuid::parse_str(&cible.get_untracked()) else { return };
                            erreur.set(None);
                            let b = VirementEnveloppeBody {
                                source_enveloppe_id: id,
                                source_poste: poste.get_untracked(),
                                cible_enveloppe_id,
                                cible_poste: cible_poste.get_untracked(),
                                montant_centimes,
                                motif,
                            };
                            ecriture.lancer(async move {
                                session::client().cg_virer_enveloppe(&b).await?;
                                Ok("Virement enregistré.".to_string())
                            })
                        }
                    }
                })>"Virer"</Bouton>
            })}
        </details>
    }
}

#[component]
fn Creer(exercice: Uuid, possibles: Vec<(String, String)>, ecriture: Ecriture) -> impl IntoView {
    let nature = RwSignal::new("discipline".to_string());
    let libelle = RwSignal::new(String::new());
    let responsable = RwSignal::new(String::new());
    let membre = RwSignal::new(String::new());
    let membres = RwSignal::new(Vec::<Uuid>::new());
    let postes = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let options: Vec<(String, String)> = std::iter::once((String::new(), "Personne".to_string()))
        .chain(possibles)
        .collect();
    let noms = options.clone();
    view! {
        <details>
            <summary>"Créer une enveloppe"</summary>
            <Selection id="env-nature" libelle="Nature" valeur=nature options=vec![
                ("discipline".to_string(), "Discipline".to_string()),
                ("pole".to_string(), "Pôle".to_string()),
                ("sejour".to_string(), "Séjour".to_string()),
                ("projet".to_string(), "Projet".to_string()),
            ]/>
            <ChampTexte id="env-libelle" libelle="Nom de l'enveloppe" valeur=libelle/>
            <Selection id="env-responsable" libelle="Responsable" valeur=responsable options=options.clone()/>
            <Selection id="env-membre" libelle="Ajouter un membre" valeur=membre options=options/>
            <Bouton variante=Variante::Discret on_click=Callback::new(move |_| {
                if let Ok(u) = Uuid::parse_str(&membre.get_untracked()) {
                    membres.update(|m| if !m.contains(&u) { m.push(u) });
                }
            })>"Ajouter ce membre"</Bouton>
            <p class="texte-attenue">{move || {
                let choisis: Vec<String> = membres.get().iter()
                    .filter_map(|u| noms.iter().find(|(v, _)| *v == u.to_string()).map(|(_, n)| n.clone()))
                    .collect();
                if choisis.is_empty() { "Aucun membre.".to_string() } else { format!("Membres : {}", choisis.join(", ")) }
            }}</p>
            <ZoneTexte id="env-postes" libelle="Postes, un par ligne : nom;montant" valeur=postes/>
            {move || erreur.get().map(|m| view! { <p class="champ-erreur" role="alert">{m}</p> })}
            <Bouton en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                match postes_depuis_saisie(&postes.get_untracked()) {
                    Err(m) => erreur.set(Some(m)),
                    Ok(postes) => {
                        erreur.set(None);
                        let b = CreerEnveloppeBody {
                            exercice_id: exercice,
                            nature: nature.get_untracked(),
                            libelle: libelle.get_untracked(),
                            responsable_user_id: Uuid::parse_str(&responsable.get_untracked()).ok(),
                            membres: membres.get_untracked(),
                            postes,
                        };
                        ecriture.lancer(async move {
                            session::client().cg_creer_enveloppe(&b).await?;
                            Ok("Enveloppe créée.".to_string())
                        })
                    }
                }
            })>"Créer l'enveloppe"</Bouton>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn postes_un_par_ligne() {
        let p = postes_depuis_saisie("Manuels;1 200,50\n\nSorties;300").unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].montant_centimes, 120_050);
        assert!(postes_depuis_saisie("Manuels").is_err());
        assert!(postes_depuis_saisie("").is_err());
    }
}
