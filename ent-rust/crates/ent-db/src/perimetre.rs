//! Périmètre relationnel des acteurs (socle 1, lot B1).
//!
//! Règle unique « un professeur ne voit que ses élèves » : un professeur **suit**
//! un élève s'il lui enseigne aujourd'hui. Sources, dans l'ordre :
//! 1. référentiel scolaire (`enseigne_a` : **public du cours**, `ent_public_cours_jour`,
//!    socle 5 S1 : classe ou groupe + membres individuels − exclusions). Un cours porte sur
//!    une **classe** (professeur principal, enseignement de la classe entière) ou sur un
//!    **groupe** : dans une classe mixte (LV2 allemand / espagnol), le professeur d'allemand
//!    ne suit que le groupe allemand (D-022). Matières, groupes et services sont du
//!    paramétrage libre de l'établissement : aucune liste dans le code. La règle n'existe
//!    qu'à un endroit (la fonction SQL) ; ce module et `enseignements.rs` l'appellent ;
//! 2. emploi du temps historique (créneau du professeur sur la classe texte de l'élève),
//!    **uniquement pour les élèves que le référentiel ne couvre pas encore** : la classe
//!    texte ignore les groupes et ne doit jamais élargir la portée (D-022) ;
//! 3. remplacement **le jour même** (D12, socle 10 T0 : plus de fenêtre de ±14 jours) sur un
//!    créneau de la classe : le remplaçant suit les élèves du **titulaire** remplacé (groupes
//!    inclus) pendant ce jour seulement.
//!
//! Défaut sûr : élève inconnu, sorti, ou d'un autre établissement → `false`.
//! Les autres personnels (direction, administratif, CPE…) gardent leur périmètre
//! d'établissement ; seuls les professeurs sont restreints ici.

use chrono::NaiveDate;
use ent_db_noyau::creneaux_courants;
use uuid::Uuid;

use crate::pg_err::map_sqlx;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

fn db(err: sqlx::Error) -> EntDbError {
    EntDbError::Domain(map_sqlx("perimetre", err))
}

/// Fenêtre (jours) autour de la séance pendant laquelle un remplaçant suit les élèves du titulaire.
/// D12 (socle 10 T0) : **0** — la portée se limite au jour de la séance remplacée (elle était de
/// ±14 jours : un remplaçant d'une heure suivait la classe pendant un mois).
const FENETRE_REMPLACEMENT_JOURS: i32 = 0;

impl PgEnt {
    /// Le professeur suit-il cet élève aujourd'hui ? (voir le module)
    ///
    /// « Aujourd'hui » est le jour **de l'établissement** (fuseau du paramètre d'établissement,
    /// Europe/Paris par défaut ; `acces::aujourdhui_etablissement`), pas le jour UTC : un service ou
    /// une attribution qui finit le 31 août reste actif jusqu'à minuit heure locale, et s'éteint
    /// ensuite (socle 6 P0, `06_PERSONNELS.md` §2.2 n° 6 ; R-P2).
    pub async fn prof_suit_eleve(
        &self,
        etablissement_id: Uuid,
        prof_user_id: Uuid,
        eleve_id: Uuid,
    ) -> Result<bool, EntDbError> {
        let jour = self.aujourdhui_etablissement(etablissement_id).await?;
        self.prof_suit_eleve_le(etablissement_id, prof_user_id, eleve_id, jour)
            .await
    }

