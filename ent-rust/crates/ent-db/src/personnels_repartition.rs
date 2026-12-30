//! Personnels, lot P8 — préparation de la répartition de l'année suivante (`06_PERSONNELS.md` §8.5, PRS-50 et
//! PRS-52 ; migration : aucune, tout repose sur les tables du lot P3).
//!
//! * **aperçu** (`apercu_reconduction_for_actor`) : pour chaque service de l'année source (ouvert ou clos), la classe
//!   ou le groupe de MÊME CODE l'année cible (la classe « montée » est celle que la reconduction des structures du
//!   socle 5 a créée), l'équivalent déjà présent, le titulaire encore disponible. Rien n'est écrit ;
//! * **application** (`reconduire_repartition_for_actor`, une transaction) : crée les services en état `prevu`
//!   (source `reconduction`), avec leur titulaire s'il a un engagement en cours à la rentrée. Rejouable : un
//!   équivalent déjà présent n'est jamais dupliqué. Un titulaire parti ou fusionné laisse le service **vacant**, jamais
//!   un titulaire fantôme ; aucun effet sur les droits (un service `prevu` n'ouvre rien) ;
//! * **comparaison** (`comparaison_repartition_for_actor`) : N contre N+1, par agent, sans nom ;
//! * **ouverture** (`ouvrir_repartition_for_actor`, PRS-52) : services `prevu` → `ouvert`, sur confirmation, l'année
//!   devant être la courante.
//!
//! Droit : `services.gerer` pour tout (aperçu et comparaison compris : la préparation de la rentrée est une tâche de
//! direction et de secrétariat, la lecture simple des services ne suffit pas).

use std::collections::{HashMap, HashSet};

use chrono::NaiveDate;
use ent_auth::Action;
use ent_events::types;
use ent_types::personnels_repartition::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::dossier_personnes::aujourdhui_tx;
use crate::personnels::{conflit, db, ecriture, introuvable, invalide, journal_tx};
use crate::personnels_services::{inserer_intervention_tx, publier_service_tx, vacant_tx};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

#[derive(sqlx::FromRow)]
pub(crate) struct Annee {
    pub(crate) date_debut: NaiveDate,
    pub(crate) date_fin: NaiveDate,
    pub(crate) statut: String,
}

#[derive(sqlx::FromRow)]
struct LigneSrv {
    id: Uuid,
    classe_code: Option<String>,
    groupe_code: Option<String>,
    matiere_id: Option<Uuid>,
    matiere_libelle: String,
    matiere: String,
    modalite: String,
    code: Option<String>,
    heures_hebdo: Option<f64>,
    heures_annuelles: Option<f64>,
    titulaire: Option<Uuid>,
    titulaire_heures: Option<f64>,
}

/// Clé d'équivalence d'un service d'une année à l'autre : cible (par code), matière, modalité, code.
type Cle = (
    Option<String>,
    Option<String>,
    Option<Uuid>,
    String,
    String,
    String,
);

fn cle(l: &LigneSrv) -> Cle {
    let libelle = if l.matiere_id.is_some() {
        String::new()
    } else {
        l.matiere.to_lowercase()
    };
    (
        l.classe_code.clone(),
        l.groupe_code.clone(),
        l.matiere_id,
        libelle,
        l.modalite.clone(),
        l.code.clone().unwrap_or_default(),
    )
}

