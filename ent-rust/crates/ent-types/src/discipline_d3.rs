//! Discipline (socle 13, lot D3) : procédure disciplinaire (vues et commandes de la vie scolaire et du chef
//! d'établissement). JSON des structures d'`ent-db::discipline_d3` (champs inconnus ignorés, codes en chaînes). Aucune
//! logique métier : les délais, obligations d'engagement et de saisine, pièces manquantes avant de décider, droits et
//! transitions d'état sont calculés et décidés par le serveur.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcedureEnCoursDto {
    pub id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub eleve: String,
    pub etat: String,
    pub instance: String,
    pub engagee_le: DateTime<Utc>,
    pub decision_possible_le: Option<NaiveDate>,
    pub mesure_fin: Option<NaiveDate>,
    pub engagement_obligatoire: Option<String>,
    pub saisine_obligatoire: Option<String>,
}

/// Incident dont l'engagement d'une procédure est dû (R421-10-1).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngagementDuDto {
    pub incident_id: Uuid,
    pub incident_numero: String,
    pub eleve_id: Uuid,
    pub eleve: String,
    pub engagement: Option<String>,
    pub saisine: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeProcedureDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub incident_id: Option<Uuid>,
    pub motif: String,
    pub demandee_par: Uuid,
    pub demandee_le: DateTime<Utc>,
    pub reponse: Option<String>,
    pub reponse_motif: Option<String>,
    pub repondue_le: Option<DateTime<Utc>>,
    pub procedure_id: Option<Uuid>,
}

/// `POST /discipline/procedures/demandes` (vie scolaire → chef d'établissement).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemanderProcedureBody {
    pub eleve_id: Uuid,
    pub incident_id: Option<Uuid>,
    pub motif: String,
}

/// Corps portant un seul motif (renoncer à une demande, annuler une sanction…).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MotifBody {
    pub motif: String,
}

