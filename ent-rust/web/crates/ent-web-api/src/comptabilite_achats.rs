//! Comptabilité, achats (socle 48, lots CG5, CG3, CG4 : écrans CG-W1 et CG-W2) : routes `/comptabilite/fournisseurs` et
//! `/comptabilite/achats/*` d'`ent-api`. Droits, séparation des tâches, seuils, carence d'IBAN et disponible budgétaire sont décidés
//! par le serveur ; ce client transporte. Aucun IBAN en clair ne revient jamais (masque seulement).

use ent_types::comptabilite_achats::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Chemin avec paramètres de requête simples (valeurs déjà sûres : états, identifiants, mots-clés encodés).
fn avec_requete(chemin: &str, params: &[(&str, Option<&str>)]) -> String {
    let mut s = chemin.to_string();
    let mut sep = '?';
    for (k, v) in params {
        if let Some(v) = v.filter(|v| !v.is_empty()) {
            s.push(sep);
            s.push_str(k);
            s.push('=');
            for b in v.bytes() {
                if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                    s.push(b as char);
                } else {
                    s.push_str(&format!("%{b:02X}"));
                }
            }
            sep = '&';
        }
    }
    s
}

impl ApiClient {
    // ── Fournisseurs ────────────────────────────────────────────────────────────────────────────────────

