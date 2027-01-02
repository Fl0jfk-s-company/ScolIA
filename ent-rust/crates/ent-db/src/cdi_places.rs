//! CDI-195, 196 : l'élève réserve sa place au CDI sur un créneau d'accueil, et l'annule. Conditions : créneau
//! réservable et non fermé, place restante, aucun cours à cette heure, pas déjà attendu ce jour-là. La réservation est
//! une venue « attendue » comme les autres : la vie scolaire et le CDI la voient dans la journée.

use ent_types::cdi_lieu::{PlaceCdiDto, ReserverPlaceDto};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::cdi_reservation::exiger_module_actif;
use crate::ref_commun::{db, Acteur};
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

fn conflit(m: &'static str) -> EntDbError {
    refus(RefusMetier::Conflit, m)
}

/// Les créneaux réservables des quinze prochains jours, avec ce qu'il y reste et ce qui me concerne.
async fn places_tx(
    c: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<Vec<PlaceCdiDto>, EntDbError> {
    let horizon = crate::structure_etab::structure::parametre(c, etab, "cdi.reservation_horizon_jours")
        .await?
        .as_i64()
        .unwrap_or(14) as i32;
    let l = sqlx::query(
        "WITH maintenant AS (SELECT (now() AT TIME ZONE 'Europe/Paris') AS t),
         jours AS (SELECT ((SELECT t FROM maintenant)::date + i) AS jour FROM generate_series(0, $3::int) i)
         SELECT j.jour, k.debut, k.fin,
                k.jauge - (SELECT count(*) FROM ent_cdi_venue v
                            WHERE v.etablissement_id = k.etablissement_id AND v.jour = j.jour
                              AND v.statut IN ('attendu', 'present') AND v.debut < k.fin AND k.debut < v.fin)::int,
                (SELECT v.id FROM ent_cdi_venue v
                  WHERE v.etablissement_id = k.etablissement_id AND v.eleve_id = $2 AND v.jour = j.jour
                    AND v.statut IN ('attendu', 'present') AND v.debut < k.fin AND k.debut < v.fin LIMIT 1),
                EXISTS (SELECT 1 FROM ent_edt_seance s
                          JOIN LATERAL ent_public_cours_jour(s.etablissement_id, s.jour, s.cours_id) q ON q.eleve_id = $2
                         WHERE s.etablissement_id = k.etablissement_id AND s.jour = j.jour AND s.cours_id IS NOT NULL
                           AND s.etat IN ('prevue', 'modifiee', 'ajoutee', 'neutralisee')
                           AND s.heure_debut < k.fin AND k.debut < s.heure_fin)
           FROM jours j
           JOIN ent_cdi_creneau k ON k.etablissement_id = $1 AND k.retire_le IS NULL AND k.reservable
                AND k.jour_semaine = EXTRACT(ISODOW FROM j.jour)::int
          WHERE (j.jour + k.fin) > (SELECT t FROM maintenant)
            AND NOT EXISTS (SELECT 1 FROM ent_cdi_fermeture f
                             WHERE f.etablissement_id = $1 AND f.jour = j.jour AND f.annulee_le IS NULL
                               AND (f.debut IS NULL OR (f.debut < k.fin AND k.debut < f.fin)))
          ORDER BY j.jour, k.debut",
    )
    .bind(etab)
    .bind(eleve)
    .bind(horizon)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.iter()
        .map(|r| {
            let restantes: i32 = r.get::<i32, _>(3).max(0);
            let ma_venue: Option<Uuid> = r.get(4);
            let en_cours: bool = r.get(5);
            let empechement = if ma_venue.is_some() {
                None
            } else if en_cours {
                Some("Tu as cours à cette heure.".to_string())
            } else if restantes == 0 {
                Some("Complet.".to_string())
            } else {
                None
            };
            PlaceCdiDto {
                jour: r.get(0),
                debut: r.get(1),
                fin: r.get(2),
                restantes,
                empechement,
                ma_venue,
            }
        })
        .collect())
}

impl PgEnt {
    async fn cdi_places_eleve(&self, a: &Acteur<'_>) -> Result<Uuid, EntDbError> {
        self.eleve_du_compte(a).await?.ok_or(EntDbError::Forbidden)
    }

    pub async fn cdi_places_for_actor(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<PlaceCdiDto>, EntDbError> {
        let eleve = self.cdi_places_eleve(a).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        exiger_module_actif(&mut tx, a.etablissement_id).await?;
        let p = places_tx(&mut tx, a.etablissement_id, eleve).await?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    pub async fn cdi_place_reserver_for_actor(
        &self,
        a: &Acteur<'_>,
        d: ReserverPlaceDto,
    ) -> Result<(), EntDbError> {
        let eleve = self.cdi_places_eleve(a).await?;
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        // Même verrou que l'envoi par la vie scolaire : la jauge ne se dépasse pas à deux.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text || $2::text, 45))")
            .bind(etab)
            .bind(d.jour)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let p = places_tx(&mut tx, etab, eleve)
            .await?
            .into_iter()
            .find(|p| p.jour == d.jour && p.debut == d.debut && p.fin == d.fin)
            .ok_or_else(|| conflit("ce créneau n'est pas ouvert à la réservation"))?;
        if p.ma_venue.is_some() {
            return Err(conflit("ta place est déjà réservée"));
        }
        if let Some(motif) = &p.empechement {
            return Err(conflit(if motif == "Complet." {
                "le CDI est complet sur ce créneau"
            } else {
                "tu as cours à cette heure"
            }));
        }
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cdi_venue WHERE etablissement_id = $1 AND eleve_id = $2 AND jour = $3 AND statut IN ('attendu', 'present'))",
        )
        .bind(etab)
        .bind(eleve)
        .bind(d.jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(conflit(
                "tu as déjà une place ce jour-là : annule-la pour en choisir une autre",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_cdi_venue (id, etablissement_id, eleve_id, jour, debut, fin, source, statut, envoye_par)
             VALUES ($1,$2,$3,$4,$5,$6,'reservation','attendu',$7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(d.jour)
        .bind(d.debut)
        .bind(d.fin)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Je n'annule que ma réservation, avant le début du créneau : ensuite, l'élève attendu et non arrivé doit rester
    /// visible de la vie scolaire et du CDI.
    pub async fn cdi_place_annuler_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let eleve = self.cdi_places_eleve(a).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_cdi_venue SET statut = 'annule'
              WHERE etablissement_id = $1 AND id = $2 AND eleve_id = $3 AND source = 'reservation' AND statut = 'attendu'
                AND (jour + debut) > (now() AT TIME ZONE 'Europe/Paris')",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(eleve)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }
}
