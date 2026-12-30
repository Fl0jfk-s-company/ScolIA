//! **Purges de l'internat** (socle 41, lot I12 ; INT-237 ; `41_INTERNAT.md` §21.3). Migration 7255.
//!
//! Aucune durée propre à l'internat : la durée est celle de la **règle de conservation de l'établissement** (socle 27,
//! `vie.pratique` ; `acc.trace` pour le journal des lectures), ajustable dans ses bornes et **validée** par la personne
//! désignée. Sans règle validée ([`PgEnt::purge_autorisee`]), rien n'est détruit (R-RG1).
//!
//! La purge est un geste humain (`conservation.lots.valider`), jamais une tâche automatique. Un élève **gelé** (contentieux,
//! demande de droit ouverte, discipline) est entièrement écarté ; un cas sans issue, un appel rattaché à un cas ou à un
//! exercice, un événement transmis à la discipline restent. Chaque purge laisse une trace en ajout seul, sans nom.

use crate::internat_nuit::{db, refus};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Months, NaiveDate, Utc};
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::internat_pilotage::PurgeInternatDto;
use serde_json::json;
use uuid::Uuid;

/// (code, catégorie de conservation du socle 27).
pub const CATEGORIES_PURGE: [(&str, &str); 6] = [
    ("appels", "vie.pratique"),
    ("liaison", "vie.pratique"),
    ("cas", "vie.pratique"),
    ("evenements", "vie.pratique"),
    ("absences_sorties", "vie.pratique"),
    ("journal_lectures", "acc.trace"),
];

/// Date limite (incluse) de ce qui est échu. Journal des lectures : à compter de la lecture. Le reste : à compter de la
/// fin de l'année scolaire (31 août) ; on rend le dernier 31 août dont le délai est entièrement écoulé.
pub(crate) fn date_limite(categorie: &str, aujourd_hui: NaiveDate, mois: u32) -> Option<NaiveDate> {
    if categorie == "journal_lectures" {
        return aujourd_hui
            .checked_sub_months(Months::new(mois))?
            .pred_opt();
    }
    let mut annee = aujourd_hui.year();
    loop {
        let fin = NaiveDate::from_ymd_opt(annee, 8, 31)?;
        if fin.checked_add_months(Months::new(mois))? < aujourd_hui {
            return Some(fin);
        }
        annee -= 1;
    }
}

/// Condition « élève non gelé » (`$1` établissement).
pub(crate) fn libre(colonne: &str) -> String {
    format!(
        "(NOT EXISTS (SELECT 1 FROM cons_gel g WHERE g.etablissement_id = $1 AND g.objet_type = 'eleve' AND g.objet_id = {colonne} AND g.leve_le IS NULL) \
          AND NOT COALESCE(public.ent_dis_eleve_gele($1, {colonne}), false))"
    )
}