/// `POST /discipline/procedures` (chef d'établissement).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngagerProcedureBody {
    pub eleve_id: Uuid,
    pub incident_ids: Vec<Uuid>,
    pub faits_reproches: String,
    pub demande_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DestinataireDto {
    pub id: Uuid,
    pub qualite: String,
    pub user_id: Option<Uuid>,
    pub nom: Option<String>,
    pub qualite_libre: Option<String>,
    pub raison: String,
    pub retire_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcedureEngageeDto {
    pub id: Uuid,
    pub numero: String,
    pub engagement_obligatoire: Option<String>,
    pub saisine_obligatoire: Option<String>,
    #[serde(default)]
    pub destinataires: Vec<DestinataireDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceProcedureDto {
    pub id: Uuid,
    pub nature: String,
    pub contenu: String,
    pub emise_le: DateTime<Utc>,
    pub sanction_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExemplaireDto {
    pub id: Uuid,
    pub piece_id: Uuid,
    pub nature: String,
    pub destinataire_id: Uuid,
    pub qualite: String,
    pub nom: Option<String>,
    pub mode: String,
    pub etat: String,
    pub numero_envoi: Option<String>,
    pub presentee_le: Option<DateTime<Utc>>,
    pub distribuee_le: Option<DateTime<Utc>>,
    pub date_retenue: Option<DateTime<Utc>>,
    pub date_declaree: bool,
    pub bordereau_id: Option<Uuid>,
    pub protegee: bool,
    pub emise_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefenseDto {
    pub id: Uuid,
    pub nature: String,
    pub par_la_famille: bool,
    pub texte: Option<String>,
    pub presents: Option<String>,
    pub copie_remise: Option<bool>,
    pub document_id: Option<Uuid>,
    pub tenue_le: DateTime<Utc>,
    pub saisie_declaree: bool,
    pub interprete_libelle: Option<String>,
    pub interprete_langue: Option<String>,
    pub cree_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MesureConservatoireDto {
    pub id: Uuid,
    pub fondement: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub motif: String,
    pub prononcee_le: DateTime<Utc>,
    pub levee_le: Option<DateTime<Utc>>,
    pub levee_motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SanctionDto {
    pub id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub procedure_id: Uuid,
    pub categorie: String,
    pub service: Option<String>,
    pub duree_jours: Option<i16>,
    pub debut: Option<NaiveDate>,
    pub fin: Option<NaiveDate>,
    pub heures_responsabilisation: Option<i16>,
    pub sursis: String,
    pub sursis_jours: Option<i16>,
    pub revocable_jusqu_au: Option<NaiveDate>,
    pub alternative_proposee: bool,
    pub decision_le: NaiveDate,
    pub motivation: Option<String>,
    pub notifiee_le: Option<DateTime<Utc>>,
    pub recours_jusqu_au: Option<NaiveDate>,
    pub etat: String,
    pub efface_regle: String,
    pub efface_prevu_le: Option<NaiveDate>,
}

/// Frise des délais, calculée par le serveur.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FriseDto {
    pub engagee_le: DateTime<Utc>,
    pub information_emise_le: Option<DateTime<Utc>>,
    pub notification_effective_le: Option<DateTime<Utc>>,
    pub fin_delai_defense: Option<NaiveDate>,
    pub decision_possible_le: Option<NaiveDate>,
    pub mesure_debut: Option<NaiveDate>,
    pub mesure_fin: Option<NaiveDate>,
    pub decision_le: Option<NaiveDate>,
    pub notifiee_le: Option<DateTime<Utc>>,
    pub recours_jusqu_au: Option<NaiveDate>,
    pub efface_prevu_le: Option<NaiveDate>,
}

/// Ce qu'il manque avant de décider (le serveur le calcule et reste juge).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManqueDto {
    pub code: String,
    pub message: String,
}

/// Alerte non bloquante montrée au décideur.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlerteDecisionDto {
    pub code: String,
    pub message: String,
    pub objet_id: Option<Uuid>,
}

/// `GET /discipline/procedures/{id}` : le dossier de la procédure.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcedureDto {
    pub id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub cadre: String,
    pub instance: String,
    pub etat: String,
    pub etat_libelle: String,
    pub etat_motif: Option<String>,
    pub faits_reproches: String,
    pub engagement_obligatoire: Option<String>,
    pub saisine_obligatoire: Option<String>,
    pub delai_defense_jours: i16,
    pub jours_mode: String,
    #[serde(default)]
    pub incidents: Vec<Uuid>,
    #[serde(default)]
    pub destinataires: Vec<DestinataireDto>,
    #[serde(default)]
    pub pieces: Vec<PieceProcedureDto>,
    #[serde(default)]
    pub exemplaires: Vec<ExemplaireDto>,
    #[serde(default)]
    pub defense: Vec<DefenseDto>,
    #[serde(default)]
    pub mesures: Vec<MesureConservatoireDto>,
    pub sanction: Option<SanctionDto>,
    pub frise: FriseDto,
    #[serde(default)]
    pub avant_de_decider: Vec<ManqueDto>,
    #[serde(default)]
    pub alertes: Vec<AlerteDecisionDto>,
    pub referent_pps_informe_le: Option<DateTime<Utc>>,
    pub silence_explique_le: Option<DateTime<Utc>>,
}

/// `POST /discipline/procedures/{id}/terminer` : `classer`, `abandonner`, `suspendre` ou `reprendre`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminerBody {
    pub geste: String,
    pub motif: Option<String>,
}

// ─── D3b : pièces, défense, mesures conservatoires, décision ───

/// Mode de remise propre à un destinataire (sinon le mode par défaut de la pièce).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModeDestinataireBody {
    pub destinataire_id: Uuid,
    pub mode: String,
}

/// `POST /discipline/procedures/{id}/pieces` : émettre une pièce (information préalable, notification…).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmettrePieceBody {
    pub nature: String,
    pub mode: String,
    #[serde(default)]
    pub modes: Vec<ModeDestinataireBody>,
    #[serde(default)]
    pub proteges: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceEmiseDto {
    pub piece_id: Uuid,
    pub nature: String,
    #[serde(default)]
    pub exemplaires: Vec<ExemplaireDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct InterpreteBody {
    pub nom: String,
    pub langue: String,
}

/// `POST /discipline/procedures/{id}/defense` : consigner la défense (orale, écrite, silence…).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefenseBody {
    pub nature: String,
    pub texte: Option<String>,
    pub presents: Option<String>,
    pub copie_remise: Option<bool>,
    pub document_id: Option<Uuid>,
    pub tenue_le: Option<DateTime<Utc>>,
    pub interprete: Option<InterpreteBody>,
}

