//! Routes `/structure/*` du socle 5, lot S7 : périodisations (trimestres, semestres, périodes
//! libres, assignées à des niveaux, MEF, classes) et grille horaire versionnée.
//!
//! Aucune règle ici : droits (`referentiel.lire` / `referentiel.gerer` ; modifier une période
//! commencée et définir la coupure des demi-journées : direction et administrateur), cloisonnement
//! (établissement de la session, jamais du corps), validations et résolution sont dans `ent-db`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::{NaiveDate, NaiveTime};
use ent_db::structure_grilles::structure::GrilleResolue;
use ent_db::structure_grilles::{GrilleModif, GrilleSaisie, GrilleVue};
use ent_db::structure_periodes::{
    CibleSaisie, ControlePeriodisation, ModelePeriodes, PeriodeModif, PeriodeS7Saisie, PeriodeVue,
    PeriodisationSaisie, PeriodisationVue,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            "/structure/annees/{annee_id}/periodisations",
            get(periodisations).post(periodisation_creer),
        )
        .route(
            "/structure/annees/{annee_id}/periodisations/modeles",
            get(periodisation_modeles),
        )
        .route(
            "/structure/annees/{annee_id}/periodisations/controle",
            get(periodisation_controle),
        )
        .route("/structure/periodisations/{id}", get(periodisation))
        .route(
            "/structure/periodisations/{id}/periodes",
            put(periodisation_periodes),
        )
        .route(
            "/structure/periodisations/{id}/cibles",
            put(periodisation_cibles),
        )
        .route(
            "/structure/periodisations/{id}/archiver",
            post(periodisation_archiver),
        )
        .route("/structure/periodes/{id}", put(periode_modifier))
        .route("/structure/classes/{id}/periodes", get(classe_periodes))
        .route("/structure/grilles", get(grilles).post(grille_versionner))
        .route(
            "/structure/grilles/{id}",
            get(grille).put(grille_remplacer).delete(grille_supprimer),
        )
        .route("/structure/grilles/{code}/coupure", post(grille_coupure))
        .route("/structure/grille", get(grille_a_la_date))
}

// ───── Périodisations ─────

#[derive(Debug, Deserialize)]
struct ArchiveesQuery {
    #[serde(default)]
    archivees: bool,
}

async fn periodisations(
    State(s): State<AppState>,
    session: EntSession,
    Path(annee_id): Path<Uuid>,
    Query(q): Query<ArchiveesQuery>,
) -> Res<Json<Vec<PeriodisationVue>>> {
    Ok(Json(
        s.ent
            .structure_periodisations(&acteur(&session), annee_id, q.archivees)
            .await
            .map_err(map_db)?,
    ))
}

