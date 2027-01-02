//! Règle d'assiduité de l'établissement : quand une demi-journée compte, et les seuils d'alerte. La règle est
//! datée : elle s'applique à partir du jour choisi, jamais au passé. Seuls les champs lus par le logiciel sont
//! proposés ; les autres sont repris de la règle en vigueur.

use chrono::{NaiveDate, NaiveTime};
use ent_types::assiduite::RegleAsdDto;
use ent_web_ui::{Alerte, Bouton, ChampTexte, EnTetePage, Niveau, Selection, Squelette, Variante};
use leptos::prelude::*;
use leptos_meta::Title;

use crate::noyau::coquille::use_droits_moteur;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Les saisies de l'écran, en texte.
#[derive(Clone, Debug, Default)]
pub struct Saisie {
    pub depuis: String,
    pub definition: String,
    pub minutes: String,
    pub coupure: String,
    pub signalement: String,
    pub consolidation: String,
    pub verification: String,
    pub absences_repetees: String,
    pub retards: String,
    /// Identifiant du profil académique ; vide : aucun.
    pub profil: String,
}

impl Saisie {
    pub fn de_la_regle(r: &RegleAsdDto, aujourdhui: NaiveDate) -> Self {
        Self {
            depuis: aujourdhui.format("%Y-%m-%d").to_string(),
            definition: r.definition_demi_journee.clone(),
            minutes: r.seuil_minutes.to_string(),
            coupure: r.heure_coupure.format("%H:%M").to_string(),
            signalement: r.seuil_signalement_demi_journees.to_string(),
            consolidation: r.delai_consolidation_min.to_string(),
            verification: r.delai_verification_min.to_string(),
            absences_repetees: r.seuil_absences_repetees.to_string(),
            retards: r.seuil_retards.to_string(),
            profil: r.profil_id.map(|p| p.to_string()).unwrap_or_default(),
        }
    }
}

fn entier(texte: &str, nom: &str, min: i32, max: i32) -> Result<i32, String> {
    match texte.trim().parse::<i32>() {
        Ok(n) if (min..=max).contains(&n) => Ok(n),
        _ => Err(format!("{nom} : un nombre de {min} à {max}.")),
    }
}

/// Nouvelle version de la règle à partir des saisies ; les champs non proposés viennent de `base`.
pub fn regle_saisie(base: &RegleAsdDto, s: &Saisie) -> Result<RegleAsdDto, String> {
    Ok(RegleAsdDto {
        valide_du: NaiveDate::parse_from_str(s.depuis.trim(), "%Y-%m-%d")
            .map_err(|_| "Indiquez la date de prise d'effet.".to_string())?,
        definition_demi_journee: s.definition.clone(),
        seuil_minutes: entier(&s.minutes, "Minutes d'absence", 1, 600)?,
        heure_coupure: NaiveTime::parse_from_str(s.coupure.trim(), "%H:%M")
            .map_err(|_| "Indiquez l'heure qui sépare matin et après-midi.".to_string())?,
        seuil_signalement_demi_journees: entier(&s.signalement, "Signalement", 1, 4)?,
        delai_consolidation_min: entier(&s.consolidation, "Délai avant l'avis", 0, 30)?,
        delai_verification_min: entier(&s.verification, "Délai de vérification", 1, 240)?,
        seuil_absences_repetees: entier(&s.absences_repetees, "Absences répétées", 1, 100)?,
        seuil_retards: entier(&s.retards, "Retards répétés", 1, 100)?,
        profil_id: s.profil.trim().parse().ok(),
        ..base.clone()
    })
}

