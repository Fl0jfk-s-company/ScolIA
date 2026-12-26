//! Gestes du secrétariat sur un élève (correction d'identité, régime daté, grille de repas, sortie,
//! coordonnées d'un responsable, composition d'un groupe) et de l'internat (séjours, chambre).
//! Le serveur décide de tout : droits, périmètre, règles de date ; ce client ne fait que transporter.

use chrono::NaiveDate;
use ent_types::dossier::{
    CoordonneeBody, CoordonneeDto, CoordonneeRemplacementBody, CoordonneeRetraitBody,
    CoordonneesDto,
};
use ent_types::dossier_foyers::{AdresseFoyerBody, EffetAdresseDto, FoyerDto};
use ent_types::eleve_protection::CoordonneeEleveDto;
use ent_types::identifiants::AjouterIdentifiantBody;
use ent_types::identite::{CorrigerIdentiteBody, ResultatIdentiteDto};
use ent_types::internat::{
    AffectationHebergementDto, AffectationSaisieDto, ChangementChambreDto, SejourDto,
};
use ent_types::scolarite::ChangerRegimeSiteBody;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Jours de la grille de repas (midi) : la semaine de l'élève.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoursGrille {
    pub lun: bool,
    pub mar: bool,
    pub mer: bool,
    pub jeu: bool,
    pub ven: bool,
    pub sam: bool,
    pub dim: bool,
}

/// Une grille de repas datée.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct GrilleRepasEleve {
    pub id: Uuid,
    pub activite_id: Uuid,
    #[serde(default)]
    pub activite_label: Option<String>,
    pub jours: JoursGrille,
    pub date_debut: NaiveDate,
    #[serde(default)]
    pub date_fin: Option<NaiveDate>,
}

/// Période datée d'un attribut de l'élève (classe, régime, MEF, site).
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct PeriodeEleve {
    pub kind: String,
    pub valeur: String,
    pub date_debut: NaiveDate,
}

/// Affectation à une chambre, telle que la liste d'un jour la rend.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct AffectationDuJour {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub chambre_id: Uuid,
    #[serde(default)]
    pub chambre_label: Option<String>,
    #[serde(default)]
    pub lit: Option<String>,
    pub debut: NaiveDate,
    #[serde(default)]
    pub fin: Option<NaiveDate>,
}

impl ApiClient {
    /// `POST /eleves/{id}/identite/corrections`.
    pub async fn corriger_identite(
        &self,
        eleve: Uuid,
        body: &CorrigerIdentiteBody,
    ) -> Result<ResultatIdentiteDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eleves/{eleve}/identite/corrections"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /eleves/{id}/scolarite/regime` (204).
    pub async fn changer_regime_date(
        &self,
        eleve: Uuid,
        body: &ChangerRegimeSiteBody,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/eleves/{eleve}/scolarite/regime"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /eleves/{id}/sortie` : sortie de l'établissement, avec ses répercussions.
    pub async fn sortir_eleve(
        &self,
        eleve: Uuid,
        date_sortie: NaiveDate,
        motif: &str,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/eleves/{eleve}/sortie"),
                Some(serde_json::json!({ "date_sortie": date_sortie, "motif_sortie": motif })),
            )
            .await?;
        Ok(())
    }

    /// `GET /eleves/{id}/periodes` : l'historique daté, changements prévus compris.
    pub async fn periodes_eleve(&self, eleve: Uuid) -> Result<Vec<PeriodeEleve>, ApiError> {
        self.appel(Methode::Get, &format!("/eleves/{eleve}/periodes"), None)
            .await
    }

