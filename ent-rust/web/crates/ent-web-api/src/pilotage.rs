//! Pilotage (socle 47, lots PI1 à PI4) : routes `/pilotage/*` d'`ent-api`. Droits `pilotage.lire` et `pilotage.parametrer`, seuils de
//! secret statistique et masquage sont décidés par le serveur ; ce client transporte. Une cellule masquée n'a aucun nombre dans la réponse.

use ent_types::pilotage::*;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct VersionFicheApi {
    pub version: i32,
    pub valide_du: chrono::NaiveDate,
    pub definition: String,
    pub formule: Option<String>,
    pub denominateur: Option<String>,
    pub periode_min: String,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Deserialize)]
pub struct FicheIndicateurApi {
    pub code: String,
    pub libelle: String,
    pub source: String,
    pub seuil_k: i64,
    pub axes: Vec<String>,
    pub versions: Vec<VersionFicheApi>,
}

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /pilotage/indicateurs`.
    pub async fn pil_indicateurs(&self) -> Result<Vec<IndicateurDto>, ApiError> {
        self.appel(Methode::Get, "/pilotage/indicateurs", None)
            .await
    }

    /// `POST /pilotage/periodes` : ouvre (ou retrouve) une période.
    pub async fn pil_ouvrir_periode(&self, b: &OuvrirPeriodeBody) -> Result<PeriodeDto, ApiError> {
        self.appel(Methode::Post, "/pilotage/periodes", Some(corps(b)?))
            .await
    }

    /// `POST /pilotage/calculs` : demande de recalcul (droit `pilotage.parametrer`).
    pub async fn pil_recalculer(&self, b: &RecalculerBody) -> Result<CalculDto, ApiError> {
        self.appel(Methode::Post, "/pilotage/calculs", Some(corps(b)?))
            .await
    }

    /// `GET /pilotage/valeurs`.
    pub async fn pil_valeurs(&self, code: &str, periode: Uuid) -> Result<ValeursDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/pilotage/valeurs?code={code}&periode_id={periode}"),
            None,
        )
        .await
    }

    /// `GET /pilotage/comparaison` : la période et l'équivalente de l'an dernier.
    pub async fn pil_comparaison(
        &self,
        code: &str,
        periode: Uuid,
    ) -> Result<ComparaisonDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/pilotage/comparaison?code={code}&periode_id={periode}"),
            None,
        )
        .await
    }

    /// `GET /pilotage/profils` : les profils de tableau que la personne peut ouvrir.
    pub async fn pil_profils(&self) -> Result<Vec<String>, ApiError> {
        self.appel(Methode::Get, "/pilotage/profils", None).await
    }

    /// `GET /pilotage/indicateurs/{code}/fiche`.
    pub async fn pil_fiche(&self, code: &str) -> Result<FicheIndicateurApi, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/pilotage/indicateurs/{code}/fiche"),
            None,
        )
        .await
    }

    /// IND-116 : la période et les précédentes de même nature.
    pub async fn pil_serie(
        &self,
        code: &str,
        periode: Uuid,
    ) -> Result<Vec<ent_types::pilotage::PointSerieDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/pilotage/indicateurs/{code}/serie?periode_id={periode}"),
            None,
        )
        .await
    }

    /// IND-154, IND-155 : l'abonnement au résumé hebdomadaire.
    pub async fn pil_resume(&self) -> Result<bool, ApiError> {
        #[derive(serde::Deserialize)]
        struct Abonnement {
            actif: bool,
        }
        self.appel::<Abonnement>(Methode::Get, "/pilotage/resume", None)
            .await
            .map(|a| a.actif)
    }

    pub async fn pil_resume_regler(&self, actif: bool) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            "/pilotage/resume",
            Some(corps(&serde_json::json!({ "actif": actif }))?),
        )
        .await
    }

    /// `GET /pilotage/tableau`.
    pub async fn pil_tableau(&self, profil: &str, periode: Uuid) -> Result<TableauDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/pilotage/tableau?profil={profil}&periode_id={periode}"),
            None,
        )
        .await
    }

    /// `POST /pilotage/epingles`.
    pub async fn pil_epingler(&self, code: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/pilotage/epingles",
            Some(corps(&EpingleBody { code: code.into() })?),
        )
        .await
    }

    /// `DELETE /pilotage/epingles/{code}`.
    pub async fn pil_desepingler(&self, code: &str) -> Result<(), ApiError> {
        self.appel(Methode::Delete, &format!("/pilotage/epingles/{code}"), None)
            .await
    }

    /// `GET /pilotage/parametrage` (droit `pilotage.parametrer`).
    pub async fn pil_parametrage(&self) -> Result<Vec<ReglageIndicateurDto>, ApiError> {
        self.appel(Methode::Get, "/pilotage/parametrage", None)
            .await
    }

    /// `PUT /pilotage/indicateurs/{code}`.
    pub async fn pil_parametrer(
        &self,
        code: &str,
        b: &ParametrerIndicateurBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/pilotage/indicateurs/{code}"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /pilotage/modeles/{profil}`.
    pub async fn pil_modele(&self, profil: &str) -> Result<ModeleDto, ApiError> {
        self.appel(Methode::Get, &format!("/pilotage/modeles/{profil}"), None)
            .await
    }

    /// `PUT /pilotage/modeles/{profil}`.
    pub async fn pil_definir_modele(
        &self,
        profil: &str,
        b: &DefinirModeleBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/pilotage/modeles/{profil}"),
            Some(corps(b)?),
        )
        .await
    }

    /// `DELETE /pilotage/modeles/{profil}` : revient au modèle par défaut.
    pub async fn pil_reinitialiser_modele(&self, profil: &str) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/pilotage/modeles/{profil}"),
            None,
        )
        .await
    }
    /// `GET /pilotage/commentaires`.
    pub async fn pil_commentaires(&self, periode: Uuid) -> Result<Vec<CommentaireDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/pilotage/commentaires?periode_id={periode}"),
            None,
        )
        .await
    }

    /// `POST /pilotage/commentaires` (droit `pilotage.commenter`).
    pub async fn pil_commenter(&self, b: &CommenterBody) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/pilotage/commentaires", Some(corps(b)?))
            .await
    }

    /// `DELETE /pilotage/commentaires/{id}` : retiré de l'affichage, conservé en base.
    pub async fn pil_retirer_commentaire(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/pilotage/commentaires/{id}"),
            None,
        )
        .await
    }

    /// `GET /pilotage/export` : fichier CSV (droit `pilotage.exporter`), tracé par le serveur.
    pub async fn pil_export(
        &self,
        code: &str,
        periode: Uuid,
        destinataire: Option<Uuid>,
    ) -> Result<Vec<u8>, ApiError> {
        let pour = destinataire.map_or_else(String::new, |d| format!("&destinataire_id={d}"));
        let (statut, octets) = crate::transport::envoyer_octets(
            &self.url(&format!(
                "/pilotage/export?code={code}&periode_id={periode}{pour}"
            )),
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

    /// `GET /pilotage/exports` : journal des exports.
    pub async fn pil_exports(&self) -> Result<Vec<ExportTraceDto>, ApiError> {
        self.appel(Methode::Get, "/pilotage/exports", None).await
    }
    pub async fn pil_destinataires(&self) -> Result<Vec<DestinataireDto>, ApiError> {
        self.appel(Methode::Get, "/pilotage/destinataires", None)
            .await
    }
    pub async fn pil_destinataire_ajouter(&self, b: &DestinataireSaisie) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/pilotage/destinataires", Some(corps(b)?))
            .await
    }
    pub async fn pil_destinataire_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/pilotage/destinataires/{id}"),
            None,
        )
        .await
    }
    pub async fn pil_signalements(&self) -> Result<Vec<SignalementDto>, ApiError> {
        self.appel(Methode::Get, "/pilotage/signalements", None)
            .await
    }
    pub async fn pil_signaler(&self, b: &SignalementSaisie) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/pilotage/signalements", Some(corps(b)?))
            .await
    }
    pub async fn pil_signalement_traiter(
        &self,
        id: Uuid,
        b: &ReponseSignalement,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/pilotage/signalements/{id}"),
            Some(corps(b)?),
        )
        .await
    }
    pub async fn pil_consultations(&self) -> Result<Vec<ConsultationDto>, ApiError> {
        self.appel(Methode::Get, "/pilotage/consultations", None)
            .await
    }

    /// `GET /pilotage/vigies` (droit `pilotage.vigies.lire`).
    pub async fn pil_vigies(&self) -> Result<Vec<VigieDto>, ApiError> {
        self.appel(Methode::Get, "/pilotage/vigies", None).await
    }

    /// `PUT /pilotage/vigies` (droit `pilotage.vigies.gerer`).
    pub async fn pil_regler_vigie(&self, b: &VigieDto) -> Result<(), ApiError> {
        self.appel(Methode::Put, "/pilotage/vigies", Some(corps(b)?))
            .await
    }

    /// `GET /pilotage/alertes` : le serveur confronte les vigies à la période.
    pub async fn pil_alertes(&self, periode: Uuid) -> Result<Vec<AlerteVigieDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/pilotage/alertes?periode_id={periode}"),
            None,
        )
        .await
    }

    /// `PUT /pilotage/alertes/{id}`.
    pub async fn pil_suivre_alerte(&self, id: Uuid, b: &SuivreAlerteBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/pilotage/alertes/{id}"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /pilotage/objectifs`.
    pub async fn pil_objectifs(&self, periode: Uuid) -> Result<Vec<ObjectifDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/pilotage/objectifs?periode_id={periode}"),
            None,
        )
        .await
    }

    /// `POST /pilotage/objectifs` (droit `pilotage.objectifs.gerer`).
    pub async fn pil_fixer_objectif(&self, b: &FixerObjectifBody) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/pilotage/objectifs", Some(corps(b)?))
            .await
    }

    /// `PUT /pilotage/objectifs/{id}`.
    pub async fn pil_statut_objectif(
        &self,
        id: Uuid,
        b: &StatutObjectifBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/pilotage/objectifs/{id}"),
            Some(corps(b)?),
        )
        .await
    }
    /// `GET /pilotage/concordance` (droit `pilotage.concordance`).
    pub async fn pil_concordance_lots(&self) -> Result<Vec<LotConcordanceDto>, ApiError> {
        self.appel(Methode::Get, "/pilotage/concordance", None)
            .await
    }

    /// `POST /pilotage/concordance` : importe et compare.
    pub async fn pil_concordance_importer(
        &self,
        b: &ImporterConcordanceBody,
    ) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/pilotage/concordance", Some(corps(b)?))
            .await
    }

    /// `POST /pilotage/externe` : reprend les chiffres de l'an dernier.
    pub async fn pil_externe_importer(&self, b: &ImporterConcordanceBody) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Post, "/pilotage/externe", Some(corps(b)?))
            .await
            .map(|_| ())
    }

    pub async fn pil_externe_retirer(&self, code: &str, periode: Uuid) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(
            Methode::Delete,
            &format!("/pilotage/externe?code={code}&periode_id={periode}"),
            None,
        )
        .await
        .map(|_| ())
    }

    /// `GET /pilotage/concordance/{lot}`.
    pub async fn pil_concordance_ecarts(
        &self,
        lot: Uuid,
    ) -> Result<Vec<EcartConcordanceDto>, ApiError> {
        self.appel(Methode::Get, &format!("/pilotage/concordance/{lot}"), None)
            .await
    }

    /// `PUT /pilotage/concordance/ecarts/{id}`.
    pub async fn pil_concordance_expliquer(
        &self,
        id: Uuid,
        b: &ExpliquerEcartBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/pilotage/concordance/ecarts/{id}"),
            Some(corps(b)?),
        )
        .await
    }
    /// `GET /pilotage/rapports` (droit `pilotage.rapports.lire`).
    pub async fn pil_rapports(&self) -> Result<Vec<RapportDto>, ApiError> {
        self.appel(Methode::Get, "/pilotage/rapports", None).await
    }

    /// `POST /pilotage/rapports` : depuis une trame.
    pub async fn pil_creer_rapport(&self, b: &CreerRapportBody) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/pilotage/rapports", Some(corps(b)?))
            .await
    }

    /// `GET /pilotage/rapports/{id}`.
    pub async fn pil_rapport(&self, id: Uuid) -> Result<RapportDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/pilotage/rapports/{id}"), None)
            .await
    }

    /// `PUT /pilotage/rapports/{id}/sections`.
    pub async fn pil_section(&self, id: Uuid, b: &SectionBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/pilotage/rapports/{id}/sections"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /pilotage/rapports/{id}/figer`.
    pub async fn pil_figer_rapport(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/pilotage/rapports/{id}/figer"),
            None,
        )
        .await
    }

    /// `PUT /pilotage/rapports/{id}` : séance d'instance ou erratum.
    pub async fn pil_suite_rapport(&self, id: Uuid, b: &SuiteRapportBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/pilotage/rapports/{id}"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /pilotage/rapports/{id}/document` : page HTML à imprimer.
    pub async fn pil_document_rapport(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) = crate::transport::envoyer_octets(
            &self.url(&format!("/pilotage/rapports/{id}/document")),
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

    /// `GET /pilotage/campagnes` (droit `pilotage.enquetes.lire`).
    pub async fn pil_campagnes(&self) -> Result<Vec<CampagneDto>, ApiError> {
        self.appel(Methode::Get, "/pilotage/campagnes", None).await
    }

    /// `POST /pilotage/campagnes`.
    pub async fn pil_ouvrir_campagne(&self, b: &OuvrirCampagneBody) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/pilotage/campagnes", Some(corps(b)?))
            .await
    }

    /// `GET /pilotage/campagnes/{id}`.
    pub async fn pil_lignes_campagne(&self, id: Uuid) -> Result<Vec<LigneEnqueteDto>, ApiError> {
        self.appel(Methode::Get, &format!("/pilotage/campagnes/{id}"), None)
            .await
    }

    /// `PUT /pilotage/campagnes/{id}`.
    pub async fn pil_saisir_ligne(&self, id: Uuid, b: &SaisirLigneBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/pilotage/campagnes/{id}"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /pilotage/campagnes/{id}/etape`.
    pub async fn pil_etape_campagne(
        &self,
        id: Uuid,
        b: &EtapeCampagneBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/pilotage/campagnes/{id}/etape"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /pilotage/mon-activite` : la sienne seulement.
    pub async fn pil_mon_activite(&self) -> Result<MonActiviteDto, ApiError> {
        self.appel(Methode::Get, "/pilotage/mon-activite", None)
            .await
    }

    pub async fn pil_activite_liste(&self) -> Result<Vec<ActiviteIndicateurDto>, ApiError> {
        self.appel(Methode::Get, "/pilotage/activite-personnels", None)
            .await
    }

    pub async fn pil_activite_valeurs(
        &self,
        code: &str,
    ) -> Result<Vec<LigneActiviteDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/pilotage/activite-personnels/{code}/valeurs"),
            None,
        )
        .await
    }

    pub async fn pil_activite_attester(
        &self,
        code: &str,
        b: &AttesterActiviteBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/pilotage/activite-personnels/{code}/attestations"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn pil_activite_retirer_attestation(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/pilotage/attestations-activite/{id}"),
            None,
        )
        .await
    }

    pub async fn pil_activite_activer(&self, code: &str, actif: bool) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/pilotage/activite-personnels/{code}"),
            Some(corps(&ActiverActiviteBody { actif })?),
        )
        .await
    }

    pub async fn pil_publiables(&self, periode: Uuid) -> Result<Vec<ChiffrePublieDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/pilotage/publiables?periode_id={periode}"),
            None,
        )
        .await
    }

    pub async fn pil_publications(&self) -> Result<Vec<PublicationDto>, ApiError> {
        self.appel(Methode::Get, "/pilotage/publications", None)
            .await
    }

    pub async fn pil_publier(&self, b: &PublierBody) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/pilotage/publications", Some(corps(b)?))
            .await
    }

    pub async fn pil_retirer_publication(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/pilotage/publications/{id}"),
            None,
        )
        .await
    }
}
