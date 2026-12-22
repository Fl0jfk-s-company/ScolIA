//! Import STS-web de la structure (socle 9, lot X6, statut expérimental) : divisions, groupes,
//! matières et services d'un export `sts_emp` lu par `ent_echanges::sts_structure`.
//!
//! **Idempotent** : l'import ne crée que ce qui manque (classe par code, groupe par code, matière
//! par code puis par libellé, service par enseignant × cible × matière) et ne modifie ni ne
//! supprime jamais l'existant. Un second passage sur le même fichier ne crée donc rien. Les
//! enseignants sont retrouvés **uniquement** par leur identifiant STS rattaché à un agent
//! (`ent_agent_identifiant`, système `sts`) : jamais par le nom. Un enseignant non rattaché laisse
//! ses services en attente, listés à l'écran ; après rattachement, on rejoue l'import.
//!
//! L'aperçu et la validation passent par la même fonction (`appliquer` : faux = rien d'écrit),
//! dans une seule transaction : tout ou rien.

use std::collections::{HashMap, HashSet};

use chrono::Utc;
use ent_auth::Action;
use ent_echanges::sts_structure::{CibleSts, LectureSts};
use ent_events::{types, AggregateKind, MetierEventDraft};
use ent_types::imports_sts::{BilanStsDto, LigneServiceStsDto, LigneStructureStsDto};
use serde_json::json;
use uuid::Uuid;

use crate::evaluations::db;
use crate::outbox::Publier;
use crate::referentiel_repo::{niveau_de_code, role_peut_lire_referentiel};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Ce que l'import a compris et (si `appliquer`) créé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanSts {
    pub bilan: BilanStsDto,
    pub structure: Vec<LigneStructureStsDto>,
    pub services: Vec<LigneServiceStsDto>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssueSts {
    /// Aucune année scolaire de l'établissement ne correspond au millésime du fichier.
    AnneeIntrouvable,
    /// L'année visée est clôturée : rien ne s'y écrit.
    AnneeCloturee,
    Plan(PlanSts),
}

/// Cible résolue d'un service.
#[derive(Clone, Copy)]
enum Resolue {
    Existante(Uuid),
    /// Sera créée par cet import (aperçu seulement).
    Future,
}

