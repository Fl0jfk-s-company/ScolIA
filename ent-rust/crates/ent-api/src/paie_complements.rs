//! Socle 49, compléments RH1, RH2, RH4, RH6, RH7 et RH19 : organismes à payer, garanties, protections, attestations.
//! L'autorité est `ent-db` (`paie_organismes.rs`, `paie_rh_garanties.rs`, `paie_rh_suivis.rs`). **Aucun contrôle de rôle codé
//! ici.** Jamais en cache.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use ent_types::paie_complements::*;
use ent_types::paie_virements::FichierNetsDto;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

#[derive(serde::Deserialize)]
struct Trimestre {
    annee: i32,
    trimestre: i32,
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/paie/organismes", get(organismes).post(preparer))
        .route("/paie/organismes/{id}/validation", post(valider))
        .route("/paie/organismes/{id}/fichier", post(fichier))
        .route("/paie/organismes/{id}/paiement", post(payer))
        .route("/paie/organismes/{id}/annulation", post(annuler))
        .route("/paie/organismes/{id}/ecriture", post(comptabiliser))
        .route("/rh/garanties/salaries", get(salaries))
        .route("/rh/garanties/comptes", get(comptes))
        .route("/rh/garanties/reglage", get(reglage).post(definir_reglage))
        .route(
            "/rh/garanties/delegations",
            get(delegations).post(enregistrer_delegation),
        )
        .route(
            "/rh/garanties/delegations/{id}/revocation",
            post(revoquer_delegation),
        )
        .route("/rh/garanties/cles", get(cles).post(remettre_cle))
        .route("/rh/garanties/cles/{id}/retour", post(rendre_cle))
        .route("/rh/garanties/revue", get(revue).post(attester_revue))
        .route("/rh/garanties/ibans-partages", post(ibans_partages))
        .route("/rh/garanties/cumuls", get(cumuls).post(enregistrer_cumul))
        .route(
            "/rh/garanties/protections",
            get(protections).post(declarer_protection),
        )
        .route("/rh/garanties/protections/{id}/avis", post(avis_protection))
        .route("/rh/garanties/tpt", get(tpt).post(declarer_tpt))
        .route("/rh/garanties/tpt/{id}/reprise", post(reprise_tpt))
        .route("/rh/garanties/echeances-deleguees", get(mes_echeances))
        .route("/rh/garanties/echeances/{id}/delegation", post(deleguer))
        .route(
            "/rh/garanties/attestations-sst",
            get(attestations).post(signer_attestation),
        )
        .route(
            "/rh/garanties/attestations-sst/{id}/reception",
            post(recevoir_attestation),
        )
        .route("/rh/garanties/dsn/{id}/empreinte", get(dsn_empreinte))
        .layer(axum::middleware::map_response(sans_cache))
}

async fn sans_cache(mut r: axum::response::Response) -> axum::response::Response {
    r.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    r
}

/// Lecture : `GET` sans paramètre.
macro_rules! lecture {
    ($nom:ident, $ret:ty, $appel:ident) => {
        async fn $nom(State(st): State<AppState>, s: EntSession) -> Res<Json<$ret>> {
            st.ent
                .$appel(s.etablissement_id, s.user_id, &s.role)
                .await
                .map(Json)
                .map_err(map_db)
        }
    };
}

/// Lecture datée du jour.
macro_rules! lecture_du_jour {
    ($nom:ident, $ret:ty, $appel:ident) => {
        async fn $nom(State(st): State<AppState>, s: EntSession) -> Res<Json<$ret>> {
            st.ent
                .$appel(
                    s.etablissement_id,
                    s.user_id,
                    &s.role,
                    Utc::now().date_naive(),
                )
                .await
                .map(Json)
                .map_err(map_db)
        }
    };
}

/// Geste avec un corps.
macro_rules! geste {
    ($nom:ident, $corps:ty, $ret:ty, $appel:ident) => {
        async fn $nom(
            State(st): State<AppState>,
            s: EntSession,
            Json(b): Json<$corps>,
        ) -> Res<Json<$ret>> {
            st.ent
                .$appel(s.etablissement_id, s.user_id, &s.role, &b, Utc::now())
                .await
                .map(Json)
                .map_err(map_db)
        }
    };
}

/// Geste sur un objet, avec un corps.
macro_rules! geste_sur {
    ($nom:ident, $corps:ty, $ret:ty, $appel:ident) => {
        async fn $nom(
            State(st): State<AppState>,
            s: EntSession,
            Path(id): Path<Uuid>,
            Json(b): Json<$corps>,
        ) -> Res<Json<$ret>> {
            st.ent
                .$appel(s.etablissement_id, s.user_id, &s.role, id, &b, Utc::now())
                .await
                .map(Json)
                .map_err(map_db)
        }
    };
}

