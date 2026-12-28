//! Socle 39 (stages), §26 : reprise de l'ancien module. Deux sources : les stages déclarés de la première version
//! (`ent_convention_stage`) et un export de l'ancien outil (offres et conventions). Rien n'est rapproché par le
//! nom seul : l'élève de chaque convention est choisi à la main. Rejouable : l'identifiant du dossier est tiré de
//! celui de la source.

use chrono::NaiveDate;
use ent_auth::Action;
use ent_types::stages_reprise::*;
use sha2::{Digest, Sha256};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::ref_commun::{db, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::stages_st1::{evenement, fin, personne_de, tenant};

type R<T> = Result<T, EntDbError>;

const MAX_LIGNES: usize = 3000;

fn identifiant(etab: Uuid, genre: &str, source: &str) -> Uuid {
    let h = Sha256::digest(format!("{etab}/{genre}/{source}"));
    let mut o = [0u8; 16];
    o.copy_from_slice(&h[..16]);
    uuid::Builder::from_random_bytes(o).into_uuid()
}

fn date(t: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(t.get(..10)?, "%Y-%m-%d").ok()
}

fn coupe(t: &str, max: usize) -> String {
    t.trim().chars().take(max).collect()
}

fn dispositif(genre: &str) -> Option<&'static str> {
    match genre {
        "pfmp" => Some("pfmp"),
        "stage_observation" => Some("observation_college"),
        "autre" => Some("autre_encadre"),
        _ => None,
    }
}

/// Pourquoi cette convention ne devient pas un dossier.
fn probleme(c: &AncienneConvention) -> Option<String> {
    let p = if c.id.trim().is_empty() || c.id.len() > 100 {
        "identifiant absent"
    } else if dispositif(&c.internship_kind).is_none() {
        "ce n'est pas un stage scolaire"
    } else if c.company.name.trim().is_empty() {
        "organisme absent"
    } else {
        match (date(&c.schedule.period_start), date(&c.schedule.period_end)) {
            (Some(du), Some(au)) if au >= du && (au - du).num_days() <= 366 => return None,
            _ => "dates absentes ou incohérentes",
        }
    };
    Some(p.to_string())
}

impl PgEnt {
    async fn exiger_reprise_stages(&self, a: &Acteur<'_>) -> R<()> {
        for action in [Action::StagesPeriodesGerer, Action::StagesOrganismesGerer] {
            if !self
                .a_action_etablissement(a.etablissement_id, a.user_id, a.role, action)
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
        }
        Ok(())
    }

