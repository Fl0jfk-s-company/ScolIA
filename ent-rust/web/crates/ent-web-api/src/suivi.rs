//! Suivi social et protection de l'enfance (socle 36), lots SO1 et SO2 : niveaux, cellule protection, informations préoccupantes.
//! Routes d'`ent-api/src/suivi_so1.rs` et `suivi_so2.rs`, inchangées ; les types JSON reprennent ceux du serveur
//! (`ent-db::suivi_so1` et `suivi_so2`). Le serveur décide de tout (droits, états, passkey, accès de chaque personne).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CreeSuiviDto {
    pub id: Uuid,
}

/// Accusé d'un signalement : à faux, personne n'a pu être prévenu.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AccuseSignalementDto {
    pub id: Uuid,
    pub personne_prevenue: bool,
}

/// Un niveau d'activation (`n0` toujours actif, `n1`, `n2`).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct NiveauSuiviDto {
    pub niveau: String,
    pub actif: bool,
    pub depuis: Option<DateTime<Utc>>,
    pub attestation_dpo: bool,
    pub hebergement_hds_ref: Option<String>,
}

/// Un membre actif d'un cercle ; `empeche` : empêchement en cours aujourd'hui.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MembreCercleDto {
    pub id: Uuid,
    pub cercle: String,
    pub agent_id: Uuid,
    pub role_cercle: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub empeche: bool,
    #[serde(default)]
    pub nom: String,
    #[serde(default)]
    pub empechement_id: Option<Uuid>,
}

