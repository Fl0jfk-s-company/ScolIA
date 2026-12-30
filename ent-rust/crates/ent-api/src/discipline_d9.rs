//! Routes du lot D9 du socle 13 : harcèlement. Recueil des signalements (tout compte), situations (référents,
//! personnes, étapes, faits établis, suites liées, transmissions, clôture), éloignements et consignes, mesures de
//! protection, information et vue de la famille de l'élève cible.
//!
//! L'autorité est `ent-db` (`discipline_d9.rs` : action `discipline.harcelement.gerer` du catalogue D-017,
//! désignation comme référent d'une situation, profil de direction pour une situation sensible, une transmission ou
//! la non-information de la famille). **Aucun contrôle de rôle codé en dur ici.** Les codes sont lus par les listes
//! fermées de `ent-discipline` : un code inconnu est un 422.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::NaiveDate;
use ent_db::discipline_d9::{
    AccuseSignalement, AutreSituation, Consigne, EloignementVue, InformationFamille,
    MonSignalement, OuvrirSituation, PoserEloignement, PoserProtection, ProtectionVue,
    SignalementVue, Signaler, SituationDetail, SituationFamille, SituationVue,
};
use ent_db::EntDbError;
use ent_discipline::{
    CadreSignalement, DestinataireTransmission, EtapeSituation, IssueSituation, LienSituation,
    NatureSituation, PorteeEloignement, RoleSituation, SourceSignalement, TypeProtection,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Recueil (DIS-250, DIS-294, DIS-314)
        .route("/discipline/signalements", get(signalements).post(signaler))
        .route("/discipline/signalements/miens", get(mes_signalements))
        .route("/discipline/signalements/{id}/non-fonde", post(non_fonde))
        // Situations (DIS-251 à DIS-258, DIS-306, DIS-315)
        .route("/discipline/situations", get(situations).post(ouvrir))
        .route("/discipline/situations/{id}", get(situation))
        .route("/discipline/situations/{id}/personnes", post(designer))
        .route(
            "/discipline/situations/personnes/{id}/retrait",
            post(retirer_personne),
        )
        .route(
            "/discipline/situations/{id}/referents",
            post(ajouter_referent),
        )
        .route(
            "/discipline/situations/{id}/referents/{uid}/retrait",
            post(retirer_referent),
        )
        .route("/discipline/situations/{id}/etapes", post(prevoir_etape))
        .route(
            "/discipline/situations/{id}/etapes/faite",
            post(faire_etape),
        )
        .route(
            "/discipline/situations/{id}/faits-etablis",
            post(faits_etablis),
        )
        .route("/discipline/situations/{id}/suites", post(lier_suite))
        .route(
            "/discipline/situations/{id}/transmissions",
            post(transmettre),
        )
        .route(
            "/discipline/situations/{id}/famille-non-informee",
            post(famille_non_informee),
        )
        .route(
            "/discipline/situations/{id}/information-famille",
            post(informer_famille),
        )
        .route("/discipline/situations/{id}/cloture", post(clore))
        .route("/discipline/situations/{id}/point-suivi", post(point_suivi))
        .route(
            "/discipline/situations/{id}/auteurs/{eleve}/autres",
            get(autres),
        )
        // Éloignements et protection (DIS-254, DIS-305, DIS-308)
        .route("/discipline/eloignements", post(eloigner))
        .route("/discipline/eloignements/{id}/levee", post(lever))
        .route("/discipline/eleves/{id}/consignes", get(consignes))
        .route("/discipline/protections", post(proteger))
        .route(
            "/discipline/protections/{id}/fin",
            post(terminer_protection),
        )
        // Famille de l'élève cible (DIS-255)
        .route("/discipline/famille/eleves/{id}/situations", get(famille))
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
struct MotifEntree {
    motif: String,
}

#[derive(Deserialize, Default)]
struct TousQuery {
    #[serde(default)]
    tous: bool,
}

// ── Recueil ────────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct SignalerEntree {
    nature: String,
    cadre: String,
    recit: String,
    eleve_id: Option<Uuid>,
    #[serde(default)]
    anonyme: bool,
    #[serde(default)]
    temoin: bool,
}

