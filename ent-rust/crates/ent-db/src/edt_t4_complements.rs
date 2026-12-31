//! Socle 10, lot T4, compléments : état du remplacement d'une absence longue (EDT-228, R-E35), accusé d'un
//! changement de moins de 24 h et alerte de la vie scolaire (EDT-238), écran du hall (EDT-217, R-E26),
//! relevé des lectures de localisation (EDT-218).

use std::collections::HashMap;

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use ent_auth::{Action, Role};
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::edt_abonnements::{decouper_jeton, empreinte};
use crate::ref_commun::{db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};

// ───── Absence longue : ce que l'élève et sa famille lisent ─────

/// Pour chaque `(professeur, jour)` d'une absence longue suivie (module 15), la phrase affichée à la place du
/// motif : jamais « absent », jamais la raison.
pub(crate) async fn etats_remplacement_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    profs: &[Uuid],
    du: NaiveDate,
    au: NaiveDate,
) -> Result<HashMap<(Uuid, NaiveDate), String>, EntDbError> {
    if profs.is_empty() {
        return Ok(HashMap::new());
    }
    #[derive(FromRow)]
    struct L {
        prof: Uuid,
        jour: NaiveDate,
        etape: String,
        a_partir_du: Option<NaiveDate>,
        suppleant: Option<String>,
    }
    let lignes: Vec<L> = sqlx::query_as(
        "SELECT p.user_id AS prof, j::date AS jour, r.etape, r.a_partir_du,
                NULLIF(trim(coalesce(sp.prenom, '') || ' ' || coalesce(sp.nom, '')), '') AS suppleant
           FROM ent_absp_remplacement r
           JOIN ent_absp_absence a ON a.etablissement_id = r.etablissement_id AND a.id = r.absence_id
           JOIN ent_agent ag ON ag.etablissement_id = a.etablissement_id AND ag.id = a.agent_id
           JOIN ent_personne p ON p.etablissement_id = ag.etablissement_id AND p.id = ag.personne_id
           LEFT JOIN ent_agent s ON s.etablissement_id = r.etablissement_id AND s.id = r.suppleant_agent_id
           LEFT JOIN ent_personne sp ON sp.etablissement_id = s.etablissement_id AND sp.id = s.personne_id
           CROSS JOIN generate_series($3::date, $4::date, interval '1 day') j
          WHERE r.etablissement_id = $1 AND p.user_id = ANY($2) AND r.etape <> 'termine'
            AND a.etat NOT IN ('refusee', 'annulee', 'signalee')
            AND (a.debut AT TIME ZONE 'Europe/Paris')::date <= j::date
            AND (a.fin AT TIME ZONE 'Europe/Paris' - interval '1 second')::date >= j::date",
    )
    .bind(etab)
    .bind(profs)
    .bind(du)
    .bind(au)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(lignes
        .into_iter()
        .map(|l| {
            (
                (l.prof, l.jour),
                phrase_remplacement(&l.etape, l.suppleant.as_deref(), l.a_partir_du, l.jour),
            )
        })
        .collect())
}

pub(crate) fn phrase_remplacement(
    etape: &str,
    suppleant: Option<&str>,
    a_partir_du: Option<NaiveDate>,
    jour: NaiveDate,
) -> String {
    match (etape, suppleant, a_partir_du) {
        ("nomme" | "en_cours", Some(n), Some(d)) if jour < d => {
            format!("Remplacé par {n} à partir du {}", d.format("%d/%m"))
        }
        ("nomme" | "en_cours", Some(n), _) => format!("Remplacé par {n}"),
        _ => "Remplacement en recherche".to_string(),
    }
}

// ───── Accusé d'un changement de dernière minute ─────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, FromRow)]
pub struct ChangementAConfirmer {
    pub modification_id: Uuid,
    /// `intervenant` (remplacement), `changement_lieu`, `changement_horaire`, `deplacement`, `ajout`.
    pub type_changement: String,
    pub jour: NaiveDate,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub classe: String,
    pub matiere_libelle: String,
    pub salle: Option<String>,
    pub vu_le: Option<DateTime<Utc>>,
}

