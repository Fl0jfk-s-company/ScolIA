//! Socle 26, lot B4 : **reliquat** d'une bourse en déduction supérieure à la restauration et à l'internat facturés (R-F14 :
//! l'excédent n'est jamais imputé sur la scolarité, il revient à la famille). La comptabilité le porte en crédit
//! « excédent de bourse », une fois l'année facturée ; le socle 25 sait ensuite l'imputer ou le rembourser.

use chrono::NaiveDate;
use ent_types::paiements_recouvrement::CreerCreditBody;
use serde::Serialize;
use uuid::Uuid;

use crate::finances::{aujourd_hui, conflit, db, invalide};
use crate::service::{EntDbError, PgEnt};

#[derive(Debug, Clone, Serialize)]
pub struct ReliquatVue {
    pub dossier_id: Uuid,
    pub eleve: String,
    pub accorde_centimes: i64,
    pub deduit_centimes: i64,
    pub deja_credite_centimes: i64,
    pub reliquat_centimes: i64,
    /// Foyer qui a reçu la déduction ; absent s'il y en a plusieurs ou aucun (crédit à saisir à la main).
    pub foyer_id: Option<Uuid>,
}

/// L'année « 2030-2031 » est entièrement facturée à partir du 1er juillet 2031.
fn annee_close(annee: &str, jour: NaiveDate) -> bool {
    annee
        .split('-')
        .nth(1)
        .and_then(|a| a.parse::<i32>().ok())
        .and_then(|a| NaiveDate::from_ymd_opt(a, 7, 1))
        .is_some_and(|j| jour >= j)
}

fn marque(dossier: Uuid) -> String {
    format!("Reliquat de bourse, dossier {dossier}")
}

impl PgEnt {
    pub async fn bourses_reliquats_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: &str,
    ) -> Result<Vec<ReliquatVue>, EntDbError> {
        self.fin_exiger(etab, actor, role, ent_auth::Action::FacturationLire)
            .await?;
        if annee.len() != 9 || !annee.contains('-') {
            return Err(invalide("année scolaire attendue, par exemple 2030-2031"));
        }
        let mut tx = self.fin_tx(etab).await?;
        type Ligne = (Uuid, Option<String>, Option<String>, i64, i64, i64, Vec<Uuid>);
        let lignes: Vec<Ligne> = sqlx::query_as(
            "WITH l AS (
                SELECT f.foyer_id, l.eleve_id, (l.quantite::bigint * l.montant_unitaire_centimes) AS montant,
                       CASE WHEN l.source_cle LIKE 'bourse:replafonnage:%' THEN o.source_cle ELSE l.source_cle END AS cle
                  FROM ent_fac_ligne l
                  JOIN ent_fac_facture f ON f.etablissement_id = l.etablissement_id AND f.id = l.facture_id
                  LEFT JOIN ent_fac_ligne o ON o.etablissement_id = l.etablissement_id AND o.id = l.ligne_origine_id
                 WHERE l.etablissement_id = $1 AND f.statut <> 'brouillon')
             SELECT d.id, e.prenom, e.nom, d.montant_annuel_centimes,
                    GREATEST(-COALESCE(sum(l.montant), 0), 0)::bigint,
                    COALESCE((SELECT sum(c.montant_centimes) FROM ent_pay_credit c
                               WHERE c.etablissement_id = d.etablissement_id AND c.origine = 'excedent_bourse'
                                 AND c.motif LIKE '%' || d.id::text), 0)::bigint,
                    COALESCE(array_agg(DISTINCT l.foyer_id) FILTER (WHERE l.foyer_id IS NOT NULL), '{}')
               FROM brs_dossier d
               JOIN brs_campagne c ON c.etablissement_id = d.etablissement_id AND c.id = d.campagne_id
               LEFT JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id
               LEFT JOIN l ON l.eleve_id = d.eleve_id AND l.cle LIKE '%:bourse:' || d.id::text || ':%'
              WHERE d.etablissement_id = $1 AND c.annee_scolaire = $2 AND d.statut = 'accordee' AND d.mode_versement = 'deduction'
              GROUP BY d.id, d.etablissement_id, e.prenom, e.nom, d.montant_annuel_centimes
              ORDER BY e.nom, e.prenom",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|(dossier_id, prenom, nom, accorde, deduit, credite, foyers)| ReliquatVue {
                dossier_id,
                eleve: format!("{} {}", prenom.unwrap_or_default(), nom.unwrap_or_default()).trim().to_string(),
                accorde_centimes: accorde,
                deduit_centimes: deduit,
                deja_credite_centimes: credite,
                reliquat_centimes: (accorde - deduit - credite).max(0),
                foyer_id: (foyers.len() == 1).then(|| foyers[0]),
            })
            .filter(|r| r.reliquat_centimes > 0 || r.deja_credite_centimes > 0)
            .collect())
    }

    pub async fn bourses_reliquat_crediter_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: &str,
        dossier: Uuid,
    ) -> Result<Vec<ReliquatVue>, EntDbError> {
        self.bourses_reliquat_crediter_au(etab, actor, role, annee, dossier, aujourd_hui())
            .await
    }

    pub(crate) async fn bourses_reliquat_crediter_au(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: &str,
        dossier: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<ReliquatVue>, EntDbError> {
        self.fin_exiger(etab, actor, role, ent_auth::Action::FacturationGerer)
            .await?;
        if !annee_close(annee, jour) {
            return Err(conflit(
                "le reliquat se porte en crédit une fois l'année facturée (à partir de juillet)",
            ));
        }
        let r = self
            .bourses_reliquats_for_actor(etab, actor, role, annee)
            .await?
            .into_iter()
            .find(|r| r.dossier_id == dossier && r.reliquat_centimes > 0)
            .ok_or_else(|| conflit("aucun reliquat à porter pour ce dossier"))?;
        let Some(foyer) = r.foyer_id else {
            return Err(conflit(
                "plusieurs foyers ou aucune déduction : saisissez le crédit à la main en choisissant le bénéficiaire",
            ));
        };
        self.creer_credit_for_actor(
            etab,
            actor,
            role,
            &CreerCreditBody {
                foyer_id: foyer,
                origine: "excedent_bourse".into(),
                montant_centimes: r.reliquat_centimes,
                motif: marque(dossier),
            },
        )
        .await?;
        self.bourses_reliquats_for_actor(etab, actor, role, annee).await
    }
}