async fn signaler(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<SignalerEntree>,
) -> Res<(StatusCode, Json<AccuseSignalement>)> {
    let cmd = Signaler {
        nature: lire("nature", &e.nature, NatureSituation::parse)?,
        cadre: lire("cadre", &e.cadre, CadreSignalement::parse)?,
        recit: e.recit,
        eleve_id: e.eleve_id,
        anonyme: e.anonyme,
        temoin: e.temoin,
    };
    cree(
        st.ent
            .discipline_signaler_for_actor(s.etablissement_id, s.user_id, &s.role, cmd)
            .await,
    )
}

async fn mes_signalements(
    State(st): State<AppState>,
    s: EntSession,
) -> Res<Json<Vec<MonSignalement>>> {
    json(
        st.ent
            .discipline_mes_signalements_for_actor(s.etablissement_id, s.user_id, &s.role)
            .await,
    )
}

async fn signalements(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<TousQuery>,
) -> Res<Json<Vec<SignalementVue>>> {
    json(
        st.ent
            .discipline_signalements_for_actor(s.etablissement_id, s.user_id, &s.role, q.tous)
            .await,
    )
}

async fn non_fonde(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<MotifEntree>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .discipline_signalement_non_fonde_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &e.motif,
            )
            .await,
    )
}

// ── Situations ─────────────────────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct OuvrirEntree {
    signalement_id: Option<Uuid>,
    source: String,
    nature: String,
    #[serde(default = "vrai")]
    protocole_phare: bool,
    referents: Vec<Uuid>,
    #[serde(default)]
    cibles: Vec<Uuid>,
    #[serde(default)]
    auteurs: Vec<Uuid>,
    #[serde(default)]
    temoins: Vec<Uuid>,
}

fn vrai() -> bool {
    true
}

async fn ouvrir(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<OuvrirEntree>,
) -> Res<(StatusCode, Json<SituationDetail>)> {
    let cmd = OuvrirSituation {
        signalement_id: e.signalement_id,
        source: lire("source", &e.source, SourceSignalement::parse)?,
        nature: lire("nature", &e.nature, NatureSituation::parse)?,
        protocole_phare: e.protocole_phare,
        referents: e.referents,
        cibles: e.cibles,
        auteurs: e.auteurs,
        temoins: e.temoins,
    };
    cree(
        st.ent
            .discipline_ouvrir_situation_for_actor(s.etablissement_id, s.user_id, &s.role, cmd)
            .await,
    )
}

#[derive(Deserialize, Default)]
struct ClosesQuery {
    #[serde(default)]
    closes: bool,
}

async fn situations(
    State(st): State<AppState>,
    s: EntSession,
    Query(q): Query<ClosesQuery>,
) -> Res<Json<Vec<SituationVue>>> {
    json(
        st.ent
            .discipline_situations_for_actor(s.etablissement_id, s.user_id, &s.role, q.closes)
            .await,
    )
}

async fn situation(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<SituationDetail>> {
    json(
        st.ent
            .discipline_situation_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

#[derive(Deserialize)]
struct PersonneEntree {
    eleve_id: Uuid,
    role: String,
}

#[derive(Serialize)]
struct IdSortie {
    id: Uuid,
}

async fn designer(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<PersonneEntree>,
) -> Res<(StatusCode, Json<IdSortie>)> {
    let role = lire("role", &e.role, RoleSituation::parse)?;
    cree(
        st.ent
            .discipline_situation_designer_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e.eleve_id,
                role,
            )
            .await
            .map(|id| IdSortie { id }),
    )
}

async fn retirer_personne(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .discipline_situation_retirer_personne_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct ReferentEntree {
    user_id: Uuid,
}

async fn ajouter_referent(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<ReferentEntree>,
) -> Res<(StatusCode, Json<IdSortie>)> {
    cree(
        st.ent
            .discipline_situation_ajouter_referent_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e.user_id,
            )
            .await
            .map(|id| IdSortie { id }),
    )
}

async fn retirer_referent(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, uid)): Path<(Uuid, Uuid)>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .discipline_situation_retirer_referent_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                uid,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct PrevoirEtapeEntree {
    etape: String,
    prevue_le: NaiveDate,
}

async fn prevoir_etape(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<PrevoirEtapeEntree>,
) -> Res<(StatusCode, Json<IdSortie>)> {
    let etape = lire("etape", &e.etape, EtapeSituation::parse)?;
    cree(
        st.ent
            .discipline_situation_prevoir_etape_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                etape,
                e.prevue_le,
            )
            .await
            .map(|id| IdSortie { id }),
    )
}

