use ent_types::edt_heures::HeuresAnnuellesDto;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    /// Heures de l'année (EDT-232) ; `semaines` absent : le réglage par défaut du serveur.
    pub async fn edt_heures_annuelles(
        &self,
        annee: Uuid,
        semaines: Option<u32>,
    ) -> Result<HeuresAnnuellesDto, ApiError> {
        let q = semaines
            .map(|n| format!("?semaines={n}"))
            .unwrap_or_default();
        self.appel(
            Methode::Get,
            &format!("/edt/annees/{annee}/heures{q}"),
            None,
        )
        .await
    }
}
