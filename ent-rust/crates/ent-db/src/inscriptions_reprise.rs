//! Reprise d'une campagne d'une année sur l'autre (EQ088) : règles, pièces, niveaux, places et
//! messages copiés, dates décalées d'un an. La copie est un brouillon : une personne relit, puis
//! ouvre ou programme l'ouverture et la fermeture à ses dates (EQ100).

use chrono::NaiveDate;
use uuid::Uuid;

use crate::inscriptions::{commit, conflit, db, invalide};
use crate::inscriptions_modele;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};
use ent_auth::Action;
use ent_types::inscriptions::CampagneDto;

/// `2026-2027` → `2027-2028`.
fn annee_suivante(annee: &str) -> Option<String> {
    let debut: i32 = annee.get(..4)?.parse().ok()?;
    Some(format!("{}-{}", debut + 1, debut + 2))
}

/// Le libellé de la copie : l'année remplacée si elle y figure, sinon ajoutée.
fn libelle_suivant(libelle: &str, avant: &str, apres: &str) -> String {
    let neuf = if libelle.contains(avant) {
        libelle.replace(avant, apres)
    } else {
        format!("{libelle} {apres}")
    };
    neuf.chars().take(160).collect()
}

/// Tables filles copiées : l'identifiant d'une ligne copiée se déduit de l'ancien et de la
/// nouvelle campagne, ce qui relie les sous-lignes sans table de correspondance. `$1` :
/// établissement, `$2` : campagne source, `$3` : copie.
const COPIES: [&str; 7] = [
    "INSERT INTO ent_inscription_campagne_niveau
     SELECT (jsonb_populate_record(s, to_jsonb(s) || jsonb_build_object('campagne_id', $3::uuid))).*
       FROM ent_inscription_campagne_niveau s WHERE s.etablissement_id = $1 AND s.campagne_id = $2",
    "INSERT INTO ent_inscription_campagne_piece
     SELECT (jsonb_populate_record(s, to_jsonb(s) || jsonb_build_object('campagne_id', $3::uuid))).*
       FROM ent_inscription_campagne_piece s WHERE s.etablissement_id = $1 AND s.campagne_id = $2",
    "INSERT INTO ent_inscription_condition_param
     SELECT (jsonb_populate_record(s, to_jsonb(s) || jsonb_build_object(
                'campagne_id', $3::uuid, 'cree_le', now()))).*
       FROM ent_inscription_condition_param s WHERE s.etablissement_id = $1 AND s.campagne_id = $2",
    "INSERT INTO ent_inscription_piece_regle
     SELECT (jsonb_populate_record(s, to_jsonb(s) || jsonb_build_object(
                'id', md5(s.id::text || $3::text)::uuid, 'campagne_id', $3::uuid, 'cree_le', now()))).*
       FROM ent_inscription_piece_regle s WHERE s.etablissement_id = $1 AND s.campagne_id = $2",
    "INSERT INTO ent_inscription_piece_regle_condition
     SELECT (jsonb_populate_record(s, to_jsonb(s) || jsonb_build_object(
                'id', md5(s.id::text || $3::text)::uuid,
                'regle_id', md5(s.regle_id::text || $3::text)::uuid))).*
       FROM ent_inscription_piece_regle_condition s
       JOIN ent_inscription_piece_regle r ON r.id = s.regle_id AND r.etablissement_id = s.etablissement_id
      WHERE r.etablissement_id = $1 AND r.campagne_id = $2",
    "INSERT INTO ent_inscription_offre
     SELECT (jsonb_populate_record(s, to_jsonb(s) || jsonb_build_object(
                'id', md5(s.id::text || $3::text)::uuid, 'campagne_id', $3::uuid,
                'parcours_groupe_id', NULL, 'liberations', 0, 'cree_le', now(), 'modifie_le', now()))).*
       FROM ent_inscription_offre s
      WHERE s.etablissement_id = $1 AND s.campagne_id = $2 AND s.archivee_le IS NULL",
    "INSERT INTO ent_inscription_offre_unite
     SELECT (jsonb_populate_record(s, to_jsonb(s) || jsonb_build_object(
                'id', md5(s.id::text || $3::text)::uuid,
                'offre_id', md5(s.offre_id::text || $3::text)::uuid))).*
       FROM ent_inscription_offre_unite s
       JOIN ent_inscription_offre o ON o.id = s.offre_id AND o.etablissement_id = s.etablissement_id
      WHERE o.etablissement_id = $1 AND o.campagne_id = $2 AND o.archivee_le IS NULL",
];

