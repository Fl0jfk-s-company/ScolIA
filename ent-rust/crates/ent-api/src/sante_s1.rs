//! Routes du lot S1 du socle 34 (santé) : niveaux d'activation et avis du DPO, cercle de soins, journal des accès
//! santé, dossier d'avis du DPO, ouverture en urgence de la fiche minimale, accès rouverts par l'élève majeur
//! (`34_SANTE.md` §6, §16.1, §17, SAN-100 à 113, SAN-305, 307, 322, 324 ; R-S13).
//!
//! L'autorité est `ent-db` (`sante_s1.rs` : actions `sante.module.lire`, `sante.module.gerer`, `sante.module.attester`,
//! `sante.cercle.gerer`, `sante.journal.lire`, `sante.urgence.ouvrir` du catalogue D-017). **Aucun contrôle de rôle codé
//! en dur ici.** Les routes `/sante/module/*` et `/sante/majorite/*` ne portent aucune donnée de santé : elles
//! répondent en N-0 (la garde du module les laisse passer) ; l'ouverture en urgence est gardée comme toute route santé.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::sante_acc::FicheUrgence;
use ent_db::sante_s1::{
    AccesMajeurVue, AjoutMembre, AttestationVue, Attester, CompteLieVue, DossierAvisDpo,
    EtatModuleSante, FiltreJournal, LigneAccesSante, MembreCercleVue,
};
use ent_db::EntDbError;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Niveaux et avis du DPO (SAN-100 à 104, 113)
        .route("/sante/module/etat", get(etat))
        .route("/sante/module/demande", post(demander))
        .route("/sante/module/activation", post(activer))
        .route("/sante/module/desactivation", post(desactiver))
        .route("/sante/module/attestations", post(attester))
        .route("/sante/module/attestations/{id}/revocation", post(revoquer))
        .route("/sante/module/dossier-dpo", get(dossier_dpo))
        // Cercle de soins (SAN-107, 108, 305, 322)
        .route("/sante/module/cercle", post(cercle_ajouter))
        .route("/sante/module/cercle/{id}/retrait", post(cercle_retirer))
        // Journal des accès santé (R-S8) et accusé d'un accès d'urgence
        .route("/sante/module/journal-acces", get(journal))
        .route("/sante/module/journal-acces/{id}/accuse", post(accuser))
        // Ouverture en urgence de la fiche minimale (SAN-307)
        .route("/sante/eleves/{id}/urgence", post(urgence))
        // Majorité : accès rouverts par l'élève (R-S13)
        .route("/sante/majorite/acces", get(majorite).post(majorite_ouvrir))
        .route(
            "/sante/majorite/acces/{id}/revocation",
            post(majorite_revoquer),
        )
        .route("/sante/majorite/comptes", get(majorite_comptes))
}

fn json<T: Serialize>(r: Result<T, EntDbError>) -> Res<Json<T>> {
    r.map(Json).map_err(map_db)
}

fn cree<T: Serialize>(r: Result<T, EntDbError>) -> Res<(StatusCode, Json<T>)> {
    r.map(|v| (StatusCode::CREATED, Json(v))).map_err(map_db)
}

fn vide(r: Result<(), EntDbError>) -> Res<StatusCode> {
    r.map(|_| StatusCode::NO_CONTENT).map_err(map_db)
}

#[derive(Deserialize)]
struct NiveauEntree {
    niveau: String,
}

#[derive(Deserialize)]
struct MotifEntree {
    motif: String,
}

async fn etat(State(st): State<AppState>, s: EntSession) -> Res<Json<EtatModuleSante>> {
    json(
        st.ent
            .sante_module_etat_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn demander(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<NiveauEntree>,
) -> Res<Json<EtatModuleSante>> {
    json(
        st.ent
            .sante_module_demander_for_actor(s.etablissement_id, s.user_id, &s.role, &e.niveau)
            .await,
    )
}

async fn activer(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<NiveauEntree>,
) -> Res<Json<EtatModuleSante>> {
    json(
        st.ent
            .sante_module_activer_for_actor(s.etablissement_id, s.user_id, &s.role, &e.niveau)
            .await,
    )
}

async fn desactiver(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<MotifEntree>,
) -> Res<Json<EtatModuleSante>> {
    json(
        st.ent
            .sante_module_desactiver_for_actor(s.etablissement_id, s.user_id, &s.role, &e.motif)
            .await,
    )
}

#[derive(Deserialize)]
struct AttesterEntree {
    niveau: String,
    avis: String,
    reference: String,
    avis_le: NaiveDate,
    document_id: Option<Uuid>,
}

async fn attester(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<AttesterEntree>,
) -> Res<(StatusCode, Json<AttestationVue>)> {
    let a = Attester {
        niveau: e.niveau,
        avis: e.avis,
        reference: e.reference,
        avis_le: e.avis_le,
        document_id: e.document_id,
    };
    cree(
        st.ent
            .sante_module_attester_for_actor(s.etablissement_id, s.user_id, &s.role, a)
            .await,
    )
}

async fn revoquer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<MotifEntree>,
) -> Res<Json<EtatModuleSante>> {
    json(
        st.ent
            .sante_module_revoquer_attestation_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &e.motif,
            )
            .await,
    )
}

