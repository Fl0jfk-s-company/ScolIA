//! Socle 10, lot T1 : ajuster, dans un brouillon, le volume d'un cours et son découpage en séances
//! (« 2 h + 1 h + 1 h » au lieu de quatre fois une heure). Le calcul automatique suit ce découpage.

use ent_auth::Action;
use ent_types::edt_t1::{BesoinEdtDto, PieceBesoinDto, ReglerBesoinBody};
use uuid::Uuid;

use crate::ref_commun::{conflit, db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Durée médiane d'un créneau de la grille, en minutes (même repère que le calcul).
async fn minutes_creneau(tx: &mut sqlx::PgConnection, e: Uuid) -> Result<f64, EntDbError> {
    let mut m: Vec<i64> = sqlx::query_scalar(
        "SELECT (extract(epoch FROM (heure_fin - heure_debut)) / 60)::bigint
           FROM ent_grille_horaire WHERE etablissement_id = $1",
    )
    .bind(e)
    .fetch_all(tx)
    .await
    .map_err(db)?;
    m.sort_unstable();
    Ok(m.get(m.len() / 2).copied().filter(|v| *v > 0).unwrap_or(60) as f64)
}

/// Refuse toute retouche d'une version publiée ou annoncée ; retourne son année.
async fn version_modifiable(
    tx: &mut sqlx::PgConnection,
    e: Uuid,
    version_id: Uuid,
) -> Result<Uuid, EntDbError> {
    let (etat, annoncee, annee): (String, bool, Uuid) = sqlx::query_as(
        "SELECT etat, annoncee_le IS NOT NULL, annee_id FROM ent_edt_version
          WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(e)
    .bind(version_id)
    .fetch_optional(tx)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    if etat != "brouillon" || annoncee {
        return Err(conflit());
    }
    Ok(annee)
}

impl PgEnt {
    /// Besoins d'une version : volume de chaque cours et découpage en séances.
    pub async fn edt_besoins(
        &self,
        a: &Acteur<'_>,
        version_id: Uuid,
    ) -> Result<Vec<BesoinEdtDto>, EntDbError> {
        self.exiger_edt(a, Action::EdtGerer).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let lignes: Vec<(Uuid, f64, String, Option<i16>, Option<String>, bool)> = sqlx::query_as(
            "SELECT b.cours_id, b.heures_hebdo::float8, b.source, p.duree_creneaux, p.semaine_type,
                    EXISTS (SELECT 1 FROM ent_edt_placement x
                             WHERE x.etablissement_id = p.etablissement_id AND x.piece_id = p.id)
               FROM ent_edt_besoin b
               LEFT JOIN ent_edt_piece p ON p.besoin_id = b.id AND p.etablissement_id = b.etablissement_id
              WHERE b.etablissement_id = $1 AND b.version_id = $2
              ORDER BY b.cours_id, p.ordre, p.id",
        )
        .bind(e)
        .bind(version_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut besoins: Vec<BesoinEdtDto> = Vec::new();
        for (cours_id, heures_hebdo, source, duree, semaine, placee) in lignes {
            if besoins.last().is_none_or(|b| b.cours_id != cours_id) {
                besoins.push(BesoinEdtDto {
                    cours_id,
                    heures_hebdo,
                    ajuste: source == "ajuste",
                    pieces: Vec::new(),
                });
            }
            if let (Some(duree_creneaux), Some(semaine_type), Some(b)) =
                (duree, semaine, besoins.last_mut())
            {
                b.pieces.push(PieceBesoinDto {
                    duree_creneaux,
                    semaine_type,
                    placee,
                });
            }
        }
        Ok(besoins)
    }

    /// Fixe le découpage d'un cours. Les séances déjà posées qui y rentrent ne bougent pas ; les autres
    /// sont retirées, sauf une séance verrouillée, qui fait refuser le tout. Le volume s'en déduit.
    /// Découpage vide : revenir au volume du cours, les séances posées restant en place.
    pub async fn edt_besoin_regler(
        &self,
        a: &Acteur<'_>,
        version_id: Uuid,
        cours_id: Uuid,
        cmd: &ReglerBesoinBody,
    ) -> Result<(), EntDbError> {
        self.exiger_edt(a, Action::EdtGerer).await?;
        let e = a.etablissement_id;
        let valide = |p: &(i16, String)| {
            (1..=12).contains(&p.0) && !p.1.is_empty() && p.1.chars().count() <= 20
        };
        let voulues: Vec<(i16, String)> = cmd
            .pieces
            .iter()
            .map(|p| (p.duree_creneaux, p.semaine_type.trim().to_string()))
            .collect();
        if voulues.len() > 40 || !voulues.iter().all(valide) {
            return Err(invalide());
        }
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let annee = version_modifiable(&mut tx, e, version_id).await?;
        let heures_cours: Option<(Option<f64>,)> = sqlx::query_as(
            "SELECT heures_hebdo::float8 FROM ent_cours
              WHERE etablissement_id = $1 AND id = $2 AND annee_id = $3 AND ferme_le IS NULL",
        )
        .bind(e)
        .bind(cours_id)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((heures_cours,)) = heures_cours else {
            return Err(introuvable());
        };
        // Les séances existantes, les verrouillées puis les posées d'abord : ce sont elles qu'on garde.
        let mut existantes: Vec<(Uuid, i16, String, bool, bool)> = sqlx::query_as(
            "SELECT p.id, p.duree_creneaux, p.semaine_type, coalesce(x.verrouille, false), x.id IS NOT NULL
               FROM ent_edt_besoin b
               JOIN ent_edt_piece p ON p.besoin_id = b.id AND p.etablissement_id = b.etablissement_id
               LEFT JOIN ent_edt_placement x ON x.piece_id = p.id AND x.etablissement_id = p.etablissement_id
              WHERE b.etablissement_id = $1 AND b.version_id = $2 AND b.cours_id = $3
              ORDER BY coalesce(x.verrouille, false) DESC, (x.id IS NOT NULL) DESC, p.ordre, p.id",
        )
        .bind(e)
        .bind(version_id)
        .bind(cours_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let automatique = voulues.is_empty();
        let mut a_creer = Vec::new();
        if automatique {
            // Les séances non posées partent : le calcul les redécoupera.
            existantes.retain(|x| !x.4);
        } else {
            for (duree, semaine) in &voulues {
                match existantes
                    .iter()
                    .position(|x| x.1 == *duree && x.2 == *semaine)
                {
                    Some(i) => {
                        existantes.remove(i);
                    }
                    None => a_creer.push((*duree, semaine.clone())),
                }
            }
            if existantes.iter().any(|x| x.3) {
                return Err(EntDbError::ConflitDossier(
                    "une séance verrouillée ne rentre pas dans ce découpage : déverrouillez-la d'abord",
                ));
            }
        }
        let retirees: Vec<Uuid> = existantes.iter().map(|x| x.0).collect();
        for sql in [
            "DELETE FROM ent_edt_placement WHERE etablissement_id = $1 AND piece_id = ANY($2)",
            "DELETE FROM ent_edt_piece WHERE etablissement_id = $1 AND id = ANY($2)",
        ] {
            sqlx::query(sql)
                .bind(e)
                .bind(&retirees)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        let poids: f64 = voulues
            .iter()
            .map(|(d, s)| f64::from(*d) * if s == "toutes" { 1.0 } else { 0.5 })
            .sum();
        let heures = if automatique {
            heures_cours.unwrap_or(0.0)
        } else {
            poids * minutes_creneau(&mut tx, e).await? / 60.0
        };
        if heures > 40.0 {
            return Err(invalide());
        }
        let besoin: Uuid = sqlx::query_scalar(
            "INSERT INTO ent_edt_besoin (id, etablissement_id, version_id, annee_id, cours_id, heures_hebdo, source)
             VALUES ($1,$2,$3,$4,$5,$6::float8::numeric,$7)
             ON CONFLICT (version_id, cours_id)
             DO UPDATE SET heures_hebdo = excluded.heures_hebdo, source = excluded.source, modifie_le = now()
             RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(e)
        .bind(version_id)
        .bind(annee)
        .bind(cours_id)
        .bind(heures)
        .bind(if automatique { "cours" } else { "ajuste" })
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        for (duree, semaine) in a_creer {
            sqlx::query(
                "INSERT INTO ent_edt_piece (id, etablissement_id, besoin_id, duree_creneaux, semaine_type, ordre)
                 SELECT $1,$2,$3,$4,$5, (coalesce(max(ordre), 0) + 1)::smallint
                   FROM ent_edt_piece WHERE etablissement_id = $2 AND besoin_id = $3",
            )
            .bind(Uuid::new_v4())
            .bind(e)
            .bind(besoin)
            .bind(duree)
            .bind(semaine)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