/// Un dossier de protection tel que le voit un rédacteur : son statut, jamais les suites.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DossierProtectionDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nature: String,
    pub etat: String,
    pub ouvert_le: DateTime<Utc>,
    pub versions: i64,
    pub derniere_validee: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct VersionIpDto {
    pub id: Uuid,
    pub numero: i32,
    pub texte: String,
    pub empreinte: String,
    pub complement: bool,
    pub cree_le: DateTime<Utc>,
    pub validee: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct TransmissionIpDto {
    pub id: Uuid,
    pub destinataire: String,
    pub canal: String,
    pub transmis_le: DateTime<Utc>,
    pub accuse_objet_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RetourIpDto {
    pub id: Uuid,
    pub nature_code: String,
    pub recu_le: NaiveDate,
}

/// Les suites d'un dossier : rendues à la cellule seulement.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SuitesIpDto {
    pub information_titulaires: Option<String>,
    pub motif_non_information: Option<String>,
    pub transmissions: Vec<TransmissionIpDto>,
    pub retours: Vec<RetourIpDto>,
    #[serde(default)]
    pub pieces: Vec<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DossierDetailDto {
    pub dossier: DossierProtectionDto,
    pub suites: Option<SuitesIpDto>,
}

#[derive(Clone, Debug, Serialize)]
pub struct RetourSaisieDto {
    pub nature_code: String,
    pub recu_le: NaiveDate,
}

fn corps<T: Serialize>(v: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(v)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `POST /suivi/niveaux/{niveau}/avis` : le DPO dépose et atteste son avis (base64).
    pub async fn suivi_niveau_deposer_avis(
        &self,
        niveau: &str,
        nom: &str,
        contenu_base64: &str,
        hebergement_hds_ref: Option<&str>,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({
            "nom": nom,
            "contenu_base64": contenu_base64,
            "hebergement_hds_ref": hebergement_hds_ref,
        });
        self.appel::<()>(
            Methode::Post,
            &format!("/suivi/niveaux/{niveau}/avis"),
            Some(corps),
        )
        .await
    }

    /// `POST /suivi/niveaux/{niveau}/etat` : active ou désactive un niveau.
    pub async fn suivi_niveau_changer(
        &self,
        niveau: &str,
        actif: bool,
        motif: Option<&str>,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "actif": actif, "motif": motif });
        self.appel::<()>(
            Methode::Post,
            &format!("/suivi/niveaux/{niveau}/etat"),
            Some(corps),
        )
        .await
    }

    /// `GET /suivi/niveaux`.
    pub async fn suivi_niveaux(&self) -> Result<Vec<NiveauSuiviDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/niveaux", None).await
    }

    /// `GET /suivi/cercles/{cercle}/membres` : membres actifs (la lecture est tracée côté serveur).
    pub async fn suivi_membres(&self, cercle: &str) -> Result<Vec<MembreCercleDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/suivi/cercles/{cercle}/membres"),
            None,
        )
        .await
    }

    /// `POST /suivi/cellule-protection/empechements` (201).
    pub async fn suivi_empechement_declarer(
        &self,
        agent_id: Uuid,
        motif_code: &str,
    ) -> Result<Uuid, ApiError> {
        let r: CreeSuiviDto = self
            .appel(
                Methode::Post,
                "/suivi/cellule-protection/empechements",
                Some(serde_json::json!({ "agent_id": agent_id, "motif_code": motif_code })),
            )
            .await?;
        Ok(r.id)
    }

    /// `GET /suivi/protection/dossiers`, éventuellement pour un élève.
    pub async fn protection_dossiers(
        &self,
        eleve: Option<Uuid>,
    ) -> Result<Vec<DossierProtectionDto>, ApiError> {
        let q = eleve.map(|e| format!("?eleve_id={e}")).unwrap_or_default();
        self.appel(
            Methode::Get,
            &format!("/suivi/protection/dossiers{q}"),
            None,
        )
        .await
    }

    /// `POST /suivi/protection/dossiers` (201).
    pub async fn protection_ouvrir(&self, eleve_id: Uuid, nature: &str) -> Result<Uuid, ApiError> {
        let r: CreeSuiviDto = self
            .appel(
                Methode::Post,
                "/suivi/protection/dossiers",
                Some(serde_json::json!({ "eleve_id": eleve_id, "nature": nature })),
            )
            .await?;
        Ok(r.id)
    }

    /// `GET /suivi/protection/dossiers/{id}`.
    pub async fn protection_dossier(&self, id: Uuid) -> Result<DossierDetailDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/suivi/protection/dossiers/{id}"),
            None,
        )
        .await
    }

    /// `GET /suivi/protection/dossiers/{id}/versions` (texte déchiffré, lecture tracée).
    pub async fn protection_versions(&self, id: Uuid) -> Result<Vec<VersionIpDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/suivi/protection/dossiers/{id}/versions"),
            None,
        )
        .await
    }

    /// `POST /suivi/protection/dossiers/{id}/versions` (201).
    pub async fn protection_version_ajouter(
        &self,
        id: Uuid,
        texte: &str,
    ) -> Result<Uuid, ApiError> {
        let r: CreeSuiviDto = self
            .appel(
                Methode::Post,
                &format!("/suivi/protection/dossiers/{id}/versions"),
                Some(serde_json::json!({ "texte": texte })),
            )
            .await?;
        Ok(r.id)
    }

    /// `POST /suivi/protection/dossiers/{id}/validation` (201) : exige une session ouverte avec une passkey.
    pub async fn protection_valider(&self, id: Uuid) -> Result<(), ApiError> {
        let _: CreeSuiviDto = self
            .appel(
                Methode::Post,
                &format!("/suivi/protection/dossiers/{id}/validation"),
                Some(serde_json::json!({})),
            )
            .await?;
        Ok(())
    }

    /// `POST /suivi/protection/dossiers/{id}/information-titulaires` (204).
    pub async fn protection_titulaires(
        &self,
        id: Uuid,
        informes: bool,
        motif: Option<&str>,
        moyen: Option<&str>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/suivi/protection/dossiers/{id}/information-titulaires"),
            Some(serde_json::json!({ "informes": informes, "motif_code": motif, "moyen": moyen })),
        )
        .await
    }

    /// `POST /suivi/protection/dossiers/{id}/transmission` (201) : rend les identifiants des transmissions.
    pub async fn protection_transmettre(
        &self,
        id: Uuid,
        canal: &str,
        copie_crip: bool,
    ) -> Result<Vec<Uuid>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/suivi/protection/dossiers/{id}/transmission"),
            Some(serde_json::json!({ "canal": canal, "copie_crip": copie_crip })),
        )
        .await
    }

    /// `POST /suivi/protection/dossiers/{id}/retours` (201).
    pub async fn protection_retour(&self, id: Uuid, r: &RetourSaisieDto) -> Result<Uuid, ApiError> {
        let c: CreeSuiviDto = self
            .appel(
                Methode::Post,
                &format!("/suivi/protection/dossiers/{id}/retours"),
                corps(r)?,
            )
            .await?;
        Ok(c.id)
    }

    /// `POST /suivi/protection/dossiers/{id}/cloture` (204).
    pub async fn protection_cloturer(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/suivi/protection/dossiers/{id}/cloture"),
            Some(serde_json::json!({ "motif_code": motif })),
        )
        .await
    }
}

