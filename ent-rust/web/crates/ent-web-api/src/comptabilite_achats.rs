//! Comptabilité, achats (socle 48, lots CG5, CG3, CG4 : écrans CG-W1 et CG-W2) : routes `/comptabilite/fournisseurs` et
//! `/comptabilite/achats/*` d'`ent-api`. Droits, séparation des tâches, seuils, carence d'IBAN et disponible budgétaire sont décidés
//! par le serveur ; ce client transporte. Aucun IBAN en clair ne revient jamais (masque seulement).

use ent_types::comptabilite_achats::*;
use serde_json::json;
use uuid::Uuid;

use crate::{ApiClient, ApiError, Methode};

pub(crate) fn corps<T: serde::Serialize>(valeur: &T) -> Result<serde_json::Value, ApiError> {
    serde_json::to_value(valeur).map_err(|e| ApiError::Decodage(e.to_string()))
}

/// Chemin avec paramètres de requête simples (valeurs déjà sûres : états, identifiants, mots-clés encodés).
pub(crate) fn avec_requete(chemin: &str, params: &[(&str, Option<&str>)]) -> String {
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

    /// `GET /comptabilite/fournisseurs/choix` : fournisseurs actifs (nom et référence seulement), pour qui commande.
    pub async fn cg_fournisseurs_choix(&self) -> Result<Vec<FournisseurChoixDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/fournisseurs/choix", None)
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

    /// `POST /comptabilite/fournisseurs/{id}/fusionner` : propose de fusionner cette fiche dans une autre.
    pub async fn cg_proposer_fusion(
        &self,
        id: Uuid,
        b: &FusionnerFournisseursBody,
    ) -> Result<PropositionFusionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/fournisseurs/{id}/fusionner"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/fournisseurs/fusions` : fusions qui attendent leur décision.
    pub async fn cg_fusions(&self) -> Result<Vec<PropositionFusionDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/fournisseurs/fusions", None)
            .await
    }

    /// `POST /comptabilite/fournisseurs/fusions/{id}/confirmer` (une autre personne que celle qui propose).
    pub async fn cg_confirmer_fusion(&self, id: Uuid) -> Result<PropositionFusionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/fournisseurs/fusions/{id}/confirmer"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/fournisseurs/fusions/{id}/refuser` (motif obligatoire).
    pub async fn cg_refuser_fusion(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<PropositionFusionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/fournisseurs/fusions/{id}/refuser"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `POST /comptabilite/fournisseurs/fusions/{id}/annuler`.
    pub async fn cg_annuler_fusion(&self, id: Uuid) -> Result<PropositionFusionDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/fournisseurs/fusions/{id}/annuler"),
            None,
        )
        .await
    }

    /// `GET /comptabilite/achats/parametres`.
    pub async fn cg_achat_parametres(&self) -> Result<AchatParametreDto, ApiError> {
        self.appel(Methode::Get, "/comptabilite/achats/parametres", None)
            .await
    }

    /// `POST /comptabilite/achats/emetteur` : le compte émetteur des virements (l'IBAN part au serveur, seul son masque revient).
    pub async fn cg_definir_emetteur(
        &self,
        b: &DefinirEmetteurBody,
    ) -> Result<EmetteurVirementDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/achats/emetteur",
            Some(corps(b)?),
        )
        .await
    }

    /// `PUT /comptabilite/fournisseurs/{id}` : seuls les champs présents changent ; un texte vide efface. Pas d'IBAN ici.
    pub async fn cg_modifier_fournisseur(
        &self,
        id: Uuid,
        b: &ModifierFournisseurBody,
    ) -> Result<FournisseurDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/comptabilite/fournisseurs/{id}"),
            Some(corps(b)?),
        )
        .await
    }

    /// `PUT /comptabilite/achats/demandes/{id}` : le demandeur corrige un brouillon ou une demande « à compléter ».
    pub async fn cg_modifier_demande(
        &self,
        id: Uuid,
        b: &ModifierDemandeBody,
    ) -> Result<DemandeDetailDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/comptabilite/achats/demandes/{id}"),
            Some(corps(b)?),
        )
        .await
    }

    /// `PUT /comptabilite/achats/parametres` : seuls les champs présents changent.
    pub async fn cg_modifier_achat_parametres(
        &self,
        b: &ModifierAchatParametreBody,
    ) -> Result<AchatParametreDto, ApiError> {
        self.appel(
            Methode::Put,
            "/comptabilite/achats/parametres",
            Some(corps(b)?),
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

    /// `GET /comptabilite/achats/contrats` : contrats et abonnements (achats.commander, achats.valider ou budget.voter).
    pub async fn cg_contrats(&self) -> Result<Vec<ContratDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/achats/contrats", None)
            .await
    }

    /// `GET /comptabilite/achats/contrats/a-echoir?jours=` : contrats dont la date limite de résiliation approche.
    pub async fn cg_contrats_a_echoir(&self, jours: i64) -> Result<Vec<ContratDto>, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/achats/contrats/a-echoir?jours={jours}"),
            None,
        )
        .await
    }

    /// `GET /comptabilite/achats/contrats/{id}` : le contrat et ses échéances.
    pub async fn cg_contrat(&self, id: Uuid) -> Result<ContratDetailDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/achats/contrats/{id}"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/achats/contrats` (achats.commander).
    pub async fn cg_creer_contrat(
        &self,
        b: &CreerContratBody,
    ) -> Result<ContratDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/achats/contrats",
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/achats/contrats/{id}/resilier` : motif obligatoire côté écran, journalisé côté serveur.
    pub async fn cg_resilier_contrat(
        &self,
        id: Uuid,
        motif: &str,
    ) -> Result<ContratDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/contrats/{id}/resilier"),
            Some(corps(&DecisionDemandeBody {
                motif: Some(motif.to_string()),
            })?),
        )
        .await
    }

    /// `POST /comptabilite/achats/contrats/{id}/echeances/{echeance}/commander` : passe une échéance en commande.
    pub async fn cg_commander_echeance(
        &self,
        id: Uuid,
        echeance: Uuid,
    ) -> Result<CommandeDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/contrats/{id}/echeances/{echeance}/commander"),
            None,
        )
        .await
    }

    /// `GET /comptabilite/achats/catalogue`.
    pub async fn cg_catalogue_achat(&self) -> Result<Vec<ArticleCatalogueDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/achats/catalogue", None)
            .await
    }

    /// `POST /comptabilite/achats/catalogue` (achats.commander) : un article du catalogue d'achat.
    pub async fn cg_creer_article(
        &self,
        b: &CreerArticleBody,
    ) -> Result<ArticleCatalogueDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/achats/catalogue",
            Some(corps(b)?),
        )
        .await
    }

    /// `PUT /comptabilite/achats/catalogue/{id}` : seuls les champs présents changent.
    pub async fn cg_modifier_article(
        &self,
        id: Uuid,
        b: &ModifierArticleBody,
    ) -> Result<ArticleCatalogueDto, ApiError> {
        self.appel(
            Methode::Put,
            &format!("/comptabilite/achats/catalogue/{id}"),
            Some(corps(b)?),
        )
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

    /// `GET /comptabilite/achats/receptions/suivi` : colis, factures attendues, livré non facturé.
    pub async fn cg_suivi_receptions(&self) -> Result<SuiviReceptionsDto, ApiError> {
        self.appel(Methode::Get, "/comptabilite/achats/receptions/suivi", None)
            .await
    }

    /// `PUT /comptabilite/achats/receptions/reglages`.
    pub async fn cg_regler_receptions(
        &self,
        b: &ReglerReceptionsBody,
    ) -> Result<SuiviReceptionsDto, ApiError> {
        self.appel(
            Methode::Put,
            "/comptabilite/achats/receptions/reglages",
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/achats/colis`.
    pub async fn cg_recevoir_colis(
        &self,
        b: &RecevoirColisBody,
    ) -> Result<SuiviReceptionsDto, ApiError> {
        self.appel(Methode::Post, "/comptabilite/achats/colis", Some(corps(b)?))
            .await
    }

    /// `POST /comptabilite/achats/colis/{id}/traiter`.
    pub async fn cg_traiter_colis(
        &self,
        id: Uuid,
        b: &TraiterColisBody,
    ) -> Result<SuiviReceptionsDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/colis/{id}/traiter"),
            Some(corps(b)?),
        )
        .await
    }

    /// `GET /comptabilite/achats/denrees`.
    pub async fn cg_denrees(&self) -> Result<Vec<DenreeDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/achats/denrees", None)
            .await
    }

    /// `POST /comptabilite/achats/denrees`.
    pub async fn cg_creer_denree(&self, b: &CreerDenreeBody) -> Result<Uuid, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/achats/denrees",
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/achats/denrees/{id}/prix`.
    pub async fn cg_prix_denree(&self, id: Uuid, b: &PrixDenreeBody) -> Result<(), ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/denrees/{id}/prix"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/achats/denrees/commande`.
    pub async fn cg_commander_denrees(
        &self,
        b: &CommanderDenreesBody,
    ) -> Result<CommandeDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/achats/denrees/commande",
            Some(corps(b)?),
        )
        .await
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

