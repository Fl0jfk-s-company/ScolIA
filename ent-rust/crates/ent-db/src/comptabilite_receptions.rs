//! Socle 48 (comptabilité), compléments **CG4** : **colis** reçus à l'accueil (réception en deux temps et colis non identifié),
//! alerte de **facture attendue non reçue** sur les contrats, suivi du livré non facturé, **marché de denrées** (produits,
//! mercuriale, commande du jour) (migration 8143).
//!
//! La commande de denrées est une commande ordinaire (engagement, réception avec écarts, facture, factures non parvenues) dont les
//! prix viennent de la mercuriale à la date de livraison. La facture récapitulative se contrôle au livré non facturé. Un colis
//! reconnu passe « contrôlé » dès que la réception de sa commande est saisie.

use crate::comptabilite::{entite_id, geste};
use crate::comptabilite_demandes::introuvable;
use crate::comptabilite_fournisseurs::jour_paris_db;
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite_achats::*;
use sqlx::PgConnection;
use uuid::Uuid;

async fn colis(conn: &mut PgConnection, etab: Uuid) -> Result<Vec<ColisDto>, EntDbError> {
    let r: Vec<(Uuid, String, Option<String>, Option<Uuid>, Option<String>, String, DateTime<Utc>)> = sqlx::query_as(
        "SELECT p.id, p.description, p.transporteur, p.commande_id, c.numero, p.etat, p.recu_le FROM ent_cg_colis p \
           LEFT JOIN ent_cg_commande c ON c.etablissement_id = p.etablissement_id AND c.id = p.commande_id \
          WHERE p.etablissement_id = $1 AND p.etat IN ('a_identifier', 'a_controler') ORDER BY p.recu_le LIMIT 500",
    )
    .bind(etab)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(r.into_iter()
        .map(
            |(id, description, transporteur, commande_id, commande_numero, etat, recu_le)| {
                ColisDto {
                    id,
                    description,
                    transporteur,
                    commande_id,
                    commande_numero,
                    etat,
                    recu_le,
                }
            },
        )
        .collect())
}

/// Échéances de contrat passées de plus du délai réglé, sans facture reçue sur leur commande.
async fn factures_attendues(
    conn: &mut PgConnection,
    etab: Uuid,
    aujourd_hui: NaiveDate,
    jours: i32,
) -> Result<Vec<FactureAttendueDto>, EntDbError> {
    let limite = aujourd_hui - chrono::Days::new(u64::try_from(jours).unwrap_or(0));
    let r: Vec<(String, String, String, NaiveDate, i64)> = sqlx::query_as(
        "SELECT k.numero, k.objet, fo.raison_sociale, e.date_echeance, e.montant_ht_centimes FROM ent_cg_contrat_echeance e \
           JOIN ent_cg_contrat k ON k.etablissement_id = e.etablissement_id AND k.id = e.contrat_id \
           JOIN ent_cg_fournisseur fo ON fo.etablissement_id = k.etablissement_id AND fo.id = k.fournisseur_id \
          WHERE e.etablissement_id = $1 AND e.etat <> 'annulee' AND k.etat = 'actif' AND e.date_echeance <= $2 \
            AND NOT EXISTS (SELECT 1 FROM ent_cg_commande_ligne l \
                  JOIN ent_cg_facture_fournisseur_ligne fl ON fl.etablissement_id = l.etablissement_id AND fl.commande_ligne_id = l.id \
                  JOIN ent_cg_facture_fournisseur f ON f.etablissement_id = fl.etablissement_id AND f.id = fl.facture_id AND f.etat <> 'annulee' \
                 WHERE l.etablissement_id = e.etablissement_id AND l.commande_id = e.commande_id) \
          ORDER BY e.date_echeance LIMIT 500",
    )
    .bind(etab)
    .bind(limite)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(r.into_iter()
        .map(
            |(contrat_numero, objet, fournisseur, date_echeance, montant_ht_centimes)| {
                FactureAttendueDto {
                    contrat_numero,
                    objet,
                    fournisseur,
                    date_echeance,
                    montant_ht_centimes,
                }
            },
        )
        .collect())
}

