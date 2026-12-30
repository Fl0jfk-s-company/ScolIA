//! Paiements, lot P1b : enveloppes de l'accueil (`25_PAIEMENTS.md` §8, §15.5 ; PAY-156, PAY-157 ; CF-62 ; R-P18 ;
//! migrations 5501, 6995 et 6996).
//!
//! | Commande / lecture                              | Effet                                                              |
//! |-------------------------------------------------|--------------------------------------------------------------------|
//! | `recevoir_enveloppe_for_actor` (PAY-156)        | enveloppe « à remettre », numéro de reçu d'accueil, montant déclaré |
//! | `receptionner_enveloppe_for_actor` (PAY-157)    | la comptabilité compte ; un écart exige un motif et lève une alerte |
//! | `annuler_enveloppe_for_actor`                   | erreur d'accueil : annulation motivée d'une enveloppe à remettre    |
//! | `enveloppes_for_actor`                          | file des enveloppes (à remettre d'abord)                            |
//!
//! Droits : l'accueil et le secrétariat reçoivent (`facturation.guichet`) ; la réception, l'annulation et la liste
//! complète sont réservées à `facturation.gerer` / `facturation.lire`. Les droits `paiements.recevoir` et
//! `paiements.encaisser` du catalogue D-017 viendront avec le lot de droits.
//!
//! Garanties : espèces ≤ 1 000 € (R-P18) ; un numéro de reçu continu par établissement ; une enveloppe ne change
//! qu'une fois et ne se supprime jamais ; **aucun règlement n'est créé ici** (la comptabilité saisit ensuite le
//! règlement imputé, puis le relie à l'enveloppe : `rattacher_enveloppe_reglement_for_actor`) ; l'événement d'écart ne porte aucun montant.

use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::paiements_caisse::*;
use serde_json::json;
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{conflit, db, introuvable, invalide, prochain_numero, publier_finance};
use crate::outbox::Causalite;
use crate::paiements_caisse::PLAFOND_ESPECES_CENTIMES;
use crate::service::{EntDbError, PgEnt};

#[derive(sqlx::FromRow)]
struct Ligne {
    id: Uuid,
    moyen: String,
    montant_declare_centimes: i64,
    numero_recu: i32,
    compte_id: Option<Uuid>,
    depose_par: Option<String>,
    statut: String,
    recue_le: chrono::DateTime<chrono::Utc>,
    montant_compte_centimes: Option<i64>,
    motif_ecart: Option<String>,
    reglement_id: Option<Uuid>,
}

impl From<Ligne> for EnveloppeDto {
    fn from(l: Ligne) -> Self {
        Self {
            id: l.id,
            moyen: l.moyen,
            montant_declare_centimes: l.montant_declare_centimes,
            numero_recu: l.numero_recu,
            compte_id: l.compte_id,
            depose_par: l.depose_par,
            statut: l.statut,
            recue_le: l.recue_le,
            montant_compte_centimes: l.montant_compte_centimes,
            motif_ecart: l.motif_ecart,
            reglement_id: l.reglement_id,
        }
    }
}

/// Le lien vers un règlement annulé pour erreur de saisie ne compte plus : l'enveloppe attend de nouveau son règlement.
/// (Un chèque revenu impayé garde le lien : l'enveloppe, elle, a bien été réglée.)
const SELECT: &str = "SELECT id, moyen, montant_declare_centimes, numero_recu, compte_id, depose_par, statut, recue_le,
        montant_compte_centimes, motif_ecart,
        CASE WHEN EXISTS (SELECT 1 FROM ent_fin_reglement_annulation a
                           WHERE a.etablissement_id = ent_fin_enveloppe.etablissement_id
                             AND a.reglement_id = ent_fin_enveloppe.reglement_id AND a.nature = 'erreur_saisie')
             THEN NULL ELSE reglement_id END AS reglement_id
   FROM ent_fin_enveloppe";

fn motif(v: &str) -> Result<String, EntDbError> {
    let t = v.trim();
    if (3..=300).contains(&t.chars().count()) {
        Ok(t.to_string())
    } else {
        Err(invalide("Motif de 3 à 300 caractères."))
    }
}

