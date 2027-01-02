//! Service des admissions, préinscriptions, inscriptions, réinscriptions et imports
//! (socle 2, lot S2-3) : routes `/inscriptions/*`, `/preinscription/*`, `/imports/*`
//! d'`ent-api`. Les droits, la vérification de l'e-mail, les transitions et les effets
//! d'une validation restent décidés par le serveur ; ce client transporte.
//!
//! Deux modes :
//! - personnel et responsables connectés : méthodes de [`ApiClient`] (cookie ou Bearer) ;
//! - famille en préinscription (sans compte) : [`ClientPreinscription`], appels directs
//!   (même origine) avec le jeton remis après vérification, **gardé en mémoire seulement**.

use ent_types::inscriptions::*;
use ent_types::inscriptions_contrat::{ContratDto, PropositionContratBody, SignatureContratBody};
use ent_types::inscriptions_pieces::{
    AccordPublicDto, CodeEnvoyeDto, JetonAccordBody, ReponseAccordBody, ReponseEnregistreeDto,
};
use uuid::Uuid;

use crate::{transport, ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    pub async fn campagnes_inscription(&self) -> Result<Vec<CampagneDto>, ApiError> {
        self.appel(Methode::Get, "/inscriptions/campagnes", None)
            .await
    }

    pub async fn creer_campagne(&self, b: &CampagneBody) -> Result<CampagneDto, ApiError> {
        self.appel(Methode::Post, "/inscriptions/campagnes", Some(corps(b)?))
            .await
    }

    /// `PUT /inscriptions/campagnes/{id}/formulaire` : champs facultatifs du formulaire des familles.
    pub async fn regler_formulaire_campagne(
        &self,
        id: Uuid,
        b: &ReglageFormulaireBody,
    ) -> Result<CampagneDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/inscriptions/campagnes/{id}/formulaire"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn ouvrir_campagne(&self, id: Uuid) -> Result<OuvertureCampagneDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/campagnes/{id}/ouvrir"),
            None,
        )
        .await
    }

    /// Brouillon de l'année suivante, copié de cette campagne.
    /// `GET /inscriptions/invitations/a-renvoyer`.
    pub async fn invitations_a_renvoyer(&self) -> Result<Vec<InvitationARenvoyerDto>, ApiError> {
        self.appel(Methode::Get, "/inscriptions/invitations/a-renvoyer", None)
            .await
    }

    pub async fn renvoyer_invitation(
        &self,
        id: Uuid,
        body: &RenvoiInvitationBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/invitations/{id}/renvoyer"),
            Some(corps(body)?),
        )
        .await
    }

    pub async fn reprendre_campagne(&self, id: Uuid) -> Result<CampagneDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/campagnes/{id}/reprendre"),
            None,
        )
        .await
    }

    /// `planifiee` programme l'ouverture et la fermeture aux dates de la campagne ; `brouillon`
    /// annule la programmation.
    pub async fn statut_campagne(&self, id: Uuid, statut: &str) -> Result<CampagneDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/campagnes/{id}/statut"),
            Some(serde_json::json!({ "statut": statut })),
        )
        .await
    }

    pub async fn fermer_campagne(&self, id: Uuid) -> Result<CampagneDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/campagnes/{id}/fermer"),
            None,
        )
        .await
    }

    pub async fn dossiers_inscription(
        &self,
        campagne_id: Option<Uuid>,
    ) -> Result<Vec<DossierResumeDto>, ApiError> {
        let chemin = match campagne_id {
            Some(c) => format!("/inscriptions/dossiers?campagne_id={c}"),
            None => "/inscriptions/dossiers".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn dossier_inscription(&self, id: Uuid) -> Result<DossierDto, ApiError> {
        self.appel(Methode::Get, &format!("/inscriptions/dossiers/{id}"), None)
            .await
    }

    pub async fn changer_statut_dossier(
        &self,
        id: Uuid,
        b: &StatutBody,
    ) -> Result<DossierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{id}/statut"),
            Some(corps(b)?),
        )
        .await
    }

    /// INS-57 : la direction protège un responsable du dossier (motif scellé).
    pub async fn ne_pas_solliciter_responsable(
        &self,
        id: Uuid,
        b: &NePasSolliciterBody,
    ) -> Result<NePasSolliciterDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{id}/ne-pas-solliciter"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn consultations_dossier(
        &self,
        id: Uuid,
    ) -> Result<Vec<ConsultationDossierDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/dossiers/{id}/consultations"),
            None,
        )
        .await
    }

    /// I16 : aperçu des candidats non admis dont les données peuvent être effacées.
    pub async fn apercu_effacement_candidats(&self) -> Result<EffacementCandidatsDto, ApiError> {
        self.appel(Methode::Get, "/inscriptions/effacement", None)
            .await
    }

    pub async fn effacer_candidats(
        &self,
        b: &EffacementCandidatsBody,
    ) -> Result<EffacementCandidatsDto, ApiError> {
        self.appel(Methode::Post, "/inscriptions/effacement", Some(corps(b)?))
            .await
    }

    pub async fn decider_piece(
        &self,
        id: Uuid,
        code: &str,
        b: &PieceDecisionBody,
    ) -> Result<DossierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{id}/pieces/{code}"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn commenter_dossier(
        &self,
        id: Uuid,
        b: &CommentaireBody,
    ) -> Result<DossierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{id}/commentaires"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn relancer_dossier(&self, id: Uuid) -> Result<serde_json::Value, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{id}/relancer"),
            None,
        )
        .await
    }

    pub async fn decider_dossier(
        &self,
        id: Uuid,
        b: &DecisionBody,
    ) -> Result<DossierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{id}/decision"),
            Some(corps(b)?),
        )
        .await
    }

    /// Correspondances possibles (élèves, personnes, foyers) à confirmer avant la validation.
    pub async fn correspondances_dossier(&self, id: Uuid) -> Result<CorrespondancesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/dossiers/{id}/correspondances"),
            None,
        )
        .await
    }

    pub async fn valider_dossier(
        &self,
        id: Uuid,
        b: &ValidationBody,
    ) -> Result<ValidationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{id}/valider"),
            Some(corps(b)?),
        )
        .await
    }

    /// Responsable connecté : dossiers de réinscription de ses enfants.
    pub async fn mes_reinscriptions(&self) -> Result<Vec<DossierDto>, ApiError> {
        self.appel(Methode::Get, "/inscriptions/famille/reinscriptions", None)
            .await
    }

    pub async fn confirmer_reinscription(
        &self,
        id: Uuid,
        b: &ConfirmationReinscriptionBody,
    ) -> Result<DossierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/famille/reinscriptions/{id}/confirmer"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn annoncer_depart(&self, id: Uuid, b: &DepartBody) -> Result<DossierDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/famille/reinscriptions/{id}/depart"),
            Some(corps(b)?),
        )
        .await
    }

    /// La famille revient sur son annonce de départ (avant confirmation).
    pub async fn annuler_depart_eleve(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/famille/reinscriptions/{id}/depart/annuler"),
            None,
        )
        .await
    }

    pub async fn departs(&self) -> Result<Vec<DepartDto>, ApiError> {
        self.appel(Methode::Get, "/departs", None).await
    }

    pub async fn confirmer_depart(
        &self,
        id: Uuid,
        b: &DepartConfirmationBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/departs/{id}/confirmer"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn ecarter_depart(&self, id: Uuid, b: &DepartEcartBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/departs/{id}/ecarter"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn cocher_depart(
        &self,
        id: Uuid,
        code: &str,
        b: &DepartLigneBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/departs/{id}/lignes/{code}"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn dossiers_prets(&self, campagne: Uuid) -> Result<Vec<DossierPretDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/campagnes/{campagne}/prets"),
            None,
        )
        .await
    }

    pub async fn valider_lot(
        &self,
        campagne: Uuid,
        b: &LotValidationBody,
    ) -> Result<LotValidationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/campagnes/{campagne}/valider-lot"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn relances_familles(&self) -> Result<Vec<RelanceFamilleDto>, ApiError> {
        self.appel(Methode::Get, "/inscriptions/relances-familles", None)
            .await
    }

    pub async fn relancer_familles(
        &self,
        b: &RelanceFamillesBody,
    ) -> Result<RelanceFamillesDto, ApiError> {
        self.appel(
            Methode::Post,
            "/inscriptions/relances-familles",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn previsualiser_import(&self, b: &ImportBody) -> Result<LotImportDto, ApiError> {
        self.appel(Methode::Post, "/imports/eleves", Some(corps(b)?))
            .await
    }

    /// Import SIECLE BEE (X5, expérimental) : rapport de lecture + lot prévisualisé.
    pub async fn previsualiser_import_siecle(
        &self,
        b: &ImportSiecleBody,
    ) -> Result<ApercuSiecleDto, ApiError> {
        self.appel(Methode::Post, "/imports/siecle", Some(corps(b)?))
            .await
    }

    pub async fn lot_import(&self, lot_id: Uuid) -> Result<LotImportDto, ApiError> {
        self.appel(Methode::Get, &format!("/imports/{lot_id}"), None)
            .await
    }

    /// Corrige une ligne du lot (rejet, ou classe d'un élève déjà présent).
    pub async fn traiter_ligne_import(
        &self,
        ligne_id: Uuid,
        b: &TraiterLigneBody,
    ) -> Result<LigneImportDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/imports/lignes/{ligne_id}/traiter"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn appliquer_import(&self, lot_id: Uuid) -> Result<LotImportDto, ApiError> {
        self.appel(Methode::Post, &format!("/imports/{lot_id}/appliquer"), None)
            .await
    }
}