#[derive(Deserialize)]
struct FaireEtapeEntree {
    etape: String,
    note: Option<String>,
}

async fn faire_etape(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<FaireEtapeEntree>,
) -> Res<Json<SituationDetail>> {
    let etape = lire("etape", &e.etape, EtapeSituation::parse)?;
    json(
        st.ent
            .discipline_situation_faire_etape_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                etape,
                e.note.as_deref(),
            )
            .await,
    )
}

#[derive(Deserialize)]
struct FaitsEntree {
    le: NaiveDate,
}

async fn faits_etablis(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<FaitsEntree>,
) -> Res<Json<SituationDetail>> {
    json(
        st.ent
            .discipline_situation_faits_etablis_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e.le,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct SuiteEntree {
    nature: String,
    objet_id: Uuid,
    eleve_id: Uuid,
}

async fn lier_suite(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<SuiteEntree>,
) -> Res<Json<SituationDetail>> {
    let nature = lire("nature", &e.nature, LienSituation::parse)?;
    json(
        st.ent
            .discipline_situation_lier_suite_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                nature,
                e.objet_id,
                e.eleve_id,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct TransmissionEntree {
    destinataire: String,
    transmise_le: NaiveDate,
    reference: Option<String>,
    note: Option<String>,
}

async fn transmettre(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<TransmissionEntree>,
) -> Res<Json<SituationDetail>> {
    let dest = lire(
        "destinataire",
        &e.destinataire,
        DestinataireTransmission::parse,
    )?;
    json(
        st.ent
            .discipline_transmettre_situation_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                dest,
                e.transmise_le,
                e.reference.as_deref(),
                e.note.as_deref(),
            )
            .await,
    )
}

async fn famille_non_informee(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<MotifEntree>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .discipline_famille_non_informee_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &e.motif,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct EleveEntree {
    eleve_id: Uuid,
}

async fn informer_famille(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<EleveEntree>,
) -> Res<Json<InformationFamille>> {
    json(
        st.ent
            .discipline_informer_famille_cible_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e.eleve_id,
            )
            .await,
    )
}

#[derive(Deserialize)]
struct ClotureEntree {
    issue: String,
    bilan: String,
    point_suivi_le: NaiveDate,
}

async fn clore(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<ClotureEntree>,
) -> Res<Json<SituationDetail>> {
    let issue = lire("issue", &e.issue, IssueSituation::parse)?;
    json(
        st.ent
            .discipline_clore_situation_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                issue,
                &e.bilan,
                e.point_suivi_le,
            )
            .await,
    )
}

async fn point_suivi(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .discipline_point_suivi_fait_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

async fn autres(
    State(st): State<AppState>,
    s: EntSession,
    Path((id, eleve)): Path<(Uuid, Uuid)>,
) -> Res<Json<Vec<AutreSituation>>> {
    json(
        st.ent
            .discipline_autres_situations_auteur_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                eleve,
            )
            .await,
    )
}

// ── Éloignements et protection ─────────────────────────────────────────────────────────────────────────────

#[derive(Deserialize)]
struct EloignerEntree {
    situation_id: Uuid,
    eleve_x: Uuid,
    eleve_y: Uuid,
    portee: String,
    debut: NaiveDate,
    fin: Option<NaiveDate>,
}

async fn eloigner(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<EloignerEntree>,
) -> Res<(StatusCode, Json<EloignementVue>)> {
    let cmd = PoserEloignement {
        situation_id: e.situation_id,
        eleve_x: e.eleve_x,
        eleve_y: e.eleve_y,
        portee: lire("portee", &e.portee, PorteeEloignement::parse)?,
        debut: e.debut,
        fin: e.fin,
    };
    cree(
        st.ent
            .discipline_poser_eloignement_for_actor(s.etablissement_id, s.user_id, &s.role, cmd)
            .await,
    )
}

async fn lever(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<MotifEntree>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .discipline_lever_eloignement_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                &e.motif,
            )
            .await,
    )
}

