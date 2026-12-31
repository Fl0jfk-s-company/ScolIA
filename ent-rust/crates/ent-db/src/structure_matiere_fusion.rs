//! STR-38 ★ : fusion de deux matières en doublon, défaisable pendant 30 jours.
//!
//! Ce qui vit encore suit la matière conservée : cours, services, offres, emploi du temps,
//! évaluations, coefficients, réglages. Ce qui appartient à une année clôturée et les archives ne
//! sont jamais réécrits. Une ligne que la base refuse de déplacer (doublon avec la matière
//! conservée, donnée scellée) reste sur l'ancienne et figure dans le rapport : rien n'est supprimé.
//! L'aperçu exécute la fusion puis annule la transaction.

use ent_auth::Action;
use ent_types::structure_offre::{FusionDto, LigneFusionDto, RapportFusionDto};
use serde_json::{json, Value};
use sqlx::{Connection, PgConnection, Row};
use uuid::Uuid;

use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::structure_etab::{journaliser, publier};
use crate::tenant_tx::TenantTx;

/// Colonnes repointées vers la matière conservée.
pub(crate) const DEPLACEES: &[(&str, &str)] = &[
    ("cmp_elements_travailles", "matiere_id"),
    ("cmp_referentiel", "matiere_id"),
    ("cmp_synthese", "matiere_id"),
    ("ent_agent_discipline", "matiere_id"),
    ("ent_asd_demande", "matiere_id"),
    ("ent_asd_dispense", "matiere_id"),
    ("ent_bts_epreuve", "matiere_id"),
    ("ent_bul_reglage_matiere", "matiere_id"),
    ("ent_cdt_exercice", "matiere_id"),
    ("ent_cdt_progression", "matiere_id"),
    ("ent_cdt_progression_partage", "matiere_id"),
    ("ent_cours", "matiere_id"),
    ("ent_cpge_colle", "matiere_id"),
    ("ent_cpge_colle_evaluation", "matiere_id"),
    ("ent_edt_creneau", "matiere_id"),
    ("ent_edt_seance", "matiere_id"),
    ("ent_eva_coef_matiere", "matiere_id"),
    ("ent_exa_epreuve", "matiere_id"),
    ("ent_matiere", "parent_id"),
    ("ent_note_appreciation", "matiere_id"),
    ("ent_offre_enseignement", "matiere_id"),
    ("ent_offre_prerequis", "prerequis_matiere_id"),
    ("ent_service_enseignement", "matiere_id"),
    ("eva_coefficient_matiere", "matiere_id"),
    ("eva_coefficient_sous_matiere", "matiere_id"),
    ("eva_dispense_port", "matiere_id"),
    ("eva_enseignement_externe", "matiere_id"),
    ("eva_evaluation", "matiere_id"),
    ("eva_moyenne_statut", "matiere_id"),
    ("eva_resultat_externe", "matiere_id"),
    ("lsl_appreciation_annuelle", "matiere_id"),
];

/// Archives et instantanés : jamais réécrits.
#[cfg(all(test, feature = "labo"))]
pub(crate) const FIGEES: &[&str] = &[
    "ent_devoir_archive",
    "ent_note_archive",
    "ent_note_doublon_archive",
    "eva_instantane_ligne",
];

const DELAI_DEFUSION_JOURS: i32 = 30;

/// Refus de la base qui laissent la ligne sur l'ancienne matière, avec leur raison.
fn refus_de_ligne(e: &sqlx::Error) -> Option<&'static str> {
    let sqlx::Error::Database(d) = e else {
        return None;
    };
    match d.code().as_deref() {
        Some("23505" | "23P01") => Some("existe déjà pour la matière conservée"),
        Some("23514" | "P0001" | "55000" | "42501") => Some("donnée scellée ou protégée"),
        _ => None,
    }
}