/// Client de la famille en préinscription : routes publiques puis jeton vérifié.
#[derive(Clone, Default)]
pub struct ClientPreinscription {
    base: String,
    jeton: Option<String>,
}

impl std::fmt::Debug for ClientPreinscription {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClientPreinscription")
            .field("base", &self.base)
            .field("jeton", &self.jeton.as_ref().map(|_| "<masqué>"))
            .finish()
    }
}

impl ApiClient {
    pub async fn contrat_dossier(&self, id: Uuid) -> Result<Option<ContratDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/inscriptions/dossiers/{id}/contrat"),
            None,
        )
        .await
    }

    pub async fn proposer_contrat(
        &self,
        id: Uuid,
        b: &PropositionContratBody,
    ) -> Result<ContratDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/inscriptions/dossiers/{id}/contrat"),
            Some(corps(b)?),
        )
        .await
    }
}

impl ClientPreinscription {
    /// `base` vide = même origine (navigateur).
    pub fn new(base: impl Into<String>) -> Self {
        Self {
            base: base.into(),
            jeton: None,
        }
    }

    pub fn avec_jeton(&self, jeton: String) -> Self {
        Self {
            base: self.base.clone(),
            jeton: Some(jeton),
        }
    }

    pub fn est_verifie(&self) -> bool {
        self.jeton.is_some()
    }

