//! Socle 29 (portails), lot P1 bis : les tuiles de **pilotage** de l'accueil de la direction et de la comptabilité,
//! qui agrègent les modules récents (comptabilité et achats, paiements fournisseurs et familles, paie et RH, bourses,
//! examens, post-bac / apprentissage).
//!
//! * **Comptes seulement** : aucun nom, aucun montant individuel, jamais de motif ni de note ; le détail est derrière
//!   le lien de l'écran propriétaire, qui applique ses propres droits.
//! * **Droit de chaque module** : une tuile n'existe que si l'acteur détient le droit d'établissement du module
//!   (`a_action_etablissement`, D-017) ; sinon `Ok(None)`, jamais une tuile d'erreur 403 (DP-06).
//! * **Cloisonnement** : `TenantTx::begin(.., etablissement)` et `etablissement_id = $1` dans chaque requête.
//! * **Lecture seule**, sans journal ni écriture : l'accueil se recharge souvent ; chaque source est bornée par le
//!   budget de temps du portail (R-PO12).
//! * Le premier degré n'a pas encore de module serveur Rust (aucune table) : il n'a donc pas de tuile ici.

use crate::internat_nuit::db;
use crate::portail::{action, pluriel, tuile_compteur, Source};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{Duration, NaiveDate};
use ent_auth::Action;
use ent_types::portail::{LignePortail, TonLigne, TuilePortail};
use uuid::Uuid;

fn ligne(libelle: String, ton: TonLigne, lien: &str) -> LignePortail {
    LignePortail {
        libelle,
        detail: None,
        ton,
        lien: Some(lien.to_string()),
    }
}

/// Tuile de pilotage : le total actionnable en grand, les lignes détaillées (non nulles) dessous.
#[allow(clippy::too_many_arguments)]
fn tuile_pilotage(
    code: &str,
    titre: &str,
    n: i64,
    unites: (&str, &str),
    vide: &str,
    lignes: Vec<LignePortail>,
    libelle_action: &str,
    lien: &str,
) -> TuilePortail {
    let mut t = tuile_compteur(
        code,
        titre,
        4,
        n,
        unites,
        vide,
        action(libelle_action, lien),
    );
    if n > 0 {
        t.lignes = lignes;
    }
    t
}

impl PgEnt {
    async fn a_droit(&self, e: Uuid, u: Uuid, r: &str, a: Action) -> Result<bool, EntDbError> {
        self.a_action_etablissement(e, u, r, a).await
    }

