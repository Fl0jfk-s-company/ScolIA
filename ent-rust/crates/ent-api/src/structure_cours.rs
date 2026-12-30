//! Routes `/structure/cours*` du socle 5, lot S4 : l'objet « cours » (ce qui est enseigné à qui),
//! les postes vacants, la pose d'un service sur un cours et l'état de la reprise.
//!
//! Aucune règle ici : droits (`referentiel.lire` pour la liste, `referentiel.gerer` pour le détail
//! avec les professeurs et pour toute écriture), cloisonnement par l'établissement de la session
//! et validations sont dans `ent-db`. Les membres individuels (inclusions et exclusions) restent
//! sous `/referentiel/cours/{id}/membres` (lot S1) et acceptent désormais l'identifiant du cours.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::structure_cours::{
    CoursDetail, CoursFerme, CoursModif, CoursSaisie, CoursVue, EtatReprise, ServiceDuCours,
};
use ent_db::structure_cours_generation::{
    AlignementMembre, AlignementSaisie, RapportGenerationCours,
};
use ent_db::structure_listes::{LigneListe, ListeFiltre};
use ent_db::structure_reprise::{LigneReprise, RapportReprise};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::referentiel::acteur;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/structure/cours", get(liste).post(creer))
        .route("/structure/cours/vacants", get(vacants))
        .route("/structure/cours/reprise", get(reprise))
        .route("/structure/cours/generer", post(generer))
        .route("/structure/listes", post(liste_eleves))
        .route("/structure/reprise-datee", post(reprise_datee))
        .route(
            "/structure/alignements",
            get(alignements).post(creer_alignement),
        )
        .route(
            "/structure/alignements/{id}",
            axum::routing::delete(supprimer_alignement),
        )
        .route("/structure/cours/{id}", get(detail).put(modifier))
        .route("/structure/cours/{id}/fermer", post(fermer))
        .route("/structure/cours/{id}/services", post(pourvoir))
}

#[derive(Debug, Deserialize)]
struct ListeQuery {
    annee_id: Option<Uuid>,
    classe_id: Option<Uuid>,
    groupe_id: Option<Uuid>,
    #[serde(default)]
    vacants: bool,
    #[serde(default)]
    fermes: bool,
}

async fn liste(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<ListeQuery>,
) -> Res<Json<Vec<CoursVue>>> {
    Ok(Json(
        s.ent
            .structure_cours_liste(
                &acteur(&session),
                q.annee_id,
                q.classe_id,
                q.groupe_id,
                q.vacants,
                q.fermes,
            )
            .await
            .map_err(map_db)?,
    ))
}