    pub(crate) async fn appel<T: serde::de::DeserializeOwned>(
        &self,
        methode: Methode,
        chemin: &str,
        corps: Option<serde_json::Value>,
    ) -> Result<T, ApiError> {
        let auth = match self.jeton.as_deref() {
            Some(j) => transport::Auth::Preinscription(j),
            None => transport::Auth::Aucun,
        };
        let (statut, texte) =
            transport::envoyer(methode, &format!("{}{chemin}", self.base), auth, corps).await?;
        if (200..300).contains(&statut) {
            let texte = if texte.trim().is_empty() {
                "null".into()
            } else {
                texte
            };
            serde_json::from_str(&texte).map_err(|e| ApiError::Decodage(e.to_string()))
        } else {
            Err(ApiError::depuis_statut(statut, texte))
        }
    }

    /// Étape 1 (publique) : réponse identique que l'adresse soit connue ou non.
    /// `etablissement_id` : ignoré quand l'adresse du site désigne l'établissement (D-012).
    pub async fn demarrer(
        &self,
        email: &str,
        etablissement_id: Option<Uuid>,
    ) -> Result<DemarrerDto, ApiError> {
        let b = DemarrerBody {
            email: email.into(),
            etablissement_id,
        };
        self.appel(Methode::Post, "/preinscription/demarrer", Some(corps(&b)?))
            .await
    }

    /// Étape 2 : code reçu → client vérifié (jeton en mémoire).
    pub async fn verifier(&self, demande_id: Uuid, code: &str) -> Result<Self, ApiError> {
        let b = VerifierBody {
            demande_id,
            code: code.into(),
        };
        let j: JetonPreinscriptionDto = self
            .appel(Methode::Post, "/preinscription/verifier", Some(corps(&b)?))
            .await?;
        Ok(self.avec_jeton(j.jeton))
    }

    pub async fn espace(&self) -> Result<EspacePreinscriptionDto, ApiError> {
        self.appel(Methode::Get, "/preinscription/moi", None).await
    }

    pub async fn deposer(&self, b: &PreinscriptionBody) -> Result<DossierDto, ApiError> {
        self.appel(Methode::Post, "/preinscription/dossiers", Some(corps(b)?))
            .await
    }