    /// Comptabilité : demandes d'achat soumises qui attendent **la décision de l'acteur** (étape responsable
    /// et/ou étape direction, selon ses droits).
    pub(crate) async fn tuile_achats_a_valider(&self, e: Uuid, u: Uuid, r: &str) -> Source {
        let peut_resp = self.a_droit(e, u, r, Action::AchatsValider).await?;
        let peut_dir = self.a_droit(e, u, r, Action::BudgetVoter).await?;
        if !peut_resp && !peut_dir {
            return Ok(None);
        }
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let (resp, dir): (i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE etape_attendue = 'responsable'),
                    count(*) FILTER (WHERE etape_attendue = 'direction')
               FROM ent_cg_demande WHERE etablissement_id = $1 AND etat = 'soumise'",
        )
        .bind(e)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (resp, dir) = (
            if peut_resp { resp } else { 0 },
            if peut_dir { dir } else { 0 },
        );
        let lien = "/web/comptabilite/achats";
        let mut l = Vec::new();
        if resp > 0 {
            l.push(ligne(
                format!(
                    "{} à l'étape responsable",
                    pluriel(resp, "demande", "demandes")
                ),
                TonLigne::Neutre,
                lien,
            ));
        }
        if dir > 0 {
            l.push(ligne(
                format!(
                    "{} à l'étape direction",
                    pluriel(dir, "demande", "demandes")
                ),
                TonLigne::Attention,
                lien,
            ));
        }
        Ok(Some(tuile_pilotage(
            "compta.achats",
            "Achats à valider",
            resp + dir,
            ("demande d'achat à valider", "demandes d'achat à valider"),
            "Aucune demande d'achat en attente",
            l,
            "Ouvrir les achats",
            lien,
        )))
    }

    /// Comptabilité : factures fournisseurs bloquées, en litige, ou qui attendent le bon à payer de l'acteur.
    pub(crate) async fn tuile_factures_fournisseurs(&self, e: Uuid, u: Uuid, r: &str) -> Source {
        let valide = self
            .a_droit(e, u, r, Action::FacturesFournisseursValider)
            .await?;
        let dir = self.a_droit(e, u, r, Action::BudgetVoter).await?;
        let gere = self
            .a_droit(e, u, r, Action::FacturesFournisseursGerer)
            .await?;
        if !valide && !dir && !gere {
            return Ok(None);
        }
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let (bloquees, litiges, rapprochees, bap1): (i64, i64, i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE etat = 'bloquee'),
                    count(*) FILTER (WHERE etat = 'litige'),
                    count(*) FILTER (WHERE etat = 'rapprochee'),
                    count(*) FILTER (WHERE etat = 'bon_a_payer_1')
               FROM ent_cg_facture_fournisseur WHERE etablissement_id = $1",
        )
        .bind(e)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let bon_a_payer = (if valide { rapprochees } else { 0 }) + (if dir { bap1 } else { 0 });
        let lien = "/web/comptabilite/factures";
        let mut l = Vec::new();
        if bloquees > 0 {
            l.push(ligne(
                format!(
                    "{} (doublon ou IBAN différent)",
                    pluriel(bloquees, "facture bloquée", "factures bloquées")
                ),
                TonLigne::Alerte,
                lien,
            ));
        }
        if litiges > 0 {
            l.push(ligne(
                pluriel(litiges, "facture en litige", "factures en litige"),
                TonLigne::Attention,
                lien,
            ));
        }
        if bon_a_payer > 0 {
            l.push(ligne(
                format!(
                    "{} votre bon à payer",
                    pluriel(bon_a_payer, "facture attend", "factures attendent")
                ),
                TonLigne::Neutre,
                lien,
            ));
        }
        Ok(Some(tuile_pilotage(
            "compta.factures",
            "Factures fournisseurs",
            bloquees + litiges + bon_a_payer,
            ("facture à traiter", "factures à traiter"),
            "Aucune facture fournisseur à traiter",
            l,
            "Ouvrir les factures",
            lien,
        )))
    }

    /// Paiements fournisseurs : lots de virements soumis qui attendent la validation de l'acteur.
    pub(crate) async fn tuile_lots_paiement(&self, e: Uuid, u: Uuid, r: &str) -> Source {
        if !self
            .a_droit(e, u, r, Action::PaiementsFournisseursValider)
            .await?
        {
            return Ok(None);
        }
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let n: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_cg_lot_paiement WHERE etablissement_id = $1 AND etat = 'a_valider'",
        )
        .bind(e)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(Some(tuile_compteur(
            "paiements.lots",
            "Paiements fournisseurs",
            4,
            n,
            ("lot de paiement à valider", "lots de paiement à valider"),
            "Aucun lot de paiement à valider",
            action("Ouvrir les paiements", "/web/comptabilite/paiements"),
        )))
    }

    /// Paiements des familles : relances proposées à décider et prélèvements rejetés sur les 30 derniers jours.
    pub(crate) async fn tuile_recouvrement(
        &self,
        e: Uuid,
        u: Uuid,
        r: &str,
        jour: NaiveDate,
    ) -> Source {
        if !self.a_droit(e, u, r, Action::FacturationLire).await? {
            return Ok(None);
        }
        let depuis = jour - Duration::days(30);
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let relances: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_fin_relance WHERE etablissement_id = $1 AND statut = 'proposee'",
        )
        .bind(e)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let rejets: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_fin_rejet WHERE etablissement_id = $1 AND traite_le::date >= $2",
        )
        .bind(e)
        .bind(depuis)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let lien = "/web/comptabilite";
        let mut l = Vec::new();
        if relances > 0 {
            l.push(ligne(
                format!(
                    "{} à décider (envoi sur confirmation humaine)",
                    pluriel(relances, "relance proposée", "relances proposées")
                ),
                TonLigne::Attention,
                lien,
            ));
        }
        if rejets > 0 {
            l.push(ligne(
                format!(
                    "{} sur 30 jours",
                    pluriel(rejets, "prélèvement rejeté", "prélèvements rejetés")
                ),
                TonLigne::Alerte,
                lien,
            ));
        }
        Ok(Some(tuile_pilotage(
            "paiements.recouvrement",
            "Paiements des familles",
            relances + rejets,
            ("point de recouvrement", "points de recouvrement"),
            "Rien à relancer, aucun rejet récent",
            l,
            "Ouvrir la comptabilité",
            lien,
        )))
    }

    /// Paie et RH : échéances ouvertes dépassées ou à venir (30 jours) et contestations de variables ouvertes.
    pub(crate) async fn tuile_paie_rh(&self, e: Uuid, u: Uuid, r: &str, jour: NaiveDate) -> Source {
        let echeances = self.a_droit(e, u, r, Action::RhEcheancesLire).await?;
        let contestations = self.a_droit(e, u, r, Action::PaieVariablesGerer).await?
            || self.a_droit(e, u, r, Action::PaieArreter).await?;
        if !echeances && !contestations {
            return Ok(None);
        }
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let (depassees, a_venir): (i64, i64) = if echeances {
            sqlx::query_as(
                "SELECT count(*) FILTER (WHERE date_echeance < $2),
                        count(*) FILTER (WHERE date_echeance >= $2 AND date_echeance <= $3)
                   FROM ent_rh_echeance WHERE etablissement_id = $1 AND etat = 'ouverte'",
            )
            .bind(e)
            .bind(jour)
            .bind(jour + Duration::days(30))
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?
        } else {
            (0, 0)
        };
        let ouvertes: i64 = if contestations {
            sqlx::query_scalar("SELECT count(*) FROM ent_rh_contestation WHERE etablissement_id = $1 AND etat = 'ouverte'")
                .bind(e)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?
        } else {
            0
        };
        tx.commit().await.map_err(db)?;
        let mut l = Vec::new();
        if depassees > 0 {
            l.push(ligne(
                pluriel(depassees, "échéance RH dépassée", "échéances RH dépassées"),
                TonLigne::Alerte,
                "/web/rh/echeances",
            ));
        }
        if a_venir > 0 {
            l.push(ligne(
                format!(
                    "{} dans les 30 jours",
                    pluriel(a_venir, "échéance RH", "échéances RH")
                ),
                TonLigne::Neutre,
                "/web/rh/echeances",
            ));
        }
        if ouvertes > 0 {
            l.push(ligne(
                pluriel(
                    ouvertes,
                    "contestation de variable de paie ouverte",
                    "contestations de variables de paie ouvertes",
                ),
                TonLigne::Attention,
                "/web/paie/variables",
            ));
        }
        let lien = if echeances {
            "/web/rh/echeances"
        } else {
            "/web/paie/variables"
        };
        Ok(Some(tuile_pilotage(
            "paie.suivi",
            "Paie et RH",
            depassees + ouvertes + a_venir,
            ("point de paie et RH", "points de paie et RH"),
            "Aucune échéance ni contestation en attente",
            l,
            "Ouvrir le suivi",
            lien,
        )))
    }

    /// Bâtiment (I-026) : contrôles en retard et proches, en nombre seulement.
    pub(crate) async fn tuile_batiment(
        &self,
        e: Uuid,
        u: Uuid,
        r: &str,
        jour: NaiveDate,
    ) -> Source {
        if !self.a_droit(e, u, r, Action::BatimentLire).await? {
            return Ok(None);
        }
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let (total, retard, proches): (i64, i64, i64) = sqlx::query_as(
            "SELECT count(*), count(*) FILTER (WHERE actif AND prochaine_le < $2),
                    count(*) FILTER (WHERE actif AND prochaine_le >= $2 AND prochaine_le <= $2 + rappel_jours)
               FROM ent_bat_controle WHERE etablissement_id = $1",
        )
        .bind(e)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        // Rien n'est suivi : pas de tuile.
        if total == 0 {
            return Ok(None);
        }
        let lien = "/web/batiment";
        let mut l = Vec::new();
        if retard > 0 {
            l.push(ligne(
                pluriel(retard, "contrôle en retard", "contrôles en retard"),
                TonLigne::Alerte,
                lien,
            ));
        }
        if proches > 0 {
            l.push(ligne(
                pluriel(proches, "contrôle à prévoir", "contrôles à prévoir"),
                TonLigne::Attention,
                lien,
            ));
        }
        Ok(Some(tuile_pilotage(
            "batiment.echeances",
            "Bâtiment",
            retard + proches,
            ("contrôle à suivre", "contrôles à suivre"),
            "Aucun contrôle en retard ni proche",
            l,
            "Voir les échéances",
            lien,
        )))
    }

    /// Bourses : dossiers à instruire (demandés ou en instruction) sur les campagnes non closes.
    pub(crate) async fn tuile_bourses(&self, e: Uuid, u: Uuid, r: &str) -> Source {
        if !self.a_droit(e, u, r, Action::BoursesGerer).await? {
            return Ok(None);
        }
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let (demandes, instruction): (i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE d.statut = 'demande'),
                    count(*) FILTER (WHERE d.statut = 'instruction')
               FROM brs_dossier d
               JOIN brs_campagne c ON c.etablissement_id = d.etablissement_id AND c.id = d.campagne_id
              WHERE d.etablissement_id = $1 AND c.close_le IS NULL",
        )
        .bind(e)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let lien = "/web/bourses";
        let mut l = Vec::new();
        if demandes > 0 {
            l.push(ligne(
                pluriel(
                    demandes,
                    "dossier déposé, à prendre en charge",
                    "dossiers déposés, à prendre en charge",
                ),
                TonLigne::Attention,
                lien,
            ));
        }
        if instruction > 0 {
            l.push(ligne(
                pluriel(
                    instruction,
                    "dossier en instruction",
                    "dossiers en instruction",
                ),
                TonLigne::Neutre,
                lien,
            ));
        }
        Ok(Some(tuile_pilotage(
            "bourses.instruction",
            "Bourses",
            demandes + instruction,
            (
                "dossier de bourse à instruire",
                "dossiers de bourse à instruire",
            ),
            "Aucun dossier de bourse à instruire",
            l,
            "Ouvrir les bourses",
            lien,
        )))
    }

    /// Examens : sessions de l'année qui ne sont pas prêtes et incidents ouverts (tableau de bord EXA-430, calculé).
    pub(crate) async fn tuile_examens(&self, e: Uuid, u: Uuid, r: &str) -> Source {
        let tb = self.examens_tableau_bord_for_actor(e, u, r).await?;
        let a_preparer = tb
            .lignes
            .iter()
            .filter(|x| !x.prete && x.etat != "brouillon")
            .count() as i64;
        let incidents = tb.indicateurs.incidents_ouverts;
        let lien = "/web/examens/tableau-de-bord";
        let mut l = Vec::new();
        if a_preparer > 0 {
            l.push(ligne(
                pluriel(
                    a_preparer,
                    "session planifiée pas prête (épreuve, salle ou responsable manquant)",
                    "sessions planifiées pas prêtes (épreuve, salle ou responsable manquant)",
                ),
                TonLigne::Attention,
                lien,
            ));
        }
        if incidents > 0 {
            l.push(ligne(
                pluriel(
                    incidents,
                    "incident d'examen ouvert",
                    "incidents d'examen ouverts",
                ),
                TonLigne::Alerte,
                lien,
            ));
        }
        Ok(Some(tuile_pilotage(
            "examens.suivi",
            "Examens",
            a_preparer + incidents,
            ("point d'examen à traiter", "points d'examen à traiter"),
            "Examens prêts, aucun incident ouvert",
            l,
            "Ouvrir le tableau de bord",
            lien,
        )))
    }

    /// Post-bac : alertes de suivi des contrats d'apprentissage non traitées (risque de rupture, difficulté).
    pub(crate) async fn tuile_postbac_alertes(&self, e: Uuid, u: Uuid, r: &str) -> Source {
        if !self.a_droit(e, u, r, Action::ApprentissageLivret).await? {
            return Ok(None);
        }
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let (rupture, autres): (i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE nature = 'risque_rupture'),
                    count(*) FILTER (WHERE nature <> 'risque_rupture')
               FROM ent_apprentissage_alerte WHERE etablissement_id = $1 AND traitee_le IS NULL",
        )
        .bind(e)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let lien = "/web/apprentissage";
        let mut l = Vec::new();
        if rupture > 0 {
            l.push(ligne(
                pluriel(
                    rupture,
                    "risque de rupture de contrat",
                    "risques de rupture de contrat",
                ),
                TonLigne::Alerte,
                lien,
            ));
        }
        if autres > 0 {
            l.push(ligne(
                pluriel(autres, "difficulté signalée", "difficultés signalées"),
                TonLigne::Attention,
                lien,
            ));
        }
        Ok(Some(tuile_pilotage(
            "postbac.alertes",
            "Apprentissage et post-bac",
            rupture + autres,
            ("alerte de suivi à traiter", "alertes de suivi à traiter"),
            "Aucune alerte de suivi ouverte",
            l,
            "Ouvrir le suivi",
            lien,
        )))
    }
}