// ── SO3 : préoccupations entrantes ────────────────────────────────────────────────────────────

/// Ce que voit l'émetteur : le fait d'avoir transmis, puis la prise en compte (jamais la suite).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct StatutPreoccupationDto {
    pub id: Uuid,
    pub transmis_le: DateTime<Utc>,
    pub prise_en_compte_le: Option<DateTime<Utc>>,
}

/// Une ligne de la file du destinataire (sans le texte).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LignePreoccupationDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub origine: String,
    pub destinataire_cercle: String,
    pub danger_immediat: bool,
    pub le: DateTime<Utc>,
    pub prise_le: Option<DateTime<Utc>>,
    pub orientation_code: Option<String>,
    pub escalade: Option<String>,
}

/// Une préoccupation ouverte par un destinataire : texte déchiffré par le serveur (lecture tracée).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DetailPreoccupationDto {
    pub ligne: LignePreoccupationDto,
    pub texte: String,
    pub complements: Vec<String>,
    pub regroupee_avec: Vec<Uuid>,
    pub dossier_id: Option<Uuid>,
}

#[derive(Deserialize)]
struct OrienteeDto {
    dossier_id: Option<Uuid>,
}

impl ApiClient {
    /// `POST /suivi/preoccupations` (201). Aucun envoi à quiconque : le destinataire la trouve dans sa file.
    pub async fn preoccupation_signaler(
        &self,
        eleve_id: Uuid,
        origine: &str,
        destinataire_cercle: &str,
        danger_immediat: bool,
        texte: &str,
    ) -> Result<AccuseSignalementDto, ApiError> {
        self.appel(
            Methode::Post,
            "/suivi/preoccupations",
            Some(serde_json::json!({
                "eleve_id": eleve_id,
                "origine": origine,
                "destinataire_cercle": destinataire_cercle,
                "danger_immediat": danger_immediat,
                "texte": texte,
            })),
        )
        .await
    }

    /// Comme [`Self::preoccupation_signaler`], avec la référence de l'objet d'origine (séance, fait, passage).
    #[allow(clippy::too_many_arguments)]
    pub async fn preoccupation_signaler_ref(
        &self,
        eleve_id: Uuid,
        origine: &str,
        origine_ref: Option<Uuid>,
        destinataire_cercle: &str,
        danger_immediat: bool,
        texte: &str,
    ) -> Result<AccuseSignalementDto, ApiError> {
        self.appel(
            Methode::Post,
            "/suivi/preoccupations",
            Some(serde_json::json!({
                "eleve_id": eleve_id,
                "origine": origine,
                "origine_ref": origine_ref,
                "destinataire_cercle": destinataire_cercle,
                "danger_immediat": danger_immediat,
                "texte": texte,
            })),
        )
        .await
    }