    /// Variante datée (tests, consultations historiques).
    pub async fn prof_suit_eleve_le(
        &self,
        etablissement_id: Uuid,
        prof_user_id: Uuid,
        eleve_id: Uuid,
        jour: NaiveDate,
    ) -> Result<bool, EntDbError> {
        if self
            .enseigne_a(etablissement_id, prof_user_id, eleve_id, jour)
            .await?
        {
            return Ok(true);
        }
        let (ok,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (
               SELECT 1
                 FROM ent_ecole_classe_equipe q
                 JOIN ent_affectation a ON a.etablissement_id = q.etablissement_id AND a.classe_id = q.classe_id
                  AND a.date_debut <= $4 AND (a.date_fin IS NULL OR a.date_fin >= $4)
                 JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
                  AND (e.date_sortie IS NULL OR e.date_sortie > $4)
                 JOIN ent_classe cl ON cl.etablissement_id = q.etablissement_id AND cl.id = q.classe_id
                 JOIN ent_annee_scolaire y ON y.etablissement_id = cl.etablissement_id AND y.id = cl.annee_id
                  AND y.date_debut <= $4 AND y.date_fin >= $4
                WHERE q.etablissement_id = $1 AND q.user_id = $2 AND a.eleve_id = $3 AND q.annule_le IS NULL
                  AND q.fonction IN ('titulaire', 'remplacant', 'decloisonne', 'decharge')
                  AND q.du <= $4 AND (q.au IS NULL OR q.au >= $4))",
        )
        .bind(etablissement_id)
        .bind(prof_user_id)
        .bind(eleve_id)
        .bind(jour)
        .fetch_one(&mut *TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?)
        .await
        .map_err(db)?;
        if ok {
            return Ok(true);
        }
        let (ok,): (bool,) = sqlx::query_as(
            concat!("SELECT EXISTS (
               SELECT 1
                 FROM ", creneaux_courants!(), " c
                 JOIN ent_eleve e
                   ON c.etablissement_id = e.etablissement_id AND c.classe = e.classe
                WHERE e.etablissement_id = $1 AND e.id = $3
                  AND (e.date_sortie IS NULL OR e.date_sortie > $4)
                  AND (c.groupe_id IS NULL OR EXISTS (
                          SELECT 1 FROM ent_affectation ga
                           WHERE ga.etablissement_id = e.etablissement_id
                             AND ga.groupe_id = c.groupe_id AND ga.eleve_id = e.id
                             AND ga.date_debut <= $4
                             AND (ga.date_fin IS NULL OR ga.date_fin >= $4)))
                  AND ((ent_repli_texte_actif(c.etablissement_id) AND NOT EXISTS (
                          SELECT 1 FROM ent_affectation fa
                            JOIN ent_annee_scolaire fy
                              ON fy.id = fa.annee_id AND fy.etablissement_id = fa.etablissement_id
                           WHERE fa.etablissement_id = e.etablissement_id AND fa.eleve_id = e.id
                             AND fa.classe_id IS NOT NULL
                             AND fy.date_debut <= $4 AND fy.date_fin >= $4
                             AND fa.date_debut <= $4
                             AND (fa.date_fin IS NULL OR fa.date_fin >= $4))
                        AND c.prof_user_id = $2)
                       OR (EXISTS (
                          SELECT 1 FROM ent_edt_exception x
                           WHERE x.etablissement_id = c.etablissement_id
                             AND x.creneau_id = c.id
                             AND x.remplacant_user_id = $2
                             AND x.jour BETWEEN $4 - $5 AND $4 + $5)
                           AND (NOT EXISTS (
                          SELECT 1 FROM ent_affectation fa
                            JOIN ent_annee_scolaire fy
                              ON fy.id = fa.annee_id AND fy.etablissement_id = fa.etablissement_id
                           WHERE fa.etablissement_id = e.etablissement_id AND fa.eleve_id = e.id
                             AND fa.classe_id IS NOT NULL
                             AND fy.date_debut <= $4 AND fy.date_fin >= $4
                             AND fa.date_debut <= $4
                             AND (fa.date_fin IS NULL OR fa.date_fin >= $4))
                                OR EXISTS (SELECT 1 FROM ent_public_cours_jour(c.etablissement_id, $4, NULL, c.prof_user_id, e.id))))))"),
        )
        .bind(etablissement_id)
        .bind(prof_user_id)
        .bind(eleve_id)
        .bind(jour)
        .bind(FENETRE_REMPLACEMENT_JOURS)
        .fetch_one(&mut *TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?)
        .await
        .map_err(db)?;
        Ok(ok)
    }

