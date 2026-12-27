//! Gestes de la coordination BTS : session de CCF (préparer, synchroniser), décision motivée sur le mode d'une épreuve,
//! durées de stage du référentiel, retrait d'un candidat ou d'un rattachement de classe. Le serveur juge droits et règles.

use ent_web_api::{BeneficeBts, EpreuveBts, ExigenceStageBts};
use ent_web_ui::{Bouton, ChampTexte, Confirmation, EtatVide, Selection, Squelette, Variante};
use leptos::prelude::*;
use uuid::Uuid;

use super::bts::{libelle_mode, libelle_voie};
use super::bts_suite::{centiemes, deposer, ChampPiece};
use crate::modules::cahier::fichiers::FichierChoisi;
use crate::noyau::ecriture::{Ecriture, RetourEcriture};
use crate::noyau::erreurs::ErreurChargement;
use crate::noyau::session;

/// Année de session saisie, dans les bornes acceptées par la base.
pub(crate) fn annee_session(s: &str) -> Option<i16> {
    s.trim()
        .parse::<i16>()
        .ok()
        .filter(|a| (2000..=2100).contains(a))
}

/// Retour de la préparation : sans épreuve prévue en CCF, rien n'est à évaluer en cours de formation.
pub(crate) fn message_preparation(epreuves_ccf: i64) -> String {
    if epreuves_ccf == 0 {
        "Session d'examens ouverte, mais le référentiel ne prévoit aucune épreuve en CCF."
            .to_string()
    } else {
        format!("Session d'examens prête : {epreuves_ccf} épreuve(s) en CCF. Synchronisez maintenant les candidats.")
    }
}

pub(crate) fn message_synchro(ajoutes: i64, retires: i64) -> String {
    if ajoutes == 0 && retires == 0 {
        "Candidats déjà à jour (vérifiez que les modes sont appliqués et la session préparée)."
            .to_string()
    } else {
        format!("{ajoutes} inscription(s) en CCF ajoutée(s), {retires} retirée(s).")
    }
}

/// Décision prête à envoyer : motif obligatoire (300 caractères au plus) ; un bénéfice cité pour ce mode seulement.
pub(crate) fn decision_valide(
    mode: &str,
    motif: &str,
    benefice: Option<Uuid>,
) -> Result<(String, Option<Uuid>), &'static str> {
    let motif = motif.trim();
    if motif.is_empty() || motif.chars().count() > 300 {
        return Err("Le motif est obligatoire (300 caractères au plus).");
    }
    if mode == "benefice" {
        return benefice
            .map(|b| (motif.to_string(), Some(b)))
            .ok_or("Choisissez la note conservée.");
    }
    Ok((motif.to_string(), None))
}

/// Durées de stage saisies (semaines) : minimum de 1 à 52, maximum facultatif au moins égal au minimum.
pub(crate) fn durees_stage(min: &str, max: &str) -> Result<(i16, Option<i16>), &'static str> {
    let borne = |s: &str| {
        s.trim()
            .parse::<i16>()
            .ok()
            .filter(|n| (1..=52).contains(n))
    };
    let min = borne(min).ok_or("Minimum : de 1 à 52 semaines.")?;
    if max.trim().is_empty() {
        return Ok((min, None));
    }
    let max = borne(max).ok_or("Maximum : de 1 à 52 semaines, ou vide.")?;
    if max < min {
        return Err("Le maximum ne peut pas être inférieur au minimum.");
    }
    Ok((min, Some(max)))
}

pub(crate) fn libelle_exigence(e: &ExigenceStageBts, epreuves: &[EpreuveBts]) -> String {
    let mut t = format!(
        "{} : {} semaine(s) au moins",
        libelle_voie(&e.voie),
        e.semaines_min
    );
    if let Some(m) = e.semaines_max {
        t.push_str(&format!(", {m} au plus"));
    }
    if let Some(a) = e.annee_formation {
        t.push_str(&format!(" · année {a}"));
    }
    if let Some(ep) = e
        .epreuve_id
        .and_then(|id| epreuves.iter().find(|x| x.id == id))
    {
        t.push_str(&format!(" · pour l'épreuve {}", ep.code));
    }
    t
}

