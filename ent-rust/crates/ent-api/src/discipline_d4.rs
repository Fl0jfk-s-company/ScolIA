//! Routes du lot D4 du socle 13 : exécution des sanctions (jours d'exclusion, états attendus publiés sans motif,
//! mesure de responsabilisation, mesure alternative, révocation et échéance du sursis), suspension conservatoire de
//! l'accès, accueil des exclus de la classe, liste du jour de l'accueil et remise contrôlée d'un élève.
//!
//! L'autorité est `ent-db` (`discipline_d4.rs`, actions `discipline.*` du catalogue D-017, dont
//! `discipline.execution.suivre` et `discipline.eleves.remettre`). **Aucun contrôle de rôle codé en dur ici** : une
//! référence inexistante, d'un autre établissement ou sans droit donne la même réponse. Les codes (nature, issue,
//! motif, présence…) sont lus par les listes fermées de `ent-discipline` : un code inconnu est un 422.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::{NaiveDate, NaiveTime};
use ent_db::discipline_d2::NouvelleSeance;
use ent_db::discipline_d4::{
    EtatDuJour, ExecutionASuivre, ExecutionVue, GesteResponsabilisation, IssueAlternativeCmd,
    ListeAccueil, ListeDuJour, NouvelleStructure, PrevoirResponsabilisation, RemettreEleve,
    RemiseVue, ResponsabilisationVue, RevoquerSursis, SeanceAccueil, StructureVue, SuspendreAcces,
    SuspensionVue,
};
use ent_discipline::{
    CategorieSanction, IssueAlternative, MotifRemiseEleve, MotifSuspension, NatureStructure,
    PresenceAccueil, QualiteSuspendu,
};
use serde::Deserialize;
use uuid::Uuid;

use crate::auth::EntSession;
use crate::routes::map_db;
use crate::AppState;

type Res<T> = Result<T, (StatusCode, String)>;