/// Condition « la ligne n'appartient pas à une année clôturée », selon les colonnes de la table.
async fn hors_annee_close(t: &mut PgConnection, table: &str) -> Result<String, sqlx::Error> {
    let colonnes: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns
          WHERE table_schema = 'public' AND table_name = $1
            AND column_name IN ('annee_id', 'periode_id', 'cours_id')",
    )
    .bind(table)
    .fetch_all(t)
    .await?;
    let a = |c: &str| colonnes.iter().any(|x| x == c);
    Ok(if a("annee_id") {
        " AND NOT EXISTS (SELECT 1 FROM ent_annee_scolaire y
               WHERE y.etablissement_id = x.etablissement_id AND y.id = x.annee_id AND y.cloturee_le IS NOT NULL)"
            .to_string()
    } else if a("periode_id") {
        " AND NOT EXISTS (SELECT 1 FROM ent_periode p JOIN ent_annee_scolaire y ON y.id = p.annee_id
               WHERE y.etablissement_id = x.etablissement_id AND y.cloturee_le IS NOT NULL AND (p.id = x.periode_id OR p.id = (SELECT np.periode_id FROM ent_note_periode np
                      WHERE np.id = x.periode_id)))"
            .to_string()
    } else if a("cours_id") {
        " AND NOT EXISTS (SELECT 1 FROM ent_cours c JOIN ent_annee_scolaire y ON y.id = c.annee_id
               WHERE y.etablissement_id = x.etablissement_id AND c.id = x.cours_id AND y.cloturee_le IS NOT NULL)"
            .to_string()
    } else {
        String::new()
    })
}

async fn cle_primaire(t: &mut PgConnection, table: &str) -> Result<Vec<String>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT a.attname::text FROM pg_index i
           JOIN pg_attribute a ON a.attrelid = i.indrelid AND a.attnum = ANY(i.indkey)
          WHERE i.indrelid = ('public.' || $1)::regclass AND i.indisprimary",
    )
    .bind(table)
    .fetch_all(t)
    .await
}

/// Une ligne déplacée, sous point de sauvegarde. `Ok(Err(raison))` : la base l'a refusée.
async fn repointer(
    t: &mut PgConnection,
    sql: &str,
    lie: (&str, Uuid, Uuid),
) -> Result<Result<Option<Value>, &'static str>, sqlx::Error> {
    let mut point = t.begin().await?;
    let r = sqlx::query(sql)
        .bind(lie.0)
        .bind(lie.1)
        .bind(lie.2)
        .fetch_optional(&mut *point)
        .await;
    match r {
        Ok(l) => {
            point.commit().await?;
            Ok(Ok(l.map(|l| l.get::<Value, _>(0))))
        }
        Err(e) => {
            let raison = refus_de_ligne(&e);
            point.rollback().await?;
            match raison {
                Some(m) => Ok(Err(m)),
                None => Err(e),
            }
        }
    }
}