    /// `GET /suivi/preoccupations/mes-statuts`.
    pub async fn preoccupations_mes_statuts(
        &self,
    ) -> Result<Vec<StatutPreoccupationDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/preoccupations/mes-statuts", None)
            .await
    }

    /// `GET /suivi/preoccupations/file`.
    pub async fn preoccupations_file(
        &self,
        ouvertes: bool,
    ) -> Result<Vec<LignePreoccupationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/suivi/preoccupations/file?ouvertes={ouvertes}"),
            None,
        )
        .await
    }

    /// `GET /suivi/preoccupations/{id}`.
    pub async fn preoccupation(&self, id: Uuid) -> Result<DetailPreoccupationDto, ApiError> {
        self.appel(Methode::Get, &format!("/suivi/preoccupations/{id}"), None)
            .await
    }

    /// `POST /suivi/preoccupations/{id}/prise` (204).
    pub async fn preoccupation_prendre(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/suivi/preoccupations/{id}/prise"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /suivi/preoccupations/{id}/orientation` : renvoie le dossier ouvert pour une IP ou un signalement.
    pub async fn preoccupation_orienter(
        &self,
        id: Uuid,
        orientation: &str,
        motif: Option<&str>,
    ) -> Result<Option<Uuid>, ApiError> {
        let r: OrienteeDto = self
            .appel(
                Methode::Post,
                &format!("/suivi/preoccupations/{id}/orientation"),
                Some(serde_json::json!({ "orientation": orientation, "motif_code": motif })),
            )
            .await?;
        Ok(r.dossier_id)
    }

    /// `POST /suivi/preoccupations/{id}/ajouts` (201) : un complément de texte.
    pub async fn preoccupation_completer(
        &self,
        id: Uuid,
        complement: &str,
    ) -> Result<(), ApiError> {
        let _: CreeSuiviDto = self
            .appel(
                Methode::Post,
                &format!("/suivi/preoccupations/{id}/ajouts"),
                Some(serde_json::json!({ "complement": complement })),
            )
            .await?;
        Ok(())
    }
}

// ── SO4 : demandes « parler à quelqu'un » et rendez-vous ───────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ReponseDemandeDto {
    pub le: DateTime<Utc>,
    pub texte: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RdvEleveDto {
    pub id: Uuid,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub etat: String,
}