/// Ouvrir la session de CCF d'une spécialité, puis y inscrire les candidats selon leurs modes.
#[component]
pub fn SessionsCcf(unite: Uuid, annee: Option<Uuid>) -> impl IntoView {
    let referentiels =
        LocalResource::new(move || async move { session::client().bts_referentiels(unite).await });
    let ecr = Ecriture::nouveau(Callback::new(move |_| referentiels.refetch()));
    let referentiel = RwSignal::new(String::new());
    let session_examen = RwSignal::new(String::new());
    let preparer_ouvert = RwSignal::new(false);
    let synchro_ouvert = RwSignal::new(false);
    let choix = move || {
        let r = referentiel.get_untracked().parse::<Uuid>().ok();
        let s = annee_session(&session_examen.get_untracked());
        match (r, s) {
            (Some(r), Some(s)) => Some((r, s)),
            _ => {
                ecr.erreur.set(Some(
                    "Choisissez le référentiel et la session (année).".to_string(),
                ));
                None
            }
        }
    };
    let preparer = move |_: ()| {
        let (Some((r, s)), Some(a)) = (choix(), annee) else {
            return;
        };
        ecr.lancer(async move {
            let v = session::client().bts_preparer_session(r, s, a).await?;
            Ok(message_preparation(v.epreuves_ccf))
        });
    };
    let synchroniser = move |_: ()| {
        let Some((r, s)) = choix() else {
            return;
        };
        ecr.lancer(async move {
            let v = session::client().bts_synchroniser_session(r, s).await?;
            Ok(message_synchro(v.ajoutes, v.retires))
        });
    };
    view! {
        <section class="fgc-section" aria-labelledby="bts-ses">
            <h2 id="bts-ses" class="vs-section-titre">"Session de contrôle en cours de formation"</h2>
            <p>
                "1. Appliquez les modes des candidats. 2. Préparez la session, pendant l'année scolaire courante. 3. Synchronisez les candidats. Les dates, situations et notes se saisissent ensuite dans "
                <a href=crate::noyau::navigation::EXAMENS>"les examens"</a>"."
            </p>
            <RetourEcriture ecriture=ecr/>
            {move || match referentiels.get() {
                None => view! { <Squelette lignes=1 libelle="Chargement…"/> }.into_any(),
                Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| referentiels.refetch())/> }.into_any(),
                Some(Ok(l)) => {
                    let mut o = vec![(String::new(), "Choisir un référentiel…".to_string())];
                    o.extend(l.iter().filter(|r| r.etat != "brouillon").map(|r| (r.id.to_string(), format!("{} v{}", r.specialite_code, r.version))));
                    if o.len() == 1 {
                        return view! { <EtatVide titre="Aucun référentiel publié" message="Publiez d'abord le référentiel de la spécialité."/> }.into_any();
                    }
                    view! {
                        <div class="fgc-formulaire">
                            <Selection id="bts-ses-ref" libelle="Référentiel" valeur=referentiel options=o/>
                            <ChampTexte id="bts-ses-an" libelle="Session d'examen" valeur=session_examen aide="Année, par exemple 2028."/>
                            <div class="fgc-actions">
                                <Bouton en_cours=ecr.en_cours desactive=Signal::derive(move || annee.is_none()) on_click=Callback::new(move |_| preparer_ouvert.set(true))>"Préparer la session"</Bouton>
                                " "<Bouton variante=Variante::Secondaire en_cours=ecr.en_cours on_click=Callback::new(move |_| synchro_ouvert.set(true))>"Synchroniser les candidats"</Bouton>
                            </div>
                            {annee.is_none().then(|| view! { <p>"Définissez l'année scolaire courante pour préparer une session."</p> })}
                        </div>
                    }.into_any()
                }
            }}
            <Confirmation ouvert=preparer_ouvert id="bts-ses-preparer" titre="Préparer la session d'examens ?"
                message="Une session d'examens BTS est ouverte pour l'année scolaire courante, avec une épreuve par épreuve prévue en CCF. La refaire ne crée pas de doublon."
                libelle_confirmer="Préparer" on_confirmer=Callback::new(preparer)/>
            <Confirmation ouvert=synchro_ouvert id="bts-ses-synchro" titre="Synchroniser les candidats ?"
                message="Les candidats en CCF sont inscrits aux épreuves. Ceux passés dans un autre mode, ou retirés, en sortent s'ils n'ont pas encore été évalués."
                libelle_confirmer="Synchroniser" on_confirmer=Callback::new(synchroniser)/>
        </section>
    }
}

