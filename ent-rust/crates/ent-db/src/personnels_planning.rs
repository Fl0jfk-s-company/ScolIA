//! Personnels, lot P15a : postes de service et planning des personnels non enseignants
//! (`06_PERSONNELS.md` §8.14, §10.11 ; PRS-133, PRS-134, PRS-135 ; R-P10 ; migration 6450).
//!
//! | Commande / lecture                              | Effet                                                                        |
//! |-------------------------------------------------|------------------------------------------------------------------------------|
//! | `creer_poste`, `fermer_poste`, `postes`         | postes (grille, cantine, étude, nuit…) ; jamais supprimés, fermés à une date |
//! | `poser_regle`, `annuler_regle`                  | un agent tient un poste selon son cycle (jours, semaines A/B) entre deux dates |
//! | `poser_exception`, `annuler_exception`          | ajout ou retrait ponctuel, motif codé                                        |
//! | `demander/accepter/refuser/valider/annuler_echange` (PRS-134) | échange entre deux agents, validé par le responsable            |
//! | `planning_for_actor` (PRS-135)                  | qui est de service un jour, ou **maintenant**, avec les trous et les absents |
//! | `mon_planning_for_actor`                        | ses propres services (portée « moi », aucun droit à accorder)                |
//! | `compteurs_for_actor` (R-P10)                   | heures planifiées comparées aux heures dues de l'engagement                  |
//!
//! Garanties : jours fermés lus au socle 5 (`ent_periode_vacances`) et semaines A/B au calendrier de l'établissement
//! (`ent_edt_calendrier_ab`) ; absences lues au socle 15 (`ent_absp_absence`), jamais recopiées ; **aucune donnée de
//! paie** (seulement des heures) ; au plus une exception active par (agent, poste, jour) : poser une exception
//! remplace la précédente et n'écrit que si elle change l'état calculé ; un échange validé écrit ses exceptions
//! dans la même transaction ; coordonnées : le nom seul est rendu (le moyen de joindre passe par l'annuaire).

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{Datelike, Duration, NaiveDate, NaiveTime};
use ent_auth::Action;
use ent_events::types;
use ent_types::personnels_planning::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::dossier_personnes::aujourdhui_tx;
use crate::personnels::{
    agent_du_compte_tx, agent_tx, conflit, db, ecriture, introuvable, invalide, journal_tx,
    publier_tx,
};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const NATURES: [&str; 7] = [
    "surveillance",
    "accueil",
    "restauration",
    "entretien",
    "internat_nuit",
    "astreinte",
    "autre",
];
const MOTIFS: [&str; 7] = [
    "echange",
    "remplacement",
    "formation",
    "reunion",
    "besoin_service",
    "recuperation",
    "autre",
];
/// Plus longue période lue d'un coup (compteurs, planning personnel).
const PERIODE_MAX_JOURS: i64 = 400;

// ---------------------------------------------------------------------------------------------------------------------
// Calcul pur du planning
// ---------------------------------------------------------------------------------------------------------------------

#[derive(Debug, Clone, sqlx::FromRow)]
pub(crate) struct Poste {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub nature: String,
    pub heure_debut: NaiveTime,
    pub heure_fin: NaiveTime,
    pub jours: Vec<i16>,
    pub semaine: Option<String>,
    pub effectif_min: i16,
    pub ferme_le: Option<NaiveDate>,
}

impl Poste {
    fn heures(&self) -> f64 {
        (self.heure_fin - self.heure_debut).num_minutes() as f64 / 60.0
    }
    fn dto(&self) -> PosteDto {
        PosteDto {
            id: self.id,
            code: self.code.clone(),
            libelle: self.libelle.clone(),
            nature: self.nature.clone(),
            heure_debut: self.heure_debut,
            heure_fin: self.heure_fin,
            jours: self.jours.clone(),
            semaine: self.semaine.clone(),
            effectif_min: self.effectif_min,
            ferme_le: self.ferme_le,
        }
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(dead_code)] // lignes lues telles quelles ; certains champs ne servent qu'aux tests
pub(crate) struct Regle {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub poste_id: Uuid,
    pub jours: Option<Vec<i16>>,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

#[derive(Debug, Clone, sqlx::FromRow)]
#[allow(dead_code)] // lignes lues telles quelles ; certains champs ne servent qu'aux tests
pub(crate) struct Exc {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub poste_id: Uuid,
    pub jour: NaiveDate,
    pub nature: String,
    pub motif_code: String,
    pub echange_id: Option<Uuid>,
}

#[derive(Debug, Default)]
pub(crate) struct Ctx {
    pub postes: HashMap<Uuid, Poste>,
    pub regles: Vec<Regle>,
    pub exceptions: Vec<Exc>,
    /// Périodes fermées (vacances, fériés, fermetures), bornes comprises.
    pub fermes: Vec<(NaiveDate, NaiveDate)>,
    pub reference_lundi: Option<NaiveDate>,
}

pub(crate) const REGLE: &str = "regle";
pub(crate) const AJOUT: &str = "ajout";

impl Ctx {
    pub(crate) fn jour_ferme(&self, jour: NaiveDate) -> bool {
        self.fermes.iter().any(|(d, f)| *d <= jour && jour <= *f)
    }

    /// Semaine A/B du jour (`a` ou `b`), `None` sans calendrier.
    pub(crate) fn semaine(&self, jour: NaiveDate) -> Option<&'static str> {
        let r = self.reference_lundi?;
        let lundi = jour - Duration::days(i64::from(jour.weekday().num_days_from_monday()));
        let semaines = (lundi - r).num_days().div_euclid(7);
        Some(if semaines.rem_euclid(2) == 0 {
            "a"
        } else {
            "b"
        })
    }

    fn poste_ouvert(&self, p: &Poste, jour: NaiveDate) -> bool {
        p.ferme_le.is_none_or(|f| jour < f)
    }

    /// Services issus des seules règles (cycles), sans exception.
    pub(crate) fn base(&self, jour: NaiveDate) -> BTreeMap<(Uuid, Uuid), &'static str> {
        let mut out = BTreeMap::new();
        if self.jour_ferme(jour) {
            return out;
        }
        let wd = jour.weekday().number_from_monday() as i16;
        for r in &self.regles {
            let Some(p) = self.postes.get(&r.poste_id) else {
                continue;
            };
            if !self.poste_ouvert(p, jour) || jour < r.du || r.au.is_some_and(|a| jour > a) {
                continue;
            }
            if !p.jours.contains(&wd) || r.jours.as_ref().is_some_and(|j| !j.contains(&wd)) {
                continue;
            }
            if let Some(s) = &p.semaine {
                if self.semaine(jour) != Some(s.as_str()) {
                    continue;
                }
            }
            out.insert((r.agent_id, r.poste_id), REGLE);
        }
        out
    }

