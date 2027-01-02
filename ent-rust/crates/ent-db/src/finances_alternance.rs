//! Garde alternée (socle 24, F6, FAC-219, S-179, CF-76) : quand l'option est activée pour un élève, une consommation datée
//! (repas, activité d'un jour) va au parent qui l'héberge ce jour-là, selon le calendrier de résidence du dossier.
//!
//! * seul un **payeur déjà désigné** peut recevoir la consommation entière : la garde ne crée jamais de dette nouvelle (R-F30) ;
//! * jour sans parent unique (calendrier libre, échange contesté, grand-parent) : répartition habituelle en pourcentages ;
//! * la facture annuelle (forfaits, scolarité) n'est pas touchée.

use chrono::NaiveDate;
use domain_eleve::residence::FoyerDuJour;
use ent_auth::Action;
use ent_types::finances::{AlternanceConsoBody, AlternanceConsoDto};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{aujourd_hui, db, introuvable};
use crate::finances_calcul as calcul;
use crate::service::{EntDbError, PgEnt};

pub(crate) async fn alternance_active(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<bool, EntDbError> {
    let (actif,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_fin_alternance_conso WHERE etablissement_id = $1 AND eleve_id = $2 AND actif)",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(actif)
}

/// Le payeur désigné qui héberge l'élève ce jour-là, s'il n'y en a qu'un.
pub(crate) async fn payeur_du_jour(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
    parts: &[(Uuid, i64)],
) -> Result<Option<Uuid>, EntDbError> {
    Ok(
        match crate::dossier_personnes::foyer_du_jour_tx(conn, etab, eleve, jour).await? {
            FoyerDuJour::Un(f) if parts.iter().any(|p| p.0 == f) => Some(f),
            _ => None,
        },
    )
}

/// Montant dû par chaque compte : les unités d'un jour au parent de ce jour, les autres selon les pourcentages.
pub(crate) fn imputer(
    jours: &[(Option<Uuid>, i64)],
    parts: &[(Uuid, i64)],
    prix: i64,
) -> Vec<(Uuid, i64)> {
    let communes: i64 = jours.iter().filter(|j| j.0.is_none()).map(|j| j.1).sum();
    let mut montants = calcul::repartir(prix.saturating_mul(communes), parts);
    for (foyer, n) in jours.iter().filter_map(|j| j.0.map(|f| (f, j.1))) {
        if let Some(m) = montants.iter_mut().find(|m| m.0 == foyer) {
            m.1 = m.1.saturating_add(prix.saturating_mul(n));
        }
    }
    montants
}

async fn lire(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<AlternanceConsoDto, EntDbError> {
    let (connu, garde_alternee): (bool, bool) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2),
                EXISTS (SELECT 1 FROM ent_eleve_residence WHERE etablissement_id = $1 AND eleve_id = $2
                          AND mode = 'alternee' AND (au IS NULL OR au >= $3))",
    )
    .bind(etab)
    .bind(eleve)
    .bind(aujourd_hui())
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if !connu {
        return Err(introuvable());
    }
    let actif = alternance_active(conn, etab, eleve).await?;
    Ok(AlternanceConsoDto {
        actif,
        garde_alternee,
    })
}

impl PgEnt {
    pub async fn alternance_conso_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<AlternanceConsoDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationEngagements)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        let dto = lire(&mut tx, etab, eleve).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    pub async fn regler_alternance_conso_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        b: &AlternanceConsoBody,
    ) -> Result<AlternanceConsoDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationEngagements)
            .await?;
        let mut tx = self.fin_tx(etab).await?;
        lire(&mut tx, etab, eleve).await?;
        // Personne ne règle la répartition de son propre enfant.
        let foyers: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT foyer_id FROM ent_eleve_residence WHERE etablissement_id = $1 AND eleve_id = $2",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for f in foyers {
            crate::paiements_reglement::exiger_compte_d_un_tiers(&mut tx, etab, actor, f).await?;
        }
        sqlx::query(
            "INSERT INTO ent_fin_alternance_conso (etablissement_id, eleve_id, actif, maj_par) VALUES ($1, $2, $3, $4)
             ON CONFLICT (etablissement_id, eleve_id) DO UPDATE SET actif = EXCLUDED.actif, maj_par = EXCLUDED.maj_par, maj_le = now()",
        )
        .bind(etab)
        .bind(eleve)
        .bind(b.actif)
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
                "alternance.conso",
                "eleve",
            )
            .detail(&format!(
                "consommations selon la garde : {} (élève {})",
                if b.actif { "activé" } else { "désactivé" },
                &eleve.simple().to_string()[..8]
            )),
        )
        .await?;
        let dto = lire(&mut tx, etab, eleve).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }
}

#[cfg(test)]
mod tests {
    use super::imputer;
    use uuid::Uuid;

    #[test]
    fn les_jours_de_garde_vont_au_parent_les_autres_se_partagent() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let parts = [(a, 5_000), (b, 5_000)];
        let jours = [(Some(a), 3), (Some(b), 1), (None, 2)];
        assert_eq!(imputer(&jours, &parts, 500), vec![(a, 2_000), (b, 1_000)]);
        assert_eq!(
            imputer(&[(Some(b), 4)], &parts, 500),
            vec![(a, 0), (b, 2_000)]
        );
    }
}