async fn a_facturer(conn: &mut PgConnection, etab: Uuid) -> Result<Vec<AFacturerDto>, EntDbError> {
    let r: Vec<(Uuid, String, i64, i64)> = sqlx::query_as(
        "WITH facture AS (SELECT fl.commande_ligne_id AS id, sum(fl.quantite)::BIGINT AS q FROM ent_cg_facture_fournisseur_ligne fl \
              JOIN ent_cg_facture_fournisseur f ON f.etablissement_id = fl.etablissement_id AND f.id = fl.facture_id \
             WHERE fl.etablissement_id = $1 AND fl.commande_ligne_id IS NOT NULL AND f.nature = 'facture' AND f.etat <> 'annulee' GROUP BY 1) \
         SELECT fo.id, fo.raison_sociale, count(DISTINCT c.id)::BIGINT, \
                sum(round(LEAST(GREATEST(l.quantite_conforme - COALESCE(facture.q, 0), 0), l.quantite)::NUMERIC * (l.total_ht_centimes + l.total_tva_centimes) / l.quantite))::BIGINT \
           FROM ent_cg_commande_ligne l \
           JOIN ent_cg_commande c ON c.etablissement_id = l.etablissement_id AND c.id = l.commande_id AND c.etat <> 'annulee' \
           JOIN ent_cg_fournisseur fo ON fo.etablissement_id = c.etablissement_id AND fo.id = c.fournisseur_id \
           LEFT JOIN facture ON facture.id = l.id \
          WHERE l.etablissement_id = $1 AND l.quantite_conforme > COALESCE(facture.q, 0) \
          GROUP BY fo.id, fo.raison_sociale ORDER BY fo.raison_sociale LIMIT 500",
    )
    .bind(etab)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(r.into_iter()
        .map(
            |(fournisseur_id, fournisseur, nb_commandes, montant_ttc_centimes)| AFacturerDto {
                fournisseur_id,
                fournisseur,
                nb_commandes,
                montant_ttc_centimes,
            },
        )
        .collect())
}

