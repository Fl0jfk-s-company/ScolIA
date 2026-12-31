//! Routes `/structure/*` du socle 5, lot S5 : matières, offre d'enseignements, règles de choix,
//! incompatibilités, prérequis, enseignements suivis par l'élève.
//!
//! Aucune règle ici : droits (`referentiel.lire` / `referentiel.gerer`, périmètre D-022 pour la
//! lecture des enseignements d'un élève), cloisonnement (établissement de la session, jamais du
//! corps), validations et règles de choix sont dans `ent-db`. Un choix refusé par une règle
//! bloquante répond **409** avec la liste des écarts (rien n'est écrit) ; un aperçu répond 200.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::structure_enseignements::{
    ApercuFermeture, ComparaisonReprise, DecisionSaisie, EnseignementVue, HistoLigne, Incoherence,
    Modification, ResultatModification,
};
use ent_db::structure_offre::offre::Violation;
use ent_db::structure_offre::{
    IncompatibiliteSaisie, IncompatibiliteVue, MatiereDetail, MatiereModif, MatiereSaisie,
    OffreDetail, OffreModif, OffreSaisie, PrerequisSaisie, RegleSaisie, RegleVue,
};
use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/structure/matieres", get(matieres).post(matiere_creer))
        // Le fichier (5 Mo au plus) voyage en base64 : la limite de corps par défaut (2 Mo) le refusait avant lecture.
        .route("/structure/matieres/importer", post(matieres_importer).layer(axum::extract::DefaultBodyLimit::max(7_000_000)))
        .route("/structure/matieres/{id}", put(matiere_modifier))
        .route("/structure/matieres/{id}/archiver", post(matiere_archiver))
        .route(
            "/structure/matieres/{id}/fusionner",
            post(matiere_fusionner),
        )
        .route("/structure/matieres/fusions", get(matiere_fusions))
        .route(
            "/structure/matieres/fusions/{id}/annuler",
            post(matiere_defusionner),
        )
        .route(
            "/structure/matieres/{id}/desarchiver",
            post(matiere_desarchiver),
        )
        .route("/structure/offres", get(offres).post(offre_creer))
        .route("/structure/offres/{id}", get(offre).put(offre_modifier))
        .route("/structure/offres/{id}/fermer", post(offre_fermer))
        .route("/structure/offres/{id}/rouvrir", post(offre_rouvrir))
        .route(
            "/structure/offres/{id}/groupes",
            post(offre_groupe_associer),
        )
        .route(
            "/structure/offres/{id}/groupes/{groupe_id}",
            delete(offre_groupe_dissocier),
        )
        .route("/structure/offres/{id}/prerequis", post(prerequis_ajouter))
        .route("/structure/prerequis/{id}", delete(prerequis_retirer))
        .route(
            "/structure/regles-choix",
            get(regles_choix).post(regle_creer),
        )
        .route(
            "/structure/regles-choix/{id}/archiver",
            post(regle_archiver),
        )
        .route(
            "/structure/incompatibilites",
            get(incompatibilites).post(incompatibilite_declarer),
        )
        .route(
            "/structure/incompatibilites/{id}/archiver",
            post(incompatibilite_archiver),
        )
        .route(
            "/structure/eleves/{id}/enseignements",
            get(enseignements_eleve).post(enseignements_modifier),
        )
        .route(
            "/structure/eleves/{id}/enseignements/controle",
            get(enseignements_controle),
        )
        .route(
            "/structure/enseignements/{id}/historique",
            get(enseignement_historique),
        )
        .route(
            "/structure/enseignements/{id}/decision",
            post(enseignement_decider),
        )
        .route(
            "/structure/enseignements-incoherences",
            get(enseignements_incoherences),
        )
        .route(
            "/structure/enseignements-reprise",
            get(enseignements_reprise),
        )
}

// ───── Matières ─────

#[derive(Debug, Deserialize)]
struct MatieresQuery {
    #[serde(default)]
    archivees: bool,
}

async fn matieres(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<MatieresQuery>,
) -> Res<Json<Vec<MatiereDetail>>> {
    Ok(Json(
        s.ent
            .structure_matieres(&acteur(&session), q.archivees)
            .await
            .map_err(map_db)?,
    ))
}

async fn matiere_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<MatiereSaisie>,
) -> Res<(StatusCode, Json<MatiereDetail>)> {
    let m = s
        .ent
        .structure_matiere_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(m)))
}

