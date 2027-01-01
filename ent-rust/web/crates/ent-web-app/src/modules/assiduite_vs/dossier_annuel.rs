//! Dossier annuel d'assiduité (socle 12, AS9a, R131-6) : la chronologie de l'année d'un élève (entretiens, commission
//! éducative, engagements, suites, notes internes), son référent, sa clôture ; et la trace de transmission d'un signalement.
//!
//! Routes d'`ent-api` : `GET/POST /assiduite/eleves/{id}/dossier-annuel`, `…/evenements`, `…/cloture`,
//! `POST /assiduite/dossier-annuel/evenements/{id}/annulation`, `GET/POST /vs/signalements/{id}/transmission`. Le serveur
//! décide des droits (`assiduite.suivre`, `discipline.gerer`). Aucune donnée de santé dans ce dossier (rappelé à l'écran).
//! Les contacts avec la famille et les courriers se lisent dans l'onglet « Contacts et courriers ».

use chrono::NaiveDate;
use ent_web_api::{
    DossierAnnuel, EvenementDossier, TransmissionSignalement, OUTILS_TRANSMISSION,
    TYPES_EVENEMENT_DOSSIER,
};
use ent_web_ui::{
    Alerte, Badge, Bouton, Case, ChampTexte, EtatVide, Niveau, Selection, Squelette, Taille,
    TonEtat, Variante,
};
use leptos::prelude::*;
use uuid::Uuid;

use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;
use crate::noyau::temps::{date_heure_paris, date_longue};

/// « 2026-12-14 » → date ; `None` si vide ou illisible.
pub fn lire_date(texte: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(texte.trim(), "%Y-%m-%d").ok()
}

/// Libellé d'un événement pour la liste : type, texte, échéance.
pub fn resume_evenement(e: &EvenementDossier) -> String {
    match e.echeance {
        Some(d) => format!(
            "{} : {} (échéance le {})",
            e.type_libelle,
            e.libelle,
            date_longue(d)
        ),
        None => format!("{} : {}", e.type_libelle, e.libelle),
    }
}

/// Le dossier accepte encore des événements.
pub fn est_ouvert(d: &DossierAnnuel) -> bool {
    d.etat == "ouvert"
}

#[component]
pub fn OngletDossierAnnuel(eleve_id: Uuid) -> impl IntoView {
    let dossier =
        LocalResource::new(move || async move { session::client().dossier_annuel(eleve_id).await });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| dossier.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        <section class="ra-section" aria-labelledby="dos-titre">
            <h2 id="dos-titre" class="vs-section-titre">"Dossier annuel d'assiduité"</h2>
            <p class="texte-attenue">
                "La chronologie de l'année : entretiens, commission éducative, engagements, suites. N'y écrivez aucune information de santé. Les contacts avec la famille et les courriers sont dans l'onglet « Contacts et courriers »."
            </p>
            {move || match dossier.get() {
                None => view! { <Squelette lignes=3 libelle="Chargement du dossier…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| dossier.refetch())/> }.into_any(),
                Some(Ok(None)) => view! {
                    <EtatVide titre="Dossier non ouvert" message="Aucun geste n'a encore été noté cette année pour cet élève."/>
                    <div class="fgc-actions">
                        <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                            ecriture.lancer(async move {
                                session::client().dossier_annuel_ouvrir(eleve_id).await?;
                                Ok("Dossier ouvert.".to_string())
                            });
                        })>"Ouvrir le dossier de l'année"</Bouton>
                    </div>
                }.into_any(),
                Some(Ok(Some(d))) => view! { <Chronologie eleve_id=eleve_id dossier=d ecriture=ecriture/> }.into_any(),
            }}
        </section>
    }
}

#[component]
fn Chronologie(eleve_id: Uuid, dossier: DossierAnnuel, ecriture: Ecriture) -> impl IntoView {
    let ouvert = est_ouvert(&dossier);
    let entete = format!(
        "Année {} · {} contact(s) avec la famille tracé(s){}",
        dossier.annee_scolaire,
        dossier.nb_contacts,
        if ouvert { "" } else { " · dossier clos" }
    );
    view! {
        <p>
            <Badge libelle=if ouvert { "Ouvert" } else { "Clos" } ton=if ouvert { TonEtat::Info } else { TonEtat::Neutre }/>
            " " {entete}
        </p>
        {if dossier.evenements.is_empty() {
            view! { <EtatVide titre="Chronologie vide" message="Aucun événement noté pour l'instant."/> }.into_any()
        } else {
            view! {
                <ul class="jvs-liste">
                    {dossier.evenements.iter().cloned().map(|e| view! { <LigneEvenement evenement=e ouvert=ouvert ecriture=ecriture/> }).collect_view()}
                </ul>
            }.into_any()
        }}
        {ouvert.then(|| view! {
            <super::gestes::DesignerReferent eleve_id=eleve_id ecriture=ecriture/>
            <super::gestes::MissionDelegue eleve_id=eleve_id ecriture=ecriture/>
            <FormulaireEvenement eleve_id=eleve_id ecriture=ecriture/>
            <div class="fgc-actions">
                <Bouton variante=Variante::Discret taille=Taille::Compacte en_cours=ecriture.en_cours on_click=Callback::new(move |_| {
                    ecriture.lancer(async move {
                        session::client().dossier_annuel_clore(eleve_id).await?;
                        Ok("Dossier clos pour cette année scolaire.".to_string())
                    });
                })>"Clore le dossier de l'année"</Bouton>
            </div>
        })}
    }
}