    /// `GET /comptabilite/achats/categories`.
    pub async fn cg_categories_achat(&self) -> Result<Vec<CategorieAchatDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/achats/categories", None)
            .await
    }

    /// `GET /comptabilite/fournisseurs?etat=…&q=…`.
    pub async fn cg_fournisseurs(
        &self,
        etat: Option<&str>,
        q: Option<&str>,
    ) -> Result<Vec<FournisseurDto>, ApiError> {
        let chemin = avec_requete("/comptabilite/fournisseurs", &[("etat", etat), ("q", q)]);
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /comptabilite/fournisseurs/{id}`.
    pub async fn cg_fournisseur(&self, id: Uuid) -> Result<FournisseurDetailDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/fournisseurs/{id}"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/fournisseurs`.
    pub async fn cg_creer_fournisseur(
        &self,
        b: &CreerFournisseurBody,
    ) -> Result<FournisseurDetailDto, ApiError> {
        self.appel(Methode::Post, "/comptabilite/fournisseurs", Some(corps(b)?))
            .await
    }

    /// `POST /comptabilite/fournisseurs/{id}/bloquer` (motif obligatoire).
    pub async fn cg_bloquer_fournisseur(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<FournisseurDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/fournisseurs/{id}/bloquer"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `POST /comptabilite/fournisseurs/{id}/debloquer`.
    pub async fn cg_debloquer_fournisseur(&self, id: Uuid) -> Result<FournisseurDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/fournisseurs/{id}/debloquer"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/fournisseurs/{id}/archiver`.
    pub async fn cg_archiver_fournisseur(&self, id: Uuid) -> Result<FournisseurDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/fournisseurs/{id}/archiver"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/fournisseurs/{id}/contacts`.
    pub async fn cg_ajouter_contact_fournisseur(
        &self,
        id: Uuid,
        b: &AjouterContactBody,
    ) -> Result<Vec<ContactFournisseurDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/fournisseurs/{id}/contacts"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/fournisseurs/{id}/vigilances`.
    pub async fn cg_saisir_vigilance(
        &self,
        id: Uuid,
        b: &SaisirVigilanceBody,
    ) -> Result<Vec<VigilanceDto>, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/fournisseurs/{id}/vigilances"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/fournisseurs/vigilances` : attestations expirées ou proches de l'échéance.
    pub async fn cg_vigilances_a_echoir(&self) -> Result<Vec<VigilanceDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/fournisseurs/vigilances", None)
            .await
    }

    /// `POST /comptabilite/fournisseurs/{id}/iban` : proposition d'IBAN (le clair part au serveur, jamais ne revient).
    pub async fn cg_proposer_iban(
        &self,
        id: Uuid,
        b: &ProposerIbanBody,
    ) -> Result<PropositionIbanDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/fournisseurs/{id}/iban"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/fournisseurs/iban/{banque}/contre-appel`.
    pub async fn cg_contre_appel_iban(
        &self,
        banque: Uuid,
        b: &ContreAppelBody,
    ) -> Result<BanqueFournisseurDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/fournisseurs/iban/{banque}/contre-appel"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/fournisseurs/iban/{banque}/valider` : second valideur, différent du préparateur.
    pub async fn cg_valider_iban(&self, banque: Uuid) -> Result<BanqueFournisseurDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/fournisseurs/iban/{banque}/valider"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/fournisseurs/iban/{banque}/refuser`.
    pub async fn cg_refuser_iban(
        &self,
        banque: Uuid,
        motif: &str,
    ) -> Result<BanqueFournisseurDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/fournisseurs/iban/{banque}/refuser"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    // ── Demandes d'achat ────────────────────────────────────────────────────────────────────────────────

    /// `GET /comptabilite/achats/catalogue`.
    pub async fn cg_catalogue_achat(&self) -> Result<Vec<ArticleCatalogueDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/achats/catalogue", None)
            .await
    }

    /// `GET /comptabilite/achats/demandes?portee=mes|a_valider|toutes&etat=…`.
    pub async fn cg_demandes(
        &self,
        portee: Option<&str>,
        etat: Option<&str>,
    ) -> Result<Vec<DemandeDto>, ApiError> {
        let chemin = avec_requete(
            "/comptabilite/achats/demandes",
            &[("portee", portee), ("etat", etat)],
        );
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /comptabilite/achats/demandes/{id}`.
    pub async fn cg_demande(&self, id: Uuid) -> Result<DemandeDetailDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/achats/demandes/{id}"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/achats/demandes` : brouillon.
    pub async fn cg_creer_demande(
        &self,
        b: &CreerDemandeBody,
    ) -> Result<DemandeDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/achats/demandes",
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/achats/demandes/{id}/devis`.
    pub async fn cg_ajouter_devis(
        &self,
        id: Uuid,
        b: &AjouterDevisBody,
    ) -> Result<DemandeDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/demandes/{id}/devis"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/achats/demandes/{id}/soumettre`.
    pub async fn cg_soumettre_demande(
        &self,
        id: Uuid,
        derogation_devis_motif: Option<String>,
    ) -> Result<DemandeDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/demandes/{id}/soumettre"),
            Some(corps(&SoumettreDemandeBody {
                derogation_devis_motif,
            })?),
        )
        .await
    }

    /// `POST /comptabilite/achats/demandes/{id}/{valider|refuser|renvoyer|annuler}` : le motif est obligatoire pour tout sauf valider
    /// (et pour valider un dépassement).
    pub async fn cg_decider_demande(
        &self,
        id: Uuid,
        decision: &str,
        motif: Option<String>,
    ) -> Result<DemandeDetailDto, ApiError> {
        if !["valider", "refuser", "renvoyer", "annuler"].contains(&decision) {
            return Err(ApiError::Decodage(format!(
                "décision inconnue : {decision}"
            )));
        }
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/demandes/{id}/{decision}"),
            Some(corps(&DecisionDemandeBody { motif })?),
        )
        .await
    }

    // ── Commandes et réceptions ─────────────────────────────────────────────────────────────────────────

    /// `GET /comptabilite/achats/commandes?etat=…`.
    pub async fn cg_commandes(&self, etat: Option<&str>) -> Result<Vec<CommandeDto>, ApiError> {
        let chemin = avec_requete("/comptabilite/achats/commandes", &[("etat", etat)]);
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /comptabilite/achats/commandes/{id}`.
    pub async fn cg_commande(&self, id: Uuid) -> Result<CommandeDetailDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/achats/commandes/{id}"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/achats/commandes`.
    pub async fn cg_creer_commande(
        &self,
        b: &CreerCommandeBody,
    ) -> Result<CommandeDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/achats/commandes",
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/achats/commandes/{id}/envoyer`.
    pub async fn cg_envoyer_commande(&self, id: Uuid) -> Result<CommandeDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/commandes/{id}/envoyer"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/achats/commandes/{id}/{annuler|solder}` : motif obligatoire.
    pub async fn cg_cloturer_commande(
        &self,
        id: Uuid,
        action: &str,
        motif: &str,
    ) -> Result<CommandeDetailDto, ApiError> {
        if !["annuler", "solder"].contains(&action) {
            return Err(ApiError::Decodage(format!("action inconnue : {action}")));
        }
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/commandes/{id}/{action}"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `POST /comptabilite/achats/commandes/{id}/receptions`.
    pub async fn cg_enregistrer_reception(
        &self,
        id: Uuid,
        b: &EnregistrerReceptionBody,
    ) -> Result<ReceptionResultatDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/commandes/{id}/receptions"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/achats/commandes/reliquats`.
    pub async fn cg_reliquats(&self) -> Result<Vec<ReliquatDto>, ApiError> {
        self.appel(
            Methode::Get,
            "/comptabilite/achats/commandes/reliquats",
            None,
        )
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::avec_requete;

    #[test]
    fn requete_ignore_les_valeurs_vides_et_encode() {
        assert_eq!(avec_requete("/x", &[("a", None), ("b", Some(""))]), "/x");
        assert_eq!(
            avec_requete("/x", &[("etat", Some("actif")), ("q", Some("école & Cie"))]),
            "/x?etat=actif&q=%C3%A9cole%20%26%20Cie"
        );
    }
}
