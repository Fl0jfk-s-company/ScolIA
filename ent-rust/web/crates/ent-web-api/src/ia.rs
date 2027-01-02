//! Socle 30 (assistant IA) : routes `/ia/*` d'`ent-api` ; types d'`ent-types::ia`.

use ent_types::ia::*;

use crate::{ApiClient, ApiError, Methode};

#[derive(serde::Deserialize)]
struct MessagePrepareEtape {
    brouillon_id: uuid::Uuid,
}

fn corps<T: serde::Serialize>(valeur: &T) -> Result<Option<serde_json::Value>, ApiError> {
    serde_json::to_value(valeur)
        .map(Some)
        .map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /ia/etat` : l'assistant est-il actif, quelles tâches sont ouvertes (tout le personnel).
    pub async fn ia_etat(&self) -> Result<EtatIaDto, ApiError> {
        self.appel(Methode::Get, "/ia/etat", None).await
    }

    /// `POST /copilote/ask` : question chiffrée sur l'établissement. Un refus de droit revient en 403 avec la même forme :
    /// il est rendu comme une réponse, pour que la phrase du serveur s'affiche.
    pub async fn copilote_demander(&self, question: &str) -> Result<ReponseCopiloteDto, ApiError> {
        let b = corps(&serde_json::json!({ "question": question }))?;
        match self.appel(Methode::Post, "/copilote/ask", b).await {
            Err(ApiError::Interdit(c)) => {
                serde_json::from_str(&c).map_err(|_| ApiError::Interdit(c))
            }
            r => r,
        }
    }

    /// `POST /ia/retours` : mon avis sur une de mes demandes (un seul par demande, le dernier remplace).
    pub async fn ia_retour_poser(&self, b: &RetourIaBody) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/ia/retours", corps(b)?).await
    }

    /// `POST /ia/fils/{id}/resume` : résumé d'un fil que la personne peut lire.
    pub async fn ia_resumer_fil(&self, fil: uuid::Uuid) -> Result<ReponseTacheIaDto, ApiError> {
        self.appel(Methode::Post, &format!("/ia/fils/{fil}/resume"), None)
            .await
    }

    /// `GET /ia/consommation/etablissement` : tableau des coûts du mois.
    pub async fn ia_couts(&self) -> Result<CoutsIaDto, ApiError> {
        self.appel(Methode::Get, "/ia/consommation/etablissement", None)
            .await
    }

    /// `GET /ia/journal` : journal de l'IA de l'établissement (`ia.journal.lire`), jamais de contenu.
    pub async fn ia_journal(
        &self,
        limite: i64,
        avant: Option<chrono::DateTime<chrono::Utc>>,
        filtres: &str,
    ) -> Result<Vec<LigneJournalIaDto>, ApiError> {
        let mut chemin = format!("/ia/journal?limite={limite}{filtres}");
        if let Some(a) = avant {
            // Horodatage RFC 3339 : le « + » du fuseau serait lu comme une espace, on le code.
            let t = a.to_rfc3339_opts(chrono::SecondsFormat::Micros, true);
            chemin.push_str(&format!("&avant={}", t.replace('+', "%2B")));
        }
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /ia/retours/synthese` : retours « utile / pas utile » par tâche, sans identité ni contenu.
    pub async fn ia_retours_synthese(&self) -> Result<Vec<SyntheseRetoursIaDto>, ApiError> {
        self.appel(Methode::Get, "/ia/retours/synthese", None).await
    }

    /// `GET /ia/exclusions` : élèves marqués « hors IA » (`ia.parametrer`).
    pub async fn ia_exclusions(&self) -> Result<ExclusionsIaDto, ApiError> {
        self.appel(Methode::Get, "/ia/exclusions", None).await
    }

    /// `POST /ia/exclusions/{eleve}` : pose la marque.
    pub async fn ia_exclusion_poser(
        &self,
        eleve: uuid::Uuid,
        b: &ExclusionIaBody,
    ) -> Result<(), ApiError> {
        self.appel(Methode::Post, &format!("/ia/exclusions/{eleve}"), corps(b)?)
            .await
    }

    /// `DELETE /ia/exclusions/{eleve}` : lève la marque, l'historique reste.
    pub async fn ia_exclusion_lever(&self, eleve: uuid::Uuid) -> Result<(), ApiError> {
        self.appel(Methode::Delete, &format!("/ia/exclusions/{eleve}"), None)
            .await
    }

    /// `GET /ia/reglages`.
    pub async fn ia_reglages(&self) -> Result<ReglagesIaDto, ApiError> {
        self.appel(Methode::Get, "/ia/reglages", None).await
    }

    /// `PUT /ia/reglages` (`ia.parametrer`).
    pub async fn ia_modifier_reglages(
        &self,
        b: &ModifReglagesIaBody,
    ) -> Result<ReglagesIaDto, ApiError> {
        self.appel(Methode::Put, "/ia/reglages", corps(b)?).await
    }

    /// `POST /ia/coupe-circuit` : coupe l'assistant tout de suite, sans rien effacer.
    pub async fn ia_coupe_circuit(&self) -> Result<ReglagesIaDto, ApiError> {
        self.appel(Methode::Post, "/ia/coupe-circuit", None).await
    }

    /// `PUT /ia/taches-ouvertes` : ouvre ou ferme une tâche pour un profil.
    pub async fn ia_ouvrir_tache(&self, b: &OuvrirTacheIaBody) -> Result<(), ApiError> {
        self.appel(Methode::Put, "/ia/taches-ouvertes", corps(b)?)
            .await
    }

    /// `GET /ia/observations` : les fonctions en observation.
    pub async fn ia_observations(&self) -> Result<Vec<ObservationIaDto>, ApiError> {
        self.appel(Methode::Get, "/ia/observations", None).await
    }

    /// `PUT /ia/observations` : met en observation ou rouvre.
    pub async fn ia_regler_observation(&self, b: &ReglerObservationIaBody) -> Result<(), ApiError> {
        self.appel(Methode::Put, "/ia/observations", corps(b)?)
            .await
    }

    /// `GET /ia/fournisseur`.
    pub async fn ia_fournisseur(&self) -> Result<FournisseurIaDto, ApiError> {
        self.appel(Methode::Get, "/ia/fournisseur", None).await
    }

    /// `PUT /ia/fournisseur` : branche ou coupe le fournisseur de l'établissement.
    pub async fn ia_regler_fournisseur(
        &self,
        b: &ReglerFournisseurIaBody,
    ) -> Result<FournisseurIaDto, ApiError> {
        self.appel(Methode::Put, "/ia/fournisseur", corps(b)?).await
    }

    /// `POST /ia/taches/{tache}` : lance une tâche ; la réponse n'est conservée nulle part.
    pub async fn ia_comprendre(&self, demande: &str) -> Result<ComprisDto, ApiError> {
        self.appel(
            Methode::Post,
            "/ia/comprendre",
            corps(&DemandeComprisBody {
                demande: demande.to_string(),
            })?,
        )
        .await
    }

    pub async fn ia_lancer_tache(
        &self,
        tache: &str,
        b: &DemandeTacheIaBody,
    ) -> Result<ReponseTacheIaDto, ApiError> {
        self.appel(Methode::Post, &format!("/ia/taches/{tache}"), corps(b)?)
            .await
    }

    /// `GET /ia/metiers` : les fonctions de l'assistant propres aux domaines, ouvertes à cette personne.
    pub async fn ia_metiers(&self) -> Result<Vec<MetierIaDto>, ApiError> {
        self.appel(Methode::Get, "/ia/metiers", None).await
    }

    /// `GET /ia/metiers/{code}/choix` : les élèves (par nom) ou les boîtes proposés avant de lancer.
    pub async fn ia_metier_choix(
        &self,
        code: &str,
        q: &str,
    ) -> Result<Vec<ChoixMetierIaDto>, ApiError> {
        let q = crate::encoder_requete(q);
        self.appel(
            Methode::Get,
            &format!("/ia/metiers/{code}/choix?q={q}"),
            None,
        )
        .await
    }

    /// `POST /ia/metiers/{code}` : lance la fonction ; la réponse n'est conservée nulle part.
    pub async fn ia_metier_lancer(
        &self,
        code: &str,
        b: &DemandeMetierIaBody,
    ) -> Result<ReponseTacheIaDto, ApiError> {
        self.appel(Methode::Post, &format!("/ia/metiers/{code}"), corps(b)?)
            .await
    }

    /// `POST /ia/messages/preparer` : l'assistant rédige un message ; rend la carte à confirmer (rien n'est envoyé).
    pub async fn ia_preparer_message(
        &self,
        b: &PreparerMessageIaBody,
    ) -> Result<MessagePrepareIaDto, ApiError> {
        self.appel(Methode::Post, "/ia/messages/preparer", corps(b)?)
            .await
    }

    /// `GET /ia/plans` : mes enchaînements encore en cours.
    pub async fn ia_plans(&self) -> Result<Vec<PlanIaDto>, ApiError> {
        self.appel(Methode::Get, "/ia/plans", None).await
    }

    pub async fn ia_plan(&self, id: uuid::Uuid) -> Result<PlanIaDto, ApiError> {
        self.appel(Methode::Get, &format!("/ia/plans/{id}"), None)
            .await
    }

    /// `POST /ia/plans` : un enchaînement de 2 à 5 actions ; rien n'est préparé ni exécuté.
    pub async fn ia_plan_creer(&self, b: &NouveauPlanIaBody) -> Result<PlanIaDto, ApiError> {
        self.appel(Methode::Post, "/ia/plans", corps(b)?).await
    }

    /// `POST /ia/plans/{id}/etapes/{rang}` : ici pour arrêter (`abandonnee`).
    pub async fn ia_plan_arreter(&self, id: uuid::Uuid, rang: i32) -> Result<PlanIaDto, ApiError> {
        let b = EtapePlanIaBody {
            vers: "abandonnee".into(),
        };
        self.appel(
            Methode::Post,
            &format!("/ia/plans/{id}/etapes/{rang}"),
            corps(&b)?,
        )
        .await
    }

    /// Prépare la carte d'une étape à partir de paramètres (identifiants, dates, codes) ; rend l'identifiant de la carte.
    pub async fn ia_plan_preparer(
        &self,
        plan: uuid::Uuid,
        rang: i32,
        parametres: &[ParametreIaBody],
    ) -> Result<uuid::Uuid, ApiError> {
        let carte: MessagePrepareEtape = self
            .appel(
                Methode::Post,
                &format!("/ia/plans/{plan}/etapes/{rang}/preparer"),
                Some(serde_json::json!({ "parametres": parametres })),
            )
            .await?;
        Ok(carte.brouillon_id)
    }

    /// Enregistre le message d'une étape comme brouillon de messagerie et prépare sa carte ; rend l'identifiant de la carte.
    /// Si la carte est refusée, le brouillon de messagerie est retiré.
    pub async fn ia_plan_preparer_message(
        &self,
        plan: uuid::Uuid,
        rang: i32,
        fil: uuid::Uuid,
        texte: &str,
    ) -> Result<uuid::Uuid, ApiError> {
        #[derive(serde::Deserialize)]
        struct Id {
            id: uuid::Uuid,
        }
        let b: Id = self
            .appel(
                Methode::Post,
                "/messagerie/brouillons",
                Some(serde_json::json!({ "fil_id": fil, "corps": texte })),
            )
            .await?;
        let carte: Result<MessagePrepareEtape, ApiError> = self
            .appel(
                Methode::Post,
                &format!("/ia/plans/{plan}/etapes/{rang}/preparer"),
                Some(
                    serde_json::json!({ "parametres": [{ "nom": "brouillon_id", "uuid": b.id }] }),
                ),
            )
            .await;
        match carte {
            Ok(c) => Ok(c.brouillon_id),
            Err(e) => {
                let _ = self.supprimer_brouillon(b.id).await;
                Err(e)
            }
        }
    }

    /// `POST /ia/documents/rechercher` : recherche seule (sans modèle) dans les documents publiés pour moi.
    pub async fn ia_documents_rechercher(
        &self,
        b: &QuestionDocumentIaBody,
    ) -> Result<ReponseDocumentIaDto, ApiError> {
        self.appel(Methode::Post, "/ia/documents/rechercher", corps(b)?)
            .await
    }

    /// `POST /ia/documents/question` : l'assistant répond à partir des seuls documents publiés (sources toujours rendues).
    pub async fn ia_documents_question(
        &self,
        b: &QuestionDocumentIaBody,
    ) -> Result<ReponseDocumentIaDto, ApiError> {
        self.appel(Methode::Post, "/ia/documents/question", corps(b)?)
            .await
    }

    /// `GET /ia/documents` : les entrées de l'établissement (gestion, `ia.parametrer`).
    pub async fn ia_documents(&self) -> Result<Vec<DocumentGereIaDto>, ApiError> {
        self.appel(Methode::Get, "/ia/documents", None).await
    }

    /// `POST /ia/documents` : crée une entrée (à valider par une autre personne).
    pub async fn ia_creer_document(&self, b: &CreerDocumentIaBody) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Post, "/ia/documents", corps(b)?)
            .await
            .map(|_| ())
    }

    /// `POST /ia/documents/{id}/valider` ou `/retirer`.
    pub async fn ia_decider_document(&self, id: uuid::Uuid, action: &str) -> Result<(), ApiError> {
        self.appel(Methode::Post, &format!("/ia/documents/{id}/{action}"), None)
            .await
    }

    /// `POST /ia/incidents` : ouvre un incident d'accès à une conversation (la validation revient à une autre personne).
    pub async fn ia_ouvrir_incident(&self, b: &OuvrirIncidentIaBody) -> Result<(), ApiError> {
        self.appel::<serde_json::Value>(Methode::Post, "/ia/incidents", corps(b)?)
            .await
            .map(|_| ())
    }

    /// `GET /ia/incidents` : les incidents de l'établissement (sans contenu).
    pub async fn ia_incidents(&self) -> Result<Vec<IncidentIaDto>, ApiError> {
        self.appel(Methode::Get, "/ia/incidents", None).await
    }

    /// `GET /ia/incidents/me-concernant` : les incidents qui touchent mes conversations.
    pub async fn ia_incidents_me_concernant(&self) -> Result<Vec<IncidentAuteurIaDto>, ApiError> {
        self.appel(Methode::Get, "/ia/incidents/me-concernant", None)
            .await
    }

    /// `POST /ia/incidents/{id}/valider` ou `/refuser` ou `/clore`.
    pub async fn ia_decider_incident(&self, id: uuid::Uuid, action: &str) -> Result<(), ApiError> {
        self.appel(Methode::Post, &format!("/ia/incidents/{id}/{action}"), None)
            .await
    }

    /// `GET /ia/incidents/{id}/conversation` : lecture exceptionnelle (7 jours, journalisée).
    pub async fn ia_incident_conversation(
        &self,
        id: uuid::Uuid,
    ) -> Result<ConversationCompleteIaDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/ia/incidents/{id}/conversation"),
            None,
        )
        .await
    }

    /// `GET /ia/conversations` : toutes mes conversations (500 au plus ; elles s'effacent en 30 jours), pour que
    /// la liste et la copie personnelle ne s'arrêtent pas aux 50 dernières.
    pub async fn ia_conversations(&self) -> Result<Vec<ConversationIaDto>, ApiError> {
        self.appel(Methode::Get, "/ia/conversations?limite=500", None)
            .await
    }

    /// `POST /ia/conversations` : ouvre une conversation ; renvoie son identifiant.
    pub async fn ia_creer_conversation(
        &self,
        b: &NouvelleConversationIaDto,
    ) -> Result<serde_json::Value, ApiError> {
        self.appel(Methode::Post, "/ia/conversations", corps(b)?)
            .await
    }

    /// `GET /ia/conversations/{id}` : relue en base.
    pub async fn ia_conversation(
        &self,
        id: uuid::Uuid,
    ) -> Result<ConversationCompleteIaDto, ApiError> {
        self.appel(Methode::Get, &format!("/ia/conversations/{id}"), None)
            .await
    }

    /// `POST /ia/conversations/{id}/messages`.
    pub async fn ia_ajouter_message(
        &self,
        id: uuid::Uuid,
        b: &NouveauMessageIaDto,
    ) -> Result<serde_json::Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/ia/conversations/{id}/messages"),
            corps(b)?,
        )
        .await
    }

    /// `DELETE /ia/conversations/{id}`.
    pub async fn ia_effacer_conversation(&self, id: uuid::Uuid) -> Result<(), ApiError> {
        self.appel(Methode::Delete, &format!("/ia/conversations/{id}"), None)
            .await
    }

    /// `GET /ia/preferences`.
    pub async fn ia_preferences(&self) -> Result<PreferenceIaDto, ApiError> {
        self.appel(Methode::Get, "/ia/preferences", None).await
    }

    /// `PUT /ia/preferences`.
    pub async fn ia_poser_preferences(&self, b: &PreferenceIaDto) -> Result<(), ApiError> {
        self.appel(Methode::Put, "/ia/preferences", corps(b)?).await
    }

    /// `POST /ia/formation/suivie`.
    pub async fn ia_formation_suivie(&self) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/ia/formation/suivie", None)
            .await
    }

    /// `GET /ia/consommation` : mon quota du jour et le plafond du mois.
    pub async fn ia_consommation(&self) -> Result<ConsommationIaDto, ApiError> {
        self.appel(Methode::Get, "/ia/consommation", None).await
    }

    /// `POST /ia/assiduite/declaration` : ce que l'ENT lit dans la phrase. Rien n'est écrit.
    pub async fn ia_lire_absence(
        &self,
        texte: String,
    ) -> Result<PropositionAbsenceIaDto, ApiError> {
        let b = corps(&PhraseAbsenceIaBody { texte })?;
        self.appel(Methode::Post, "/ia/assiduite/declaration", b)
            .await
    }

    /// `POST /ia/assiduite/appel` : ce que l'ENT lit dans l'appel dicté. Rien n'est écrit.
    pub async fn ia_dicter_appel(
        &self,
        appel_id: uuid::Uuid,
        texte: String,
    ) -> Result<PropositionAppelIaDto, ApiError> {
        let b = corps(&DicterAppelIaBody { appel_id, texte })?;
        self.appel(Methode::Post, "/ia/assiduite/appel", b).await
    }

    /// `POST /ia/brouillons` : prépare la carte à confirmer.
    pub async fn ia_preparer_brouillon(
        &self,
        b: &PreparerBrouillonIaBody,
    ) -> Result<BrouillonPrepareIaDto, ApiError> {
        self.appel(Methode::Post, "/ia/brouillons", corps(b)?).await
    }

    /// `GET /ia/brouillons/{id}` : l'aperçu d'un brouillon, rédigé par le serveur.
    pub async fn ia_brouillon(&self, id: uuid::Uuid) -> Result<BrouillonIaDto, ApiError> {
        self.appel(Methode::Get, &format!("/ia/brouillons/{id}"), None)
            .await
    }

    /// `POST /ia/brouillons/{id}/confirmer` : sans aucun paramètre.
    pub async fn ia_confirmer_brouillon(
        &self,
        id: uuid::Uuid,
    ) -> Result<IssueConfirmationIaDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/ia/brouillons/{id}/confirmer"),
            None,
        )
        .await
    }

    /// `POST /ia/brouillons/{id}/abandonner`.
    pub async fn ia_abandonner_brouillon(&self, id: uuid::Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/ia/brouillons/{id}/abandonner"),
            None,
        )
        .await
    }

    /// `POST /ia/brouillons/{id}/elements/{rang}/retenir`.
    pub async fn ia_retenir_element(
        &self,
        id: uuid::Uuid,
        rang: i16,
        retenu: bool,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/ia/brouillons/{id}/elements/{rang}/retenir"),
            corps(&RetenirElementIaBody { retenu })?,
        )
        .await
    }
}