/// Geste sur un objet, sans corps.
macro_rules! geste_simple {
    ($nom:ident, $ret:ty, $appel:ident) => {
        async fn $nom(
            State(st): State<AppState>,
            s: EntSession,
            Path(id): Path<Uuid>,
        ) -> Res<Json<$ret>> {
            st.ent
                .$appel(s.etablissement_id, s.user_id, &s.role, id, Utc::now())
                .await
                .map(Json)
                .map_err(map_db)
        }
    };
}

lecture!(organismes, OrganismesDto, paie_organismes_a);
geste!(
    preparer,
    PreparerReglementBody,
    ReglementOrganismeDto,
    paie_organisme_preparer_a
);
geste_sur!(
    valider,
    MotDePasseBody,
    ReglementOrganismeDto,
    paie_organisme_valider_a
);
geste_simple!(fichier, FichierNetsDto, paie_organisme_fichier_a);
geste_sur!(
    payer,
    PayerReglementBody,
    ReglementOrganismeDto,
    paie_organisme_payer_a
);
geste_sur!(
    annuler,
    MotifAnnulationBody,
    ReglementOrganismeDto,
    paie_organisme_annuler_a
);
geste_simple!(
    comptabiliser,
    ReglementOrganismeDto,
    paie_organisme_comptabiliser_a
);
lecture!(salaries, Vec<PersonneChoixDto>, rh_garanties_salaries_a);
lecture!(comptes, Vec<PersonneChoixDto>, rh_garanties_comptes_a);
lecture!(reglage, ReglageGarantiesDto, rh_reglage_garanties_a);
geste!(
    definir_reglage,
    ReglageGarantiesDto,
    (),
    rh_definir_reglage_garanties_a
);
lecture!(
    delegations,
    Vec<DelegationPouvoirDto>,
    rh_delegations_pouvoir_a
);
geste!(
    enregistrer_delegation,
    EnregistrerDelegationBody,
    Uuid,
    rh_enregistrer_delegation_pouvoir_a
);
geste_simple!(revoquer_delegation, (), rh_revoquer_delegation_pouvoir_a);
lecture!(cles, Vec<CleSecuriteDto>, rh_cles_securite_a);
geste!(remettre_cle, RemettreCleBody, Uuid, rh_remettre_cle_a);
geste_simple!(rendre_cle, (), rh_rendre_cle_a);
geste!(attester_revue, AttesterRevueBody, (), rh_attester_revue_a);
lecture_du_jour!(cumuls, Vec<CumulDto>, rh_cumuls_a);
geste!(
    enregistrer_cumul,
    EnregistrerCumulBody,
    Uuid,
    rh_enregistrer_cumul_a
);
lecture_du_jour!(
    protections,
    Vec<PeriodeProtegeeDto>,
    rh_periodes_protegees_a
);
geste!(
    declarer_protection,
    DeclarerPeriodeBody,
    Uuid,
    rh_declarer_periode_protegee_a
);
geste_sur!(
    avis_protection,
    AvisJuridiqueBody,
    (),
    rh_avis_periode_protegee_a
);
lecture_du_jour!(tpt, Vec<TptDto>, rh_tpt_a);
geste!(declarer_tpt, DeclarerTptBody, Uuid, rh_declarer_tpt_a);
geste_simple!(reprise_tpt, (), rh_signaler_reprise_tpt_a);
geste_sur!(deleguer, DeleguerEcheanceBody, (), rh_deleguer_echeance_a);
lecture!(attestations, Vec<AttestationSstDto>, rh_attestations_sst_a);
geste!(
    signer_attestation,
    SignerAttestationBody,
    Uuid,
    rh_signer_attestation_sst_a
);
geste_simple!(recevoir_attestation, (), rh_recevoir_attestation_sst_a);

async fn revue(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<Trimestre>,
) -> Res<Json<ent_types::paie_complements::RevueConsultationsDto>> {
    st.ent
        .rh_revue_consultations_a(s.etablissement_id, s.user_id, &s.role, q.annee, q.trimestre)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn ibans_partages(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<IbanPartageDto>>> {
    st.ent
        .rh_ibans_partages_a(s.etablissement_id, s.user_id, &s.role, Utc::now())
        .await
        .map(Json)
        .map_err(map_db)
}

async fn mes_echeances(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<EcheanceDelegueeDto>>> {
    st.ent
        .rh_mes_echeances_deleguees_a(s.etablissement_id, s.user_id)
        .await
        .map(Json)
        .map_err(map_db)
}

async fn dsn_empreinte(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<String>> {
    st.ent
        .dsn_empreinte_a(s.etablissement_id, s.user_id, &s.role, id)
        .await
        .map(Json)
        .map_err(map_db)
}