    pub async fn analyser_reprise_stages_for_actor(
        &self,
        a: &Acteur<'_>,
        export: &ExportAncienStages,
    ) -> R<AnalyseRepriseDto> {
        self.exiger_reprise_stages(a).await?;
        if export.conventions.len() > MAX_LIGNES || export.offers.len() > MAX_LIGNES {
            return Err(EntDbError::SaisieInvalide(
                "export trop gros : découpez-le par année",
            ));
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let mut conventions = Vec::new();
        for c in &export.conventions {
            let id = identifiant(etab, "convention", c.id.trim());
            let (deja,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_stage WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let naissance = c.student.date_naissance.as_deref().and_then(date);
            let lignes = sqlx::query(
                "SELECT e.id, concat_ws(' ', e.prenom, e.nom) AS nom, to_char(e.date_naissance, 'DD/MM/YYYY') AS ne
                   FROM ent_eleve e
                  WHERE e.etablissement_id = $1 AND e.fusionne_dans IS NULL
                    AND lower(e.nom) = lower($2) AND (lower(e.prenom) = lower($3) OR e.date_naissance = $4)
                  ORDER BY (e.date_naissance = $4) DESC NULLS LAST, e.nom, e.prenom, e.id LIMIT 8",
            )
            .bind(etab)
            .bind(c.student.last_name.trim())
            .bind(c.student.first_name.trim())
            .bind(naissance)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let mut candidats = Vec::new();
            for l in lignes {
                let eleve: Uuid = l.get("id");
                if self
                    .exiger_eleve_visible_conn(&mut tx, etab, a.user_id, a.role, eleve)
                    .await
                    .is_err()
                {
                    continue;
                }
                let mut libelle: String = l.get("nom");
                if let Some(n) = l.get::<Option<String>, _>("ne") {
                    libelle.push_str(&format!(", né(e) le {n}"));
                }
                candidats.push(CandidatRapprochementDto {
                    eleve_id: eleve,
                    libelle,
                });
            }
            conventions.push(LigneRepriseDto {
                source_id: c.id.trim().to_string(),
                eleve: coupe(
                    &format!(
                        "{} {} {}",
                        c.student.first_name, c.student.last_name, c.student.class_name
                    ),
                    200,
                ),
                organisme: coupe(&c.company.name, 200),
                du: date(&c.schedule.period_start),
                au: date(&c.schedule.period_end),
                candidats,
                deja_repris: deja,
                probleme: probleme(c),
            });
        }
        let ids: Vec<Uuid> = export
            .offers
            .iter()
            .map(|o| identifiant(etab, "offre", o.id.trim()))
            .collect();
        let (offres_deja, declares): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM ent_stage_offre WHERE etablissement_id = $1 AND id = ANY($2)),
                    (SELECT count(*) FROM ent_convention_stage v WHERE v.etablissement_id = $1
                        AND NOT EXISTS (SELECT 1 FROM ent_stage s WHERE s.etablissement_id = $1 AND s.id = v.id))",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        fin(tx).await?;
        Ok(AnalyseRepriseDto {
            conventions,
            offres: export.offers.len() as u32,
            offres_deja_reprises: offres_deja as u32,
            declares_a_reprendre: declares as u32,
        })
    }

    pub async fn appliquer_reprise_stages_for_actor(
        &self,
        a: &Acteur<'_>,
        b: AppliquerRepriseBody,
    ) -> R<BilanRepriseDto> {
        self.exiger_reprise_stages(a).await?;
        if b.export.conventions.len() > MAX_LIGNES || b.export.offers.len() > MAX_LIGNES {
            return Err(EntDbError::SaisieInvalide(
                "export trop gros : découpez-le par année",
            ));
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        // Deux reprises ne se croisent pas : sinon les organismes seraient créés deux fois.
        sqlx::query(
            "SELECT pg_advisory_xact_lock(hashtextextended('stages_reprise/' || $1::text, 0))",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let personne = personne_de(&mut tx, etab, a.user_id).await?;
        let jour = crate::documents_signature_repo::jour_etab(&mut tx, etab).await?;
        let mut bilan = BilanRepriseDto {
            dossiers: 0,
            organismes: 0,
            offres: 0,
            ecartes: Vec::new(),
            signees_a_enregistrer: 0,
        };

        for c in &b.export.conventions {
            let source = c.id.trim();
            let Some(choix) = b.choix.iter().find(|x| x.source_id == source) else {
                continue;
            };
            if let Some(p) = probleme(c) {
                bilan.ecartes.push(format!("{} : {p}", c.company.name));
                continue;
            }
            self.exiger_eleve_visible_conn(&mut tx, etab, a.user_id, a.role, choix.eleve_id)
                .await?;
            let id = identifiant(etab, "convention", source);
            let (du, au) = (date(&c.schedule.period_start), date(&c.schedule.period_end));
            let passe = au.is_some_and(|au| au < jour);
            // Une signature de l'ancien outil ne vaut pas preuve ici : un stage à venir se termine dans le dossier.
            let etat = match c.status.as_str() {
                "cancelled" => "annule",
                "archived" => "clos",
                "signed" if passe => "clos",
                "admin_rejected" => "a_corriger",
                _ => "en_preparation",
            };
            let (libre,): (bool,) = sqlx::query_as(
                "SELECT NOT EXISTS (SELECT 1 FROM ent_stage WHERE etablissement_id = $1 AND id = $2)
                    AND ($5 IN ('annule') OR NOT EXISTS (SELECT 1 FROM ent_stage s
                          WHERE s.etablissement_id = $1 AND s.eleve_id = $3 AND s.etat NOT IN ('recherche', 'annule')
                            AND s.du <= $6 AND s.au >= $4))",
            )
            .bind(etab)
            .bind(id)
            .bind(choix.eleve_id)
            .bind(du)
            .bind(etat)
            .bind(au)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !libre {
                bilan.ecartes.push(format!(
                    "{} : déjà repris, ou l'élève a un autre stage à ces dates",
                    c.company.name
                ));
                continue;
            }
            let entreprise =
                organisme(&mut tx, a, personne, &c.company, &mut bilan.organismes).await?;
            sqlx::query(
                "INSERT INTO ent_stage (id, etablissement_id, eleve_id, dispositif_code, entreprise_id, du, au, etat,
                        source, cree_par_personne_id)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,'reprise_nextjs',$9)",
            )
            .bind(id)
            .bind(etab)
            .bind(choix.eleve_id)
            .bind(dispositif(&c.internship_kind))
            .bind(entreprise)
            .bind(du)
            .bind(au)
            .bind(etat)
            .bind(personne)
            .execute(&mut *tx)
            .await
            .map_err(crate::stage_repo::ecriture)?;
            bilan.dossiers += 1;
            if c.status == "signed" && !passe {
                bilan.signees_a_enregistrer += 1;
            }
        }

        for o in &b.export.offers {
            let source = o.id.trim();
            if source.is_empty() || o.company_name.trim().is_empty() {
                bilan
                    .ecartes
                    .push("offre sans identifiant ou sans organisme".to_string());
                continue;
            }
            // Une offre en attente n'est pas publiée par la reprise ; une offre passée est close.
            let du = o.period_start.as_deref().and_then(date);
            let au = o.period_end.as_deref().and_then(date);
            let (du, au) = match (du, au) {
                (Some(d), Some(a)) if a >= d => (Some(d), Some(a)),
                _ => (None, None),
            };
            let etat = match o.status.as_str() {
                "approved" if au.is_none_or(|a| a >= jour) => "publiee",
                "pending" => "proposee",
                "rejected" => "refusee",
                "filled" => "pourvue",
                _ => "close",
            };
            let entreprise = if etat == "publiee" {
                let e = AncienneEntreprise {
                    name: o.company_name.clone(),
                    ..Default::default()
                };
                Some(organisme(&mut tx, a, personne, &e, &mut bilan.organismes).await?)
            } else {
                None
            };
            let description = coupe(&o.description, 2000);
            let n = sqlx::query(
                "INSERT INTO ent_stage_offre (id, etablissement_id, entreprise_id, organisme_propose, intitule,
                        description, dispositif_code, places, du, au, etat, deposee_par_user_id)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12) ON CONFLICT (id) DO NOTHING",
            )
            .bind(identifiant(etab, "offre", source))
            .bind(etab)
            .bind(entreprise)
            .bind(coupe(&o.company_name, 200))
            .bind(coupe(&format!("Stage chez {}", o.company_name.trim()), 160))
            .bind((!description.is_empty()).then_some(description))
            .bind(dispositif(&o.kind))
            .bind(o.positions_count.clamp(1, 100) as i16)
            .bind(du)
            .bind(au)
            .bind(etat)
            .bind(a.user_id)
            .execute(&mut *tx)
            .await
            .map_err(crate::stage_repo::ecriture)?;
            bilan.offres += n.rows_affected() as u32;
        }

