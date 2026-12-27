//! Socle 43, PS8 : reconduction des activités à la rentrée. Aperçu (tout est rejoué puis annulé) puis confirmation.
//! La nouvelle activité est en brouillon, avec ses règles ; les inscrits repris **doivent être autorisés de nouveau**
//! (aucun accord ne se reporte d'une année sur l'autre) et ne consomment pas de place avant.

use chrono::{Datelike, NaiveDate};
use ent_auth::Action;
use ent_types::periscolaire_regles::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::dossier_personnes::aujourdhui_tx;
use crate::periscolaire::journal_tx;
use crate::periscolaire_regles::critere_manquant_tx;
use crate::personnels::{db, ecriture, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Code de la nouvelle activité : le code sans millésime, suivi de l'année de début, en 40 caractères au plus.
pub(crate) fn code_reconduit(code: &str, annee: i32) -> String {
    let base = match code.rsplit_once('_') {
        Some((b, s))
            if s.len() == 4
                && s.starts_with("20")
                && s.chars().all(|c| c.is_ascii_digit())
                && !b.is_empty() =>
        {
            b
        }
        _ => code,
    };
    let base: String = base.chars().take(35).collect();
    format!("{base}_{annee}")
}

async fn reconduire_une_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    source: Uuid,
    b: &ReconduireBody,
    jour: NaiveDate,
) -> Result<ReconductionActiviteDto, EntDbError> {
    let l: Option<(String, String, String)> = sqlx::query_as(
        "SELECT code, libelle, etat FROM ent_per_activite WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(source)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let mut r = ReconductionActiviteDto {
        source_id: source,
        libelle: String::new(),
        code: String::new(),
        nouvelle_id: None,
        refus: None,
        reprises: 0,
        ecartes: 0,
    };
    let Some((code, libelle, etat)) = l else {
        r.refus = Some("introuvable".into());
        return Ok(r);
    };
    r.libelle = libelle;
    r.code = code_reconduit(&code, b.du.year());
    if etat == "annulee" {
        r.refus = Some("annulee".into());
        return Ok(r);
    }
    let (deja, pris): (bool, bool) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_per_activite WHERE etablissement_id = $1 AND reconduite_de = $2 AND du = $3 AND etat <> 'annulee'),
                EXISTS (SELECT 1 FROM ent_per_activite WHERE etablissement_id = $1 AND code = $4)",
    )
    .bind(etab).bind(source).bind(b.du).bind(&r.code).fetch_one(&mut *conn).await.map_err(db)?;
    if deja || pris {
        r.refus = Some(if deja { "deja_reconduite" } else { "code_pris" }.into());
        return Ok(r);
    }
    let id = Uuid::new_v4();
    // Le responsable n'est reconduit que s'il est toujours dans l'établissement ; le tirage est à refaire.
    sqlx::query(
        "INSERT INTO ent_per_activite (id, etablissement_id, code, libelle, nature, site_id, responsable_agent_id, places, jours,
                                       heure_debut, heure_fin, du, au, tarif_centimes, cree_par, organisateur_id, payeur,
                                       accord_objet_code, accord_usage_code, attribution, reconduite_de)
         SELECT $3, etablissement_id, $4, libelle, nature, site_id, responsable_agent_id, places, jours, heure_debut, heure_fin, $5, $6,
                tarif_centimes, $7, organisateur_id, payeur, accord_objet_code, accord_usage_code, attribution, id
           FROM ent_per_activite WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab).bind(source).bind(id).bind(&r.code).bind(b.du).bind(b.au).bind(actor)
    .execute(&mut *conn).await.map_err(ecriture)?;
    sqlx::query(
        "INSERT INTO ent_per_critere (id, etablissement_id, activite_id, nature, reference_id, valeur)
         SELECT gen_random_uuid(), etablissement_id, $3, nature, reference_id, valeur FROM ent_per_critere WHERE etablissement_id = $1 AND activite_id = $2",
    )
    .bind(etab).bind(source).bind(id).execute(&mut *conn).await.map_err(ecriture)?;
    r.nouvelle_id = Some(id);
    if b.avec_inscriptions {
        let eleves: Vec<(Uuid, bool)> = sqlx::query_as(
            "SELECT DISTINCT i.eleve_id, (e.date_sortie IS NOT NULL AND e.date_sortie <= $3)
               FROM ent_per_inscription i JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id AND e.id = i.eleve_id
              WHERE i.etablissement_id = $1 AND i.activite_id = $2 AND (i.etat = 'inscrit' OR i.retire_motif = 'fin_activite')
              ORDER BY i.eleve_id",
        )
        .bind(etab).bind(source).bind(b.du).fetch_all(&mut *conn).await.map_err(db)?;
        let au_jour = b.du.max(jour);
        for (eleve, sorti) in eleves {
            if sorti
                || critere_manquant_tx(&mut *conn, etab, id, eleve, au_jour)
                    .await?
                    .is_some()
            {
                r.ecartes += 1;
                continue;
            }
            sqlx::query("INSERT INTO ent_per_inscription (id, etablissement_id, activite_id, eleve_id, etat, demande_par) VALUES ($1, $2, $3, $4, 'attente_autorisation', $5)")
                .bind(Uuid::new_v4()).bind(etab).bind(id).bind(eleve).bind(actor)
                .execute(&mut *conn).await.map_err(ecriture)?;
            r.reprises += 1;
        }
    }
    Ok(r)
}

impl PgEnt {
    pub async fn reconduire_activites_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ReconduireBody,
    ) -> Result<ResultatReconductionDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        if b.activite_ids.is_empty()
            || b.activite_ids.len() > 200
            || b.au < b.du
            || (b.au - b.du).num_days() > 400
        {
            return Err(invalide(
                "Reconduction invalide (1 à 200 activités, période de 400 jours au plus).",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let mut activites = Vec::new();
        let mut vues = std::collections::HashSet::new();
        for source in b.activite_ids.iter().filter(|x| vues.insert(**x)) {
            activites.push(reconduire_une_tx(&mut tx, etab, actor, *source, b, jour).await?);
        }
        if b.apercu {
            tx.rollback().await.map_err(db)?;
            for a in &mut activites {
                a.nouvelle_id = None;
            }
        } else {
            let n = activites.iter().filter(|a| a.nouvelle_id.is_some()).count();
            journal_tx(
                &mut tx,
                etab,
                None,
                "activite_reconduction",
                "Activités reconduites",
                json!({ "activites": n, "du": b.du }),
                actor,
            )
            .await?;
            tx.commit().await.map_err(db)?;
        }
        Ok(ResultatReconductionDto {
            applique: !b.apercu,
            activites,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_millesime() {
        assert_eq!(code_reconduit("echecs", 2027), "echecs_2027");
        assert_eq!(code_reconduit("echecs_2026", 2027), "echecs_2027");
        assert_eq!(code_reconduit(&"a".repeat(40), 2027).len(), 40);
    }
}