/// Une demande vue par l'élève : statut, réponses, rendez-vous.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MaDemandeDto {
    pub id: Uuid,
    pub destinataire_type: String,
    pub pour_camarade: bool,
    pub le: DateTime<Utc>,
    pub prise_le: Option<DateTime<Utc>>,
    pub cloturee_le: Option<DateTime<Utc>>,
    pub reponses: Vec<ReponseDemandeDto>,
    pub rendez_vous: Vec<RdvEleveDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AdulteProposableDto {
    pub agent_id: Uuid,
    pub nom: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneDemandeDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub type_actuel: String,
    pub pour_camarade: bool,
    pub le: DateTime<Utc>,
    pub prise_le: Option<DateTime<Utc>>,
    pub cloturee_le: Option<DateTime<Utc>>,
    #[serde(default)]
    pub en_retard: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DetailDemandeDto {
    pub ligne: LigneDemandeDto,
    pub message: Option<String>,
    pub reponses: Vec<ReponseDemandeDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct RdvAgendaDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub demande_id: Option<Uuid>,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub etat: String,
}

impl ApiClient {
    /// `POST /suivi/demandes` (201) : sans motif ; le message est facultatif.
    pub async fn suivi_demande_emettre(
        &self,
        destinataire_type: &str,
        destinataire_agent_id: Option<Uuid>,
        pour_camarade: bool,
        message: Option<&str>,
    ) -> Result<Uuid, ApiError> {
        let r: CreeSuiviDto = self
            .appel(
                Methode::Post,
                "/suivi/demandes",
                Some(serde_json::json!({
                    "destinataire_type": destinataire_type,
                    "destinataire_agent_id": destinataire_agent_id,
                    "pour_camarade": pour_camarade,
                    "message": message,
                })),
            )
            .await?;
        Ok(r.id)
    }

    /// `GET /suivi/demandes/mes-demandes`.
    pub async fn suivi_demandes_mes(&self) -> Result<Vec<MaDemandeDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/demandes/mes-demandes", None)
            .await
    }

    /// `GET /suivi/demandes/destinataires` : les destinataires que l'établissement propose.
    pub async fn suivi_demandes_destinataires(&self) -> Result<Vec<String>, ApiError> {
        self.appel(Methode::Get, "/suivi/demandes/destinataires", None)
            .await
    }

    /// `GET /suivi/demandes/adultes` : adultes de confiance proposés à l'élève.
    pub async fn suivi_demandes_adultes(&self) -> Result<Vec<AdulteProposableDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/demandes/adultes", None)
            .await
    }

    /// `GET /suivi/demandes/reglage` : le destinataire d'une nouvelle demande est-il avisé ? (`suivi.parametrer`)
    pub async fn suivi_demandes_reglage(&self) -> Result<bool, ApiError> {
        let v: serde_json::Value = self
            .appel(Methode::Get, "/suivi/demandes/reglage", None)
            .await?;
        Ok(v["avis_destinataire"].as_bool().unwrap_or(true))
    }

    /// `PUT /suivi/demandes/reglage` (204).
    pub async fn suivi_demandes_regler(&self, avis_destinataire: bool) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            "/suivi/demandes/reglage",
            Some(serde_json::json!({ "avis_destinataire": avis_destinataire })),
        )
        .await
    }

    /// `GET /suivi/demandes/file`.
    pub async fn suivi_demandes_file(
        &self,
        ouvertes: bool,
    ) -> Result<Vec<LigneDemandeDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/suivi/demandes/file?ouvertes={ouvertes}"),
            None,
        )
        .await
    }

    /// `GET /suivi/demandes/{id}`.
    pub async fn suivi_demande(&self, id: Uuid) -> Result<DetailDemandeDto, ApiError> {
        self.appel(Methode::Get, &format!("/suivi/demandes/{id}"), None)
            .await
    }

    /// `POST /suivi/demandes/{id}/prise` (204).
    pub async fn suivi_demande_prendre(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/suivi/demandes/{id}/prise"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /suivi/demandes/{id}/reponse` (204) : texte lu par l'élève seul.
    pub async fn suivi_demande_repondre(&self, id: Uuid, texte: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/suivi/demandes/{id}/reponse"),
            Some(serde_json::json!({ "texte": texte })),
        )
        .await
    }

    /// `POST /suivi/demandes/{id}/redirection` (204).
    pub async fn suivi_demande_rediriger(&self, id: Uuid, vers_type: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/suivi/demandes/{id}/redirection"),
            Some(serde_json::json!({ "vers_type": vers_type })),
        )
        .await
    }

    /// `POST /suivi/demandes/{id}/cloture` (204).
    pub async fn suivi_demande_cloturer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/suivi/demandes/{id}/cloture"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `POST /suivi/rdv` (201) : propose un créneau (niveau 1).
    pub async fn suivi_rdv_proposer(
        &self,
        eleve_id: Uuid,
        demande_id: Option<Uuid>,
        debut: DateTime<Utc>,
        fin: DateTime<Utc>,
    ) -> Result<Uuid, ApiError> {
        let r: CreeSuiviDto = self
            .appel(
                Methode::Post,
                "/suivi/rdv",
                Some(serde_json::json!({
                    "eleve_id": eleve_id,
                    "demande_id": demande_id,
                    "debut": debut,
                    "fin": fin,
                })),
            )
            .await?;
        Ok(r.id)
    }

    /// `GET /suivi/rdv/agenda`.
    pub async fn suivi_rdv_agenda(&self) -> Result<Vec<RdvAgendaDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/rdv/agenda", None).await
    }

    /// `POST /suivi/rdv/{id}/reponse` (204) : l'élève confirme ou refuse.
    pub async fn suivi_rdv_repondre(&self, id: Uuid, accepter: bool) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/suivi/rdv/{id}/reponse"),
            Some(serde_json::json!({ "accepter": accepter })),
        )
        .await
    }

    /// `POST /suivi/rdv/{id}/etat` (204) : annule, note l'absence ou la tenue.
    pub async fn suivi_rdv_etat(&self, id: Uuid, etat: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/suivi/rdv/{id}/etat"),
            Some(serde_json::json!({ "etat": etat })),
        )
        .await
    }
}

