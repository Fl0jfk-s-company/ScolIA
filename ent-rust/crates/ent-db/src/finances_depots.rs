//! Factures aux organismes et suivi de leur dépôt (socle 24, F11). Le dépôt est fait hors de ScolIA (Chorus Pro,
//! portail, courrier) ; on en garde la trace, sans la réécrire : chaque étape ajoute une ligne.

use ent_auth::Action;
use ent_types::finances::{DepotOrganismeBody, FactureOrganismeDto};
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{db, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};

impl PgEnt {
    /// Factures émises aux organismes, avec la dernière étape de dépôt ; les non déposées d'abord.
    pub async fn factures_organismes_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<FactureOrganismeDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let lus: Vec<(Uuid, String, String, i64, bool, Option<String>, Option<String>, Option<String>, Option<chrono::NaiveDate>)> =
            sqlx::query_as(
                "SELECT f.id, f.numero, COALESCE(c.libelle_facturation, ''), f.total_centimes, c.chorus_pro,
                        d.canal, d.statut, d.reference, d.le
                   FROM ent_fac_facture f
                   JOIN ent_fin_compte c ON c.etablissement_id = f.etablissement_id AND c.foyer_id = f.foyer_id
                        AND c.type_debiteur = 'organisme'
                   LEFT JOIN LATERAL (SELECT canal, statut, reference, le FROM ent_fin_depot_organisme x
                                       WHERE x.etablissement_id = f.etablissement_id AND x.facture_id = f.id
                                       ORDER BY x.saisi_le DESC LIMIT 1) d ON true
                  WHERE f.etablissement_id = $1 AND f.type_piece = 'facture' AND f.statut NOT IN ('brouillon', 'annulee')
                  ORDER BY (d.statut IS NULL) DESC, (d.statut = 'rejete') DESC, f.emise_at DESC LIMIT 300",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lus
            .into_iter()
            .map(|l| FactureOrganismeDto {
                facture_id: l.0,
                numero: l.1,
                organisme: l.2,
                total_centimes: l.3,
                chorus_pro: l.4,
                canal: l.5,
                statut: l.6,
                reference: l.7,
                le: l.8,
            })
            .collect())
    }

    pub async fn noter_depot_organisme_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        facture: Uuid,
        b: &DepotOrganismeBody,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationEmettre)
            .await?;
        if !["chorus_pro", "portail", "courriel", "courrier"].contains(&b.canal.as_str())
            || !["depose", "accepte", "rejete", "paye"].contains(&b.statut.as_str())
        {
            return Err(invalide("canal ou état de dépôt inconnu"));
        }
        let propre = |v: &Option<String>, max: usize| {
            v.as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| s.chars().take(max).collect::<String>())
        };
        let mut tx = self.fin_tx(etab).await?;
        let connue: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 FROM ent_fac_facture f
               JOIN ent_fin_compte c ON c.etablissement_id = f.etablissement_id AND c.foyer_id = f.foyer_id
                    AND c.type_debiteur = 'organisme'
              WHERE f.etablissement_id = $1 AND f.id = $2 AND f.statut NOT IN ('brouillon', 'annulee') LIMIT 1",
        )
        .bind(etab)
        .bind(facture)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        connue.ok_or_else(introuvable)?;
        sqlx::query(
            "INSERT INTO ent_fin_depot_organisme (id, etablissement_id, facture_id, canal, statut, le, reference, note,
                    saisi_par) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(facture)
        .bind(&b.canal)
        .bind(&b.statut)
        .bind(b.le)
        .bind(propre(&b.reference, 80))
        .bind(propre(&b.note, 300))
        .bind(actor)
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
                "depot.organisme",
                "facture",
            )
            .detail(&format!("{} : {}", b.canal, b.statut)),
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Brouillons par type de pièce : nombre, total, et combien à zéro (anomalie à regarder avant l'émission).
    pub async fn resume_brouillons_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<(String, i64, i64, i64)>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let lus = sqlx::query_as(
            "SELECT type_piece, count(*), COALESCE(sum(total_centimes), 0)::BIGINT,
                    count(*) FILTER (WHERE total_centimes = 0)
               FROM ent_fac_facture WHERE etablissement_id = $1 AND statut = 'brouillon'
              GROUP BY type_piece ORDER BY type_piece",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lus)
    }
}
