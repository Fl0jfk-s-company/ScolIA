//! Socle 39 (stages), STG-159 : l'élève resté **sans lieu de stage** est accueilli dans l'établissement. Son emploi
//! du temps de remplacement (classe d'accueil, permanence ou travail donné) se lit avec sa semaine.
//! Un jour couvert par une convention signée reste un jour de stage : le stage l'emporte.

use chrono::NaiveDate;
use ent_auth::Action;
use ent_types::stages_accueil::*;
use sqlx::Row;
use uuid::Uuid;

use crate::ref_commun::{db, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::stages_st1::{evenement, fin, introuvable, tenant};

type R<T> = Result<T, EntDbError>;

const LECTURE: &str =
    "SELECT a.id, a.eleve_id, trim(concat_ws(' ', e.prenom, e.nom)) AS eleve, a.du, a.au, a.mode,
        c.code AS classe, a.consigne
   FROM ent_stage_accueil_interne a
   JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
   LEFT JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id";

impl PgEnt {
    async fn exiger_accueil(&self, a: &Acteur<'_>) -> R<()> {
        for action in [Action::StagesPreparer, Action::StagesPeriodesGerer] {
            if self
                .a_action_etablissement(a.etablissement_id, a.user_id, a.role, action)
                .await?
            {
                return Ok(());
            }
        }
        Err(EntDbError::Forbidden)
    }

    /// Les accueils en cours ou à venir.
    pub async fn accueils_stage_for_actor(&self, a: &Acteur<'_>) -> R<Vec<AccueilInterneDto>> {
        self.exiger_accueil(a).await?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let lignes = sqlx::query(&format!(
            "{LECTURE} WHERE a.etablissement_id = $1 AND a.retire_le IS NULL AND a.au >= ent_aujourdhui_etab($1)
             ORDER BY a.du, e.nom, e.prenom, a.id LIMIT 500"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut sortie = Vec::new();
        for l in lignes {
            let eleve: Uuid = l.get("eleve_id");
            if self
                .exiger_eleve_visible_conn(&mut tx, etab, a.user_id, a.role, eleve)
                .await
                .is_err()
            {
                continue;
            }
            sortie.push(AccueilInterneDto {
                id: l.get("id"),
                eleve_id: eleve,
                eleve: l.get("eleve"),
                du: l.get("du"),
                au: l.get("au"),
                mode: l.get("mode"),
                classe: l.get("classe"),
                consigne: l.get("consigne"),
            });
        }
        fin(tx).await?;
        Ok(sortie)
    }

    pub async fn accueillir_stage_for_actor(&self, a: &Acteur<'_>, b: AccueillirBody) -> R<Uuid> {
        self.exiger_accueil(a).await?;
        let consigne = b
            .consigne
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty());
        if consigne.is_some_and(|c| c.chars().count() > 500) {
            return Err(EntDbError::SaisieInvalide("consigne trop longue"));
        }
        if !["classe", "permanence", "travail"].contains(&b.mode.as_str())
            || (b.mode == "classe") != b.classe_id.is_some()
        {
            return Err(EntDbError::SaisieInvalide(
                "choisissez une classe d'accueil, la permanence ou un travail donné",
            ));
        }
        if b.au < b.du || (b.au - b.du).num_days() > 100 {
            return Err(EntDbError::SaisieInvalide(
                "dates inversées ou trop éloignées",
            ));
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        self.exiger_eleve_visible_conn(&mut tx, etab, a.user_id, a.role, b.eleve_id)
            .await?;
        // Un seul accueil à la fois pour un élève.
        sqlx::query("SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(b.eleve_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let (double,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_stage_accueil_interne WHERE etablissement_id = $1 AND eleve_id = $2
                              AND retire_le IS NULL AND du <= $4 AND au >= $3)",
        )
        .bind(etab)
        .bind(b.eleve_id)
        .bind(b.du)
        .bind(b.au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if double {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "cet élève a déjà un accueil sur ces dates",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_stage_accueil_interne (id, etablissement_id, eleve_id, du, au, mode, classe_id, consigne,
                    cree_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.eleve_id)
        .bind(b.du)
        .bind(b.au)
        .bind(&b.mode)
        .bind(b.classe_id)
        .bind(consigne)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(crate::stage_repo::ecriture)?;
        evenement(
            &mut tx,
            etab,
            "stages.accueil_interne",
            id,
            a.user_id,
            serde_json::json!({ "eleve_id": b.eleve_id }),
        )
        .await?;
        fin(tx).await?;
        Ok(id)
    }

    pub async fn retirer_accueil_stage_for_actor(&self, a: &Acteur<'_>, id: Uuid) -> R<()> {
        self.exiger_accueil(a).await?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let (eleve,): (Uuid,) = sqlx::query_as(
            "SELECT eleve_id FROM ent_stage_accueil_interne WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        self.exiger_eleve_visible_conn(&mut tx, etab, a.user_id, a.role, eleve)
            .await?;
        let r = sqlx::query(
            "UPDATE ent_stage_accueil_interne SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() != 1 {
            return Err(introuvable());
        }
        fin(tx).await
    }
}

/// Ce que la semaine d'un élève dit de son accueil : un libellé par jour concerné, et les jours pendant lesquels il
/// suit la classe d'accueil.
pub(crate) async fn accueil_de_la_semaine(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    eleve: Uuid,
    lundi: NaiveDate,
) -> R<Vec<(NaiveDate, String, Option<Uuid>)>> {
    let l: Vec<(NaiveDate, String, Option<String>, Option<String>, Option<Uuid>)> = sqlx::query_as(
        "SELECT j.jour, a.mode, c.code, a.consigne, a.classe_id
           FROM (SELECT $3::date + i AS jour FROM generate_series(0, 6) i) j
           JOIN ent_stage_accueil_interne a ON a.etablissement_id = $1 AND a.eleve_id = $2 AND a.retire_le IS NULL
                AND j.jour BETWEEN a.du AND a.au
           LEFT JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
          WHERE NOT ent_eleve_en_stage($1, $2, j.jour)
          ORDER BY j.jour",
    )
    .bind(etab)
    .bind(eleve)
    .bind(lundi)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(jour, mode, classe, consigne, classe_id)| {
            let mut libelle = match mode.as_str() {
                "classe" => format!("Accueil en {}", classe.unwrap_or_default()),
                "permanence" => "Accueil en permanence".to_string(),
                _ => "Travail à faire au lycée".to_string(),
            };
            if let Some(c) = consigne {
                libelle.push_str(" : ");
                libelle.push_str(&c);
            }
            (jour, libelle, classe_id)
        })
        .collect())
}

impl PgEnt {
    /// Pour l'élève connecté : les jours sans ses cours habituels (en stage, ou accueilli au lycée), avec le mot à
    /// afficher. Vide pour tout autre compte.
    pub async fn mes_jours_de_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        du: NaiveDate,
        au: NaiveDate,
    ) -> R<Vec<ent_types::edt_s2::JourFermeDto>> {
        if au < du || (au - du).num_days() > 31 {
            return Err(EntDbError::SaisieInvalide("un mois au plus"));
        }
        let Some(eleve) = self.eleve_du_compte(a).await? else {
            return Ok(Vec::new());
        };
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let l: Vec<(NaiveDate, String)> = sqlx::query_as(
            "SELECT j.jour, CASE
                      WHEN ent_eleve_en_stage($1, $2, j.jour) THEN 'En stage'
                      WHEN acc.mode = 'classe' THEN 'Accueil en ' || coalesce(c.code, '')
                      WHEN acc.mode = 'permanence' THEN 'Accueil en permanence'
                      ELSE 'Travail à faire au lycée' END
               FROM (SELECT $3::date + i AS jour FROM generate_series(0, $4::date - $3::date) i) j
               LEFT JOIN ent_stage_accueil_interne acc ON acc.etablissement_id = $1 AND acc.eleve_id = $2
                    AND acc.retire_le IS NULL AND j.jour BETWEEN acc.du AND acc.au
               LEFT JOIN ent_classe c ON c.etablissement_id = acc.etablissement_id AND c.id = acc.classe_id
              WHERE ent_eleve_en_stage($1, $2, j.jour) OR acc.id IS NOT NULL
              ORDER BY j.jour",
        )
        .bind(etab)
        .bind(eleve)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        fin(tx).await?;
        Ok(l.into_iter()
            .map(|(jour, libelle)| ent_types::edt_s2::JourFermeDto { jour, libelle })
            .collect())
    }
}
