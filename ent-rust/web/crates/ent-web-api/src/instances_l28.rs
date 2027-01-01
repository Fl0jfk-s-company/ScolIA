//! Socle 46, lots DEM2 à DEM6 : élections au conseil d'administration et internes, séances, votes, délibérations.
//! Lectures typées ; les écritures passent par [`ApiClient::post_json`] (le serveur juge droits et règles).

use chrono::NaiveDate;
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ElectionCa {
    pub id: Uuid,
    pub instance_id: Uuid,
    pub instance_libelle: String,
    pub categorie: String,
    pub libelle: String,
    pub college_code: Option<String>,
    pub mode_code: String,
    pub sieges_titulaires: i16,
    pub date_scrutin: NaiveDate,
    pub liste_le: NaiveDate,
    pub candidatures_le: NaiveDate,
    pub urne: bool,
    pub correspondance: bool,
    pub etat: String,
    pub empreinte: Option<String>,
    pub explication: Option<String>,
    pub recours_jusqu_au: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Electeur {
    pub id: Uuid,
    pub personne_id: Uuid,
    pub nom: String,
    pub anomalie: Option<String>,
    pub retire: bool,
    pub emarge: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CandidatListe {
    pub personne_id: Uuid,
    pub nom: String,
    pub rang: i16,
    #[serde(default)]
    pub accord_le: Option<chrono::DateTime<chrono::Utc>>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ListeElection {
    pub id: Uuid,
    pub numero: i16,
    pub libelle: String,
    pub profession_foi: Option<String>,
    pub etat: String,
    pub candidats: Vec<CandidatListe>,
    pub voix: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Elu {
    pub qualite: String,
    pub rang: i16,
    pub nom: String,
    pub liste_libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Reclamation {
    pub id: Uuid,
    pub personne_nom: String,
    pub objet: String,
    pub decision: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Recours {
    pub id: Uuid,
    pub depose_par: String,
    pub objet: String,
    pub depose_le: NaiveDate,
    pub decision: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Depouillement {
    pub inscrits: i32,
    pub votants: i32,
    pub blancs: i32,
    pub nuls: i32,
    pub exprimes: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ElectionDetail {
    pub election: ElectionCa,
    pub inscrits: u32,
    pub emarges: u32,
    pub anomalies: u32,
    pub listes: Vec<ListeElection>,
    pub saisies: Vec<i16>,
    pub depouillement: Option<Depouillement>,
    pub elus: Vec<Elu>,
    pub reclamations: Vec<Reclamation>,
    pub recours: Vec<Recours>,
    pub a_departager: Vec<Uuid>,
    pub journal: Vec<EvenementScrutin>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EvenementScrutin {
    pub nature: String,
    pub texte: String,
    pub saisi_le: chrono::DateTime<chrono::Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MonElection {
    pub election: ElectionCa,
    pub listes: Vec<ListeElection>,
    pub elus: Vec<Elu>,
    pub depouillement: Option<Depouillement>,
    pub ma_reclamation: Option<String>,
    #[serde(default)]
    pub accord_attendu: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Seance {
    pub id: Uuid,
    pub instance_id: Uuid,
    pub instance_libelle: String,
    pub numero: i32,
    pub date_seance: NaiveDate,
    pub heure: String,
    pub lieu: Option<String>,
    pub etat: String,
    pub convoquee_le: Option<NaiveDate>,
    pub quorum_requis: Option<i32>,
    pub pv_etat: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct VoteSeance {
    pub mode: String,
    pub pour: i32,
    pub contre: i32,
    pub abstentions: i32,
    pub refus: i32,
    pub adopte: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PointSeance {
    pub id: Uuid,
    pub ordre: i16,
    pub intitule: String,
    pub nature: String,
    pub projet_texte: Option<String>,
    pub texte_amende: Option<String>,
    pub vote: Option<VoteSeance>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MembreSeance {
    pub mandat_id: Uuid,
    pub nom: String,
    pub voix: String,
    pub statut: Option<String>,
    pub arrive_a: Option<String>,
    pub parti_a: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SeanceDetail {
    pub seance: Seance,
    pub points: Vec<PointSeance>,
    pub membres: Vec<MembreSeance>,
    pub comptes: u32,
    pub quorum_atteint: Option<bool>,
    pub pv_texte: Option<String>,
    pub pv_diffuse: bool,
    pub secretaire_mandat_id: Option<Uuid>,
    pub pieces: Vec<PieceSeance>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PieceSeance {
    pub id: Uuid,
    pub intitule: String,
    pub nominative: bool,
    pub fournie: bool,
    pub mime: Option<String>,
}

/// Lien court vers une pièce de séance.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LienSeance {
    pub url: String,
    pub expires_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Deliberation {
    pub id: Uuid,
    pub instance_libelle: String,
    pub reference: String,
    pub intitule: String,
    pub texte: String,
    pub objet_type: String,
    pub nominative: bool,
    pub etat: String,
    pub adoptee: bool,
    pub transmise_le: Option<NaiveDate>,
    pub executoire_le: Option<NaiveDate>,
    pub applicable: bool,
    pub publiee_le: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Referent {
    pub id: Uuid,
    pub nature: String,
    pub nom: String,
    pub classe: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Referents {
    pub liste: Vec<Referent>,
    pub classes_sans_eco_delegue: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EtapeElection {
    pub libelle: String,
    pub fait: bool,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EngagementPropose {
    pub eleve_id: Uuid,
    pub nom: String,
    pub libelle: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, serde::Serialize)]
pub struct ReglageInstances {
    pub messages_par_liste: i16,
    pub espace_modere: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MessageListe {
    pub liste: String,
    pub texte: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Canal {
    pub diffuse_le: Option<chrono::DateTime<chrono::Utc>>,
    pub messages: Vec<MessageListe>,
    pub a_deposer: Vec<(Uuid, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MessageClasse {
    pub id: Uuid,
    pub auteur: String,
    pub texte: String,
    pub cree_le: chrono::DateTime<chrono::Utc>,
    pub en_attente: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EspaceClasse {
    pub classe_id: Uuid,
    pub classe: String,
    pub peut_moderer: bool,
    pub messages: Vec<MessageClasse>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AccesListe {
    pub auteur: String,
    pub cree_le: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DeliberationCandidate {
    pub id: Uuid,
    pub libelle: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ActeApplique {
    pub objet_type: String,
    pub objet_id: Uuid,
    pub libelle: String,
    pub applique_le: Option<NaiveDate>,
    pub motif: String,
    #[serde(default)]
    pub candidates: Vec<DeliberationCandidate>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Surveillance {
    pub objet_type: String,
    pub surveiller: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ActesAppliques {
    pub alertes: Vec<ActeApplique>,
    pub surveillances: Vec<Surveillance>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DelaiActe {
    pub objet_type: String,
    pub delai_jours: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Bulletin {
    pub numero: i16,
    pub texte: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MaterielVote {
    pub notice: String,
    pub bulletins: Vec<Bulletin>,
    pub declarations: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ProcesVerbal {
    pub texte: String,
}

impl ApiClient {
    pub async fn elections_ca(&self) -> Result<Vec<ElectionCa>, ApiError> {
        self.appel(Methode::Get, "/elections-ca", None).await
    }

    pub async fn election_ca(&self, id: Uuid) -> Result<ElectionDetail, ApiError> {
        self.appel(Methode::Get, &format!("/elections-ca/{id}"), None)
            .await
    }

    /// Feuille à afficher (noms seuls), tracée par le serveur.
    pub async fn election_affichage(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets(
            &self.url(&format!("/elections-ca/{id}/affichage")),
            self.auth(),
        )
        .await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    pub async fn referents_eleves(&self) -> Result<Referents, ApiError> {
        self.appel(Methode::Get, "/referents-eleves", None).await
    }

    pub async fn elections_enchainement(&self) -> Result<Vec<EtapeElection>, ApiError> {
        self.appel(Methode::Get, "/elections-enchainement", None)
            .await
    }

    pub async fn instances_alertes(&self) -> Result<Vec<String>, ApiError> {
        self.appel(Methode::Get, "/instances-alertes", None).await
    }

    pub async fn engagements_a_proposer(&self) -> Result<Vec<EngagementPropose>, ApiError> {
        self.appel(Methode::Get, "/engagements-a-proposer", None)
            .await
    }

    /// Ses propres données d'élections et d'instances, en texte.
    pub async fn mes_donnees_electorales(&self) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) =
            crate::transport::envoyer_octets(&self.url("/mes-donnees-electorales"), self.auth())
                .await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    pub async fn instance_reglage(&self) -> Result<ReglageInstances, ApiError> {
        self.appel(Methode::Get, "/instances-reglages", None).await
    }

    pub async fn put_instances_reglage(&self, corps: serde_json::Value) -> Result<(), ApiError> {
        self.appel(Methode::Put, "/instances-reglages", Some(corps))
            .await
    }

    pub async fn election_canal(&self, id: Uuid) -> Result<Canal, ApiError> {
        self.appel(Methode::Get, &format!("/elections-ca/{id}/canal"), None)
            .await
    }

    pub async fn espaces_delegues(&self) -> Result<Vec<EspaceClasse>, ApiError> {
        self.appel(Methode::Get, "/espaces-delegues", None).await
    }

    pub async fn election_acces(&self, id: Uuid) -> Result<Vec<AccesListe>, ApiError> {
        self.appel(Methode::Get, &format!("/elections-ca/{id}/acces"), None)
            .await
    }

    pub async fn election_electeurs(&self, id: Uuid) -> Result<Vec<Electeur>, ApiError> {
        self.appel(Methode::Get, &format!("/elections-ca/{id}/electeurs"), None)
            .await
    }

    pub async fn election_pv(&self, id: Uuid) -> Result<ProcesVerbal, ApiError> {
        self.appel(Methode::Get, &format!("/elections-ca/{id}/pv"), None)
            .await
    }

    pub async fn election_materiel(&self, id: Uuid) -> Result<MaterielVote, ApiError> {
        self.appel(Methode::Get, &format!("/elections-ca/{id}/materiel"), None)
            .await
    }

    pub async fn mes_elections(&self) -> Result<Vec<MonElection>, ApiError> {
        self.appel(Methode::Get, "/mes-instances/elections", None)
            .await
    }

    pub async fn mes_seances(&self) -> Result<Vec<SeanceDetail>, ApiError> {
        self.appel(Methode::Get, "/mes-instances/seances", None)
            .await
    }

    pub async fn seances(&self) -> Result<Vec<Seance>, ApiError> {
        self.appel(Methode::Get, "/seances", None).await
    }

    pub async fn seance(&self, id: Uuid) -> Result<SeanceDetail, ApiError> {
        self.appel(Methode::Get, &format!("/seances/{id}"), None)
            .await
    }

    pub async fn seance_piece_lien(&self, piece: Uuid) -> Result<LienSeance, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/seances/pieces/{piece}/lien"),
            None,
        )
        .await
    }

    pub async fn deliberations(&self) -> Result<Vec<Deliberation>, ApiError> {
        self.appel(Methode::Get, "/deliberations", None).await
    }

    pub async fn deliberations_publiees(&self) -> Result<Vec<Deliberation>, ApiError> {
        self.appel(Methode::Get, "/deliberations/publiees", None)
            .await
    }

    /// Décisions exécutoires de l'organisme de gestion (facturation, comptabilité).
    pub async fn deliberations_organisme(&self) -> Result<Vec<Deliberation>, ApiError> {
        self.appel(Methode::Get, "/deliberations/organisme", None)
            .await
    }

    pub async fn actes_appliques(&self) -> Result<ActesAppliques, ApiError> {
        self.appel(Methode::Get, "/actes-appliques", None).await
    }

    pub async fn actes_delais(&self) -> Result<Vec<DelaiActe>, ApiError> {
        self.appel(Methode::Get, "/deliberations/delais", None)
            .await
    }
}