// ── SO11 : conservation ────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DureeConservationDto {
    pub categorie: String,
    pub mois: i32,
    pub proposee: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EcheanceDto {
    pub categorie: String,
    pub objet_id: Option<Uuid>,
    pub echeance: DateTime<Utc>,
    pub nombre: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DestructionDto {
    pub id: Uuid,
    pub categorie: String,
    pub objet_id: Option<Uuid>,
    pub echeance: DateTime<Utc>,
    pub le: DateTime<Utc>,
}

#[derive(Deserialize)]
struct DetruitDto {
    supprimes: u64,
}

impl ApiClient {
    /// `GET /suivi/conservation/durees`.
    pub async fn suivi_conservation_durees(&self) -> Result<Vec<DureeConservationDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/conservation/durees", None)
            .await
    }

    /// `POST /suivi/conservation/durees` (204).
    pub async fn suivi_conservation_fixer(
        &self,
        categorie: &str,
        mois: i32,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/suivi/conservation/durees",
            Some(serde_json::json!({ "categorie": categorie, "mois": mois })),
        )
        .await
    }

    /// `GET /suivi/conservation/echeances`.
    pub async fn suivi_conservation_echeances(&self) -> Result<Vec<EcheanceDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/conservation/echeances", None)
            .await
    }

    /// `POST /suivi/conservation/destruction` : détruit un objet échu ; renvoie le nombre d'objets supprimés.
    pub async fn suivi_conservation_detruire(
        &self,
        categorie: &str,
        objet_id: Option<Uuid>,
    ) -> Result<u64, ApiError> {
        let r: DetruitDto = self
            .appel(
                Methode::Post,
                "/suivi/conservation/destruction",
                Some(serde_json::json!({ "categorie": categorie, "objet_id": objet_id })),
            )
            .await?;
        Ok(r.supprimes)
    }

    /// `GET /suivi/conservation/journal`.
    pub async fn suivi_conservation_journal(&self) -> Result<Vec<DestructionDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/conservation/journal", None)
            .await
    }
}

// ── SO5 : psychologue, coordination ────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct EntretienDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub le: NaiveDate,
    pub duree_minutes: i32,
    pub nature: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SuiviPsyDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub ouvert_le: DateTime<Utc>,
    pub clos_le: Option<DateTime<Utc>>,
    pub eleve_accepte_pastille: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct CommunicationRecueDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub envoye_le: DateTime<Utc>,
    pub texte: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AccesMajeurDto {
    pub id: Uuid,
    pub titulaire_user_id: Uuid,
    pub du: DateTime<Utc>,
}

impl ApiClient {
    /// `POST /suivi/psy/entretiens` : enregistre un entretien (jour, durée, nature neutre ; aucune note).
    pub async fn suivi_psy_entretien(
        &self,
        eleve_id: Uuid,
        le: NaiveDate,
        duree_minutes: i32,
        nature: &str,
    ) -> Result<Uuid, ApiError> {
        let r: CreeSuiviDto = self
            .appel(
                Methode::Post,
                "/suivi/psy/entretiens",
                Some(serde_json::json!({
                    "eleve_id": eleve_id, "le": le, "duree_minutes": duree_minutes, "nature": nature
                })),
            )
            .await?;
        Ok(r.id)
    }

    /// `GET /suivi/psy/entretiens`.
    pub async fn suivi_psy_entretiens(&self) -> Result<Vec<EntretienDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/psy/entretiens", None)
            .await
    }

    /// `POST /suivi/psy/suivis` : ouvre un suivi.
    pub async fn suivi_psy_ouvrir(
        &self,
        eleve_id: Uuid,
        eleve_accepte_pastille: bool,
    ) -> Result<Uuid, ApiError> {
        let r: CreeSuiviDto = self
            .appel(
                Methode::Post,
                "/suivi/psy/suivis",
                Some(serde_json::json!({
                    "eleve_id": eleve_id, "eleve_accepte_pastille": eleve_accepte_pastille
                })),
            )
            .await?;
        Ok(r.id)
    }

    /// `GET /suivi/psy/suivis`.
    pub async fn suivi_psy_suivis(&self) -> Result<Vec<SuiviPsyDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/psy/suivis", None).await
    }

    /// `POST /suivi/psy/suivis/{id}/cloture` (204).
    pub async fn suivi_psy_clore(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/suivi/psy/suivis/{id}/cloture"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `GET /suivi/communications/recues` : les communications adressées à ce titulaire.
    pub async fn suivi_communications_recues(
        &self,
    ) -> Result<Vec<CommunicationRecueDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/communications/recues", None)
            .await
    }

    /// `GET /suivi/acces-majeur` : les accès que l'élève majeur a ouverts.
    pub async fn suivi_acces_majeur(&self) -> Result<Vec<AccesMajeurDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/acces-majeur", None).await
    }

    /// `POST /suivi/acces-majeur/{id}/revocation` (204).
    pub async fn suivi_acces_majeur_revoquer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/suivi/acces-majeur/{id}/revocation"),
            Some(serde_json::json!({})),
        )
        .await
    }
}