/// Les suppressions d'une catégorie, enfants d'abord : (table, condition sur `$1` établissement et `$2` date limite).
/// La même liste sert à l'aperçu (compte) et à l'exécution.
fn etapes(categorie: &str) -> Vec<(&'static str, String)> {
    match categorie {
        "appels" => {
            let appels = format!(
                "SELECT a.id FROM ent_internat_appel a WHERE a.etablissement_id = $1 AND a.nuit <= $2 \
                 AND NOT EXISTS (SELECT 1 FROM ent_internat_cas c WHERE c.etablissement_id = $1 AND c.appel_id = a.id) \
                 AND NOT EXISTS (SELECT 1 FROM ent_internat_exercice x WHERE x.etablissement_id = $1 AND x.appel_id = a.id) \
                 AND NOT EXISTS (SELECT 1 FROM ent_internat_appel_attendu t WHERE t.etablissement_id = $1 AND t.appel_id = a.id AND NOT {}) \
                 AND NOT EXISTS (SELECT 1 FROM ent_internat_presence_fait f WHERE f.etablissement_id = $1 AND f.appel_id = a.id AND NOT {})",
                libre("t.eleve_id"),
                libre("f.eleve_id"),
            );
            vec![
                (
                    "ent_internat_presence_fait",
                    format!("etablissement_id = $1 AND ((appel_id IS NULL AND nuit <= $2 AND {}) OR appel_id IN ({appels}))", libre("ent_internat_presence_fait.eleve_id")),
                ),
                ("ent_internat_appel_attendu", format!("etablissement_id = $1 AND appel_id IN ({appels})")),
                ("ent_internat_appel", format!("etablissement_id = $1 AND id IN ({appels})")),
                ("ent_internat_presence", format!("etablissement_id = $1 AND jour <= $2 AND {}", libre("ent_internat_presence.eleve_id"))),
                ("ent_internat_appel_rappel", "etablissement_id = $1 AND nuit <= $2".to_string()),
                (
                    "ent_internat_transmission",
                    format!("etablissement_id = $1 AND nuit <= $2 AND NOT EXISTS (SELECT 1 FROM unnest(ent_internat_transmission.eleves_absents) e(id) WHERE NOT {})", libre("e.id")),
                ),
            ]
        }
        "liaison" => {
            let faits = format!(
                "SELECT l.id FROM ent_internat_liaison l WHERE l.etablissement_id = $1 AND l.nuit <= $2 AND {}",
                libre("l.eleve_id")
            );
            vec![
                ("ent_internat_bilan_ligne", format!("etablissement_id = $1 AND liaison_id IN ({faits})")),
                ("ent_internat_liaison_fait", format!("etablissement_id = $1 AND liaison_id IN ({faits})")),
                ("ent_internat_liaison", format!("etablissement_id = $1 AND id IN ({faits})")),
            ]
        }
        "cas" => {
            let cas = format!(
                "SELECT c.id FROM ent_internat_cas c WHERE c.etablissement_id = $1 AND c.nuit <= $2 AND c.issue IS NOT NULL AND {}",
                libre("c.eleve_id")
            );
            vec![
                ("ent_internat_cas_etape", format!("etablissement_id = $1 AND cas_id IN ({cas})")),
                ("ent_internat_cas", format!("etablissement_id = $1 AND id IN ({cas})")),
            ]
        }
        "evenements" => {
            let evts = format!(
                "SELECT v.id FROM ent_internat_evenement v WHERE v.etablissement_id = $1 AND v.nuit <= $2 AND v.transmis_13_le IS NULL \
                 AND NOT EXISTS (SELECT 1 FROM ent_internat_evenement_participant p WHERE p.etablissement_id = $1 AND p.evenement_id = v.id \
                                    AND p.eleve_id IS NOT NULL AND NOT {})",
                libre("p.eleve_id")
            );
            vec![
                ("ent_internat_evenement_complement", format!("etablissement_id = $1 AND evenement_id IN ({evts})")),
                ("ent_internat_evenement_participant", format!("etablissement_id = $1 AND evenement_id IN ({evts})")),
                ("ent_internat_evenement", format!("etablissement_id = $1 AND id IN ({evts})")),
            ]
        }
        "absences_sorties" => {
            let absences = format!(
                "SELECT b.id FROM ent_internat_absence b WHERE b.etablissement_id = $1 AND b.au_nuit <= $2 AND {}",
                libre("b.eleve_id")
            );
            let sorties = format!(
                "SELECT s.id FROM ent_internat_sortie s WHERE s.etablissement_id = $1 AND (s.fin_ajustee AT TIME ZONE 'Europe/Paris')::date <= $2 AND {}",
                libre("s.eleve_id")
            );
            vec![
                ("ent_internat_i3_fait", format!("etablissement_id = $1 AND (absence_id IN ({absences}) OR sortie_id IN ({sorties}))")),
                ("ent_internat_absence", format!("etablissement_id = $1 AND id IN ({absences})")),
                ("ent_internat_sortie", format!("etablissement_id = $1 AND id IN ({sorties})")),
                ("ent_internat_permission", format!("etablissement_id = $1 AND nuit <= $2 AND {}", libre("ent_internat_permission.eleve_id"))),
            ]
        }
        "journal_lectures" => vec![(
            "ent_internat_lecture_sensible",
            format!(
                "etablissement_id = $1 AND (a AT TIME ZONE 'Europe/Paris')::date <= $2 AND (eleve_id IS NULL OR {}) \
                 AND NOT EXISTS (SELECT 1 FROM unnest(ent_internat_lecture_sensible.eleve_ids) e(id) WHERE NOT {})",
                libre("ent_internat_lecture_sensible.eleve_id"),
                libre("e.id"),
            ),
        )],
        _ => Vec::new(),
    }
}