impl ApiClient {
    // ── Factures fournisseurs (CG6, écran CG-W3) ────────────────────────────────────────────────────────

    /// `GET /comptabilite/achats/factures?etat=…&fournisseur_id=…`.
    pub async fn cg_factures(
        &self,
        etat: Option<&str>,
        fournisseur: Option<Uuid>,
    ) -> Result<Vec<FactureFournisseurDto>, ApiError> {
        let f = fournisseur.map(|f| f.to_string());
        let chemin = avec_requete(
            "/comptabilite/achats/factures",
            &[("etat", etat), ("fournisseur_id", f.as_deref())],
        );
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /comptabilite/achats/factures/{id}`.
    pub async fn cg_facture(&self, id: Uuid) -> Result<FactureDetailDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/achats/factures/{id}"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/achats/factures` : dépôt (saisie manuelle).
    pub async fn cg_deposer_facture(
        &self,
        b: &DeposerFactureBody,
    ) -> Result<FactureDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            "/comptabilite/achats/factures",
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/achats/factures/{id}/rapprocher`.
    pub async fn cg_rapprocher_facture(&self, id: Uuid) -> Result<FactureDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/factures/{id}/rapprocher"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/achats/factures/{id}/bon-a-payer`.
    pub async fn cg_bon_a_payer(&self, id: Uuid) -> Result<FactureDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/factures/{id}/bon-a-payer"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/achats/factures/{id}/{accepter-ecart|debloquer|annuler}` : motif obligatoire.
    pub async fn cg_decider_facture(
        &self,
        id: Uuid,
        decision: &str,
        motif: &str,
    ) -> Result<FactureDetailDto, ApiError> {
        if !["accepter-ecart", "debloquer", "annuler"].contains(&decision) {
            return Err(ApiError::Decodage(format!(
                "décision inconnue : {decision}"
            )));
        }
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/factures/{id}/{decision}"),
            Some(json!({ "motif": motif })),
        )
        .await
    }