    /// Services du jour : cycles, puis exceptions (un retrait retire, un ajout ajoute, même un jour fermé).
    pub(crate) fn services(&self, jour: NaiveDate) -> BTreeMap<(Uuid, Uuid), &'static str> {
        let mut out = self.base(jour);
        for e in self.exceptions.iter().filter(|e| e.jour == jour) {
            let cle = (e.agent_id, e.poste_id);
            if e.nature == "retrait" {
                out.remove(&cle);
            } else if self
                .postes
                .get(&e.poste_id)
                .is_some_and(|p| self.poste_ouvert(p, jour))
            {
                out.entry(cle).or_insert(AJOUT);
            }
        }
        out
    }
}

async fn charger_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    du: NaiveDate,
    au: NaiveDate,
) -> Result<Ctx, EntDbError> {
    let postes: Vec<Poste> = sqlx::query_as(
        "SELECT id, code, libelle, nature, heure_debut, heure_fin, jours, semaine, effectif_min, ferme_le
           FROM ent_poste_service WHERE etablissement_id = $1 ORDER BY code",
    )
    .bind(etab).fetch_all(&mut *conn).await.map_err(db)?;
    let regles: Vec<Regle> = sqlx::query_as(
        "SELECT id, agent_id, poste_id, jours, du, au FROM ent_planning_regle
          WHERE etablissement_id = $1 AND annule_le IS NULL AND du <= $3 AND (au IS NULL OR au >= $2)
          ORDER BY du, id",
    )
    .bind(etab).bind(du).bind(au).fetch_all(&mut *conn).await.map_err(db)?;
    let exceptions: Vec<Exc> = sqlx::query_as(
        "SELECT id, agent_id, poste_id, jour, nature, motif_code, echange_id FROM ent_planning_exception
          WHERE etablissement_id = $1 AND annule_le IS NULL AND jour BETWEEN $2 AND $3 ORDER BY created_at, id",
    )
    .bind(etab).bind(du).bind(au).fetch_all(&mut *conn).await.map_err(db)?;
    let fermes: Vec<(NaiveDate, NaiveDate)> = sqlx::query_as(
        "SELECT debut, fin FROM ent_periode_vacances WHERE etablissement_id = $1 AND debut <= $3 AND fin >= $2",
    )
    .bind(etab).bind(du).bind(au).fetch_all(&mut *conn).await.map_err(db)?;
    let reference: Option<(NaiveDate,)> = sqlx::query_as(
        "SELECT reference_lundi FROM ent_edt_calendrier_ab WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(Ctx {
        postes: postes.into_iter().map(|p| (p.id, p)).collect(),
        regles,
        exceptions,
        fermes,
        reference_lundi: reference.map(|(r,)| r),
    })
}

/// Parmi `items` (agent, jour, début, fin), indices des services recouverts par une absence du socle 15.
async fn absents_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    items: &[(Uuid, NaiveDate, NaiveTime, NaiveTime)],
) -> Result<HashSet<usize>, EntDbError> {
    if items.is_empty() {
        return Ok(HashSet::new());
    }
    let agents: Vec<Uuid> = items.iter().map(|i| i.0).collect();
    let jours: Vec<NaiveDate> = items.iter().map(|i| i.1).collect();
    let debuts: Vec<NaiveTime> = items.iter().map(|i| i.2).collect();
    let fins: Vec<NaiveTime> = items.iter().map(|i| i.3).collect();
    let rows: Vec<(i64,)> = sqlx::query_as(
        "WITH tz AS (SELECT COALESCE((SELECT p.fuseau FROM ent_etablissement_parametre p WHERE p.etablissement_id = $1),
                                      'Europe/Paris') AS z),
              s AS (SELECT (ord - 1) AS i, a, j, d, f FROM unnest($2::uuid[], $3::date[], $4::time[], $5::time[])
                                                          WITH ORDINALITY AS u(a, j, d, f, ord))
         SELECT DISTINCT s.i FROM s, tz
          WHERE EXISTS (SELECT 1 FROM ent_absp_absence ab
                         WHERE ab.etablissement_id = $1 AND ab.agent_id = s.a AND ab.etat NOT IN ('refusee', 'annulee')
                           AND ab.debut < ((s.j + s.f) AT TIME ZONE tz.z) AND ab.fin > ((s.j + s.d) AT TIME ZONE tz.z))",
    )
    .bind(etab).bind(&agents).bind(&jours).bind(&debuts).bind(&fins)
    .fetch_all(&mut *conn).await.map_err(db)?;
    Ok(rows.into_iter().map(|(i,)| i as usize).collect())
}

async fn noms_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    agents: &[Uuid],
) -> Result<HashMap<Uuid, String>, EntDbError> {
    if agents.is_empty() {
        return Ok(HashMap::new());
    }
    let rows: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT a.id, btrim(coalesce(p.prenom || ' ', '') || p.nom)
           FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $1 AND a.id = ANY($2)",
    )
    .bind(etab).bind(agents).fetch_all(conn).await.map_err(db)?;
    Ok(rows.into_iter().collect())
}