async fn vacants(State(s): State<AppState>, session: EntSession) -> Res<Json<Vec<CoursVue>>> {
    Ok(Json(
        s.ent
            .structure_cours_vacants(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn reprise(State(s): State<AppState>, session: EntSession) -> Res<Json<EtatReprise>> {
    Ok(Json(
        s.ent
            .structure_cours_reprise(&acteur(&session))
            .await
            .map_err(map_db)?,
    ))
}

async fn detail(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<CoursDetail>> {
    Ok(Json(
        s.ent
            .structure_cours_detail(&acteur(&session), id)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<CoursSaisie>,
) -> Res<(StatusCode, Json<CoursVue>)> {
    let c = s
        .ent
        .structure_cours_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(c)))
}

async fn modifier(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<CoursModif>,
) -> Res<Json<CoursVue>> {
    Ok(Json(
        s.ent
            .structure_cours_modifier(&acteur(&session), id, b)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct FermerBody {
    a_la_date: NaiveDate,
}

async fn fermer(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<FermerBody>,
) -> Res<Json<CoursFerme>> {
    Ok(Json(
        s.ent
            .structure_cours_fermer(&acteur(&session), id, b.a_la_date)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct PourvoirBody {
    prof_user_id: Uuid,
    #[serde(default)]
    professeur_principal: bool,
}

async fn pourvoir(
    State(s): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<PourvoirBody>,
) -> Res<(StatusCode, Json<ServiceDuCours>)> {
    let r = s
        .ent
        .structure_cours_pourvoir(
            &acteur(&session),
            id,
            b.prof_user_id,
            b.professeur_principal,
        )
        .await
        .map_err(map_db)?;
    Ok((StatusCode::CREATED, Json(r)))
}

#[derive(Debug, Deserialize)]
struct GenererBody {
    annee_id: Uuid,
    #[serde(default)]
    apercu: bool,
}

async fn generer(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<GenererBody>,
) -> Res<Json<RapportGenerationCours>> {
    Ok(Json(
        s.ent
            .structure_cours_generer(&acteur(&session), b.annee_id, b.apercu)
            .await
            .map_err(map_db)?,
    ))
}

#[derive(Debug, Deserialize)]
struct AnneeQuery {
    annee_id: Uuid,
}

async fn alignements(
    State(s): State<AppState>,
    session: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<Json<Vec<AlignementMembre>>> {
    Ok(Json(
        s.ent
            .structure_alignements(&acteur(&session), q.annee_id)
            .await
            .map_err(map_db)?,
    ))
}

async fn creer_alignement(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<AlignementSaisie>,
) -> Res<StatusCode> {
    s.ent
        .structure_alignement_creer(&acteur(&session), b)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn supprimer_alignement(
    State(s): State<AppState>,
    session: EntSession,
    axum::extract::Path(id): axum::extract::Path<Uuid>,
) -> Res<StatusCode> {
    s.ent
        .structure_alignement_supprimer(&acteur(&session), id)
        .await
        .map_err(map_db)?;
    Ok(StatusCode::NO_CONTENT)
}

async fn liste_eleves(
    State(s): State<AppState>,
    session: EntSession,
    Json(f): Json<ListeFiltre>,
) -> Res<(
    [(axum::http::HeaderName, &'static str); 1],
    Json<Vec<LigneListe>>,
)> {
    let l = s
        .ent
        .structure_liste_eleves(&acteur(&session), &f)
        .await
        .map_err(map_db)?;
    Ok(([(axum::http::header::CACHE_CONTROL, "no-store")], Json(l)))
}

#[derive(Debug, Deserialize)]
struct RepriseBody {
    annee_id: Uuid,
    lignes: Vec<LigneReprise>,
    #[serde(default)]
    apercu: bool,
}

async fn reprise_datee(
    State(s): State<AppState>,
    session: EntSession,
    Json(b): Json<RepriseBody>,
) -> Res<Json<RapportReprise>> {
    Ok(Json(
        s.ent
            .structure_reprise_datee(&acteur(&session), b.annee_id, &b.lignes, b.apercu)
            .await
            .map_err(map_db)?,
    ))
}

#[cfg(test)]
mod tests_alignement_web {
    //! Garde : le JSON du serveur se lit avec les types partagés du frontend, et les corps du frontend se lisent
    //! avec ceux du serveur.
    use super::*;
    use ent_types::structure_cours as dto;

    fn cours() -> CoursVue {
        CoursVue {
            id: Uuid::nil(),
            annee_id: Uuid::nil(),
            libelle: "Mathématiques".into(),
            matiere_id: None,
            offre_id: None,
            classe_id: Some(Uuid::nil()),
            groupe_id: None,
            cible_code: "6A".into(),
            heures_hebdo: Some(4.5),
            semaines: None,
            ouvert_le: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            ferme_le: None,
            source: "saisie".into(),
            a_verifier: false,
            nb_services: 1,
            vacant: false,
        }
    }

    #[test]
    fn cours_et_detail_du_serveur_lisibles_par_le_frontend() {
        let d = CoursDetail {
            cours: cours(),
            services: vec![ServiceDuCours {
                service_id: Uuid::nil(),
                prof_user_id: Uuid::nil(),
                professeur_principal: true,
            }],
        };
        let lu: dto::CoursDetailDto =
            serde_json::from_value(serde_json::to_value(&d).unwrap()).unwrap();
        assert_eq!(lu.cours.cible_code, "6A");
        assert_eq!(lu.cours.heures_hebdo, Some(4.5));
        assert!(lu.services[0].professeur_principal);
        let f = CoursFerme {
            cours: cours(),
            creneaux_touches: 2,
        };
        let lu: dto::CoursFermeDto =
            serde_json::from_value(serde_json::to_value(&f).unwrap()).unwrap();
        assert_eq!(lu.creneaux_touches, 2);
    }

    #[test]
    fn reprise_du_serveur_lisible_par_le_frontend() {
        let r = EtatReprise {
            cours_vacants: 3,
            ..Default::default()
        };
        let lu: dto::EtatRepriseDto =
            serde_json::from_value(serde_json::to_value(&r).unwrap()).unwrap();
        assert_eq!(lu.cours_vacants, 3);
    }

    #[test]
    fn corps_du_frontend_lisibles_par_le_serveur() {
        let p = dto::PourvoirCoursDto {
            prof_user_id: Uuid::nil(),
            professeur_principal: true,
        };
        let lu: PourvoirBody = serde_json::from_value(serde_json::to_value(&p).unwrap()).unwrap();
        assert!(lu.professeur_principal);
        let f = dto::FermerCoursDto {
            a_la_date: NaiveDate::from_ymd_opt(2027, 1, 5).unwrap(),
        };
        let lu: FermerBody = serde_json::from_value(serde_json::to_value(&f).unwrap()).unwrap();
        assert_eq!(lu.a_la_date, NaiveDate::from_ymd_opt(2027, 1, 5).unwrap());
    }
}