/// Changements décidés moins de 24 h avant une séance encore à venir, avec l'intervenant concerné.
const CHANGEMENTS_TARDIFS: &str = "
    SELECT m.id AS modification_id, m.type AS type_changement, s.jour, s.heure_debut, s.heure_fin, s.classe,
           s.matiere_libelle, s.salle, s.debut_utc, coalesce(s.remplacant_user_id, s.prof_user_id) AS agent_user_id
      FROM ent_edt_modification m
      JOIN ent_edt_seance s ON s.etablissement_id = m.etablissement_id
                           AND s.id = coalesce(m.seance_arrivee_id, m.seance_id)
     WHERE m.etablissement_id = $1 AND m.levee_le IS NULL AND NOT m.passe
       AND m.type IN ('intervenant', 'changement_lieu', 'changement_horaire', 'deplacement', 'ajout')
       AND s.etat IN ('prevue', 'modifiee', 'ajoutee')
       AND s.debut_utc > $2 AND m.cree_le > s.debut_utc - interval '24 hours'
       AND m.cree_par <> coalesce(s.remplacant_user_id, s.prof_user_id)";

impl PgEnt {
    /// Mes changements de moins de 24 h (les miens seulement), confirmés ou non.
    pub async fn edt_changements_a_confirmer(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<ChangementAConfirmer>, EntDbError> {
        if !crate::edt_admin::est_personnel(a.role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id).await?;
        let sql = format!(
            "SELECT c.modification_id, c.type_changement, c.jour, c.heure_debut, c.heure_fin, c.classe,
                    c.matiere_libelle, c.salle, x.vu_le
               FROM ({CHANGEMENTS_TARDIFS}) c
               LEFT JOIN ent_edt_accuse x ON x.etablissement_id = $1 AND x.modification_id = c.modification_id
                                          AND x.agent_user_id = c.agent_user_id
              WHERE c.agent_user_id = $3
              ORDER BY c.debut_utc"
        );
        sqlx::query_as::<_, ChangementAConfirmer>(&sql)
            .bind(a.etablissement_id)
            .bind(Utc::now())
            .bind(a.user_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }

    /// « J'ai vu » : seul l'intervenant concerné le dit. Idempotent.
    pub async fn edt_confirmer_changement(
        &self,
        a: &Acteur<'_>,
        modification_id: Uuid,
    ) -> Result<(), EntDbError> {
        let mien = self
            .edt_changements_a_confirmer(a)
            .await?
            .iter()
            .any(|c| c.modification_id == modification_id);
        if !mien {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id).await?;
        sqlx::query(
            "INSERT INTO ent_edt_accuse (etablissement_id, modification_id, agent_user_id, vu_le)
             VALUES ($1,$2,$3, now())
             ON CONFLICT (etablissement_id, modification_id, agent_user_id)
             DO UPDATE SET vu_le = coalesce(ent_edt_accuse.vu_le, now())",
        )
        .bind(a.etablissement_id)
        .bind(modification_id)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Passage périodique : une heure avant la séance, sans accusé, la vie scolaire est alertée (une seule fois).
    pub async fn edt_alerter_non_accuses(
        &self,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let mut total = 0;
        for etab in etablissements_systeme(self.pool(), ContexteSysteme::JobPlanifie("edt_accuses"))
            .await
            .map_err(db)?
        {
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            #[derive(FromRow)]
            struct L {
                modification_id: Uuid,
                agent_user_id: Uuid,
                heure_debut: NaiveTime,
                classe: String,
            }
            let sql = format!(
                "SELECT c.modification_id, c.agent_user_id, c.heure_debut, c.classe
                   FROM ({CHANGEMENTS_TARDIFS}) c
                   LEFT JOIN ent_edt_accuse x ON x.etablissement_id = $1 AND x.modification_id = c.modification_id
                                              AND x.agent_user_id = c.agent_user_id
                  WHERE c.debut_utc <= $2 + interval '1 hour' AND x.vu_le IS NULL AND x.alerte_le IS NULL"
            );
            let en_retard: Vec<L> = sqlx::query_as(&sql)
                .bind(etab)
                .bind(maintenant)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
            if en_retard.is_empty() {
                continue;
            }
            let vie_scolaire: Vec<Uuid> = sqlx::query_scalar(
                "SELECT DISTINCT user_id FROM ent_membership WHERE etablissement_id = $1 AND role = 'cpe'",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let ids: Vec<Uuid> = en_retard.iter().map(|l| l.agent_user_id).collect();
            let noms = self.noms_publics(etab, &ids).await?;
            for l in en_retard {
                sqlx::query(
                    "INSERT INTO ent_edt_accuse (etablissement_id, modification_id, agent_user_id, alerte_le)
                     VALUES ($1,$2,$3,$4)
                     ON CONFLICT (etablissement_id, modification_id, agent_user_id) DO UPDATE SET alerte_le = $4",
                )
                .bind(etab)
                .bind(l.modification_id)
                .bind(l.agent_user_id)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                let qui = noms
                    .get(&l.agent_user_id)
                    .map(String::as_str)
                    .unwrap_or("L'intervenant");
                let corps = format!(
                    "{qui} n'a pas confirmé le changement du cours de {} à {}.",
                    l.classe,
                    l.heure_debut.format("%H:%M")
                );
                let avis = crate::notif_modules::Avis {
                    etablissement_id: etab,
                    kind: "edt.changement_non_accuse",
                    titre: "Changement non vu",
                    corps: &corps,
                    eleve_id: None,
                    objet_id: l.modification_id,
                    cle: format!("accuse:{}:{}", l.modification_id, l.agent_user_id),
                };
                crate::notif_modules::notifier_comptes(&mut tx, &avis, &vie_scolaire).await?;
                total += 1;
            }
            tx.commit().await.map_err(db)?;
        }
        Ok(total)
    }
}

// ───── Écran du hall ─────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, FromRow)]
pub struct AffichageHall {
    pub id: Uuid,
    pub libelle: String,
    pub cree_le: DateTime<Utc>,
    pub revoque_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AffichageCree {
    pub affichage: AffichageHall,
    /// Montré une seule fois : adresse de la page à ouvrir sur l'écran.
    pub jeton: String,
}

/// Une ligne du hall : ni nom de personnel, ni motif, ni élève (R-E26).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, FromRow)]
pub struct LigneHall {
    pub classe: String,
    pub matiere_libelle: String,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    /// `annulee`, `non_assuree`, `deplacee`, `salle`, `ajoutee`, `remplacee`.
    pub etat: String,
    pub salle: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EcranHall {
    pub jour: NaiveDate,
    pub lignes: Vec<LigneHall>,
}

impl PgEnt {
    pub async fn edt_affichages(&self, a: &Acteur<'_>) -> Result<Vec<AffichageHall>, EntDbError> {
        self.exiger_edt(a, Action::EdtPublier).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id).await?;
        sqlx::query_as(
            "SELECT id, libelle, cree_le, revoque_le FROM ent_edt_affichage_jeton
              WHERE etablissement_id = $1 ORDER BY cree_le DESC LIMIT 50",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    pub async fn edt_affichage_creer(
        &self,
        a: &Acteur<'_>,
        libelle: &str,
    ) -> Result<AffichageCree, EntDbError> {
        self.exiger_edt(a, Action::EdtPublier).await?;
        let libelle = libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 80 {
            return Err(invalide());
        }
        let etab = a.etablissement_id;
        let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let affichage: AffichageHall = sqlx::query_as(
            "INSERT INTO ent_edt_affichage_jeton (id, etablissement_id, libelle, empreinte, cree_par)
             VALUES ($1,$2,$3,$4,$5) RETURNING id, libelle, cree_le, revoque_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(libelle)
        .bind(empreinte(&secret))
        .bind(a.user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(AffichageCree {
            affichage,
            jeton: format!("{}-{}", etab.simple(), secret),
        })
    }

    pub async fn edt_affichage_revoquer(&self, a: &Acteur<'_>, id: Uuid) -> Result<(), EntDbError> {
        self.exiger_edt(a, Action::EdtPublier).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id).await?;
        let n = sqlx::query(
            "UPDATE ent_edt_affichage_jeton SET revoque_le = coalesce(revoque_le, now())
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }

    /// Changements du jour pour l'écran (route publique) : un jeton inconnu ou révoqué est « introuvable ».
    pub async fn edt_hall_par_jeton(&self, jeton: &str) -> Result<EcranHall, EntDbError> {
        let (etab, secret) = decouper_jeton(jeton).ok_or_else(introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let actif: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_edt_affichage_jeton
                             WHERE etablissement_id = $1 AND empreinte = $2 AND revoque_le IS NULL)",
        )
        .bind(etab)
        .bind(empreinte(secret))
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !actif {
            return Err(introuvable());
        }
        let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, now())")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let lignes = sqlx::query_as::<_, LigneHall>(
            "SELECT s.classe, s.matiere_libelle, s.heure_debut, s.heure_fin,
                    CASE WHEN s.etat IN ('annulee', 'non_assuree', 'deplacee', 'ajoutee') THEN s.etat
                         WHEN s.remplacant_user_id IS NOT NULL THEN 'remplacee'
                         ELSE 'salle' END AS etat,
                    s.salle
               FROM ent_edt_seance s
              WHERE s.etablissement_id = $1 AND s.jour = $2 AND s.statut <> 'retiree'
                AND (s.etat IN ('annulee', 'non_assuree', 'deplacee', 'ajoutee')
                     OR (s.etat = 'modifiee' AND (s.remplacant_user_id IS NOT NULL OR EXISTS (
                           SELECT 1 FROM ent_edt_modification m WHERE m.etablissement_id = s.etablissement_id
                              AND m.seance_id = s.id AND m.levee_le IS NULL AND m.type = 'changement_lieu'))))
              ORDER BY s.heure_debut, s.classe LIMIT 200",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(EcranHall { jour, lignes })
    }
}

// ───── Relevé des lectures de localisation ─────

#[derive(Debug, Clone, PartialEq, Eq, Serialize, FromRow)]
pub struct ReleveLocalisation {
    pub lecteur_user_id: Uuid,
    #[sqlx(default)]
    pub lecteur_nom: Option<String>,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub lectures: i64,
    pub indisponibles: i64,
    pub derniere: DateTime<Utc>,
}

/// À partir de combien de lectures d'un même élève par la même personne la ligne est à regarder.
const SEUIL_LECTURES: i64 = 3;

impl PgEnt {
    /// Lectures « atypiques » sur la période (au plus 92 jours) : même élève lu souvent, ou réponse refusée.
    pub async fn edt_releve_localisation(
        &self,
        a: &Acteur<'_>,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<ReleveLocalisation>, EntDbError> {
        self.exiger_edt(a, Action::EdtMaintenantLire).await?;
        if !matches!(Role::parse(a.role), Some(Role::Direction | Role::Cpe)) {
            return Err(EntDbError::Forbidden);
        }
        if au < du || (au - du).num_days() > 92 {
            return Err(invalide());
        }
        let etab = a.etablissement_id;
        let mut lignes: Vec<ReleveLocalisation> = {
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            sqlx::query_as(
                "SELECT j.lecteur_user_id, j.eleve_id, trim(e.prenom || ' ' || e.nom) AS eleve_nom,
                        count(*) AS lectures, count(*) FILTER (WHERE j.reponse = 'indisponible') AS indisponibles,
                        max(j.le) AS derniere
                   FROM ent_edt_localisation_journal j
                   JOIN ent_eleve e ON e.etablissement_id = j.etablissement_id AND e.id = j.eleve_id
                  WHERE j.etablissement_id = $1 AND (j.le AT TIME ZONE 'Europe/Paris')::date BETWEEN $2 AND $3
                  GROUP BY j.lecteur_user_id, j.eleve_id, e.prenom, e.nom
                 HAVING count(*) >= $4 OR bool_or(j.reponse = 'indisponible')
                  ORDER BY count(*) DESC, max(j.le) DESC LIMIT 200",
            )
            .bind(etab)
            .bind(du)
            .bind(au)
            .bind(SEUIL_LECTURES)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        };
        let ids: Vec<Uuid> = lignes.iter().map(|l| l.lecteur_user_id).collect();
        let noms = self.noms_publics(etab, &ids).await?;
        for l in &mut lignes {
            l.lecteur_nom = noms.get(&l.lecteur_user_id).cloned();
        }
        Ok(lignes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_phrase_ne_dit_jamais_le_motif() {
        let j = NaiveDate::from_ymd_opt(2027, 1, 4).unwrap();
        let d = NaiveDate::from_ymd_opt(2027, 1, 11).unwrap();
        assert_eq!(
            phrase_remplacement("en_recherche", None, None, j),
            "Remplacement en recherche"
        );
        assert_eq!(
            phrase_remplacement("propose", Some("M. Y"), Some(d), j),
            "Remplacement en recherche"
        );
        assert_eq!(
            phrase_remplacement("nomme", Some("M. Y"), Some(d), j),
            "Remplacé par M. Y à partir du 11/01"
        );
        assert_eq!(
            phrase_remplacement("en_cours", Some("M. Y"), Some(d), d),
            "Remplacé par M. Y"
        );
    }
}