async fn consignes(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<Consigne>>> {
    json(
        st.ent
            .discipline_consignes_eleve_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

#[derive(Deserialize)]
struct ProtegerEntree {
    situation_id: Uuid,
    eleve_id: Uuid,
    #[serde(rename = "type")]
    type_mesure: String,
    precision: Option<String>,
    responsable_user_id: Uuid,
    accord_recueilli_le: Option<NaiveDate>,
    debut: NaiveDate,
    fin: Option<NaiveDate>,
}

async fn proteger(
    State(st): State<AppState>,
    s: EntSession,
    Json(e): Json<ProtegerEntree>,
) -> Res<(StatusCode, Json<ProtectionVue>)> {
    let cmd = PoserProtection {
        situation_id: e.situation_id,
        eleve_id: e.eleve_id,
        type_mesure: lire("type", &e.type_mesure, TypeProtection::parse)?,
        precision: e.precision,
        responsable_user_id: e.responsable_user_id,
        accord_recueilli_le: e.accord_recueilli_le,
        debut: e.debut,
        fin: e.fin,
    };
    cree(
        st.ent
            .discipline_poser_protection_for_actor(s.etablissement_id, s.user_id, &s.role, cmd)
            .await,
    )
}

#[derive(Deserialize)]
struct FinEntree {
    fin: NaiveDate,
}

async fn terminer_protection(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
    Json(e): Json<FinEntree>,
) -> Res<StatusCode> {
    vide(
        st.ent
            .discipline_terminer_protection_for_actor(
                s.etablissement_id,
                s.user_id,
                &s.role,
                id,
                e.fin,
            )
            .await,
    )
}

async fn famille(
    State(st): State<AppState>,
    s: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<Vec<SituationFamille>>> {
    json(
        st.ent
            .discipline_situations_famille_for_actor(s.etablissement_id, s.user_id, &s.role, id)
            .await,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aller_retour<S: Serialize, T: serde::de::DeserializeOwned>(v: &S) -> T {
        serde_json::from_value(serde_json::to_value(v).unwrap()).unwrap()
    }

    /// Les vues serveur se relisent dans les types d'`ent-types` que l'écran web utilise : une dérive de champ casse ici.
    #[test]
    fn les_vues_serveur_se_relisent_dans_les_types_partages() {
        use ent_db::discipline_d9::{
            EtapeVue, LienVue, MesureFamille, PersonneSituationVue, ReferentVue, TransmissionVue,
        };
        use ent_types::discipline_d9 as t;
        let id = Uuid::nil();
        let jour = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let instant = chrono::DateTime::<chrono::Utc>::from_timestamp(1_790_000_000, 0).unwrap();
        let signalement = SignalementVue {
            id,
            numero: "SG-2026-001".into(),
            source: "famille".into(),
            nature: "cyberharcelement".into(),
            cadre: "en_ligne".into(),
            recit: "Des messages chaque soir".into(),
            eleve_id: Some(id),
            anonyme: true,
            signalant_nom: None,
            recu_le: instant,
            etat: "recu".into(),
            situation_id: None,
        };
        let lu: t::SignalementDto = aller_retour(&signalement);
        assert_eq!(
            (lu.cadre.as_str(), lu.anonyme, lu.signalant_nom),
            ("en_ligne", true, None)
        );
        let lu: t::AccuseSignalementDto = aller_retour(&AccuseSignalement {
            numero: "SG-1".into(),
            recu_le: instant,
            texte: "Merci".into(),
        });
        assert_eq!(lu.numero, "SG-1");
        let lu: t::MonSignalementDto = aller_retour(&MonSignalement {
            numero: "SG-1".into(),
            nature: "menace".into(),
            recu_le: instant,
        });
        assert_eq!(lu.nature, "menace");
        let situation = SituationVue {
            id,
            numero: "HA-2026-001".into(),
            source: "famille".into(),
            nature: "harcelement".into(),
            protocole: "phare".into(),
            sensible: false,
            etat: "evaluation".into(),
            faits_etablis_le: Some(jour),
            famille_non_informee: false,
            issue: None,
            close_le: None,
            bilan: None,
            point_suivi_le: Some(jour),
            point_suivi_fait_le: None,
            cree_le: instant,
        };
        let lu: t::SituationDto = aller_retour(&situation);
        assert_eq!(
            (lu.protocole.as_str(), lu.faits_etablis_le),
            ("phare", Some(jour))
        );
        let protection = ProtectionVue {
            id,
            eleve_id: id,
            type_mesure: "adulte_referent".into(),
            precision_texte: None,
            responsable_user_id: id,
            accord_recueilli_le: Some(jour),
            debut: jour,
            fin: None,
        };
        let json = serde_json::to_value(&protection).unwrap();
        assert!(
            json.get("type").is_some(),
            "le champ « type » garde son nom dans le JSON"
        );
        let lu: t::ProtectionDto = aller_retour(&protection);
        assert_eq!(lu.type_mesure, "adulte_referent");
        let eloignement = EloignementVue {
            id,
            eleve_a_id: id,
            eleve_b_id: id,
            portee: "messagerie".into(),
            origine_type: "situation".into(),
            origine_id: id,
            debut: jour,
            fin: None,
            leve_le: None,
        };
        let lu: t::EloignementDto = aller_retour(&eloignement);
        assert_eq!(lu.portee, "messagerie");
        let detail = SituationDetail {
            situation,
            signalement: Some(signalement),
            personnes: vec![PersonneSituationVue {
                id,
                eleve_id: id,
                prenom: "Camille".into(),
                nom: "Martin".into(),
                role: "cible".into(),
                debut: instant,
                fin: None,
            }],
            referents: vec![ReferentVue {
                id,
                user_id: id,
                nom: Some("Claire Durand".into()),
                debut: instant,
                fin: None,
            }],
            etapes: vec![EtapeVue {
                id,
                etape: "evaluation".into(),
                prevue_le: Some(jour),
                faite_le: None,
                note: None,
            }],
            protections: vec![protection],
            eloignements: vec![eloignement],
            liens: vec![LienVue {
                id,
                nature: "procedure".into(),
                objet_id: id,
                eleve_id: id,
            }],
            transmissions: vec![TransmissionVue {
                id,
                destinataire: "procureur".into(),
                transmise_le: jour,
                reference: None,
                note: None,
            }],
            suites_dues: vec![id],
        };
        let lu: t::SituationDetailDto = aller_retour(&detail);
        assert_eq!(
            (
                lu.personnes.len(),
                lu.referents.len(),
                lu.etapes.len(),
                lu.protections.len(),
                lu.eloignements.len()
            ),
            (1, 1, 1, 1, 1)
        );
        assert_eq!(
            (lu.liens.len(), lu.transmissions.len(), lu.suites_dues.len()),
            (1, 1, 1)
        );
        let lu: t::ConsigneDto = aller_retour(&Consigne {
            autre_eleve_id: id,
            autre_eleve: "Léo Petit".into(),
            portee: "classe".into(),
            depuis: jour,
            jusqu_au: None,
            texte: "Ne pas se placer à côté".into(),
        });
        assert_eq!(lu.autre_eleve, "Léo Petit");
        let lu: t::AutreSituationDto = aller_retour(&AutreSituation {
            numero: "HA-2025-004".into(),
            nature: "menace".into(),
            etat: "close".into(),
            cree_le: instant,
            faits_etablis: true,
        });
        assert!(lu.faits_etablis);
        let lu: t::SituationFamilleDto = aller_retour(&SituationFamille {
            numero: "HA-2026-001".into(),
            prise_en_charge: true,
            close: false,
            mesures: vec![MesureFamille {
                libelle: "Adulte référent".into(),
                debut: jour,
                fin: None,
            }],
        });
        assert_eq!(lu.mesures.len(), 1);
        let lu: t::InformationFamilleDto = aller_retour(&InformationFamille {
            texte: "Nous vous informons…".into(),
            etape_id: id,
        });
        assert_eq!(lu.texte, "Nous vous informons…");
        let lu: t::IdDto = aller_retour(&IdSortie { id });
        assert_eq!(lu.id, id);
    }

    /// Les corps que l'écran envoie se relisent dans les entrées du serveur : une dérive de champ casse ici.
    #[test]
    fn les_corps_de_l_ecran_se_relisent_dans_les_entrees_du_serveur() {
        use ent_types::discipline_d9 as t;
        let id = Uuid::nil();
        let jour = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let e: SignalerEntree = aller_retour(&t::SignalerBody {
            nature: "harcelement".into(),
            cadre: "etablissement".into(),
            recit: "x".into(),
            eleve_id: Some(id),
            anonyme: true,
            temoin: true,
        });
        assert!(e.anonyme && e.temoin);
        let e: OuvrirEntree = aller_retour(&t::OuvrirSituationBody {
            signalement_id: Some(id),
            source: "famille".into(),
            nature: "harcelement".into(),
            protocole_phare: false,
            referents: vec![id],
            cibles: vec![id],
            auteurs: vec![],
            temoins: vec![],
        });
        assert_eq!(
            (e.protocole_phare, e.referents.len(), e.cibles.len()),
            (false, 1, 1)
        );
        let e: PersonneEntree = aller_retour(&t::PersonneBody {
            eleve_id: id,
            role: "cible".into(),
        });
        assert_eq!(e.role, "cible");
        let e: ReferentEntree = aller_retour(&t::ReferentBody { user_id: id });
        assert_eq!(e.user_id, id);
        let e: PrevoirEtapeEntree = aller_retour(&t::PrevoirEtapeBody {
            etape: "evaluation".into(),
            prevue_le: jour,
        });
        assert_eq!(e.prevue_le, jour);
        let e: FaireEtapeEntree = aller_retour(&t::FaireEtapeBody {
            etape: "evaluation".into(),
            note: Some("n".into()),
        });
        assert_eq!(e.note.as_deref(), Some("n"));
        let e: FaitsEntree = aller_retour(&t::FaitsEtablisBody { le: jour });
        assert_eq!(e.le, jour);
        let e: SuiteEntree = aller_retour(&t::SuiteBody {
            nature: "procedure".into(),
            objet_id: id,
            eleve_id: id,
        });
        assert_eq!(e.nature, "procedure");
        let e: TransmissionEntree = aller_retour(&t::TransmissionBody {
            destinataire: "procureur".into(),
            transmise_le: jour,
            reference: Some("R".into()),
            note: None,
        });
        assert_eq!(e.reference.as_deref(), Some("R"));
        let e: EleveEntree = aller_retour(&t::EleveBody { eleve_id: id });
        assert_eq!(e.eleve_id, id);
        let e: ClotureEntree = aller_retour(&t::ClotureBody {
            issue: "resolue".into(),
            bilan: "b".into(),
            point_suivi_le: jour,
        });
        assert_eq!(e.issue, "resolue");
        let e: EloignerEntree = aller_retour(&t::EloignerBody {
            situation_id: id,
            eleve_x: id,
            eleve_y: id,
            portee: "classe".into(),
            debut: jour,
            fin: None,
        });
        assert_eq!(e.portee, "classe");
        let e: ProtegerEntree = aller_retour(&t::ProtegerBody {
            situation_id: id,
            eleve_id: id,
            type_mesure: "lieu_refuge".into(),
            precision: None,
            responsable_user_id: id,
            accord_recueilli_le: Some(jour),
            debut: jour,
            fin: None,
        });
        assert_eq!(e.type_mesure, "lieu_refuge");
        let e: FinEntree = aller_retour(&t::FinProtectionBody { fin: jour });
        assert_eq!(e.fin, jour);
        let e: MotifEntree = aller_retour(&t::MotifBody { motif: "m".into() });
        assert_eq!(e.motif, "m");
    }

    #[test]
    fn un_code_inconnu_est_un_422() {
        assert_eq!(
            lire("nature", "libre", NatureSituation::parse)
                .unwrap_err()
                .0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
        assert!(lire("nature", "harcelement", NatureSituation::parse).is_ok());
    }
}

#[cfg(test)]
mod tests_contrat_mobile {
    use chrono::TimeZone;
    use ent_db::discipline_d9::{AccuseSignalement, MonSignalement};
    use std::path::PathBuf;

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que le serveur sérialise.
    /// `ENT_ECRIRE_FIXTURES=1` les réécrit.
    fn verifier(nom: &str, route: &str, statut: u16, corps: serde_json::Value) {
        let attendu = serde_json::json!({ "route": route, "statut": statut, "corps": corps });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!(
            "../../contrat/mobile/signalement_harcelement/{nom}.json"
        ));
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
    fn fixtures_signalement_identiques_aux_types() {
        let le = chrono::Utc
            .with_ymd_and_hms(2026, 12, 14, 9, 30, 0)
            .unwrap();
        let a = AccuseSignalement {
            numero: "SIG-2026-001".into(),
            recu_le: le,
            texte: "Votre signalement est reçu.".into(),
        };
        verifier(
            "signaler",
            "POST /discipline/signalements",
            201,
            serde_json::to_value(a).unwrap(),
        );
        let m = MonSignalement {
            numero: "SIG-2026-001".into(),
            nature: "harcelement".into(),
            recu_le: le,
        };
        verifier(
            "miens",
            "GET /discipline/signalements/miens",
            200,
            serde_json::to_value(vec![m]).unwrap(),
        );
    }
}