/// `POST /discipline/procedures/{id}/mesures` : mesure conservatoire pendant le délai de défense.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MesureBody {
    pub fondement: String,
    pub fin: NaiveDate,
    pub motif: String,
    pub mode: String,
    pub portee: Option<String>,
}

/// `POST /discipline/mesures/{id}/lever`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LeverMesureBody {
    pub motif: String,
    pub mode: String,
}

/// `POST /discipline/procedures/{id}/decision` : la décision du chef d'établissement.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecisionBody {
    pub categorie: String,
    pub service: Option<String>,
    pub duree_jours: Option<i16>,
    pub debut: Option<NaiveDate>,
    pub heures: Option<i16>,
    pub sursis: String,
    pub sursis_jours: Option<i16>,
    pub revocable_jusqu_au: Option<NaiveDate>,
    pub alternative_proposee: bool,
    pub motivation: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SanctionPrononceeDto {
    pub sanction: SanctionDto,
    #[serde(default)]
    pub alertes: Vec<AlerteDecisionDto>,
}

// ─── D3c : preuves de remise et demandes de saisine ───

/// `POST /discipline/exemplaires/{id}/remise` : enregistrer le fait de remise (présentation, distribution, refus…).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemiseBody {
    pub etat: String,
    pub le: Option<DateTime<Utc>>,
    pub numero_envoi: Option<String>,
    pub preuve_document_id: Option<Uuid>,
    pub temoin_user_id: Option<Uuid>,
}

/// Demande écrite de saisine du conseil de discipline (D511-30).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DemandeSaisineDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub demandeur_user_id: Uuid,
    pub objet: String,
    pub demandee_le: DateTime<Utc>,
    pub reponse_due_le: NaiveDate,
    pub reponse: Option<String>,
    pub motivation: Option<String>,
    pub repondue_le: Option<DateTime<Utc>>,
    pub procedure_id: Option<Uuid>,
}

/// `POST /discipline/saisines/{id}/repondre` : saisir le conseil (procédure) ou refuser (motivation obligatoire).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReponseSaisineBody {
    pub saisir: Option<Uuid>,
    pub motivation: Option<String>,
}

// ─── Vue de la famille et de l'élève ───

/// Pièce adressée à la famille ou à l'élève, avec « vos droits » (écrits par le serveur).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PieceFamilleDto {
    pub exemplaire_id: Uuid,
    pub nature: String,
    pub titre: String,
    pub contenu: String,
    pub vos_droits: String,
    pub emise_le: DateTime<Utc>,
    pub mode: String,
    pub etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SanctionFamilleDto {
    pub categorie: String,
    pub libelle: String,
    pub duree_jours: Option<i16>,
    pub debut: Option<NaiveDate>,
    pub fin: Option<NaiveDate>,
    pub sursis: String,
    pub decision_le: NaiveDate,
    pub recours_jusqu_au: Option<NaiveDate>,
    pub efface_prevu_le: Option<NaiveDate>,
}

/// `GET /eleves/{id}/discipline/procedures-famille` : la procédure vue par l'élève et ses représentants.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcedureFamilleDto {
    pub id: Uuid,
    pub numero: String,
    pub etat: String,
    pub qualite: String,
    pub faits_reproches: Option<String>,
    pub notification_effective_le: Option<DateTime<Utc>>,
    pub fin_delai_defense: Option<NaiveDate>,
    pub decision_possible_le: Option<NaiveDate>,
    pub peut_deposer: bool,
    #[serde(default)]
    pub pieces: Vec<PieceFamilleDto>,
    #[serde(default)]
    pub mes_observations: Vec<DefenseDto>,
    pub sanction: Option<SanctionFamilleDto>,
}

/// `POST /discipline/procedures/{id}/observations` : observations écrites ou demande de rendez-vous.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservationsBody {
    pub nature: String,
    pub texte: String,
}

#[cfg(test)]
mod tests_contrat_mobile {
    use super::*;
    use chrono::TimeZone;
    use std::path::PathBuf;