async fn matiere_modifier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<MatiereModif>,
) -> Res<Json<MatiereDetail>> {
    Ok(Json(
        s.ent
            .structure_matiere_modifier(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn matiere_archiver(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<MatiereDetail>> {
    Ok(Json(
        s.ent
            .structure_matiere_archiver(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn matiere_fusionner(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ent_types::structure_offre::FusionnerMatiereDto>,
) -> Res<Json<ent_types::structure_offre::RapportFusionDto>> {
    Ok(Json(
        s.ent
            .structure_matiere_fusionner(&acteur(&session), id, b.cible_id, b.apercu)
            .await
            .map_err(map_db)?,
    ))
}

async fn matieres_importer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<ent_types::structure_offre::ImporterMatieresDto>,
) -> Res<Json<ent_types::structure_offre::RapportImportMatieresDto>> {
    Ok(Json(
        s.ent
            .structure_matieres_importer(&acteur(&session), &b)
            .await
            .map_err(map_db)?,
    ))
}

async fn matiere_fusions(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<ent_types::structure_offre::FusionDto>>> {
    Ok(Json(
        s.ent
            .structure_matiere_fusions(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn matiere_defusionner(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ent_types::structure_offre::DefusionDto>> {
    let (rendues, changees) = s
        .ent
        .structure_matiere_defusionner(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(Json(ent_types::structure_offre::DefusionDto {
        rendues,
        changees,
    }))
}

async fn matiere_desarchiver(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<MatiereDetail>> {
    Ok(Json(
        s.ent
            .structure_matiere_desarchiver(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

// ───── Offre ─────

#[derive(Debug, Deserialize)]
struct AnneeQuery {
    annee_id: Option<Uuid>,
}

async fn offres(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<Json<Vec<OffreDetail>>> {
    Ok(Json(
        s.ent
            .structure_offres(&acteur(&session), q.annee_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn offre(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<OffreDetail>> {
    Ok(Json(
        s.ent
            .structure_offre(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn offre_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<OffreSaisie>,
) -> Res<(StatusCode, Json<OffreDetail>)> {
    let o = s
        .ent
        .structure_offre_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(o)))
}

async fn offre_modifier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<OffreModif>,
) -> Res<Json<OffreDetail>> {
    Ok(Json(
        s.ent
            .structure_offre_modifier(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct FermetureBody {
    motif: String,
    effet: Option<NaiveDate>,
    /// Sans `confirmer`, aperçu seulement (qui est touché), rien n'est écrit.
    #[serde(default)]
    confirmer: bool,
}

async fn offre_fermer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<FermetureBody>,
) -> Res<Json<ApercuFermeture>> {
    Ok(Json(
        s.ent
            .structure_offre_fermer(&acteur(&session), id, &b.motif, b.effet, b.confirmer)
            .await
            .map_err(map_db)?,
    ))
}

async fn offre_rouvrir(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<OffreDetail>> {
    Ok(Json(
        s.ent
            .structure_offre_rouvrir(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct GroupeBody {
    groupe_id: Uuid,
}

async fn offre_groupe_associer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<GroupeBody>,
) -> Res<Json<OffreDetail>> {
    Ok(Json(
        s.ent
            .structure_offre_groupe_associer(&acteur(&session), id, b.groupe_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn offre_groupe_dissocier(
    State(s): State<AppState>,
    session: EntSession,
    Path((id, groupe_id)): Path<(Uuid, Uuid)>,
) -> Res<Json<OffreDetail>> {
    Ok(Json(
        s.ent
            .structure_offre_groupe_dissocier(&acteur(&session), id, groupe_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn prerequis_ajouter(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PrerequisSaisie>,
) -> Res<Json<OffreDetail>> {
    Ok(Json(
        s.ent
            .structure_prerequis_ajouter(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn prerequis_retirer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .structure_prerequis_retirer(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

// ───── Règles de choix et incompatibilités ─────

#[derive(Debug, Deserialize)]
struct AnneeRequise {
    annee_id: Uuid,
}

async fn regles_choix(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<AnneeRequise>,
) -> Res<Json<Vec<RegleVue>>> {
    Ok(Json(
        s.ent
            .structure_regles_choix(&acteur(&session), q.annee_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn regle_creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<RegleSaisie>,
) -> Res<(StatusCode, Json<RegleVue>)> {
    let r = s
        .ent
        .structure_regle_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

async fn regle_archiver(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .structure_regle_archiver(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn incompatibilites(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<AnneeRequise>,
) -> Res<Json<Vec<IncompatibiliteVue>>> {
    Ok(Json(
        s.ent
            .structure_incompatibilites(&acteur(&session), q.annee_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn incompatibilite_declarer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<IncompatibiliteSaisie>,
) -> Res<(StatusCode, Json<IncompatibiliteVue>)> {
    let v = s
        .ent
        .structure_incompatibilite_declarer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn incompatibilite_archiver(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .structure_incompatibilite_archiver(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

// ───── Enseignements suivis ─────

#[derive(Debug, Deserialize)]
struct EnseignementsQuery {
    annee_id: Option<Uuid>,
    /// Seulement les enseignements suivis ou en attente (sans l'historique quitté, refusé, retiré).
    #[serde(default)]
    actifs: bool,
}

async fn enseignements_eleve(
    State(s): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
    Query(q): Query<EnseignementsQuery>,
) -> Res<Json<Vec<EnseignementVue>>> {
    Ok(Json(
        s.ent
            .structure_enseignements_eleve(&acteur(&session), eleve_id, q.annee_id, q.actifs)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct ModificationBody {
    annee_id: Uuid,
    #[serde(flatten)]
    modification: Modification,
}

async fn enseignements_modifier(
    State(s): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
    Json(b): Json<ModificationBody>,
) -> Result<Json<ResultatModification>, (StatusCode, Json<Value>)> {
    let r = s
        .ent
        .structure_enseignements_modifier(&acteur(&session), eleve_id, b.annee_id, b.modification)
        .await
        .map_err(|e| {
            let (st, msg) = map_db(e);
            (st, Json(serde_json::json!({ "erreur": msg })))
        })?;
    if r.ecrit || r.apercu {
        Ok(Json(r))
    } else {
        // Règle bloquante : rien n'est écrit ; la liste des écarts accompagne le refus.
        Err((
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "erreur": "choix refusé par une règle de l'offre",
                "violations": r.violations,
                "enseignements": r.enseignements,
            })),
        ))
    }
}

#[derive(Debug, Deserialize)]
struct ControleQuery {
    annee_id: Uuid,
}

async fn enseignements_controle(
    State(s): State<AppState>,
    session: EntSession,
    Path(eleve_id): Path<Uuid>,
    Query(q): Query<ControleQuery>,
) -> Res<Json<Vec<Violation>>> {
    Ok(Json(
        s.ent
            .structure_enseignements_controle_regles(&acteur(&session), q.annee_id, eleve_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn enseignement_historique(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<HistoLigne>>> {
    Ok(Json(
        s.ent
            .structure_enseignement_historique(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn enseignement_decider(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DecisionSaisie>,
) -> Res<Json<EnseignementVue>> {
    Ok(Json(
        s.ent
            .structure_enseignement_decider(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct IncoherencesQuery {
    annee_id: Uuid,
    jour: Option<NaiveDate>,
}

async fn enseignements_incoherences(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<IncoherencesQuery>,
) -> Res<Json<Vec<Incoherence>>> {
    Ok(Json(
        s.ent
            .structure_enseignements_incoherences(&acteur(&session), q.annee_id, q.jour)
            .await
            .map_err(map_db)?,
    ))
}

async fn enseignements_reprise(
    State(s): State<AppState>,
    session: EntSession,
) -> Res<Json<ComparaisonReprise>> {
    Ok(Json(
        s.ent
            .structure_enseignements_comparaison_reprise(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

#[cfg(test)]
mod tests_alignement_web {
    //! Garde : le JSON du serveur se lit avec les types partagés du frontend (`ent-types::structure_offre`),
    //! et le corps envoyé par le frontend se lit avec les types du serveur.
    use super::*;
    use chrono::Utc;
    use ent_types::structure_offre as dto;

    #[test]
    fn matiere_du_serveur_lisible_par_le_frontend() {
        let m = MatiereDetail {
            id: Uuid::nil(),
            code: "FR".into(),
            libelle: "Français".into(),
            libelle_court: Some("Fr".into()),
            couleur: Some("#2F6FED".into()),
            famille: Some("Lettres".into()),
            parent_id: None,
            code_national: Some("100100".into()),
            source_nomenclature: None,
            archivee_le: Some(Utc::now()),
        };
        let lu: dto::MatiereDto =
            serde_json::from_value(serde_json::to_value(&m).unwrap()).unwrap();
        assert_eq!(lu.code, "FR");
        assert_eq!(lu.famille.as_deref(), Some("Lettres"));
        assert!(lu.archivee_le.is_some());
    }

    #[test]
    fn corps_du_frontend_lisibles_par_le_serveur() {
        let s = dto::MatiereSaisieDto {
            code: "FR".into(),
            libelle: "Français".into(),
            libelle_court: None,
            couleur: None,
            famille: Some("Lettres".into()),
            code_national: None,
        };
        let lu: MatiereSaisie = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
        assert_eq!(lu.famille.as_deref(), Some("Lettres"));
        let modif = dto::MatiereModifDto {
            famille: Some(String::new()),
            ..Default::default()
        };
        let lu: MatiereModif =
            serde_json::from_value(serde_json::to_value(&modif).unwrap()).unwrap();
        assert_eq!(lu.famille.as_deref(), Some(""), "chaîne vide = effacer");
        assert!(lu.libelle.is_none(), "champ absent = inchangé");
        let f = dto::FermetureOffreDto {
            motif: "Plus d'enseignant".into(),
            effet: None,
            confirmer: false,
        };
        let lu: FermetureBody = serde_json::from_value(serde_json::to_value(&f).unwrap()).unwrap();
        assert!(!lu.confirmer && lu.effet.is_none());
    }

    #[test]
    fn listes_fermees_du_frontend_alignees_sur_le_serveur() {
        // Le modèle d'écran (`ent-web-app`) recopie ces listes pour les libellés : elles doivent rester identiques.
        let attendu_modalites = [
            "commun",
            "langue_1",
            "langue_2",
            "langue_3",
            "option_obligatoire",
            "option_facultative",
            "specialite",
            "dispositif",
            "accompagnement",
            "autre",
        ];
        assert_eq!(ent_db::structure_offre::MODALITES, attendu_modalites);
        assert_eq!(
            ent_db::structure_offre::ADMISSIONS,
            ["libre", "sur_avis", "sur_test", "sur_dossier"]
        );
        assert_eq!(ent_db::structure_offre::PUBLICS, ["classe", "groupe"]);
    }

    #[test]
    fn apercu_de_fermeture_lisible_sans_liste_d_eleves() {
        let a = ApercuFermeture {
            offre_id: Uuid::nil(),
            ferme: false,
            nb_acceptes: 3,
            nb_en_attente: 1,
            eleve_ids: vec![Uuid::nil()],
        };
        let json = serde_json::to_value(&a).unwrap();
        let lu: dto::ApercuFermetureDto = serde_json::from_value(json).unwrap();
        assert_eq!((lu.nb_acceptes, lu.nb_en_attente, lu.ferme), (3, 1, false));
    }
}

#[cfg(test)]
mod tests_alignement_enseignements_web {
    //! Garde : le JSON des enseignements suivis se lit avec les types partagés du frontend
    //! (`ent-types::structure_enseignements`), et les corps du frontend se lisent avec les types du serveur.
    use super::*;
    use chrono::Utc;
    use ent_types::structure_enseignements as dto;

    fn d(m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, j).unwrap()
    }

    fn vue() -> EnseignementVue {
        EnseignementVue {
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            offre_id: Uuid::nil(),
            offre_code: "LATIN".into(),
            offre_libelle: "Latin".into(),
            matiere_id: None,
            modalite: "option_facultative".into(),
            etat: "quitte".into(),
            choisi_le: d(9, 1),
            debut_le: Some(d(9, 8)),
            quitte_le: Some(d(1, 15)),
            fin_nature: Some("abandon_fin_premiere".into()),
            motif: None,
            avis: Some("favorable".into()),
            source: "reprise_option".into(),
        }
    }

    #[test]
    fn enseignement_du_serveur_lisible_par_le_frontend() {
        let lu: dto::EnseignementEleveDto =
            serde_json::from_value(serde_json::to_value(vue()).unwrap()).unwrap();
        assert_eq!(lu.etat, "quitte");
        assert_eq!(lu.fin_nature.as_deref(), Some("abandon_fin_premiere"));
        assert_eq!(lu.avis.as_deref(), Some("favorable"));
        assert!(lu.motif.is_none(), "motif masqué aux non-gestionnaires");
        assert_eq!(lu.quitte_le, Some(d(1, 15)));
    }

    #[test]
    fn resultat_de_modification_lisible_par_le_frontend() {
        let r = ResultatModification {
            ecrit: false,
            apercu: true,
            violations: vec![Violation {
                code: "capacite_atteinte".into(),
                bloquant: true,
                offre_id: Some(Uuid::nil()),
                regle_id: None,
                message: "Capacité atteinte.".into(),
            }],
            enseignements: vec![vue()],
        };
        let lu: dto::ResultatModificationDto =
            serde_json::from_value(serde_json::to_value(&r).unwrap()).unwrap();
        assert!(lu.apercu && !lu.ecrit);
        assert_eq!(lu.violations[0].code, "capacite_atteinte");
        assert!(lu.violations[0].bloquant && lu.violations[0].regle_id.is_none());
        assert_eq!(lu.enseignements.len(), 1);
    }

    #[test]
    fn historique_incoherences_et_reprise_lisibles_par_le_frontend() {
        let h = HistoLigne {
            de_etat: Some("choisi".into()),
            vers_etat: "accepte".into(),
            effet_le: Some(d(9, 8)),
            fin_nature: None,
            motif: Some("Dossier complet".into()),
            le: Utc::now(),
        };
        let lu: dto::HistoEnseignementDto =
            serde_json::from_value(serde_json::to_value(&h).unwrap()).unwrap();
        assert_eq!(lu.de_etat.as_deref(), Some("choisi"));
        assert_eq!(lu.vers_etat, "accepte");
        let i = Incoherence {
            cause: "groupe_sans_choix".into(),
            eleve_id: Some(Uuid::nil()),
            offre_id: Uuid::nil(),
            enseignement_id: None,
            nb_groupes: 2,
        };
        let lu: dto::IncoherenceEnseignementDto =
            serde_json::from_value(serde_json::to_value(&i).unwrap()).unwrap();
        assert_eq!((lu.cause.as_str(), lu.nb_groupes), ("groupe_sans_choix", 2));
        let c = ComparaisonReprise {
            heritees: 10,
            reprises: 8,
            a_traiter: 2,
        };
        let lu: dto::ComparaisonRepriseDto =
            serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
        assert_eq!((lu.heritees, lu.reprises, lu.a_traiter), (10, 8, 2));
    }

    #[test]
    fn corps_du_frontend_lisibles_par_le_serveur() {
        let m = dto::ModificationEnseignementsDto {
            annee_id: Uuid::nil(),
            ajouter: vec![dto::AjoutEnseignementDto {
                offre_id: Uuid::nil(),
                forcer_capacite: true,
            }],
            quitter: vec![dto::SortieEnseignementDto {
                offre_id: Uuid::nil(),
                fin_nature: "depart".into(),
                motif: "Déménagement".into(),
            }],
            effet: Some(d(10, 1)),
            exiger_complet: false,
            apercu: true,
        };
        let lu: ModificationBody =
            serde_json::from_value(serde_json::to_value(&m).unwrap()).unwrap();
        assert_eq!(lu.annee_id, Uuid::nil());
        assert!(lu.modification.apercu && !lu.modification.exiger_complet);
        assert!(lu.modification.ajouter[0].forcer_capacite);
        assert_eq!(lu.modification.quitter[0].fin_nature, "depart");
        assert_eq!(lu.modification.effet, Some(d(10, 1)));
        let dec = dto::DecisionEnseignementDto {
            decision: "accepter".into(),
            avis: Some("favorable".into()),
            effet: None,
            motif: None,
            forcer_capacite: false,
        };
        let lu: DecisionSaisie =
            serde_json::from_value(serde_json::to_value(&dec).unwrap()).unwrap();
        assert_eq!(lu.decision, "accepter");
        assert_eq!(lu.avis.as_deref(), Some("favorable"));
    }
}

#[cfg(test)]
mod tests_alignement_offre_gestion_web {
    //! Garde : les corps de création et de modification des offres, des prérequis, des règles de choix et des
    //! incompatibilités écrits par le frontend (`ent-types::structure_offre`) se lisent avec les types du serveur,
    //! et les vues du serveur se lisent avec ceux du frontend.
    use super::*;
    use ent_types::structure_offre as dto;

    #[test]
    fn creation_d_offre_du_frontend_lisible_par_le_serveur() {
        let corps = dto::OffreSaisieDto {
            annee_id: Uuid::nil(),
            code: "LATIN".into(),
            libelle: "Latin".into(),
            matiere_id: None,
            modalite: "option_facultative".into(),
            code_modalite_election: Some("LAT".into()),
            admission: Some("sur_avis".into()),
            hors_contrat: true,
            capacite: Some(24),
            ouvert_aux_voeux: true,
            public_type: Some("groupe".into()),
            date_limite_choix: NaiveDate::from_ymd_opt(2026, 6, 15),
            ordre: Some(3),
            niveau_ids: vec![Uuid::nil()],
            mef_ids: vec![],
        };
        let lu: OffreSaisie =
            serde_json::from_value(serde_json::to_value(&corps).unwrap()).unwrap();
        assert_eq!(lu.code, "LATIN");
        assert_eq!(lu.admission.as_deref(), Some("sur_avis"));
        assert_eq!(lu.capacite, Some(24));
        assert!(lu.hors_contrat && lu.ouvert_aux_voeux);
        assert_eq!(lu.niveau_ids.len(), 1);
        assert_eq!(lu.ordre, Some(3));
    }

    #[test]
    fn modification_d_offre_n_envoie_que_ce_qui_change() {
        let vide = serde_json::to_value(dto::OffreModifDto::default()).unwrap();
        assert_eq!(vide, serde_json::json!({}));
        let corps = dto::OffreModifDto {
            libelle: Some("Latin renforcé".into()),
            retirer_capacite: true,
            niveau_ids: Some(vec![Uuid::nil()]),
            ..Default::default()
        };
        let lu: OffreModif = serde_json::from_value(serde_json::to_value(&corps).unwrap()).unwrap();
        assert_eq!(lu.libelle.as_deref(), Some("Latin renforcé"));
        assert!(lu.retirer_capacite && lu.capacite.is_none());
        assert_eq!(lu.niveau_ids.map(|n| n.len()), Some(1));
        assert!(lu.mef_ids.is_none() && lu.modalite.is_none());
    }

    #[test]
    fn prerequis_regle_et_incompatibilite_du_frontend_lisibles_par_le_serveur() {
        let p = dto::PrerequisSaisieDto {
            r#type: "offre_meme_annee".into(),
            prerequis_offre_id: Some(Uuid::nil()),
            prerequis_matiere_id: None,
            bloquant: false,
        };
        let lu: PrerequisSaisie =
            serde_json::from_value(serde_json::to_value(&p).unwrap()).unwrap();
        assert_eq!(lu.r#type, "offre_meme_annee");
        assert!(!lu.bloquant && lu.prerequis_offre_id.is_some());

        let r = dto::RegleChoixSaisieDto {
            annee_id: Uuid::nil(),
            niveau_id: Some(Uuid::nil()),
            mef_id: None,
            libelle: "Langue 2".into(),
            offre_ids: vec![Uuid::nil()],
            min: 1,
            max: Some(1),
            bloquant: true,
        };
        let lu: RegleSaisie = serde_json::from_value(serde_json::to_value(&r).unwrap()).unwrap();
        assert_eq!((lu.min, lu.max), (1, Some(1)));
        assert!(lu.mef_id.is_none() && lu.bloquant);

        let i = dto::IncompatibiliteSaisieDto {
            offre_a: Uuid::nil(),
            offre_b: Uuid::max(),
            motif: Some("Même plage horaire".into()),
            bloquant: false,
        };
        let lu: IncompatibiliteSaisie =
            serde_json::from_value(serde_json::to_value(&i).unwrap()).unwrap();
        assert_eq!(lu.offre_b, Uuid::max());
        assert!(!lu.bloquant);
    }

    #[test]
    fn regle_et_incompatibilite_du_serveur_lisibles_par_le_frontend() {
        let v = RegleVue {
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            niveau_id: None,
            mef_id: Some(Uuid::nil()),
            libelle: "Langue 2".into(),
            offre_ids: vec![Uuid::nil()],
            min: 1,
            max: None,
            bloquant: true,
            archivee_le: None,
        };
        let lu: dto::RegleChoixDto =
            serde_json::from_value(serde_json::to_value(&v).unwrap()).unwrap();
        assert_eq!(lu.offre_ids.len(), 1);
        assert!(lu.max.is_none() && lu.niveau_id.is_none() && lu.archivee_le.is_none());

        let v = IncompatibiliteVue {
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            offre_a: Uuid::nil(),
            offre_b: Uuid::max(),
            motif: None,
            bloquant: true,
            archivee_le: Some(chrono::Utc::now()),
        };
        let lu: dto::IncompatibiliteDto =
            serde_json::from_value(serde_json::to_value(&v).unwrap()).unwrap();
        assert!(lu.archivee_le.is_some() && lu.motif.is_none());
    }
}