    /// `POST /comptabilite/achats/factures/{id}/litige`.
    pub async fn cg_ouvrir_litige(
        &self,
        id: Uuid,
        b: &OuvrirLitigeBody,
    ) -> Result<FactureDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/factures/{id}/litige"),
            Some(corps(b)?),
        )
        .await
    }

    /// `POST /comptabilite/achats/factures/{id}/litige/echanges`.
    pub async fn cg_echange_litige(
        &self,
        id: Uuid,
        message: &str,
    ) -> Result<FactureDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/factures/{id}/litige/echanges"),
            Some(json!({ "message": message })),
        )
        .await
    }

    /// `POST /comptabilite/achats/factures/{id}/litige/clore`.
    pub async fn cg_clore_litige(
        &self,
        id: Uuid,
        b: &ClorreLitigeBody,
    ) -> Result<FactureDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/factures/{id}/litige/clore"),
            Some(corps(b)?),
        )
        .await
    }

    // ── Paiements fournisseurs (CG7a, écran CG-W4) ──────────────────────────────────────────────────────

    /// `GET /comptabilite/achats/emetteur` : compte émetteur des virements (masque seulement).
    pub async fn cg_emetteur(&self) -> Result<Option<EmetteurVirementDto>, ApiError> {
        self.appel(Methode::Get, "/comptabilite/achats/emetteur", None)
            .await
    }

    /// `GET /comptabilite/achats/paiements/a-payer?horizon_jours=…`.
    pub async fn cg_a_payer(
        &self,
        horizon: Option<i32>,
    ) -> Result<Vec<FacturePayableDto>, ApiError> {
        let h = horizon.map(|h| h.to_string());
        let chemin = avec_requete(
            "/comptabilite/achats/paiements/a-payer",
            &[("horizon_jours", h.as_deref())],
        );
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /comptabilite/achats/lots?etat=…`.
    pub async fn cg_lots(&self, etat: Option<&str>) -> Result<Vec<LotPaiementDto>, ApiError> {
        let chemin = avec_requete("/comptabilite/achats/lots", &[("etat", etat)]);
        self.appel(Methode::Get, &chemin, None).await
    }

    /// `GET /comptabilite/achats/lots/{id}`.
    pub async fn cg_lot(&self, id: Uuid) -> Result<LotDetailDto, ApiError> {
        self.appel(
            Methode::Get,
            &format!("/comptabilite/achats/lots/{id}"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/achats/lots`.
    pub async fn cg_preparer_lot(&self, b: &PreparerLotBody) -> Result<LotDetailDto, ApiError> {
        self.appel(Methode::Post, "/comptabilite/achats/lots", Some(corps(b)?))
            .await
    }

    /// `POST /comptabilite/achats/lots/{id}/soumettre`.
    pub async fn cg_soumettre_lot(&self, id: Uuid) -> Result<LotDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/lots/{id}/soumettre"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/achats/lots/{id}/valider` : le valideur se réauthentifie (le mot de passe ne sert qu'à cet appel).
    pub async fn cg_valider_lot(
        &self,
        id: Uuid,
        mot_de_passe: String,
    ) -> Result<LotDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/lots/{id}/valider"),
            Some(json!({ "mot_de_passe": mot_de_passe })),
        )
        .await
    }

    /// `POST /comptabilite/achats/lots/{id}/fichier` : fichier de virement SEPA, identique à chaque téléchargement.
    pub async fn cg_fichier_lot(&self, id: Uuid) -> Result<FichierVirementDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/lots/{id}/fichier"),
            None,
        )
        .await
    }

    /// `POST /comptabilite/achats/lots/{id}/remettre` : constate la remise à la banque (jamais « payé » avant).
    pub async fn cg_remettre_lot(
        &self,
        id: Uuid,
        reference: Option<String>,
    ) -> Result<LotDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/lots/{id}/remettre"),
            Some(corps(&RemettreLotBody { reference })?),
        )
        .await
    }

    /// `POST /comptabilite/achats/lots/{id}/annuler`.
    pub async fn cg_annuler_lot(
        &self,
        id: Uuid,
        motif: Option<String>,
    ) -> Result<LotDetailDto, ApiError> {
        self.appel(
            Methode::Post,
            &format!("/comptabilite/achats/lots/{id}/annuler"),
            Some(corps(&AnnulerLotBody { motif })?),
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
