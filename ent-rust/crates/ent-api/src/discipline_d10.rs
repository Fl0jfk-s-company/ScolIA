//! Routes du lot D10 du socle 13 : vigilance et pilotage. Règles de vigilance (sensibilité, réglage, évaluation),
//! alertes et leurs raisons, suivi d'un élève par un adulte, synthèse pour le conseil de classe, tableau de bord,
//! pilotage sans nom (registre anonymisé, bilan au conseil d'administration, indicateurs, bilan des situations de
//! harcèlement) et signalements externes tracés avec le rappel « Faits établissement ».
//!
//! L'autorité est `ent-db` (`discipline_d10.rs` : actions `discipline.parametrer`, `discipline.alertes.lire`,
//! `discipline.observer`, `discipline.incidents.traiter`, `discipline.pilotage.lire` du catalogue D-017 ; profil de
//! direction pour tracer un signalement externe). **Aucun contrôle de rôle codé en dur ici.** Les codes sont lus par
//! les listes fermées de `ent-discipline` : un code inconnu est un 422.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::discipline_d10::{
    AlerteDetail, AlerteVue, BilanCa, BilanHarcelement, EleveSuiviVue, Indicateurs, LigneRegistre,
    RappelFaitsEtablissement, RegleVigilanceVue, ReglerVigilance, SignalementExterneVue,
    SyntheseConseil, TableauDeBord, TracerSignalementExterne,
};
use ent_db::EntDbError;
use ent_discipline::{
    ClotureAlerte, DestinataireExterne, IndicateurVigilance, ObjetSignalementExterne,
    SensibiliteVigilance,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/discipline/punitions.csv", get(exporter_punitions))
        // Règles de vigilance (DIS-107)
        .route("/discipline/vigilance/regles", get(regles).post(regler))
        .route("/discipline/vigilance/sensibilite", post(sensibilite))
        .route("/discipline/vigilance/evaluation", post(evaluer))
        // Alertes (DIS-238)
        .route("/discipline/alertes", get(alertes))
        .route("/discipline/alertes/{id}", get(alerte))
        .route(
            "/discipline/alertes/{id}/prise-en-charge",
            post(prendre_en_charge),
        )
        .route("/discipline/alertes/{id}/cloture", post(clore))
        // Suivre un élève (DIS-239)
        .route("/discipline/eleves-suivis", get(eleves_suivis))
        .route("/discipline/eleves/{id}/suivre", post(suivre))
        .route("/discipline/eleves-suivis/{id}/arret", post(arreter))
        // Conseil de classe et tableau de bord (DIS-240, DIS-241)
        .route("/discipline/eleves/{id}/synthese-conseil", get(synthese))
        .route("/discipline/tableau-de-bord", get(tableau_de_bord))
        // Pilotage sans nom (DIS-259, DIS-264, RG-27)
        .route("/discipline/pilotage/registre", get(registre))
        .route("/discipline/pilotage/bilan-ca", get(bilan_ca))
        .route("/discipline/pilotage/indicateurs", get(indicateurs))
        .route("/discipline/pilotage/harcelement", get(bilan_harcelement))
        // Signalements externes (DIS-286, RG-17)
        .route(
            "/discipline/signalements-externes",
            get(signalements_externes).post(tracer),
        )
        .route("/discipline/signalements-externes/rappels", get(rappels))
}

fn code_inconnu(champ: &str) -> (StatusCode, String) {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        format!("{champ} : valeur inconnue"),
    )
}