/// Durées de stage du référentiel : lecture, ajout tant que le référentiel est en brouillon.
#[component]
pub fn ExigencesStage(
    referentiel: Uuid,
    brouillon: bool,
    stages: Vec<ExigenceStageBts>,
    epreuves: Vec<EpreuveBts>,
    ecriture: Ecriture,
) -> impl IntoView {
    let voie = RwSignal::new("scolaire".to_string());
    let annee = RwSignal::new(String::new());
    let min = RwSignal::new(String::new());
    let max = RwSignal::new(String::new());
    let epreuve = RwSignal::new(String::new());
    let erreur = RwSignal::new(None::<String>);
    let ajouter = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let (mi, ma) = match durees_stage(&min.get_untracked(), &max.get_untracked()) {
            Ok(v) => v,
            Err(m) => {
                erreur.set(Some(m.to_string()));
                return;
            }
        };
        erreur.set(None);
        let v = voie.get_untracked();
        let a = annee.get_untracked().parse::<i16>().ok();
        let e = epreuve.get_untracked().parse::<Uuid>().ok();
        ecriture.lancer(async move {
            session::client()
                .bts_ajouter_stage(referentiel, &v, a, mi, ma, e)
                .await?;
            Ok("Durée de stage ajoutée.".to_string())
        });
    };
    let lignes: Vec<String> = stages
        .iter()
        .map(|s| libelle_exigence(s, &epreuves))
        .collect();
    let mut oe = vec![(String::new(), "Aucune en particulier".to_string())];
    oe.extend(
        epreuves
            .iter()
            .map(|e| (e.id.to_string(), format!("{} {}", e.code, e.libelle))),
    );
    view! {
        <h3>"Stages attendus"</h3>
        {if lignes.is_empty() {
            view! { <p>"Aucune durée de stage saisie : le contrôle des stages n'a pas de minimum à comparer."</p> }.into_any()
        } else {
            view! { <ul>{lignes.into_iter().map(|l| view! { <li>{l}</li> }).collect_view()}</ul> }.into_any()
        }}
        {brouillon.then(|| view! {
            <details>
                <summary>"Ajouter une durée de stage"</summary>
                <form class="fgc-formulaire" on:submit=ajouter novalidate=true>
                    <Selection id="bts-stg-voie" libelle="Voie" valeur=voie options=vec![("scolaire".into(), "Scolaire".into()), ("formation_continue".into(), "Formation continue".into())] aide="En apprentissage, la période en entreprise tient lieu de stage."/>
                    <Selection id="bts-stg-an" libelle="Année de formation" valeur=annee options=vec![(String::new(), "Sur les deux années".into()), ("1".into(), "1re année".into()), ("2".into(), "2e année".into())]/>
                    <ChampTexte id="bts-stg-min" libelle="Semaines au minimum" valeur=min requis=true inputmode="numeric"/>
                    <ChampTexte id="bts-stg-max" libelle="Semaines au maximum" valeur=max aide="Facultatif." inputmode="numeric"/>
                    <Selection id="bts-stg-ep" libelle="Épreuve liée" valeur=epreuve options=oe.clone()/>
                    {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                    <div class="fgc-actions"><Bouton soumettre=true en_cours=ecriture.en_cours>"Ajouter"</Bouton></div>
                </form>
            </details>
        })}
    }
}

/// Décision motivée sur le mode d'une épreuve : chargée à l'ouverture seulement (une liste de candidats reste légère).
#[component]
pub fn DecisionModeCandidat(
    candidat: Uuid,
    eleve: Uuid,
    epreuves: Vec<(Uuid, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    let epreuves = StoredValue::new(epreuves);
    view! {
        <Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| ouvert.update(|o| *o = !*o))>
            {move || if ouvert.get() { "Fermer la décision" } else { "Décider un mode" }}
        </Bouton>
        {move || ouvert.get().then(|| view! {
            <FormulaireDecision candidat=candidat eleve=eleve epreuves=epreuves.get_value() ecriture=ecriture/>
        })}
    }
}

