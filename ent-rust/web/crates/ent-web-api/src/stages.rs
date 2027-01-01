//! Stages (socle 39, lot ST1 (a)) : dispositifs, paramètres, organismes, sites, contacts, périodes. Routes `/stages/*`
//! d'`ent-api/src/stages.rs` et routes historiques `/entreprises` (carnet) ; types d'`ent-types::stages`. Les droits
//! (`stages.lire`, `stages.parametrer`, `stages.organismes.gerer`, `stages.periodes.gerer`), le verrou de version, les
//! états et les règles de dates sont décidés par le serveur.

use ent_types::referentiel::AnneeScolaireDto;
use ent_types::stages::*;
use ent_types::stages_abri::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /referentiel/annees` : les années scolaires (pour choisir celle des périodes).
    pub async fn stages_annees(&self) -> Result<Vec<AnneeScolaireDto>, ApiError> {
        self.appel(Methode::Get, "/referentiel/annees", None).await
    }

    /// `GET /stages/dispositifs`.
    pub async fn stages_dispositifs(&self) -> Result<Vec<DispositifStageDto>, ApiError> {
        self.appel(Methode::Get, "/stages/dispositifs", None).await
    }

    /// `PUT /stages/dispositifs/{code}` : activer ou désactiver un dispositif.
    pub async fn stages_activer_dispositif(&self, code: &str, actif: bool) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Put,
                &format!("/stages/dispositifs/{code}"),
                Some(json!({ "actif": actif })),
            )
            .await?;
        Ok(())
    }

    /// `GET /stages/conservation/apercu` : ce que la prochaine purge retirerait (STG-305).
    pub async fn stages_apercu_purge(&self) -> Result<PurgeStagesDto, ApiError> {
        self.appel(Methode::Get, "/stages/conservation/apercu", None)
            .await
    }

    /// `GET /stages/parametres`.
    pub async fn stages_parametres(&self) -> Result<ParametresStageDto, ApiError> {
        self.appel(Methode::Get, "/stages/parametres", None).await
    }

    /// `PUT /stages/parametres` (champ absent = inchangé, `null` = effacer).
    pub async fn stages_modifier_parametres(
        &self,
        b: &ModifierParametresStageBody,
    ) -> Result<ParametresStageDto, ApiError> {
        self.appel(Methode::Put, "/stages/parametres", corps(b)?)
            .await
    }

    /// `GET /entreprises` : le carnet d'organismes (route historique).
    pub async fn stages_carnet(&self) -> Result<Vec<OrganismeListeDto>, ApiError> {
        self.appel(Methode::Get, "/entreprises", None).await
    }

    /// `POST /entreprises` : ajouter un organisme au carnet (SIRET contrôlé et dédoublonné par le serveur).
    pub async fn stages_creer_organisme(
        &self,
        b: &CreerOrganismeBody,
    ) -> Result<OrganismeListeDto, ApiError> {
        self.appel(Methode::Post, "/entreprises", corps(b)?).await
    }

    /// `GET /stages/organismes/{id}`.
    pub async fn stages_organisme(&self, id: Uuid) -> Result<OrganismeStageDto, ApiError> {
        self.appel(Methode::Get, &format!("/stages/organismes/{id}"), None)
            .await
    }

    /// `PUT /stages/organismes/{id}`.
    pub async fn stages_modifier_organisme(
        &self,
        id: Uuid,
        b: &ModifierOrganismeBody,
    ) -> Result<OrganismeStageDto, ApiError> {
        self.appel(Methode::Put, &format!("/stages/organismes/{id}"), corps(b)?)
            .await
    }

    /// `POST /stages/organismes/{id}/etat`.
    pub async fn stages_changer_etat_organisme(
        &self,
        id: Uuid,
        b: &ChangerEtatOrganismeBody,
    ) -> Result<OrganismeStageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/organismes/{id}/etat"),
            corps(b)?,
        )
        .await
    }

    /// `GET /stages/organismes/{id}/sites`.
    pub async fn stages_sites(&self, organisme: Uuid) -> Result<Vec<SiteStageDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/stages/organismes/{organisme}/sites"),
            None,
        )
        .await
    }

    /// `POST /stages/organismes/{id}/sites`.
    pub async fn stages_creer_site(
        &self,
        organisme: Uuid,
        b: &SiteStageBody,
    ) -> Result<SiteStageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/organismes/{organisme}/sites"),
            corps(b)?,
        )
        .await
    }

    /// `PUT /stages/sites/{id}`.
    pub async fn stages_modifier_site(
        &self,
        id: Uuid,
        b: &SiteStageBody,
    ) -> Result<SiteStageDto, ApiError> {
        self.appel(Methode::Put, &format!("/stages/sites/{id}"), corps(b)?)
            .await
    }

    /// `GET /stages/organismes/{id}/contacts` (réservé à `stages.organismes.gerer`).
    pub async fn stages_contacts(&self, organisme: Uuid) -> Result<Vec<ContactStageDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/stages/organismes/{organisme}/contacts"),
            None,
        )
        .await
    }

    /// `POST /stages/organismes/{id}/contacts`.
    pub async fn stages_creer_contact(
        &self,
        organisme: Uuid,
        b: &ContactStageBody,
    ) -> Result<ContactStageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/organismes/{organisme}/contacts"),
            corps(b)?,
        )
        .await
    }

    /// `PUT /stages/contacts/{id}`.
    pub async fn stages_modifier_contact(
        &self,
        id: Uuid,
        b: &ContactStageBody,
    ) -> Result<ContactStageDto, ApiError> {
        self.appel(Methode::Put, &format!("/stages/contacts/{id}"), corps(b)?)
            .await
    }

    /// `POST /stages/contacts/{id}/desactiver`.
    pub async fn stages_desactiver_contact(&self, id: Uuid, version: i32) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/stages/contacts/{id}/desactiver"),
                Some(json!({ "version": version })),
            )
            .await?;
        Ok(())
    }

    /// `GET /stages/periodes?annee_id=&etat=`.
    pub async fn stages_periodes(
        &self,
        f: &FiltrePeriodesStage,
    ) -> Result<Vec<PeriodeStageDto>, ApiError> {
        let mut params = Vec::new();
        if let Some(a) = f.annee_id {
            params.push(format!("annee_id={a}"));
        }
        if let Some(e) = f.etat.as_deref().filter(|e| !e.is_empty()) {
            params.push(format!("etat={e}"));
        }
        let chemin = if params.is_empty() {
            "/stages/periodes".to_string()
        } else {
            format!("/stages/periodes?{}", params.join("&"))
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /stages/periodes`.
    pub async fn stages_creer_periode(
        &self,
        b: &CreerPeriodeStageBody,
    ) -> Result<PeriodeStageDto, ApiError> {
        self.appel(Methode::Post, "/stages/periodes", corps(b)?)
            .await
    }

    /// `PUT /stages/periodes/{id}`.
    pub async fn stages_modifier_periode(
        &self,
        id: Uuid,
        b: &ModifierPeriodeStageBody,
    ) -> Result<PeriodeStageDto, ApiError> {
        self.appel(Methode::Put, &format!("/stages/periodes/{id}"), corps(b)?)
            .await
    }

    /// `POST /stages/periodes/{id}/duplication` : la même période l'année suivante (STG-127).
    pub async fn stages_dupliquer_periode(&self, id: Uuid) -> Result<PeriodeStageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/periodes/{id}/duplication"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /stages/periodes/{id}/message-tuteurs` : rend (envoyés, non envoyés).
    pub async fn stages_message_tuteurs(
        &self,
        id: Uuid,
        objet: &str,
        texte: &str,
    ) -> Result<(usize, usize), ApiError> {
        #[derive(serde::Deserialize)]
        struct R {
            envoyes: usize,
            non_envoyes: usize,
        }
        let r: R = self
            .appel(
                Methode::Post,
                &format!("/stages/periodes/{id}/message-tuteurs"),
                Some(json!({ "objet": objet, "texte": texte })),
            )
            .await?;
        Ok((r.envoyes, r.non_envoyes))
    }

    /// `POST /stages/periodes/{id}/referent` : rend (affectés, restants).
    pub async fn stages_affecter_referent(
        &self,
        id: Uuid,
        referent: Uuid,
    ) -> Result<(usize, usize), ApiError> {
        #[derive(serde::Deserialize)]
        struct R {
            affectes: usize,
            restants: usize,
        }
        let r: R = self
            .appel(
                Methode::Post,
                &format!("/stages/periodes/{id}/referent"),
                Some(json!({ "referent_personne_id": referent })),
            )
            .await?;
        Ok((r.affectes, r.restants))
    }

    /// `POST /stages/periodes/{id}/publier`.
    pub async fn stages_publier_periode(
        &self,
        id: Uuid,
        version: i32,
    ) -> Result<PeriodeStageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/periodes/{id}/publier"),
            Some(json!({ "version": version })),
        )
        .await
    }

    /// `POST /stages/periodes/{id}/fermer`.
    pub async fn stages_fermer_periode(
        &self,
        id: Uuid,
        version: i32,
    ) -> Result<PeriodeStageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/periodes/{id}/fermer"),
            Some(json!({ "version": version })),
        )
        .await
    }

    // ───────────── Dossiers de stage (lot ST1 (b)) ─────────────

    /// `GET /stages/dossiers?periode_id=&eleve_id=&etat=`.
    pub async fn stages_dossiers(
        &self,
        f: &FiltreStagesDossiers,
    ) -> Result<Vec<StageListeDto>, ApiError> {
        let mut params = Vec::new();
        if let Some(p) = f.periode_id {
            params.push(format!("periode_id={p}"));
        }
        if let Some(e) = f.eleve_id {
            params.push(format!("eleve_id={e}"));
        }
        if let Some(e) = f.etat.as_deref().filter(|e| !e.is_empty()) {
            params.push(format!("etat={e}"));
        }
        let chemin = if params.is_empty() {
            "/stages/dossiers".to_string()
        } else {
            format!("/stages/dossiers?{}", params.join("&"))
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /stages/dossiers/{id}` : dossier, exigences, contrôles et journal.
    pub async fn stages_dossier(&self, id: Uuid) -> Result<StageDto, ApiError> {
        self.appel(Methode::Get, &format!("/stages/dossiers/{id}"), None)
            .await
    }

    /// `POST /stages/dossiers`.
    pub async fn stages_creer_dossier(&self, b: &CreerStageBody) -> Result<StageDto, ApiError> {
        self.appel(Methode::Post, "/stages/dossiers", corps(b)?)
            .await
    }

    /// `PUT /stages/dossiers/{id}` : remplace la fiche.
    pub async fn stages_modifier_dossier(
        &self,
        id: Uuid,
        b: &ModifierStageBody,
    ) -> Result<StageDto, ApiError> {
        self.appel(Methode::Put, &format!("/stages/dossiers/{id}"), corps(b)?)
            .await
    }

    /// `PUT /stages/dossiers/{id}/horaires`.
    pub async fn stages_definir_horaires(
        &self,
        id: Uuid,
        b: &DefinirHorairesBody,
    ) -> Result<StageDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/stages/dossiers/{id}/horaires"),
            corps(b)?,
        )
        .await
    }

    /// `PUT /stages/dossiers/{id}/activites`.
    pub async fn stages_definir_activites(
        &self,
        id: Uuid,
        b: &DefinirActivitesBody,
    ) -> Result<StageDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/stages/dossiers/{id}/activites"),
            corps(b)?,
        )
        .await
    }

    /// `POST /stages/dossiers/{id}/transitions`.
    pub async fn stages_transition(
        &self,
        id: Uuid,
        b: &TransitionStageBody,
    ) -> Result<StageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/dossiers/{id}/transitions"),
            corps(b)?,
        )
        .await
    }

    /// `POST /stages/dossiers/{id}/retablir` (direction, sept jours).
    pub async fn stages_retablir(&self, id: Uuid, version: i32) -> Result<StageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/dossiers/{id}/retablir"),
            Some(json!({ "version": version })),
        )
        .await
    }

    /// `GET /stages/referents` : le personnel qu'on peut désigner référent.
    pub async fn stages_referents(&self) -> Result<Vec<ReferentStageDto>, ApiError> {
        self.appel(Methode::Get, "/stages/referents", None).await
    }
}

// ───────────────────────── Convention et signatures (lot ST1 (c)) ─────────────────────────

/// Adresse d'une route du lien personnel ; `e` = établissement, lu par le serveur seulement quand l'adresse n'en
/// désigne aucun (labo, démonstration).
fn lien(jeton: &str, suite: &str, etab: Option<Uuid>) -> String {
    let q = etab.map(|e| format!("?e={e}")).unwrap_or_default();
    format!("/signature-stage/{jeton}{suite}{q}")
}

impl ApiClient {
    pub(crate) async fn stages_octets(&self, chemin: &str) -> Result<Vec<u8>, ApiError> {
        let (statut, octets) =
            crate::transport::envoyer_octets(&self.url(chemin), self.auth()).await?;
        if (200..300).contains(&statut) {
            Ok(octets)
        } else {
            Err(ApiError::depuis_statut(
                statut,
                String::from_utf8_lossy(&octets).into_owned(),
            ))
        }
    }

    /// Envoi dont la réponse n'a pas de corps (204).
    async fn stages_sans_retour(
        &self,
        chemin: &str,
        b: Option<serde_json::Value>,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self.appel(Methode::Post, chemin, b).await?;
        Ok(())
    }

    /// `GET /stages/signataires-etablissement`.
    pub async fn stages_signataires_etablissement(
        &self,
    ) -> Result<Vec<SignataireEtablissementDto>, ApiError> {
        self.appel(Methode::Get, "/stages/signataires-etablissement", None)
            .await
    }

    /// `POST /stages/dossiers/{id}/validation` : valide, émet la convention et envoie les liens.
    pub async fn stages_valider(
        &self,
        id: Uuid,
        b: &ValiderStageBody,
    ) -> Result<EnvoisConventionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/dossiers/{id}/validation"),
            corps(b)?,
        )
        .await
    }

    pub async fn stages_signature_defi(&self, id: Uuid) -> Result<DefiSignatureStageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/dossiers/{id}/convention/signature/defi"),
            corps(&json!({}))?,
        )
        .await
    }

    pub async fn stages_signature_etablissement(
        &self,
        id: Uuid,
        b: &SignerEtablissementBody,
    ) -> Result<(), ApiError> {
        self.stages_sans_retour(
            &format!("/stages/dossiers/{id}/convention/signature"),
            corps(b)?,
        )
        .await
    }

    /// `GET /stages/dossiers/{id}/convention`.
    pub async fn stages_convention(&self, id: Uuid) -> Result<ConventionStageSuiviDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/stages/dossiers/{id}/convention"),
            None,
        )
        .await
    }

    pub async fn stages_relancer(
        &self,
        id: Uuid,
        b: &RelanceConventionBody,
    ) -> Result<EnvoisConventionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/dossiers/{id}/convention/relances"),
            corps(b)?,
        )
        .await
    }

    /// Scan déposé par un signataire, à lire avant de l'accepter.
    pub async fn stages_papier_depose(
        &self,
        id: Uuid,
        signataire: Uuid,
    ) -> Result<Vec<u8>, ApiError> {
        self.stages_octets(&format!(
            "/stages/dossiers/{id}/convention/signataires/{signataire}/papier"
        ))
        .await
    }

    pub async fn stages_papier_controle(
        &self,
        id: Uuid,
        signataire: Uuid,
        b: &ControlePapierBody,
    ) -> Result<(), ApiError> {
        self.stages_sans_retour(
            &format!("/stages/dossiers/{id}/convention/signataires/{signataire}/controle"),
            corps(b)?,
        )
        .await
    }

    pub async fn stages_papier(&self, id: Uuid, b: &PapierConventionBody) -> Result<(), ApiError> {
        self.stages_sans_retour(
            &format!("/stages/dossiers/{id}/convention/papier"),
            corps(b)?,
        )
        .await
    }

    pub async fn stages_convention_pdf(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        self.stages_octets(&format!("/stages/dossiers/{id}/convention/pdf"))
            .await
    }

    /// `GET /stages/mes-conventions` (élève, responsables).
    pub async fn stages_mes_conventions(&self) -> Result<Vec<MaConventionDto>, ApiError> {
        self.appel(Methode::Get, "/stages/mes-conventions", None)
            .await
    }

    pub async fn stages_mon_lien(&self, id: Uuid) -> Result<EnvoisConventionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/mes-conventions/{id}/lien"),
            None,
        )
        .await
    }

    pub async fn stages_mon_pdf(&self, id: Uuid) -> Result<Vec<u8>, ApiError> {
        self.stages_octets(&format!("/stages/mes-conventions/{id}/pdf"))
            .await
    }

    /// Lien personnel, sans session.
    pub async fn stages_lien(
        &self,
        jeton: &str,
        etab: Option<Uuid>,
    ) -> Result<LienSignatureDto, ApiError> {
        self.appel(Methode::Get, &lien(jeton, "", etab), None).await
    }

    pub async fn stages_lien_pdf(
        &self,
        jeton: &str,
        etab: Option<Uuid>,
    ) -> Result<Vec<u8>, ApiError> {
        self.stages_octets(&lien(jeton, "/pdf", etab)).await
    }

    pub async fn stages_lien_code(
        &self,
        jeton: &str,
        etab: Option<Uuid>,
    ) -> Result<CodeEnvoyeDto, ApiError> {
        self.appel(Methode::Post, &lien(jeton, "/code", etab), None)
            .await
    }

    pub async fn stages_lien_signer(
        &self,
        jeton: &str,
        etab: Option<Uuid>,
        b: &SignerLienBody,
    ) -> Result<(), ApiError> {
        self.stages_sans_retour(&lien(jeton, "/signature", etab), corps(b)?)
            .await
    }

    pub async fn stages_lien_papier(
        &self,
        jeton: &str,
        etab: Option<Uuid>,
        b: &PapierLienBody,
    ) -> Result<(), ApiError> {
        self.stages_sans_retour(&lien(jeton, "/papier", etab), corps(b)?)
            .await
    }
}

// ───────────────────────── Suivi pendant le stage (lots ST3 et ST5) ─────────────────────────

/// Route du lien du tuteur ; `e` = établissement (labo, démonstration).
fn lien_suivi(jeton: &str, suite: &str, etab: Option<Uuid>) -> String {
    let q = etab.map(|e| format!("?e={e}")).unwrap_or_default();
    format!("/suivi-stage/{jeton}{suite}{q}")
}

impl ApiClient {
    /// `GET /stages/suivis` : mes stagiaires, ou tous avec les droits.
    pub async fn stages_suivis(&self) -> Result<Vec<StageSuiviDto>, ApiError> {
        self.appel(Methode::Get, "/stages/suivis", None).await
    }

    pub async fn stages_suivi(&self, id: Uuid) -> Result<SuiviStageDto, ApiError> {
        self.appel(Methode::Get, &format!("/stages/dossiers/{id}/suivi"), None)
            .await
    }

    pub async fn stages_envoyer_lien_tuteur(&self, id: Uuid) -> Result<(), ApiError> {
        self.stages_sans_retour(&format!("/stages/dossiers/{id}/suivi/lien"), None)
            .await
    }

    pub async fn stages_traiter_signalement(
        &self,
        id: Uuid,
        signalement: Uuid,
        b: &TraiterSignalementStageBody,
    ) -> Result<(), ApiError> {
        self.stages_sans_retour(
            &format!("/stages/dossiers/{id}/suivi/signalements/{signalement}/traitement"),
            corps(b)?,
        )
        .await
    }

    pub async fn stages_competences(&self, id: Uuid) -> Result<Vec<ReferentielStageDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/stages/dossiers/{id}/competences"),
            None,
        )
        .await
    }

    pub async fn stages_demander_evaluation(
        &self,
        id: Uuid,
        b: &DemanderEvaluationStageBody,
    ) -> Result<(), ApiError> {
        self.stages_sans_retour(
            &format!("/stages/dossiers/{id}/evaluation/demande"),
            corps(b)?,
        )
        .await
    }

    pub async fn stages_valider_evaluation(
        &self,
        id: Uuid,
        b: &EvaluerStageBody,
    ) -> Result<(), ApiError> {
        self.stages_sans_retour(
            &format!("/stages/dossiers/{id}/evaluation/validation"),
            corps(b)?,
        )
        .await
    }

    /// La note certificative proposée pour ce stage.
    pub async fn stages_note_proposee(&self, id: Uuid) -> Result<Option<f64>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/stages/dossiers/{id}/note-proposee"),
            None,
        )
        .await
    }

    pub async fn stages_note_proposer(&self, id: Uuid, note: Option<f64>) -> Result<(), ApiError> {
        self.stages_sans_retour(
            &format!("/stages/dossiers/{id}/note-proposee"),
            Some(json!({ "note": note })),
        )
        .await
    }

    /// Les notes proposées aux professeurs de l'élève.
    pub async fn stages_notes_proposees(&self) -> Result<Vec<NoteStageProposeeDto>, ApiError> {
        self.appel(Methode::Get, "/stages/notes-proposees", None)
            .await
    }

    /// `GET /stages/dossiers/{id}/abri` : mise à l'abri, référent et direction.
    pub async fn stages_abri(&self, id: Uuid) -> Result<AbriStageDto, ApiError> {
        self.appel(Methode::Get, &format!("/stages/dossiers/{id}/abri"), None)
            .await
    }

    pub async fn stages_abri_declencher(&self, id: Uuid) -> Result<(), ApiError> {
        self.stages_sans_retour(&format!("/stages/dossiers/{id}/abri"), None)
            .await
    }

    pub async fn stages_abri_prevenir(
        &self,
        id: Uuid,
        b: &PrevenirOrganismeBody,
    ) -> Result<(), ApiError> {
        self.stages_sans_retour(&format!("/stages/dossiers/{id}/abri/message"), corps(b)?)
            .await
    }

    pub async fn stages_abri_lever(&self, id: Uuid, b: &LeverAbriBody) -> Result<(), ApiError> {
        self.stages_sans_retour(&format!("/stages/dossiers/{id}/abri/levee"), corps(b)?)
            .await
    }

    pub async fn stages_abri_reglages(&self) -> Result<ReglagesAbriDto, ApiError> {
        self.appel(Methode::Get, "/stages/abri/reglages", None)
            .await
    }

    pub async fn stages_abri_regler(
        &self,
        b: &ReglagesAbriDto,
    ) -> Result<ReglagesAbriDto, ApiError> {
        self.appel(Methode::Put, "/stages/abri/reglages", corps(b)?)
            .await
    }

    pub async fn stages_alerter(&self, id: Uuid, b: &SignalerStageBody) -> Result<(), ApiError> {
        self.stages_sans_retour(&format!("/stages/mes-conventions/{id}/alerte"), corps(b)?)
            .await
    }

    pub async fn stages_lien_tuteur(
        &self,
        jeton: &str,
        etab: Option<Uuid>,
    ) -> Result<LienTuteurDto, ApiError> {
        self.appel(Methode::Get, &lien_suivi(jeton, "", etab), None)
            .await
    }

    pub async fn stages_lien_signaler(
        &self,
        jeton: &str,
        etab: Option<Uuid>,
        b: &SignalerStageBody,
    ) -> Result<(), ApiError> {
        self.stages_sans_retour(&lien_suivi(jeton, "/signalements", etab), corps(b)?)
            .await
    }

    pub async fn stages_lien_evaluer(
        &self,
        jeton: &str,
        etab: Option<Uuid>,
        b: &EvaluerStageBody,
    ) -> Result<(), ApiError> {
        self.stages_sans_retour(&lien_suivi(jeton, "/evaluation", etab), corps(b)?)
            .await
    }
}

// ───────────────────────── Contrôles réglementaires (lot ST2) ─────────────────────────

use ent_types::stages_reglementaire::*;

impl ApiClient {
    pub async fn stages_derogations(&self) -> Result<Vec<DerogationEtabDto>, ApiError> {
        self.appel(Methode::Get, "/stages/derogations", None).await
    }

    pub async fn stages_declarer_derogation(
        &self,
        b: &DeclarerDerogationBody,
    ) -> Result<Vec<DerogationEtabDto>, ApiError> {
        self.appel(Methode::Post, "/stages/derogations", corps(b)?)
            .await
    }

    pub async fn stages_gratifications_minimales(
        &self,
    ) -> Result<Vec<GratificationMinimumDto>, ApiError> {
        self.appel(Methode::Get, "/stages/gratification-minimum", None)
            .await
    }

    pub async fn stages_ajouter_gratification_minimale(
        &self,
        b: &NouvelleGratificationBody,
    ) -> Result<Vec<GratificationMinimumDto>, ApiError> {
        self.appel(Methode::Post, "/stages/gratification-minimum", corps(b)?)
            .await
    }

    pub async fn stages_reglement(&self, id: Uuid) -> Result<ReglementStageDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/stages/dossiers/{id}/reglementaire"),
            None,
        )
        .await
    }

    pub async fn stages_modifier_reglement(
        &self,
        id: Uuid,
        b: &ModifierReglementBody,
    ) -> Result<ReglementStageDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/stages/dossiers/{id}/reglementaire"),
            corps(b)?,
        )
        .await
    }

    pub async fn stages_demander_aptitude(&self, id: Uuid) -> Result<ReglementStageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/dossiers/{id}/aptitude"),
            corps(&serde_json::json!({}))?,
        )
        .await
    }

    pub async fn stages_ajouter_habilitation(
        &self,
        id: Uuid,
        b: &AjouterHabilitationBody,
    ) -> Result<ReglementStageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/dossiers/{id}/habilitations"),
            corps(b)?,
        )
        .await
    }

    pub async fn stages_autoriser_nuit(
        &self,
        id: Uuid,
        version: i32,
    ) -> Result<ReglementStageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/stages/dossiers/{id}/nuit"),
            corps(&ent_types::stages::VersionBody { version })?,
        )
        .await
    }

    pub async fn stages_deroger_exigence(
        &self,
        id: Uuid,
        b: &DerogerExigenceBody,
    ) -> Result<(), ApiError> {
        self.stages_sans_retour(
            &format!("/stages/dossiers/{id}/derogation-exigence"),
            corps(b)?,
        )
        .await
    }

    pub async fn stages_aptitudes(&self) -> Result<Vec<AptitudeStageDto>, ApiError> {
        self.appel(Methode::Get, "/stages/aptitudes", None).await
    }

    pub async fn stages_rendre_aptitude(&self, demande: Uuid, avis: &str) -> Result<(), ApiError> {
        self.stages_sans_retour(
            &format!("/stages/aptitudes/{demande}"),
            corps(&RendreAptitudeBody {
                avis: avis.to_string(),
            })?,
        )
        .await
    }

    pub async fn stages_parapheur(&self) -> Result<Vec<ParapheurStageDto>, ApiError> {
        self.appel(Methode::Get, "/stages/parapheur", None).await
    }
}

#[derive(Clone, Debug, PartialEq, serde::Deserialize)]
pub struct NoteStageProposeeDto {
    pub eleve: String,
    pub organisme: String,
    pub du: Option<chrono::NaiveDate>,
    pub au: Option<chrono::NaiveDate>,
    pub note: f64,
}
