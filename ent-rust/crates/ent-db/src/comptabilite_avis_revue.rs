//! Socle 48 (comptabilité), lots CG7a et CG7b (compléments, migration 8127) : réglages des paiements, **avis à tous les valideurs** à
//! chaque validation de lot (CGA-329), **avis de paiement** au fournisseur (CGA-324), **revue mensuelle a posteriori** d'une structure
//! réduite (CGA-305) et **montant d'origine** d'une dépense en devise (CGA-320, R-CG52).

use crate::accueil_public::{mettre_en_file, Message};
use crate::comptabilite::{entite_id, geste};
use crate::comptabilite_fournisseurs::jour_paris_db;
use crate::internat_nuit::{conflit, db, refus};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Months, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::comptabilite_complements::*;
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

/// Réglages en vigueur (défauts : structure ordinaire, avis envoyés, 24 heures avant le suppléant).
pub(crate) async fn reglage(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
) -> Result<PaiementReglageDto, EntDbError> {
    let l: Option<(bool, bool, i32)> = sqlx::query_as(
        "SELECT structure_reduite, avis_paiement, delai_suppleance_heures FROM ent_cg_paiement_reglage \
          WHERE etablissement_id = $1 AND entite_id = $2",
    )
    .bind(etab)
    .bind(entite)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    let (structure_reduite, avis_paiement, delai_suppleance_heures) =
        l.unwrap_or((false, true, 24));
    Ok(PaiementReglageDto {
        structure_reduite,
        avis_paiement,
        delai_suppleance_heures,
    })
}

fn euros(centimes: i64) -> String {
    format!("{},{:02} €", centimes / 100, centimes % 100)
}