#[component]
fn LigneEvenement(evenement: EvenementDossier, ouvert: bool, ecriture: Ecriture) -> impl IntoView {
    let motif = RwSignal::new(String::new());
    let id = evenement.id;
    let annule = evenement.annule;
    let date = date_heure_paris(evenement.cree_le);
    let resume = resume_evenement(&evenement);
    let famille = evenement.visible_famille;
    let motif_annulation = evenement.annule_motif.clone();
    let annuler = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let m = motif.get_untracked();
        if m.trim().is_empty() {
            ecriture.manque("Indiquez le motif.");
            return;
        }
        ecriture.lancer(async move {
            session::client()
                .dossier_annuel_annuler(id, m.trim())
                .await?;
            Ok("Événement annulé : la trace est conservée.".to_string())
        });
    };
    view! {
        <li class="jvs-ligne">
            <div>
                <span class="texte-attenue">{date}</span>
                " " {resume}
                {famille.then(|| view! { " " <Badge libelle="Visible de la famille" ton=TonEtat::Info/> })}
                {annule.then(|| view! { " " <Badge libelle="Annulé" ton=TonEtat::Avertissement/> })}
                {motif_annulation.map(|m| view! { <p class="texte-attenue">{format!("Motif de l'annulation : {m}")}</p> })}
            </div>
            {(ouvert && !annule).then(|| view! {
                <details>
                    <summary>"Annuler cet événement"</summary>
                    <form on:submit=annuler novalidate=true>
                        <ChampTexte id=format!("dos-annul-{id}") libelle="Motif de l'annulation" valeur=motif requis=true/>
                        <Bouton variante=Variante::Secondaire taille=Taille::Compacte soumettre=true en_cours=ecriture.en_cours>"Annuler l'événement"</Bouton>
                    </form>
                </details>
            })}
        </li>
    }
}