pub(crate) async fn annee_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Annee, EntDbError> {
    sqlx::query_as(
        "SELECT date_debut, date_fin, statut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

/// Services d'une année avec leur titulaire encore en fonction à la fin de l'année.
async fn services_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    fin: NaiveDate,
) -> Result<Vec<LigneSrv>, EntDbError> {
    sqlx::query_as(
        "SELECT s.id, c.code AS classe_code, g.code AS groupe_code, s.matiere_id,
                s.matiere_libelle, coalesce(nullif(s.matiere_libelle, ''), m.libelle, '') AS matiere,
                s.modalite, s.code, s.heures_hebdo::float8 AS heures_hebdo,
                s.heures_annuelles::float8 AS heures_annuelles,
                t.agent_id AS titulaire, t.heures_hebdo::float8 AS titulaire_heures
           FROM ent_service_enseignement s
           LEFT JOIN ent_classe c ON c.etablissement_id = s.etablissement_id AND c.id = s.classe_id
           LEFT JOIN ent_groupe g ON g.etablissement_id = s.etablissement_id AND g.id = s.groupe_id
           LEFT JOIN ent_matiere m ON m.etablissement_id = s.etablissement_id AND m.id = s.matiere_id
           LEFT JOIN LATERAL (
                SELECT i.agent_id, i.heures_hebdo FROM ent_service_intervenant i
                 WHERE i.etablissement_id = s.etablissement_id AND i.service_id = s.id
                   AND i.nature = 'titulaire' AND i.annule_le IS NULL AND (i.au IS NULL OR i.au >= $3)
                 ORDER BY i.du DESC LIMIT 1) t ON true
          WHERE s.etablissement_id = $1 AND s.annee_id = $2 AND s.etat <> 'annule'
          ORDER BY c.code NULLS LAST, g.code NULLS LAST, 6, s.id",
    )
    .bind(etab)
    .bind(annee)
    .bind(fin)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// Cibles de l'année : code → identifiant (classes non archivées, groupes).
async fn cibles_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
) -> Result<(HashMap<String, Uuid>, HashMap<String, Uuid>), EntDbError> {
    let classes: Vec<(String, Uuid)> = sqlx::query_as(
        "SELECT code, id FROM ent_classe WHERE etablissement_id = $1 AND annee_id = $2 AND archivee_le IS NULL",
    )
    .bind(etab)
    .bind(annee)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let groupes: Vec<(String, Uuid)> = sqlx::query_as(
        "SELECT code, id FROM ent_groupe WHERE etablissement_id = $1 AND annee_id = $2",
    )
    .bind(etab)
    .bind(annee)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok((classes.into_iter().collect(), groupes.into_iter().collect()))
}

/// L'agent existe, n'est pas fusionné et a un engagement en cours à `jour`.
pub(crate) async fn agent_disponible_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    agent: Uuid,
    jour: NaiveDate,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_agent a WHERE a.etablissement_id = $1 AND a.id = $2
                           AND a.fusionne_dans_agent_id IS NULL)
            AND EXISTS (SELECT 1 FROM ent_agent_engagement e WHERE e.etablissement_id = $1 AND e.agent_id = $2
                           AND e.annule_le IS NULL AND e.du <= $3 AND (e.au IS NULL OR e.au >= $3))",
    )
    .bind(etab)
    .bind(agent)
    .bind(jour)
    .fetch_one(conn)
    .await
    .map_err(db)
}

struct Plan {
    dto: ReconductionDto,
    /// Index de ligne → (classe cible, groupe cible) pour les lignes à créer.
    a_creer: Vec<(usize, Option<Uuid>, Option<Uuid>, bool)>,
    sources: Vec<LigneSrv>,
    debut_cible: NaiveDate,
}

async fn plan_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    b: &ReconduireRepartitionBody,
) -> Result<Plan, EntDbError> {
    if b.source_annee_id == b.cible_annee_id {
        return Err(invalide("L'année cible doit différer de l'année source."));
    }
    let source = annee_tx(conn, etab, b.source_annee_id).await?;
    let cible = annee_tx(conn, etab, b.cible_annee_id).await?;
    if cible.statut == "cloturee" {
        return Err(conflit("L'année cible est clôturée."));
    }
    if cible.date_debut <= source.date_debut {
        return Err(invalide("L'année cible doit suivre l'année source."));
    }
    let sources: Vec<LigneSrv> = services_tx(conn, etab, b.source_annee_id, source.date_fin)
        .await?
        .into_iter()
        .collect();
    // Services déjà présents l'année cible (n'importe quel titulaire).
    let existants: HashSet<Cle> = services_tx(conn, etab, b.cible_annee_id, cible.date_fin)
        .await?
        .iter()
        .map(cle)
        .collect();
    let (classes, groupes) = cibles_tx(conn, etab, b.cible_annee_id).await?;
    let choisis: Option<HashSet<Uuid>> = b.services.as_ref().map(|v| v.iter().copied().collect());
    let mut dto = ReconductionDto {
        source_annee_id: b.source_annee_id,
        cible_annee_id: b.cible_annee_id,
        appliquee: false,
        lignes: Vec::new(),
        reconduits: 0,
        deja_presents: 0,
        sans_cible: 0,
        titulaires_reconduits: 0,
        titulaires_indisponibles: 0,
    };
    let mut a_creer = Vec::new();
    let mut dispo: HashMap<Uuid, bool> = HashMap::new();
    for (i, l) in sources.iter().enumerate() {
        let classe = l.classe_code.as_ref().and_then(|c| classes.get(c)).copied();
        let groupe = l.groupe_code.as_ref().and_then(|c| groupes.get(c)).copied();
        let (decision, titulaire) = if choisis.as_ref().is_some_and(|s| !s.contains(&l.id)) {
            ("laisse_de_cote", "non_demande")
        } else if classe.is_none() && groupe.is_none() {
            dto.sans_cible += 1;
            ("sans_cible", "non_demande")
        } else if existants.contains(&cle(l)) {
            dto.deja_presents += 1;
            ("deja_present", "non_demande")
        } else {
            let titulaire = match l.titulaire {
                None => "aucun",
                Some(_) if !b.avec_titulaires => "non_demande",
                Some(a) => {
                    let ok = match dispo.get(&a) {
                        Some(v) => *v,
                        None => {
                            let v = agent_disponible_tx(conn, etab, a, cible.date_debut).await?;
                            dispo.insert(a, v);
                            v
                        }
                    };
                    if ok {
                        dto.titulaires_reconduits += 1;
                        "reconductible"
                    } else {
                        dto.titulaires_indisponibles += 1;
                        "indisponible"
                    }
                }
            };
            dto.reconduits += 1;
            a_creer.push((i, classe, groupe, titulaire == "reconductible"));
            ("reconductible", titulaire)
        };
        dto.lignes.push(LigneReconductionDto {
            service_id: l.id,
            classe_code: l.classe_code.clone(),
            groupe_code: l.groupe_code.clone(),
            matiere: l.matiere.clone(),
            modalite: l.modalite.clone(),
            code: l.code.clone(),
            heures_hebdo: l.heures_hebdo,
            titulaire_agent_id: l.titulaire,
            decision: decision.to_string(),
            titulaire: titulaire.to_string(),
            nouveau_service_id: None,
        });
    }
    Ok(Plan {
        dto,
        a_creer,
        sources,
        debut_cible: cible.date_debut,
    })
}