// ── SO6 : fonds social ─────────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct BudgetFondsDto {
    pub exercice_id: Uuid,
    pub annee: i32,
    pub credit_cantine_centimes: i64,
    pub credit_general_centimes: i64,
    pub engage_cantine_centimes: i64,
    pub engage_general_centimes: i64,
    pub applique_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct FactureAImputerDto {
    pub facture_id: Uuid,
    pub numero: String,
    pub foyer: String,
    pub restant_centimes: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct AAppliquerDto {
    pub decision_id: Uuid,
    pub numero_anonyme: String,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub nature_code: String,
    pub montant_accorde_centimes: i64,
    #[serde(default)]
    pub factures: Vec<FactureAImputerDto>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct MonAideDto {
    pub numero_anonyme: String,
    pub nature_code: String,
    pub montant_demande_centimes: i64,
    pub deposee_le: DateTime<Utc>,
    pub etat: String,
    pub montant_accorde_centimes: Option<i64>,
}

impl ApiClient {
    /// `GET /suivi/fonds-social/exercices` : crédits, engagés et appliqués (agrégats).
    pub async fn suivi_fonds_budget(&self) -> Result<Vec<BudgetFondsDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/fonds-social/exercices", None)
            .await
    }

    /// `GET /suivi/fonds-social/a-appliquer` : décisions accordées à appliquer (gestionnaire).
    pub async fn suivi_fonds_a_appliquer(&self) -> Result<Vec<AAppliquerDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/fonds-social/a-appliquer", None)
            .await
    }

    /// `POST /suivi/fonds-social/decisions/{id}/application` (204).
    pub async fn suivi_fonds_appliquer(
        &self,
        decision: Uuid,
        facture: Option<Uuid>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/suivi/fonds-social/decisions/{decision}/application"),
            Some(serde_json::json!({ "facture_ref": facture })),
        )
        .await
    }

    /// `GET /suivi/fonds-social/mes-aides` : les demandes d'aide de la famille.
    pub async fn suivi_fonds_mes_aides(&self) -> Result<Vec<MonAideDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/fonds-social/mes-aides", None)
            .await
    }
}

// ── SO7 : cellule de veille ────────────────────────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct SituationVeilleDto {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub motif_code: String,
    pub ouverte_le: DateTime<Utc>,
    pub referent_user_id: Option<Uuid>,
    pub actions_ouvertes: i64,
    pub actions_en_retard: i64,
}

impl ApiClient {
    /// `GET /suivi/veille/situations` : le tableau des situations vivantes (membres de la cellule).
    pub async fn suivi_veille_tableau(&self) -> Result<Vec<SituationVeilleDto>, ApiError> {
        self.appel(Methode::Get, "/suivi/veille/situations", None)
            .await
    }

    /// `POST /suivi/veille/situations` : inscrit un élève avec un motif codé.
    pub async fn suivi_veille_inscrire(
        &self,
        eleve_id: Uuid,
        motif_code: &str,
    ) -> Result<Uuid, ApiError> {
        let r: CreeSuiviDto = self
            .appel(
                Methode::Post,
                "/suivi/veille/situations",
                Some(serde_json::json!({ "eleve_id": eleve_id, "motif_code": motif_code })),
            )
            .await?;
        Ok(r.id)
    }

    /// `POST /suivi/veille/situations/{id}/cloture` (204).
    pub async fn suivi_veille_clore(&self, id: Uuid, motif: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/suivi/veille/situations/{id}/cloture"),
            Some(serde_json::json!({ "motif_cloture_code": motif })),
        )
        .await
    }
}
