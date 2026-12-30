//! Routes des stages (socle 39, lot ST1 (a)). Préfixe `/stages`.
//!
//! L'autorité est `ent-db` (`stages_st1.rs`) : droits D-017 (`stages.parametrer`,
//! `stages.organismes.gerer`, `stages.periodes.gerer`, `stages.lire`), cloisonnement par
//! établissement (404 uniforme), verrou optimiste, événements dans la transaction. Les routes ne
//! font que décoder et mapper les erreurs. Types : `ent_types::stages`. Les routes historiques
//! (`/entreprises`, `/conventions-stage`) restent dans `routes.rs`.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post, put};
use axum::{Json, Router};
use ent_types::stages::*;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/stages/dispositifs", get(dispositifs))
        .route("/stages/dispositifs/{code}", put(activer_dispositif))
        .route(
            "/stages/conservation/apercu",
            get(apercu_purge),
        )
        .route(
            "/stages/parametres",
            get(parametres).put(modifier_parametres),
        )
        .route(
            "/stages/organismes/{id}",
            get(organisme).put(modifier_organisme),
        )
        .route("/stages/organismes/{id}/etat", post(changer_etat))
        .route("/stages/organismes/{id}/sites", get(sites).post(creer_site))
        .route("/stages/sites/{id}", put(modifier_site))
        .route(
            "/stages/organismes/{id}/contacts",
            get(contacts).post(creer_contact),
        )
        .route("/stages/contacts/{id}", put(modifier_contact))
        .route("/stages/contacts/{id}/desactiver", post(desactiver_contact))
        .route("/stages/periodes", get(periodes).post(creer_periode))
        .route("/stages/periodes/{id}", put(modifier_periode))
        .route("/stages/periodes/{id}/publier", post(publier_periode))
        .route("/stages/periodes/{id}/fermer", post(fermer_periode))
        .route("/stages/periodes/{id}/duplication", post(dupliquer_periode))
        .route("/stages/referents", get(referents))
        .route("/stages/dossiers", get(dossiers).post(creer_dossier))
        .route("/stages/dossiers/{id}", get(dossier).put(modifier_dossier))
        .route("/stages/dossiers/{id}/horaires", put(definir_horaires))
        .route("/stages/dossiers/{id}/activites", put(definir_activites))
        .route(
            "/stages/dossiers/{id}/transitions",
            post(transition_dossier),
        )
        .route("/stages/dossiers/{id}/retablir", post(retablir_dossier))
}

