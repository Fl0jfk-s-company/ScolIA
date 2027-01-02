//! Service du premier degré (socle 50) : routes `/ecoles/*` d'`ent-api`.

use chrono::NaiveDate;
use uuid::Uuid;

use crate::{
    ApiClient, ApiError, AppelEcoleApi, AppelFamilleApi, ClasseNiveauApi, ConventionCommuneApi,
    EcoleProfilApi, EcoleProfilSaisiApi, EntreeCahierJournalSaisieApi, ExportOndeApi,
    JoursEcoleApi, LigneAppelEcoleSaisieApi, ListeCommuneApi, LivretFamilleApi, LivretPeriodeApi,
    MembreEquipeClasseApi, MembreEquipeSaisiApi, Methode, NiveauEleveApi, PageCahierJournalApi,
    PositionLivretApi, TableauEcolesApi, PREFIXE_RELAIS,
};

impl ApiClient {
    /// `GET /ecoles` : profils des écoles de l'établissement.
    pub async fn ecoles(&self) -> Result<Vec<EcoleProfilApi>, ApiError> {
        self.appel(Methode::Get, "/ecoles", None).await
    }

    /// `GET /ecoles/famille/appels/{eleve}` : appels clôturés vus par la famille.
    pub async fn appels_famille_ecole(
        &self,
        eleve: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<AppelFamilleApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/ecoles/famille/appels/{eleve}?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `POST /ecoles/{site}/rythmes` : jours de classe à partir d'une date.
    pub async fn poser_rythme_ecole(
        &self,
        site: Uuid,
        a_partir_du: NaiveDate,
        jours: JoursEcoleApi,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "a_partir_du": a_partir_du, "jours": jours });
        self.appel::<()>(
            Methode::Post,
            &format!("/ecoles/{site}/rythmes"),
            Some(corps),
        )
        .await
    }

    /// `GET /ecoles/classes/{classe}/niveaux-eleves`.
    pub async fn niveaux_eleves_ecole(
        &self,
        classe: Uuid,
    ) -> Result<Vec<NiveauEleveApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/ecoles/classes/{classe}/niveaux-eleves"),
            None,
        )
        .await
    }

    /// `PUT …/niveaux-eleves` : paires (élève, niveau).
    pub async fn poser_niveaux_eleves_ecole(
        &self,
        classe: Uuid,
        niveaux: &[(Uuid, Uuid)],
    ) -> Result<(), ApiError> {
        let corps: Vec<_> = niveaux
            .iter()
            .map(|(e, n)| serde_json::json!({ "eleve_id": e, "niveau_id": n }))
            .collect();
        self.appel::<()>(
            Methode::Put,
            &format!("/ecoles/classes/{classe}/niveaux-eleves"),
            Some(serde_json::json!({ "niveaux": corps })),
        )
        .await
    }

    /// `GET /ecoles/tableau` : appels du jour et élèves au seuil.
    pub async fn tableau_ecoles(&self, jour: NaiveDate) -> Result<TableauEcolesApi, ApiError> {
        self.appel(Methode::Get, &format!("/ecoles/tableau?jour={jour}"), None)
            .await
    }

    /// `GET /ecoles/commune/{site}/convention` : `None` tant qu'aucune n'est posée.
    pub async fn convention_commune_ecole(
        &self,
        site: Uuid,
    ) -> Result<Option<ConventionCommuneApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/ecoles/commune/{site}/convention"),
            None,
        )
        .await
    }

    /// `PUT /ecoles/commune/{site}/convention`.
    pub async fn poser_convention_commune_ecole(
        &self,
        convention: &ConventionCommuneApi,
    ) -> Result<ConventionCommuneApi, ApiError> {
        let corps = serde_json::to_value(convention)
            .map_err(|_| ApiError::Invalide("convention".into()))?;
        self.appel(
            Methode::Put,
            &format!("/ecoles/commune/{}/convention", convention.site_id),
            Some(corps),
        )
        .await
    }

    /// `POST /ecoles/appels` : ouvre (ou retrouve) l'appel d'une classe pour une demi-journée.
    pub async fn ouvrir_appel_ecole(
        &self,
        classe_id: Uuid,
        jour: NaiveDate,
        demi_journee: &str,
    ) -> Result<AppelEcoleApi, ApiError> {
        let corps = serde_json::json!({ "classe_id": classe_id, "jour": jour, "demi_journee": demi_journee });
        self.appel(Methode::Post, "/ecoles/appels", Some(corps))
            .await
    }

    /// `POST /ecoles/appels/{id}/lignes` : saisit les statuts des élèves.
    pub async fn saisir_appel_ecole(
        &self,
        appel: Uuid,
        lignes: &[LigneAppelEcoleSaisieApi],
    ) -> Result<AppelEcoleApi, ApiError> {
        let corps = serde_json::json!({ "lignes": lignes });
        self.appel(
            Methode::Post,
            &format!("/ecoles/appels/{appel}/lignes"),
            Some(corps),
        )
        .await
    }

    /// `POST /ecoles/appels/{id}/cloturer`.
    pub async fn cloturer_appel_ecole(&self, appel: Uuid) -> Result<AppelEcoleApi, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/ecoles/appels/{appel}/cloturer"),
            None,
        )
        .await
    }

    /// `POST /ecoles/appels/{id}/rouvrir` : correction motivée d'un appel clôturé.
    pub async fn rouvrir_appel_ecole(
        &self,
        appel: Uuid,
        motif: &str,
    ) -> Result<AppelEcoleApi, ApiError> {
        let corps = serde_json::json!({ "motif": motif });
        self.appel(
            Methode::Post,
            &format!("/ecoles/appels/{appel}/rouvrir"),
            Some(corps),
        )
        .await
    }

    /// `GET /ecoles/classes/{classe}/cahier-journal/{jour}` : `None` si la page n'existe pas encore.
    pub async fn cahier_journal_ecole(
        &self,
        classe: Uuid,
        jour: NaiveDate,
    ) -> Result<Option<PageCahierJournalApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/ecoles/classes/{classe}/cahier-journal/{jour}"),
            None,
        )
        .await
    }

    /// `PUT /ecoles/classes/{classe}/cahier-journal/{jour}` : remplace les entrées de la page.
    pub async fn ecrire_cahier_journal_ecole(
        &self,
        classe: Uuid,
        jour: NaiveDate,
        entrees: &[EntreeCahierJournalSaisieApi],
    ) -> Result<PageCahierJournalApi, ApiError> {
        let corps = serde_json::json!({ "entrees": entrees });
        self.appel(
            Methode::Put,
            &format!("/ecoles/classes/{classe}/cahier-journal/{jour}"),
            Some(corps),
        )
        .await
    }

    /// `POST /ecoles/cahier-journal/{id}/viser`.
    pub async fn viser_cahier_journal_ecole(
        &self,
        id: Uuid,
    ) -> Result<PageCahierJournalApi, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/ecoles/cahier-journal/{id}/viser"),
            None,
        )
        .await
    }

    /// `POST /ecoles/cahier-journal/{id}/rouvrir`.
    pub async fn rouvrir_cahier_journal_ecole(
        &self,
        id: Uuid,
    ) -> Result<PageCahierJournalApi, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/ecoles/cahier-journal/{id}/rouvrir"),
            None,
        )
        .await
    }

    /// `GET /ecoles/famille/livret/{eleve}` : périodes visées du livret (responsable ou élève).
    pub async fn livret_famille(&self, eleve: Uuid) -> Result<Vec<LivretFamilleApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/ecoles/famille/livret/{eleve}"),
            None,
        )
        .await
    }

    /// `GET /ecoles/livret/{annee}/{eleve}/{periode}`.
    pub async fn livret_ecole(
        &self,
        annee: Uuid,
        eleve: Uuid,
        periode: &str,
    ) -> Result<LivretPeriodeApi, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/ecoles/livret/{annee}/{eleve}/{periode}"),
            None,
        )
        .await
    }

    /// `PUT …/positions`.
    pub async fn positionner_livret_ecole(
        &self,
        annee: Uuid,
        eleve: Uuid,
        periode: &str,
        positions: &[PositionLivretApi],
    ) -> Result<LivretPeriodeApi, ApiError> {
        let corps = serde_json::json!({ "positions": positions });
        self.appel(
            Methode::Put,
            &format!("/ecoles/livret/{annee}/{eleve}/{periode}/positions"),
            Some(corps),
        )
        .await
    }

    /// `PUT …/appreciation`.
    pub async fn apprecier_livret_ecole(
        &self,
        annee: Uuid,
        eleve: Uuid,
        periode: &str,
        appreciation: &str,
    ) -> Result<LivretPeriodeApi, ApiError> {
        let corps = serde_json::json!({ "appreciation": appreciation });
        self.appel(
            Methode::Put,
            &format!("/ecoles/livret/{annee}/{eleve}/{periode}/appreciation"),
            Some(corps),
        )
        .await
    }

    /// `POST …/viser` ou `…/rouvrir` du livret.
    pub async fn viser_livret_ecole(
        &self,
        annee: Uuid,
        eleve: Uuid,
        periode: &str,
        viser: bool,
    ) -> Result<LivretPeriodeApi, ApiError> {
        let geste = if viser { "viser" } else { "rouvrir" };
        self.appel(
            Methode::Post,
            &format!("/ecoles/livret/{annee}/{eleve}/{periode}/{geste}"),
            None,
        )
        .await
    }

    /// `GET /ecoles/onde/{site}/{nature}?du=…&au=…` (`du` obligatoire hors effectifs).
    pub async fn export_onde_ecole(
        &self,
        site: Uuid,
        nature: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<ExportOndeApi, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/ecoles/onde/{site}/{nature}?du={du}&au={au}"),
            None,
        )
        .await
    }

    /// `GET /ecoles/onde/{site}/journal` : qui a exporté quoi.
    pub async fn journal_onde_ecole(&self, site: Uuid) -> Result<Vec<serde_json::Value>, ApiError> {
        self.appel(Methode::Get, &format!("/ecoles/onde/{site}/journal"), None)
            .await
    }

    /// `GET /ecoles/commune/{site}/liste?jour=…`.
    pub async fn liste_commune_ecole(
        &self,
        site: Uuid,
        jour: NaiveDate,
    ) -> Result<ListeCommuneApi, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/ecoles/commune/{site}/liste?jour={jour}"),
            None,
        )
        .await
    }

    /// `GET /ecoles/classes/{classe}/equipe` : équipe de la classe (portée jugée par le serveur).
    pub async fn equipe_classe_ecole(
        &self,
        classe: Uuid,
    ) -> Result<Vec<MembreEquipeClasseApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/ecoles/classes/{classe}/equipe"),
            None,
        )
        .await
    }

    /// `POST /ecoles/classes/{classe}/equipe` : affecte une personne (gestion du référentiel).
    pub async fn affecter_equipe_ecole(
        &self,
        classe: Uuid,
        membre: &MembreEquipeSaisiApi,
    ) -> Result<MembreEquipeClasseApi, ApiError> {
        let corps = serde_json::to_value(membre).map_err(|e| ApiError::Decodage(e.to_string()))?;
        self.appel(
            Methode::Post,
            &format!("/ecoles/classes/{classe}/equipe"),
            Some(corps),
        )
        .await
    }

    /// `POST /ecoles/equipe/{id}/annuler` (204) : annule une affectation, avec trace.
    pub async fn annuler_equipe_ecole(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(Methode::Post, &format!("/ecoles/equipe/{id}/annuler"), None)
            .await
    }
}

