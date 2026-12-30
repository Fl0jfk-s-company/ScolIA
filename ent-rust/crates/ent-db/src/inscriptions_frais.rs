//! I7 : frais d'inscription et acompte. La facturation reste celle du socle 8 (une ligne « consommation » dont la clé de
//! source porte le dossier : `conso:inscription:{dossier}:{nature}:{foyer}`), sans table de liaison. Quand les pièces
//! qui la portent sont soldées, la condition `frais_payes` ou `acompte_paye` du dossier est remplie par l'événement.

use chrono::Utc;
use ent_auth::Action;
use ent_types::finances::ConsommationBody;
use ent_types::inscriptions_frais::{FraisInscriptionBody, FraisInscriptionDto};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::inscriptions::{commit, db, dossier_tx, invalide};
use crate::inscriptions_attente::reevaluer_tx;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const NATURES: [(&str, &str, &str); 2] = [
    ("frais", "frais_payes", "Frais d'inscription"),
    ("acompte", "acompte_paye", "Acompte d'inscription"),
];

fn nature(n: &str) -> Result<(&'static str, &'static str, &'static str), EntDbError> {
    NATURES
        .iter()
        .find(|(c, _, _)| *c == n)
        .copied()
        .ok_or_else(|| invalide("nature attendue : frais ou acompte"))
}

async fn lire_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    dossier: Uuid,
) -> Result<Vec<FraisInscriptionDto>, EntDbError> {
    let mut r = Vec::new();
    for (code, _, _) in NATURES {
        let (total, regle, numeros): (i64, bool, Vec<String>) = sqlx::query_as(
            "SELECT COALESCE(SUM(l.montant_unitaire_centimes * l.quantite), 0)::bigint,
                    COALESCE(bool_and(f.statut = 'soldee'), false),
                    COALESCE(array_agg(DISTINCT f.numero) FILTER (WHERE f.statut <> 'brouillon'), ARRAY[]::text[])
               FROM ent_fac_ligne l JOIN ent_fac_facture f ON f.id = l.facture_id AND f.etablissement_id = l.etablissement_id
              WHERE l.etablissement_id = $1 AND l.source_cle LIKE $2 AND f.statut <> 'annulee'",
        )
        .bind(etab)
        .bind(format!("conso:inscription:{dossier}:{code}:%"))
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if total > 0 {
            r.push(FraisInscriptionDto {
                nature: code.into(),
                montant_centimes: total,
                regle,
                pieces: numeros,
            });
        }
    }
    Ok(r)
}

/// Remplit les conditions de paiement du dossier dont la facture est soldée. Idempotent.
pub(crate) async fn constater_paiements_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    dossier: Uuid,
) -> Result<(), EntDbError> {
    for f in lire_tx(conn, etab, dossier)
        .await?
        .iter()
        .filter(|f| f.regle)
    {
        let (_, condition, _) = nature(&f.nature)?;
        sqlx::query(
            "UPDATE ent_inscription_condition
                SET remplie = true, remplie_le = $4, source = 'evenement', motif = NULL
              WHERE etablissement_id = $1 AND dossier_id = $2 AND code = $3 AND NOT remplie",
        )
        .bind(etab)
        .bind(dossier)
        .bind(condition)
        .bind(Utc::now())
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    }
    Ok(())
}

/// Dossiers dont une ligne figure sur la pièce soldée : on constate et on réévalue (confirmation si tout est rempli).
pub(crate) async fn facture_soldee_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    facture: Uuid,
) -> Result<(), EntDbError> {
    let dossiers: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT split_part(source_cle, ':', 3) FROM ent_fac_ligne
          WHERE etablissement_id = $1 AND facture_id = $2 AND source_cle LIKE 'conso:inscription:%'",
    )
    .bind(etab)
    .bind(facture)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for id in dossiers.iter().filter_map(|d| Uuid::parse_str(d).ok()) {
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_inscription_dossier WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        if existe {
            reevaluer_tx(conn, etab, id, None, false).await?;
        }
    }
    Ok(())
}

impl PgEnt {
    pub async fn frais_dossier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        dossier: Uuid,
    ) -> Result<Vec<FraisInscriptionDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        self.refuser_si_ecarte(etab, actor, role, dossier).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        dossier_tx(&mut tx, etab, dossier).await?;
        let r = lire_tx(&mut tx, etab, dossier).await?;
        commit(tx).await?;
        Ok(r)
    }

    /// Facture les frais ou l'acompte au nom du dossier. Il faut aussi le droit de facturer ; rejouer la demande ne
    /// facture pas deux fois (la clé de source est celle du dossier et de la nature).
    pub async fn facturer_frais_inscription_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        dossier: Uuid,
        b: &FraisInscriptionBody,
    ) -> Result<Vec<FraisInscriptionDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        self.refuser_si_ecarte(etab, actor, role, dossier).await?;
        let (code, _, libelle) = nature(&b.nature)?;
        if !(1..=100_000_000).contains(&b.montant_centimes) {
            return Err(invalide("montant : plus de 0 et au plus 1 000 000 €"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = dossier_tx(&mut tx, etab, dossier).await?;
        let eleve = d.eleve_id.ok_or_else(|| {
            EntDbError::ConflitDossier("créez d'abord la fiche de l'élève avant de facturer".into())
        })?;
        commit(tx).await?;
        self.facturer_consommation_for_actor(
            etab,
            actor,
            role,
            &ConsommationBody {
                source: format!("inscription:{dossier}:{code}"),
                eleve_id: eleve,
                article_id: b.article_id,
                libelle: libelle.into(),
                quantite: 1,
                montant_unitaire_centimes: b.montant_centimes,
                periode_debut: None,
                periode_fin: None,
            },
        )
        .await?;
        self.frais_dossier_for_actor(etab, actor, role, dossier)
            .await
    }
}