    /// Les fixtures lues par les applis (Kotlin et Swift) sont exactement ce que ces types sérialisent.
    /// `ENT_ECRIRE_FIXTURES=1` les réécrit.
    fn verifier(module: &str, nom: &str, route: &str, statut: u16, corps: serde_json::Value) {
        let attendu = serde_json::json!({ "route": route, "statut": statut, "corps": corps });
        let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../../contrat/mobile/{module}/{nom}.json"));
        if std::env::var("ENT_ECRIRE_FIXTURES").is_ok() {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, serde_json::to_string_pretty(&attendu).unwrap() + "\n").unwrap();
        }
        let lu: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{p:?} : {e}")),
        )
        .unwrap();
        assert_eq!(lu, attendu, "fixture {module}/{nom}");
    }

    fn observation() -> DefenseDto {
        DefenseDto {
            id: Uuid::from_u128(0x32),
            nature: "ecrite".into(),
            par_la_famille: true,
            texte: Some("Notre fils reconnait les paroles mais conteste leur gravite.".into()),
            presents: None,
            copie_remise: None,
            document_id: None,
            tenue_le: Utc.with_ymd_and_hms(2027, 3, 10, 18, 45, 0).unwrap(),
            saisie_declaree: false,
            interprete_libelle: None,
            interprete_langue: None,
            cree_le: Utc.with_ymd_and_hms(2027, 3, 10, 18, 45, 0).unwrap(),
        }
    }

    #[test]
    fn fixtures_mobiles_identiques_aux_types() {
        let jour = |m, j| NaiveDate::from_ymd_opt(2027, m, j).unwrap();
        let procedures = vec![
            ProcedureFamilleDto {
                id: Uuid::from_u128(0x30),
                numero: "PRO-2027-0003".into(),
                etat: "Information envoyée".into(),
                qualite: "representant_legal".into(),
                faits_reproches: Some("Violence verbale envers un membre du personnel.".into()),
                notification_effective_le: Some(Utc.with_ymd_and_hms(2027, 3, 9, 8, 0, 0).unwrap()),
                fin_delai_defense: Some(jour(3, 21)),
                decision_possible_le: Some(jour(3, 22)),
                peut_deposer: true,
                pieces: vec![PieceFamilleDto {
                    exemplaire_id: Uuid::from_u128(0x31),
                    nature: "information_engagement".into(),
                    titre: "Information d'engagement".into(),
                    contenu: "Une procedure disciplinaire est engagee.".into(),
                    vos_droits: "Vous pouvez presenter votre defense et consulter le dossier."
                        .into(),
                    emise_le: Utc.with_ymd_and_hms(2027, 3, 9, 8, 0, 0).unwrap(),
                    mode: "coffre".into(),
                    etat: "distribuee".into(),
                }],
                mes_observations: vec![observation()],
                sanction: None,
            },
            ProcedureFamilleDto {
                id: Uuid::from_u128(0x33),
                numero: "PRO-2027-0001".into(),
                etat: "Décision rendue".into(),
                qualite: "responsable_informe".into(),
                faits_reproches: None,
                notification_effective_le: None,
                fin_delai_defense: None,
                decision_possible_le: None,
                peut_deposer: false,
                pieces: vec![],
                mes_observations: vec![],
                sanction: Some(SanctionFamilleDto {
                    categorie: "exclusion_temporaire".into(),
                    libelle: "Exclusion temporaire".into(),
                    duree_jours: Some(2),
                    debut: Some(jour(2, 10)),
                    fin: Some(jour(2, 11)),
                    sursis: "non".into(),
                    decision_le: jour(2, 5),
                    recours_jusqu_au: Some(jour(2, 19)),
                    efface_prevu_le: None,
                }),
            },
        ];
        verifier(
            "discipline_famille",
            "procedures",
            "GET /eleves/{id}/discipline/procedures-famille",
            200,
            serde_json::to_value(procedures).unwrap(),
        );
        verifier(
            "discipline_famille",
            "observations",
            "POST /discipline/procedures/{id}/observations",
            201,
            serde_json::to_value(observation()).unwrap(),
        );
    }
}