async fn suivi(
    conn: &mut PgConnection,
    etab: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<SuiviReceptionsDto, EntDbError> {
    let jours: i32 = sqlx::query_scalar(
        "SELECT facture_attendue_jours FROM ent_cg_entite WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(|| refus("entité comptable absente"))?;
    let aujourd_hui = jour_paris_db(conn, maintenant).await?;
    Ok(SuiviReceptionsDto {
        colis: colis(conn, etab).await?,
        factures_attendues: factures_attendues(conn, etab, aujourd_hui, jours).await?,
        a_facturer: a_facturer(conn, etab).await?,
        facture_attendue_jours: jours,
    })
}

/// La commande existe et attend encore une livraison.
async fn commande_ouverte(
    conn: &mut PgConnection,
    etab: Uuid,
    commande: Uuid,
) -> Result<(), EntDbError> {
    let etat: Option<String> = sqlx::query_scalar(
        "SELECT etat FROM ent_cg_commande WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(commande)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    match etat.as_deref() {
        None => Err(introuvable()),
        Some("emise" | "partielle") => Ok(()),
        Some(_) => Err(conflit("cette commande n'attend plus de livraison")),
    }
}

/// Marque contrôlés les colis d'une commande dont la réception vient d'être saisie.
pub(crate) async fn colis_controles(
    conn: &mut PgConnection,
    etab: Uuid,
    commande: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query("UPDATE ent_cg_colis SET etat = 'controle', clos_le = $3 WHERE etablissement_id = $1 AND commande_id = $2 AND etat = 'a_controler'")
        .bind(etab)
        .bind(commande)
        .bind(maintenant)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

impl PgEnt {
    /// Suivi des colis, des factures attendues et du livré non facturé (droit d'achats de réception ou de commande).
    pub async fn cg_suivi_receptions_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<SuiviReceptionsDto, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::AchatsReceptionner,
                Action::AchatsCommander,
                Action::ComptabiliteLire,
            ],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = suivi(&mut tx, etab, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(s)
    }

    /// Enregistre un colis à son arrivée (`achats.receptionner`), reconnu ou non.
    pub async fn cg_recevoir_colis_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &RecevoirColisBody,
        maintenant: DateTime<Utc>,
    ) -> Result<SuiviReceptionsDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::AchatsReceptionner])
            .await?;
        let description = b.description.trim();
        let transporteur = b
            .transporteur
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if description.is_empty()
            || description.chars().count() > 300
            || transporteur.is_some_and(|t| t.chars().count() > 120)
        {
            return Err(refus(
                "description de 1 à 300 caractères, transporteur de 120 au plus",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        if let Some(c) = b.commande_id {
            commande_ouverte(&mut tx, etab, c).await?;
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_colis (id, etablissement_id, entite_id, transporteur, description, commande_id, etat, recu_par_user_id, recu_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(transporteur)
        .bind(description)
        .bind(b.commande_id)
        .bind(if b.commande_id.is_some() { "a_controler" } else { "a_identifier" })
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "colis_recu",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let s = suivi(&mut tx, etab, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(s)
    }

    /// Identifie un colis (rattachement à une commande) ou le retourne.
    pub async fn cg_traiter_colis_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &TraiterColisBody,
        maintenant: DateTime<Utc>,
    ) -> Result<SuiviReceptionsDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::AchatsReceptionner])
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: Option<String> = sqlx::query_scalar(
            "SELECT etat FROM ent_cg_colis WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if !matches!(
            etat.ok_or_else(introuvable)?.as_str(),
            "a_identifier" | "a_controler"
        ) {
            return Err(conflit("colis déjà traité"));
        }
        match b.commande_id {
            Some(c) => {
                commande_ouverte(&mut tx, etab, c).await?;
                sqlx::query("UPDATE ent_cg_colis SET commande_id = $3, etat = 'a_controler' WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .bind(c)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
            None => {
                sqlx::query("UPDATE ent_cg_colis SET etat = 'retourne', clos_le = $3 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .bind(maintenant)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
        }
        geste(
            &mut tx,
            etab,
            actor,
            "colis_traite",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let s = suivi(&mut tx, etab, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(s)
    }

    pub async fn cg_regler_receptions_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ReglerReceptionsBody,
        maintenant: DateTime<Utc>,
    ) -> Result<SuiviReceptionsDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        if !(1..=180).contains(&b.facture_attendue_jours) {
            return Err(refus("délai d'alerte de 1 à 180 jours"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        sqlx::query("UPDATE ent_cg_entite SET facture_attendue_jours = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(entite)
            .bind(b.facture_attendue_jours)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "reglages_reception",
            None,
            None,
            maintenant,
        )
        .await?;
        let s = suivi(&mut tx, etab, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(s)
    }

    /// Les produits du marché de denrées avec leur prix du jour.
    pub async fn cg_denrees_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<DenreeDto>, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::AchatsCommander,
                Action::AchatsReceptionner,
                Action::ComptabiliteLire,
            ],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        let r: Vec<(Uuid, Uuid, String, String, String, String, Option<i64>, Option<i32>)> = sqlx::query_as(
            "SELECT p.id, p.fournisseur_id, fo.raison_sociale, p.libelle, p.unite, p.compte_numero, x.pu_ht_centimes, x.tva_bp \
               FROM ent_cg_denree_produit p \
               JOIN ent_cg_fournisseur fo ON fo.etablissement_id = p.etablissement_id AND fo.id = p.fournisseur_id \
               LEFT JOIN LATERAL (SELECT pu_ht_centimes, tva_bp FROM ent_cg_denree_prix \
                      WHERE etablissement_id = p.etablissement_id AND produit_id = p.id AND du <= $2 ORDER BY du DESC LIMIT 1) x ON TRUE \
              WHERE p.etablissement_id = $1 AND p.actif ORDER BY fo.raison_sociale, p.libelle LIMIT 2000",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(r.into_iter()
            .map(
                |(
                    id,
                    fournisseur_id,
                    fournisseur,
                    libelle,
                    unite,
                    compte_numero,
                    pu_ht_centimes,
                    tva_bp,
                )| DenreeDto {
                    id,
                    fournisseur_id,
                    fournisseur,
                    libelle,
                    unite,
                    compte_numero,
                    pu_ht_centimes,
                    tva_bp,
                },
            )
            .collect())
    }

    pub async fn cg_creer_denree_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerDenreeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::AchatsCommander])
            .await?;
        let (libelle, unite, compte) = (b.libelle.trim(), b.unite.trim(), b.compte_numero.trim());
        if libelle.is_empty()
            || libelle.chars().count() > 160
            || unite.is_empty()
            || unite.chars().count() > 30
        {
            return Err(refus(
                "libellé (160 caractères au plus) et unité (30 au plus) obligatoires",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let compte_ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cg_compte WHERE etablissement_id = $1 AND entite_id = $2 AND numero = $3 AND actif AND classe = 6)",
        )
        .bind(etab)
        .bind(entite)
        .bind(compte)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !compte_ok {
            return Err(refus("un compte de charge actif du plan"));
        }
        let id = Uuid::new_v4();
        let cree: Option<Uuid> = sqlx::query_scalar(
            "INSERT INTO ent_cg_denree_produit (id, etablissement_id, entite_id, fournisseur_id, libelle, unite, compte_numero, cree_le) \
             SELECT $1,$2,$3,fo.id,$5,$6,$7,$8 FROM ent_cg_fournisseur fo WHERE fo.etablissement_id = $2 AND fo.id = $4 \
             ON CONFLICT (etablissement_id, fournisseur_id, libelle) DO NOTHING RETURNING id",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(b.fournisseur_id)
        .bind(libelle)
        .bind(unite)
        .bind(compte)
        .bind(maintenant)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let id =
            cree.ok_or_else(|| conflit("fournisseur inconnu, ou produit déjà au catalogue"))?;
        geste(
            &mut tx,
            etab,
            actor,
            "denree_produit",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Ajoute un prix à la mercuriale, applicable à partir de sa date.
    pub async fn cg_prix_denree_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        produit: Uuid,
        b: &PrixDenreeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::AchatsCommander])
            .await?;
        if !(1..=100_000_000).contains(&b.pu_ht_centimes) || !(0..=3000).contains(&b.tva_bp) {
            return Err(refus("prix positif et taux de TVA entre 0 et 30 %"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "INSERT INTO ent_cg_denree_prix (etablissement_id, produit_id, du, pu_ht_centimes, tva_bp, saisi_par_user_id, saisi_le) \
             SELECT $1,p.id,$3,$4,$5,$6,$7 FROM ent_cg_denree_produit p WHERE p.etablissement_id = $1 AND p.id = $2 \
             ON CONFLICT DO NOTHING",
        )
        .bind(etab)
        .bind(produit)
        .bind(b.du)
        .bind(b.pu_ht_centimes)
        .bind(b.tva_bp)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit(
                "produit inconnu, ou un prix existe déjà à cette date",
            ));
        }
        geste(
            &mut tx,
            etab,
            actor,
            "denree_prix",
            Some(produit),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Passe la commande de denrées : prix de la mercuriale à la date de livraison, puis commande ordinaire.
    pub async fn cg_commander_denrees_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CommanderDenreesBody,
        maintenant: DateTime<Utc>,
    ) -> Result<CommandeDetailDto, EntDbError> {
        self.cg_exiger_un(etab, actor, role, &[Action::AchatsCommander])
            .await?;
        if b.lignes.is_empty()
            || b.lignes.len() > 300
            || b.lignes
                .iter()
                .any(|l| !(1..=100_000).contains(&l.quantite))
        {
            return Err(refus("de 1 à 300 lignes, quantités positives"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut lignes = Vec::new();
        for l in &b.lignes {
            let r: Option<(String, String, String, Option<i64>, Option<i32>)> = sqlx::query_as(
                "SELECT p.libelle, p.unite, p.compte_numero, x.pu_ht_centimes, x.tva_bp FROM ent_cg_denree_produit p \
                   LEFT JOIN LATERAL (SELECT pu_ht_centimes, tva_bp FROM ent_cg_denree_prix \
                          WHERE etablissement_id = p.etablissement_id AND produit_id = p.id AND du <= $4 ORDER BY du DESC LIMIT 1) x ON TRUE \
                  WHERE p.etablissement_id = $1 AND p.id = $2 AND p.fournisseur_id = $3 AND p.actif",
            )
            .bind(etab)
            .bind(l.produit_id)
            .bind(b.fournisseur_id)
            .bind(b.date_livraison)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let (libelle, unite, compte, pu, tva) =
                r.ok_or_else(|| refus("produit inconnu chez ce fournisseur"))?;
            let (Some(pu), Some(tva)) = (pu, tva) else {
                return Err(conflit(
                    "un produit n'a pas de prix à la date de livraison : compléter la mercuriale",
                ));
            };
            lignes.push(LigneDemandeBody {
                designation: Some(libelle),
                quantite: l.quantite,
                unite: Some(unite),
                pu_ht_centimes: Some(pu),
                tva_bp: Some(tva),
                compte_numero: Some(compte),
                categorie_code: None,
                article_code: None,
            });
        }
        tx.commit().await.map_err(db)?;
        let jour = b.date_livraison.format("%d/%m/%Y");
        self.cg_creer_commande_a(
            etab,
            actor,
            role,
            &CreerCommandeBody {
                demande_ids: Vec::new(),
                fournisseur_id: Some(b.fournisseur_id),
                objet: Some(format!("Denrées, livraison du {jour}")),
                motif_sans_demande: Some("Commande de denrées à la mercuriale".into()),
                lignes,
                date_livraison_prevue: Some(b.date_livraison),
                lieu_livraison: None,
            },
            maintenant,
        )
        .await
    }
}