async fn libelle_matiere(
    t: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<(String, bool, Option<Uuid>), EntDbError> {
    sqlx::query_as(
        "SELECT libelle, archivee_le IS NOT NULL, parent_id FROM ent_matiere
          WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(t)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

impl PgEnt {
    pub async fn structure_matiere_fusionner(
        &self,
        a: &Acteur<'_>,
        source: Uuid,
        cible: Uuid,
        apercu: bool,
    ) -> Result<RapportFusionDto, EntDbError> {
        self.exiger_referentiel(a, Action::MatieresFusionner)
            .await?;
        if source == cible {
            return Err(EntDbError::SaisieInvalide(
                "choisissez deux matières différentes",
            ));
        }
        let e = a.etablissement_id;
        let mut t = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
            .bind(e)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        let (nom_source, source_archivee, _) = libelle_matiere(&mut t, e, source).await?;
        let (nom_cible, cible_archivee, parent_cible) = libelle_matiere(&mut t, e, cible).await?;
        if source_archivee || cible_archivee {
            return Err(EntDbError::ConflitDossier(
                "une matière archivée ne se fusionne pas",
            ));
        }
        if parent_cible == Some(source) {
            return Err(EntDbError::ConflitDossier(
                "la matière conservée dépend de celle à fusionner : détachez-la d'abord",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_matiere_fusion (id, etablissement_id, source_id, cible_id, par)
             VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(id)
        .bind(e)
        .bind(source)
        .bind(cible)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        let mut rapport = RapportFusionDto {
            apercu,
            fusion_id: (!apercu).then_some(id),
            source: nom_source,
            cible: nom_cible,
            ..Default::default()
        };
        for (table, colonne) in DEPLACEES {
            let pk = cle_primaire(&mut t, table).await.map_err(db)?;
            let filtre = hors_annee_close(&mut t, table).await.map_err(db)?;
            // Noms issus de la liste ci-dessus, jamais d'une saisie.
            let lignes: Vec<String> = sqlx::query_scalar(&format!(
                "SELECT x.ctid::text FROM {table} x
                  WHERE x.etablissement_id = $1 AND x.{colonne} = $2{filtre}"
            ))
            .bind(e)
            .bind(source)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
            let (total,): (i64,) = sqlx::query_as(&format!(
                "SELECT count(*) FROM {table} WHERE etablissement_id = $1 AND {colonne} = $2"
            ))
            .bind(e)
            .bind(source)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
            let anciennes = total - lignes.len() as i64;
            if anciennes > 0 {
                rapport.laissees.push(LigneFusionDto {
                    domaine: (*table).to_string(),
                    nombre: anciennes,
                    motif: Some("année clôturée".into()),
                });
            }
            let maj = format!(
                "UPDATE {table} AS x SET {colonne} = $3 WHERE x.ctid = $1::tid AND x.etablissement_id = $2
                 RETURNING to_jsonb(x)"
            );
            let mut deplacees = 0;
            let mut refus: Vec<(&'static str, i64)> = Vec::new();
            for ligne in &lignes {
                match repointer(&mut t, &maj, (ligne, e, cible))
                    .await
                    .map_err(db)?
                {
                    Ok(Some(apres)) => {
                        deplacees += 1;
                        let cle: serde_json::Map<String, Value> = pk
                            .iter()
                            .filter_map(|c| apres.get(c).map(|v| (c.clone(), v.clone())))
                            .collect();
                        sqlx::query(
                            "INSERT INTO ent_matiere_fusion_ligne (fusion_id, etablissement_id, table_nom, colonne, cle)
                             VALUES ($1,$2,$3,$4,$5) ON CONFLICT DO NOTHING",
                        )
                        .bind(id)
                        .bind(e)
                        .bind(table)
                        .bind(colonne)
                        .bind(Value::Object(cle).to_string())
                        .execute(&mut *t)
                        .await
                        .map_err(db)?;
                    }
                    Ok(None) => {}
                    Err(motif) => match refus.iter_mut().find(|(m, _)| *m == motif) {
                        Some((_, n)) => *n += 1,
                        None => refus.push((motif, 1)),
                    },
                }
            }
            if deplacees > 0 {
                rapport.deplacees.push(LigneFusionDto {
                    domaine: (*table).to_string(),
                    nombre: deplacees,
                    motif: None,
                });
            }
            rapport
                .laissees
                .extend(refus.into_iter().map(|(motif, nombre)| LigneFusionDto {
                    domaine: (*table).to_string(),
                    nombre,
                    motif: Some(motif.into()),
                }));
        }
        sqlx::query("UPDATE ent_matiere SET archivee_le = now(), modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(e)
            .bind(source)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        if apercu {
            t.rollback().await.map_err(db)?;
            return Ok(rapport);
        }
        journaliser(
            &mut t,
            a,
            "matiere",
            &source.to_string(),
            "fusionne",
            None,
            Some(json!({ "cible_id": cible, "fusion_id": id })),
        )
        .await?;
        let ev = publier(
            &mut t,
            a,
            "referentiel.matieres_fusionnees",
            source,
            json!({ "cible_id": cible, "fusion_id": id }),
        )
        .await?;
        t.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(rapport)
    }

    pub async fn structure_matiere_fusions(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<FusionDto>, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielLire).await?;
        let e = a.etablissement_id;
        let mut t = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let lignes = sqlx::query(
            "SELECT f.id, s.libelle, c.libelle, f.fait_le, f.annulee_le,
                    f.annulee_le IS NULL AND f.fait_le > now() - make_interval(days => $2) AS defaisable
               FROM ent_matiere_fusion f
               JOIN ent_matiere s ON s.id = f.source_id AND s.etablissement_id = f.etablissement_id
               JOIN ent_matiere c ON c.id = f.cible_id AND c.etablissement_id = f.etablissement_id
              WHERE f.etablissement_id = $1 ORDER BY f.fait_le DESC LIMIT 50",
        )
        .bind(e)
        .bind(DELAI_DEFUSION_JOURS)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(lignes
            .iter()
            .map(|l| FusionDto {
                id: l.get(0),
                source: l.get(1),
                cible: l.get(2),
                fait_le: l.get(3),
                annulee_le: l.get(4),
                defaisable: l.get(5),
            })
            .collect())
    }

    /// Défait une fusion de moins de 30 jours. Renvoie (lignes rendues, lignes changées depuis).
    pub async fn structure_matiere_defusionner(
        &self,
        a: &Acteur<'_>,
        fusion_id: Uuid,
    ) -> Result<(i64, i64), EntDbError> {
        self.exiger_referentiel(a, Action::MatieresFusionner)
            .await?;
        let e = a.etablissement_id;
        let mut t = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
            .bind(e)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        let fusion: Option<(Uuid, Uuid, bool)> = sqlx::query_as(
            "SELECT source_id, cible_id, annulee_le IS NULL AND fait_le > now() - make_interval(days => $3)
               FROM ent_matiere_fusion WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(e)
        .bind(fusion_id)
        .bind(DELAI_DEFUSION_JOURS)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        let (source, cible, possible) = fusion.ok_or_else(introuvable)?;
        if !possible {
            return Err(EntDbError::ConflitDossier(
                "cette fusion ne se défait plus (déjà défaite ou plus de 30 jours)",
            ));
        }
        sqlx::query("UPDATE ent_matiere SET archivee_le = NULL, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(e)
            .bind(source)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        let lignes: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT table_nom, colonne, cle FROM ent_matiere_fusion_ligne
              WHERE etablissement_id = $1 AND fusion_id = $2",
        )
        .bind(e)
        .bind(fusion_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let (mut rendues, mut changees) = (0, 0);
        for (table, colonne, cle) in &lignes {
            let Some((table, colonne)) = DEPLACEES.iter().find(|(t, c)| t == table && c == colonne)
            else {
                changees += 1;
                continue;
            };
            // La ligne doit être encore telle que la fusion l'a laissée.
            let ctid: Option<String> = sqlx::query_scalar(&format!(
                "SELECT x.ctid::text FROM {table} x
                  WHERE x.etablissement_id = $1 AND x.{colonne} = $2 AND to_jsonb(x) @> $3::jsonb"
            ))
            .bind(e)
            .bind(cible)
            .bind(cle)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?;
            let Some(ctid) = ctid else {
                changees += 1;
                continue;
            };
            let maj = format!(
                "UPDATE {table} AS x SET {colonne} = $3 WHERE x.ctid = $1::tid AND x.etablissement_id = $2
                 RETURNING to_jsonb(x)"
            );
            match repointer(&mut t, &maj, (&ctid, e, source))
                .await
                .map_err(db)?
            {
                Ok(Some(_)) => rendues += 1,
                _ => changees += 1,
            }
        }
        sqlx::query("UPDATE ent_matiere_fusion SET annulee_le = now(), annulee_par = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(e)
            .bind(fusion_id)
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        journaliser(
            &mut t,
            a,
            "matiere",
            &source.to_string(),
            "defusionne",
            None,
            Some(json!({ "fusion_id": fusion_id })),
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok((rendues, changees))
    }
}
