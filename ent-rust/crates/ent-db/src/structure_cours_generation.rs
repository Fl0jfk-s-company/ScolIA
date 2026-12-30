//! Socle 5, STR-56 (générer les cours depuis l'offre, la maquette et la structure) et STR-58 (barrettes).
//!
//! La génération est **idempotente** : un public qui a déjà un cours ouvert de l'offre (ou de la même
//! matière) n'en reçoit pas un second, et rien d'existant n'est modifié. Elle s'aperçoit avant d'écrire.

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use ent_auth::Action;
use serde_json::json;
use sqlx::FromRow;
use uuid::Uuid;

pub use ent_types::structure_cours::{
    AlignementMembreDto as AlignementMembre, AlignementSaisieDto as AlignementSaisie,
    CoursAGenererDto as CoursAGenerer, RapportGenerationCoursDto as RapportGenerationCours,
};

use crate::ref_commun::{conflit, db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::structure_etab::{journaliser, net, publier};
use crate::tenant_tx::TenantTx;

#[derive(FromRow)]
struct Offre {
    id: Uuid,
    libelle: String,
    matiere_id: Option<Uuid>,
    modalite: String,
    public_type: String,
}

impl PgEnt {
    pub async fn structure_cours_generer(
        &self,
        a: &Acteur<'_>,
        annee_id: Uuid,
        apercu: bool,
    ) -> Result<RapportGenerationCours, EntDbError> {
        self.exiger_referentiel(a, Action::StructureGerer).await?;
        let e = a.etablissement_id;
        let mut t = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
            .bind(e)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        let annee: Option<(NaiveDate, bool)> = sqlx::query_as(
            "SELECT date_debut, cloturee_le IS NOT NULL FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(annee_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        let Some((debut, cloturee)) = annee else {
            return Err(introuvable());
        };
        if cloturee {
            return Err(EntDbError::SaisieInvalide("année clôturée"));
        }
        let offres: Vec<Offre> = sqlx::query_as(
            "SELECT id, libelle, matiere_id, modalite, public_type FROM ent_offre_enseignement
              WHERE etablissement_id = $1 AND annee_id = $2 AND ferme_le IS NULL ORDER BY ordre, libelle",
        )
        .bind(e)
        .bind(annee_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let cibles: Vec<(Uuid, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
            "SELECT offre_id, niveau_id, mef_id FROM ent_offre_cible WHERE etablissement_id = $1",
        )
        .bind(e)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let classes: Vec<(Uuid, String, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, code, niveau_id, mef_id FROM ent_classe
              WHERE etablissement_id = $1 AND annee_id = $2 AND archivee_le IS NULL ORDER BY code",
        )
        .bind(e)
        .bind(annee_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        // Groupe d'une offre, avec le niveau de ses classes d'origine s'il est unique.
        let groupes: Vec<(Uuid, Uuid, String, Option<Uuid>)> = sqlx::query_as(
            "SELECT og.offre_id, g.id, g.code,
                    CASE WHEN count(DISTINCT c.niveau_id) = 1 THEN (array_agg(c.niveau_id))[1] END
               FROM ent_offre_groupe og
               JOIN ent_groupe g ON g.id = og.groupe_id AND g.etablissement_id = og.etablissement_id
               LEFT JOIN ent_groupe_classe gc ON gc.groupe_id = g.id AND gc.etablissement_id = g.etablissement_id
               LEFT JOIN ent_classe c ON c.id = gc.classe_id AND c.etablissement_id = gc.etablissement_id
              WHERE og.etablissement_id = $1 AND g.annee_id = $2 AND g.ferme_le IS NULL AND g.nature <> 'liste'
              GROUP BY og.offre_id, g.id, g.code ORDER BY g.code",
        )
        .bind(e)
        .bind(annee_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let maquette: HashMap<(Uuid, Option<Uuid>), f64> =
            sqlx::query_as::<_, (Uuid, Option<Uuid>, f64)>(
                "SELECT offre_id, niveau_id, heures_eleve::float8 FROM ent_maquette_horaire
              WHERE etablissement_id = $1 AND annee_id = $2",
            )
            .bind(e)
            .bind(annee_id)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?
            .into_iter()
            .map(|(o, n, h)| ((o, n), h))
            .collect();
        let existants: Vec<(
            Option<Uuid>,
            Option<Uuid>,
            Option<Uuid>,
            Option<Uuid>,
            String,
        )> = sqlx::query_as(
            "SELECT classe_id, groupe_id, offre_id, matiere_id, lower(libelle) FROM ent_cours
              WHERE etablissement_id = $1 AND annee_id = $2 AND ferme_le IS NULL",
        )
        .bind(e)
        .bind(annee_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let mut pris: HashSet<(Uuid, String)> = HashSet::new();
        for (c, g, o, m, l) in &existants {
            let Some(public) = c.or(*g) else { continue };
            if let Some(o) = o {
                pris.insert((public, format!("o{o}")));
            }
            match m {
                Some(m) => pris.insert((public, format!("m{m}"))),
                None => pris.insert((public, format!("l{l}"))),
            };
        }
        let mut r = RapportGenerationCours {
            apercu,
            ..Default::default()
        };
        for o in &offres {
            let heures = |niveau: Option<Uuid>| {
                maquette
                    .get(&(o.id, niveau))
                    .or_else(|| maquette.get(&(o.id, None)))
                    .copied()
            };
            let publics: Vec<(Option<Uuid>, Option<Uuid>, String, Option<Uuid>)> =
                if o.public_type == "classe" {
                    let visees: Vec<_> = cibles.iter().filter(|c| c.0 == o.id).collect();
                    classes
                        .iter()
                        .filter(|(_, _, n, mef)| {
                            if visees.is_empty() {
                                o.modalite == "commun"
                            } else {
                                visees.iter().any(|c| {
                                    (c.1.is_some() && c.1 == *n) || (c.2.is_some() && c.2 == *mef)
                                })
                            }
                        })
                        .map(|(id, code, n, _)| (Some(*id), None, code.clone(), *n))
                        .collect()
                } else {
                    groupes
                        .iter()
                        .filter(|g| g.0 == o.id)
                        .map(|(_, id, code, n)| (None, Some(*id), code.clone(), *n))
                        .collect()
                };
            if publics.is_empty() {
                r.offres_sans_public.push(o.libelle.clone());
                continue;
            }
            for (classe_id, groupe_id, cible_code, niveau) in publics {
                let public = classe_id.or(groupe_id).ok_or_else(introuvable)?;
                let cle_matiere = match o.matiere_id {
                    Some(m) => format!("m{m}"),
                    None => format!("l{}", o.libelle.to_lowercase()),
                };
                let existe = pris.contains(&(public, format!("o{}", o.id)))
                    || !pris.insert((public, cle_matiere));
                r.cours.push(CoursAGenerer {
                    offre_id: o.id,
                    matiere_id: o.matiere_id,
                    libelle: o.libelle.clone(),
                    classe_id,
                    groupe_id,
                    cible_code,
                    heures_hebdo: heures(niveau),
                    existe,
                });
            }
        }
        r.deja_presents = r.cours.iter().filter(|c| c.existe).count() as i64;
        if apercu {
            return Ok(r);
        }
        let mut events = Vec::new();
        for c in r.cours.iter().filter(|c| !c.existe) {
            let id = Uuid::new_v4();
            let n = sqlx::query(
                "INSERT INTO ent_cours (id, etablissement_id, annee_id, libelle, matiere_id, offre_id,
                        classe_id, groupe_id, heures_hebdo, ouvert_le, source, cree_par)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9::float8::numeric,$10,'generation',$11)
                 ON CONFLICT DO NOTHING",
            )
            .bind(id)
            .bind(e)
            .bind(annee_id)
            .bind(&c.libelle)
            .bind(c.matiere_id)
            .bind(c.offre_id)
            .bind(c.classe_id)
            .bind(c.groupe_id)
            .bind(c.heures_hebdo)
            .bind(debut)
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
            if n.rows_affected() == 1 {
                r.crees += 1;
                journaliser(
                    &mut t,
                    a,
                    "cours",
                    &id.to_string(),
                    "cree",
                    None,
                    Some(json!({ "libelle": c.libelle, "cible": c.cible_code, "source": "generation" })),
                )
                .await?;
            }
        }
        if r.crees > 0 {
            events.push(
                publier(
                    &mut t,
                    a,
                    "referentiel.cours_generes",
                    annee_id,
                    json!({ "annee_id": annee_id, "crees": r.crees }),
                )
                .await?,
            );
        }
        t.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&events);
        Ok(r)
    }

    pub async fn structure_alignements(
        &self,
        a: &Acteur<'_>,
        annee_id: Uuid,
    ) -> Result<Vec<AlignementMembre>, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielLire).await?;
        let mut t = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let l: Vec<(Uuid, String, Uuid, String, String)> = sqlx::query_as(
            "SELECT al.id AS alignement_id, al.libelle AS alignement, c.id AS cours_id, c.libelle AS cours,
                    coalesce(cl.code, g.code, '') AS cible_code
               FROM ent_cours_alignement al
               JOIN ent_cours_alignement_membre m ON m.alignement_id = al.id AND m.etablissement_id = al.etablissement_id
               JOIN ent_cours c ON c.id = m.cours_id AND c.etablissement_id = m.etablissement_id
               LEFT JOIN ent_classe cl ON cl.id = c.classe_id AND cl.etablissement_id = c.etablissement_id
               LEFT JOIN ent_groupe g ON g.id = c.groupe_id AND g.etablissement_id = c.etablissement_id
              WHERE al.etablissement_id = $1 AND al.annee_id = $2
              ORDER BY al.libelle, cible_code, c.libelle",
        )
        .bind(a.etablissement_id)
        .bind(annee_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(alignement_id, alignement, cours_id, cours, cible_code)| AlignementMembre {
                    alignement_id,
                    alignement,
                    cours_id,
                    cours,
                    cible_code,
                },
            )
            .collect())
    }

    pub async fn structure_alignement_creer(
        &self,
        a: &Acteur<'_>,
        s: AlignementSaisie,
    ) -> Result<Uuid, EntDbError> {
        self.exiger_referentiel(a, Action::StructureGerer).await?;
        let e = a.etablissement_id;
        let libelle = net(Some(&s.libelle), 120)?
            .ok_or(EntDbError::SaisieInvalide("donnez un nom à la barrette"))?;
        let cours: HashSet<Uuid> = s.cours.iter().copied().collect();
        if cours.len() < 2 {
            return Err(EntDbError::SaisieInvalide(
                "une barrette réunit au moins deux cours",
            ));
        }
        let mut t = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let ids: Vec<Uuid> = cours.into_iter().collect();
        let valides: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_cours c JOIN ent_annee_scolaire y ON y.id = c.annee_id AND y.etablissement_id = c.etablissement_id
              WHERE c.etablissement_id = $1 AND c.annee_id = $2 AND c.id = ANY($3) AND c.ferme_le IS NULL
                AND y.cloturee_le IS NULL",
        )
        .bind(e)
        .bind(s.annee_id)
        .bind(&ids)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if valides != ids.len() as i64 {
            return Err(EntDbError::SaisieInvalide(
                "cours inconnu, fermé ou d'une autre année",
            ));
        }
        let id = Uuid::new_v4();
        let n = sqlx::query(
            "INSERT INTO ent_cours_alignement (id, etablissement_id, annee_id, libelle, created_by)
             VALUES ($1,$2,$3,$4,$5) ON CONFLICT DO NOTHING",
        )
        .bind(id)
        .bind(e)
        .bind(s.annee_id)
        .bind(&libelle)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        if n.rows_affected() == 0 {
            return Err(conflit());
        }
        for c in &ids {
            let n = sqlx::query(
                "INSERT INTO ent_cours_alignement_membre (alignement_id, etablissement_id, cours_id)
                 VALUES ($1,$2,$3) ON CONFLICT DO NOTHING",
            )
            .bind(id)
            .bind(e)
            .bind(c)
            .execute(&mut *t)
            .await
            .map_err(db)?;
            if n.rows_affected() == 0 {
                return Err(EntDbError::ConflitDossier(
                    "un de ces cours est déjà dans une autre barrette",
                ));
            }
        }
        let ev = publier(
            &mut t,
            a,
            "referentiel.alignement_defini",
            id,
            json!({ "annee_id": s.annee_id, "cours": ids.len() }),
        )
        .await?;
        t.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(id)
    }

    pub async fn structure_alignement_supprimer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_referentiel(a, Action::StructureGerer).await?;
        let mut t = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let n =
            sqlx::query("DELETE FROM ent_cours_alignement WHERE etablissement_id = $1 AND id = $2")
                .bind(a.etablissement_id)
                .bind(id)
                .execute(&mut *t)
                .await
                .map_err(db)?;
        if n.rows_affected() == 0 {
            return Err(introuvable());
        }
        t.commit().await.map_err(db)?;
        Ok(())
    }
}