fn normaliser(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

struct Etat {
    classes: HashMap<String, Uuid>,
    groupes: HashMap<String, Uuid>,
    /// Codes de divisions archivées : ni réutilisées ni recréées (le code reste pris).
    classes_archivees: HashSet<String>,
    matieres_code: HashMap<String, (Uuid, String)>,
    matieres_libelle: HashMap<String, Vec<Uuid>>,
}

impl PgEnt {
    /// Aperçu (`appliquer = false`, aucune écriture) ou validation (`appliquer = true`) de la
    /// structure d'un export STS-web. Droit `imports.appliquer` ; la validation exige en plus la
    /// gestion du référentiel (elle crée des classes, des groupes et des services).
    pub async fn importer_sts_structure_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        lecture: &LectureSts,
        millesime: Option<i32>,
        appliquer: bool,
    ) -> Result<IssueSts, EntDbError> {
        if !self
            .a_action_etablissement(etab, actor, role, Action::ImportsAppliquer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if appliquer && !crate::referentiel_repo::role_peut_gerer_referentiel(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;

        // Année visée : le millésime du fichier, sinon l'année courante.
        let annee: Option<(Uuid, bool)> = sqlx::query_as(
            "SELECT id, cloturee_le IS NOT NULL FROM ent_annee_scolaire
              WHERE etablissement_id = $1
                AND ((($2::int) IS NULL AND courante)
                     OR EXTRACT(YEAR FROM date_debut)::int = $2)
              ORDER BY courante DESC LIMIT 1",
        )
        .bind(etab)
        .bind(millesime)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((annee_id, cloturee)) = annee else {
            return Ok(IssueSts::AnneeIntrouvable);
        };
        if cloturee {
            return Ok(IssueSts::AnneeCloturee);
        }

        let etat = charger(&mut tx, etab, annee_id).await?;

        // --- Structure : ce qui manque ---------------------------------------------------
        let mut structure: Vec<LigneStructureStsDto> = Vec::new();
        let mut bilan = BilanStsDto::default();
        let ligne =
            |genre: &str, code: &str, libelle: &str, existe: bool, detail: Option<String>| {
                LigneStructureStsDto {
                    genre: genre.into(),
                    code: code.into(),
                    libelle: libelle.into(),
                    statut: if existe { "existant" } else { "a_creer" }.into(),
                    detail,
                }
            };
        // Matières : le code d'abord, puis le libellé (à condition qu'il soit sans ambiguïté).
        let mut matiere_cible: HashMap<String, Option<Uuid>> = HashMap::new();
        for m in &lecture.matieres {
            let trouvee = etat
                .matieres_code
                .get(&m.code)
                .map(|(id, _)| *id)
                .or_else(
                    || match etat.matieres_libelle.get(&normaliser(&m.libelle)) {
                        Some(ids) if ids.len() == 1 => Some(ids[0]),
                        _ => None,
                    },
                );
            if trouvee.is_some() {
                bilan.matieres_existantes += 1;
            } else {
                bilan.matieres_nouvelles += 1;
            }
            matiere_cible.insert(m.code.clone(), trouvee);
            structure.push(ligne(
                "matiere",
                &m.code,
                &m.libelle,
                trouvee.is_some(),
                None,
            ));
        }
        for d in &lecture.divisions {
            if etat.classes_archivees.contains(&d.code) {
                let mut l = ligne(
                    "division",
                    &d.code,
                    &d.libelle,
                    false,
                    Some("division archivée : ni réutilisée ni recréée".into()),
                );
                l.statut = "archivee".into();
                structure.push(l);
                continue;
            }
            let existe = etat.classes.contains_key(&d.code);
            if existe {
                bilan.divisions_existantes += 1;
            } else {
                bilan.divisions_nouvelles += 1;
            }
            structure.push(ligne("division", &d.code, &d.libelle, existe, None));
        }
        for g in &lecture.groupes {
            let existe = etat.groupes.contains_key(&g.code);
            if existe {
                bilan.groupes_existants += 1;
            } else {
                bilan.groupes_nouveaux += 1;
            }
            let detail = match g.divisions.len() {
                0 => Some("aucune division déclarée : groupe transverse".to_string()),
                1 => None,
                k => Some(format!("{k} divisions : groupe transverse")),
            };
            structure.push(ligne("groupe", &g.code, &g.libelle, existe, detail));
        }

        // --- Écriture (validation seulement) ----------------------------------------------
        let mut etat = etat;
        if appliquer {
            for d in &lecture.divisions {
                if etat.classes.contains_key(&d.code) || etat.classes_archivees.contains(&d.code) {
                    continue;
                }
                sqlx::query(
                    "INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle, niveau)
                     VALUES ($1,$2,$3,$4,$5,$6)
                     ON CONFLICT (etablissement_id, annee_id, code) DO NOTHING",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(annee_id)
                .bind(&d.code)
                .bind(&d.libelle)
                .bind(niveau_de_code(&d.code))
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            for m in &lecture.matieres {
                if matiere_cible.get(&m.code).copied().flatten().is_some() {
                    continue;
                }
                sqlx::query(
                    "INSERT INTO ent_matiere (id, etablissement_id, code, libelle, source_nomenclature)
                     VALUES ($1,$2,$3,$4,'sts')
                     ON CONFLICT (etablissement_id, code) DO NOTHING",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(&m.code)
                .bind(&m.libelle)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            // Les groupes rattachés à une division unique la suivent : relecture des classes.
            let apres = charger(&mut tx, etab, annee_id).await?;
            for g in &lecture.groupes {
                if apres.groupes.contains_key(&g.code) {
                    continue;
                }
                let classe = (g.divisions.len() == 1)
                    .then(|| apres.classes.get(&g.divisions[0]).copied())
                    .flatten();
                sqlx::query(
                    "INSERT INTO ent_groupe (id, etablissement_id, annee_id, code, libelle, classe_id)
                     VALUES ($1,$2,$3,$4,$5,$6)
                     ON CONFLICT (etablissement_id, annee_id, code) DO NOTHING",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(annee_id)
                .bind(&g.code)
                .bind(&g.libelle)
                .bind(classe)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            etat = charger(&mut tx, etab, annee_id).await?;
            matiere_cible.clear();
            for m in &lecture.matieres {
                let id = etat
                    .matieres_code
                    .get(&m.code)
                    .map(|(id, _)| *id)
                    .or_else(
                        || match etat.matieres_libelle.get(&normaliser(&m.libelle)) {
                            Some(ids) if ids.len() == 1 => Some(ids[0]),
                            _ => None,
                        },
                    );
                matiere_cible.insert(m.code.clone(), id);
            }
            for l in &mut structure {
                if l.statut == "a_creer" {
                    l.statut = "cree".into();
                }
            }
        }

        // --- Enseignants : identifiant STS rattaché à un agent, lui-même lié à un compte ----
        let ids_sts: Vec<String> = lecture.enseignants.iter().map(|e| e.id.clone()).collect();
        let rattaches: Vec<(String, Uuid)> = sqlx::query_as(
            "SELECT ai.valeur, p.user_id
               FROM ent_agent_identifiant ai
               JOIN ent_agent a ON a.etablissement_id = ai.etablissement_id AND a.id = ai.agent_id
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE ai.etablissement_id = $1 AND ai.systeme = 'sts' AND ai.au IS NULL
                AND ai.valeur = ANY($2)
                AND a.fusionne_dans_agent_id IS NULL AND p.user_id IS NOT NULL",
        )
        .bind(etab)
        .bind(&ids_sts)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let compte_de: HashMap<String, Uuid> = rattaches.into_iter().collect();
        let comptes: Vec<Uuid> = compte_de.values().copied().collect();
        let roles: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT user_id, role FROM ent_membership
              WHERE etablissement_id = $1 AND user_id = ANY($2)",
        )
        .bind(etab)
        .bind(&comptes)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let personnel: HashSet<Uuid> = roles
            .into_iter()
            .filter(|(_, r)| role_peut_lire_referentiel(r))
            .map(|(u, _)| u)
            .collect();

        // Services déjà là (n'importe quel état : on ne ressuscite pas un service annulé).
        let existants: Vec<(Uuid, Option<Uuid>, Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
            "SELECT prof_user_id, classe_id, groupe_id, matiere_id
               FROM ent_service_enseignement
              WHERE etablissement_id = $1 AND annee_id = $2 AND prof_user_id = ANY($3)",
        )
        .bind(etab)
        .bind(annee_id)
        .bind(&comptes)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut deja: HashSet<(Uuid, Uuid, Option<Uuid>)> = existants
            .into_iter()
            .filter_map(|(p, c, g, m)| c.or(g).map(|cible| (p, cible, m)))
            .collect();

        let noms: HashMap<&str, Option<String>> = lecture
            .enseignants
            .iter()
            .map(|e| {
                let nom = match (&e.nom, &e.prenom) {
                    (Some(a), Some(b)) => Some(format!("{a} {b}")),
                    (Some(a), None) => Some(a.clone()),
                    (None, Some(b)) => Some(b.clone()),
                    (None, None) => None,
                };
                (e.id.as_str(), nom)
            })
            .collect();
        let libelles_matiere: HashMap<&str, &str> = lecture
            .matieres
            .iter()
            .map(|m| (m.code.as_str(), m.libelle.as_str()))
            .collect();
        let mut services: Vec<LigneServiceStsDto> = Vec::new();
        let mut a_inserer: Vec<(
            Uuid,
            Uuid,
            Option<Uuid>,
            Option<Uuid>,
            Option<Uuid>,
            String,
            Option<f64>,
        )> = Vec::new();

        for s in &lecture.services {
            let (nature, code) = match &s.cible {
                CibleSts::Division(c) => ("division", c.as_str()),
                CibleSts::Groupe(c) => ("groupe", c.as_str()),
            };
            let matiere_libelle = libelles_matiere
                .get(s.matiere.as_str())
                .copied()
                .unwrap_or(s.matiere.as_str())
                .to_string();
            let heures = s.heures_centiemes.filter(|h| *h <= 4000);
            let mut dto = LigneServiceStsDto {
                enseignant_id_sts: s.enseignant_id.clone(),
                enseignant_nom: noms.get(s.enseignant_id.as_str()).cloned().flatten(),
                matiere_code: s.matiere.clone(),
                matiere_libelle: matiere_libelle.clone(),
                cible_nature: nature.into(),
                cible_code: code.into(),
                heures_centiemes: s.heures_centiemes,
                statut: String::new(),
                detail: None,
            };
            let Some(prof) = compte_de.get(&s.enseignant_id).copied() else {
                dto.statut = "enseignant_non_rattache".into();
                dto.detail = Some(
                    "Aucun agent n'a cet identifiant STS : ajoutez-le dans la fiche de l'agent \
                     (identifiants externes), puis relancez l'import."
                        .into(),
                );
                bilan.services_non_rattaches += 1;
                services.push(dto);
                continue;
            };
            if !personnel.contains(&prof) {
                dto.statut = "enseignant_inactif".into();
                dto.detail = Some(
                    "Le compte de cet agent n'a pas de rôle de personnel dans l'établissement."
                        .into(),
                );
                bilan.services_non_rattaches += 1;
                services.push(dto);
                continue;
            }
            let cible = match &s.cible {
                CibleSts::Division(c) => etat.classes.get(c).copied().map(Resolue::Existante),
                CibleSts::Groupe(c) => etat.groupes.get(c).copied().map(Resolue::Existante),
            }
            .or_else(|| {
                // Aperçu : la division ou le groupe va être créé par cet import.
                let prevu = match &s.cible {
                    CibleSts::Division(c) => {
                        !etat.classes_archivees.contains(c)
                            && lecture.divisions.iter().any(|d| &d.code == c)
                    }
                    CibleSts::Groupe(c) => lecture.groupes.iter().any(|g| &g.code == c),
                };
                (prevu && !appliquer).then_some(Resolue::Future)
            });
            let Some(cible) = cible else {
                dto.statut = "cible_impossible".into();
                dto.detail =
                    Some("La division ou le groupe n'existe pas et n'a pas pu être créé.".into());
                bilan.services_impossibles += 1;
                services.push(dto);
                continue;
            };
            let matiere_id = matiere_cible.get(&s.matiere).copied().flatten();
            if appliquer && matiere_id.is_none() {
                dto.statut = "cible_impossible".into();
                dto.detail = Some("La matière n'a pas pu être créée.".into());
                bilan.services_impossibles += 1;
                services.push(dto);
                continue;
            }
            match cible {
                Resolue::Existante(id) => {
                    if deja.contains(&(prof, id, matiere_id)) {
                        dto.statut = "existant".into();
                        bilan.services_existants += 1;
                    } else {
                        deja.insert((prof, id, matiere_id));
                        dto.statut = if appliquer { "cree" } else { "a_creer" }.into();
                        bilan.services_nouveaux += 1;
                        let (classe, groupe) = match &s.cible {
                            CibleSts::Division(_) => (Some(id), None),
                            CibleSts::Groupe(_) => (None, Some(id)),
                        };
                        a_inserer.push((
                            Uuid::new_v4(),
                            prof,
                            matiere_id,
                            classe,
                            groupe,
                            matiere_libelle,
                            heures.map(|h| f64::from(h) / 100.0),
                        ));
                    }
                }
                Resolue::Future => {
                    dto.statut = "a_creer".into();
                    bilan.services_nouveaux += 1;
                }
            }
            services.push(dto);
        }

        if appliquer {
            for (id, prof, matiere_id, classe, groupe, libelle, h) in &a_inserer {
                // Une concurrence éventuelle sur l'index d'unicité n'est pas une erreur : le
                // service existe déjà.
                sqlx::query(
                    "INSERT INTO ent_service_enseignement
                       (id, etablissement_id, annee_id, prof_user_id, matiere_id, matiere_libelle,
                        classe_id, groupe_id, heures_hebdo, source)
                     VALUES ($1,$2,$3,$4,$5,$6,$7,$8,($9::double precision)::numeric(4,2),'import_sts')
                     ON CONFLICT DO NOTHING",
                )
                .bind(id)
                .bind(etab)
                .bind(annee_id)
                .bind(prof)
                .bind(matiere_id)
                .bind(libelle)
                .bind(classe)
                .bind(groupe)
                .bind(h)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            // Trace : comptes seulement, jamais de nom ni de contenu du fichier.
            tx.publier(MetierEventDraft {
                etablissement_id: etab,
                type_name: types::IMPORT_LOT_APPLIQUE.into(),
                aggregate: AggregateKind::Import,
                aggregate_id: Uuid::new_v4(),
                eleve_id: None,
                payload: json!({
                    "format": "sts_structure",
                    "date": Utc::now().to_rfc3339(),
                    "creees": {
                        "divisions": bilan.divisions_nouvelles,
                        "groupes": bilan.groupes_nouveaux,
                        "matieres": bilan.matieres_nouvelles,
                        "services": bilan.services_nouveaux,
                    },
                    "en_attente": bilan.services_non_rattaches,
                }),
                actor_user_id: Some(actor.to_string()),
            })
            .await?;
            tx.commit().await.map_err(db)?;
        }
        // Aperçu : la transaction est abandonnée (rien n'a été écrit).
        Ok(IssueSts::Plan(PlanSts {
            bilan,
            structure,
            services,
        }))
    }
}

async fn charger(tx: &mut TenantTx<'_>, etab: Uuid, annee_id: Uuid) -> Result<Etat, EntDbError> {
    let classes: Vec<(String, Uuid)> = sqlx::query_as(
        "SELECT code, id FROM ent_classe
          WHERE etablissement_id = $1 AND annee_id = $2 AND archivee_le IS NULL",
    )
    .bind(etab)
    .bind(annee_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    let groupes: Vec<(String, Uuid)> = sqlx::query_as(
        "SELECT code, id FROM ent_groupe WHERE etablissement_id = $1 AND annee_id = $2",
    )
    .bind(etab)
    .bind(annee_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    let matieres: Vec<(Uuid, String, String)> =
        sqlx::query_as("SELECT id, code, libelle FROM ent_matiere WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_all(&mut **tx)
            .await
            .map_err(db)?;
    let archivees: Vec<(String,)> = sqlx::query_as(
        "SELECT code FROM ent_classe
          WHERE etablissement_id = $1 AND annee_id = $2 AND archivee_le IS NOT NULL",
    )
    .bind(etab)
    .bind(annee_id)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    let mut etat = Etat {
        classes_archivees: archivees.into_iter().map(|(c,)| c).collect(),
        classes: classes.into_iter().collect(),
        groupes: groupes.into_iter().collect(),
        matieres_code: HashMap::new(),
        matieres_libelle: HashMap::new(),
    };
    for (id, code, libelle) in matieres {
        etat.matieres_libelle
            .entry(normaliser(&libelle))
            .or_default()
            .push(id);
        etat.matieres_code.insert(code, (id, libelle));
    }
    Ok(etat)
}

#[cfg(test)]
mod tests_unitaires {
    use super::*;

    #[test]
    fn normalisation_des_libelles() {
        assert_eq!(normaliser(" Mathématiques "), normaliser("MATHÉMATIQUES"));
        assert_ne!(normaliser("Maths"), normaliser("Anglais"));
    }
}