impl PgEnt {
    /// PRS-50 — aperçu : ce que la reconduction ferait. Rien n'est écrit.
    pub async fn apercu_reconduction_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ReconduireRepartitionBody,
    ) -> Result<ReconductionDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::ServicesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Ok(plan_tx(&mut tx, etab, b).await?.dto)
    }

    /// PRS-50 — applique la reconduction : services `prevu`, titulaires disponibles reconduits, rejouable.
    pub async fn reconduire_repartition_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ReconduireRepartitionBody,
    ) -> Result<ReconductionDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::ServicesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut plan = plan_tx(&mut tx, etab, b).await?;
        for (i, classe, groupe, avec_titulaire) in plan.a_creer.clone() {
            let l = &plan.sources[i];
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_service_enseignement
                   (id, etablissement_id, annee_id, matiere_id, matiere_libelle, classe_id, groupe_id,
                    modalite, code, heures_hebdo, heures_annuelles, etat, source)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10::float8::numeric(4,2),$11::float8::numeric(6,2),
                         'prevu','reconduction')",
            )
            .bind(id)
            .bind(etab)
            .bind(b.cible_annee_id)
            .bind(l.matiere_id)
            .bind(&l.matiere_libelle)
            .bind(classe)
            .bind(groupe)
            .bind(&l.modalite)
            .bind(l.code.as_deref())
            .bind(l.heures_hebdo)
            .bind(l.heures_annuelles)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
            if avec_titulaire {
                if let Some(agent) = l.titulaire {
                    inserer_intervention_tx(
                        &mut tx,
                        etab,
                        actor,
                        id,
                        agent,
                        "titulaire",
                        plan.debut_cible,
                        None,
                        l.titulaire_heures,
                        None,
                        "reconduction",
                        Some(l.id),
                        None,
                    )
                    .await?;
                }
            }
            publier_service_tx(
                &mut tx,
                etab,
                types::SERVICE_CREE,
                id,
                json!({ "service_id": id, "annee_id": b.cible_annee_id, "classe_id": classe,
                        "groupe_id": groupe, "matiere_id": l.matiere_id, "etat": "prevu",
                        "origine": "reconduction" }),
                actor,
            )
            .await?;
            plan.dto.lignes[i].nouveau_service_id = Some(id);
            plan.dto.lignes[i].decision = "reconduit".to_string();
            if avec_titulaire {
                plan.dto.lignes[i].titulaire = "reconduit".to_string();
            }
        }
        let comptes = json!({ "source_annee_id": b.source_annee_id, "cible_annee_id": b.cible_annee_id,
                              "services": plan.dto.reconduits, "titulaires": plan.dto.titulaires_reconduits,
                              "titulaires_indisponibles": plan.dto.titulaires_indisponibles });
        journal_tx(
            &mut tx,
            etab,
            "repartition_reconduite",
            "Répartition reconduite vers l'année suivante",
            comptes.clone(),
            actor,
        )
        .await?;
        publier_service_tx(
            &mut tx,
            etab,
            types::SERVICE_REPARTITION_RECONDUITE,
            b.cible_annee_id,
            comptes,
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        plan.dto.appliquee = true;
        Ok(plan.dto)
    }

    /// PRS-50 — comparaison N / N+1 par agent, sans nom.
    pub async fn comparaison_repartition_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        source_annee_id: Uuid,
        cible_annee_id: Uuid,
    ) -> Result<ComparaisonRepartitionDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::ServicesGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let source = annee_tx(&mut tx, etab, source_annee_id).await?;
        let cible = annee_tx(&mut tx, etab, cible_annee_id).await?;
        let a = services_tx(&mut tx, etab, source_annee_id, source.date_fin).await?;
        let b = services_tx(&mut tx, etab, cible_annee_id, cible.date_fin).await?;
        let cles_a: HashSet<Cle> = a.iter().map(cle).collect();
        let cles_b: HashSet<Cle> = b.iter().map(cle).collect();
        let mut agents: HashMap<Uuid, LigneAgentComparaisonDto> = HashMap::new();
        for (liste, est_source) in [(&a, true), (&b, false)] {
            for l in liste.iter() {
                let Some(ag) = l.titulaire else { continue };
                let e = agents.entry(ag).or_insert(LigneAgentComparaisonDto {
                    agent_id: ag,
                    services_source: 0,
                    heures_source: 0.0,
                    services_cible: 0,
                    heures_cible: 0.0,
                });
                let h = l.titulaire_heures.or(l.heures_hebdo).unwrap_or(0.0);
                if est_source {
                    e.services_source += 1;
                    e.heures_source += h;
                } else {
                    e.services_cible += 1;
                    e.heures_cible += h;
                }
            }
        }
        let mut agents: Vec<_> = agents.into_values().collect();
        agents.sort_by_key(|x| x.agent_id);
        Ok(ComparaisonRepartitionDto {
            source_annee_id,
            cible_annee_id,
            services_source: a.len() as i64,
            services_cible: b.len() as i64,
            vacants_cible: b.iter().filter(|l| l.titulaire.is_none()).count() as i64,
            non_reconduits: a.iter().filter(|l| !cles_b.contains(&cle(l))).count() as i64,
            nouveaux: b.iter().filter(|l| !cles_a.contains(&cle(l))).count() as i64,
            agents,
        })
    }

    /// PRS-52 — ouvre les services prévus de l'année courante, sur confirmation.
    pub async fn ouvrir_repartition_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &OuvrirRepartitionBody,
    ) -> Result<OuvertureRepartitionDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::ServicesGerer)
            .await?;
        if !b.confirmer {
            return Err(invalide(
                "Confirmation requise : l'ouverture rend les titulaires visibles.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let annee = annee_tx(&mut tx, etab, b.annee_id).await?;
        if annee.statut != "courante" {
            return Err(conflit(
                "Seuls les services prévus de l'année courante s'ouvrent.",
            ));
        }
        let prevus: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_service_enseignement
              WHERE etablissement_id = $1 AND annee_id = $2 AND etat = 'prevu' ORDER BY id",
        )
        .bind(etab)
        .bind(b.annee_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let choisis: Vec<Uuid> = match &b.services {
            Some(v) => prevus.iter().copied().filter(|id| v.contains(id)).collect(),
            None => prevus.clone(),
        };
        let demandes = b.services.as_ref().map_or(prevus.len(), Vec::len);
        let mut vacants = 0;
        for id in &choisis {
            sqlx::query(
                "UPDATE ent_service_enseignement SET etat = 'ouvert', etat_par_user_id = $3
                  WHERE etablissement_id = $1 AND id = $2 AND etat = 'prevu'",
            )
            .bind(etab)
            .bind(id)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
            publier_service_tx(
                &mut tx,
                etab,
                types::SERVICE_OUVERT,
                *id,
                json!({ "service_id": id, "annee_id": b.annee_id }),
                actor,
            )
            .await?;
            if vacant_tx(&mut tx, etab, *id, jour).await? {
                vacants += 1;
                publier_service_tx(
                    &mut tx,
                    etab,
                    types::SERVICE_VACANT,
                    *id,
                    json!({ "service_id": id, "depuis": jour }),
                    actor,
                )
                .await?;
            }
        }
        sqlx::query("SELECT ent_service_projection_rafraichir($1)")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journal_tx(
            &mut tx,
            etab,
            "repartition_ouverte",
            "Répartition ouverte",
            json!({ "annee_id": b.annee_id, "services": choisis.len(), "vacants": vacants }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(OuvertureRepartitionDto {
            annee_id: b.annee_id,
            le: jour,
            ouverts: choisis.len() as i64,
            vacants,
            ignores: demandes.saturating_sub(choisis.len()) as i64,
        })
    }
}
