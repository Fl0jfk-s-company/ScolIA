//! Client des compléments du socle 48 : demandes partagées et import de devis (CG3a), catégories et contrôles des fournisseurs
//! (CG5), réglages et revue des paiements (CG7a), devises (CG7b), analytique (CG11) et dossier des procédures (CG16b).

use ent_types::comptabilite::SaisirUniteBody;
use ent_types::comptabilite_achats::{CategorieAchatDto, DoublonFournisseurDto};
use ent_types::comptabilite_complements::*;
use uuid::Uuid;

use crate::comptabilite_achats::{avec_requete, corps};
use crate::{ApiClient, ApiError, Methode};

impl ApiClient {
    pub async fn cg_contributeurs_possibles(&self) -> Result<Vec<PersonneDto>, ApiError> {
        self.appel(
            Methode::Get,
            "/comptabilite/achats/demandes/contributeurs-possibles",
            None,
        )
        .await
    }

    pub async fn cg_partage_demande(&self, id: Uuid) -> Result<PartageDemandeDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/achats/demandes/{id}/partage"),
            None,
        )
        .await
    }

    pub async fn cg_ajouter_contributeur(
        &self,
        id: Uuid,
        b: &AjouterContributeurBody,
    ) -> Result<PartageDemandeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/demandes/{id}/contributeurs"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn cg_retirer_contributeur(
        &self,
        id: Uuid,
        user: Uuid,
    ) -> Result<PartageDemandeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/demandes/{id}/contributeurs/{user}/retirer"),
            None,
        )
        .await
    }

    pub async fn cg_ajouter_ligne_partagee(
        &self,
        id: Uuid,
        b: &AjouterLigneDemandeBody,
    ) -> Result<PartageDemandeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/demandes/{id}/lignes"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn cg_retirer_ligne_partagee(
        &self,
        id: Uuid,
        ligne: Uuid,
    ) -> Result<PartageDemandeDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/demandes/{id}/lignes/{ligne}/retirer"),
            None,
        )
        .await
    }

    pub async fn cg_importer_lignes(
        &self,
        id: Uuid,
        b: &ImporterLignesBody,
    ) -> Result<ImportLignesDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/demandes/{id}/importer"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn cg_initialiser_categories_achat(
        &self,
    ) -> Result<Vec<CategorieAchatDto>, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/achats/categories/initialiser",
            None,
        )
        .await
    }

    pub async fn cg_desactiver_categorie_achat(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/categories/{id}/desactiver"),
            None,
        )
        .await
    }

    pub async fn cg_fournisseurs_doublons(
        &self,
    ) -> Result<Vec<(DoublonFournisseurDto, DoublonFournisseurDto)>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/fournisseurs/doublons", None)
            .await
    }

    pub async fn cg_collisions_iban(&self) -> Result<Vec<CollisionIbanDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/controles/collisions", None)
            .await
    }

    pub async fn cg_lever_collision(
        &self,
        fournisseur: Uuid,
        b: &LeverCollisionBody,
    ) -> Result<Vec<CollisionIbanDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/controles/collisions/{fournisseur}/lever"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn cg_interets(&self) -> Result<Vec<InteretDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/controles/interets", None)
            .await
    }

    pub async fn cg_declarer_interet(
        &self,
        b: &DeclarerInteretBody,
    ) -> Result<Vec<InteretDto>, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/controles/interets",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn cg_clore_interet(
        &self,
        id: Uuid,
        b: &ClorerInteretBody,
    ) -> Result<Vec<InteretDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/controles/interets/{id}/clore"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn cg_commandes_signalees(&self) -> Result<Vec<CommandeSignaleeDto>, ApiError> {
        self.appel(
            Methode::Get,
            "/comptabilite/controles/interets/commandes",
            None,
        )
        .await
    }

    pub async fn cg_suppleance(&self) -> Result<SuppleanceDto, ApiError> {
        self.appel(Methode::Get, "/comptabilite/controles/suppleance", None)
            .await
    }

    pub async fn cg_definir_suppleance(
        &self,
        b: &DefinirSuppleanceBody,
    ) -> Result<SuppleanceDto, ApiError> {
        self.appel(
            Methode::Put,
            "/comptabilite/controles/suppleance",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn cg_ibans_a_attester(&self) -> Result<Vec<IbanAAttesterDto>, ApiError> {
        self.appel(
            Methode::Get,
            "/comptabilite/controles/ibans-a-attester",
            None,
        )
        .await
    }

    pub async fn cg_attester_iban(
        &self,
        banque: Uuid,
        b: &AttesterIbanBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/controles/ibans-a-attester/{banque}"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn cg_paiement_reglage(&self) -> Result<PaiementReglageDto, ApiError> {
        self.appel(Methode::Get, "/comptabilite/paiements/reglage", None)
            .await
    }

    pub async fn cg_modifier_paiement_reglage(
        &self,
        b: &ModifierPaiementReglageBody,
    ) -> Result<PaiementReglageDto, ApiError> {
        self.appel(
            Methode::Put,
            "/comptabilite/paiements/reglage",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn cg_revue_mensuelle(&self, mois: &str) -> Result<RevueMensuelleDto, ApiError> {
        let chemin = avec_requete("/comptabilite/paiements/revue", &[("mois", Some(mois))]);
        self.appel(Methode::Get, &chemin, None).await
    }

    pub async fn cg_signer_revue(
        &self,
        b: &SignerRevueBody,
    ) -> Result<RevueMensuelleDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/paiements/revue",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn cg_objets_devise(&self) -> Result<Vec<ObjetDeviseDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/devises", None)
            .await
    }

    pub async fn cg_saisir_devise(&self, b: &SaisirDeviseBody) -> Result<ObjetDeviseDto, ApiError> {
        self.appel(Methode::Post, "/comptabilite/devises", Some(corps(b)?))
            .await
    }

    pub async fn cg_regles_analytiques(&self) -> Result<Vec<RegleAnalytiqueDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/analytique/regles", None)
            .await
    }

    pub async fn cg_creer_regle_analytique(
        &self,
        b: &CreerRegleAnalytiqueBody,
    ) -> Result<Vec<RegleAnalytiqueDto>, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/analytique/regles",
            Some(corps(b)?),
        )
        .await
    }

    pub async fn cg_desactiver_regle_analytique(
        &self,
        id: Uuid,
    ) -> Result<Vec<RegleAnalytiqueDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/analytique/regles/{id}/desactiver"),
            None,
        )
        .await
    }

    pub async fn cg_emploi_contributions(
        &self,
        exercice: Uuid,
    ) -> Result<EmploiContributionsDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/analytique/emploi-contributions/{exercice}"),
            None,
        )
        .await
    }

    pub async fn cg_saisir_unite(
        &self,
        exercice: Uuid,
        b: &SaisirUniteBody,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Put,
            &format!("/comptabilite/exercices/{exercice}/unites"),
            Some(corps(b)?),
        )
        .await
    }

    pub async fn cg_dossiers_procedures(&self) -> Result<Vec<DossierProceduresDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/dossier-procedures", None)
            .await
    }

    pub async fn cg_dossier_procedures(
        &self,
        id: Uuid,
    ) -> Result<DossierProceduresContenuDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/dossier-procedures/{id}"),
            None,
        )
        .await
    }

    pub async fn cg_generer_dossier_procedures(
        &self,
        exercice: Uuid,
    ) -> Result<DossierProceduresDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/exercices/{exercice}/dossier-procedures"),
            None,
        )
        .await
    }
}