async fn dispositifs(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<DispositifStageDto>>> {
    s.ent
        .dispositifs_stage_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn activer_dispositif(
    State(s): State<AppState>,
    se: EntSession,
    Path(code): Path<String>,
    Json(b): Json<ActiverDispositifBody>,
) -> Res<StatusCode> {
    s.ent
        .activer_dispositif_stage_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &code,
            b.actif,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

/// STG-305 : ce que la prochaine purge retirerait.
async fn apercu_purge(State(s): State<AppState>, se: EntSession) -> Res<Json<ent_types::stages::PurgeStagesDto>> {
    s.ent
        .stages_purge_simuler_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn parametres(State(s): State<AppState>, se: EntSession) -> Res<Json<ParametresStageDto>> {
    s.ent
        .parametres_stage_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn modifier_parametres(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<ModifierParametresStageBody>,
) -> Res<Json<ParametresStageDto>> {
    s.ent
        .modifier_parametres_stage_for_actor(se.etablissement_id, se.user_id, &se.role, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn organisme(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<OrganismeStageDto>> {
    s.ent
        .organisme_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn modifier_organisme(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModifierOrganismeBody>,
) -> Res<Json<OrganismeStageDto>> {
    s.ent
        .modifier_organisme_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn changer_etat(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ChangerEtatOrganismeBody>,
) -> Res<Json<OrganismeStageDto>> {
    s.ent
        .changer_etat_organisme_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn sites(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<SiteStageDto>>> {
    s.ent
        .sites_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_site(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SiteStageBody>,
) -> Res<(StatusCode, Json<SiteStageDto>)> {
    s.ent
        .creer_site_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn modifier_site(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<SiteStageBody>,
) -> Res<Json<SiteStageDto>> {
    s.ent
        .modifier_site_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn contacts(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<ContactStageDto>>> {
    s.ent
        .contacts_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_contact(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ContactStageBody>,
) -> Res<(StatusCode, Json<ContactStageDto>)> {
    s.ent
        .creer_contact_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn modifier_contact(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ContactStageBody>,
) -> Res<Json<ContactStageDto>> {
    s.ent
        .modifier_contact_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn desactiver_contact(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<VersionBody>,
) -> Res<StatusCode> {
    s.ent
        .desactiver_contact_stage_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            id,
            b.version,
        )
        .await
        .map(|()| StatusCode::NO_CONTENT)
        .map_err(map_db)
}

/// STG-127 : la même période l'année suivante.
async fn dupliquer_periode(State(s): State<AppState>, se: EntSession, Path(id): Path<Uuid>) -> Res<Json<PeriodeStageDto>> {
    s.ent
        .dupliquer_periode_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn periodes(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltrePeriodesStage>,
) -> Res<Json<Vec<PeriodeStageDto>>> {
    s.ent
        .periodes_stage_for_actor(se.etablissement_id, se.user_id, &se.role, &f)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_periode(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CreerPeriodeStageBody>,
) -> Res<(StatusCode, Json<PeriodeStageDto>)> {
    s.ent
        .creer_periode_stage_for_actor(se.etablissement_id, se.user_id, &se.role, b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn modifier_periode(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModifierPeriodeStageBody>,
) -> Res<Json<PeriodeStageDto>> {
    s.ent
        .modifier_periode_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn publier_periode(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<VersionBody>,
) -> Res<Json<PeriodeStageDto>> {
    s.ent
        .publier_periode_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id, b.version)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn fermer_periode(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<VersionBody>,
) -> Res<Json<PeriodeStageDto>> {
    s.ent
        .fermer_periode_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id, b.version)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dossiers(
    State(s): State<AppState>,
    se: EntSession,
    Query(f): Query<FiltreStagesDossiers>,
) -> Res<Json<Vec<StageListeDto>>> {
    s.ent
        .dossiers_stage_for_actor(se.etablissement_id, se.user_id, &se.role, &f)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn referents(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<ReferentStageDto>>> {
    s.ent
        .referents_stage_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dossier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<StageDto>> {
    s.ent
        .dossier_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_dossier(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CreerStageBody>,
) -> Res<(StatusCode, Json<StageDto>)> {
    s.ent
        .creer_dossier_stage_for_actor(se.etablissement_id, se.user_id, &se.role, b)
        .await
        .map(|d| (StatusCode::CREATED, Json(d)))
        .map_err(map_db)
}

async fn modifier_dossier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModifierStageBody>,
) -> Res<Json<StageDto>> {
    s.ent
        .modifier_dossier_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn definir_horaires(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DefinirHorairesBody>,
) -> Res<Json<StageDto>> {
    s.ent
        .definir_horaires_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn definir_activites(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<DefinirActivitesBody>,
) -> Res<Json<StageDto>> {
    s.ent
        .definir_activites_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(serde::Deserialize)]
struct Retablir {
    version: i32,
}

/// STG-227 : rétablir un stage annulé par erreur (direction).
async fn retablir_dossier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<Retablir>,
) -> Res<Json<StageDto>> {
    s.ent
        .stages_retablir_for_actor(se.etablissement_id, se.user_id, &se.role, id, b.version)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn transition_dossier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<TransitionStageBody>,
) -> Res<Json<StageDto>> {
    s.ent
        .transition_stage_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

#[cfg(test)]
mod tests {
    use domain_eleve::{ETATS_ORGANISME, MOTIFS_ETAT_ORGANISME, TYPES_ORGANISME};
    use ent_types::stages as t;

    fn codes(l: &[(&str, &str)]) -> Vec<String> {
        l.iter().map(|(c, _)| (*c).to_string()).collect()
    }

    /// Les listes fermées copiées dans `ent-types` (lues par l'écran) suivent `domain-eleve`.
    #[test]
    fn listes_fermees_alignees_sur_le_serveur() {
        let s = |l: &[&str]| l.iter().map(|c| (*c).to_string()).collect::<Vec<_>>();
        assert_eq!(codes(&t::TYPES_ORGANISME), s(&TYPES_ORGANISME));
        assert_eq!(codes(&t::ETATS_ORGANISME), s(&ETATS_ORGANISME));
        assert_eq!(codes(&t::MOTIFS_ETAT_ORGANISME), s(&MOTIFS_ETAT_ORGANISME));
    }

    /// Le JSON du carnet historique (`GET /entreprises`) se relit dans le type de l'écran.
    #[test]
    fn carnet_relu_par_les_types_de_l_ecran() {
        let e = crate::dto::EntrepriseDto {
            id: uuid::Uuid::nil(),
            raison_sociale: "Boulangerie Martin".into(),
            siret: Some("12345678901234".into()),
            adresse: "1 rue du Four".into(),
        };
        let o: t::OrganismeListeDto =
            serde_json::from_value(serde_json::to_value(&e).unwrap()).unwrap();
        assert_eq!(
            (o.raison_sociale.as_str(), o.siret.as_deref()),
            ("Boulangerie Martin", Some("12345678901234"))
        );
    }

    /// Les commandes proposées par l'écran existent dans la machine d'états du serveur, et les états de
    /// la machine sont connus de la liste fermée.
    #[test]
    fn transitions_du_dossier_alignees_sur_le_serveur() {
        use domain_eleve::dossier_stage::etat;
        let etats = codes(&t::ETATS_STAGE);
        for (vers, _) in t::TRANSITIONS_STAGE {
            assert!(etats.contains(&vers.to_string()), "{vers}");
            assert!(
                etats.iter().any(|de| etat::transition_permise(de, vers)),
                "aucune transition vers {vers} dans le serveur"
            );
        }
        for (de, vers) in [
            ("recherche", "trouve"),
            ("a_valider", "a_corriger"),
            ("signe", "annule"),
        ] {
            assert!(etats.contains(&de.to_string()) && etats.contains(&vers.to_string()));
            assert!(etat::transition_permise(de, vers));
        }
    }

    /// Le dossier complet se relit à l'identique (aller-retour JSON) et les champs facultatifs absents
    /// de la création ne sont pas exigés.
    #[test]
    fn dossier_json_aller_retour() {
        let b: t::CreerStageBody = serde_json::from_value(serde_json::json!({
            "eleve_id": uuid::Uuid::nil()
        }))
        .unwrap();
        assert!(b.periode_id.is_none() && !b.travaux_reglementes);
        let h = t::HorairesStageDto {
            semaine_type: vec![t::JourTypeDto {
                jour_semaine: 1,
                plages: vec![t::PlageStageDto {
                    debut_min: 540,
                    fin_min: 720,
                }],
            }],
            exceptions: vec![],
        };
        let v = serde_json::to_value(&h).unwrap();
        assert_eq!(serde_json::from_value::<t::HorairesStageDto>(v).unwrap(), h);
    }
}
