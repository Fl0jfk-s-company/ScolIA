//! « Mon espace » du personnel (socle 6, lot P1) : choix de l'agent sur sa propre fiche (`/personnels/moi/…`) :
//! contacts d'urgence (PRS-08), visibilité de la photo (PRS-09), pause des notifications (PRS-10). Routes
//! d'`ent-api`, inchangées ; chaque agent n'écrit que sur sa propre fiche (décidé par le serveur).

use chrono::NaiveDate;
use serde_json::json;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// `PUT /personnels/moi/contact-urgence` : crée ou remplace le contact d'urgence de rang `ordre` (1 à 3).
    pub async fn definir_contact_urgence(
        &self,
        ordre: i16,
        nom: &str,
        prenom: Option<&str>,
        lien: Option<&str>,
        telephone: &str,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Put,
                "/personnels/moi/contact-urgence",
                Some(json!({
                    "ordre": ordre,
                    "nom": nom,
                    "prenom": prenom,
                    "lien": lien,
                    "telephone": telephone,
                })),
            )
            .await?;
        Ok(())
    }

    /// `DELETE /personnels/moi/contact-urgence/{ordre}`.
    pub async fn retirer_contact_urgence(&self, ordre: i16) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/personnels/moi/contact-urgence/{ordre}"),
            None,
        )
        .await
    }

    /// `PUT /personnels/moi/photo` : qui peut voir la photo (collègues, élèves, familles).
    pub async fn definir_visibilite_photo(
        &self,
        collegues: bool,
        eleves: bool,
        familles: bool,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            "/personnels/moi/photo",
            Some(json!({
                "visible_collegues": collegues,
                "visible_eleves": eleves,
                "visible_familles": familles,
            })),
        )
        .await
    }

    /// `PUT /personnels/moi/pause-notifications` : pause jusqu'à une date (au plus un an) ; `None` reprend.
    pub async fn definir_pause_notifications(
        &self,
        jusqu_au: Option<NaiveDate>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            "/personnels/moi/pause-notifications",
            Some(json!({ "jusqu_au": jusqu_au })),
        )
        .await
    }
}