impl PgEnt {
    /// PAY-156 — l'accueil enregistre une enveloppe reçue.
    pub async fn recevoir_enveloppe_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &RecevoirEnveloppeBody,
    ) -> Result<EnveloppeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGuichet)
            .await?;
        if !["cheque", "especes", "autre"].contains(&b.moyen.as_str()) {
            return Err(invalide("Moyen : cheque, especes ou autre."));
        }
        if !(1..=100_000_000).contains(&b.montant_declare_centimes) {
            return Err(invalide("Montant entre 0,01 € et 1 000 000 €."));
        }
        if b.moyen == "especes" && b.montant_declare_centimes > PLAFOND_ESPECES_CENTIMES {
            return Err(invalide(
                "Espèces : 1 000 € au plus par paiement (D. 112-3).",
            ));
        }
        let depose_par = match b.depose_par.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(t) if (2..=120).contains(&t.chars().count()) => Some(t.to_string()),
            Some(_) => return Err(invalide("Déposée par : de 2 à 120 caractères.")),
        };
        let mut tx = self.fin_tx(etab).await?;
        if let Some(c) = b.compte_id {
            let (ok,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_fin_compte WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(etab)
            .bind(c)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
        }
        let numero = prochain_numero(&mut tx, etab, "recu_accueil").await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_fin_enveloppe (id, etablissement_id, compte_id, moyen, montant_declare_centimes, numero_recu, recue_par, depose_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.compte_id)
        .bind(&b.moyen)
        .bind(b.montant_declare_centimes)
        .bind(numero as i32)
        .bind(actor)
        .bind(&depose_par)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        publier_finance(
            &mut tx,
            etab,
            types::PAIEMENTS_ENVELOPPE_RECUE,
            AggregateKind::Bank,
            id,
            None,
            json!({ "enveloppe_id": id, "moyen": b.moyen }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        let mut acte = Acte::new(
            etab,
            Some(actor),
            role,
            Chemin::Guichet,
            "enveloppe.recevoir",
            "enveloppe",
        )
        .objet(id)
        .montant(b.montant_declare_centimes);
        if let Some(c) = b.compte_id {
            acte = acte.compte(c);
        }
        journaliser_tx(&mut tx, &acte).await?;
        let l: Ligne = sqlx::query_as(&format!("{SELECT} WHERE etablissement_id = $1 AND id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into())
    }

    /// PAY-157 — la comptabilité réceptionne : le montant compté remplace le déclaré ; un écart exige un motif.
    pub async fn receptionner_enveloppe_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ReceptionnerEnveloppeBody,
    ) -> Result<EnveloppeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        if !(0..=100_000_000).contains(&b.montant_compte_centimes) {
            return Err(invalide("Montant compté entre 0 et 1 000 000 €."));
        }
        let mut tx = self.fin_tx(etab).await?;
        let o: Ligne = sqlx::query_as(&format!(
            "{SELECT} WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if o.statut != "a_remettre" {
            return Err(conflit("Cette enveloppe n'est plus à remettre."));
        }
        let ecart = b.montant_compte_centimes != o.montant_declare_centimes;
        let m = match (&b.motif_ecart, ecart) {
            (Some(t), true) => Some(motif(t)?),
            (None, true) => {
                return Err(invalide(
                    "Le montant compté diffère du déclaré : un motif est exigé.",
                ))
            }
            _ => None,
        };
        if o.moyen == "especes" && b.montant_compte_centimes > PLAFOND_ESPECES_CENTIMES {
            return Err(invalide(
                "Espèces : 1 000 € au plus par paiement (D. 112-3).",
            ));
        }
        sqlx::query(
            "UPDATE ent_fin_enveloppe SET statut = 'receptionnee', receptionnee_par = $3, receptionnee_le = now(),
                    montant_compte_centimes = $4, motif_ecart = $5 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(actor)
        .bind(b.montant_compte_centimes)
        .bind(&m)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        publier_finance(
            &mut tx,
            etab,
            types::PAIEMENTS_ENVELOPPE_RECEPTIONNEE,
            AggregateKind::Bank,
            id,
            None,
            json!({ "enveloppe_id": id, "ecart_non_nul": ecart }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        let mut acte = Acte::new(
            etab,
            Some(actor),
            role,
            Chemin::Finances,
            "enveloppe.receptionner",
            "enveloppe",
        )
        .objet(id)
        .montant(b.montant_compte_centimes - o.montant_declare_centimes);
        if let Some(t) = &m {
            acte = acte.motif(t);
        }
        journaliser_tx(&mut tx, &acte).await?;
        let l: Ligne = sqlx::query_as(&format!("{SELECT} WHERE etablissement_id = $1 AND id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into())
    }

    /// La comptabilité relie une enveloppe **réceptionnée** au règlement qu'elle vient de saisir (migration 6996) : même moyen
    /// (une enveloppe « autre » accepte tout moyen), même montant que le compté, règlement non annulé, un seul règlement par
    /// enveloppe et une seule enveloppe par règlement. Redire le même lien est sans effet ; un règlement annulé pour erreur de
    /// saisie se remplace par le bon.
    pub async fn rattacher_enveloppe_reglement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &RattacherReglementBody,
    ) -> Result<EnveloppeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let o: Ligne = sqlx::query_as(&format!(
            "{SELECT} WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if o.statut != "receptionnee" {
            return Err(conflit(
                "Seule une enveloppe réceptionnée se relie à un règlement.",
            ));
        }
        if o.reglement_id == Some(b.reglement_id) {
            tx.commit().await.map_err(db)?;
            return Ok(o.into());
        }
        if o.reglement_id.is_some() {
            return Err(conflit(
                "Cette enveloppe est déjà reliée à un autre règlement.",
            ));
        }
        let r: Option<(i64, String, bool)> = sqlx::query_as(
            "SELECT r.montant_centimes, r.moyen,
                    EXISTS (SELECT 1 FROM ent_fin_reglement_annulation a
                             WHERE a.etablissement_id = r.etablissement_id AND a.reglement_id = r.id)
               FROM ent_fin_reglement r WHERE r.etablissement_id = $1 AND r.id = $2",
        )
        .bind(etab)
        .bind(b.reglement_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (montant, moyen, annule) = r.ok_or_else(introuvable)?;
        if annule {
            return Err(conflit("Ce règlement est annulé."));
        }
        if o.moyen != "autre" && o.moyen != moyen {
            return Err(invalide(
                "Le moyen du règlement n'est pas celui de l'enveloppe.",
            ));
        }
        if Some(montant) != o.montant_compte_centimes {
            return Err(invalide(
                "Le montant du règlement n'est pas celui compté dans l'enveloppe.",
            ));
        }
        sqlx::query(
            "UPDATE ent_fin_enveloppe SET reglement_id = $3, reglement_lie_le = now(), reglement_lie_par = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(b.reglement_id)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(|e| if crate::finances::est_doublon(&e) { conflit("Ce règlement vient déjà d'une autre enveloppe.") } else { db(e) })?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "enveloppe.relier_reglement",
                "enveloppe",
            )
            .objet(id),
        )
        .await?;
        let l: Ligne = sqlx::query_as(&format!("{SELECT} WHERE etablissement_id = $1 AND id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into())
    }

    /// Annulation motivée d'une enveloppe encore à remettre (erreur d'accueil).
    pub async fn annuler_enveloppe_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ContrePasserBody,
    ) -> Result<EnveloppeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationGerer)
            .await?;
        let m = motif(&b.motif)?;
        let mut tx = self.fin_tx(etab).await?;
        let o: Ligne = sqlx::query_as(&format!(
            "{SELECT} WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if o.statut != "a_remettre" {
            return Err(conflit("Cette enveloppe n'est plus à remettre."));
        }
        sqlx::query(
            "UPDATE ent_fin_enveloppe SET statut = 'annulee', annulee_par = $3, annulee_le = now(), motif_annulation = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(actor)
        .bind(&m)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "enveloppe.annuler",
                "enveloppe",
            )
            .objet(id)
            .motif(&m),
        )
        .await?;
        let l: Ligne = sqlx::query_as(&format!("{SELECT} WHERE etablissement_id = $1 AND id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into())
    }

    /// File des enveloppes : à remettre d'abord, puis les plus récentes.
    pub async fn enveloppes_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<EnveloppeDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let l: Vec<Ligne> = sqlx::query_as(&format!(
            "{SELECT} WHERE etablissement_id = $1 ORDER BY (statut = 'a_remettre') DESC, recue_le DESC, id LIMIT 500"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter().map(Into::into).collect())
    }
}