async fn periodisation_creer(
    State(s): State<AppState>,
    session: EntSession,
    Path(annee_id): Path<Uuid>,
    Json(b): Json<PeriodisationSaisie>,
) -> Res<(StatusCode, Json<PeriodisationVue>)> {
    let v = s
        .ent
        .structure_periodisation_creer(&acteur(&session), annee_id, b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn periodisation_modeles(
    State(s): State<AppState>,
    session: EntSession,
    Path(annee_id): Path<Uuid>,
) -> Res<Json<Vec<ModelePeriodes>>> {
    Ok(Json(
        s.ent
            .structure_periodisation_modeles(&acteur(&session), annee_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn periodisation_controle(
    State(s): State<AppState>,
    session: EntSession,
    Path(annee_id): Path<Uuid>,
) -> Res<Json<ControlePeriodisation>> {
    Ok(Json(
        s.ent
            .structure_periodisation_controle(&acteur(&session), annee_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn periodisation(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PeriodisationVue>> {
    Ok(Json(
        s.ent
            .structure_periodisation(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn periodisation_periodes(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Vec<PeriodeS7Saisie>>,
) -> Res<Json<PeriodisationVue>> {
    Ok(Json(
        s.ent
            .structure_periodisation_remplacer_periodes(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn periodisation_cibles(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Vec<CibleSaisie>>,
) -> Res<Json<PeriodisationVue>> {
    Ok(Json(
        s.ent
            .structure_periodisation_assigner(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn periodisation_archiver(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PeriodisationVue>> {
    Ok(Json(
        s.ent
            .structure_periodisation_archiver(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn periode_modifier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PeriodeModif>,
) -> Res<Json<PeriodisationVue>> {
    Ok(Json(
        s.ent
            .structure_periode_modifier(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn classe_periodes(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<PeriodeVue>>> {
    Ok(Json(
        s.ent
            .structure_periodes_de_classe(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

// ───── Grilles ─────

async fn grilles(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<GrilleVue>>> {
    Ok(Json(
        s.ent
            .structure_grilles(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn grille_versionner(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<GrilleSaisie>,
) -> Res<(StatusCode, Json<GrilleVue>)> {
    let v = s
        .ent
        .structure_grille_versionner(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(v)))
}

async fn grille(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<GrilleVue>> {
    Ok(Json(
        s.ent
            .structure_grille(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn grille_remplacer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<GrilleModif>,
) -> Res<Json<GrilleVue>> {
    Ok(Json(
        s.ent
            .structure_grille_remplacer(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

async fn grille_supprimer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .structure_grille_supprimer(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize)]
struct CoupureBody {
    a_partir_du: NaiveDate,
    coupure: NaiveTime,
    #[serde(default)]
    motif: Option<String>,
}

async fn grille_coupure(
    State(s): State<AppState>,
    session: EntSession,
    Path(code): Path<String>,
    Json(b): Json<CoupureBody>,
) -> Res<Json<GrilleVue>> {
    Ok(Json(
        s.ent
            .structure_grille_coupure(
                &acteur(&session),
                &code,
                b.a_partir_du,
                b.coupure,
                b.motif.as_deref(),
            )
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct GrilleQuery {
    date: NaiveDate,
    #[serde(default)]
    site_id: Option<Uuid>,
    #[serde(default)]
    niveau_id: Option<Uuid>,
}

async fn grille_a_la_date(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<GrilleQuery>,
) -> Res<Json<Option<GrilleResolue>>> {
    Ok(Json(
        s.ent
            .structure_grille_a_la_date(&acteur(&session), q.date, q.site_id, q.niveau_id)
            .await
            .map_err(map_db)?,
    ))
}

#[cfg(test)]
mod tests_alignement_web {
    //! Garde : le JSON du serveur se lit avec les types partagés du frontend (`ent-types::structure_periodes`),
    //! et le corps envoyé par le frontend se lit avec les types du serveur.
    use super::*;
    use ent_db::structure_grilles::{CibleGrilleVue, CreneauVue};
    use ent_db::structure_periodes::{CibleVue, ClasseSansPeriodisation, PeriodisationIncomplete};
    use ent_types::structure_periodes as dto;

    fn d(m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, j).unwrap()
    }

    fn t(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn periodisation_du_serveur_lisible_par_le_frontend() {
        let v = PeriodisationVue {
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            code: "TRI".into(),
            libelle: "Trimestres".into(),
            usage: "evaluation".into(),
            origine: "manuelle".into(),
            archivee: false,
            cibles: vec![CibleVue {
                id: Uuid::nil(),
                niveau_id: None,
                mef_id: None,
                classe_id: None,
                defaut: true,
            }],
            periodes: vec![PeriodeVue {
                id: Uuid::nil(),
                periodisation_id: Uuid::nil(),
                code: "T1".into(),
                libelle: "Trimestre 1".into(),
                kind: "trimestre".into(),
                ordre: 1,
                date_debut: d(9, 1),
                date_fin: d(11, 30),
                date_arret_notes: Some(d(11, 20)),
                date_conseil: None,
            }],
        };
        let lu: dto::PeriodisationDto =
            serde_json::from_value(serde_json::to_value(&v).unwrap()).unwrap();
        assert!(lu.cibles[0].defaut);
        assert_eq!(lu.periodes[0].date_arret_notes, Some(d(11, 20)));
        assert!(lu.periodes[0].date_conseil.is_none());
    }

    #[test]
    fn controle_du_serveur_lisible_par_le_frontend() {
        let c = ControlePeriodisation {
            annee_id: Uuid::nil(),
            classes_sans_periodisation: vec![ClasseSansPeriodisation {
                classe_id: Uuid::nil(),
                code: "6A".into(),
            }],
            periodisations_incompletes: vec![PeriodisationIncomplete {
                periodisation_id: Uuid::nil(),
                code: "SEM".into(),
                raison: "trou".into(),
            }],
            periodisations_sans_cible: vec![Uuid::nil()],
            ok: false,
        };
        let lu: dto::ControlePeriodisationDto =
            serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
        assert!(!lu.ok);
        assert_eq!(lu.classes_sans_periodisation[0].code, "6A");
        assert_eq!(lu.periodisations_incompletes[0].raison, "trou");
        assert_eq!(lu.periodisations_sans_cible.len(), 1);
    }

    #[test]
    fn modeles_du_serveur_lisibles_par_le_frontend() {
        let m = ModelePeriodes {
            modele: "trimestres".into(),
            libelle: "Trimestres".into(),
            periodes: vec![PeriodeS7Saisie {
                code: "T1".into(),
                libelle: "Trimestre 1".into(),
                kind: "trimestre".into(),
                date_debut: d(9, 1),
                date_fin: d(11, 30),
                date_arret_notes: None,
                date_conseil: None,
            }],
        };
        let lu: dto::ModelePeriodesDto =
            serde_json::from_value(serde_json::to_value(&m).unwrap()).unwrap();
        assert_eq!(lu.periodes[0].code, "T1");
    }

    #[test]
    fn corps_de_periodisation_lisibles_par_le_serveur() {
        let s = dto::PeriodisationSaisieDto {
            code: "TRI".into(),
            libelle: "Trimestres".into(),
            usage: "evaluation".into(),
            modele: Some("trimestres".into()),
            periodes: None,
            cibles: vec![
                dto::CibleSaisieDto {
                    defaut: true,
                    ..Default::default()
                },
                dto::CibleSaisieDto {
                    niveau_id: Some(Uuid::nil()),
                    ..Default::default()
                },
            ],
        };
        let lu: PeriodisationSaisie =
            serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
        assert_eq!(lu.modele.as_deref(), Some("trimestres"));
        assert!(lu.periodes.is_none());
        assert!(lu.cibles[0].defaut && lu.cibles[1].niveau_id.is_some());
        let periodes = vec![dto::PeriodeSaisieDto {
            code: "T1".into(),
            libelle: "T1".into(),
            kind: "trimestre".into(),
            date_debut: d(9, 1),
            date_fin: d(11, 30),
            date_arret_notes: None,
            date_conseil: None,
        }];
        let lu: Vec<PeriodeS7Saisie> =
            serde_json::from_value(serde_json::to_value(&periodes).unwrap()).unwrap();
        assert_eq!(lu[0].date_fin, d(11, 30));
    }

    #[test]
    fn modification_de_periode_champ_absent_inchange_null_efface() {
        let m = dto::PeriodeModifDto {
            libelle: None,
            date_debut: None,
            date_fin: Some(d(12, 4)),
            date_arret_notes: Some(None),
            date_conseil: Some(Some(d(12, 10))),
            ajuster_voisines: false,
        };
        let lu: PeriodeModif = serde_json::from_value(serde_json::to_value(&m).unwrap()).unwrap();
        assert!(lu.libelle.is_none() && lu.date_debut.is_none());
        assert_eq!(lu.date_fin, Some(d(12, 4)));
        assert_eq!(lu.date_arret_notes, Some(None), "null efface");
        assert_eq!(lu.date_conseil, Some(Some(d(12, 10))));
        assert!(!lu.ajuster_voisines);
    }

    #[test]
    fn grille_du_serveur_lisible_par_le_frontend() {
        let g = GrilleVue {
            id: Uuid::nil(),
            code: "COLLEGE".into(),
            libelle: "Collège".into(),
            valable_du: d(9, 1),
            valable_au: None,
            coupure_demi_journee: t(12, 30),
            motif: Some("rentrée".into()),
            origine: "manuelle".into(),
            commencee: true,
            cibles: vec![CibleGrilleVue {
                id: Uuid::nil(),
                site_id: None,
                niveau_id: None,
                jours: Some(vec![1, 2]),
            }],
            creneaux: vec![CreneauVue {
                id: Uuid::nil(),
                code: "M1".into(),
                libelle: "M1".into(),
                heure_debut: t(8, 0),
                heure_fin: t(8, 55),
                nature: "cours".into(),
                ordre: 1,
            }],
        };
        let lu: dto::GrilleStructureDto =
            serde_json::from_value(serde_json::to_value(&g).unwrap()).unwrap();
        assert!(lu.commencee && lu.valable_au.is_none());
        assert_eq!(lu.coupure_demi_journee, t(12, 30));
        assert_eq!(lu.cibles[0].jours, Some(vec![1, 2]));
        assert_eq!(lu.creneaux[0].heure_fin, t(8, 55));
    }

    #[test]
    fn corps_de_grille_lisibles_par_le_serveur() {
        let creneau = dto::CreneauSaisieDto {
            code: "M1".into(),
            libelle: "M1".into(),
            heure_debut: t(8, 0),
            heure_fin: t(8, 55),
            nature: "cours".into(),
        };
        let s = dto::GrilleSaisieDto {
            code: "COLLEGE".into(),
            libelle: "Collège".into(),
            valable_du: d(9, 1),
            coupure_demi_journee: Some(t(12, 30)),
            motif: None,
            creneaux: vec![creneau.clone()],
            cibles: vec![dto::CibleGrilleDto {
                site_id: None,
                niveau_id: None,
                jours: Some(vec![3]),
            }],
        };
        let lu: GrilleSaisie = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
        assert_eq!(lu.coupure_demi_journee, Some(t(12, 30)));
        assert_eq!(lu.creneaux[0].heure_debut, t(8, 0));
        assert_eq!(lu.cibles[0].jours, Some(vec![3]));
        let m = dto::GrilleModifDto {
            libelle: "Collège".into(),
            coupure_demi_journee: None,
            motif: Some("x".into()),
            creneaux: vec![creneau],
            cibles: vec![],
        };
        let lu: GrilleModif = serde_json::from_value(serde_json::to_value(&m).unwrap()).unwrap();
        assert!(lu.coupure_demi_journee.is_none() && lu.cibles.is_empty());
        let c = dto::CoupureGrilleDto {
            a_partir_du: d(10, 1),
            coupure: t(12, 45),
            motif: None,
        };
        let lu: CoupureBody = serde_json::from_value(serde_json::to_value(&c).unwrap()).unwrap();
        assert_eq!((lu.a_partir_du, lu.coupure), (d(10, 1), t(12, 45)));
    }

    #[test]
    fn listes_fermees_du_frontend_alignees_sur_le_serveur() {
        // Le modèle d'écran (`ent-web-app`) recopie ces listes pour les libellés : elles doivent rester identiques.
        assert_eq!(
            ent_db::structure_grilles::NATURES,
            ["cours", "recreation", "pause_meridienne", "etude"]
        );
        assert_eq!(
            ent_db::structure_periodes::KINDS,
            ["trimestre", "semestre", "periode"]
        );
        assert_eq!(ent_db::structure_periodes::USAGES, ["evaluation", "autre"]);
    }
}