#[component]
fn FormulaireEvenement(eleve_id: Uuid, ecriture: Ecriture) -> impl IntoView {
    // Le référent se désigne par la liste du personnel (`DesignerReferent`), pas par ce formulaire.
    let genre = RwSignal::new("entretien".to_string());
    let libelle = RwSignal::new(String::new());
    let echeance = RwSignal::new(String::new());
    let famille = RwSignal::new(false);
    let erreur = RwSignal::new(None::<String>);
    let options: Vec<(String, String)> = TYPES_EVENEMENT_DOSSIER
        .iter()
        .filter(|(c, _)| *c != "referent")
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let t = libelle.get_untracked();
        if t.trim().is_empty() {
            erreur.set(Some("Décrivez l'événement en une phrase.".into()));
            return;
        }
        let e = echeance.get_untracked();
        let date = if e.trim().is_empty() {
            None
        } else {
            match lire_date(&e) {
                Some(d) => Some(d),
                None => {
                    erreur.set(Some("Échéance au format 2026-12-14.".into()));
                    return;
                }
            }
        };
        erreur.set(None);
        let g = genre.get_untracked();
        let f = famille.get_untracked() && g != "note";
        ecriture.lancer(async move {
            session::client()
                .dossier_annuel_ajouter(eleve_id, &g, t.trim(), date, f)
                .await?;
            libelle.set(String::new());
            echeance.set(String::new());
            famille.set(false);
            Ok("Événement noté.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Noter un événement"</summary>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <Selection id="dos-type" libelle="Nature" valeur=genre options=options/>
                <ChampTexte id="dos-libelle" libelle="Ce qui s'est passé ou a été décidé" valeur=libelle requis=true aide="500 caractères au plus ; aucune information de santé."/>
                <ChampTexte id="dos-echeance" libelle="Échéance" valeur=echeance aide="Facultatif, au format 2026-12-14."/>
                <Case id="dos-famille" libelle="Visible de la famille (jamais pour une note interne)" coche=famille/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Noter"</Bouton>
                </div>
            </form>
        </details>
    }
}

/// Trace de transmission d'un signalement émis : lecture, ou formulaire pour la direction.
#[component]
pub fn TransmissionSignalementBloc(signalement: Uuid, peut_noter: bool) -> impl IntoView {
    let trace = LocalResource::new(move || async move {
        session::client()
            .signalement_transmission(signalement)
            .await
    });
    let ecriture = Ecriture::nouveau(Callback::new(move |_| trace.refetch()));
    view! {
        <RetourEcriture ecriture=ecriture/>
        {move || match trace.get() {
            None => view! { <Squelette lignes=1 libelle="Chargement de la transmission…"/> }.into_any(),
            Some(Err(_)) => ().into_any(),
            Some(Ok(Some(t))) => view! { <TraceTransmission trace=t/> }.into_any(),
            Some(Ok(None)) if peut_noter => view! { <FormulaireTransmission signalement=signalement ecriture=ecriture/> }.into_any(),
            Some(Ok(None)) => view! { <p class="texte-attenue">"Transmission pas encore notée par la direction."</p> }.into_any(),
        }}
    }
}

#[component]
fn TraceTransmission(trace: TransmissionSignalement) -> impl IntoView {
    let reference = trace
        .reference
        .clone()
        .map(|r| format!(" · référence {r}"))
        .unwrap_or_default();
    view! {
        <p>
            <Badge libelle="Transmis" ton=TonEtat::Ok/>
            {format!(" le {} par {}{}", date_longue(trace.transmis_le), trace.outil_libelle, reference)}
        </p>
    }
}

#[component]
fn FormulaireTransmission(signalement: Uuid, ecriture: Ecriture) -> impl IntoView {
    let outil = RwSignal::new("adesco".to_string());
    let date = RwSignal::new(String::new());
    let reference = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let options: Vec<(String, String)> = OUTILS_TRANSMISSION
        .iter()
        .map(|(c, l)| (c.to_string(), l.to_string()))
        .collect();
    let soumettre = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Some(d) = lire_date(&date.get_untracked()) else {
            erreur.set(Some("Date de transmission au format 2026-12-14.".into()));
            return;
        };
        erreur.set(None);
        let o = outil.get_untracked();
        let r = reference.get_untracked();
        ecriture.lancer(async move {
            let r = r.trim().to_string();
            session::client()
                .signalement_noter_transmission(
                    signalement,
                    d,
                    &o,
                    (!r.is_empty()).then_some(r.as_str()),
                )
                .await?;
            Ok("Transmission notée.".to_string())
        });
    };
    view! {
        <details>
            <summary>"Noter la transmission"</summary>
            <p class="texte-attenue">
                "ScolIA n'envoie rien à l'académie : transmettez par l'outil de votre académie, puis notez-le ici (une seule fois)."
            </p>
            <form class="fgc-formulaire" on:submit=soumettre novalidate=true>
                <Selection id=format!("tr-outil-{signalement}") libelle="Outil utilisé" valeur=outil options=options/>
                <ChampTexte id=format!("tr-date-{signalement}") libelle="Date de transmission" valeur=date aide="Format 2026-12-14." requis=true/>
                <ChampTexte id=format!("tr-ref-{signalement}") libelle="Référence" valeur=reference aide="Facultatif, 80 caractères au plus."/>
                {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
                <div class="fgc-actions">
                    <Bouton variante=Variante::Primaire soumettre=true en_cours=ecriture.en_cours>"Noter la transmission"</Bouton>
                </div>
            </form>
        </details>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    fn evenement(echeance: Option<NaiveDate>) -> EvenementDossier {
        EvenementDossier {
            id: Uuid::nil(),
            type_evenement: "engagement".into(),
            type_libelle: "Engagement".into(),
            libelle: "Arriver à l'heure".into(),
            echeance,
            visible_famille: true,
            cree_le: Utc.with_ymd_and_hms(2026, 12, 1, 9, 0, 0).unwrap(),
            annule: false,
            annule_motif: None,
        }
    }

    #[test]
    fn lit_les_dates() {
        assert_eq!(
            lire_date("2026-12-14"),
            NaiveDate::from_ymd_opt(2026, 12, 14)
        );
        assert_eq!(
            lire_date(" 2026-12-14 "),
            NaiveDate::from_ymd_opt(2026, 12, 14)
        );
        assert!(lire_date("14/12/2026").is_none());
        assert!(lire_date("").is_none());
    }

    #[test]
    fn resume_avec_et_sans_echeance() {
        assert_eq!(
            resume_evenement(&evenement(None)),
            "Engagement : Arriver à l'heure"
        );
        let avec = resume_evenement(&evenement(NaiveDate::from_ymd_opt(2026, 12, 14)));
        assert!(avec.starts_with("Engagement : Arriver à l'heure (échéance le "));
    }

    #[test]
    fn les_listes_correspondent_au_serveur() {
        assert_eq!(TYPES_EVENEMENT_DOSSIER.len(), 6);
        assert!(OUTILS_TRANSMISSION.iter().any(|(c, _)| *c == "adesco"));
        assert!(TYPES_EVENEMENT_DOSSIER.iter().any(|(c, _)| *c == "note"));
    }
}