    /// `GET /eleves/{id}/repas/grilles`.
    pub async fn grilles_repas_eleve(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<GrilleRepasEleve>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/eleves/{eleve}/repas/grilles"),
            None,
        )
        .await
    }

    /// `POST /eleves/{id}/repas/grilles` : nouvelle grille à partir de `date_debut`.
    pub async fn poser_grille_repas(
        &self,
        eleve: Uuid,
        activite_id: Uuid,
        jours: JoursGrille,
        date_debut: NaiveDate,
    ) -> Result<GrilleRepasEleve, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eleves/{eleve}/repas/grilles"),
            Some(serde_json::json!({
                "activite_id": activite_id, "jours": jours, "date_debut": date_debut,
            })),
        )
        .await
    }

    /// `GET /eleves/{id}/coordonnees` : coordonnées **propres** de l'élève (son e-mail, son mobile).
    pub async fn coordonnees_eleve(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<CoordonneeEleveDto>, ApiError> {
        self.appel(Methode::Get, &format!("/eleves/{eleve}/coordonnees"), None)
            .await
    }

    /// `POST /eleves/{id}/coordonnees` : ajoute une adresse e-mail à l'élève.
    pub async fn ajouter_email_eleve(
        &self,
        eleve: Uuid,
        valeur: &str,
        usages: &[String],
    ) -> Result<CoordonneeEleveDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eleves/{eleve}/coordonnees"),
            Some(serde_json::json!({ "type": "email", "valeur": valeur, "usages": usages })),
        )
        .await
    }

    /// `POST /eleves/coordonnees/{coord}/retirer` : la valeur reste à l'historique.
    pub async fn retirer_coordonnee_eleve(
        &self,
        coordonnee: Uuid,
        motif_code: &str,
    ) -> Result<CoordonneeEleveDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/eleves/coordonnees/{coordonnee}/retirer"),
            Some(serde_json::json!({ "motif_code": motif_code })),
        )
        .await
    }

    /// `GET /dossier/personnes/{id}/coordonnees` : coordonnées en vigueur d'un responsable.
    pub async fn coordonnees_personne(&self, personne: Uuid) -> Result<CoordonneesDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/dossier/personnes/{personne}/coordonnees"),
            None,
        )
        .await
    }

    /// `POST /dossier/personnes/{id}/coordonnees`.
    pub async fn ajouter_coordonnee_personne(
        &self,
        personne: Uuid,
        body: &CoordonneeBody,
    ) -> Result<CoordonneeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/dossier/personnes/{personne}/coordonnees"),
            Some(corps(body)?),
        )
        .await
    }

    /// `PUT /dossier/personnes/{id}/coordonnees/{cid}` : l'ancienne valeur reste à l'historique.
    pub async fn remplacer_coordonnee_personne(
        &self,
        personne: Uuid,
        coordonnee: Uuid,
        body: &CoordonneeRemplacementBody,
    ) -> Result<CoordonneeDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/dossier/personnes/{personne}/coordonnees/{coordonnee}"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /dossier/personnes/{id}/coordonnees/{cid}/retirer` (204).
    pub async fn retirer_coordonnee_personne(
        &self,
        personne: Uuid,
        coordonnee: Uuid,
        body: &CoordonneeRetraitBody,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/dossier/personnes/{personne}/coordonnees/{coordonnee}/retirer"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /eleves/{id}/identifiants` : saisir l'INE ou un autre identifiant.
    pub async fn ajouter_identifiant_eleve(
        &self,
        eleve: Uuid,
        body: &AjouterIdentifiantBody,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/eleves/{eleve}/identifiants"),
                Some(corps(body)?),
            )
            .await?;
        Ok(())
    }

    /// `GET /dossier/foyers/{id}` : le foyer et ses adresses ouvertes.
    pub async fn foyer(&self, foyer: Uuid) -> Result<FoyerDto, ApiError> {
        self.appel(Methode::Get, &format!("/dossier/foyers/{foyer}"), None)
            .await
    }

    /// `POST /dossier/foyers/{id}/adresse-corrigee` (faute de saisie) ou `/demenager` (nouvelle
    /// adresse à la date d'effet).
    pub async fn changer_adresse_foyer(
        &self,
        foyer: Uuid,
        body: &AdresseFoyerBody,
        demenagement: bool,
    ) -> Result<EffetAdresseDto, ApiError> {
        let geste = if demenagement {
            "demenager"
        } else {
            "adresse-corrigee"
        };
        self.appel(
            Methode::Post,
            &format!("/dossier/foyers/{foyer}/{geste}"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /structure/groupes/{id}/composition` : fait entrer et sortir des élèves à une date.
    /// Rend la réponse telle quelle (refusés, déjà membres, avertissements).
    pub async fn composer_groupe(
        &self,
        groupe: Uuid,
        entrants: &[Uuid],
        sortants: &[Uuid],
        date_effet: Option<NaiveDate>,
    ) -> Result<CompositionRecue, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/structure/groupes/{groupe}/composition"),
            Some(serde_json::json!({
                "entrants": entrants, "sortants": sortants, "date_effet": date_effet,
            })),
        )
        .await
    }

    /// `GET /internat/eleves/{id}/sejours`.
    pub async fn sejours_internat(&self, eleve: Uuid) -> Result<Vec<SejourDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/internat/eleves/{eleve}/sejours"),
            None,
        )
        .await
    }

    /// `GET /vs/internat/affectations?jour=`.
    pub async fn affectations_internat_du(
        &self,
        jour: NaiveDate,
    ) -> Result<Vec<AffectationDuJour>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/vs/internat/affectations?jour={jour}"),
            None,
        )
        .await
    }

    /// `POST /internat/affectations` : première chambre d'un interne.
    pub async fn affecter_chambre_internat(
        &self,
        body: &AffectationSaisieDto,
    ) -> Result<AffectationHebergementDto, ApiError> {
        self.appel(Methode::Post, "/internat/affectations", Some(corps(body)?))
            .await
    }

    /// `POST /internat/eleves/{id}/changement-chambre` : l'ancienne affectation finit la veille.
    pub async fn changer_chambre_internat(
        &self,
        eleve: Uuid,
        body: &ChangementChambreDto,
    ) -> Result<AffectationHebergementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/internat/eleves/{eleve}/changement-chambre"),
            Some(corps(body)?),
        )
        .await
    }

    /// `POST /vs/internat/affectations/{id}/clore`.
    pub async fn clore_affectation_internat(
        &self,
        affectation: Uuid,
        fin: NaiveDate,
    ) -> Result<(), ApiError> {
        let _: serde_json::Value = self
            .appel(
                Methode::Post,
                &format!("/vs/internat/affectations/{affectation}/clore"),
                Some(serde_json::json!({ "fin": fin })),
            )
            .await?;
        Ok(())
    }
}

/// Réponse d'une composition de groupe (champs utiles à l'écran).
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct CompositionRecue {
    #[serde(default)]
    pub entrants: Vec<Uuid>,
    #[serde(default)]
    pub sortants: Vec<Uuid>,
    #[serde(default)]
    pub deja_membres: Vec<Uuid>,
    #[serde(default)]
    pub refuses: Vec<serde_json::Value>,
    #[serde(default)]
    pub capacite_depassee: bool,
}
