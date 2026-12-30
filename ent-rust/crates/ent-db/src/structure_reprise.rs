//! Socle 5, lot S11 (STR-113, R-S13) : reprise en cours d'année. Affectations de classe et de groupe et
//! enseignements suivis **avec leurs dates** depuis la rentrée. Rien n'est inventé : une ligne sans date,
//! un élève ambigu ou une période qui en chevauche une autre sont rejetés et listés.

use chrono::NaiveDate;
use ent_auth::Action;
use uuid::Uuid;

pub use ent_types::structure_cours::{
    LigneRepriseDto as LigneReprise, RapportRepriseDto as RapportReprise,
    RejetRepriseDto as RejetReprise,
};

use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::structure_etab::publier;
use crate::tenant_tx::TenantTx;

const MAX_LIGNES: usize = 10_000;

impl PgEnt {
    pub async fn structure_reprise_datee(
        &self,
        a: &Acteur<'_>,
        annee_id: Uuid,
        lignes: &[LigneReprise],
        apercu: bool,
    ) -> Result<RapportReprise, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let e = a.etablissement_id;
        if lignes.len() > MAX_LIGNES {
            return Err(EntDbError::SaisieInvalide(
                "10 000 lignes au plus par reprise",
            ));
        }
        let mut t = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        crate::ref_commun::contexte_etab(&mut t, e).await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 0))")
            .bind(e)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        let annee: Option<(NaiveDate, NaiveDate, bool, bool)> = sqlx::query_as(
            "SELECT date_debut, date_fin, cloturee_le IS NOT NULL, courante FROM ent_annee_scolaire
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(annee_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        let Some((debut, fin, cloturee, courante)) = annee else {
            return Err(introuvable());
        };
        if cloturee {
            return Err(EntDbError::SaisieInvalide("année clôturée"));
        }
        let mut r = RapportReprise {
            apercu,
            ..Default::default()
        };
        for (i, l) in lignes.iter().enumerate() {
            let numero = i as i64 + 1;
            macro_rules! rejeter {
                ($m:expr) => {{
                    r.rejets.push(RejetReprise {
                        ligne: numero,
                        motif: $m.to_string(),
                    });
                    continue;
                }};
            }
            let au = l.fin;
            if l.debut < debut || l.debut > fin {
                rejeter!("date de début hors de l'année");
            }
            if au.is_some_and(|f| f < l.debut || f > fin) {
                rejeter!("date de fin avant le début ou hors de l'année");
            }
            let ine = l.ine.as_deref().map(str::trim).filter(|s| !s.is_empty());
            let eleves: Vec<Uuid> = sqlx::query_scalar(
                "SELECT id FROM ent_eleve
                  WHERE etablissement_id = $1 AND fusionne_dans IS NULL
                    AND CASE WHEN $2::text IS NOT NULL THEN upper(ine) = upper($2)
                             ELSE lower(btrim(nom)) = lower(btrim($3)) AND lower(btrim(prenom)) = lower(btrim($4)) END
                  LIMIT 2",
            )
            .bind(e)
            .bind(ine)
            .bind(&l.nom)
            .bind(&l.prenom)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
            let eleve = match eleves.as_slice() {
                [u] => *u,
                [] => rejeter!("élève introuvable"),
                _ => rejeter!("plusieurs élèves de ce nom : indiquez l'INE"),
            };
            let code = l.code.trim();
            match l.genre.as_str() {
                "classe" | "groupe" => {
                    let classe = l.genre == "classe";
                    let cible: Option<Uuid> = sqlx::query_scalar(if classe {
                        "SELECT id FROM ent_classe WHERE etablissement_id = $1 AND annee_id = $2 AND lower(code) = lower($3) AND archivee_le IS NULL"
                    } else {
                        "SELECT id FROM ent_groupe WHERE etablissement_id = $1 AND annee_id = $2 AND lower(code) = lower($3)"
                    })
                    .bind(e)
                    .bind(annee_id)
                    .bind(code)
                    .fetch_optional(&mut *t)
                    .await
                    .map_err(db)?;
                    let Some(cible) = cible else {
                        rejeter!(if classe {
                            "classe inconnue dans cette année"
                        } else {
                            "groupe inconnu dans cette année"
                        })
                    };
                    // Une classe à la fois ; un groupe peut se cumuler avec d'autres, pas avec lui-même.
                    let chevauche: Vec<(Uuid, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
                        "SELECT coalesce(classe_id, groupe_id), date_debut, date_fin FROM ent_affectation
                          WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3
                            AND CASE WHEN $4 THEN classe_id IS NOT NULL ELSE groupe_id = $5 END
                            AND date_debut <= coalesce($7::date, date 'infinity')
                            AND coalesce(date_fin, date 'infinity') >= $6",
                    )
                    .bind(e)
                    .bind(eleve)
                    .bind(annee_id)
                    .bind(classe)
                    .bind(cible)
                    .bind(l.debut)
                    .bind(au)
                    .fetch_all(&mut *t)
                    .await
                    .map_err(db)?;
                    if chevauche.len() == 1 && chevauche[0] == (cible, l.debut, au) {
                        r.deja_presentes += 1;
                        continue;
                    }
                    if !chevauche.is_empty() {
                        rejeter!("chevauche une affectation déjà enregistrée");
                    }
                    r.a_creer += 1;
                    let id = Uuid::new_v4();
                    sqlx::query(
                        "INSERT INTO ent_affectation
                           (id, etablissement_id, annee_id, eleve_id, classe_id, groupe_id, date_debut, date_fin, source)
                         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,'lot')",
                    )
                    .bind(id)
                    .bind(e)
                    .bind(annee_id)
                    .bind(eleve)
                    .bind(classe.then_some(cible))
                    .bind((!classe).then_some(cible))
                    .bind(l.debut)
                    .bind(au)
                    .execute(&mut *t)
                    .await
                    .map_err(db)?;
                    if classe && au.is_none() && courante {
                        sqlx::query(
                            "UPDATE ent_eleve el SET classe = c.code, classe_id = c.id, updated_at = now() FROM ent_classe c
                              WHERE el.etablissement_id = $1 AND el.id = $2 AND c.etablissement_id = $1 AND c.id = $3",
                        )
                        .bind(e)
                        .bind(eleve)
                        .bind(cible)
                        .execute(&mut *t)
                        .await
                        .map_err(db)?;
                    }
                }
                "enseignement" => {
                    let offre: Option<Uuid> = sqlx::query_scalar(
                        "SELECT id FROM ent_offre_enseignement WHERE etablissement_id = $1 AND annee_id = $2 AND lower(code) = lower($3)",
                    )
                    .bind(e)
                    .bind(annee_id)
                    .bind(code)
                    .fetch_optional(&mut *t)
                    .await
                    .map_err(db)?;
                    let Some(offre) = offre else {
                        rejeter!("enseignement inconnu dans l'offre de cette année")
                    };
                    let suivis: Vec<(String, Option<NaiveDate>, Option<NaiveDate>)> = sqlx::query_as(
                        "SELECT etat, debut_le, quitte_le FROM ent_eleve_enseignement
                          WHERE etablissement_id = $1 AND eleve_id = $2 AND offre_id = $3 AND etat IN ('choisi','accepte','quitte')",
                    )
                    .bind(e)
                    .bind(eleve)
                    .bind(offre)
                    .fetch_all(&mut *t)
                    .await
                    .map_err(db)?;
                    if suivis
                        .iter()
                        .any(|(_, d, f)| *d == Some(l.debut) && *f == au)
                    {
                        r.deja_presentes += 1;
                        continue;
                    }
                    if suivis.iter().any(|(etat, d, f)| {
                        etat == "choisi"
                            || d.is_some_and(|d| {
                                au.is_none_or(|a| d <= a) && f.is_none_or(|f| f >= l.debut)
                            })
                    }) {
                        rejeter!("cet enseignement est déjà saisi pour cet élève sur la période");
                    }
                    r.a_creer += 1;
                    sqlx::query(
                        "INSERT INTO ent_eleve_enseignement
                           (id, etablissement_id, annee_id, eleve_id, offre_id, etat, choisi_le, debut_le,
                            quitte_le, fin_nature, motif, source, modifie_par)
                         VALUES ($1,$2,$3,$4,$5, CASE WHEN $7::date IS NULL THEN 'accepte' ELSE 'quitte' END, $6, $6, $7,
                            CASE WHEN $7::date IS NULL THEN NULL ELSE 'changement_en_cours_annee' END,
                            'Reprise de l''ancien logiciel', 'reprise_option', $8)",
                    )
                    .bind(Uuid::new_v4())
                    .bind(e)
                    .bind(annee_id)
                    .bind(eleve)
                    .bind(offre)
                    .bind(l.debut)
                    .bind(au)
                    .bind(a.user_id)
                    .execute(&mut *t)
                    .await
                    .map_err(db)?;
                }
                _ => rejeter!("type inconnu (classe, groupe ou enseignement)"),
            }
        }
        if apercu {
            // Tout a été joué dans la transaction : on l'abandonne.
            t.rollback().await.map_err(db)?;
            return Ok(r);
        }
        let ev = publier(
            &mut t,
            a,
            "referentiel.affectations_lot",
            annee_id,
            serde_json::json!({ "reprise": true, "creees": r.a_creer }),
        )
        .await?;
        t.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(r)
    }
}
