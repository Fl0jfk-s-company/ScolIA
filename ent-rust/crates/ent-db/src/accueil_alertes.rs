//! Accueil (socle 14) : deux alertes automatiques, idempotentes, portées par la tâche horaire de l'accueil.
//!
//! * **alerte du soir** (ACS-212, CAS-43) : à l'heure réglée, les visiteurs arrivés aujourd'hui et non sortis ;
//! * **non-retour** (ACS-154) : un élève sorti pour la pause de midi et pas revenu à l'heure réglée.
//!
//! Aucun nom dans le texte de l'avis : il s'affiche sur un écran verrouillé.

use chrono::{DateTime, Duration, NaiveDateTime, NaiveTime, Utc};
use ent_auth::Action;
use uuid::Uuid;

use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

fn heure(v: serde_json::Value, defaut: (u32, u32)) -> NaiveTime {
    v.as_str()
        .and_then(|s| NaiveTime::parse_from_str(s, "%H:%M").ok())
        .unwrap_or_else(|| NaiveTime::from_hms_opt(defaut.0, defaut.1, 0).unwrap_or_default())
}

impl PgEnt {
    /// Passe des alertes de l'accueil à l'heure locale `local` de l'établissement. Renvoie le nombre d'envois planifiés.
    pub async fn accueil_alertes(
        &self,
        etab: Uuid,
        local: NaiveDateTime,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let soir = heure(
            crate::structure_etab::structure::parametre(&mut tx, etab, "accueil.alerte_soir_heure")
                .await?,
            (18, 0),
        );
        let retour = heure(
            crate::structure_etab::structure::parametre(&mut tx, etab, "sorties.retour_midi_heure")
                .await?,
            (14, 0),
        );
        let jour = local.date();
        let mut envois = 0;
        if local.time() >= soir {
            let presents: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM ent_accueil_visite
                  WHERE etablissement_id = $1 AND depart_le IS NULL
                    AND (arrivee_le AT TIME ZONE ent_internat_fuseau($1))::date = $2",
            )
            .bind(etab)
            .bind(jour)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if presents > 0 {
                let comptes = self
                    .porteurs_du_droit_conn(&mut tx, etab, Action::AccueilVisiteurs)
                    .await?;
                let corps =
                    format!("{presents} visiteur(s) arrivé(s) aujourd'hui sans départ enregistré.");
                envois += notifier_comptes(
                    &mut tx,
                    &Avis {
                        etablissement_id: etab,
                        kind: "accueil.visiteurs_non_sortis",
                        titre: "Visiteurs non sortis",
                        corps: &corps,
                        eleve_id: None,
                        objet_id: etab,
                        cle: format!("accueil.visiteurs_non_sortis:{jour}"),
                    },
                    &comptes,
                )
                .await?;
            }
        }
        if local.time() >= retour {
            let sorties: Vec<(Uuid, Uuid)> = sqlx::query_as(
                "SELECT id, eleve_id FROM ent_sortie_demande
                  WHERE etablissement_id = $1 AND jour = $2 AND creneau = 'midi' AND statut = 'acceptee'
                    AND annulee_le IS NULL AND sortie_le IS NOT NULL AND retour_le IS NULL LIMIT 200",
            )
            .bind(etab)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            if !sorties.is_empty() {
                let comptes = self
                    .porteurs_du_droit_conn(&mut tx, etab, Action::SortiesGerer)
                    .await?;
                for (id, eleve) in sorties {
                    envois += notifier_comptes(
                        &mut tx,
                        &Avis {
                            etablissement_id: etab,
                            kind: "sorties.retour_manquant",
                            titre: "Élève pas revenu",
                            corps: "Un élève sorti à midi n'est pas rentré à l'heure attendue. Ouvrez ScolIA.",
                            eleve_id: Some(eleve),
                            objet_id: id,
                            cle: format!("sorties.retour_manquant:{id}"),
                        },
                        &comptes,
                    )
                    .await?;
                }
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(envois)
    }
}

impl PgEnt {
    /// AS8 (ACS-238) : une recherche d'élève encore ouverte après le délai réglé prévient la direction, une fois.
    pub async fn accueil_escalader_recherches(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let minutes: i64 = crate::structure_etab::structure::entier(
            &mut tx,
            etab,
            "accueil.recherche_escalade_minutes",
        )
        .await?;
        if minutes == 0 {
            return Ok(0);
        }
        const NOTE: &str = "Direction prévenue automatiquement : recherche toujours ouverte.";
        let ouvertes: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT r.id, r.signale_par FROM ent_accueil_recherche r
              WHERE r.etablissement_id = $1 AND r.cloture_le IS NULL AND r.signale_le <= $2
                AND NOT EXISTS (SELECT 1 FROM ent_accueil_recherche_etape e
                                 WHERE e.etablissement_id = r.etablissement_id AND e.recherche_id = r.id AND e.note = $3)
              FOR UPDATE SKIP LOCKED",
        )
        .bind(etab)
        .bind(maintenant - Duration::minutes(minutes))
        .bind(NOTE)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if ouvertes.is_empty() {
            return Ok(0);
        }
        let comptes = self
            .porteurs_du_droit_conn(&mut tx, etab, Action::AccueilSecuriteValider)
            .await?;
        for (id, auteur) in &ouvertes {
            sqlx::query(
                "INSERT INTO ent_accueil_recherche_etape (id, etablissement_id, recherche_id, code, note, fait_par, fait_le)
                 VALUES ($1,$2,$3,'prevenir_direction',$4,$5,$6)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(NOTE)
            .bind(auteur)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            crate::accueil_as10::remettre(
                &mut tx,
                etab,
                &comptes,
                "accueil.danger",
                "Élève toujours introuvable",
                "Une recherche d'élève reste ouverte. Ouvrez ScolIA.",
                *id,
                &format!("accueil.recherche_escalade:{id}"),
                maintenant,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(ouvertes.len())
    }
}
