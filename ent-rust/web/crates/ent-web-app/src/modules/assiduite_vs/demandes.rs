//! Demandes d'autorisation d'absence à l'avance (socle 12, AS3) : la famille (ou l'élève majeur) demande, la vie
//! scolaire ou la direction décide. Routes `/assiduite/demandes*`. Le serveur décide des droits ; une autorisation
//! accordée pré-remplit l'appel.

use chrono::{NaiveDate, NaiveTime};
use ent_web_api::{DemandeAbsence, REFUS_DEMANDE};
use ent_web_ui::{
    Alerte, Badge, Bouton, ChampTexte, EnTetePage, EtatVide, Niveau, Selection, Squelette, Taille,
    TonEtat, Variante,
};
use leptos::prelude::*;
use leptos_meta::Title;
use uuid::Uuid;

use crate::composants_metier::absences::libelle_periode;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::navigation;
use crate::noyau::session;

pub fn libelle_etat(etat: &str) -> &'static str {
    match etat {
        "en_attente" => "En attente",
        "accordee" => "Accordée",
        "refusee" => "Refusée",
        "transmise_dasen" => "Transmise à l'académie",
        "retiree" => "Retirée",
        _ => "État inconnu",
    }
}

fn ton_etat(etat: &str) -> TonEtat {
    match etat {
        "accordee" => TonEtat::Ok,
        "refusee" => TonEtat::Avertissement,
        _ => TonEtat::Info,
    }
}

/// « 14/12 · de 10:00 à 12:00 ».
pub fn libelle_demande(d: &DemandeAbsence) -> String {
    let mut t = libelle_periode(d.jour_debut, d.jour_fin);
    if let (Some(a), Some(b)) = (d.heure_debut, d.heure_fin) {
        t.push_str(&format!(
            " · de {} à {}",
            a.format("%H:%M"),
            b.format("%H:%M")
        ));
    }
    if let Some(c) = d.decision_code.as_deref() {
        if let Some((_, l)) = REFUS_DEMANDE.iter().find(|(k, _)| *k == c) {
            t.push_str(&format!(" · {l}"));
        }
    }
    t
}

/// Période et heures saisies ; `Err` avec la phrase à afficher.
#[allow(clippy::type_complexity)]
pub fn lire_saisie(
    debut: &str,
    fin: &str,
    de: &str,
    a: &str,
) -> Result<(NaiveDate, NaiveDate, Option<NaiveTime>, Option<NaiveTime>), &'static str> {
    let date = |t: &str| NaiveDate::parse_from_str(t.trim(), "%Y-%m-%d").ok();
    let d = date(debut).ok_or("Indiquez le premier jour.")?;
    let f = if fin.trim().is_empty() {
        d
    } else {
        date(fin).ok_or("Dernier jour illisible.")?
    };
    if f < d {
        return Err("Le dernier jour précède le premier.");
    }
    let heure = |t: &str| {
        if t.trim().is_empty() {
            Ok(None)
        } else {
            NaiveTime::parse_from_str(t.trim(), "%H:%M")
                .map(Some)
                .map_err(|_| "Heure au format 08:20.")
        }
    };
    let (h1, h2) = (heure(de)?, heure(a)?);
    if h1.is_some() != h2.is_some() {
        return Err("Indiquez les deux heures, ou aucune.");
    }
    Ok((d, f, h1, h2))
}