    pub async fn dossier(&self, id: Uuid) -> Result<DossierDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/preinscription/dossiers/{id}"),
            None,
        )
        .await
    }

    pub async fn deposer_piece(
        &self,
        id: Uuid,
        code: &str,
        nom_fichier: &str,
    ) -> Result<DossierDto, ApiError> {
        let b = PieceDeposeeBody {
            nom_fichier: nom_fichier.into(),
        };
        self.appel(
            Methode::Post,
            &format!("/preinscription/dossiers/{id}/pieces/{code}"),
            Some(corps(&b)?),
        )
        .await
    }

    pub async fn coordonnees_bancaires(
        &self,
        id: Uuid,
    ) -> Result<CoordonneesBancairesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/preinscription/dossiers/{id}/banque"),
            None,
        )
        .await
    }

    pub async fn demander_mandat(
        &self,
        id: Uuid,
        b: &MandatBody,
    ) -> Result<MandatDemandeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/preinscription/dossiers/{id}/mandat"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn signer_mandat(&self, id: Uuid) -> Result<MandatDemandeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/preinscription/dossiers/{id}/mandat/signer"),
            None,
        )
        .await
    }

    /// Le contrat de scolarisation proposé, s'il y en a un.
    pub async fn contrat_famille(&self, id: Uuid) -> Result<Option<ContratDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/preinscription/dossiers/{id}/contrat"),
            None,
        )
        .await
    }

    pub async fn signer_contrat(
        &self,
        id: Uuid,
        b: &SignatureContratBody,
    ) -> Result<ContratDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/preinscription/dossiers/{id}/contrat/signer"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /preinscription/dossiers/{id}/decision` : ce que la famille a le droit de voir de la décision
    /// (jamais le motif interne, ni un autre candidat).
    pub async fn decision_famille(
        &self,
        id: Uuid,
    ) -> Result<ent_types::inscriptions_decisions::DecisionFamilleDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/preinscription/dossiers/{id}/decision"),
            None,
        )
        .await
    }

    /// La famille répond à la place qui lui est proposée (`acceptee` ou `declinee`). Tant qu'elle n'a pas accepté,
    /// le serveur refuse la validation de l'inscription (D-069 règle 3) ; la décision reste celle du serveur.
    pub async fn repondre_proposition(
        &self,
        id: Uuid,
        b: &ent_types::inscriptions_decisions::ReponsePropositionBody,
    ) -> Result<ent_types::inscriptions_decisions::DecisionFamilleDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/preinscription/dossiers/{id}/proposition/repondre"),
            Some(corps(b)?),
        )
        .await
    }

    /// Accord du second responsable, sans compte : ce que dit le lien reçu par e-mail.
    pub async fn accord_consulter(
        &self,
        demande: Uuid,
        jeton: &str,
    ) -> Result<AccordPublicDto, ApiError> {
        let b = JetonAccordBody {
            jeton: jeton.into(),
        };
        self.appel(
            Methode::Post,
            &format!("/accords/{demande}/consulter"),
            Some(corps(&b)?),
        )
        .await
    }

    /// Fait envoyer un code à l'adresse connue du dossier (réponse toujours identique).
    pub async fn accord_code(&self, demande: Uuid, jeton: &str) -> Result<CodeEnvoyeDto, ApiError> {
        let b = JetonAccordBody {
            jeton: jeton.into(),
        };
        self.appel(
            Methode::Post,
            &format!("/accords/{demande}/code"),
            Some(corps(&b)?),
        )
        .await
    }

    /// Enregistre l'accord ou le désaccord, code à l'appui.
    pub async fn accord_repondre(
        &self,
        demande: Uuid,
        b: &ReponseAccordBody,
    ) -> Result<ReponseEnregistreeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/accords/{demande}/repondre"),
            Some(corps(b)?),
        )
        .await
    }

    /// Invitation reçue par e-mail (publique).
    pub async fn accepter_invitation(
        &self,
        jeton: &str,
    ) -> Result<InvitationAccepteeDto, ApiError> {
        let b = InvitationBody {
            jeton: jeton.into(),
        };
        self.appel(
            Methode::Post,
            "/inscriptions/invitations/accepter",
            Some(corps(&b)?),
        )
        .await
    }

    /// « Ce n'est pas moi » : refuser l'invitation reçue (publique, réponse vide).
    pub async fn refuser_invitation(&self, jeton: &str) -> Result<(), ApiError> {
        let b = InvitationBody {
            jeton: jeton.into(),
        };
        self.appel(
            Methode::Post,
            "/inscriptions/invitations/refuser",
            Some(corps(&b)?),
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_jeton_de_preinscription_n_apparait_pas_dans_debug() {
        let c = ClientPreinscription::new("http://x").avec_jeton("SECRET-PREINS".into());
        assert!(c.est_verifie());
        assert!(!format!("{c:?}").contains("SECRET-PREINS"));
        assert!(!ClientPreinscription::new("").est_verifie());
    }
}