#[component]
pub fn PageRegleAssiduite() -> impl IntoView {
    let regle = LocalResource::new(|| async { session::client().regle_assiduite_datee().await });
    let recharger = Callback::new(move |_| regle.refetch());
    view! {
        <Title text="Règle d'assiduité"/>
        <EnTetePage
            titre="Règle d'assiduité".to_string()
            sous_titre="Quand une demi-journée compte et quand un élève est signalé.".to_string()
        />
        {move || match regle.get() {
            None => view! { <Squelette lignes=6 libelle="Chargement de la règle…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=recharger/> }.into_any(),
            Some(Ok(r)) => view! { <Formulaire regle=r recharger=recharger/> }.into_any(),
        }}
        <ArretSiDroit/>
    }
}

/// L'arrêt d'un mois est proposé à qui gère la règle ; le serveur revérifie.
#[component]
fn ArretSiDroit() -> impl IntoView {
    let droits = use_droits_moteur();
    view! { {move || droits.get().a("assiduite.regle_gerer").then(|| view! { <super::gestes::ArretDuMois/> })} }
}

#[component]
fn Formulaire(regle: RegleAsdDto, recharger: Callback<()>) -> impl IntoView {
    let droits = use_droits_moteur();
    let lecture_seule = Signal::derive(move || !droits.get().a("assiduite.regle_gerer"));
    let ecriture = Ecriture::nouveau(recharger);
    let depart = Saisie::de_la_regle(&regle, crate::noyau::temps::aujourdhui());
    let depuis = RwSignal::new(depart.depuis);
    let definition = RwSignal::new(depart.definition);
    let minutes = RwSignal::new(depart.minutes);
    let coupure = RwSignal::new(depart.coupure);
    let signalement = RwSignal::new(depart.signalement);
    let consolidation = RwSignal::new(depart.consolidation);
    let verification = RwSignal::new(depart.verification);
    let absences = RwSignal::new(depart.absences_repetees);
    let retards = RwSignal::new(depart.retards);
    let profil = RwSignal::new(depart.profil);
    let profils = LocalResource::new(|| async { session::client().profils_academiques().await });
    let erreur = RwSignal::new(None::<String>);
    let base = StoredValue::new(regle);
    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let saisie = Saisie {
            depuis: depuis.get_untracked(),
            definition: definition.get_untracked(),
            minutes: minutes.get_untracked(),
            coupure: coupure.get_untracked(),
            signalement: signalement.get_untracked(),
            consolidation: consolidation.get_untracked(),
            verification: verification.get_untracked(),
            absences_repetees: absences.get_untracked(),
            retards: retards.get_untracked(),
            profil: profil.get_untracked(),
        };
        match base.with_value(|b| regle_saisie(b, &saisie)) {
            Err(m) => erreur.set(Some(m)),
            Ok(r) => {
                erreur.set(None);
                ecriture.lancer(async move {
                    session::client().definir_regle_assiduite_datee(&r).await?;
                    Ok("Règle enregistrée.".to_string())
                });
            }
        }
    };
    view! {
        <RetourEcriture ecriture=ecriture/>
        <form class="reg-section" on:submit=enregistrer>
            <Selection id="asd-definition" libelle="Une demi-journée est manquée" valeur=definition desactive=lecture_seule options=vec![
                ("une_seance".to_string(), "Dès une séance manquée".to_string()),
                ("minutes".to_string(), "Au-delà d'un nombre de minutes".to_string()),
                ("entiere".to_string(), "Seulement si elle est entièrement manquée".to_string()),
            ]/>
            <ChampTexte id="asd-minutes" libelle="Minutes d'absence à partir desquelles elle compte" valeur=minutes genre="number" desactive=lecture_seule/>
            <ChampTexte id="asd-coupure" libelle="Heure qui sépare le matin de l'après-midi" valeur=coupure genre="time" desactive=lecture_seule/>
            <ChampTexte id="asd-signalement" libelle="Signalement à partir de ce nombre de demi-journées non justifiées dans le mois" valeur=signalement genre="number" desactive=lecture_seule aide="La loi impose de signaler à quatre demi-journées : vous pouvez choisir plus tôt, pas plus tard."/>
            <ChampTexte id="asd-consolidation" libelle="Minutes d'attente avant de prévenir la famille d'une absence (30 au plus)" valeur=consolidation genre="number" desactive=lecture_seule/>
            <ChampTexte id="asd-verification" libelle="Minutes avant d'alerter sur un élève présent puis absent" valeur=verification genre="number" desactive=lecture_seule/>
            <ChampTexte id="asd-absences" libelle="Absences répétées : à partir de" valeur=absences genre="number" desactive=lecture_seule/>
            <ChampTexte id="asd-retards" libelle="Retards répétés : à partir de" valeur=retards genre="number" desactive=lecture_seule/>
            {move || profils.get().and_then(Result::ok).filter(|l| !l.is_empty()).map(|l| {
                let mut options = vec![(String::new(), "Aucun profil".to_string())];
                options.extend(l.into_iter().map(|p| (p.id.to_string(), format!("{} ({}, version {})", p.libelle, p.code_academie, p.version))));
                view! { <Selection id="asd-profil" libelle="Profil de l'académie" valeur=profil desactive=lecture_seule options=options/> }
            })}
            <ChampTexte id="asd-depuis" libelle="S'applique à partir du" valeur=depuis genre="date" desactive=lecture_seule aide="Jamais au passé : les mois déjà comptés ne changent pas."/>
            {move || erreur.get().map(|m| view! { <Alerte niveau=Niveau::Erreur titre=m/> })}
            <Show when=move || !lecture_seule.get()>
                <div class="reg-actions">
                    <Bouton soumettre=true variante=Variante::Primaire>"Enregistrer la règle"</Bouton>
                </div>
            </Show>
        </form>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base() -> RegleAsdDto {
        RegleAsdDto {
            valide_du: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            definition_demi_journee: "minutes".into(),
            seuil_minutes: 30,
            heure_coupure: NaiveTime::from_hms_opt(12, 0, 0).unwrap(),
            type_mois: "civil".into(),
            profil_id: None,
            seuil_signalement_demi_journees: 4,
            delai_consolidation_min: 10,
            delai_verification_min: 15,
            rythme_relance: "standard".into(),
            seuil_retard_absence_pct: 50,
            seuil_absences_repetees: 3,
            seuil_retards: 5,
        }
    }

    #[test]
    fn les_saisies_non_touchees_redonnent_la_regle_en_vigueur() {
        let b = base();
        let s = Saisie::de_la_regle(&b, b.valide_du);
        assert_eq!(regle_saisie(&b, &s), Ok(b));
    }

    #[test]
    fn le_profil_academique_se_choisit_et_se_retire() {
        let b = base();
        let mut s = Saisie::de_la_regle(&b, b.valide_du);
        let id = uuid::Uuid::from_u128(7);
        s.profil = id.to_string();
        assert_eq!(regle_saisie(&b, &s).unwrap().profil_id, Some(id));
        s.profil = String::new();
        assert_eq!(regle_saisie(&b, &s).unwrap().profil_id, None);
    }

    #[test]
    fn une_valeur_hors_bornes_est_dite() {
        let b = base();
        let mut s = Saisie::de_la_regle(&b, b.valide_du);
        for hors in ["0", "5"] {
            s.signalement = hors.into();
            assert!(regle_saisie(&b, &s).unwrap_err().contains("Signalement"));
        }
    }
}
