//! Matériel (socle 44, lot M1) : routes `/materiel/*` d'`ent-api`. Droits, états et unicité du prêt ouvert sont vérifiés
//! par le serveur ; ce client n'en suppose aucun.

use ent_types::cdi_campagne::PlancheCdiDto;
use ent_types::materiel::EmprunteurDto;
use ent_types::materiel::{
    BienDto, BienSaisieDto, ClassementDto, ClassementSaisieDto, EtiquetteDto, ImportRapportDto,
    InterventionDto, InterventionSaisieDto, InventaireDto, MonPretDto, PointageDto, PretDto,
    ReservableDto, ReservationDto, ReservationSaisieDto, SortieBienDto, SortieReglagesDto,
    SortieSaisieDto, SortieTraceDto, SousCategorieDto, SousCategorieSaisieDto, TableauDto,
};
use ent_types::materiel_suivi::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

impl ApiClient {
    /// `GET /materiel/biens` : l'inventaire (gestionnaire).
    pub async fn materiel_biens(&self) -> Result<Vec<BienDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/biens", None).await
    }

    /// `POST /materiel/biens` : ajoute un bien.
    pub async fn materiel_bien_creer(&self, s: &BienSaisieDto) -> Result<BienDto, ApiError> {
        self.appel(Methode::Post, "/materiel/biens", Some(corps(s)?))
            .await
    }

    /// `POST /materiel/biens/{id}/etat` : réparation, perte, réforme ou retour en service.
    pub async fn materiel_bien_etat(
        &self,
        id: Uuid,
        etat: &str,
        version: i32,
    ) -> Result<BienDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/biens/{id}/etat"),
            Some(json!({ "etat": etat, "version": version })),
        )
        .await
    }

    /// `GET /materiel/prets?ouverts=true` : prêts en cours, retards en tête (gestionnaire).
    pub async fn materiel_prets_ouverts(&self) -> Result<Vec<PretDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/prets?ouverts=true", None)
            .await
    }

    /// `POST /materiel/prets/{id}/retour`.
    pub async fn materiel_retour(
        &self,
        id: Uuid,
        etat_retour: Option<&str>,
    ) -> Result<PretDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/prets/{id}/retour"),
            Some(json!({ "etat_retour": etat_retour })),
        )
        .await
    }

    /// `GET /materiel/mes-prets` : ce que l'agent a emprunté.
    pub async fn materiel_mes_prets(&self) -> Result<Vec<PretDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/mes-prets", None).await
    }

    /// `GET /materiel/mon-materiel` : mes prêts de matériel, ou ceux de mes enfants.
    pub async fn materiel_mon_materiel(&self) -> Result<Vec<MonPretDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/mon-materiel", None)
            .await
    }

    /// `GET /materiel/interventions?ouvertes=…` : toutes pour un gestionnaire, les siennes sinon.
    pub async fn materiel_interventions(
        &self,
        ouvertes: bool,
    ) -> Result<Vec<InterventionDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/materiel/interventions?ouvertes={ouvertes}"),
            None,
        )
        .await
    }

    /// `POST /materiel/interventions` : signale une panne, un besoin ou un risque.
    pub async fn materiel_intervention_ouvrir(
        &self,
        s: &InterventionSaisieDto,
    ) -> Result<InterventionDto, ApiError> {
        self.appel(Methode::Post, "/materiel/interventions", Some(corps(s)?))
            .await
    }

    /// `POST /materiel/interventions/{id}/suivi`.
    pub async fn materiel_intervention_suivre(
        &self,
        id: Uuid,
        etat: &str,
        version: i32,
        note: Option<&str>,
    ) -> Result<InterventionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/interventions/{id}/suivi"),
            Some(json!({ "etat": etat, "version": version, "note": note })),
        )
        .await
    }

    /// `POST /materiel/interventions/{id}/reouverture` : « toujours en panne ».
    pub async fn materiel_intervention_rouvrir(
        &self,
        id: Uuid,
    ) -> Result<InterventionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/interventions/{id}/reouverture"),
            None,
        )
        .await
    }

    /// `POST /materiel/interventions/{id}/fermeture-salle`.
    pub async fn materiel_salle_fermer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/materiel/interventions/{id}/fermeture-salle"),
            None,
        )
        .await
    }

    /// `POST /materiel/interventions/{id}/reouverture-salle` : après vérification.
    pub async fn materiel_salle_rouvrir(&self, id: Uuid, constat: &str) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/materiel/interventions/{id}/reouverture-salle"),
            Some(json!({ "constat": constat })),
        )
        .await
    }

    /// `GET /materiel/salles/etiquettes` : planche des codes à afficher dans les salles.
    pub async fn materiel_salles_etiquettes(&self) -> Result<PlancheCdiDto, ApiError> {
        self.appel(Methode::Get, "/materiel/salles/etiquettes", None)
            .await
    }

    pub async fn materiel_sous_categories(&self) -> Result<Vec<SousCategorieDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/sous-categories", None)
            .await
    }

    pub async fn materiel_sous_categorie_creer(
        &self,
        s: &SousCategorieSaisieDto,
    ) -> Result<Uuid, ApiError> {
        self.appel(Methode::Post, "/materiel/sous-categories", Some(corps(s)?))
            .await
    }

    pub async fn materiel_sous_categorie_retirer(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/materiel/sous-categories/{id}/retrait"),
            None,
        )
        .await
    }

    pub async fn materiel_classement(&self) -> Result<Vec<ClassementDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/classement", None).await
    }

    pub async fn materiel_classer(&self, s: &ClassementSaisieDto) -> Result<(), ApiError> {
        self.appel::<()>(Methode::Post, "/materiel/classement", Some(corps(s)?))
            .await
    }

    pub async fn materiel_badge_desactivation(
        &self,
        bien: Uuid,
        faite: bool,
    ) -> Result<(), ApiError> {
        self.appel::<()>(
            Methode::Post,
            &format!("/materiel/badges/{bien}/desactivation"),
            Some(json!({ "faite": faite })),
        )
        .await
    }

    /// Demandes ouvertes à traiter (toutes pour qui gère, sinon les siennes).
    pub async fn materiel_traitements(&self) -> Result<Vec<TraitementDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/traitements", None)
            .await
    }

    pub async fn materiel_traiter(
        &self,
        id: Uuid,
        s: &TraitementSaisieDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/interventions/{id}/traitement"),
            Some(corps(s)?),
        )
        .await
    }

    pub async fn materiel_salles(&self) -> Result<Vec<SalleMaterielDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/salles", None).await
    }

    pub async fn materiel_fiches(&self) -> Result<Vec<BienFicheDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/fiches", None).await
    }

    pub async fn materiel_stocks(&self) -> Result<Vec<StockDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/stocks", None).await
    }

    pub async fn materiel_stock_creer(&self, s: &StockSaisieDto) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/materiel/stocks", Some(corps(s)?))
            .await
    }

    pub async fn materiel_stock_mouvement(
        &self,
        id: Uuid,
        m: &MouvementStockDto,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/stocks/{id}/mouvement"),
            Some(corps(m)?),
        )
        .await
    }

    pub async fn materiel_etats_lieux(&self) -> Result<Vec<EtatLieuxDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/etats-lieux", None)
            .await
    }

    pub async fn materiel_chambres_etats(&self) -> Result<Vec<ChambreEtatDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/etats-lieux/chambres", None)
            .await
    }

    pub async fn materiel_etat_lieux_creer(&self, e: &EtatLieuxSaisieDto) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/materiel/etats-lieux", Some(corps(e)?))
            .await
    }

    pub async fn materiel_etat_lieux_contresigner(&self, id: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/etats-lieux/{id}/contresignature"),
            Some(json!({})),
        )
        .await
    }

    pub async fn materiel_durees_pret(&self) -> Result<Vec<DureePretDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/durees-pret", None)
            .await
    }

    pub async fn materiel_duree_pret_regler(&self, d: &DureePretDto) -> Result<(), ApiError> {
        self.appel(Methode::Post, "/materiel/durees-pret", Some(corps(d)?))
            .await
    }

    pub async fn materiel_bien_fiche(&self, id: Uuid, f: &FicheBienDto) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/biens/{id}/fiche"),
            Some(corps(f)?),
        )
        .await
    }

    /// `GET /materiel/emprunteurs?q=` : cherche un élève ou un agent (gestionnaire, 2 caractères au moins).
    pub async fn materiel_emprunteurs(&self, q: &str) -> Result<Vec<EmprunteurDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!(
                "/materiel/emprunteurs?q={}",
                crate::voyages::encoder(q.trim())
            ),
            None,
        )
        .await
    }

    /// `POST /materiel/prets` : prête un bien à un élève (`genre` = `eleve`) ou à un agent, jusqu'à `retour_prevu` (AAAA-MM-JJ).
    pub async fn materiel_preter(
        &self,
        bien: Uuid,
        genre: &str,
        emprunteur: Uuid,
        retour_prevu: &str,
    ) -> Result<PretDto, ApiError> {
        let (eleve, user) = if genre == "eleve" {
            (Some(emprunteur), None)
        } else {
            (None, Some(emprunteur))
        };
        self.appel(
            Methode::Post,
            "/materiel/prets",
            Some(json!({ "bien_id": bien, "eleve_id": eleve, "user_id": user, "retour_prevu": retour_prevu })),
        )
        .await
    }

    /// `POST /materiel/prets` pour toute une classe (lot M3) : un responsable agent est nommé.
    pub async fn materiel_preter_classe(
        &self,
        bien: Uuid,
        classe: Uuid,
        responsable: Uuid,
        retour_prevu: &str,
    ) -> Result<PretDto, ApiError> {
        self.appel(
            Methode::Post,
            "/materiel/prets",
            Some(json!({ "bien_id": bien, "classe_id": classe, "responsable_user_id": responsable, "retour_prevu": retour_prevu })),
        )
        .await
    }

    /// `POST /materiel/biens/{id}/reservable` : rend un bien réservable ou non (gestionnaire).
    pub async fn materiel_bien_reservable(
        &self,
        id: Uuid,
        reservable: bool,
        version: i32,
    ) -> Result<ReservableDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/biens/{id}/reservable"),
            Some(json!({ "reservable": reservable, "version": version })),
        )
        .await
    }

    /// `GET /materiel/reservables` : les biens que tout le personnel peut réserver.
    pub async fn materiel_reservables(&self) -> Result<Vec<ReservableDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/reservables", None)
            .await
    }

    /// `GET /materiel/reservations?miennes=…` : le planning à venir (sans nom de collègue).
    pub async fn materiel_reservations(
        &self,
        miennes: bool,
    ) -> Result<Vec<ReservationDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/materiel/reservations?miennes={miennes}"),
            None,
        )
        .await
    }

    /// `POST /materiel/reservations` : réserve un bien (heures murales de l'établissement).
    pub async fn materiel_reservation_creer(
        &self,
        s: &ReservationSaisieDto,
    ) -> Result<ReservationDto, ApiError> {
        self.appel(Methode::Post, "/materiel/reservations", Some(corps(s)?))
            .await
    }

    /// `POST /materiel/reservations/{id}/annuler`.
    pub async fn materiel_reservation_annuler(&self, id: Uuid) -> Result<ReservationDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/reservations/{id}/annuler"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /materiel/import` : simulation (`appliquer = false`) ou import tout ou rien d'un tableur CSV.
    pub async fn materiel_import(
        &self,
        contenu: &str,
        appliquer: bool,
    ) -> Result<ImportRapportDto, ApiError> {
        self.appel(
            Methode::Post,
            "/materiel/import",
            Some(json!({ "contenu": contenu, "appliquer": appliquer })),
        )
        .await
    }

    /// `GET /materiel/etiquettes` : les étiquettes à imprimer.
    pub async fn materiel_etiquettes(&self) -> Result<Vec<EtiquetteDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/etiquettes", None).await
    }

    /// `GET /materiel/inventaires` : les inventaires par pointage, le plus récent d'abord.
    pub async fn materiel_inventaires(&self) -> Result<Vec<InventaireDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/inventaires", None)
            .await
    }

    /// `POST /materiel/inventaires` : ouvre un inventaire (un seul à la fois).
    pub async fn materiel_inventaire_ouvrir(
        &self,
        libelle: &str,
    ) -> Result<InventaireDto, ApiError> {
        self.appel(
            Methode::Post,
            "/materiel/inventaires",
            Some(json!({ "libelle": libelle })),
        )
        .await
    }

    /// `POST /materiel/inventaires/{id}/pointer` : pointe un bien par son étiquette.
    pub async fn materiel_pointer(
        &self,
        inventaire: Uuid,
        etiquette: &str,
    ) -> Result<PointageDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/inventaires/{inventaire}/pointer"),
            Some(json!({ "etiquette": etiquette })),
        )
        .await
    }

    /// `GET /materiel/inventaires/{id}/ecarts` : les biens attendus et non pointés.
    pub async fn materiel_ecarts(&self, inventaire: Uuid) -> Result<Vec<BienDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/materiel/inventaires/{inventaire}/ecarts"),
            None,
        )
        .await
    }

    /// `POST /materiel/inventaires/{id}/clore` : clôt l'inventaire sans rien changer aux biens.
    pub async fn materiel_inventaire_clore(
        &self,
        inventaire: Uuid,
    ) -> Result<InventaireDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/inventaires/{inventaire}/clore"),
            Some(json!({})),
        )
        .await
    }

    /// `GET /materiel/tableau` : parc, âge, pannes, retards (direction).
    pub async fn materiel_tableau(&self) -> Result<TableauDto, ApiError> {
        self.appel(Methode::Get, "/materiel/tableau", None).await
    }

    /// `GET /materiel/restitutions` : matériel encore prêté à un élève sorti.
    pub async fn materiel_restitutions(&self) -> Result<Vec<PretDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/restitutions", None)
            .await
    }

    /// `GET /materiel/sortie/biens` : les biens encore à l'inventaire, les « proposés à la réforme » en tête.
    pub async fn materiel_sortie_biens(&self) -> Result<Vec<SortieBienDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/sortie/biens", None)
            .await
    }

    /// `GET /materiel/sortie/registre` : les sorties enregistrées.
    pub async fn materiel_sorties(&self) -> Result<Vec<SortieTraceDto>, ApiError> {
        self.appel(Methode::Get, "/materiel/sortie/registre", None)
            .await
    }

    /// `GET /materiel/sortie/reglages` : les exigences de sortie.
    pub async fn materiel_sortie_reglages(&self) -> Result<SortieReglagesDto, ApiError> {
        self.appel(Methode::Get, "/materiel/sortie/reglages", None)
            .await
    }

    /// `POST /materiel/sortie/reglages` (direction).
    pub async fn materiel_sortie_reglages_definir(
        &self,
        s: &SortieReglagesDto,
    ) -> Result<SortieReglagesDto, ApiError> {
        self.appel(Methode::Post, "/materiel/sortie/reglages", Some(corps(s)?))
            .await
    }

    /// `POST /materiel/biens/{id}/proprietaire`.
    pub async fn materiel_proprietaire(
        &self,
        id: Uuid,
        proprietaire: &str,
    ) -> Result<SortieBienDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/biens/{id}/proprietaire"),
            Some(json!({ "proprietaire": proprietaire })),
        )
        .await
    }

    /// `POST /materiel/biens/{id}/proposition` : propose à la réforme ou retire la proposition.
    pub async fn materiel_reforme_proposer(
        &self,
        id: Uuid,
        proposer: bool,
    ) -> Result<SortieBienDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/biens/{id}/proposition"),
            Some(json!({ "proposer": proposer })),
        )
        .await
    }

    /// `POST /materiel/biens/{id}/effacement` (`efface_le` au format AAAA-MM-JJ).
    pub async fn materiel_effacement_attester(
        &self,
        id: Uuid,
        methode: &str,
        efface_le: &str,
    ) -> Result<SortieBienDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/biens/{id}/effacement"),
            Some(json!({ "methode": methode, "efface_le": efface_le })),
        )
        .await
    }

    /// `POST /materiel/biens/{id}/sortie` : sort le bien de l'inventaire.
    pub async fn materiel_sortir(
        &self,
        id: Uuid,
        s: &SortieSaisieDto,
    ) -> Result<SortieTraceDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/materiel/biens/{id}/sortie"),
            Some(corps(s)?),
        )
        .await
    }
}
