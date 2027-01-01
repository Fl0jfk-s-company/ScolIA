//! Discipline (socle 13, lots D5 et D6) : conseil de discipline, avis du conseil consultatif et recours. Routes
//! d'`ent-api/src/discipline_d5.rs` ; les types reprennent les champs JSON des vues d'`ent-db`
//! (`discipline_d5.rs`, `discipline_d6.rs`). Les droits, délais, quorum, votes et transitions sont décidés par le
//! serveur.

use chrono::{DateTime, NaiveDate, Utc};
use ent_types::discipline_d3::{
    AlerteDecisionDto, DecisionBody, ExemplaireDto, ProcedureDto, SanctionDto,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

const BASE: &str = "/discipline/conseil";

fn corps<T: Serialize>(valeur: &T) -> Result<Option<Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

// ─── Vues ───

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MembreVue {
    pub id: Uuid,
    pub user_id: Uuid,
    pub nom: Option<String>,
    pub qualite: String,
    pub titulaire: bool,
    pub suppleant_de: Option<Uuid>,
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SeanceVue {
    pub id: Uuid,
    pub numero: String,
    pub instance: String,
    pub formation: String,
    pub debut: DateTime<Utc>,
    pub lieu: String,
    pub delocalisee: bool,
    pub delocalisation_motif: Option<String>,
    pub president_user_id: Uuid,
    pub secretaire_user_id: Option<Uuid>,
    pub seconde_reunion: bool,
    pub report_de: Option<Uuid>,
    pub urgence_motif: Option<String>,
    pub etat: String,
    pub etat_motif: Option<String>,
    pub presents: Option<i16>,
    pub quorum_atteint: Option<bool>,
    pub pv_texte: Option<String>,
    pub pv_president_le: Option<DateTime<Utc>>,
    pub pv_secretaire_le: Option<DateTime<Utc>>,
    pub copie_recteur_due_le: Option<NaiveDate>,
    pub copie_recteur_le: Option<DateTime<Utc>>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct InscriptionVue {
    pub procedure_id: Uuid,
    pub numero: String,
    pub eleve_id: Uuid,
    pub ordre: i16,
    pub issue: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SiegeVue {
    pub id: Uuid,
    pub membre_id: Uuid,
    pub user_id: Uuid,
    pub nom: Option<String>,
    pub qualite: String,
    pub remplace_membre_id: Option<Uuid>,
    pub deport_motif: Option<String>,
    pub deport_detail: Option<String>,
    pub deport_propose: bool,
    pub present: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SiegeVacant {
    pub qualite: String,
    pub attendus: u8,
    pub pourvus: u8,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AuditionVue {
    pub id: Uuid,
    pub procedure_id: Uuid,
    pub qualite: String,
    pub user_id: Option<Uuid>,
    pub nom: Option<String>,
    pub resume: Option<String>,
    pub silence: bool,
    pub saisie_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct VoteVue {
    pub id: Uuid,
    pub procedure_id: Uuid,
    pub tour: i16,
    pub categorie: String,
    pub duree_jours: Option<i16>,
    pub avec_sursis: bool,
    pub proposition: String,
    pub pour: i16,
    pub contre: i16,
    pub blancs_nuls: i16,
    pub preponderante: bool,
    pub adoptee: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct SeanceDetail {
    pub seance: SeanceVue,
    pub quorum: u8,
    pub consultatif: bool,
    pub composition_complete: bool,
    pub procedures: Vec<InscriptionVue>,
    pub sieges: Vec<SiegeVue>,
    pub sieges_vacants: Vec<SiegeVacant>,
    pub convocations: Vec<ExemplaireDto>,
    pub convocations_a_temps_manquantes: Vec<Uuid>,
    pub auditions: Vec<AuditionVue>,
    pub votes: Vec<VoteVue>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DecisionConseilVue {
    pub procedure_id: Uuid,
    pub sanction: Option<SanctionDto>,
    pub alertes: Vec<AlerteDecisionDto>,
    pub exemplaires: Vec<ExemplaireDto>,
    pub autorite_a_informer: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DecisionApresAvisVue {
    pub decision: DecisionConseilVue,
    pub ecart_avis: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AvisVue {
    pub procedure_id: Uuid,
    pub seance_id: Uuid,
    pub seance_numero: String,
    pub rendu_le: NaiveDate,
    pub vote: Option<VoteVue>,
    pub motif_sans_sanction: Option<String>,
    pub decision_attendue: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PieceDossier {
    pub id: Uuid,
    pub nature: String,
    pub contenu: String,
    pub emise_le: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AntecedentVue {
    pub categorie: String,
    pub decision_le: NaiveDate,
    pub sursis: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DossierMembre {
    pub procedure_id: Uuid,
    pub numero: String,
    pub faits_reproches: String,
    pub pieces: Vec<PieceDossier>,
    pub defenses_ecrites: Vec<String>,
    pub antecedents: Vec<AntecedentVue>,
    pub accessible_jusqu_au: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct RecoursVue {
    pub id: Uuid,
    pub sanction_id: Uuid,
    pub eleve_id: Uuid,
    pub nature: String,
    pub auteur: String,
    pub forme_le: NaiveDate,
    pub au_plus_tard: Option<NaiveDate>,
    pub dans_le_delai: bool,
    pub decision_due_le: Option<NaiveDate>,
    pub issue: Option<String>,
    pub issue_le: Option<NaiveDate>,
    pub issue_motif: Option<String>,
    pub sanction_nouvelle_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DossierAppel {
    pub sanction: SanctionDto,
    pub procedure: ProcedureDto,
    pub seances: Vec<SeanceVue>,
    pub votes: Vec<VoteVue>,
    pub auditions: Vec<AuditionVue>,
    pub recours: Vec<RecoursVue>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct DossierDeSeance {
    pub procedure_id: Uuid,
    pub numero: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct MaSeanceConseil {
    pub id: Uuid,
    pub numero: String,
    pub debut: DateTime<Utc>,
    pub lieu: String,
    pub etat: String,
    pub secretaire: bool,
    pub accessible_jusqu_au: NaiveDate,
    pub dossiers: Vec<DossierDeSeance>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct TachesConseil {
    pub seances_a_venir: Vec<SeanceVue>,
    pub copies_recteur_dues: Vec<SeanceVue>,
    pub recours_a_trancher: Vec<RecoursVue>,
}

// ─── Corps envoyés ───

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MembreBody {
    pub user_id: Uuid,
    pub qualite: String,
    pub suppleant_de: Option<Uuid>,
    pub debut: Option<NaiveDate>,
    pub fin: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SeanceBody {
    pub instance: String,
    pub formation: String,
    pub debut: DateTime<Utc>,
    pub lieu: String,
    pub delocalisation_motif: Option<String>,
    pub procedures: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SiegeBody {
    pub membre_id: Uuid,
    pub deport: Option<String>,
    pub deport_detail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ConvocationBody {
    pub procedure_id: Uuid,
    pub mode_parties: String,
    pub mode_membres: String,
    pub temoins: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ReportBody {
    pub motif: String,
    pub detail: String,
    pub debut: DateTime<Utc>,
    pub lieu: Option<String>,
    pub presents: Vec<Uuid>,
    pub urgence_motif: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AuditionBody {
    pub procedure_id: Uuid,
    pub qualite: String,
    pub user_id: Option<Uuid>,
    pub libelle: Option<String>,
    pub resume: Option<String>,
    pub silence: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VoteBody {
    pub procedure_id: Uuid,
    pub categorie: String,
    pub duree_jours: Option<i16>,
    pub avec_sursis: bool,
    pub pour: i16,
    pub contre: i16,
    pub blancs_nuls: i16,
    pub preponderante_pour: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DecisionConseilBody {
    pub procedure_id: Uuid,
    pub vote_id: Option<Uuid>,
    pub sanction: Option<DecisionBody>,
    pub motif_sans_sanction: Option<String>,
    pub remise_en_seance: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AvisBody {
    pub procedure_id: Uuid,
    pub vote_id: Option<Uuid>,
    pub motif_sans_sanction: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DecisionApresAvisBody {
    pub sanction: Option<DecisionBody>,
    pub motif_sans_sanction: Option<String>,
    pub motif_ecart: Option<String>,
    pub remise_main_propre: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RecoursBody {
    pub nature: String,
    pub auteur: String,
    pub forme_le: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct IssueBody {
    pub issue: String,
    pub issue_le: NaiveDate,
    pub motif: String,
    pub reforme: Option<DecisionBody>,
}

// ─── Méthodes ───

impl ApiClient {
    async fn discipline_conseil_geste(&self, chemin: String, b: Value) -> Result<(), ApiError> {
        let _: Value = self.appel(Methode::Post, &chemin, Some(b)).await?;
        Ok(())
    }

    /// `POST /discipline/procedures/{id}/saisine-conseil`.
    pub async fn discipline_conseil_saisir(&self, procedure: Uuid) -> Result<(), ApiError> {
        self.discipline_conseil_geste(
            format!("/discipline/procedures/{procedure}/saisine-conseil"),
            json!({}),
        )
        .await
    }

    /// `GET /discipline/conseil/membres?le=`.
    pub async fn discipline_conseil_membres(
        &self,
        le: Option<NaiveDate>,
    ) -> Result<Vec<MembreVue>, ApiError> {
        let chemin = match le {
            Some(d) => format!("{BASE}/membres?le={d}"),
            None => format!("{BASE}/membres"),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// Reprend les élus tenus par les instances. Renvoie (ajoutés, laissés de côté).
    pub async fn discipline_conseil_reprendre_elus(&self) -> Result<(u32, u32), ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/membres/reprise"),
            Some(json!({})),
        )
        .await
    }

    pub async fn discipline_conseil_ajouter_membre(
        &self,
        b: &MembreBody,
    ) -> Result<MembreVue, ApiError> {
        self.appel(Methode::Post, &format!("{BASE}/membres"), corps(b)?)
            .await
    }

    pub async fn discipline_conseil_terminer_membre(
        &self,
        id: Uuid,
        fin: NaiveDate,
        motif: &str,
    ) -> Result<(), ApiError> {
        self.discipline_conseil_geste(
            format!("{BASE}/membres/{id}/fin"),
            json!({ "fin": fin, "motif": motif }),
        )
        .await
    }

    pub async fn discipline_conseil_planifier(
        &self,
        b: &SeanceBody,
    ) -> Result<SeanceVue, ApiError> {
        self.appel(Methode::Post, &format!("{BASE}/seances"), corps(b)?)
            .await
    }

    pub async fn discipline_conseil_seance(&self, id: Uuid) -> Result<SeanceDetail, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/seances/{id}"), None)
            .await
    }

    pub async fn discipline_conseil_composition(
        &self,
        id: Uuid,
        sieges: &[SiegeBody],
    ) -> Result<(), ApiError> {
        self.discipline_conseil_geste(
            format!("{BASE}/seances/{id}/composition"),
            json!({ "sieges": sieges }),
        )
        .await
    }

    pub async fn discipline_conseil_convoquer(
        &self,
        id: Uuid,
        b: &ConvocationBody,
    ) -> Result<Vec<ExemplaireDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/seances/{id}/convocations"),
            corps(b)?,
        )
        .await
    }

    pub async fn discipline_conseil_ouvrir(
        &self,
        id: Uuid,
        secretaire: Uuid,
        presents: &[Uuid],
    ) -> Result<(), ApiError> {
        self.discipline_conseil_geste(
            format!("{BASE}/seances/{id}/ouverture"),
            json!({ "secretaire_user_id": secretaire, "presents": presents }),
        )
        .await
    }

    /// Rend la nouvelle séance.
    pub async fn discipline_conseil_reporter(
        &self,
        id: Uuid,
        b: &ReportBody,
    ) -> Result<SeanceVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/seances/{id}/report"),
            corps(b)?,
        )
        .await
    }

    pub async fn discipline_conseil_annuler(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.discipline_conseil_geste(
            format!("{BASE}/seances/{id}/annulation"),
            json!({ "motif": motif }),
        )
        .await
    }

    pub async fn discipline_conseil_auditionner(
        &self,
        id: Uuid,
        b: &AuditionBody,
    ) -> Result<AuditionVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/seances/{id}/auditions"),
            corps(b)?,
        )
        .await
    }

    pub async fn discipline_conseil_voter(
        &self,
        id: Uuid,
        b: &VoteBody,
    ) -> Result<VoteVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/seances/{id}/votes"),
            corps(b)?,
        )
        .await
    }

    pub async fn discipline_conseil_decider(
        &self,
        id: Uuid,
        b: &DecisionConseilBody,
    ) -> Result<DecisionConseilVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/seances/{id}/decisions"),
            corps(b)?,
        )
        .await
    }

    pub async fn discipline_conseil_clore(&self, id: Uuid) -> Result<(), ApiError> {
        self.discipline_conseil_geste(format!("{BASE}/seances/{id}/cloture"), json!({}))
            .await
    }

    pub async fn discipline_conseil_signer_pv(&self, id: Uuid) -> Result<(), ApiError> {
        self.discipline_conseil_geste(format!("{BASE}/seances/{id}/pv/signature"), json!({}))
            .await
    }

    pub async fn discipline_conseil_copie_recteur(&self, id: Uuid) -> Result<(), ApiError> {
        self.discipline_conseil_geste(format!("{BASE}/seances/{id}/copie-recteur"), json!({}))
            .await
    }

    pub async fn discipline_conseil_dossier_membre(
        &self,
        seance: Uuid,
        procedure: Uuid,
    ) -> Result<DossierMembre, ApiError> {
        self.appel(
            Methode::Get,
            &format!("{BASE}/seances/{seance}/procedures/{procedure}/dossier"),
            None,
        )
        .await
    }

    /// Séances où la personne connectée siège (membres élus ou désignés, parents et élèves compris).
    pub async fn discipline_conseil_mes_seances(&self) -> Result<Vec<MaSeanceConseil>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/mes-seances"), None)
            .await
    }

    pub async fn discipline_conseil_taches(&self) -> Result<TachesConseil, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/taches"), None)
            .await
    }

    pub async fn discipline_conseil_avis(
        &self,
        id: Uuid,
        b: &AvisBody,
    ) -> Result<AvisVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("{BASE}/seances/{id}/avis"),
            corps(b)?,
        )
        .await
    }

    pub async fn discipline_conseil_avis_procedure(
        &self,
        procedure: Uuid,
    ) -> Result<AvisVue, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/procedures/{procedure}/avis-conseil"),
            None,
        )
        .await
    }

    pub async fn discipline_conseil_decider_apres_avis(
        &self,
        procedure: Uuid,
        b: &DecisionApresAvisBody,
    ) -> Result<DecisionApresAvisVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/procedures/{procedure}/decision-apres-avis"),
            corps(b)?,
        )
        .await
    }

    pub async fn discipline_conseil_decisions_apres_avis(&self) -> Result<Vec<AvisVue>, ApiError> {
        self.appel(Methode::Get, &format!("{BASE}/decisions-apres-avis"), None)
            .await
    }

    pub async fn discipline_recours_sanction(
        &self,
        sanction: Uuid,
    ) -> Result<Vec<RecoursVue>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/sanctions/{sanction}/recours"),
            None,
        )
        .await
    }

    pub async fn discipline_recours_former(
        &self,
        sanction: Uuid,
        b: &RecoursBody,
    ) -> Result<RecoursVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/sanctions/{sanction}/recours"),
            corps(b)?,
        )
        .await
    }

    pub async fn discipline_recours_trancher(
        &self,
        recours: Uuid,
        b: &IssueBody,
    ) -> Result<RecoursVue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/discipline/recours/{recours}/issue"),
            corps(b)?,
        )
        .await
    }

    /// Chaque lecture est tracée par le serveur : à n'appeler qu'à la demande.
    pub async fn discipline_recours_dossier_appel(
        &self,
        sanction: Uuid,
    ) -> Result<DossierAppel, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/discipline/sanctions/{sanction}/dossier-appel"),
            None,
        )
        .await
    }
}