/// Services d'un jour avec noms et absences, regroupés par poste (tous les postes ouverts du jour y figurent).
async fn jour_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    ctx: &Ctx,
    jour: NaiveDate,
    heure: Option<NaiveTime>,
) -> Result<PlanningJourDto, EntDbError> {
    let services = ctx.services(jour);
    let mut cles: Vec<(Uuid, Uuid)> = services.keys().copied().collect();
    cles.retain(|(_, p)| {
        ctx.postes
            .get(p)
            .is_some_and(|p| heure.is_none_or(|h| p.heure_debut <= h && h < p.heure_fin))
    });
    let items: Vec<(Uuid, NaiveDate, NaiveTime, NaiveTime)> = cles
        .iter()
        .map(|(a, p)| {
            let p = &ctx.postes[p];
            (*a, jour, p.heure_debut, p.heure_fin)
        })
        .collect();
    let absents = absents_tx(conn, etab, &items).await?;
    let agents: Vec<Uuid> = cles.iter().map(|c| c.0).collect();
    let noms = noms_tx(conn, etab, &agents).await?;
    let mut par_poste: BTreeMap<Uuid, Vec<ServiceJourDto>> = BTreeMap::new();
    for (i, (a, pid)) in cles.iter().enumerate() {
        let p = &ctx.postes[pid];
        par_poste.entry(*pid).or_default().push(ServiceJourDto {
            poste_id: *pid,
            poste_code: p.code.clone(),
            poste_libelle: p.libelle.clone(),
            nature: p.nature.clone(),
            agent_id: *a,
            agent_nom: noms.get(a).cloned().unwrap_or_default(),
            jour,
            heure_debut: p.heure_debut,
            heure_fin: p.heure_fin,
            origine: services[&(*a, *pid)].to_string(),
            absent: absents.contains(&i),
        });
    }
    // Postes du jour : ceux qui tournent ce jour-là (jours, semaine, ouverture) ou qui ont un service posé.
    let wd = jour.weekday().number_from_monday() as i16;
    let mut postes: Vec<&Poste> = ctx
        .postes
        .values()
        .filter(|p| ctx.poste_ouvert(p, jour))
        .filter(|p| heure.is_none_or(|h| p.heure_debut <= h && h < p.heure_fin))
        .filter(|p| {
            par_poste.contains_key(&p.id)
                || (!ctx.jour_ferme(jour)
                    && p.jours.contains(&wd)
                    && p.semaine
                        .as_deref()
                        .is_none_or(|s| ctx.semaine(jour) == Some(s)))
        })
        .collect();
    postes.sort_by(|a, b| (a.heure_debut, &a.code).cmp(&(b.heure_debut, &b.code)));
    let postes = postes
        .into_iter()
        .map(|p| {
            let services = par_poste.remove(&p.id).unwrap_or_default();
            let presents = services.iter().filter(|s| !s.absent).count() as i64;
            CouvertureDto {
                poste_id: p.id,
                poste_code: p.code.clone(),
                poste_libelle: p.libelle.clone(),
                heure_debut: p.heure_debut,
                heure_fin: p.heure_fin,
                effectif_min: p.effectif_min,
                presents,
                manque: presents < i64::from(p.effectif_min),
                services,
            }
        })
        .collect();
    Ok(PlanningJourDto {
        jour,
        jour_ferme: ctx.jour_ferme(jour),
        heure,
        postes,
    })
}

fn verifier_jours(j: &[i16], max: usize) -> Result<(), EntDbError> {
    let mut vus = HashSet::new();
    if j.is_empty() || j.len() > max || j.iter().any(|d| !(1..=7).contains(d) || !vus.insert(*d)) {
        return Err(invalide(
            "Jours invalides (1 = lundi … 7 = dimanche, sans doublon).",
        ));
    }
    Ok(())
}

fn periode(du: NaiveDate, au: NaiveDate) -> Result<(), EntDbError> {
    if au < du || (au - du).num_days() > PERIODE_MAX_JOURS {
        return Err(invalide("Période invalide (au plus 400 jours)."));
    }
    Ok(())
}

async fn poste_tx(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<Poste, EntDbError> {
    sqlx::query_as(
        "SELECT id, code, libelle, nature, heure_debut, heure_fin, jours, semaine, effectif_min, ferme_le
           FROM ent_poste_service WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab).bind(id).fetch_optional(conn).await.map_err(db)?.ok_or_else(introuvable)
}

/// Pose l'état voulu pour (agent, poste, jour) : annule les exceptions actives de ce triplet, puis n'écrit une
/// exception que si l'état voulu diffère de celui des cycles. Renvoie l'exception écrite, s'il y en a une.
async fn fixer_presence_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    ctx: &Ctx,
    agent: Uuid,
    poste: Uuid,
    jour: NaiveDate,
    present: bool,
    motif: &str,
    echange: Option<Uuid>,
    actor: Uuid,
) -> Result<Option<Uuid>, EntDbError> {
    sqlx::query(
        "UPDATE ent_planning_exception SET annule_le = now()
          WHERE etablissement_id = $1 AND agent_id = $2 AND poste_id = $3 AND jour = $4 AND annule_le IS NULL",
    )
    .bind(etab).bind(agent).bind(poste).bind(jour).execute(&mut *conn).await.map_err(ecriture)?;
    let base = ctx.base(jour).contains_key(&(agent, poste));
    if base == present {
        return Ok(None);
    }
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_planning_exception (id, etablissement_id, agent_id, poste_id, jour, nature, motif_code, echange_id, valide_par)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
    )
    .bind(id).bind(etab).bind(agent).bind(poste).bind(jour)
    .bind(if present { "ajout" } else { "retrait" }).bind(motif).bind(echange).bind(actor)
    .execute(&mut *conn).await.map_err(ecriture)?;
    Ok(Some(id))
}

#[derive(Debug, sqlx::FromRow)]
struct LigneEchange {
    id: Uuid,
    demandeur_agent_id: Uuid,
    receveur_agent_id: Uuid,
    poste_cede_id: Uuid,
    jour_cede: NaiveDate,
    poste_rendu_id: Option<Uuid>,
    jour_rendu: Option<NaiveDate>,
    etat: String,
}

impl LigneEchange {
    fn dto(&self) -> EchangeDto {
        EchangeDto {
            id: self.id,
            demandeur_agent_id: self.demandeur_agent_id,
            receveur_agent_id: self.receveur_agent_id,
            poste_cede_id: self.poste_cede_id,
            jour_cede: self.jour_cede,
            poste_rendu_id: self.poste_rendu_id,
            jour_rendu: self.jour_rendu,
            etat: self.etat.clone(),
            demandeur_nom: String::new(),
            receveur_nom: String::new(),
            poste_cede: String::new(),
            poste_rendu: None,
            ma_place: None,
        }
    }
}

const COLS_ECHANGE: &str = "id, demandeur_agent_id, receveur_agent_id, poste_cede_id, jour_cede, poste_rendu_id, jour_rendu, etat";

async fn echange_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<LigneEchange, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLS_ECHANGE} FROM ent_planning_echange WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
    ))
    .bind(etab).bind(id).fetch_optional(conn).await.map_err(db)?.ok_or_else(introuvable)
}

/// Vérifie qu'un échange est applicable aux services d'aujourd'hui (demande, puis validation).
async fn verifier_echange_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    e: &LigneEchange,
    jour: NaiveDate,
) -> Result<Ctx, EntDbError> {
    let fin = e.jour_rendu.map_or(e.jour_cede, |r| r.max(e.jour_cede));
    let debut = e.jour_rendu.map_or(e.jour_cede, |r| r.min(e.jour_cede));
    if debut < jour {
        return Err(invalide("Un échange porte sur des services à venir."));
    }
    if (fin - jour).num_days() > 366 {
        return Err(invalide("Date trop lointaine."));
    }
    let ctx = charger_tx(conn, etab, debut, fin).await?;
    let sv = ctx.services(e.jour_cede);
    if !sv.contains_key(&(e.demandeur_agent_id, e.poste_cede_id)) {
        return Err(conflit("Le demandeur ne tient pas ce service ce jour-là."));
    }
    if sv.contains_key(&(e.receveur_agent_id, e.poste_cede_id)) {
        return Err(conflit("Le receveur tient déjà ce service."));
    }
    if let (Some(p), Some(j)) = (e.poste_rendu_id, e.jour_rendu) {
        let sv = ctx.services(j);
        if !sv.contains_key(&(e.receveur_agent_id, p)) {
            return Err(conflit(
                "Le receveur ne tient pas le service rendu ce jour-là.",
            ));
        }
        if sv.contains_key(&(e.demandeur_agent_id, p)) {
            return Err(conflit("Le demandeur tient déjà le service rendu."));
        }
    }
    Ok(ctx)
}