/// Côté famille (ou élève majeur) : demander et suivre.
#[component]
pub fn SectionDemandesFamille(eleve_id: Uuid) -> impl IntoView {
    let liste = LocalResource::new(move || async move {
        session::client().demandes_absence(Some(eleve_id)).await
    });
    let motifs = LocalResource::new(|| async { session::client().motifs_famille().await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    let debut = RwSignal::new(String::new());
    let fin = RwSignal::new(String::new());
    let de = RwSignal::new(String::new());
    let a = RwSignal::new(String::new());
    let motif = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(m) = motif.get_untracked().parse::<Uuid>() else {
            erreur.set(Some("Choisissez le motif.".into()));
            return;
        };
        let (d, f, h1, h2) = match lire_saisie(
            &debut.get_untracked(),
            &fin.get_untracked(),
            &de.get_untracked(),
            &a.get_untracked(),
        ) {
            Ok(x) => x,
            Err(e) => {
                erreur.set(Some(e.into()));
                return;
            }
        };
        erreur.set(None);
        ecriture.lancer(async move {
            session::client()
                .demander_autorisation_absence(eleve_id, d, f, (h1, h2), m)
                .await?;
            Ok("Demande envoyée à la vie scolaire.".to_string())
        });
    };
    let titre = format!("dmf-{eleve_id}");
    view! {
        <section class="abs-section" aria-labelledby=titre.clone()>
            <h2 id=titre.clone() class="vs-section-titre">"Demandes d'autorisation d'absence"</h2>
            <RetourEcriture ecriture=ecriture/>
            {move || match liste.get() {
                None => view! { <Squelette lignes=2 libelle="Chargement des demandes…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
                Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune demande" message="Aucune autorisation demandée."/> }.into_any(),
                Some(Ok(l)) => view! {
                    <ul class="abs-liste">
                        {l.into_iter().map(|d| {
                            let id = d.id;
                            let attente = d.etat == "en_attente";
                            view! {
                                <li class="abs-carte">
                                    <p class="abs-carte__periode">{libelle_demande(&d)}</p>
                                    <Badge libelle=libelle_etat(&d.etat) ton=ton_etat(&d.etat)/>
                                    {attente.then(|| view! {
                                        <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours
                                            on_click=Callback::new(move |_| ecriture.lancer(async move {
                                                session::client().retirer_demande_absence(id).await?;
                                                Ok("Demande retirée.".to_string())
                                            }))>"Retirer la demande"</Bouton>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                }.into_any(),
            }}
            <details>
                <summary>"Demander une autorisation d'absence"</summary>
                <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                    {move || {
                        let mut o = vec![(String::new(), "Choisir…".to_string())];
                        o.extend(motifs.get().and_then(Result::ok).unwrap_or_default().into_iter()
                            .map(|m| (m.id.to_string(), m.libelle_famille.unwrap_or(m.libelle))));
                        view! { <Selection id=format!("dmf-motif-{eleve_id}") libelle="Motif" valeur=motif options=o requis=true/> }
                    }}
                    <ChampTexte id=format!("dmf-debut-{eleve_id}") libelle="Premier jour" valeur=debut genre="date" requis=true/>
                    <ChampTexte id=format!("dmf-fin-{eleve_id}") libelle="Dernier jour" valeur=fin genre="date" aide="Vide : un seul jour."/>
                    <ChampTexte id=format!("dmf-de-{eleve_id}") libelle="De (heure)" valeur=de genre="time" aide="Vide : journée entière."/>
                    <ChampTexte id=format!("dmf-a-{eleve_id}") libelle="À (heure)" valeur=a genre="time"/>
                    {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                    <Bouton variante=Variante::Secondaire soumettre=true en_cours=ecriture.en_cours>"Envoyer la demande"</Bouton>
                </form>
            </details>
        </section>
    }
}

/// File de la vie scolaire et de la direction.
#[component]
pub fn PageDemandesAbsence() -> impl IntoView {
    let liste = LocalResource::new(|| async { session::client().demandes_absence(None).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| liste.refetch()));
    view! {
        <Title text="Demandes d'autorisation d'absence"/>
        <EnTetePage
            surtitre="Vie scolaire".to_string()
            titre="Demandes d'autorisation d'absence".to_string()
            sous_titre="Accorder, refuser ou transmettre à l'académie les demandes des familles.".to_string()
        />
        <p><a href=navigation::ASSIDUITE>"← Assiduité"</a></p>
        <RetourEcriture ecriture=ecriture/>
        {move || match liste.get() {
            None => view! { <Squelette lignes=4 libelle="Chargement des demandes…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| liste.refetch())/> }.into_any(),
            Some(Ok(l)) if l.is_empty() => view! { <EtatVide titre="Aucune demande" message="Aucune demande à traiter."/> }.into_any(),
            Some(Ok(l)) => view! {
                <ul class="jvs-liste">
                    {l.into_iter().map(|d| view! { <LigneDemande demande=d ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any(),
        }}
    }
}

#[component]
fn LigneDemande(demande: DemandeAbsence, ecriture: Ecriture) -> impl IntoView {
    let id = demande.id;
    let ouverte = matches!(demande.etat.as_str(), "en_attente" | "transmise_dasen");
    let attente = demande.etat == "en_attente";
    let nom = demande
        .eleve_nom
        .clone()
        .unwrap_or_else(|| "Élève".to_string());
    let refus = RwSignal::new("refusee_motif_non_recevable".to_string());
    let decider = move |decision: &'static str, message: &'static str| {
        let code = (decision == "refusee").then(|| refus.get_untracked());
        ecriture.lancer(async move {
            session::client()
                .decider_demande_absence(id, decision, code.as_deref())
                .await?;
            Ok(message.to_string())
        });
    };
    view! {
        <li class="jvs-ligne">
            <div>
                <strong>{nom.clone()}</strong>
                " " {libelle_demande(&demande)} " "
                <Badge libelle=libelle_etat(&demande.etat) ton=ton_etat(&demande.etat)/>
            </div>
            {ouverte.then(|| view! {
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire taille=Taille::Compacte en_cours=ecriture.en_cours
                        libelle_accessible=format!("Accorder la demande de {nom}")
                        on_click=Callback::new(move |_| decider("accordee", "Autorisation accordée."))>"Accorder"</Bouton>
                    {attente.then(|| view! {
                        <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| decider("transmise_dasen", "Demande transmise à l'académie (à envoyer par vos moyens habituels)."))>
                            "Transmettre à l'académie"
                        </Bouton>
                    })}
                    <details>
                        <summary>"Refuser"</summary>
                        <Selection id=format!("dm-refus-{id}") libelle="Raison du refus" valeur=refus
                            options=raisons_refus()/>
                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte en_cours=ecriture.en_cours
                            on_click=Callback::new(move |_| decider("refusee", "Demande refusée."))>"Confirmer le refus"</Bouton>
                    </details>
                </div>
            })}
        </li>
    }
}

fn raisons_refus() -> Vec<(String, String)> {
    REFUS_DEMANDE
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saisie_d_une_demande() {
        let (d, f, h1, _) = lire_saisie("2026-12-14", "", "", "").unwrap();
        assert_eq!(d, f);
        assert!(h1.is_none());
        assert!(lire_saisie("2026-12-14", "2026-12-13", "", "").is_err());
        assert!(lire_saisie("2026-12-14", "", "10:00", "").is_err());
        assert!(lire_saisie("", "", "", "").is_err());
    }
}