#[component]
fn FormulaireDecision(
    candidat: Uuid,
    eleve: Uuid,
    epreuves: Vec<(Uuid, String)>,
    ecriture: Ecriture,
) -> impl IntoView {
    let donnees = LocalResource::new(move || async move {
        let c = session::client();
        let modes = c.bts_modes(candidat).await?;
        let benefices = c.bts_benefices().await?;
        Ok::<_, ent_web_api::ApiError>((modes, benefices))
    });
    let epreuve = RwSignal::new(String::new());
    let mode = RwSignal::new("ponctuel".to_string());
    let motif = RwSignal::new(String::new());
    let benefice = RwSignal::new(String::new());
    let piece = RwSignal::new(None::<FichierChoisi>);
    let erreur = RwSignal::new(None::<String>);
    let epreuves = StoredValue::new(epreuves);
    let enregistrer = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        let Ok(e) = epreuve.get_untracked().parse::<Uuid>() else {
            erreur.set(Some("Choisissez l'épreuve.".to_string()));
            return;
        };
        let m = mode.get_untracked();
        let (mo, b) = match decision_valide(
            &m,
            &motif.get_untracked(),
            benefice.get_untracked().parse::<Uuid>().ok(),
        ) {
            Ok(v) => v,
            Err(t) => {
                erreur.set(Some(t.to_string()));
                return;
            }
        };
        erreur.set(None);
        let f = piece.get_untracked();
        ecriture.lancer(async move {
            let objet = match &f {
                Some(f) => Some(deposer(f).await?),
                None => None,
            };
            session::client()
                .bts_decider_mode(candidat, e, &m, &mo, objet, b)
                .await?;
            Ok("Décision enregistrée. Synchronisez la session si le CCF est concerné.".to_string())
        });
    };
    let modes_choix = vec![
        ("ponctuel".to_string(), libelle_mode("ponctuel").to_string()),
        ("ccf".to_string(), libelle_mode("ccf").to_string()),
        ("benefice".to_string(), libelle_mode("benefice").to_string()),
        ("dispense".to_string(), libelle_mode("dispense").to_string()),
    ];
    view! {
        {move || match donnees.get() {
            None => view! { <Squelette lignes=2 libelle="Chargement…"/> }.into_any(),
            Some(Err(e)) => view! { <ErreurChargement erreur=e on_reessayer=Callback::new(move |_| donnees.refetch())/> }.into_any(),
            Some(Ok((modes, benefices))) => {
                let decisions: Vec<String> = modes.iter().filter(|m| m.origine == "decision").map(|m| {
                    format!("{} : {} — {}", m.epreuve_code, libelle_mode(&m.mode), m.motif.clone().unwrap_or_default())
                }).collect();
                let mut oe = vec![(String::new(), "Choisir une épreuve…".to_string())];
                oe.extend(epreuves.get_value().into_iter().map(|(id, code)| (id.to_string(), code)));
                let ben = StoredValue::new(benefices.into_iter().filter(|b| b.eleve_id == eleve && b.renonce_le.is_none()).collect::<Vec<BeneficeBts>>());
                view! {
                    {(!decisions.is_empty()).then(|| view! { <ul>{decisions.into_iter().map(|d| view! { <li>{d}</li> }).collect_view()}</ul> })}
                    <form class="fgc-formulaire" on:submit=enregistrer novalidate=true>
                        <Selection id=format!("bts-dec-ep-{candidat}") libelle="Épreuve" valeur=epreuve options=oe/>
                        <Selection id=format!("bts-dec-mode-{candidat}") libelle="Mode décidé" valeur=mode options=modes_choix.clone()/>
                        {move || (mode.get() == "benefice").then(|| {
                            let mut o = vec![(String::new(), "Choisir la note conservée…".to_string())];
                            o.extend(ben.get_value().iter().map(|b| (b.id.to_string(), format!("{} {} : {} (jusqu'à la session {})", b.specialite_code, b.epreuve_code, centiemes(i64::from(b.note_centiemes)), b.valable_jusqu_session))));
                            view! { <Selection id=format!("bts-dec-ben-{candidat}") libelle="Bénéfice" valeur=benefice options=o/> }
                        })}
                        <ChampTexte id=format!("bts-dec-motif-{candidat}") libelle="Motif" valeur=motif requis=true/>
                        <ChampPiece id=format!("bts-dec-piece-{candidat}") libelle="Pièce justificative (facultative)" fichier=piece/>
                        {move || erreur.get().map(|m| view! { <p class="fgc-erreur" role="alert">{m}</p> })}
                        <div class="fgc-actions"><Bouton soumettre=true en_cours=ecriture.en_cours>"Enregistrer la décision"</Bouton></div>
                    </form>
                }.into_any()
            }
        }}
    }
}