impl PgEnt {
    pub async fn cg_paiement_reglage_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<PaiementReglageDto, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::ComptabiliteLire,
                Action::ComptabiliteParametrer,
                Action::PaiementsFournisseursPreparer,
                Action::PaiementsFournisseursValider,
            ],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let out = reglage(&mut tx, etab, entite).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    pub async fn cg_modifier_paiement_reglage_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ModifierPaiementReglageBody,
        maintenant: DateTime<Utc>,
    ) -> Result<PaiementReglageDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        if b.delai_suppleance_heures
            .is_some_and(|d| !(1..=720).contains(&d))
        {
            return Err(refus("délai avant le suppléant : de 1 à 720 heures"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let avant = reglage(&mut tx, etab, entite).await?;
        sqlx::query(
            "INSERT INTO ent_cg_paiement_reglage (etablissement_id, entite_id, structure_reduite, avis_paiement, delai_suppleance_heures, \
                maj_par_user_id, maj_le) VALUES ($1, $2, $3, $4, $5, $6, $7) \
             ON CONFLICT (etablissement_id, entite_id) DO UPDATE SET structure_reduite = EXCLUDED.structure_reduite, \
                avis_paiement = EXCLUDED.avis_paiement, delai_suppleance_heures = EXCLUDED.delai_suppleance_heures, \
                maj_par_user_id = EXCLUDED.maj_par_user_id, maj_le = EXCLUDED.maj_le",
        )
        .bind(etab)
        .bind(entite)
        .bind(b.structure_reduite.unwrap_or(avant.structure_reduite))
        .bind(b.avis_paiement.unwrap_or(avant.avis_paiement))
        .bind(b.delai_suppleance_heures.unwrap_or(avant.delai_suppleance_heures))
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "paiement_reglage_modifie",
            None,
            None,
            maintenant,
        )
        .await?;
        let out = reglage(&mut tx, etab, entite).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// CGA-329 : tous ceux qui valident des paiements apprennent chaque validation d'un lot. Dans la transaction de la validation.
    pub(crate) async fn cg_avis_validation_lot(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        lot: Uuid,
        seconde: bool,
    ) -> Result<(), EntDbError> {
        let mut comptes = self
            .porteurs_du_droit_conn(conn, etab, Action::PaiementsFournisseursValider)
            .await?;
        comptes.extend(
            self.porteurs_du_droit_conn(conn, etab, Action::BudgetVoter)
                .await?,
        );
        let avis = Avis {
            etablissement_id: etab,
            kind: "compta.lot_valide",
            titre: "Lot de paiement validé",
            corps: "Un lot de paiement fournisseur vient d'être validé. Si ce n'est pas attendu, prévenez la direction.",
            eleve_id: None,
            objet_id: lot,
            cle: format!("compta:lot:{lot}:valide:{seconde}"),
        };
        notifier_comptes(conn, &avis, &comptes).await?;
        Ok(())
    }

    /// CGA-324 : à la remise d'un lot, chaque fournisseur à l'adresse connue reçoit un avis (sans IBAN). Réglable (S-4827).
    pub(crate) async fn cg_avis_paiement_conn(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        entite: Uuid,
        lot: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        if !reglage(conn, etab, entite).await?.avis_paiement {
            return Ok(());
        }
        let emetteur: String = sqlx::query_scalar(
            "SELECT raison_sociale FROM ent_cg_entite WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(entite)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        let lignes: Vec<(Uuid, Option<String>, i64, String)> = sqlx::query_as(
            "SELECT f.id, f.courriel, sum(g.montant_centimes)::BIGINT, string_agg(x.reference_fournisseur, ', ' ORDER BY g.rang) \
               FROM ent_cg_lot_paiement_ligne g \
               JOIN ent_cg_fournisseur f ON f.etablissement_id = g.etablissement_id AND f.id = g.fournisseur_id \
               JOIN ent_cg_facture_fournisseur x ON x.etablissement_id = g.etablissement_id AND x.id = g.facture_id \
              WHERE g.etablissement_id = $1 AND g.lot_id = $2 GROUP BY f.id, f.courriel",
        )
        .bind(etab)
        .bind(lot)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        for (fournisseur, courriel, montant, references) in lignes {
            if let Some(adresse) = courriel.as_deref() {
                let corps = format!(
                    "Bonjour,\n\nUn virement de {} à votre ordre a été remis à notre banque, pour les factures suivantes : {references}.\n\n\
                     Cet avis ne contient aucune coordonnée bancaire ; nous n'en demandons jamais par courriel.\n\n{emetteur}",
                    euros(montant)
                );
                mettre_en_file(
                    conn,
                    etab,
                    Message {
                        destinataire: adresse,
                        sujet: "Avis de paiement",
                        corps,
                        ics: None,
                    },
                )
                .await?;
            }
            sqlx::query(
                "INSERT INTO ent_cg_avis_paiement (id, etablissement_id, lot_id, fournisseur_id, montant_centimes, envoye, cree_le) \
                 VALUES ($1, $2, $3, $4, $5, $6, $7) ON CONFLICT (etablissement_id, lot_id, fournisseur_id) DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(lot)
            .bind(fournisseur)
            .bind(montant)
            .bind(courriel.is_some())
            .bind(maintenant)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        }
        Ok(())
    }

    // ───────────────────────── Revue mensuelle ─────────────────────────

    /// Lots remis dans le mois, et la signature de la revue s'il y en a une.
    pub async fn cg_revue_mensuelle_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mois: NaiveDate,
    ) -> Result<RevueMensuelleDto, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[Action::ComptabiliteLire, Action::BudgetVoter],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let out = revue(&mut tx, etab, entite, mois).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Signe la liste d'un mois terminé (`budget.voter`, réauthentification) : jamais par qui a préparé l'un des lots.
    pub async fn cg_signer_revue_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &SignerRevueBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RevueMensuelleDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::BudgetVoter)
            .await?;
        self.verifier_mot_de_passe_actuel(etab, actor, &b.mot_de_passe)
            .await?;
        let observations = b
            .observations
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        if observations.is_some_and(|o| o.chars().count() > 1000) {
            return Err(refus("observations : 1000 caractères au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let r = revue(&mut tx, etab, entite, b.mois).await?;
        if r.signee_le.is_some() {
            return Err(conflit("la revue de ce mois est déjà signée"));
        }
        let aujourdhui = jour_paris_db(&mut tx, maintenant).await?;
        if r.mois
            .checked_add_months(Months::new(1))
            .is_none_or(|fin| fin > aujourdhui)
        {
            return Err(refus("la revue se signe une fois le mois terminé"));
        }
        let preparateurs: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT prepare_par_user_id FROM ent_cg_lot_paiement WHERE etablissement_id = $1 AND entite_id = $2 AND etat = 'remis' \
                AND date_trunc('month', remis_le AT TIME ZONE 'Europe/Paris')::date = $3",
        )
        .bind(etab)
        .bind(entite)
        .bind(r.mois)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for p in preparateurs {
            if crate::individu::meme_individu(&mut tx, etab, p, actor).await? {
                return Err(conflit("la revue est signée par une autre personne que celle qui a préparé les lots (R-CG23)"));
            }
        }
        let mut h = Sha256::new();
        for l in &r.lots {
            h.update(
                format!(
                    "{}|{}|{}\n",
                    l.numero,
                    l.total_centimes,
                    l.remis_le.timestamp_micros()
                )
                .as_bytes(),
            );
        }
        let empreinte: String = h.finalize().iter().map(|o| format!("{o:02x}")).collect();
        sqlx::query(
            "INSERT INTO ent_cg_revue_mensuelle (id, etablissement_id, entite_id, mois, nb_lots, total_centimes, empreinte, observations, \
                signee_par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(entite)
        .bind(r.mois)
        .bind(i32::try_from(r.lots.len()).unwrap_or(i32::MAX))
        .bind(r.total_centimes)
        .bind(empreinte)
        .bind(observations)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "revue_mensuelle_signee",
            None,
            Some(&r.mois.to_string()),
            maintenant,
        )
        .await?;
        let out = revue(&mut tx, etab, entite, r.mois).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    // ───────────────────────── Devises ─────────────────────────

    /// Dépenses et avances récentes. Qui saisit en comptabilité voit tout ; un régisseur voit sa régie (jamais les notes de frais).
    pub async fn cg_objets_devise_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ObjetDeviseDto>, EntDbError> {
        let tout = self
            .a_action_etablissement(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let out = objets_devise(&mut tx, etab, actor, tout, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Note le montant d'origine d'une dépense : le montant en euros reste celui de la pièce (le relevé), le taux s'en déduit. Aucune
    /// écriture n'est créée.
    pub async fn cg_saisir_devise_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &SaisirDeviseBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ObjetDeviseDto, EntDbError> {
        let tout = self
            .a_action_etablissement(etab, actor, role, Action::ComptabiliteSaisir)
            .await?;
        let devise = b.devise.trim().to_uppercase();
        if devise.len() != 3 || !devise.chars().all(|c| c.is_ascii_uppercase()) || devise == "EUR" {
            return Err(refus("devise : code de trois lettres, autre que EUR"));
        }
        if b.montant_origine_centimes <= 0 || b.montant_origine_centimes > 100_000_000_000_000 {
            return Err(refus("montant d'origine strictement positif"));
        }
        let source = b.source_taux.trim();
        if source.is_empty() || source.chars().count() > 120 {
            return Err(refus("source du taux : 1 à 120 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let objet = objets_devise(
            &mut tx,
            etab,
            actor,
            tout,
            Some((&b.objet_type, b.objet_id)),
        )
        .await?
        .pop()
        .ok_or(EntDbError::Forbidden)?;
        let taux = (i128::from(objet.montant_eur_centimes) * 1_000_000
            + i128::from(b.montant_origine_centimes) / 2)
            / i128::from(b.montant_origine_centimes);
        let taux = i64::try_from(taux)
            .ok()
            .filter(|t| *t > 0)
            .ok_or_else(|| refus("montants incohérents : taux impossible"))?;
        sqlx::query(
            "INSERT INTO ent_cg_montant_devise (id, etablissement_id, objet_type, objet_id, devise, montant_origine_centimes, \
                montant_eur_centimes, taux_millionieme, source_taux, saisi_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11) \
             ON CONFLICT (etablissement_id, objet_type, objet_id) DO UPDATE SET devise = EXCLUDED.devise, \
                montant_origine_centimes = EXCLUDED.montant_origine_centimes, montant_eur_centimes = EXCLUDED.montant_eur_centimes, \
                taux_millionieme = EXCLUDED.taux_millionieme, source_taux = EXCLUDED.source_taux, \
                saisi_par_user_id = EXCLUDED.saisi_par_user_id, cree_le = EXCLUDED.cree_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(&b.objet_type)
        .bind(b.objet_id)
        .bind(&devise)
        .bind(b.montant_origine_centimes)
        .bind(objet.montant_eur_centimes)
        .bind(taux)
        .bind(source)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "montant_devise_saisi",
            Some(b.objet_id),
            Some(&devise),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ObjetDeviseDto {
            devise: Some(devise),
            montant_origine_centimes: Some(b.montant_origine_centimes),
            taux_millionieme: Some(taux),
            ..objet
        })
    }
}

async fn revue(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    mois: NaiveDate,
) -> Result<RevueMensuelleDto, EntDbError> {
    let mois = mois.with_day(1).unwrap_or(mois);
    let lots: Vec<(String, i64, DateTime<Utc>, bool)> = sqlx::query_as(
        "SELECT numero, total_centimes, remis_le, double_validation FROM ent_cg_lot_paiement \
          WHERE etablissement_id = $1 AND entite_id = $2 AND etat = 'remis' \
            AND date_trunc('month', remis_le AT TIME ZONE 'Europe/Paris')::date = $3 ORDER BY remis_le, numero",
    )
    .bind(etab)
    .bind(entite)
    .bind(mois)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let signature: Option<(DateTime<Utc>, Option<String>)> = sqlx::query_as(
        "SELECT cree_le, observations FROM ent_cg_revue_mensuelle WHERE etablissement_id = $1 AND entite_id = $2 AND mois = $3",
    )
    .bind(etab)
    .bind(entite)
    .bind(mois)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(RevueMensuelleDto {
        mois,
        total_centimes: lots.iter().map(|l| l.1).sum(),
        lots: lots
            .into_iter()
            .map(
                |(numero, total_centimes, remis_le, double_validation)| LotRevueDto {
                    numero,
                    total_centimes,
                    remis_le,
                    double_validation,
                },
            )
            .collect(),
        signee_le: signature.as_ref().map(|s| s.0),
        observations: signature.and_then(|s| s.1),
    })
}

type LigneObjet = (
    String,
    Uuid,
    String,
    NaiveDate,
    i64,
    Option<String>,
    Option<i64>,
    Option<i64>,
);

async fn objets_devise(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    tout: bool,
    seul: Option<(&str, Uuid)>,
) -> Result<Vec<ObjetDeviseDto>, EntDbError> {
    let l: Vec<LigneObjet> = sqlx::query_as(
        "SELECT o.objet_type, o.objet_id, o.libelle, o.jour, o.montant, d.devise, d.montant_origine_centimes, d.taux_millionieme FROM ( \
            SELECT 'regie_depense'::text AS objet_type, x.id AS objet_id, x.numero || ' · ' || x.libelle AS libelle, x.date_depense AS jour, \
                   x.montant_centimes AS montant \
              FROM ent_cg_regie_depense x JOIN ent_cg_regie r ON r.etablissement_id = x.etablissement_id AND r.id = x.regie_id \
             WHERE x.etablissement_id = $1 AND x.etat NOT IN ('refusee', 'annulee') AND ($3 OR r.regisseur_user_id = $2) \
            UNION ALL \
            SELECT 'regie_avance', m.id, r.libelle || ' · avance', m.date_mouvement, m.montant_centimes \
              FROM ent_cg_regie_mouvement m JOIN ent_cg_regie r ON r.etablissement_id = m.etablissement_id AND r.id = m.regie_id \
             WHERE m.etablissement_id = $1 AND m.nature <> 'restitution' AND ($3 OR r.regisseur_user_id = $2) \
            UNION ALL \
            SELECT 'note_frais_ligne', g.id, n.numero || ' · ' || g.libelle, g.date_depense, g.montant_ttc_centimes \
              FROM ent_cg_note_frais_ligne g JOIN ent_cg_note_frais n ON n.etablissement_id = g.etablissement_id AND n.id = g.note_id \
             WHERE g.etablissement_id = $1 AND n.etat NOT IN ('refusee', 'annulee') AND $3 \
         ) o LEFT JOIN ent_cg_montant_devise d ON d.etablissement_id = $1 AND d.objet_type = o.objet_type AND d.objet_id = o.objet_id \
          WHERE ($4::text IS NULL OR (o.objet_type = $4 AND o.objet_id = $5)) ORDER BY o.jour DESC, o.libelle LIMIT 200",
    )
    .bind(etab)
    .bind(actor)
    .bind(tout)
    .bind(seul.map(|s| s.0))
    .bind(seul.map(|s| s.1))
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|r| ObjetDeviseDto {
            objet_type: r.0,
            objet_id: r.1,
            libelle: r.2,
            jour: r.3,
            montant_eur_centimes: r.4,
            devise: r.5,
            montant_origine_centimes: r.6,
            taux_millionieme: r.7,
        })
        .collect())
}