impl PgEnt {
    // ---- Postes ----------------------------------------------------------------------------------------------------

    pub async fn creer_poste_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerPosteBody,
    ) -> Result<PosteDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PlanningGerer)
            .await?;
        let code = b.code.trim().to_lowercase();
        if code.is_empty()
            || code.len() > 40
            || !code
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            return Err(invalide(
                "Code invalide (minuscules, chiffres et _, 40 caractères au plus).",
            ));
        }
        let libelle = b.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 80 {
            return Err(invalide("Libellé invalide (80 caractères au plus)."));
        }
        if !NATURES.contains(&b.nature.as_str()) {
            return Err(invalide("Nature de poste inconnue."));
        }
        if b.heure_fin <= b.heure_debut {
            return Err(invalide(
                "Un poste tient dans une journée : fin après début.",
            ));
        }
        verifier_jours(&b.jours, 7)?;
        if !(1..=50).contains(&b.effectif_min) {
            return Err(invalide("Effectif minimal invalide (1 à 50)."));
        }
        if b.semaine.as_deref().is_some_and(|s| s != "a" && s != "b") {
            return Err(invalide("Semaine : `a` ou `b`."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if b.semaine.is_some() {
            let (n,): (i64,) = sqlx::query_as(
                "SELECT count(*) FROM ent_edt_calendrier_ab WHERE etablissement_id = $1",
            )
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if n == 0 {
                return Err(invalide(
                    "Configurer d'abord le calendrier des semaines A/B.",
                ));
            }
        }
        let mut jours = b.jours.clone();
        jours.sort_unstable();
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_poste_service (id, etablissement_id, code, libelle, nature, heure_debut, heure_fin, jours, semaine, effectif_min, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
        )
        .bind(id).bind(etab).bind(&code).bind(libelle).bind(&b.nature).bind(b.heure_debut).bind(b.heure_fin)
        .bind(&jours).bind(&b.semaine).bind(b.effectif_min).bind(actor)
        .execute(&mut *tx).await
        .map_err(|e| {
            if matches!(&e, sqlx::Error::Database(d) if d.is_unique_violation()) {
                conflit("Un poste porte déjà ce code.")
            } else {
                ecriture(e)
            }
        })?;
        let p = poste_tx(&mut tx, etab, id).await?;
        journal_tx(
            &mut tx,
            etab,
            "poste_service_cree",
            "Poste de service créé",
            json!({ "poste_id": id, "code": code }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(p.dto())
    }

    pub async fn fermer_poste_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &FermerPosteBody,
    ) -> Result<PosteDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PlanningGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let p = poste_tx(&mut tx, etab, id).await?;
        if p.ferme_le.is_some() {
            return Err(conflit("Ce poste est déjà fermé."));
        }
        if b.ferme_le < jour {
            return Err(invalide("Un poste ne se ferme pas dans le passé."));
        }
        sqlx::query(
            "UPDATE ent_poste_service SET ferme_le = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(b.ferme_le)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        let p = poste_tx(&mut tx, etab, id).await?;
        let payload = json!({ "poste_id": id, "ferme_le": b.ferme_le });
        journal_tx(
            &mut tx,
            etab,
            "poste_service_ferme",
            "Poste de service fermé",
            payload.clone(),
            actor,
        )
        .await?;
        publier_tx(&mut tx, etab, types::PLANNING_MODIFIE, id, payload, actor).await?;
        tx.commit().await.map_err(db)?;
        Ok(p.dto())
    }

    pub async fn postes_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<PosteDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PlanningLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<Poste> = sqlx::query_as(
            "SELECT id, code, libelle, nature, heure_debut, heure_fin, jours, semaine, effectif_min, ferme_le
               FROM ent_poste_service WHERE etablissement_id = $1 ORDER BY code",
        )
        .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        Ok(l.iter().map(Poste::dto).collect())
    }

    // ---- Règles et exceptions ----------------------------------------------------------------------------------------

    pub async fn poser_regle_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PoserRegleBody,
    ) -> Result<RegleDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PlanningGerer)
            .await?;
        if let Some(j) = &b.jours {
            verifier_jours(j, 7)?;
        }
        if b.au.is_some_and(|a| a < b.du) {
            return Err(invalide("La fin précède le début."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        agent_tx(&mut tx, etab, b.agent_id, false).await?;
        let p = poste_tx(&mut tx, etab, b.poste_id).await?;
        if p.ferme_le.is_some_and(|f| b.du >= f) {
            return Err(conflit("Ce poste est fermé à cette date."));
        }
        if b.jours
            .as_ref()
            .is_some_and(|j| j.iter().any(|d| !p.jours.contains(d)))
        {
            return Err(invalide("Un jour demandé n'est pas un jour du poste."));
        }
        // Pas de doublon : même agent, même poste, périodes qui se recouvrent.
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_planning_regle
              WHERE etablissement_id = $1 AND agent_id = $2 AND poste_id = $3 AND annule_le IS NULL
                AND du <= COALESCE($5, 'infinity'::date) AND COALESCE(au, 'infinity'::date) >= $4",
        )
        .bind(etab)
        .bind(b.agent_id)
        .bind(b.poste_id)
        .bind(b.du)
        .bind(b.au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n > 0 {
            return Err(conflit(
                "Cet agent tient déjà ce poste sur tout ou partie de cette période.",
            ));
        }
        let id = Uuid::new_v4();
        let jours = b.jours.as_ref().map(|j| {
            let mut j = j.clone();
            j.sort_unstable();
            j
        });
        sqlx::query(
            "INSERT INTO ent_planning_regle (id, etablissement_id, agent_id, poste_id, jours, du, au, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id).bind(etab).bind(b.agent_id).bind(b.poste_id).bind(&jours).bind(b.du).bind(b.au).bind(actor)
        .execute(&mut *tx).await.map_err(ecriture)?;
        let payload = json!({ "regle_id": id, "agent_id": b.agent_id, "poste_id": b.poste_id, "du": b.du, "au": b.au });
        journal_tx(
            &mut tx,
            etab,
            "planning_regle_posee",
            "Cycle de service posé",
            payload.clone(),
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::PLANNING_MODIFIE,
            b.agent_id,
            payload,
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(RegleDto {
            id,
            agent_id: b.agent_id,
            poste_id: b.poste_id,
            jours,
            du: b.du,
            au: b.au,
        })
    }

    /// Les affectations en cours ou à venir, pour pouvoir y mettre fin.
    pub async fn regles_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<RegleSuivieDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PlanningGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type L = (Uuid, Uuid, Uuid, String, NaiveDate, Option<NaiveDate>);
        let l: Vec<L> = sqlx::query_as(
            "SELECT r.id, r.agent_id, r.poste_id, p.libelle, r.du, r.au
               FROM ent_planning_regle r
               JOIN ent_poste_service p ON p.etablissement_id = r.etablissement_id AND p.id = r.poste_id
              WHERE r.etablissement_id = $1 AND r.annule_le IS NULL
                AND (r.au IS NULL OR r.au >= ent_jour_etablissement($1))
                AND (p.ferme_le IS NULL OR p.ferme_le > ent_jour_etablissement($1))
              ORDER BY lower(p.libelle), r.du, r.id LIMIT 2000",
        )
        .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        let agents: Vec<Uuid> = l.iter().map(|r| r.1).collect();
        let noms = noms_tx(&mut tx, etab, &agents).await?;
        Ok(l.into_iter()
            .map(
                |(id, agent_id, poste_id, poste_libelle, du, au)| RegleSuivieDto {
                    id,
                    agent_id,
                    agent_nom: noms.get(&agent_id).cloned().unwrap_or_default(),
                    poste_id,
                    poste_libelle,
                    du,
                    au,
                },
            )
            .collect())
    }

    /// Met fin à un cycle : `au` (dernier jour tenu) ; sans date, la règle est annulée en entier.
    pub async fn annuler_regle_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        au: Option<NaiveDate>,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PlanningGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid,)> = sqlx::query_as(
            "UPDATE ent_planning_regle SET au = CASE WHEN $3::date IS NULL THEN au ELSE least(au, greatest($3, du)) END,
                    annule_le = CASE WHEN $3::date IS NULL OR $3 < du THEN now() END
              WHERE etablissement_id = $1 AND id = $2 AND annule_le IS NULL RETURNING agent_id",
        )
        .bind(etab).bind(id).bind(au).fetch_optional(&mut *tx).await.map_err(ecriture)?;
        let (agent,) = r.ok_or_else(introuvable)?;
        let payload = json!({ "regle_id": id, "agent_id": agent });
        journal_tx(
            &mut tx,
            etab,
            "planning_regle_annulee",
            "Cycle de service annulé",
            payload.clone(),
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::PLANNING_MODIFIE,
            agent,
            payload,
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn poser_exception_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &PoserExceptionBody,
    ) -> Result<Option<ExceptionDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PlanningGerer)
            .await?;
        if b.nature != "ajout" && b.nature != "retrait" {
            return Err(invalide("Nature : `ajout` ou `retrait`."));
        }
        if !MOTIFS.contains(&b.motif_code.as_str()) {
            return Err(invalide("Motif inconnu."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        if b.jour < jour - Duration::days(31) || b.jour > jour + Duration::days(366) {
            return Err(invalide(
                "Date hors de la fenêtre admise (31 jours en arrière, un an en avant).",
            ));
        }
        agent_tx(&mut tx, etab, b.agent_id, false).await?;
        poste_tx(&mut tx, etab, b.poste_id).await?;
        let ctx = charger_tx(&mut tx, etab, b.jour, b.jour).await?;
        let present = ctx.services(b.jour).contains_key(&(b.agent_id, b.poste_id));
        let veut = b.nature == "ajout";
        if present == veut {
            return Err(conflit(if veut {
                "Cet agent tient déjà ce service ce jour-là."
            } else {
                "Cet agent ne tient pas ce service ce jour-là."
            }));
        }
        if veut && !ctx.postes[&b.poste_id].ferme_le.is_none_or(|f| b.jour < f) {
            return Err(conflit("Ce poste est fermé à cette date."));
        }
        let id = fixer_presence_tx(
            &mut tx,
            etab,
            &ctx,
            b.agent_id,
            b.poste_id,
            b.jour,
            veut,
            &b.motif_code,
            None,
            actor,
        )
        .await?;
        let payload = json!({ "agent_id": b.agent_id, "poste_id": b.poste_id, "jour": b.jour, "nature": b.nature, "motif_code": b.motif_code });
        journal_tx(
            &mut tx,
            etab,
            "planning_exception_posee",
            "Exception de service posée",
            payload.clone(),
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::PLANNING_MODIFIE,
            b.agent_id,
            payload,
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id.map(|id| ExceptionDto {
            id,
            agent_id: b.agent_id,
            poste_id: b.poste_id,
            jour: b.jour,
            nature: b.nature.clone(),
            motif_code: b.motif_code.clone(),
            echange_id: None,
        }))
    }

    pub async fn annuler_exception_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PlanningGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid,)> = sqlx::query_as(
            "UPDATE ent_planning_exception SET annule_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND annule_le IS NULL RETURNING agent_id",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (agent,) = r.ok_or_else(introuvable)?;
        let payload = json!({ "exception_id": id, "agent_id": agent });
        journal_tx(
            &mut tx,
            etab,
            "planning_exception_annulee",
            "Exception de service annulée",
            payload.clone(),
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::PLANNING_MODIFIE,
            agent,
            payload,
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ---- Lectures ----------------------------------------------------------------------------------------------------

    /// PRS-135 : le planning d'un jour (aujourd'hui par défaut) ; avec `maintenant`, seuls les postes en cours.
    pub async fn planning_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        jour: Option<NaiveDate>,
        heure: Option<NaiveTime>,
        maintenant: bool,
    ) -> Result<PlanningJourDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PlanningLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (auj, local): (NaiveDate, NaiveTime) = sqlx::query_as(
            "SELECT ent_aujourdhui_etab($1),
                    (now() AT TIME ZONE COALESCE((SELECT p.fuseau FROM ent_etablissement_parametre p WHERE p.etablissement_id = $1), 'Europe/Paris'))::time",
        )
        .bind(etab).fetch_one(&mut *tx).await.map_err(db)?;
        let (jour, heure) = if maintenant {
            (auj, Some(local))
        } else {
            (jour.unwrap_or(auj), heure)
        };
        if (jour - auj).num_days().abs() > 366 {
            return Err(invalide("Date hors de la fenêtre admise."));
        }
        let ctx = charger_tx(&mut tx, etab, jour, jour).await?;
        jour_tx(&mut tx, etab, &ctx, jour, heure).await
    }

    /// Ses propres services sur une période (portée « moi » : aucun droit à accorder).
    pub async fn mon_planning_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<ServiceJourDto>, EntDbError> {
        periode(du, au)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let auj = aujourdhui_tx(&mut tx, etab).await?;
        let Some(agent) = agent_du_compte_tx(&mut tx, etab, actor, auj).await? else {
            return Ok(Vec::new());
        };
        let ctx = charger_tx(&mut tx, etab, du, au).await?;
        let mut items = Vec::new();
        let mut cles = Vec::new();
        let mut j = du;
        while j <= au {
            for ((a, p), o) in ctx.services(j) {
                if a == agent.agent_id {
                    let po = &ctx.postes[&p];
                    items.push((a, j, po.heure_debut, po.heure_fin));
                    cles.push((p, j, o));
                }
            }
            j += Duration::days(1);
        }
        let absents = absents_tx(&mut tx, etab, &items).await?;
        let noms = noms_tx(&mut tx, etab, &[agent.agent_id]).await?;
        Ok(cles
            .into_iter()
            .enumerate()
            .map(|(i, (p, j, o))| {
                let po = &ctx.postes[&p];
                ServiceJourDto {
                    poste_id: p,
                    poste_code: po.code.clone(),
                    poste_libelle: po.libelle.clone(),
                    nature: po.nature.clone(),
                    agent_id: agent.agent_id,
                    agent_nom: noms.get(&agent.agent_id).cloned().unwrap_or_default(),
                    jour: j,
                    heure_debut: po.heure_debut,
                    heure_fin: po.heure_fin,
                    origine: o.to_string(),
                    absent: absents.contains(&i),
                }
            })
            .collect())
    }

    /// R-P10 : heures planifiées et heures dues (heures hebdomadaires de l'engagement ÷ 5 par jour ouvré non fermé).
    pub async fn compteurs_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<CompteurDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PlanningGerer)
            .await?;
        periode(du, au)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ctx = charger_tx(&mut tx, etab, du, au).await?;
        let mut planifiees: BTreeMap<Uuid, f64> = BTreeMap::new();
        let mut jours_ouvres = Vec::new();
        let mut j = du;
        while j <= au {
            for (a, p) in ctx.services(j).keys() {
                *planifiees.entry(*a).or_default() += ctx.postes[p].heures();
            }
            if j.weekday().number_from_monday() <= 5 && !ctx.jour_ferme(j) {
                jours_ouvres.push(j);
            }
            j += Duration::days(1);
        }
        let agents: Vec<Uuid> = planifiees.keys().copied().collect();
        let engagements: Vec<(Uuid, NaiveDate, Option<NaiveDate>, Option<f64>)> = sqlx::query_as(
            "SELECT agent_id, du, au, heures_dues_hebdo::float8 FROM ent_agent_engagement
              WHERE etablissement_id = $1 AND agent_id = ANY($2) AND annule_le IS NULL AND du <= $4 AND (au IS NULL OR au >= $3)",
        )
        .bind(etab).bind(&agents).bind(du).bind(au).fetch_all(&mut *tx).await.map_err(db)?;
        let noms = noms_tx(&mut tx, etab, &agents).await?;
        Ok(planifiees
            .into_iter()
            .map(|(a, h)| {
                let mut dues: Option<f64> = None;
                for jo in &jours_ouvres {
                    let hebdo = engagements
                        .iter()
                        .filter(|(ag, d, f, _)| *ag == a && *d <= *jo && f.is_none_or(|f| f >= *jo))
                        .filter_map(|e| e.3)
                        .fold(None, |m: Option<f64>, x| Some(m.map_or(x, |m| m.max(x))));
                    if let Some(hb) = hebdo {
                        *dues.get_or_insert(0.0) += hb / 5.0;
                    }
                }
                let arrondi = |x: f64| (x * 100.0).round() / 100.0;
                CompteurDto {
                    agent_id: a,
                    agent_nom: noms.get(&a).cloned().unwrap_or_default(),
                    heures_planifiees: arrondi(h),
                    heures_dues: dues.map(arrondi),
                    ecart: dues.map(|d| arrondi(h - d)),
                }
            })
            .collect())
    }

    /// PRS-136 : intervenants et personnes extérieures attendus un jour (engagements `intervenant`, `vacataire`,
    /// `benevole`, `stagiaire_ecole`, `service_civique` en cours), avec leurs services de la journée. Nom seul.
    pub async fn attendus_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        jour: Option<NaiveDate>,
    ) -> Result<Vec<AttenduDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PlanningLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let auj = aujourdhui_tx(&mut tx, etab).await?;
        let jour = jour.unwrap_or(auj);
        if (jour - auj).num_days().abs() > 366 {
            return Err(invalide("Date hors de la fenêtre admise."));
        }
        let lignes: Vec<(Uuid, String, String, NaiveDate, Option<NaiveDate>, Option<String>)> = sqlx::query_as(
            "SELECT e.agent_id, btrim(coalesce(p.prenom || ' ', '') || p.nom), e.nature, e.du, e.au,
                    (SELECT btrim(coalesce(rp.prenom || ' ', '') || rp.nom) FROM ent_agent ra
                       JOIN ent_personne rp ON rp.etablissement_id = ra.etablissement_id AND rp.id = ra.personne_id
                      WHERE ra.etablissement_id = e.etablissement_id AND ra.id = e.referent_agent_id)
               FROM ent_agent_engagement e
               JOIN ent_agent a ON a.etablissement_id = e.etablissement_id AND a.id = e.agent_id
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE e.etablissement_id = $1 AND e.annule_le IS NULL AND e.du <= $2 AND (e.au IS NULL OR e.au >= $2)
                AND e.nature IN ('intervenant', 'vacataire', 'benevole', 'stagiaire_ecole', 'service_civique')
              ORDER BY 2, e.agent_id",
        )
        .bind(etab).bind(jour).fetch_all(&mut *tx).await.map_err(db)?;
        let ctx = charger_tx(&mut tx, etab, jour, jour).await?;
        let services = ctx.services(jour);
        Ok(lignes
            .into_iter()
            .map(
                |(agent_id, agent_nom, nature, du, au, referent_nom)| AttenduDto {
                    referent_nom,
                    agent_id,
                    agent_nom,
                    nature,
                    du,
                    au,
                    services: services
                        .keys()
                        .filter(|(a, _)| *a == agent_id)
                        .filter_map(|(_, p)| {
                            ctx.postes
                                .get(p)
                                .map(|p| (p.heure_debut, p.libelle.clone(), p.heure_fin))
                        })
                        .map(|(d, l, f)| {
                            format!("{} {}-{}", l, d.format("%H:%M"), f.format("%H:%M"))
                        })
                        .collect(),
                },
            )
            .collect())
    }

    // ---- Échanges (PRS-134) ------------------------------------------------------------------------------------------

    pub async fn demander_echange_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &DemanderEchangeBody,
    ) -> Result<EchangeDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let auj = aujourdhui_tx(&mut tx, etab).await?;
        let propre = agent_du_compte_tx(&mut tx, etab, actor, auj)
            .await?
            .map(|a| a.agent_id);
        let demandeur = match (b.demandeur_agent_id, propre) {
            (Some(d), Some(p)) if d == p => d,
            (Some(d), _) => {
                self.exiger_personnels(etab, actor, role, Action::PlanningGerer)
                    .await?;
                d
            }
            (None, Some(p)) => p,
            (None, None) => return Err(invalide("Préciser l'agent qui cède le service.")),
        };
        if b.poste_rendu_id.is_some() != b.jour_rendu.is_some() {
            return Err(invalide(
                "Le service rendu se donne avec son poste et son jour.",
            ));
        }
        if demandeur == b.receveur_agent_id {
            return Err(invalide("Un échange se fait entre deux agents."));
        }
        agent_tx(&mut tx, etab, demandeur, false).await?;
        agent_tx(&mut tx, etab, b.receveur_agent_id, false).await?;
        let id = Uuid::new_v4();
        let e = LigneEchange {
            id,
            demandeur_agent_id: demandeur,
            receveur_agent_id: b.receveur_agent_id,
            poste_cede_id: b.poste_cede_id,
            jour_cede: b.jour_cede,
            poste_rendu_id: b.poste_rendu_id,
            jour_rendu: b.jour_rendu,
            etat: "demande".into(),
        };
        verifier_echange_tx(&mut tx, etab, &e, auj).await?;
        sqlx::query(
            "INSERT INTO ent_planning_echange (id, etablissement_id, demandeur_agent_id, receveur_agent_id, poste_cede_id, jour_cede,
                                               poste_rendu_id, jour_rendu, demande_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(id).bind(etab).bind(demandeur).bind(b.receveur_agent_id).bind(b.poste_cede_id).bind(b.jour_cede)
        .bind(b.poste_rendu_id).bind(b.jour_rendu).bind(actor)
        .execute(&mut *tx).await.map_err(ecriture)?;
        journal_tx(
            &mut tx,
            etab,
            "planning_echange_demande",
            "Échange de service demandé",
            json!({ "echange_id": id, "demandeur": demandeur, "receveur": b.receveur_agent_id }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(e.dto())
    }

    pub async fn echanges_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        etat: Option<&str>,
    ) -> Result<Vec<EchangeDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let auj = aujourdhui_tx(&mut tx, etab).await?;
        let gere = self
            .a_action_etablissement(etab, actor, role, Action::PlanningGerer)
            .await?;
        let propre = agent_du_compte_tx(&mut tx, etab, actor, auj)
            .await?
            .map(|a| a.agent_id);
        if !gere && propre.is_none() {
            return Err(EntDbError::Forbidden);
        }
        let l: Vec<LigneEchange> = sqlx::query_as(&format!(
            "SELECT {COLS_ECHANGE} FROM ent_planning_echange
              WHERE etablissement_id = $1 AND ($2::text IS NULL OR etat = $2)
                AND ($3 OR demandeur_agent_id = $4 OR receveur_agent_id = $4)
              ORDER BY demande_le DESC, id LIMIT 200"
        ))
        .bind(etab)
        .bind(etat)
        .bind(gere)
        .bind(propre)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let agents: Vec<Uuid> = l
            .iter()
            .flat_map(|e| [e.demandeur_agent_id, e.receveur_agent_id])
            .collect();
        let noms = noms_tx(&mut tx, etab, &agents).await?;
        let postes: HashMap<Uuid, String> =
            sqlx::query_as("SELECT id, libelle FROM ent_poste_service WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?
                .into_iter()
                .collect();
        let nom = |id: &Uuid| noms.get(id).cloned().unwrap_or_default();
        let poste = |id: &Uuid| postes.get(id).cloned().unwrap_or_default();
        Ok(l.iter()
            .map(|e| EchangeDto {
                demandeur_nom: nom(&e.demandeur_agent_id),
                receveur_nom: nom(&e.receveur_agent_id),
                poste_cede: poste(&e.poste_cede_id),
                poste_rendu: e.poste_rendu_id.map(|p| poste(&p)),
                ma_place: if propre == Some(e.receveur_agent_id) {
                    Some("receveur".to_string())
                } else if propre == Some(e.demandeur_agent_id) {
                    Some("demandeur".to_string())
                } else {
                    None
                },
                ..e.dto()
            })
            .collect())
    }

    /// Le receveur accepte ou refuse (`accepter` = false : refus).
    pub async fn repondre_echange_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        id: Uuid,
        accepter: bool,
    ) -> Result<EchangeDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let auj = aujourdhui_tx(&mut tx, etab).await?;
        let e = echange_tx(&mut tx, etab, id).await?;
        let propre = agent_du_compte_tx(&mut tx, etab, actor, auj)
            .await?
            .map(|a| a.agent_id);
        if propre != Some(e.receveur_agent_id) {
            return Err(EntDbError::Forbidden);
        }
        if e.etat != "demande" {
            return Err(conflit("Cet échange n'attend plus de réponse."));
        }
        if accepter {
            verifier_echange_tx(&mut tx, etab, &e, auj).await?;
        }
        sqlx::query(
            "UPDATE ent_planning_echange SET etat = $3, accepte_le = CASE WHEN $3 = 'accepte' THEN now() END,
                    decide_par = CASE WHEN $3 = 'refuse' THEN $4 END, decide_le = CASE WHEN $3 = 'refuse' THEN now() END
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab).bind(id).bind(if accepter { "accepte" } else { "refuse" }).bind(actor)
        .execute(&mut *tx).await.map_err(ecriture)?;
        let e = echange_tx(&mut tx, etab, id).await?;
        let action = if accepter {
            "planning_echange_accepte"
        } else {
            "planning_echange_refuse"
        };
        journal_tx(
            &mut tx,
            etab,
            action,
            "Réponse à un échange de service",
            json!({ "echange_id": id }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(e.dto())
    }

    /// Le demandeur (ou le responsable) retire sa demande tant qu'elle n'est pas validée.
    pub async fn annuler_echange_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<EchangeDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let auj = aujourdhui_tx(&mut tx, etab).await?;
        let e = echange_tx(&mut tx, etab, id).await?;
        let propre = agent_du_compte_tx(&mut tx, etab, actor, auj)
            .await?
            .map(|a| a.agent_id);
        if propre != Some(e.demandeur_agent_id) {
            self.exiger_personnels(etab, actor, role, Action::PlanningGerer)
                .await?;
        }
        if e.etat != "demande" && e.etat != "accepte" {
            return Err(conflit("Cet échange n'est plus en cours."));
        }
        sqlx::query("UPDATE ent_planning_echange SET etat = 'annule', decide_par = $3, decide_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(actor).execute(&mut *tx).await.map_err(ecriture)?;
        let e = echange_tx(&mut tx, etab, id).await?;
        journal_tx(
            &mut tx,
            etab,
            "planning_echange_annule",
            "Échange de service annulé",
            json!({ "echange_id": id }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(e.dto())
    }

    /// Le responsable valide (les exceptions sont écrites, les compteurs suivent) ou refuse un échange accepté.
    pub async fn decider_echange_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        valider: bool,
    ) -> Result<EchangeDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PlanningGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let auj = aujourdhui_tx(&mut tx, etab).await?;
        let e = echange_tx(&mut tx, etab, id).await?;
        if e.etat != "accepte" {
            return Err(conflit(
                "Seul un échange accepté par le receveur se décide.",
            ));
        }
        let propre = agent_du_compte_tx(&mut tx, etab, actor, auj)
            .await?
            .map(|a| a.agent_id);
        if valider && (propre == Some(e.demandeur_agent_id) || propre == Some(e.receveur_agent_id))
        {
            return Err(conflit(
                "Vous participez à cet échange : une autre personne doit le valider.",
            ));
        }
        if valider {
            let ctx = verifier_echange_tx(&mut tx, etab, &e, auj).await?;
            fixer_presence_tx(
                &mut tx,
                etab,
                &ctx,
                e.demandeur_agent_id,
                e.poste_cede_id,
                e.jour_cede,
                false,
                "echange",
                Some(id),
                actor,
            )
            .await?;
            fixer_presence_tx(
                &mut tx,
                etab,
                &ctx,
                e.receveur_agent_id,
                e.poste_cede_id,
                e.jour_cede,
                true,
                "echange",
                Some(id),
                actor,
            )
            .await?;
            if let (Some(p), Some(j)) = (e.poste_rendu_id, e.jour_rendu) {
                fixer_presence_tx(
                    &mut tx,
                    etab,
                    &ctx,
                    e.receveur_agent_id,
                    p,
                    j,
                    false,
                    "echange",
                    Some(id),
                    actor,
                )
                .await?;
                fixer_presence_tx(
                    &mut tx,
                    etab,
                    &ctx,
                    e.demandeur_agent_id,
                    p,
                    j,
                    true,
                    "echange",
                    Some(id),
                    actor,
                )
                .await?;
            }
        }
        sqlx::query("UPDATE ent_planning_echange SET etat = $3, decide_par = $4, decide_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(if valider { "valide" } else { "refuse" }).bind(actor)
            .execute(&mut *tx).await.map_err(ecriture)?;
        let e = echange_tx(&mut tx, etab, id).await?;
        let payload = json!({ "echange_id": id, "demandeur": e.demandeur_agent_id, "receveur": e.receveur_agent_id });
        if valider {
            journal_tx(
                &mut tx,
                etab,
                "planning_echange_valide",
                "Échange de service validé",
                payload.clone(),
                actor,
            )
            .await?;
            publier_tx(
                &mut tx,
                etab,
                types::PLANNING_ECHANGE_VALIDE,
                e.demandeur_agent_id,
                payload,
                actor,
            )
            .await?;
        } else {
            journal_tx(
                &mut tx,
                etab,
                "planning_echange_refuse",
                "Échange de service refusé",
                payload,
                actor,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(e.dto())
    }
}

#[cfg(test)]
mod tests_calcul {
    use super::*;

    fn d(y: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(y, m, j).unwrap()
    }

    fn poste(semaine: Option<&str>, jours: &[i16]) -> Poste {
        Poste {
            id: Uuid::new_v4(),
            code: "grille".into(),
            libelle: "Grille".into(),
            nature: "surveillance".into(),
            heure_debut: NaiveTime::from_hms_opt(8, 0, 0).unwrap(),
            heure_fin: NaiveTime::from_hms_opt(12, 0, 0).unwrap(),
            jours: jours.to_vec(),
            semaine: semaine.map(String::from),
            effectif_min: 1,
            ferme_le: None,
        }
    }

    fn ctx(p: &Poste, agent: Uuid) -> Ctx {
        Ctx {
            postes: [(p.id, p.clone())].into(),
            regles: vec![Regle {
                id: Uuid::new_v4(),
                agent_id: agent,
                poste_id: p.id,
                jours: None,
                du: d(2026, 9, 1),
                au: None,
            }],
            exceptions: vec![],
            fermes: vec![(d(2026, 10, 19), d(2026, 11, 1))],
            reference_lundi: Some(d(2026, 9, 7)),
        }
    }

    #[test]
    fn cycle_a_b_jours_fermes_et_exceptions() {
        let a = Uuid::new_v4();
        let p = poste(Some("a"), &[1, 2, 3]);
        let mut c = ctx(&p, a);
        // Semaine du 7 septembre = A : lundi servi ; semaine du 14 = B : rien.
        assert_eq!(c.services(d(2026, 9, 7)).len(), 1);
        assert!(c.services(d(2026, 9, 14)).is_empty());
        assert_eq!(c.services(d(2026, 9, 21)).len(), 1);
        // Jeudi : pas un jour du poste.
        assert!(c.services(d(2026, 9, 10)).is_empty());
        // Vacances : rien, sauf un ajout exceptionnel.
        assert!(c.services(d(2026, 10, 20)).is_empty());
        c.exceptions.push(Exc {
            id: Uuid::new_v4(),
            agent_id: a,
            poste_id: p.id,
            jour: d(2026, 10, 20),
            nature: "ajout".into(),
            motif_code: "besoin_service".into(),
            echange_id: None,
        });
        assert_eq!(c.services(d(2026, 10, 20)).get(&(a, p.id)), Some(&AJOUT));
        // Retrait d'un jour servi.
        c.exceptions.push(Exc {
            id: Uuid::new_v4(),
            agent_id: a,
            poste_id: p.id,
            jour: d(2026, 9, 7),
            nature: "retrait".into(),
            motif_code: "formation".into(),
            echange_id: None,
        });
        assert!(c.services(d(2026, 9, 7)).is_empty());
    }

    #[test]
    fn sans_calendrier_un_poste_de_semaine_ne_tourne_pas_et_fermeture_de_poste() {
        let a = Uuid::new_v4();
        let mut p = poste(Some("b"), &[1]);
        let mut c = ctx(&p, a);
        c.reference_lundi = None;
        assert!(c.services(d(2026, 9, 14)).is_empty());
        p.semaine = None;
        p.ferme_le = Some(d(2026, 9, 21));
        let c = ctx(&p, a);
        assert_eq!(c.services(d(2026, 9, 14)).len(), 1);
        assert!(c.services(d(2026, 9, 21)).is_empty());
        assert_eq!(p.heures(), 4.0);
    }
}
