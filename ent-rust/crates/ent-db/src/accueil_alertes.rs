//! Accueil (socle 14) : deux alertes automatiques, idempotentes, portées par la tâche horaire de l'accueil.
//!
//! * **alerte du soir** (ACS-212, CAS-43) : à l'heure réglée, les visiteurs arrivés aujourd'hui et non sortis ;
//! * **non-retour** (ACS-154) : un élève sorti pour la pause de midi et pas revenu à l'heure réglée.
//!
//! Aucun nom dans le texte de l'avis : il s'affiche sur un écran verrouillé.

use chrono::{NaiveDateTime, NaiveTime};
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
    pub async fn accueil_alertes(&self, etab: Uuid, local: NaiveDateTime) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let soir = heure(
            crate::structure_etab::structure::parametre(&mut tx, etab, "accueil.alerte_soir_heure").await?,
            (18, 0),
        );
        let retour = heure(
            crate::structure_etab::structure::parametre(&mut tx, etab, "sorties.retour_midi_heure").await?,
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
                let comptes = self.porteurs_du_droit_conn(&mut tx, etab, Action::AccueilVisiteurs).await?;
                let corps = format!("{presents} visiteur(s) arrivé(s) aujourd'hui sans départ enregistré.");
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
                let comptes = self.porteurs_du_droit_conn(&mut tx, etab, Action::SortiesGerer).await?;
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