    /// L'élève est-il majeur à la date donnée ? (`false` si date de naissance inconnue.)
    pub async fn eleve_est_majeur(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        jour: NaiveDate,
    ) -> Result<bool, EntDbError> {
        let (ok,): (bool,) = sqlx::query_as(
            "SELECT coalesce((
               SELECT ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, $3)
                 FROM ent_eleve e
                WHERE e.etablissement_id = $1 AND e.id = $2), false)",
        )
        .bind(etablissement_id)
        .bind(eleve_id)
        .bind(jour)
        .fetch_one(&mut *TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?)
        .await
        .map_err(db)?;
        Ok(ok)
    }

    /// Élèves suivis par un professeur à une date (même règle que
    /// [`Self::prof_suit_eleve_le`], en ensemble) : filtre des listes.
    pub async fn eleves_suivis_par_prof(
        &self,
        etablissement_id: Uuid,
        prof_user_id: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        self.eleves_suivis_par_prof_conn(&mut tx, etablissement_id, prof_user_id, jour)
            .await
    }

    /// Même règle sur la connexion **déjà ouverte** de l'appelant (F7).
    pub(crate) async fn eleves_suivis_par_prof_conn(
        &self,
        conn: &mut sqlx::PgConnection,
        etablissement_id: Uuid,
        prof_user_id: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let rows: Vec<(Uuid,)> = sqlx::query_as(
            // Rapidité (appel, notes) : les cours du professeur sont retenus une fois chacun, puis leur public ; passer le
            // professeur à `ent_public_cours_jour` évaluait ses services pour chaque couple cours × élève.
            concat!("SELECT p.eleve_id
               FROM (SELECT c.id FROM ent_cours c
                      WHERE c.etablissement_id = $1
                        AND NOT (c.source = 'reprise' AND c.a_verifier)
                        AND ent_prof_sur_cours($1, c.id, $2, $3, false)) k
              CROSS JOIN LATERAL ent_public_cours_jour($1, $3, k.id, NULL, NULL) p
             UNION
             -- Premier degré : sans cours à l'emploi du temps, le professeur des écoles suit les élèves de la classe
             -- dont il tient l'équipe (ATSEM exclu), comme à l'appel et au livret de l'école (E50-5), pendant l'année
             -- de la classe et tant que l'élève n'est pas sorti.
             SELECT a.eleve_id
               FROM ent_ecole_classe_equipe q
               JOIN ent_affectation a ON a.etablissement_id = q.etablissement_id AND a.classe_id = q.classe_id
                AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)
               JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
                AND (e.date_sortie IS NULL OR e.date_sortie > $3)
               JOIN ent_classe cl ON cl.etablissement_id = q.etablissement_id AND cl.id = q.classe_id
               JOIN ent_annee_scolaire y ON y.etablissement_id = cl.etablissement_id AND y.id = cl.annee_id
                AND y.date_debut <= $3 AND y.date_fin >= $3
              WHERE q.etablissement_id = $1 AND q.user_id = $2 AND q.annule_le IS NULL
                AND q.fonction IN ('titulaire', 'remplacant', 'decloisonne', 'decharge')
                AND q.du <= $3 AND (q.au IS NULL OR q.au >= $3)
             UNION
             SELECT e.id
               FROM ", creneaux_courants!(), " c
               JOIN ent_eleve e
                 ON c.etablissement_id = e.etablissement_id AND c.classe = e.classe
              WHERE e.etablissement_id = $1
                AND (e.date_sortie IS NULL OR e.date_sortie > $3)
                -- Condition commune aux deux cas ci-dessous : seuls ses créneaux (titulaire ou remplaçant) sont joints.
                AND (c.prof_user_id = $2 OR EXISTS (
                          SELECT 1 FROM ent_edt_exception xr
                           WHERE xr.etablissement_id = c.etablissement_id AND xr.creneau_id = c.id
                             AND xr.remplacant_user_id = $2))
                AND (c.groupe_id IS NULL OR EXISTS (
                          SELECT 1 FROM ent_affectation ga
                           WHERE ga.etablissement_id = e.etablissement_id
                             AND ga.groupe_id = c.groupe_id AND ga.eleve_id = e.id
                             AND ga.date_debut <= $3
                             AND (ga.date_fin IS NULL OR ga.date_fin >= $3)))
                AND (((SELECT ent_repli_texte_actif($1)) AND NOT EXISTS (
                          SELECT 1 FROM ent_affectation fa
                            JOIN ent_annee_scolaire fy
                              ON fy.id = fa.annee_id AND fy.etablissement_id = fa.etablissement_id
                           WHERE fa.etablissement_id = e.etablissement_id AND fa.eleve_id = e.id
                             AND fa.classe_id IS NOT NULL
                             AND fy.date_debut <= $3 AND fy.date_fin >= $3
                             AND fa.date_debut <= $3
                             AND (fa.date_fin IS NULL OR fa.date_fin >= $3))
                      AND c.prof_user_id = $2)
                     OR (EXISTS (
                        SELECT 1 FROM ent_edt_exception x
                         WHERE x.etablissement_id = c.etablissement_id
                           AND x.creneau_id = c.id
                           AND x.remplacant_user_id = $2
                           AND x.jour BETWEEN $3 - $4 AND $3 + $4)
                         AND (NOT EXISTS (
                          SELECT 1 FROM ent_affectation fa
                            JOIN ent_annee_scolaire fy
                              ON fy.id = fa.annee_id AND fy.etablissement_id = fa.etablissement_id
                           WHERE fa.etablissement_id = e.etablissement_id AND fa.eleve_id = e.id
                             AND fa.classe_id IS NOT NULL
                             AND fy.date_debut <= $3 AND fy.date_fin >= $3
                             AND fa.date_debut <= $3
                             AND (fa.date_fin IS NULL OR fa.date_fin >= $3))
                              OR EXISTS (SELECT 1 FROM ent_public_cours_jour(c.etablissement_id, $3, NULL, c.prof_user_id, e.id)))))"),
        )
        .bind(etablissement_id)
        .bind(prof_user_id)
        .bind(jour)
        .bind(FENETRE_REMPLACEMENT_JOURS)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        Ok(rows.into_iter().map(|(id,)| id).collect())
    }
}
