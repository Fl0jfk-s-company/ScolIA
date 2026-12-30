//! Socle 10, EDT-232 (R-E38) : heures dues, faites et placées sur l'année, cours par cours.
//!
//! Dues = heures hebdomadaires du cours × nombre de semaines de référence (la moitié pour un cours en semaine A ou B).
//! Placées = séances non annulées de l'année ; une séance d'une classe entière en période en entreprise (publiée) n'est pas
//! comptée, les élèves n'y étant pas. Lecture seule.

use crate::ref_commun::{db, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;
use ent_types::edt_heures::{HeuresAnnuellesDto, LigneHeuresAnnuellesDto};
use uuid::Uuid;

/// Semaines de référence quand rien n'est demandé (année scolaire de 36 semaines).
pub const SEMAINES_DEFAUT: u32 = 36;

impl PgEnt {
    pub async fn edt_heures_annuelles(
        &self,
        a: &Acteur<'_>,
        annee: Uuid,
        semaines: Option<u32>,
    ) -> Result<HeuresAnnuellesDto, EntDbError> {
        self.exiger_edt(a, Action::EdtPublicationLire).await?;
        let semaines = semaines.unwrap_or(SEMAINES_DEFAUT);
        if !(1..=52).contains(&semaines) {
            return Err(EntDbError::SaisieInvalide("nombre de semaines : de 1 à 52"));
        }
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        #[allow(clippy::type_complexity)]
        let lignes: Vec<(Uuid, String, String, i64, i64, i64, Vec<Uuid>)> = sqlx::query_as(
            "WITH seances AS (
                 SELECT sv.cours_id,
                        (EXTRACT(EPOCH FROM (s.heure_fin - s.heure_debut)) / 60)::bigint AS minutes,
                        s.jour, coalesce(s.remplacant_user_id, s.prof_user_id) AS prof
                   FROM ent_edt_seance s
                   JOIN ent_service_enseignement sv ON sv.etablissement_id = s.etablissement_id AND sv.id = s.service_id
                  WHERE s.etablissement_id = $1 AND s.annee_id = $2 AND sv.cours_id IS NOT NULL
                    AND s.etat IN ('prevue', 'modifiee', 'ajoutee')
                    AND NOT EXISTS (
                        SELECT 1 FROM ent_stage_periode p
                          JOIN ent_stage_periode_public pb ON pb.etablissement_id = p.etablissement_id AND pb.periode_id = p.id
                         WHERE p.etablissement_id = s.etablissement_id AND pb.classe_id = s.classe_id
                           AND p.etat IN ('publiee', 'close') AND s.jour BETWEEN p.du AND p.au)
             )
             SELECT c.id,
                    coalesce(cl.libelle, g.libelle, ''),
                    c.libelle,
                    round(c.heures_hebdo * 60 * $3 * (CASE WHEN c.semaines IN ('A', 'B') THEN 0.5 ELSE 1 END))::bigint,
                    coalesce(sum(x.minutes) FILTER (WHERE x.jour < ent_aujourdhui_etab($1)), 0)::bigint,
                    coalesce(sum(x.minutes), 0)::bigint,
                    coalesce(array_agg(DISTINCT x.prof) FILTER (WHERE x.prof IS NOT NULL), '{}')
               FROM ent_cours c
               LEFT JOIN ent_classe cl ON cl.etablissement_id = c.etablissement_id AND cl.id = c.classe_id
               LEFT JOIN ent_groupe g ON g.etablissement_id = c.etablissement_id AND g.id = c.groupe_id
               LEFT JOIN seances x ON x.cours_id = c.id
              WHERE c.etablissement_id = $1 AND c.annee_id = $2 AND c.ferme_le IS NULL AND c.heures_hebdo > 0
              GROUP BY c.id, cl.libelle, g.libelle, c.libelle, c.heures_hebdo, c.semaines
              ORDER BY 2, 3, 1",
        )
        .bind(etab)
        .bind(annee)
        .bind(i32::try_from(semaines).unwrap_or(36))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut ids: Vec<Uuid> = lignes.iter().flat_map(|l| l.6.iter().copied()).collect();
        ids.sort_unstable();
        ids.dedup();
        let noms = self.noms_publics(etab, &ids).await?;
        Ok(HeuresAnnuellesDto {
            semaines,
            lignes: lignes
                .into_iter()
                .map(
                    |(cours_id, public, cours, dues_min, faites_min, placees_min, profs)| {
                        let mut intervenants: Vec<String> =
                            profs.iter().filter_map(|p| noms.get(p).cloned()).collect();
                        intervenants.sort();
                        LigneHeuresAnnuellesDto {
                            cours_id,
                            public,
                            cours,
                            intervenants,
                            dues_min,
                            faites_min,
                            placees_min,
                        }
                    },
                )
                .collect(),
        })
    }
}

#[cfg(all(test, feature = "labo"))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn le_compte_de_l_annee_lit_les_heures_dues() {
        let Some(url) = crate::url_guard::url_labo_ou_echec() else {
            return;
        };
        let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
        let etab = cast.etablissement_id;
        let (classe, annee): (Uuid, Uuid) = sqlx::query_as(
            "SELECT id, annee_id FROM ent_classe WHERE etablissement_id = $1 ORDER BY code LIMIT 1",
        )
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
        let cours = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_cours (id, etablissement_id, annee_id, libelle, classe_id, heures_hebdo, semaines, ouvert_le) VALUES ($1,$2,$3,'Atelier',$4,3,'A',ent_aujourdhui())")
            .bind(cours)
            .bind(etab)
            .bind(annee)
            .bind(classe)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        let dir = Acteur {
            etablissement_id: etab,
            user_id: cast.direction.user_id,
            role: "direction",
        };
        let c = ent
            .edt_heures_annuelles(&dir, annee, Some(30))
            .await
            .unwrap();
        let l = c.lignes.iter().find(|l| l.cours_id == cours).unwrap();
        // 3 h par semaine, une semaine sur deux, 30 semaines : 45 h.
        assert_eq!((c.semaines, l.dues_min, l.placees_min), (30, 2700, 0));
        assert!(ent
            .edt_heures_annuelles(&dir, annee, Some(0))
            .await
            .is_err());
        let parent = Acteur {
            etablissement_id: etab,
            user_id: cast.parent_lea.user_id,
            role: "parent",
        };
        assert!(ent
            .edt_heures_annuelles(&parent, annee, None)
            .await
            .is_err());
    }
}