impl ApiClient {
    /// `POST /ecoles` : crée ou remplace le profil d'école d'un site.
    pub async fn poser_ecole(
        &self,
        saisie: &EcoleProfilSaisiApi,
    ) -> Result<EcoleProfilApi, ApiError> {
        let corps = serde_json::json!(saisie);
        self.appel(Methode::Post, "/ecoles", Some(corps)).await
    }

    /// `GET /classes/{classe}/niveaux-ecole`.
    pub async fn niveaux_classe_ecole(
        &self,
        classe: Uuid,
    ) -> Result<Vec<ClasseNiveauApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/classes/{classe}/niveaux-ecole"),
            None,
        )
        .await
    }

    /// `PUT /classes/{classe}/niveaux-ecole` : remplace les niveaux de la classe.
    pub async fn poser_niveaux_classe_ecole(
        &self,
        classe: Uuid,
        niveaux: &[Uuid],
    ) -> Result<Vec<ClasseNiveauApi>, ApiError> {
        let corps = serde_json::json!({ "niveau_ids": niveaux });
        self.appel(
            Methode::Put,
            &format!("/classes/{classe}/niveaux-ecole"),
            Some(corps),
        )
        .await
    }
}

/// Lien du livret (périodes visées) d'un enfant, servi en PDF à sa famille.
pub fn lien_livret_famille_pdf(eleve: Uuid) -> String {
    format!("{PREFIXE_RELAIS}/ecoles/famille/livret/{eleve}/pdf")
}

/// Lien d'une période visée en PDF, pour l'équipe de l'école.
pub fn lien_livret_ecole_pdf(annee: Uuid, eleve: Uuid, periode: &str) -> String {
    format!("{PREFIXE_RELAIS}/ecoles/livret/{annee}/{eleve}/{periode}/pdf")
}

/// Cahier journal d'une classe sur une période, en PDF (inspection).
pub fn lien_cahier_journal_pdf(classe: Uuid, du: &str, au: &str) -> String {
    format!("{PREFIXE_RELAIS}/ecoles/classes/{classe}/cahier-journal-pdf?du={du}&au={au}")
}
