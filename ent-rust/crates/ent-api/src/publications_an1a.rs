//! Socle 17, lot AN1a : publications de l'établissement (`/publications`).
//!
//! Le droit et la portée (`annonces.publier`, PD-05) sont jugés par `ent-db` ; ces routes ne font que traduire
//! HTTP ↔ service. Côté destinataire, le fil ne rend que ce qui a été adressé au compte (jamais d'identifiant libre).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use domain_eleve::publication::{CreerPublication, CritereAudience};
use ent_db::publications::{
    ApercuPublication, ConfirmationPublication, ModifierPublication, PublicationFil,
    PublicationVue, RubriqueVue,
};
use ent_db::PgEnt;
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/publications", get(mes_publications).post(creer))
        .route("/publications/fil", get(fil))
        .route(
            "/publications/rubriques",
            get(rubriques).post(creer_rubrique),
        )
        .route("/publications/{id}", get(lire_une).put(modifier))
        .route("/publications/{id}/apercu", post(apercu))
        .route("/publications/{id}/publier", post(publier))
        .route("/publications/{id}/retirer", post(retirer))
        .route("/publications/{id}/lue", post(marquer_lue))
}

fn ent(s: &AppState) -> &PgEnt {
    &s.ent
}

#[derive(Deserialize)]
struct CreerBody {
    nature: String,
    #[serde(default)]
    rubrique: Option<String>,
    titre: String,
    #[serde(default)]
    chapeau: Option<String>,
    corps: String,
    public_vise: String,
    #[serde(default = "normale")]
    importance: String,
    #[serde(default)]
    justification_importance: Option<String>,
    criteres: Vec<CritereAudience>,
}

fn normale() -> String {
    "normale".into()
}

#[derive(Deserialize)]
struct RetirerBody {
    motif: String,
}

#[derive(Deserialize)]
struct RubriqueBody {
    code: String,
    libelle: String,
    #[serde(default)]
    ordre: i16,
}

async fn creer(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<CreerBody>,
) -> Res<Json<PublicationVue>> {
    let cmd = CreerPublication {
        etablissement_id: se.etablissement_id,
        auteur_user_id: se.user_id,
        nature: b.nature,
        rubrique_code: b.rubrique,
        titre: b.titre,
        chapeau: b.chapeau,
        corps: b.corps,
        public_vise: b.public_vise,
        importance: b.importance,
        justification_importance: b.justification_importance,
        criteres: b.criteres,
    };
    ent(&s)
        .pub_creer_for_actor(se.etablissement_id, se.user_id, &se.role, cmd)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn modifier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ModifierPublication>,
) -> Res<Json<PublicationVue>> {
    ent(&s)
        .pub_modifier_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mes_publications(
    State(s): State<AppState>,
    se: EntSession,
) -> Res<Json<Vec<PublicationVue>>> {
    ent(&s)
        .pub_mes_publications_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn lire_une(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<PublicationVue>> {
    ent(&s)
        .pub_lire_une_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn apercu(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ApercuPublication>> {
    ent(&s)
        .pub_apercu_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn publier(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<ConfirmationPublication>,
) -> Res<Json<PublicationVue>> {
    ent(&s)
        .pub_publier_for_actor(se.etablissement_id, se.user_id, &se.role, id, b)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn retirer(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
    Json(b): Json<RetirerBody>,
) -> Res<Json<PublicationVue>> {
    ent(&s)
        .pub_retirer_for_actor(se.etablissement_id, se.user_id, &se.role, id, &b.motif)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn fil(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<PublicationFil>>> {
    ent(&s)
        .pub_fil_complet_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn marquer_lue(
    State(s): State<AppState>,
    se: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<serde_json::Value>> {
    ent(&s)
        .pub_marquer_lue_for_actor(se.etablissement_id, se.user_id, &se.role, id)
        .await
        .map(|_| Json(serde_json::json!({ "lue": true })))
        .map_err(map_db)
}

async fn rubriques(State(s): State<AppState>, se: EntSession) -> Res<Json<Vec<RubriqueVue>>> {
    ent(&s)
        .pub_rubriques_for_actor(se.etablissement_id, se.user_id, &se.role)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn creer_rubrique(
    State(s): State<AppState>,
    se: EntSession,
    Json(b): Json<RubriqueBody>,
) -> Res<Json<RubriqueVue>> {
    ent(&s)
        .pub_rubrique_creer_for_actor(
            se.etablissement_id,
            se.user_id,
            &se.role,
            &b.code,
            &b.libelle,
            b.ordre,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_db::publications::PublicationVue;
    use ent_types::publications::PublicationDto;

    /// Contrat : le JSON du service se lit tel quel dans le type partagé avec le frontend.
    #[test]
    fn la_vue_du_service_se_lit_dans_le_type_partage() {
        let v = PublicationVue {
            id: Uuid::new_v4(),
            nature: "annonce".into(),
            statut: "brouillon".into(),
            rubrique: None,
            titre: "t".into(),
            chapeau: None,
            corps: "c".into(),
            public_vise: "responsables".into(),
            importance: "normale".into(),
            justification_importance: None,
            version: 1,
            auteur_user_id: Uuid::new_v4(),
            criteres: vec![],
            cree_le: chrono::Utc::now(),
            publiee_le: None,
            nb_destinataires: 0,
            nb_lues: 0,
            programmee_le: None,
            reconfirmation_requise: false,
            renvoi_commentaire: None,
            epinglee_jusqu_au: None,
            affichage_jusqu_au: None,
            validee: false,
            prise_connaissance_requise: false,
            prise_connaissance_echeance: None,
            information_due: false,
            nb_relances: 0,
        };
        let dto: PublicationDto =
            serde_json::from_value(serde_json::to_value(&v).unwrap()).unwrap();
        assert_eq!(dto.id, v.id);
    }
}