impl PgEnt {
    /// La durée validée par l'établissement (mois), ou `None` : rien ne se purge.
    pub(crate) async fn internat_duree_validee(
        &self,
        etab: Uuid,
        categorie_cons: &str,
    ) -> Result<Option<u32>, EntDbError> {
        if !self.purge_autorisee(etab, categorie_cons).await? {
            return Ok(None);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mois: Option<i32> = sqlx::query_scalar(
            "SELECT COALESCE(utilite_mois, 0) + COALESCE(intermediaire_mois, 0) FROM cons_regle \
              WHERE etablissement_id = $1 AND categorie_code = $2 AND etat = 'validee' AND sort_final = 'destruction' \
              ORDER BY version DESC LIMIT 1",
        )
        .bind(etab)
        .bind(categorie_cons)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(mois.and_then(|m| u32::try_from(m).ok()).filter(|m| *m > 0))
    }

    /// Ce que la purge ferait, catégorie par catégorie, sans rien détruire.
    pub async fn internat_purges_apercu_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<PurgeInternatDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ConservationLotsValider)
            .await?;
        let jour = domain_eleve::horloge::date_paris(maintenant);
        let mut sortie = Vec::new();
        for (categorie, cons) in CATEGORIES_PURGE {
            let mois = self.internat_duree_validee(etab, cons).await?;
            let limite = mois.and_then(|m| date_limite(categorie, jour, m));
            let mut lignes = 0i64;
            if let Some(limite) = limite {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                for (table, condition) in etapes(categorie) {
                    let n: i64 = sqlx::query_scalar(&format!(
                        "SELECT count(*) FROM {table} WHERE {condition}"
                    ))
                    .bind(etab)
                    .bind(limite)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db)?;
                    lignes += n;
                }
                tx.commit().await.map_err(db)?;
            }
            sortie.push(PurgeInternatDto {
                categorie: categorie.to_string(),
                duree_mois: mois.and_then(|m| i32::try_from(m).ok()),
                jusqu_au: limite,
                lignes,
            });
        }
        Ok(sortie)
    }

    /// Exécute la purge d'une catégorie échue (une personne la demande), dans une seule transaction avec sa trace.
    pub async fn internat_purger_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        categorie: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<PurgeInternatDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ConservationLotsValider)
            .await?;
        let Some((categorie, cons)) = CATEGORIES_PURGE
            .iter()
            .copied()
            .find(|(c, _)| *c == categorie)
        else {
            return Err(refus("catégorie de purge inconnue"));
        };
        let Some(mois) = self.internat_duree_validee(etab, cons).await? else {
            return Err(refus(
                "aucune règle de conservation validée : rien n'est détruit",
            ));
        };
        let jour = domain_eleve::horloge::date_paris(maintenant);
        let Some(limite) = date_limite(categorie, jour, mois) else {
            return Err(refus("durée de conservation inexploitable"));
        };
        // Les demandes de droit ouvertes protègent les données de leur élève.
        self.conservation_synchroniser_gels_demandes(etab, jour)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        crate::conservation_effacement::verrouiller_destruction(&mut tx, etab).await?;
        sqlx::query("SELECT set_config('ent.internat_purge', 'on', true)")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let mut lignes = 0u64;
        for (table, condition) in etapes(categorie) {
            lignes += sqlx::query(&format!("DELETE FROM {table} WHERE {condition}"))
                .bind(etab)
                .bind(limite)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected();
        }
        sqlx::query("SELECT set_config('ent.internat_purge', 'off', true)")
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let lignes = i64::try_from(lignes).unwrap_or(i64::MAX);
        let duree = i32::try_from(mois).unwrap_or(i32::MAX);
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_internat_purge (id, etablissement_id, categorie, jusqu_au, duree_mois, nb_lignes, fait_par) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(categorie)
        .bind(limite)
        .bind(duree)
        .bind(lignes)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        crate::finances::publier(
            &mut tx,
            etab,
            types::INTERNAT_PURGE,
            AggregateKind::Internat,
            id,
            None,
            json!({ "categorie": categorie, "jusqu_au": limite, "lignes": lignes }),
            None,
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(PurgeInternatDto {
            categorie: categorie.to_string(),
            duree_mois: Some(duree),
            jusqu_au: Some(limite),
            lignes,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).expect("date")
    }

    #[test]
    fn la_limite_attend_la_fin_de_l_annee_scolaire_puis_le_delai() {
        // Année 2024-2025 finie le 31/08/2025 : avec 24 mois, elle n'échoit qu'après le 31/08/2027.
        assert_eq!(
            date_limite("appels", d(2027, 8, 31), 24),
            Some(d(2024, 8, 31))
        );
        assert_eq!(
            date_limite("appels", d(2027, 9, 1), 24),
            Some(d(2025, 8, 31))
        );
    }

    #[test]
    fn le_journal_compte_depuis_la_lecture() {
        assert_eq!(
            date_limite("journal_lectures", d(2026, 12, 27), 12),
            Some(d(2025, 12, 26))
        );
    }

    #[test]
    fn chaque_categorie_a_des_etapes_qui_portent_la_date() {
        for (c, _) in CATEGORIES_PURGE {
            let e = etapes(c);
            assert!(!e.is_empty(), "{c}");
            assert!(
                e.iter()
                    .all(|(_, cond)| cond.contains("$1") && cond.contains("$2")),
                "{c}"
            );
            assert!(
                e.iter()
                    .all(|(table, _)| table.starts_with("ent_internat_")),
                "{c}"
            );
        }
    }
}
