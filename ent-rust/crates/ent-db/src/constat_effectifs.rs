//! **Constat d'effectifs figé** (migration 7935) : les élèves présents à une date, comptés par commune de résidence et par
//! niveau, pour justifier les forfaits des collectivités. Un constat ne se modifie pas : on en fige un autre. Les règles
//! de résidence sont celles des listes aux mairies ; les apprentis ne sont pas comptés ; adresse protégée et dossier
//! confidentiel sont comptés à part, sans nom ni commune. L'ENT ne calcule pas le montant dû. Droit `eleves.exporter`.

use std::collections::BTreeMap;

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::obligations::*;
use uuid::Uuid;

use crate::internat_nuit::{db, refus};
use crate::listes_mairie::{adresses_a_la_date, communes_de, dossiers_a_part};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const SANS_NIVEAU: &str = "Niveau non renseigné";

#[derive(sqlx::FromRow)]
struct Ligne {
    eleve_id: Uuid,
    situation: String,
    commune_cog: Option<String>,
    commune: Option<String>,
    niveau: String,
    nom: String,
    prenom: String,
    date_naissance: Option<NaiveDate>,
    fusionne_dans: Option<Uuid>,
}

impl PgEnt {
    pub async fn constat_figer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        arrete_au: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ElevesExporter)
            .await?;
        if arrete_au > domain_eleve::horloge::date_paris(maintenant) {
            return Err(refus(
                "un constat porte sur une date passée ou le jour même",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleves: Vec<(Uuid, Option<String>, Option<i16>)> = sqlx::query_as(
            "SELECT e.id, n.libelle, n.ordre FROM ent_eleve e
               LEFT JOIN LATERAL (
                    SELECT i.niveau_id, i.statut_apprenant FROM ent_eleve_inscription i
                      JOIN ent_annee_scolaire a ON a.etablissement_id = i.etablissement_id AND a.id = i.annee_id
                     WHERE i.etablissement_id = e.etablissement_id AND i.eleve_id = e.id AND i.etat <> 'annulee'
                       AND $2 BETWEEN a.date_debut AND a.date_fin
                     ORDER BY a.date_debut DESC LIMIT 1) i ON TRUE
               LEFT JOIN ent_niveau n ON n.etablissement_id = e.etablissement_id AND n.id = i.niveau_id
              WHERE e.etablissement_id = $1 AND e.status IN ('actif', 'sorti') AND e.fusionne_dans IS NULL
                AND (e.status = 'actif' OR e.date_sortie IS NOT NULL)
                AND (e.date_entree IS NULL OR e.date_entree <= $2) AND (e.date_sortie IS NULL OR e.date_sortie >= $2)
                AND COALESCE(i.statut_apprenant, 'scolaire') = 'scolaire'",
        )
        .bind(etab)
        .bind(arrete_au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if eleves.is_empty() {
            return Err(refus("aucun élève présent à cette date"));
        }
        let ids: Vec<Uuid> = eleves.iter().map(|e| e.0).collect();
        let caches = dossiers_a_part(&mut tx, etab, &ids).await?;
        let mut adresses = adresses_a_la_date(&mut tx, etab, &ids, arrete_au).await?;

        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_eff_constat (id, etablissement_id, arrete_au, fige_par) VALUES ($1,$2,$3,$4)")
            .bind(id)
            .bind(etab)
            .bind(arrete_au)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for (eleve, niveau, ordre) in eleves {
            let communes = communes_de(adresses.remove(&eleve).unwrap_or_default());
            let (situation, commune) = match communes.as_slice() {
                _ if caches.contains(&eleve) => ("a_part", None),
                [] => ("sans_commune", None),
                [a] => ("commune", Some(a)),
                _ => ("alternance", None),
            };
            sqlx::query("INSERT INTO ent_eff_ligne (etablissement_id, constat_id, eleve_id, situation, commune_cog, commune, niveau, niveau_ordre) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)")
                .bind(etab)
                .bind(id)
                .bind(eleve)
                .bind(situation)
                .bind(commune.and_then(|a| a.cog.clone()))
                .bind(commune.and_then(|a| a.commune_libelle.clone()))
                .bind(niveau.unwrap_or_else(|| SANS_NIVEAU.into()))
                .bind(ordre.unwrap_or(i16::MAX))
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn constats_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ConstatResumeDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ElevesExporter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, NaiveDate, DateTime<Utc>, i64)> = sqlx::query_as(
            "SELECT c.id, c.arrete_au, c.fige_le, count(l.eleve_id) FROM ent_eff_constat c
               LEFT JOIN ent_eff_ligne l ON l.etablissement_id = c.etablissement_id AND l.constat_id = c.id
              WHERE c.etablissement_id = $1 GROUP BY c.id ORDER BY c.arrete_au DESC, c.fige_le DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, arrete_au, fige_le, effectif)| ConstatResumeDto {
                id,
                arrete_au,
                fige_le,
                effectif,
            })
            .collect())
    }

    /// Le constat détaillé : la consultation est tracée, comme tout export nominatif.
    pub async fn constat_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ConstatDto, EntDbError> {
        let resume = self
            .constats_for_actor(etab, actor, role)
            .await?
            .into_iter()
            .find(|c| c.id == id)
            .ok_or_else(crate::vie_scolaire::introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Le nom n'est pas figé : il est lu au dossier. Un élève dont le dossier ou l'adresse est devenu protégé depuis le
        // constat n'est plus nommé, ni rattaché à une commune ; la protection posée sur la fiche conservée après une fusion
        // vaut pour la fiche absorbée.
        let lignes: Vec<Ligne> = sqlx::query_as(
            "SELECT l.eleve_id, l.situation, l.commune_cog, l.commune, l.niveau, e.nom, e.prenom, e.date_naissance, e.fusionne_dans
               FROM ent_eff_ligne l
               JOIN ent_eleve e ON e.etablissement_id = l.etablissement_id AND e.id = l.eleve_id
              WHERE l.etablissement_id = $1 AND l.constat_id = $2
              ORDER BY l.niveau_ordre, l.niveau, e.nom, e.prenom",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = lignes
            .iter()
            .flat_map(|l| std::iter::once(l.eleve_id).chain(l.fusionne_dans))
            .collect();
        let caches = dossiers_a_part(&mut tx, etab, &ids).await?;
        tx.commit().await.map_err(db)?;

        let mut communes: BTreeMap<String, CommuneConstatDto> = BTreeMap::new();
        let (mut alternance, mut sans_commune, mut a_part) = (Vec::new(), Vec::new(), 0_i64);
        for l in lignes {
            if caches.contains(&l.eleve_id) || l.fusionne_dans.is_some_and(|f| caches.contains(&f))
            {
                a_part += 1;
                continue;
            }
            let eleve = EleveConstatDto {
                nom: l.nom,
                prenom: l.prenom,
                date_naissance: l.date_naissance,
                niveau: l.niveau.clone(),
            };
            match l.situation.as_str() {
                "commune" => {
                    let cog = l.commune_cog.unwrap_or_default();
                    let c = communes
                        .entry(cog.clone())
                        .or_insert_with(|| CommuneConstatDto {
                            commune_cog: cog,
                            commune: l.commune.unwrap_or_default(),
                            niveaux: Vec::new(),
                            eleves: Vec::new(),
                        });
                    match c.niveaux.iter_mut().find(|n| n.0 == l.niveau) {
                        Some(n) => n.1 += 1,
                        None => c.niveaux.push((l.niveau, 1)),
                    }
                    c.eleves.push(eleve);
                }
                "alternance" => alternance.push(eleve),
                "sans_commune" => sans_commune.push(eleve),
                _ => a_part += 1,
            }
        }
        let mut communes: Vec<CommuneConstatDto> = communes.into_values().collect();
        communes.sort_by(|a, b| (&a.commune, &a.commune_cog).cmp(&(&b.commune, &b.commune_cog)));
        let libelle = format!(
            "Constat d'effectifs par commune arrêté au {}",
            resume.arrete_au
        );
        self.tracer_consultation(
            etab,
            actor,
            role,
            None,
            "constat_effectifs",
            &libelle,
            false,
        )
        .await?;
        Ok(ConstatDto {
            resume,
            communes,
            alternance,
            sans_commune,
            a_traiter_a_part: a_part,
        })
    }
}