fn lire<T>(champ: &str, code: &str, parse: fn(&str) -> Option<T>) -> Res<T> {
    parse(code).ok_or_else(|| code_inconnu(champ))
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
struct PeriodeExport {
    du: chrono::NaiveDate,
    au: chrono::NaiveDate,
}

/// Liste nominative des punitions (DIS-263) : droit à part, journalisée côté service.
async fn exporter_punitions(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<PeriodeExport>,
) -> Res<impl axum::response::IntoResponse> {
    let csv = st
        .ent
        .discipline_punitions_export_for_actor(s.etablissement_id, s.user_id, &s.role, q.du, q.au)
        .await
        .map_err(map_db)?;
    Ok((
        [
            (axum::http::header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                axum::http::header::CONTENT_DISPOSITION,
                "attachment; filename=\"punitions.csv\"",
            ),
            (axum::http::header::CACHE_CONTROL, "no-store"),
        ],
        csv,
    ))
}

// ── Règles de vigilance ────────────────────────────────────────────────────────────────────────────────────

async fn regles(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<RegleVigilanceVue>>> {
    json(
        st.ent
            .discipline_vigilance_regles_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

#[derive(Deserialize)]
struct ReglerEntree {
    indicateur: String,
    seuil: i16,
    fenetre_jours: i16,
    #[serde(default = "vrai")]
    actif: bool,
}

fn vrai() -> bool {
    true
}

async fn regler(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<ReglerEntree>,
) -> Res<Json<RegleVigilanceVue>> {
    let cmd = ReglerVigilance {
        indicateur: lire("indicateur", &e.indicateur, IndicateurVigilance::parse)?,
        seuil: e.seuil,
        fenetre_jours: e.fenetre_jours,
        actif: e.actif,
    };
    json(
        st.ent
            .discipline_vigilance_regler_for_actor(s.etablissement_id, s.user_id, &s.role, cmd)
            .await,
    )
}

#[derive(Deserialize)]
struct SensibiliteEntree {
    sensibilite: String,
}

async fn sensibilite(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<SensibiliteEntree>,
) -> Res<Json<Vec<RegleVigilanceVue>>> {
    let v = lire("sensibilite", &e.sensibilite, SensibiliteVigilance::parse)?;
    json(
        st.ent
            .discipline_vigilance_sensibilite_for_actor(s.etablissement_id, s.user_id, &s.role, v)
            .await,
    )
}

#[derive(Serialize)]
struct Evaluation {
    alertes_creees: usize,
}

async fn evaluer(State(st): State<AppState>, s: EntSession) -> Res<Json<Evaluation>> {
    json(
        st.ent
            .discipline_vigilance_evaluer_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await
            .map(|alertes_creees| Evaluation { alertes_creees }),
    )
}

// ── Alertes ────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize, Default)]
struct AlertesQuery {
    #[serde(default)]
    closes: bool,
    eleve_id: Option<Uuid>,
}

async fn alertes(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<AlertesQuery>,
) -> Res<Json<Vec<AlerteVue>>> {
    json(
        st.ent
            .discipline_alertes_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                q.closes,
                q.eleve_id,
            )
            .await,
    )
}

async fn alerte(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<AlerteDetail>> {
    json(
        st.ent
            .discipline_alerte_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn prendre_en_charge(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .discipline_alerte_prendre_en_charge_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct ClotureEntree {
    cloture: String,
}

async fn clore(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<ClotureEntree>,
) -> Res<StatusCode> {
    let c = lire("cloture", &e.cloture, ClotureAlerte::parse)?;
    vide(
        st.ent
            .discipline_alerte_clore_for_actor(s.etablissement_id, s.user_id, &s.role, id, c)
            .await,
    )
}

// ── Suivre un élève ────────────────────────────────────────────────────────────────────────────────────────

async fn eleves_suivis(State(st): State<AppState>, s: EntSession) -> Res<Json<Vec<EleveSuiviVue>>> {
    json(
        st.ent
            .discipline_eleves_suivis_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

#[derive(Deserialize, Default)]
struct SuivreEntree {
    jours: Option<i64>,
}

async fn suivre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<SuivreEntree>,
) -> Res<(StatusCode, Json<EleveSuiviVue>)> {
    cree(
        st.ent
            .discipline_suivre_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id, e.jours)
            .await,
    )
}

async fn arreter(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .discipline_arreter_suivi_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

// ── Conseil de classe, tableau de bord ─────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct PeriodeQuery {
    du: NaiveDate,
    au: NaiveDate,
}

async fn synthese(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Query(q): Query<PeriodeQuery>,
) -> Res<Json<SyntheseConseil>> {
    json(
        st.ent
            .discipline_synthese_conseil_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                q.du,
                q.au,
            )
            .await,
    )
}

async fn tableau_de_bord(State(st): State<AppState>, s: EntSession) -> Res<Json<TableauDeBord>> {
    json(
        st.ent
            .discipline_tableau_de_bord_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

// ── Pilotage sans nom ──────────────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize, Default)]
struct AnneeQuery {
    annee: Option<i32>,
}

async fn registre(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<Json<Vec<LigneRegistre>>> {
    json(
        st.ent
            .discipline_registre_sanctions_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                q.annee,
            )
            .await,
    )
}

async fn bilan_ca(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<Json<BilanCa>> {
    json(
        st.ent
            .discipline_bilan_ca_for_actor(s.etablissement_id, s.user_id, &s.role, q.annee)
            .await,
    )
}

async fn indicateurs(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<PeriodeQuery>,
) -> Res<Json<Indicateurs>> {
    json(
        st.ent
            .discipline_indicateurs_for_actor(s.etablissement_id, s.user_id, &s.role, q.du, q.au)
            .await,
    )
}

async fn bilan_harcelement(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<AnneeQuery>,
) -> Res<Json<BilanHarcelement>> {
    json(
        st.ent
            .discipline_bilan_harcelement_for_actor(s.etablissement_id, s.user_id, &s.role, q.annee)
            .await,
    )
}

// ── Signalements externes ──────────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct TracerEntree {
    destinataire: String,
    objet: String,
    objet_id: Option<Uuid>,
    signale_le: NaiveDate,
    reference: Option<String>,
}

async fn tracer(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<TracerEntree>,
) -> Res<(StatusCode, Json<SignalementExterneVue>)> {
    let cmd = TracerSignalementExterne {
        destinataire: lire("destinataire", &e.destinataire, DestinataireExterne::parse)?,
        objet: lire("objet", &e.objet, ObjetSignalementExterne::parse)?,
        objet_id: e.objet_id,
        signale_le: e.signale_le,
        reference: e.reference,
    };
    cree(
        st.ent
            .discipline_tracer_signalement_externe_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                cmd,
            )
            .await,
    )
}

#[derive(Deserialize, Default)]
struct ObjetQuery {
    objet_id: Option<Uuid>,
}

async fn signalements_externes(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<ObjetQuery>,
) -> Res<Json<Vec<SignalementExterneVue>>> {
    json(
        st.ent
            .discipline_signalements_externes_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                q.objet_id,
            )
            .await,
    )
}

async fn rappels(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<RappelFaitsEtablissement>>> {
    json(
        st.ent
            .discipline_rappels_faits_etablissement_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
            )
            .await,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;
    use ent_discipline::vigilance::bornes;

    fn aligne(liste: &[(&str, &str)], serveur: Vec<(&str, &str)>) {
        let a: Vec<_> = liste.to_vec();
        assert_eq!(a, serveur);
    }

    /// Les listes fermées copiées dans `ent-types` (lues par l'écran) suivent exactement `ent-discipline`.
    #[test]
    fn listes_fermees_alignees_sur_le_serveur() {
        use ent_types::discipline_d10 as t;
        aligne(
            &t::INDICATEURS,
            IndicateurVigilance::TOUS
                .iter()
                .map(|v| (v.code(), v.libelle()))
                .collect(),
        );
        aligne(
            &t::SENSIBILITES,
            SensibiliteVigilance::TOUS
                .iter()
                .map(|v| (v.code(), v.libelle()))
                .collect(),
        );
        aligne(
            &t::CLOTURES,
            ClotureAlerte::TOUS
                .iter()
                .map(|v| (v.code(), v.libelle()))
                .collect(),
        );
        aligne(
            &t::DESTINATAIRES,
            DestinataireExterne::TOUS
                .iter()
                .map(|v| (v.code(), v.libelle()))
                .collect(),
        );
        aligne(
            &t::OBJETS_SIGNALEMENT,
            ObjetSignalementExterne::TOUS
                .iter()
                .map(|v| (v.code(), v.libelle()))
                .collect(),
        );
        assert_eq!(
            (t::SEUIL_MIN, t::SEUIL_MAX, t::FENETRE_MIN, t::FENETRE_MAX),
            (
                bornes::SEUIL_MIN,
                bornes::SEUIL_MAX,
                bornes::FENETRE_MIN,
                bornes::FENETRE_MAX
            )
        );
        assert_eq!(
            (t::SUIVI_MAX_JOURS, t::SUIVI_DEFAUT_JOURS),
            (bornes::SUIVI_MAX_JOURS, bornes::SUIVI_DEFAUT_JOURS)
        );
        assert_eq!(
            (t::REFERENCE_MAX, t::SECRET),
            (bornes::REFERENCE, bornes::SECRET)
        );
    }

    /// Le JSON du serveur se relit dans les types de l'écran (dérive des champs).
    #[test]
    fn json_du_serveur_relu_par_les_types_de_l_ecran() {
        use ent_types::discipline_d10 as t;
        let jour = NaiveDate::from_ymd_opt(2026, 11, 20).unwrap();
        let id = Uuid::nil();
        let regle = RegleVigilanceVue {
            id,
            indicateur: "punitions".into(),
            seuil: 3,
            fenetre_jours: 15,
            actif: true,
            sensibilite: Some("normale".into()),
            modifie_le: Utc::now(),
            libelle: "3 punitions en 15 jours".into(),
        };
        let r: t::RegleVigilanceDto =
            serde_json::from_value(serde_json::to_value(&regle).unwrap()).unwrap();
        assert_eq!(
            (r.seuil, r.libelle.as_str()),
            (3, "3 punitions en 15 jours")
        );

        let alerte = AlerteVue {
            id,
            eleve_id: id,
            indicateur: "punitions".into(),
            seuil: 3,
            fenetre_jours: 15,
            constatee_le: jour,
            valeur: 3,
            etat: "ouverte".into(),
            pris_en_charge_par: None,
            pris_en_charge_le: None,
            cloture: None,
            close_le: None,
            regle: "3 punitions en 15 jours".into(),
            raisons: "3 punitions : 3/11, 7/11, 12/11".into(),
            eleve_nom: None,
            eleve_classe: None,
        };
        let detail = AlerteDetail {
            alerte,
            faits: vec![ent_db::discipline_d10::FaitAlerteVue {
                objet_type: "punition".into(),
                objet_id: id,
                fait_le: jour,
            }],
        };
        let d: t::AlerteDetailDto =
            serde_json::from_value(serde_json::to_value(&detail).unwrap()).unwrap();
        assert_eq!(
            (d.faits.len(), d.alerte.raisons.as_str()),
            (1, "3 punitions : 3/11, 7/11, 12/11")
        );

        let suivi = EleveSuiviVue {
            id,
            eleve_id: id,
            debut: jour,
            fin: jour,
            punitions: 2,
            incidents: 1,
            dernier_fait_le: Some(jour),
        };
        let s: t::EleveSuiviDto =
            serde_json::from_value(serde_json::to_value(&suivi).unwrap()).unwrap();
        assert_eq!(
            (s.punitions, s.incidents, s.dernier_fait_le),
            (2, 1, Some(jour))
        );

        let tab = TableauDeBord {
            jour,
            incidents_du_jour: 1,
            incidents_a_traiter: 2,
            incidents_graves_a_traiter: 0,
            exclusions_cours_du_jour: 0,
            retenues_du_jour: 3,
            eleves_en_retenue_du_jour: 3,
            procedures_a_echeance: 0,
            suivis_a_bilan: 1,
            mesures_a_bilan: 0,
            alertes_ouvertes: Some(4),
            rappels_faits_etablissement: None,
        };
        let t1: t::TableauDeBordDto =
            serde_json::from_value(serde_json::to_value(&tab).unwrap()).unwrap();
        assert_eq!(
            (t1.alertes_ouvertes, t1.rappels_faits_etablissement),
            (Some(4), None)
        );

        let bilan = BilanCa {
            annee: 2026,
            du: jour,
            au: jour,
            sanctions: None,
            sanctions_par_categorie: vec![ent_db::discipline_d10::Case {
                cle: "a".into(),
                libelle: "A".into(),
                n: None,
            }],
            conseils_tenus: Some(0),
            demandes_saisine: None,
            saisines_accordees: None,
            saisines_refusees: None,
            saisines_en_attente: None,
            punitions: Some(12),
            exclusions_cours: None,
            mesures_conservatoires: None,
        };
        let b: t::BilanCaDto =
            serde_json::from_value(serde_json::to_value(&bilan).unwrap()).unwrap();
        assert_eq!(
            (b.sanctions, b.punitions, b.sanctions_par_categorie[0].n),
            (None, Some(12), None)
        );

        let ligne = LigneRegistre {
            decision_le: jour,
            categorie: "exclusion_temporaire".into(),
            duree_jours: Some(3),
            sursis: None,
            sursis_jours: None,
            instance: Some("chef".into()),
            faits: None,
            recours: false,
            annulee: false,
            libelle: "Exclusion temporaire".into(),
        };
        let l: t::LigneRegistreDto =
            serde_json::from_value(serde_json::to_value(&ligne).unwrap()).unwrap();
        assert_eq!(l.duree_jours, Some(3));

        let sig = SignalementExterneVue {
            id,
            destinataire: "procureur".into(),
            objet_type: "aucun".into(),
            objet_id: None,
            signale_le: jour,
            reference: Some("PV 12".into()),
            par_user_id: id,
            cree_le: Utc::now(),
        };
        let g: t::SignalementExterneDto =
            serde_json::from_value(serde_json::to_value(&sig).unwrap()).unwrap();
        assert_eq!(g.reference.as_deref(), Some("PV 12"));

        let rappel = RappelFaitsEtablissement {
            incident_id: id,
            numero: "INC-1".into(),
            survenu_le: Utc::now(),
            lieu_type: "cour".into(),
            categories: None,
        };
        let _: t::RappelFaitsEtablissementDto =
            serde_json::from_value(serde_json::to_value(&rappel).unwrap()).unwrap();
        let synth = SyntheseConseil {
            eleve_id: id,
            du: jour,
            au: jour,
            punitions: vec![ent_db::discipline_d10::CompteVue {
                code: "devoir".into(),
                libelle: "Devoir".into(),
                n: 2,
            }],
            exclusions_cours: 0,
            retenues_faites: 1,
            retenues_manquees: 0,
            observations_positives: 3,
            observations_negatives: 0,
            sanctions: vec![ent_db::discipline_d10::SanctionSyntheseVue {
                categorie: "avertissement".into(),
                decision_le: jour,
                sursis: None,
                libelle: "Avertissement".into(),
            }],
            mesures_en_cours: 0,
            suivi_educatif_en_cours: true,
        };
        let y: t::SyntheseConseilDto =
            serde_json::from_value(serde_json::to_value(&synth).unwrap()).unwrap();
        assert_eq!((y.punitions[0].n, y.suivi_educatif_en_cours), (2, true));
    }
}