/// Retrait d'un candidat, motif obligatoire ; les évaluations de CCF déjà faites sont gardées.
#[component]
pub fn RetraitCandidat(candidat: Uuid, nom: String, ecriture: Ecriture) -> impl IntoView {
    let demande = RwSignal::new(false);
    let motif = RwSignal::new(String::new());
    let nom = StoredValue::new(nom);
    view! {
        <Bouton variante=Variante::Secondaire libelle_accessible=format!("Retirer le candidat {}", nom.get_value()) on_click=Callback::new(move |_| demande.set(true))>"Retirer le candidat"</Bouton>
        {move || demande.get().then(|| view! {
            <p>{format!("{} sort de la session. Ses évaluations de CCF déjà faites sont conservées.", nom.get_value())}</p>
            <ChampTexte id=format!("bts-cand-motif-{candidat}") libelle="Motif du retrait" valeur=motif requis=true/>
            <Bouton variante=Variante::Danger en_cours=ecriture.en_cours desactive=Signal::derive(move || motif.get().trim().is_empty()) on_click=Callback::new(move |_| {
                let m = motif.get_untracked();
                ecriture.lancer(async move {
                    session::client().bts_retirer_candidat(candidat, m.trim()).await?;
                    Ok("Candidat retiré.".to_string())
                });
            })>"Confirmer le retrait"</Bouton>
            " "<Bouton variante=Variante::Secondaire on_click=Callback::new(move |_| demande.set(false))>"Annuler"</Bouton>
        })}
    }
}

/// Retrait du rattachement d'une classe à son référentiel.
#[component]
pub fn RetraitClasse(classe_bts: Uuid, ecriture: Ecriture) -> impl IntoView {
    let ouvert = RwSignal::new(false);
    view! {
        <div class="fgc-actions">
            <Bouton variante=Variante::Secondaire en_cours=ecriture.en_cours on_click=Callback::new(move |_| ouvert.set(true))>"Retirer le rattachement de la classe"</Bouton>
        </div>
        <Confirmation ouvert=ouvert id="bts-cl-retrait" titre="Retirer le rattachement ?"
            message="La classe n'est plus liée à ce référentiel. Les candidats déjà inscrits restent : retirez-les un par un s'ils ne se présentent pas."
            libelle_confirmer="Retirer" danger=true
            on_confirmer=Callback::new(move |_| {
                ecriture.lancer(async move {
                    session::client().bts_retirer_classe(classe_bts).await?;
                    Ok("Rattachement retiré.".to_string())
                });
            })/>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_bornee() {
        assert_eq!(annee_session(" 2028 "), Some(2028));
        assert_eq!(annee_session("28"), None);
        assert_eq!(annee_session("deux mille"), None);
    }

    #[test]
    fn messages_de_session() {
        assert!(message_preparation(0).contains("aucune épreuve en CCF"));
        assert!(message_preparation(3).contains("3 épreuve(s)"));
        assert!(message_synchro(0, 0).contains("déjà à jour"));
        assert!(message_synchro(4, 1).contains("4 inscription(s)"));
    }

    #[test]
    fn decision_motivee_et_benefice() {
        let b = Uuid::nil();
        assert!(decision_valide("ponctuel", "  ", None).is_err());
        assert!(decision_valide("ponctuel", &"a".repeat(301), None).is_err());
        assert!(decision_valide("benefice", "note gardée", None).is_err());
        assert_eq!(
            decision_valide("benefice", " note gardée ", Some(b)),
            Ok(("note gardée".to_string(), Some(b)))
        );
        // Un bénéfice resté choisi ne part pas avec un autre mode.
        assert_eq!(
            decision_valide("dispense", "titre", Some(b)),
            Ok(("titre".to_string(), None))
        );
    }

    #[test]
    fn durees_de_stage() {
        assert_eq!(durees_stage("6", ""), Ok((6, None)));
        assert_eq!(durees_stage("6", "8"), Ok((6, Some(8))));
        assert!(durees_stage("0", "").is_err());
        assert!(durees_stage("8", "6").is_err());
        assert!(durees_stage("6", "x").is_err());
    }

    #[test]
    fn exigence_lisible() {
        let e = ExigenceStageBts {
            id: Uuid::nil(),
            voie: "scolaire".into(),
            annee_formation: Some(1),
            semaines_min: 6,
            semaines_max: None,
            epreuve_id: None,
        };
        assert_eq!(
            libelle_exigence(&e, &[]),
            "Scolaire : 6 semaine(s) au moins · année 1"
        );
    }
}