async fn dossier_dpo(State(st): State<AppState>, s: EntSession) -> Res<Json<DossierAvisDpo>> {
    json(
        st.ent
            .sante_dossier_dpo_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

#[derive(Deserialize)]
struct MembreEntree {
    user_id: Uuid,
    fonction: String,
    du: NaiveDate,
    au: Option<NaiveDate>,
}

async fn cercle_ajouter(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<MembreEntree>,
) -> Res<(StatusCode, Json<MembreCercleVue>)> {
    let m = AjoutMembre {
        user_id: e.user_id,
        fonction: e.fonction,
        du: e.du,
        au: e.au,
    };
    cree(
        st.ent
            .sante_cercle_ajouter_for_actor(s.etablissement_id, s.user_id, &s.role, m)
            .await,
    )
}

async fn cercle_retirer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<MotifEntree>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .sante_cercle_retirer_for_actor(s.etablissement_id, s.user_id, &s.role, id, &e.motif)
            .await,
    )
}

#[derive(Deserialize, Default)]
struct JournalQuery {
    eleve_id: Option<Uuid>,
    #[serde(default)]
    urgences: bool,
}

async fn journal(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<JournalQuery>,
) -> Res<Json<Vec<LigneAccesSante>>> {
    let f = FiltreJournal {
        eleve_id: q.eleve_id,
        urgences_seulement: q.urgences,
    };
    json(
        st.ent
            .sante_journal_acces_for_actor(s.etablissement_id, s.user_id, &s.role, f)
            .await,
    )
}

async fn accuser(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .sante_urgence_accuser_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn urgence(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<MotifEntree>,
) -> Res<Json<FicheUrgence>> {
    json(
        st.ent
            .sante_urgence_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, id, &e.motif)
            .await,
    )
}

async fn majorite(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<AccesMajeurVue>>> {
    json(
        st.ent
            .sante_acces_majeur_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn majorite_comptes(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<CompteLieVue>>> {
    json(
        st.ent
            .sante_acces_majeur_comptes_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

#[derive(Deserialize)]
struct OuvrirEntree {
    user_id: Uuid,
}

async fn majorite_ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<OuvrirEntree>,
) -> Res<(StatusCode, Json<AccesMajeurVue>)> {
    cree(
        st.ent
            .sante_acces_majeur_ouvrir_for_actor(s.etablissement_id, s.user_id, &s.role, e.user_id)
            .await,
    )
}

async fn majorite_revoquer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .sante_acces_majeur_revoquer_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

/// Labo seulement (feature `labo`, environnement non productif) : ouvrir N-1 avec une attestation fictive, ou revenir en
/// N-0, pour les recettes HTTP qui éprouvent les routes de santé. La direction seulement (`sante.module.gerer`).
#[cfg(feature = "labo")]
pub fn routes_labo() -> Router<AppState> {
    Router::new().route("/labo/sante/niveau", post(labo_niveau))
}

#[cfg(feature = "labo")]
#[derive(Deserialize)]
struct LaboNiveauEntree {
    actif: bool,
}

#[cfg(feature = "labo")]
async fn labo_niveau(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<LaboNiveauEntree>,
) -> Res<Json<serde_json::Value>> {
    if !crate::routes::env_non_prod() {
        return Err((StatusCode::NOT_FOUND, "introuvable".into()));
    }
    let actif = st
        .ent
        .sante_niveau_labo_for_actor(s.etablissement_id, s.user_id, &s.role, e.actif)
        .await
        .map_err(map_db)?;
    Ok(Json(serde_json::json!({ "actif": actif })))
}

#[cfg(test)]
mod tests_contrat_mobile {
    use chrono::TimeZone;
    use ent_db::sante_acc::{ContraintePubliee, FicheUrgence, PersonneUrgence};
    use std::path::PathBuf;
    use uuid::Uuid;

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que le serveur sérialise.
    /// `ENT_ECRIRE_FIXTURES=1` les réécrit.
    fn verifier(nom: &str, route: &str, statut: u16, corps: serde_json::Value) {
        let attendu = serde_json::json!({ "route": route, "statut": statut, "corps": corps });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../contrat/mobile/fiche_urgence/{nom}.json"));
        if std::env::var("ENT_ECRIRE_FIXTURES").is_ok() {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, serde_json::to_string_pretty(&attendu).unwrap() + "\n").unwrap();
        }
        let lu: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")),
        )
        .unwrap();
        assert_eq!(lu, attendu, "fixture {nom}");
    }

    #[test]
    fn fixtures_urgence_identiques_aux_types() {
        let personne = |n: &str, r: &str| PersonneUrgence {
            personne_id: Uuid::from_u128(3),
            nom: n.into(),
            relation: r.into(),
            telephone: Some("06 00 00 00 00".into()),
            telephone_2: None,
            peut_recuperer: true,
        };
        let f = FicheUrgence {
            eleve_id: Uuid::from_u128(1),
            nom: "Durand".into(),
            prenom: "Lina".into(),
            classe: Some("5e B".into()),
            date_naissance: chrono::NaiveDate::from_ymd_opt(2014, 3, 2),
            niveau: "minimale".into(),
            genere_le: chrono::Utc
                .with_ymd_and_hms(2026, 12, 14, 9, 30, 0)
                .unwrap(),
            responsables: vec![personne("Camille Durand", "Mère")],
            contacts: vec![personne("Alex Martin", "Voisin")],
            contraintes: vec![ContraintePubliee {
                id: Uuid::from_u128(4),
                eleve_id: Uuid::from_u128(1),
                code: "allergie".into(),
                libelle: "Allergie aux arachides".into(),
                audiences: vec!["encadrant".into()],
                date_debut: chrono::NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
                date_fin: None,
                source: None,
            }],
            trousse_urgence: true,
            trousse_lieu: "Vie scolaire".into(),
            consigne_generale: "En cas d'urgence vitale : appeler le 15.".into(),
            protocole_urgence: None,
            medecin_nom: None,
            urgence_tel: None,
        };
        verifier(
            "ouvrir",
            "POST /sante/eleves/{id}/urgence",
            200,
            serde_json::to_value(f).unwrap(),
        );
    }
}
