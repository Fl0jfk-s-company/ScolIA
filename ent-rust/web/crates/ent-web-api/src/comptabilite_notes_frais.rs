//! Comptabilité, notes de frais (socle 48, lot CG6b) : routes `/comptabilite/notes-frais/*` d'`ent-api`. Droits, séparation des
//! tâches, plafonds, barème kilométrique et visibilité (R-CG54) sont décidés par le serveur ; ce client transporte.

use ent_types::comptabilite_notes_frais::*;
use uuid::Uuid;

use crate::comptabilite_achats::{avec_requete, corps};
use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `GET /comptabilite/notes-frais/{id}/lignes/{ligne}/justificatif/lien` : lien court vers le justificatif d'une ligne.
    pub async fn cg_lien_justificatif(
        &self,
        note: Uuid,
        ligne: Uuid,
    ) -> Result<ent_types::comptabilite_notes_frais::LienJustificatifDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/notes-frais/{note}/lignes/{ligne}/justificatif/lien"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/notes-frais/justificatifs` : dépose la photo ou le PDF du ticket (base64) ; rend l'identifiant de l'objet.
    pub async fn cg_deposer_justificatif(
        &self,
        nom: &str,
        octets: &[u8],
    ) -> Result<JustificatifDeposeDto, ApiError> {
        let b = DeposerJustificatifBody {
            nom: nom.to_string(),
            contenu_base64: crate::communication::base64_encoder(octets),
        };
        self.appel(
            Methode::Post,
            "/comptabilite/notes-frais/justificatifs",
            Some(corps(&b)?),
        )
        .await
    }

    /// `GET /comptabilite/notes-frais?portee=mes|a_valider|a_comptabiliser|a_regler|toutes&etat=…`.
    pub async fn cg_notes_frais(
        &self,
        portee: Option<&str>,
        etat: Option<&str>,
    ) -> Result<Vec<NoteFraisDto>, ApiError> {
        let chemin = avec_requete(
            "/comptabilite/notes-frais",
            &[("portee", portee), ("etat", etat)],
        );
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /comptabilite/notes-frais/{id}`.
    pub async fn cg_note_frais(&self, id: Uuid) -> Result<NoteFraisDetailDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/notes-frais/{id}"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/notes-frais` : brouillon.
    pub async fn cg_creer_note_frais(
        &self,
        b: &CreerNoteFraisBody,
    ) -> Result<NoteFraisDetailDto, ApiError> {
        self.appel(Methode::Post, "/comptabilite/notes-frais", Some(corps(b)?))
            .await
    }

    /// `PUT /comptabilite/notes-frais/{id}` : brouillon ou « à compléter ».
    pub async fn cg_modifier_note_frais(
        &self,
        id: Uuid,
        b: &ModifierNoteFraisBody,
    ) -> Result<NoteFraisDetailDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/comptabilite/notes-frais/{id}"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/notes-frais/{id}/soumettre`.
    pub async fn cg_soumettre_note_frais(
        &self,
        id: Uuid,
        derogation_plafond_motif: Option<String>,
    ) -> Result<NoteFraisDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/notes-frais/{id}/soumettre"),
            Some(corps(&SoumettreNoteFraisBody {
                derogation_plafond_motif,
            })?),
        )
        .await
    }

    /// `POST /comptabilite/notes-frais/{id}/{refuser|renvoyer|annuler}` : le motif est obligatoire.
    pub async fn cg_decider_note_frais(
        &self,
        id: Uuid,
        decision: &str,
        motif: Option<String>,
    ) -> Result<NoteFraisDetailDto, ApiError> {
        if !["refuser", "renvoyer", "annuler"].contains(&decision) {
            return Err(ApiError::Decodage(format!(
                "décision inconnue : {decision}"
            )));
        }
        self.appel(
            Methode::Post,
            &format!("/comptabilite/notes-frais/{id}/{decision}"),
            Some(corps(&DecisionNoteFraisBody { motif })?),
        )
        .await
    }

    /// `POST /comptabilite/notes-frais/{id}/{valider|comptabiliser}` : sans corps.
    pub async fn cg_avancer_note_frais(
        &self,
        id: Uuid,
        geste: &str,
    ) -> Result<NoteFraisDetailDto, ApiError> {
        if !["valider", "comptabiliser"].contains(&geste) {
            return Err(ApiError::Decodage(format!("geste inconnu : {geste}")));
        }
        self.appel(
            Methode::Post,
            &format!("/comptabilite/notes-frais/{id}/{geste}"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/notes-frais/{id}/regler`.
    pub async fn cg_regler_note_frais(
        &self,
        id: Uuid,
        b: &ReglerNoteFraisBody,
    ) -> Result<NoteFraisDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/notes-frais/{id}/regler"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/notes-frais/totaux` : totaux par personne (R-CG54).
    pub async fn cg_notes_frais_totaux(&self) -> Result<Vec<TotalNotesFraisAgentDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/notes-frais/totaux", None)
            .await
    }

    /// `GET /comptabilite/notes-frais/parametres`.
    pub async fn cg_notes_frais_parametres(&self) -> Result<NoteFraisParametreDto, ApiError> {
        self.appel(Methode::Get, "/comptabilite/notes-frais/parametres", None)
            .await
    }

    /// `GET /comptabilite/notes-frais/bareme?annee=…`.
    pub async fn cg_notes_frais_bareme(
        &self,
        annee: Option<i32>,
    ) -> Result<Vec<BaremeKmDto>, ApiError> {
        let a = annee.map(|a| a.to_string());
        let chemin = avec_requete(
            "/comptabilite/notes-frais/bareme",
            &[("annee", a.as_deref())],
        );
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `PUT /comptabilite/notes-frais/parametres` : seuls les champs présents changent.
    pub async fn cg_modifier_notes_frais_parametres(
        &self,
        b: &ModifierNoteFraisParametreBody,
    ) -> Result<NoteFraisParametreDto, ApiError> {
        self.appel(
            Methode::Put,
            "/comptabilite/notes-frais/parametres",
            Some(corps(b)?),
        )
        .await
    }

    /// `PUT /comptabilite/notes-frais/bareme/{id}` : une tranche du barème, alors marquée confirmée.
    pub async fn cg_modifier_bareme_km(
        &self,
        id: Uuid,
        b: &ModifierBaremeKmBody,
    ) -> Result<BaremeKmDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/comptabilite/notes-frais/bareme/{id}"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/notes-frais/bareme/estimer?distance_km=…&cv_fiscaux=…&date=…`.
    pub async fn cg_notes_frais_estimer(
        &self,
        distance_km: i32,
        cv_fiscaux: i16,
        date: Option<&str>,
    ) -> Result<EstimationKmDto, ApiError> {
        let (d, c) = (distance_km.to_string(), cv_fiscaux.to_string());
        let chemin = avec_requete(
            "/comptabilite/notes-frais/bareme/estimer",
            &[
                ("distance_km", Some(&d)),
                ("cv_fiscaux", Some(&c)),
                ("date", date),
            ],
        );
        self.appel(Methode::Get, &chemin, None).await
    }
}
