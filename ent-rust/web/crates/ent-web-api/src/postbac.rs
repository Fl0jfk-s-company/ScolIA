//! Post-bac (socle 51, lots PBA1 et PBA5) : `/postbac/*` d'`ent-api`. Le serveur juge les droits (`eleves.scolarite.gerer`,
//! `postbac.crous`, `postbac.crous.signer`) et toutes les règles ; ce client ne fait que transporter. Un boursier est déclaré
//! sans échelon ; la liste CROUS ne porte ni motif médical ni échelon.

use chrono::NaiveDate;
use serde::Deserialize;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

/// Une période de statut d'apprenant (`[du, au)`, jamais réécrite).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PeriodeStatutApi {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub statut: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub source: String,
    pub source_ref: Option<Uuid>,
}

/// Proposition de reprise : `statut_propose` est vide pour « autre », que la direction doit choisir.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct PropositionRepriseApi {
    pub eleve_id: Uuid,
    pub inscription_id: Uuid,
    pub statut_colonne: String,
    pub statut_propose: Option<String>,
    pub du: NaiveDate,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct DemandeJustificatifApi {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub echeance: NaiveDate,
    pub issue: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct LigneCrousApi {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nature: String,
    pub date_fait: NaiveDate,
    pub demande_id: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct ListeCrousApi {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub signee: bool,
    pub transmise: bool,
    pub lignes: Vec<LigneCrousApi>,
}

impl ApiClient {
    pub async fn postbac_statut_historique(
        &self,
        eleve: Uuid,
    ) -> Result<Vec<PeriodeStatutApi>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/eleves/{eleve}/statut"),
            None,
        )
        .await
    }

    /// `changer` : ferme la période ouverte à la date du fait ; sinon ouvre la première période.
    pub async fn postbac_statut_poser(
        &self,
        eleve: Uuid,
        changer: bool,
        statut: &str,
        date_effet: NaiveDate,
        source: &str,
        motif: Option<&str>,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "statut": statut, "date_effet": date_effet, "source": source, "source_ref": null, "motif": motif });
        let chemin = if changer {
            format!("/postbac/eleves/{eleve}/statut/changer")
        } else {
            format!("/postbac/eleves/{eleve}/statut")
        };
        self.appel(Methode::Post, &chemin, Some(corps)).await
    }

    pub async fn postbac_statut_annuler(
        &self,
        eleve: Uuid,
        statut: Uuid,
        motif: Option<&str>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/postbac/eleves/{eleve}/statut/{statut}/annuler"),
            Some(serde_json::json!({ "motif": motif })),
        )
        .await
    }

    pub async fn postbac_statut_reprise(&self) -> Result<Vec<PropositionRepriseApi>, ApiError> {
        self.appel(Methode::Get, "/postbac/statut/reprise", None)
            .await
    }

    pub async fn postbac_statut_reprendre(
        &self,
        inscription: Uuid,
        statut: Option<&str>,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            "/postbac/statut/reprise",
            Some(serde_json::json!({ "inscription_id": inscription, "statut": statut, "motif": null })),
        )
        .await
    }

    pub async fn postbac_boursier(
        &self,
        eleve: Uuid,
        annee: Uuid,
        declarer: bool,
    ) -> Result<(), ApiError> {
        let chemin = if declarer {
            "/postbac/crous/boursiers"
        } else {
            "/postbac/crous/boursiers/retirer"
        };
        self.appel(Methode::Post, chemin, Some(serde_json::json!({ "eleve_id": eleve, "annee_id": annee, "source": "secretariat" })))
            .await
    }

    pub async fn postbac_dispense(
        &self,
        eleve: Uuid,
        du: NaiveDate,
        au: NaiveDate,
        motif: &str,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "eleve_id": eleve, "du": du, "au": au, "motif_code": motif, "objet_id": null });
        self.appel(Methode::Post, "/postbac/crous/dispenses", Some(corps))
            .await
    }

    pub async fn postbac_justificatif_demander(
        &self,
        eleve: Uuid,
        annee: Uuid,
        delai: Option<i64>,
    ) -> Result<DemandeJustificatifApi, ApiError> {
        let corps =
            serde_json::json!({ "eleve_id": eleve, "annee_id": annee, "delai_jours": delai });
        self.appel(Methode::Post, "/postbac/crous/justificatifs", Some(corps))
            .await
    }

    pub async fn postbac_justificatif_conclure(
        &self,
        demande: Uuid,
        issue: &str,
    ) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/postbac/crous/justificatifs/{demande}/conclure"),
            Some(serde_json::json!({ "issue": issue })),
        )
        .await
    }

    pub async fn postbac_liste_preparer(&self, annee: Uuid) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            "/postbac/crous/listes",
            Some(serde_json::json!({ "annee_id": annee })),
        )
        .await
    }

    pub async fn postbac_liste(&self, liste: Uuid) -> Result<ListeCrousApi, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/postbac/crous/listes/{liste}"),
            None,
        )
        .await
    }

    pub async fn postbac_liste_ajouter(
        &self,
        liste: Uuid,
        eleve: Uuid,
        nature: &str,
        date_fait: NaiveDate,
        demande: Option<Uuid>,
    ) -> Result<(), ApiError> {
        let corps = serde_json::json!({ "eleve_id": eleve, "nature": nature, "date_fait": date_fait, "demande_id": demande });
        self.appel(
            Methode::Post,
            &format!("/postbac/crous/listes/{liste}/lignes"),
            Some(corps),
        )
        .await
    }

    pub async fn postbac_liste_retirer(&self, ligne: Uuid) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/postbac/crous/lignes/{ligne}/retirer"),
            Some(serde_json::json!({})),
        )
        .await
    }

    /// `signer` (direction) ou `transmettre` (constat de transmission).
    pub async fn postbac_liste_etape(
        &self,
        liste: Uuid,
        transmettre: bool,
    ) -> Result<(), ApiError> {
        let fin = if transmettre { "transmettre" } else { "signer" };
        self.appel(
            Methode::Post,
            &format!("/postbac/crous/listes/{liste}/{fin}"),
            Some(serde_json::json!({ "objet_id": null })),
        )
        .await
    }
}