        if let Some(code) = b.dispositif_declares.as_deref() {
            let n = sqlx::query(
                "INSERT INTO ent_stage (id, etablissement_id, eleve_id, dispositif_code, entreprise_id, du, au, etat,
                        source, cree_par_personne_id)
                 SELECT v.id, v.etablissement_id, v.eleve_id, $2, v.entreprise_id, v.debut, v.fin,
                        CASE v.statut WHEN 'annulee' THEN 'annule' WHEN 'cloturee' THEN 'clos' ELSE 'trouve' END,
                        'reprise_rust_082', $3
                   FROM ent_convention_stage v
                   JOIN ent_eleve e ON e.etablissement_id = v.etablissement_id AND e.id = v.eleve_id
                  WHERE v.etablissement_id = $1 AND v.fin - v.debut <= 366
                    AND NOT EXISTS (SELECT 1 FROM ent_stage s WHERE s.etablissement_id = $1 AND (s.id = v.id
                          OR (v.statut <> 'annulee' AND s.eleve_id = v.eleve_id AND s.etat NOT IN ('recherche', 'annule')
                              AND s.du <= v.fin AND s.au >= v.debut)))
                 ON CONFLICT DO NOTHING",
            )
            .bind(etab)
            .bind(code)
            .bind(personne)
            .execute(&mut *tx)
            .await
            .map_err(crate::stage_repo::ecriture)?;
            bilan.dossiers += n.rows_affected() as u32;
        }

        evenement(
            &mut tx,
            etab,
            "stages.reprise",
            etab,
            a.user_id,
            serde_json::json!({ "dossiers": bilan.dossiers, "offres": bilan.offres, "organismes": bilan.organismes }),
        )
        .await?;
        fin(tx).await?;
        Ok(bilan)
    }
}

/// L'organisme du carnet : par SIRET, sinon par nom et code postal ; créé s'il manque.
async fn organisme(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    personne: Option<Uuid>,
    e: &AncienneEntreprise,
    crees: &mut u32,
) -> R<Uuid> {
    let etab = a.etablissement_id;
    let nom = coupe(&e.name, 200);
    let siret: Option<String> = e
        .siret
        .as_deref()
        .map(|s| s.chars().filter(char::is_ascii_digit).collect::<String>())
        .filter(|s| s.len() == 14);
    let cp = e
        .postal_code
        .as_deref()
        .map(str::trim)
        .filter(|c| c.len() == 5);
    let trouve: Option<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM ent_entreprise
          WHERE etablissement_id = $1 AND (siret = $2
                OR (lower(raison_sociale) = lower($3) AND ($4::text IS NULL OR code_postal IS NULL OR code_postal = $4)))
          ORDER BY (siret = $2) DESC NULLS LAST, id LIMIT 1",
    )
    .bind(etab)
    .bind(&siret)
    .bind(&nom)
    .bind(cp)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    if let Some((id,)) = trouve {
        return Ok(id);
    }
    let id = Uuid::new_v4();
    let adresse = coupe(
        &[
            e.address.trim(),
            cp.unwrap_or_default(),
            e.city.as_deref().unwrap_or_default().trim(),
        ]
        .iter()
        .filter(|p| !p.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" "),
        300,
    );
    sqlx::query(
        "INSERT INTO ent_entreprise (id, etablissement_id, raison_sociale, siret, adresse, code_postal,
                created_by_user_id, cree_par_personne_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
    )
    .bind(id)
    .bind(etab)
    .bind(&nom)
    .bind(&siret)
    .bind(&adresse)
    .bind(cp)
    .bind(a.user_id)
    .bind(personne)
    .execute(&mut *conn)
    .await
    .map_err(crate::stage_repo::ecriture)?;
    *crees += 1;
    Ok(id)
}