impl PgEnt {
    /// Crée le brouillon de l'année suivante à partir d'une campagne.
    pub async fn reprendre_campagne_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        source: Uuid,
    ) -> Result<CampagneDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let r = self.campagne_row(etab, source).await?;
        let apres = annee_suivante(&r.annee_cible)
            .ok_or_else(|| invalide("année de la campagne illisible"))?;
        let libelle = libelle_suivant(&r.libelle, &r.annee_cible, &apres);
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Deux reprises simultanées : une seule passe.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text || $2, 0))")
            .bind(etab)
            .bind(&apres)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_inscription_campagne
                             WHERE etablissement_id = $1 AND nature = $2 AND annee_cible = $3)",
        )
        .bind(etab)
        .bind(&r.nature)
        .bind(&apres)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(conflit(
                "une campagne de cette nature existe déjà pour l'année suivante",
            ));
        }
        let annee_id = inscriptions_modele::resoudre_annee_tx(&mut tx, etab, &apres).await?;
        sqlx::query(
            "INSERT INTO ent_inscription_campagne
             SELECT (jsonb_populate_record(s, to_jsonb(s) || jsonb_build_object(
                        'id', $3::uuid, 'libelle', $4::text, 'annee_cible', $5::text, 'annee_id', $6::uuid,
                        'statut', 'brouillon', 'version', 1, 'created_by_user_id', $7::uuid,
                        'created_at', now(), 'updated_at', now(),
                        'date_ouverture', (s.date_ouverture + interval '1 year')::date,
                        'date_cloture', (s.date_cloture + interval '1 year')::date,
                        'date_cloture_depot', (s.date_cloture_depot + interval '1 year')::date,
                        'date_limite_famille', (s.date_limite_famille + interval '1 year')::date))).*
               FROM ent_inscription_campagne s WHERE s.etablissement_id = $1 AND s.id = $2",
        )
        .bind(etab)
        .bind(source)
        .bind(id)
        .bind(&libelle)
        .bind(&apres)
        .bind(annee_id)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for sql in COPIES {
            sqlx::query(sql)
                .bind(etab)
                .bind(source)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        inscriptions_modele::ecrire_version_tx(
            &mut tx,
            etab,
            id,
            Some("Reprise de l'année précédente"),
            actor,
        )
        .await?;
        commit(tx).await?;
        let r = self.campagne_row(etab, id).await?;
        self.campagne_dto(etab, r, true).await
    }
}

impl PgEnt {
    /// Ouvre les campagnes programmées arrivées à leur date et ferme celles dont la date est
    /// passée. Seules les campagnes qu'une personne a programmées sont concernées, au nom de cette
    /// personne ; une fermeture ou une suspension à la main n'est jamais défaite.
    pub async fn campagnes_programmees_tache(&self, jour: NaiveDate) -> Result<i64, EntDbError> {
        let etabs = etablissements_systeme(
            self.pool(),
            ContexteSysteme::JobPlanifie("campagnes_programmees"),
        )
        .await
        .map_err(EntDbError::from)?;
        let mut total = 0;
        for etab in etabs {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let a_faire: Vec<(Uuid, String, Uuid)> = sqlx::query_as(
                "SELECT c.id, c.statut, p.cree_par
                   FROM ent_inscription_campagne c
                   JOIN LATERAL (SELECT v.cree_par FROM ent_inscription_campagne_version v
                          WHERE v.etablissement_id = c.etablissement_id AND v.campagne_id = c.id
                            AND v.motif = 'planifiee' AND v.cree_par IS NOT NULL
                          ORDER BY v.version DESC LIMIT 1) p ON true
                  WHERE c.etablissement_id = $1
                    AND ((c.statut = 'planifiee' AND c.date_ouverture <= $2
                            AND (c.date_cloture IS NULL OR c.date_cloture >= $2))
                      OR (c.statut = 'ouverte' AND c.date_cloture < $2))
                  ORDER BY c.statut, c.id",
            )
            .bind(etab)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            drop(tx);
            for (id, statut, qui) in a_faire {
                let fait = if statut == "planifiee" {
                    self.ouvrir_campagne(etab, qui, id).await.map(|_| ())
                } else {
                    self.fermer_campagne(etab, qui, id).await.map(|_| ())
                };
                match fait {
                    Ok(()) => total += 1,
                    Err(e) => tracing::warn!("campagne programmée {id} : {e}"),
                }
            }
        }
        Ok(total)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn annee_et_libelle_de_la_copie() {
        assert_eq!(annee_suivante("2026-2027").as_deref(), Some("2027-2028"));
        assert_eq!(
            libelle_suivant("Réinscription 2026-2027", "2026-2027", "2027-2028"),
            "Réinscription 2027-2028"
        );
        assert_eq!(
            libelle_suivant("Admissions", "2026-2027", "2027-2028"),
            "Admissions 2027-2028"
        );
    }
}
