//! Grilles tarifaires, catalogue d'articles qualifiés et état des contributions (socle 24, lot F3) :
//! routes `/finances/grilles*`, `/finances/catalogue/*`, `/finances/contributions` d'`ent-api`.
//! Les types viennent de `ent-types` ; les corps d'écriture, qui ne dérivent que `Deserialize` côté
//! serveur, sont composés ici en JSON. Droits, cycle de vie (brouillon → proposée → votée → en
//! vigueur), contrôles et montants sont décidés par le serveur ; ce client transporte.

use chrono::NaiveDate;
use ent_types::finances_grilles::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Saisie d'un tarif : un critère absent vaut « tous ».
pub struct NouveauTarif {
    pub article_id: Uuid,
    pub niveau: Option<String>,
    pub regime: Option<String>,
    pub classe_id: Option<Uuid>,
    pub mef_id: Option<Uuid>,
    pub site_id: Option<Uuid>,
    pub statut_apprenant: Option<String>,
    pub qf_min_centimes: Option<i64>,
    pub qf_max_centimes: Option<i64>,
    pub montant_annuel_centimes: i64,
    pub tarif_par_defaut: bool,
}

/// Règle de hausse envoyée au serveur.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HausseGrille {
    pub mode: ModeHausse,
    /// Points de base ou centimes ; négatif : baisse.
    pub valeur: i64,
    pub arrondi: Arrondi,
    pub article_id: Option<Uuid>,
    pub niveaux: Vec<String>,
    pub regimes: Vec<String>,
    pub exclus: Vec<Uuid>,
    pub apercu: bool,
}

impl ApiClient {
    /// `GET /finances/grilles/reglages`.
    pub async fn reglages_grilles(&self) -> Result<ReglagesGrillesDto, ApiError> {
        self.appel(Methode::Get, "/finances/grilles/reglages", None)
            .await
    }

    /// `GET /finances/catalogue/articles`.
    pub async fn catalogue_articles(&self) -> Result<Vec<ArticleQualifieDto>, ApiError> {
        self.appel(Methode::Get, "/finances/catalogue/articles", None)
            .await
    }

    /// `GET /finances/grilles?annee=`.
    pub async fn grilles(&self, annee: Option<&str>) -> Result<Vec<GrilleVersionDto>, ApiError> {
        let chemin = match annee {
            Some(a) => format!("/finances/grilles?annee={a}"),
            None => "/finances/grilles".to_string(),
        };
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `POST /finances/grilles` : version vide ou copie d'une version existante.
    pub async fn creer_grille(
        &self,
        annee: &str,
        libelle: Option<&str>,
        copier_de: Option<Uuid>,
    ) -> Result<GrilleVersionDto, ApiError> {
        self.appel(
            Methode::Post,
            "/finances/grilles",
            Some(json!({ "annee_scolaire": annee, "libelle": libelle, "copier_de": copier_de })),
        )
        .await
    }

    /// `GET /finances/grilles/{id}`.
    pub async fn grille_detail(&self, id: Uuid) -> Result<GrilleDetailDto, ApiError> {
        self.appel(Methode::Get, &format!("/finances/grilles/{id}"), None)
            .await
    }

    /// `GET /finances/grilles/{id}/controles`.
    pub async fn grille_controles(&self, id: Uuid) -> Result<ControlesGrilleDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/finances/grilles/{id}/controles"),
            None,
        )
        .await
    }

    /// `POST /finances/grilles/{id}/tarifs`.
    pub async fn ajouter_tarif_grille(
        &self,
        id: Uuid,
        t: &NouveauTarif,
    ) -> Result<TarifGrilleDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/finances/grilles/{id}/tarifs"),
            Some(json!({
                "article_id": t.article_id,
                "niveau": t.niveau,
                "regime": t.regime,
                "classe_id": t.classe_id,
                "mef_id": t.mef_id,
                "site_id": t.site_id,
                "statut_apprenant": t.statut_apprenant,
                "qf_min_centimes": t.qf_min_centimes,
                "qf_max_centimes": t.qf_max_centimes,
                "montant_annuel_centimes": t.montant_annuel_centimes,
                "tarif_par_defaut": t.tarif_par_defaut,
            })),
        )
        .await
    }

    /// `POST /finances/grilles/{id}/hausse` : hausse ou baisse d'un brouillon ; l'aperçu n'écrit rien.
    pub async fn augmenter_grille(
        &self,
        id: Uuid,
        h: &HausseGrille,
    ) -> Result<ApercuHausseDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/finances/grilles/{id}/hausse"),
            Some(json!({
                "mode": h.mode,
                "valeur": h.valeur,
                "arrondi": h.arrondi,
                "article_id": h.article_id,
                "niveaux": h.niveaux,
                "regimes": h.regimes,
                "exclus": h.exclus,
                "apercu": h.apercu,
            })),
        )
        .await
    }

    /// `DELETE /finances/grilles/{id}/tarifs/{tarif}`.
    pub async fn retirer_tarif_grille(&self, id: Uuid, tarif: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Delete,
            &format!("/finances/grilles/{id}/tarifs/{tarif}"),
            None,
        )
        .await
    }

    /// `POST /finances/grilles/{id}/proposer`.
    pub async fn proposer_grille(&self, id: Uuid) -> Result<GrilleVersionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/finances/grilles/{id}/proposer"),
            Some(json!({})),
        )
        .await
    }

    /// `POST /finances/grilles/{id}/retour-brouillon`.
    pub async fn retour_brouillon_grille(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<GrilleVersionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/finances/grilles/{id}/retour-brouillon"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `POST /finances/grilles/{id}/abandonner`.
    pub async fn abandonner_grille(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<GrilleVersionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/finances/grilles/{id}/abandonner"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `POST /finances/grilles/{id}/voter` : date et référence de la délibération.
    pub async fn voter_grille(
        &self,
        id: Uuid,
        vote_le: NaiveDate,
        reference: &str,
    ) -> Result<GrilleVersionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/finances/grilles/{id}/voter"),
            Some(json!({ "vote_le": vote_le, "reference": reference })),
        )
        .await
    }

    /// `POST /finances/grilles/{id}/mise-en-vigueur`.
    pub async fn mise_en_vigueur_grille(
        &self,
        id: Uuid,
        du: NaiveDate,
    ) -> Result<GrilleVersionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/finances/grilles/{id}/mise-en-vigueur"),
            Some(json!({ "du": du })),
        )
        .await
    }

    /// `POST /finances/grilles/{id}/correction` : l'effet rétroactif n'est que proposé.
    pub async fn corriger_grille(
        &self,
        id: Uuid,
        motif: &str,
        effet_retroactif: bool,
    ) -> Result<GrilleVersionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/finances/grilles/{id}/correction"),
            Some(json!({ "motif": motif, "effet_retroactif": effet_retroactif })),
        )
        .await
    }

    /// `POST /finances/grilles/{id}/publier` : grille publiable, sans donnée personnelle.
    pub async fn publier_grille(&self, id: Uuid) -> Result<PublicationGrilleDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/finances/grilles/{id}/publier"),
            Some(json!({})),
        )
        .await
    }

    /// `GET /finances/contributions?annee=`.
    pub async fn contributions(&self, annee: &str) -> Result<EtatContributionsDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/finances/contributions?annee={annee}"),
            None,
        )
        .await
    }
}