pub fn routes() -> Router<AppState> {
    Router::new()
        // Annuaire des structures partenaires (DIS-104)
        .route(
            "/discipline/structures",
            get(structures).post(enregistrer_structure),
        )
        .route(
            "/discipline/structures/{id}/retirer",
            post(retirer_structure),
        )
        // Exécution d'une sanction
        .route("/discipline/execution", get(a_suivre))
        .route("/discipline/execution/etats-attendus", get(etats_attendus))
        .route("/discipline/sanctions/{id}/execution", get(execution))
        .route(
            "/discipline/sanctions/{id}/responsabilisations",
            post(prevoir_responsabilisation),
        )
        .route(
            "/discipline/sanctions/{id}/alternative",
            post(issue_alternative),
        )
        .route(
            "/discipline/sanctions/{id}/revocation",
            post(revoquer_sursis),
        )
        .route(
            "/discipline/responsabilisations/{id}/gestes",
            post(geste_responsabilisation),
        )
        // Suspension conservatoire de l'accès (R421-12-1)
        .route(
            "/discipline/suspensions",
            get(suspensions_en_cours).post(suspendre_acces),
        )
        .route("/discipline/suspensions/{id}", post(geste_suspension))
        // Accueil des exclus de la classe
        .route(
            "/discipline/accueil/seances",
            get(seances_accueil).post(creer_seance_accueil),
        )
        .route("/discipline/accueil/seances/{id}", get(liste_accueil))
        .route(
            "/discipline/accueil/seances/{id}/eleves",
            post(affecter_accueil),
        )
        .route("/discipline/accueil/{id}/pointer", post(pointer_accueil))
        // Accueil de l'établissement : liste du jour et remise contrôlée
        .route("/discipline/accueil/liste-du-jour", get(liste_du_jour))
        .route("/discipline/remises", post(remettre_eleve))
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

// ---------------------------------------------------------------------------------------------------------------
// Structures partenaires
// ---------------------------------------------------------------------------------------------------------------

async fn structures(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<StructureVue>>> {
    state
        .ent
        .discipline_structures_for_actor(session.etablissement_id, session.user_id, &session.role)
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct StructureEntree {
    nom: String,
    nature: String,
    contact_professionnel: Option<String>,
}

async fn enregistrer_structure(
    State(state): State<AppState>,
    session: EntSession,
    Json(s): Json<StructureEntree>,
) -> Res<(StatusCode, Json<StructureVue>)> {
    let cmd = NouvelleStructure {
        nom: s.nom,
        nature: lire("nature", &s.nature, NatureStructure::parse)?,
        contact_professionnel: s.contact_professionnel,
    };
    state
        .ent
        .discipline_enregistrer_structure_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            cmd,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn retirer_structure(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<StructureVue>> {
    state
        .ent
        .discipline_retirer_structure_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Exécution
// ---------------------------------------------------------------------------------------------------------------

async fn a_suivre(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<ExecutionASuivre>> {
    state
        .ent
        .discipline_execution_a_suivre_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct Jour {
    jour: NaiveDate,
}

async fn etats_attendus(
    State(state): State<AppState>,
    session: EntSession,
    Query(j): Query<Jour>,
) -> Res<Json<Vec<EtatDuJour>>> {
    state
        .ent
        .discipline_etats_attendus_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            j.jour,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

async fn execution(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ExecutionVue>> {
    state
        .ent
        .discipline_execution_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct ResponsabilisationEntree {
    structure_id: Option<Uuid>,
    activite: String,
    lieu: Option<String>,
    referent_user_id: Option<Uuid>,
    #[serde(default)]
    hors_temps_scolaire: bool,
    heures_prevues: Option<i16>,
    debut: NaiveDate,
    fin: NaiveDate,
}

async fn prevoir_responsabilisation(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<ResponsabilisationEntree>,
) -> Res<(StatusCode, Json<ResponsabilisationVue>)> {
    let cmd = PrevoirResponsabilisation {
        structure_id: r.structure_id,
        activite: r.activite,
        lieu: r.lieu,
        referent_user_id: r.referent_user_id,
        hors_temps_scolaire: r.hors_temps_scolaire,
        heures_prevues: r.heures_prevues,
        debut: r.debut,
        fin: r.fin,
    };
    state
        .ent
        .discipline_prevoir_responsabilisation_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            cmd,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

/// Un geste sur une responsabilisation : `accord`, `convention`, `commencer`, `heures`, `attestation`,
/// `realisee` ou `non_realisee`.
#[derive(Deserialize)]
struct GesteEntree {
    geste: String,
    le: Option<NaiveDate>,
    jour: Option<NaiveDate>,
    heures: Option<i16>,
    motif: Option<String>,
}

fn manquant(champ: &str) -> (StatusCode, String) {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        format!("{champ} : obligatoire pour ce geste"),
    )
}

fn geste_responsabilisation_de(g: GesteEntree) -> Res<GesteResponsabilisation> {
    Ok(match g.geste.as_str() {
        "accord" => GesteResponsabilisation::Accord {
            le: g.le.ok_or_else(|| manquant("le"))?,
        },
        "convention" => GesteResponsabilisation::Convention {
            le: g.le.ok_or_else(|| manquant("le"))?,
        },
        "commencer" => GesteResponsabilisation::Commencer,
        "heures" => GesteResponsabilisation::Heures {
            jour: g.jour.ok_or_else(|| manquant("jour"))?,
            heures: g.heures.ok_or_else(|| manquant("heures"))?,
        },
        "attestation" => GesteResponsabilisation::Attestation {
            le: g.le.ok_or_else(|| manquant("le"))?,
        },
        "realisee" => GesteResponsabilisation::Realisee,
        "non_realisee" => GesteResponsabilisation::NonRealisee {
            motif: g.motif.ok_or_else(|| manquant("motif"))?,
        },
        _ => return Err(code_inconnu("geste")),
    })
}

async fn geste_responsabilisation(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(g): Json<GesteEntree>,
) -> Res<Json<ResponsabilisationVue>> {
    let geste = geste_responsabilisation_de(g)?;
    state
        .ent
        .discipline_responsabilisation_geste_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            geste,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct AlternativeEntree {
    issue: String,
    engagement_signe_le: Option<NaiveDate>,
    motif: Option<String>,
    debut: Option<NaiveDate>,
}

async fn issue_alternative(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<AlternativeEntree>,
) -> Res<Json<ExecutionVue>> {
    let cmd = IssueAlternativeCmd {
        issue: lire("issue", &a.issue, IssueAlternative::parse)?,
        engagement_signe_le: a.engagement_signe_le,
        motif: a.motif,
        debut: a.debut,
    };
    state
        .ent
        .discipline_issue_alternative_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            cmd,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct RevocationEntree {
    procedure_id: Uuid,
    nouvelle_sanction_id: Option<Uuid>,
    niveau_nouveaux_faits: String,
    motivation: String,
    debut: Option<NaiveDate>,
}

async fn revoquer_sursis(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(r): Json<RevocationEntree>,
) -> Res<Json<ExecutionVue>> {
    let cmd = RevoquerSursis {
        procedure_id: r.procedure_id,
        nouvelle_sanction_id: r.nouvelle_sanction_id,
        niveau_nouveaux_faits: lire(
            "niveau_nouveaux_faits",
            &r.niveau_nouveaux_faits,
            CategorieSanction::parse,
        )?,
        motivation: r.motivation,
        debut: r.debut,
    };
    state
        .ent
        .discipline_revoquer_sursis_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            cmd,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Suspension conservatoire de l'accès
// ---------------------------------------------------------------------------------------------------------------

async fn suspensions_en_cours(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<Vec<SuspensionVue>>> {
    state
        .ent
        .discipline_suspensions_en_cours_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct SuspensionEntree {
    qualite: String,
    eleve_id: Uuid,
    personne_id: Option<Uuid>,
    debut: NaiveDate,
    fin: NaiveDate,
    motif: String,
    saisine_dasen_le: Option<NaiveDate>,
}

async fn suspendre_acces(
    State(state): State<AppState>,
    session: EntSession,
    Json(s): Json<SuspensionEntree>,
) -> Res<(StatusCode, Json<SuspensionVue>)> {
    let cmd = SuspendreAcces {
        qualite: lire("qualite", &s.qualite, QualiteSuspendu::parse)?,
        eleve_id: s.eleve_id,
        personne_id: s.personne_id,
        debut: s.debut,
        fin: s.fin,
        motif: lire("motif", &s.motif, MotifSuspension::parse)?,
        saisine_dasen_le: s.saisine_dasen_le,
    };
    state
        .ent
        .discipline_suspendre_acces_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            cmd,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[derive(Deserialize)]
struct GesteSuspensionEntree {
    saisine_dasen_le: Option<NaiveDate>,
    #[serde(default)]
    lever: bool,
}

async fn geste_suspension(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(g): Json<GesteSuspensionEntree>,
) -> Res<Json<SuspensionVue>> {
    state
        .ent
        .discipline_suspension_geste_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            g.saisine_dasen_le,
            g.lever,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Accueil des exclus de la classe
// ---------------------------------------------------------------------------------------------------------------

#[derive(Deserialize)]
struct Periode {
    du: NaiveDate,
    au: NaiveDate,
}

async fn seances_accueil(
    State(state): State<AppState>,
    session: EntSession,
    Query(p): Query<Periode>,
) -> Res<Json<Vec<SeanceAccueil>>> {
    state
        .ent
        .discipline_seances_accueil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            p.du,
            p.au,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct SeanceEntree {
    jour: NaiveDate,
    heure_debut: NaiveTime,
    heure_fin: NaiveTime,
    salle_id: Option<Uuid>,
    lieu_texte: Option<String>,
    surveillant_user_id: Option<Uuid>,
    capacite: i16,
}

async fn creer_seance_accueil(
    State(state): State<AppState>,
    session: EntSession,
    Json(s): Json<SeanceEntree>,
) -> Res<(StatusCode, Json<SeanceAccueil>)> {
    let cmd = NouvelleSeance {
        jour: s.jour,
        heure_debut: s.heure_debut,
        heure_fin: s.heure_fin,
        salle_id: s.salle_id,
        lieu_texte: s.lieu_texte,
        surveillant_user_id: s.surveillant_user_id,
        capacite: s.capacite,
    };
    state
        .ent
        .discipline_creer_seance_accueil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            cmd,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

async fn liste_accueil(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
) -> Res<Json<ListeAccueil>> {
    state
        .ent
        .discipline_liste_accueil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct AffectationEntree {
    sanction_id: Uuid,
    #[serde(default)]
    travail_prevu: bool,
}

async fn affecter_accueil(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(a): Json<AffectationEntree>,
) -> Res<Json<ListeAccueil>> {
    state
        .ent
        .discipline_affecter_accueil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            a.sanction_id,
            a.travail_prevu,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct PointageEntree {
    presence: String,
}

async fn pointer_accueil(
    State(state): State<AppState>,
    session: EntSession,
    Path(id): Path<Uuid>,
    Json(p): Json<PointageEntree>,
) -> Res<Json<ListeAccueil>> {
    let presence = lire("presence", &p.presence, PresenceAccueil::parse)?;
    state
        .ent
        .discipline_pointer_accueil_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            id,
            presence,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

// ---------------------------------------------------------------------------------------------------------------
// Accueil de l'établissement
// ---------------------------------------------------------------------------------------------------------------

/// Liste du jour de l'accueil : noms et classes seulement, jamais de motif (R-DS41).
async fn liste_du_jour(
    State(state): State<AppState>,
    session: EntSession,
) -> Res<Json<ListeDuJour>> {
    state
        .ent
        .discipline_liste_du_jour_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
        )
        .await
        .map(Json)
        .map_err(map_db)
}

#[derive(Deserialize)]
struct RemiseEntree {
    eleve_id: Uuid,
    motif: String,
    personne_id: Option<Uuid>,
    sortie_id: Option<Uuid>,
}

async fn remettre_eleve(
    State(state): State<AppState>,
    session: EntSession,
    Json(r): Json<RemiseEntree>,
) -> Res<(StatusCode, Json<RemiseVue>)> {
    let cmd = RemettreEleve {
        eleve_id: r.eleve_id,
        motif: lire("motif", &r.motif, MotifRemiseEleve::parse)?,
        personne_id: r.personne_id,
        sortie_id: r.sortie_id,
    };
    state
        .ent
        .discipline_remettre_eleve_for_actor(
            session.etablissement_id,
            session.user_id,
            &session.role,
            cmd,
        )
        .await
        .map(|v| (StatusCode::CREATED, Json(v)))
        .map_err(map_db)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(geste: &str) -> GesteEntree {
        GesteEntree {
            geste: geste.into(),
            le: None,
            jour: None,
            heures: None,
            motif: None,
        }
    }

    /// Les vues serveur se relisent dans les types d'`ent-types` que l'écran web utilise : une dérive de champ casse ici.
    #[test]
    fn les_vues_serveur_se_relisent_dans_les_types_partages() {
        use ent_db::discipline_d4::LigneAccueil;
        use ent_types::discipline_d4 as t;
        let id = Uuid::nil();
        let jour = NaiveDate::from_ymd_opt(2026, 12, 7).unwrap();
        let instant = chrono::DateTime::<chrono::Utc>::from_timestamp(1_790_000_000, 0).unwrap();
        let resp = ResponsabilisationVue {
            id,
            sanction_id: id,
            eleve_id: id,
            origine: "sanction".into(),
            structure_id: None,
            structure_nom: None,
            activite: "Aide à la bibliothèque".into(),
            lieu: None,
            referent_user_id: None,
            hors_temps_scolaire: false,
            accord_requis: false,
            accord_recueilli_le: None,
            accord_par: None,
            convention_signee_le: None,
            heures_prevues: 4,
            heures_realisees: 0,
            debut: jour,
            fin: jour,
            attestation_recue_le: None,
            etat: "prevue".into(),
        };
        let lu: t::ResponsabilisationDto =
            serde_json::from_value(serde_json::to_value(&resp).unwrap()).unwrap();
        assert_eq!(lu.activite, "Aide à la bibliothèque");
        let suivre = ExecutionASuivre {
            responsabilisations: vec![resp],
            alternatives: vec![],
            responsabilisations_a_prevoir: vec![id],
            sursis_en_cours: vec![],
        };
        let lu: t::ExecutionASuivreDto =
            serde_json::from_value(serde_json::to_value(&suivre).unwrap()).unwrap();
        assert_eq!(
            (
                lu.responsabilisations.len(),
                lu.responsabilisations_a_prevoir.len()
            ),
            (1, 1)
        );
        let seance = SeanceAccueil {
            id,
            jour,
            debut: instant,
            fin: instant,
            lieu: Some("Salle 4".into()),
            surveillant_user_id: None,
            capacite: 6,
            accueillis: 2,
            etat: "prevue".into(),
        };
        let liste = ListeAccueil {
            seance,
            eleves: vec![LigneAccueil {
                id,
                eleve_id: id,
                eleve_nom: "Camille Martin".into(),
                classe: Some("4B".into()),
                travail_prevu: true,
                presence: None,
            }],
        };
        let lu: t::ListeAccueilDto =
            serde_json::from_value(serde_json::to_value(&liste).unwrap()).unwrap();
        assert_eq!((lu.seance.capacite, lu.eleves.len()), (6, 1));
        let jourl = ListeDuJour {
            jour,
            eleves: vec![],
            parents: vec![],
        };
        let lu: t::ListeDuJourDto =
            serde_json::from_value(serde_json::to_value(&jourl).unwrap()).unwrap();
        assert_eq!(lu.jour, jour);
        let sus = SuspensionVue {
            id,
            qualite: "eleve".into(),
            eleve_id: id,
            personne_id: None,
            debut: jour,
            fin: jour,
            motif_code: "menaces".into(),
            saisine_dasen_le: None,
            levee_le: None,
        };
        let lu: t::SuspensionDto =
            serde_json::from_value(serde_json::to_value(&sus).unwrap()).unwrap();
        assert_eq!(lu.motif_code, "menaces");
        let etat = EtatDuJour {
            eleve_id: id,
            etat: ent_discipline::EtatAttendu::ExcluClasse,
            service: None,
            acces_interdit: false,
        };
        let lu: t::EtatDuJourDto =
            serde_json::from_value(serde_json::to_value(&etat).unwrap()).unwrap();
        assert_eq!(lu.etat, "exclu_classe");
    }

    #[test]
    fn un_geste_inconnu_ou_incomplet_est_un_422() {
        assert_eq!(
            geste_responsabilisation_de(g("effacer")).unwrap_err().0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
        assert_eq!(
            geste_responsabilisation_de(g("accord")).unwrap_err().0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
        assert_eq!(
            geste_responsabilisation_de(g("heures")).unwrap_err().0,
            StatusCode::UNPROCESSABLE_ENTITY
        );
        assert!(matches!(
            geste_responsabilisation_de(g("commencer")),
            Ok(GesteResponsabilisation::Commencer)
        ));
    }
}
