//! Socle 35 inclusion, lot IN4a : accompagnement humain (AESH, tuteur, aide collective) — affectation, plages, notes
//! d'observation (`35_INCLUSION.md` §9.6 ; INC-180, 181, 183, 186, 189, 190 ; R-INC10, R-INC26). Migration 6422.
//!
//! - **Affectation** (INC-180) : le référent (ou la direction) relie un **agent avec compte** (socle 6) à un élève, avec
//!   un type, des minutes hebdomadaires notifiées et une date de début. Plus de nom en texte libre.
//! - **Plages** (INC-181) : créneaux hebdomadaires (cours ou pause méridienne). Un chevauchement avec un autre
//!   accompagnement du même agent est **signalé**, jamais bloquant : le référent arbitre (CINC-03, D-069).
//! - **Mes élèves accompagnés** (INC-183) : l'accompagnant ne voit que ses élèves, ses plages et les **libellés** des
//!   mesures diffusées : ni dispositif, ni piste, ni note, ni discipline (R-INC10). L'accès se ferme le jour de la fin.
//! - **Notes d'observation** (INC-186) : « ce qui aide », sans diagnostic, scellées, ajout seul ; lues par le référent et
//!   par l'auteur.
//! - **Synthèse** (INC-189) : minutes notifiées et planifiées **par élève**, sans nom d'accompagnant ni évaluation.
//! - **Fin** (INC-190) : date du jour et motif codé ; l'accès ferme le jour même.
//!
//! Aucune donnée médicale. Événements à enveloppe neutre (identifiants seulement).

use chrono::{DateTime, NaiveDate, NaiveTime, Timelike, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::accompagnement::amenagement_du_catalogue;
use crate::inclusion_in1::{evenement, inc_tracer};
use crate::inclusion_in2::nomme_un_diagnostic;
use crate::inclusion_in3b::MesureServie;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::sante_s2c::jour_etab;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const AFFECTE: &str = "inclusion.accompagnement_affecte";
    pub const PLAGES: &str = "inclusion.plages_definies";
    pub const FIN: &str = "inclusion.accompagnement_fin";
    pub const NOTE: &str = "inclusion.note_accompagnement";
}

const T_NOTE: &str = "ent_inc_note_accompagnement";
const TYPES: [&str; 3] = ["individuelle", "mutualisee", "collective"];
const NATURES: [&str; 2] = ["cours", "pause_meridienne"];
const MOTIFS_FIN: [&str; 5] = [
    "fin_notification",
    "depart_eleve",
    "changement_accompagnant",
    "fin_mission",
    "autre",
];
pub const NOTE_MAX: usize = 600;
const PLAGES_MAX: usize = 40;

#[derive(Debug, Clone, Deserialize)]
pub struct AffecterAccompagnant {
    pub eleve_id: Uuid,
    pub agent_id: Uuid,
    pub type_accompagnement: String,
    pub minutes_notifiees: i32,
    /// Début ; le jour de l'établissement par défaut.
    pub du: Option<NaiveDate>,
    #[serde(default)]
    pub temporaire: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlageSaisie {
    pub nature: String,
    /// 1 = lundi … 7 = dimanche.
    pub jour_semaine: i16,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
}

#[derive(Debug, Clone, Deserialize)]
pub struct DefinirPlages {
    pub plages: Vec<PlageSaisie>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Remplacer {
    pub agent_id: Uuid,
    /// Dernier jour du remplacement.
    pub jusqu_au: NaiveDate,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TerminerAccompagnement {
    pub motif: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleNote {
    pub texte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlageVue {
    pub nature: String,
    pub jour_semaine: i16,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
}

#[derive(Debug, Clone, Serialize)]
pub struct AccompagnementVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub agent_id: Uuid,
    pub agent_nom: String,
    pub type_accompagnement: String,
    pub minutes_notifiees: i32,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub motif_fin: Option<String>,
    pub temporaire: bool,
    /// Dernier jour d'un remplacement.
    pub fin_prevue: Option<NaiveDate>,
    pub plages: Vec<PlageVue>,
    pub minutes_planifiees: i64,
}

/// Un chevauchement avec un autre accompagnement du même agent : à arbitrer par le référent.
#[derive(Debug, Clone, Serialize)]
pub struct ConflitPlage {
    pub jour_semaine: i16,
    pub debut: NaiveTime,
    pub fin: NaiveTime,
    pub autre_accompagnement_id: Uuid,
    pub autre_eleve_nom: String,
    pub autre_eleve_prenom: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlagesDefinies {
    pub accompagnement: AccompagnementVue,
    pub conflits: Vec<ConflitPlage>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MonAccompagne {
    pub accompagnement_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub type_accompagnement: String,
    pub plages: Vec<PlageVue>,
    pub mesures: Vec<MesureServie>,
}

#[derive(Debug, Clone, Serialize)]
pub struct NoteVue {
    pub id: Uuid,
    pub cree_le: DateTime<Utc>,
    pub texte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct SyntheseAccompagnement {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub minutes_notifiees: i64,
    pub minutes_planifiees: i64,
}

#[derive(Debug, sqlx::FromRow)]
struct Ligne {
    id: Uuid,
    eleve_id: Uuid,
    nom: String,
    prenom: String,
    agent_id: Uuid,
    agent_nom: String,
    type_accompagnement: String,
    minutes_notifiees: i32,
    du: NaiveDate,
    au: Option<NaiveDate>,
    motif_fin: Option<String>,
    temporaire: bool,
    fin_prevue: Option<NaiveDate>,
}

async fn plages_de(
    conn: &mut PgConnection,
    etab: Uuid,
    ids: &[Uuid],
) -> Result<std::collections::HashMap<Uuid, Vec<PlageVue>>, EntDbError> {
    let l: Vec<(Uuid, String, i16, NaiveTime, NaiveTime)> = sqlx::query_as(
        "SELECT accompagnement_id, nature, jour_semaine, debut, fin FROM ent_inc_plage
          WHERE etablissement_id = $1 AND accompagnement_id = ANY($2) AND retire_le IS NULL
          ORDER BY jour_semaine, debut",
    )
    .bind(etab)
    .bind(ids)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let mut m: std::collections::HashMap<Uuid, Vec<PlageVue>> = std::collections::HashMap::new();
    for (a, nature, jour_semaine, debut, fin) in l {
        m.entry(a).or_default().push(PlageVue {
            nature,
            jour_semaine,
            debut,
            fin,
        });
    }
    Ok(m)
}

fn minutes(p: &[PlageVue]) -> i64 {
    p.iter().map(|x| (x.fin - x.debut).num_minutes()).sum()
}

/// Accompagnements d'un élève ou tous les accompagnements en cours, avec leurs plages.
async fn charger(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Option<Uuid>,
    id: Option<Uuid>,
    clos: bool,
) -> Result<Vec<AccompagnementVue>, EntDbError> {
    let lignes: Vec<Ligne> = sqlx::query_as(
        "SELECT a.id, a.eleve_id, e.nom, e.prenom, a.agent_id, p.nom || ' ' || coalesce(p.prenom, '') AS agent_nom,
                a.type AS type_accompagnement, a.minutes_notifiees, a.du, a.au, a.motif_fin, a.temporaire, a.fin_prevue
           FROM ent_inc_accompagnement a
           JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
           JOIN ent_agent g ON g.etablissement_id = a.etablissement_id AND g.id = a.agent_id
           JOIN ent_personne p ON p.etablissement_id = g.etablissement_id AND p.id = g.personne_id
          WHERE a.etablissement_id = $1 AND ($2::uuid IS NULL OR a.eleve_id = $2) AND ($3::uuid IS NULL OR a.id = $3)
            AND ($4 OR a.au IS NULL)
          ORDER BY e.nom, e.prenom, a.du DESC LIMIT 500")
        .bind(etab).bind(eleve).bind(id).bind(clos).fetch_all(&mut *conn).await.map_err(db)?;
    let ids: Vec<Uuid> = lignes.iter().map(|l| l.id).collect();
    let mut plages = plages_de(conn, etab, &ids).await?;
    Ok(lignes
        .into_iter()
        .map(|l| {
            let p = plages.remove(&l.id).unwrap_or_default();
            AccompagnementVue {
                id: l.id,
                eleve_id: l.eleve_id,
                nom: l.nom,
                prenom: l.prenom,
                agent_id: l.agent_id,
                agent_nom: l.agent_nom,
                type_accompagnement: l.type_accompagnement,
                minutes_notifiees: l.minutes_notifiees,
                du: l.du,
                au: l.au,
                motif_fin: l.motif_fin,
                temporaire: l.temporaire,
                fin_prevue: l.fin_prevue,
                minutes_planifiees: minutes(&p),
                plages: p,
            }
        })
        .collect())
}

/// Affectation tenue en regard d'un accompagnement, dans la table lue par les modules anciens.
pub(crate) struct EnRegard {
    pub eleve: Uuid,
    pub agent: Uuid,
    pub heures: Option<i16>,
    pub du: chrono::NaiveDate,
    pub au: Option<chrono::NaiveDate>,
    pub acteur: Uuid,
    pub accompagnement: Uuid,
    /// Reprise : ligne ancienne. Rien n'est ajouté si elle désigne déjà le compte de l'agent.
    pub ancien: Option<Uuid>,
}

pub(crate) async fn tenir_en_regard(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    r: &EnRegard,
) -> Result<(), EntDbError> {
    let miroir = Uuid::new_v4();
    let n = sqlx::query(
        "INSERT INTO ent_aesh_affectation (id, etablissement_id, eleve_id, aesh_nom, aesh_user_id, heures_hebdo, date_debut, date_fin, affecte_par_user_id)
         SELECT $1, $2, $3, left(btrim(p.nom || ' ' || coalesce(p.prenom, '')), 120), p.user_id, $5, $6, $7, $8
           FROM ent_agent g JOIN ent_personne p ON p.etablissement_id = g.etablissement_id AND p.id = g.personne_id
          WHERE g.etablissement_id = $2 AND g.id = $4
            AND NOT EXISTS (SELECT 1 FROM ent_aesh_affectation a
                             WHERE a.etablissement_id = $2 AND a.id = $9 AND a.aesh_user_id = p.user_id)")
        .bind(miroir).bind(etab).bind(r.eleve).bind(r.agent).bind(r.heures).bind(r.du).bind(r.au).bind(r.acteur).bind(r.ancien)
        .execute(&mut *conn).await.map_err(db)?.rows_affected();
    if n == 1 {
        sqlx::query("INSERT INTO ent_inc_reprise (id, etablissement_id, source, source_id, cible_id, eleve_id, par) VALUES ($1, $2, 'aesh', $3, $4, $5, $6)")
            .bind(Uuid::new_v4()).bind(etab).bind(miroir).bind(r.accompagnement).bind(r.eleve).bind(r.acteur)
            .execute(&mut *conn).await.map_err(db)?;
    }
    Ok(())
}

/// Clôt les remplacements échus (leur dernier jour est passé) : la personne peut alors être affectée de nouveau.
pub(crate) async fn clore_remplacements_echus(
    conn: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_inc_accompagnement SET au = fin_prevue, motif_fin = 'fin_mission'
                  WHERE etablissement_id = $1 AND au IS NULL AND fin_prevue < $2",
    )
    .bind(etab)
    .bind(jour)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

impl PgEnt {
    /// Les accompagnements en cours de l'agent (compte) de l'acteur : `(accompagnement, élève)`.
    async fn in4_mes_accompagnements(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<(Uuid, Uuid)>, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        // Un accompagnement qui commence dans le futur n'ouvre aucun accès (R-INC10 : élèves × plages × dates) ; le verrou
        // partagé sérialise une note avec la fin concurrente de l'accompagnement.
        let jour = jour_etab(&mut *conn, etab).await?;
        sqlx::query_as(
            "SELECT a.id, a.eleve_id FROM ent_inc_accompagnement a
               JOIN ent_agent g ON g.etablissement_id = a.etablissement_id AND g.id = a.agent_id
               JOIN ent_personne p ON p.etablissement_id = g.etablissement_id AND p.id = g.personne_id
              WHERE a.etablissement_id = $1 AND a.au IS NULL AND a.du <= $3 AND (a.fin_prevue IS NULL OR a.fin_prevue >= $3)
                AND g.fusionne_dans_agent_id IS NULL AND p.user_id = $2
              ORDER BY a.id FOR SHARE OF a")
            .bind(etab).bind(acteur).bind(jour).fetch_all(conn).await.map_err(db)
    }

    // ── Affectation (INC-180) ──

    pub async fn inclusion_accompagnement_affecter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        a: AffecterAccompagnant,
    ) -> Result<AccompagnementVue, EntDbError> {
        if !TYPES.contains(&a.type_accompagnement.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Type : individuelle, mutualisee ou collective.",
            ));
        }
        if !(0..=3600).contains(&a.minutes_notifiees) {
            return Err(refus(
                RefusMetier::Invalide,
                "Les minutes notifiées par semaine vont de 0 à 3600.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let actif: Option<String> = sqlx::query_scalar(
            "SELECT status FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(a.eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if actif.as_deref() != Some("actif") {
            return Err(introuvable());
        }
        let agent: Option<(Option<Uuid>, Option<Uuid>)> = sqlx::query_as(
            "SELECT p.user_id, g.fusionne_dans_agent_id FROM ent_agent g
               JOIN ent_personne p ON p.etablissement_id = g.etablissement_id AND p.id = g.personne_id
              WHERE g.etablissement_id = $1 AND g.id = $2")
            .bind(etab).bind(a.agent_id).fetch_optional(&mut *tx).await.map_err(db)?;
        let (user, fusionne) = agent.ok_or_else(introuvable)?;
        if fusionne.is_some() {
            return Err(refus(
                RefusMetier::Conflit,
                "Cet agent a été fusionné dans un autre : choisissez l'agent conservé.",
            ));
        }
        if user.is_none() {
            return Err(refus(
                RefusMetier::Invalide,
                "L'accompagnant doit avoir un compte : sans lui, il ne verrait pas ses élèves.",
            ));
        }
        let jour = jour_etab(&mut tx, etab).await?;
        let du = a.du.unwrap_or(jour);
        if du < jour - chrono::Duration::days(366) || du > jour + chrono::Duration::days(366) {
            return Err(refus(
                RefusMetier::Invalide,
                "La date de début est trop éloignée d'aujourd'hui.",
            ));
        }
        clore_remplacements_echus(&mut tx, etab, jour).await?;
        let id = Uuid::new_v4();
        let ins = sqlx::query(
            "INSERT INTO ent_inc_accompagnement (id, etablissement_id, eleve_id, agent_id, type, minutes_notifiees, du, temporaire, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)")
            .bind(id).bind(etab).bind(a.eleve_id).bind(a.agent_id).bind(&a.type_accompagnement).bind(a.minutes_notifiees)
            .bind(du).bind(a.temporaire).bind(acteur).execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(d)) = &ins {
            if d.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Cet accompagnant accompagne déjà cet élève.",
                ));
            }
        }
        ins.map_err(db)?;
        // Cahier de textes, évaluations, santé et signalements lisent encore `ent_aesh_affectation` : on y tient la même
        // affectation, marquée pour ne pas être reproposée à la reprise.
        let heures = Some((a.minutes_notifiees / 60) as i16).filter(|h| (1..=60).contains(h));
        tenir_en_regard(
            &mut tx,
            etab,
            &EnRegard {
                eleve: a.eleve_id,
                agent: a.agent_id,
                heures,
                du,
                au: None,
                acteur,
                accompagnement: id,
                ancien: None,
            },
        )
        .await?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(a.eleve_id),
            "accompagnement",
            "creer",
        )
        .await?;
        evenement(&mut tx, etab, types::AFFECTE, id, Some(a.eleve_id), acteur).await?;
        let v = charger(&mut tx, etab, None, Some(id), true)
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Remplacement d'un accompagnant absent (INC-187, INC-188, R-INC32) ──

    /// Un autre agent reprend les plages, à partir d'aujourd'hui et jusqu'à la date donnée ; son accès s'éteint ensuite.
    pub async fn inclusion_accompagnement_remplacer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        r: Remplacer,
    ) -> Result<AccompagnementVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        if r.jusqu_au < jour || r.jusqu_au > jour + chrono::Duration::days(366) {
            return Err(refus(
                RefusMetier::Invalide,
                "La fin du remplacement va d'aujourd'hui à un an.",
            ));
        }
        let origine: Option<(Uuid, Uuid, String, i32)> = sqlx::query_as(
            "SELECT eleve_id, agent_id, type, minutes_notifiees FROM ent_inc_accompagnement
              WHERE etablissement_id = $1 AND id = $2 AND au IS NULL AND fin_prevue IS NULL FOR UPDATE")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?;
        let (eleve, absent, kind, minutes_notifiees) = origine.ok_or_else(introuvable)?;
        if r.agent_id == absent {
            return Err(refus(
                RefusMetier::Invalide,
                "Choisissez une autre personne que l'accompagnant absent.",
            ));
        }
        let user: Option<Option<Uuid>> = sqlx::query_scalar(
            "SELECT p.user_id FROM ent_agent g JOIN ent_personne p ON p.etablissement_id = g.etablissement_id AND p.id = g.personne_id
              WHERE g.etablissement_id = $1 AND g.id = $2 AND g.fusionne_dans_agent_id IS NULL")
            .bind(etab).bind(r.agent_id).fetch_optional(&mut *tx).await.map_err(db)?;
        if user.ok_or_else(introuvable)?.is_none() {
            return Err(refus(
                RefusMetier::Invalide,
                "Le remplaçant doit avoir un compte : sans lui, il ne verrait pas l'élève.",
            ));
        }
        clore_remplacements_echus(&mut tx, etab, jour).await?;
        let nouveau = Uuid::new_v4();
        let ins = sqlx::query(
            "INSERT INTO ent_inc_accompagnement (id, etablissement_id, eleve_id, agent_id, type, minutes_notifiees, du, temporaire, cree_par, fin_prevue, remplace_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, true, $8, $9, $10)")
            .bind(nouveau).bind(etab).bind(eleve).bind(r.agent_id).bind(&kind).bind(minutes_notifiees)
            .bind(jour).bind(acteur).bind(r.jusqu_au).bind(id).execute(&mut *tx).await;
        if let Err(sqlx::Error::Database(d)) = &ins {
            if d.is_unique_violation() {
                return Err(refus(
                    RefusMetier::Conflit,
                    "Cette personne accompagne déjà cet élève.",
                ));
            }
        }
        ins.map_err(db)?;
        sqlx::query("INSERT INTO ent_inc_plage (id, etablissement_id, accompagnement_id, nature, jour_semaine, debut, fin, cree_par)
                     SELECT gen_random_uuid(), etablissement_id, $3, nature, jour_semaine, debut, fin, $4 FROM ent_inc_plage
                      WHERE etablissement_id = $1 AND accompagnement_id = $2 AND retire_le IS NULL")
            .bind(etab).bind(id).bind(nouveau).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        let heures = Some((minutes_notifiees / 60) as i16).filter(|h| (1..=60).contains(h));
        tenir_en_regard(
            &mut tx,
            etab,
            &EnRegard {
                eleve,
                agent: r.agent_id,
                heures,
                du: jour,
                au: Some(r.jusqu_au),
                acteur,
                accompagnement: nouveau,
                ancien: None,
            },
        )
        .await?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "accompagnement",
            "creer",
        )
        .await?;
        evenement(&mut tx, etab, types::AFFECTE, nouveau, Some(eleve), acteur).await?;
        let v = charger(&mut tx, etab, None, Some(nouveau), true)
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ── Plages (INC-181, R-INC26) ──

    /// Remplace les plages d'un accompagnement en cours ; renvoie les chevauchements avec les autres accompagnements du
    /// même agent (signalés, jamais bloquants).
    pub async fn inclusion_plages_definir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        d: DefinirPlages,
    ) -> Result<PlagesDefinies, EntDbError> {
        if d.plages.len() > PLAGES_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "40 plages au plus par accompagnement.",
            ));
        }
        for (i, p) in d.plages.iter().enumerate() {
            if !NATURES.contains(&p.nature.as_str())
                || !(1..=7).contains(&p.jour_semaine)
                || p.fin <= p.debut
            {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Plage : nature cours ou pause_meridienne, jour de 1 à 7, fin après le début.",
                ));
            }
            if [p.debut, p.fin]
                .iter()
                .any(|h| h.second() != 0 || h.nanosecond() != 0)
            {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Les heures d'une plage sont à la minute.",
                ));
            }
            for q in &d.plages[..i] {
                if q.jour_semaine == p.jour_semaine && q.debut < p.fin && p.debut < q.fin {
                    return Err(refus(
                        RefusMetier::Invalide,
                        "Deux plages de cet accompagnement se chevauchent.",
                    ));
                }
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let en_cours: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT eleve_id, agent_id FROM ent_inc_accompagnement WHERE etablissement_id = $1 AND id = $2 AND au IS NULL FOR UPDATE")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?;
        let (eleve, agent) = en_cours.ok_or_else(introuvable)?;
        sqlx::query("UPDATE ent_inc_plage SET retire_le = now() WHERE etablissement_id = $1 AND accompagnement_id = $2 AND retire_le IS NULL")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?;
        let mut conflits = Vec::new();
        for p in &d.plages {
            sqlx::query("INSERT INTO ent_inc_plage (id, etablissement_id, accompagnement_id, nature, jour_semaine, debut, fin, cree_par)
                         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)")
                .bind(Uuid::new_v4()).bind(etab).bind(id).bind(&p.nature).bind(p.jour_semaine).bind(p.debut).bind(p.fin).bind(acteur)
                .execute(&mut *tx).await.map_err(db)?;
            let autres: Vec<(Uuid, String, String)> = sqlx::query_as(
                "SELECT DISTINCT a.id, e.nom, e.prenom FROM ent_inc_plage q
                   JOIN ent_inc_accompagnement a ON a.etablissement_id = q.etablissement_id AND a.id = q.accompagnement_id
                   JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
                  WHERE q.etablissement_id = $1 AND a.agent_id = $2 AND a.id <> $3 AND a.au IS NULL AND q.retire_le IS NULL
                    AND (a.fin_prevue IS NULL OR a.fin_prevue >= ent_aujourdhui_etab($1))
                    AND q.jour_semaine = $4 AND q.debut < $6 AND $5 < q.fin
                  ORDER BY e.nom, e.prenom LIMIT 20")
                .bind(etab).bind(agent).bind(id).bind(p.jour_semaine).bind(p.debut).bind(p.fin).fetch_all(&mut *tx).await.map_err(db)?;
            for (autre, nom, prenom) in autres {
                conflits.push(ConflitPlage {
                    jour_semaine: p.jour_semaine,
                    debut: p.debut,
                    fin: p.fin,
                    autre_accompagnement_id: autre,
                    autre_eleve_nom: nom,
                    autre_eleve_prenom: prenom,
                });
            }
        }
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "accompagnement",
            "modifier",
        )
        .await?;
        evenement(&mut tx, etab, types::PLAGES, id, Some(eleve), acteur).await?;
        let accompagnement = charger(&mut tx, etab, None, Some(id), true)
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(PlagesDefinies {
            accompagnement,
            conflits,
        })
    }

    // ── Fin (INC-190) ──

    pub async fn inclusion_accompagnement_terminer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        t: TerminerAccompagnement,
    ) -> Result<(), EntDbError> {
        if !MOTIFS_FIN.contains(&t.motif.as_str()) {
            return Err(refus(RefusMetier::Invalide, "Motif : fin_notification, depart_eleve, changement_accompagnant, fin_mission ou autre."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let eleve: Option<Uuid> = sqlx::query_scalar(
            "UPDATE ent_inc_accompagnement SET au = GREATEST(LEAST($3::date, COALESCE(fin_prevue, $3::date)), du), motif_fin = $4
              WHERE etablissement_id = $1 AND id = $2 AND au IS NULL RETURNING eleve_id")
            .bind(etab).bind(id).bind(jour).bind(&t.motif).fetch_optional(&mut *tx).await.map_err(db)?;
        let eleve = eleve.ok_or_else(introuvable)?;
        // La fin de l'accompagnement remplacé emporte celle de ses remplacements en cours.
        let mut clos: Vec<Uuid> = sqlx::query_scalar(
            "UPDATE ent_inc_accompagnement SET au = GREATEST(LEAST($3::date, fin_prevue), du), motif_fin = $4
              WHERE etablissement_id = $1 AND remplace_id = $2 AND au IS NULL RETURNING id")
            .bind(etab).bind(id).bind(jour).bind(&t.motif).fetch_all(&mut *tx).await.map_err(db)?;
        clos.push(id);
        // La fin vaut aussi pour l'affectation lue par les autres modules (ancienne ou tenue en regard), sans rien effacer.
        sqlx::query(
            "UPDATE ent_aesh_affectation f SET date_debut = LEAST(f.date_debut, $3::date - 1), date_fin = $3::date - 1
               FROM ent_inc_reprise r
              WHERE r.etablissement_id = $1 AND r.source = 'aesh' AND r.cible_id = ANY($2)
                AND f.etablissement_id = r.etablissement_id AND f.id = r.source_id AND (f.date_fin IS NULL OR f.date_fin >= $3)")
            .bind(etab).bind(&clos).bind(jour).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "accompagnement",
            "retirer",
        )
        .await?;
        evenement(&mut tx, etab, types::FIN, id, Some(eleve), acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Lectures du référent ──

    pub async fn inclusion_accompagnements_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
        clos: bool,
    ) -> Result<Vec<AccompagnementVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let l = charger(&mut tx, etab, eleve, None, clos).await?;
        let vus: Vec<Uuid> = l.iter().map(|x| x.eleve_id).collect();
        Self::in4_tracer_lot(&mut tx, etab, acteur, role, &vus).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    async fn in4_tracer_lot(
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleves: &[Uuid],
    ) -> Result<(), EntDbError> {
        let mut distincts = eleves.to_vec();
        distincts.sort();
        distincts.dedup();
        if distincts.is_empty() {
            return inc_tracer(conn, etab, acteur, role, None, "accompagnement", "lister").await;
        }
        for e in distincts {
            inc_tracer(
                conn,
                etab,
                acteur,
                role,
                Some(e),
                "accompagnement",
                "lister",
            )
            .await?;
        }
        Ok(())
    }

    /// Minutes notifiées et planifiées par élève (INC-189) : aucun nom d'accompagnant, aucune évaluation. Les heures
    /// réalisées viendront avec l'absence de l'accompagnant (socle 15).
    pub async fn inclusion_accompagnement_synthese_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<SyntheseAccompagnement>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.in1_gestionnaire(&mut tx, etab, acteur, role).await?;
        let l: Vec<(Uuid, String, String, i64, i64)> = sqlx::query_as(
            "SELECT a.eleve_id, e.nom, e.prenom, sum(a.minutes_notifiees)::bigint,
                    coalesce(sum(pm.m), 0)::bigint
               FROM ent_inc_accompagnement a
               JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
               LEFT JOIN LATERAL (SELECT sum((extract(epoch FROM (p.fin - p.debut)) / 60)::bigint) AS m FROM ent_inc_plage p
                                   WHERE p.etablissement_id = a.etablissement_id AND p.accompagnement_id = a.id AND p.retire_le IS NULL) pm ON true
              WHERE a.etablissement_id = $1 AND a.au IS NULL AND a.fin_prevue IS NULL
              GROUP BY a.eleve_id, e.nom, e.prenom ORDER BY e.nom, e.prenom LIMIT 500")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        let vus: Vec<Uuid> = l.iter().map(|x| x.0).collect();
        Self::in4_tracer_lot(&mut tx, etab, acteur, role, &vus).await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(eleve_id, nom, prenom, minutes_notifiees, minutes_planifiees)| {
                    SyntheseAccompagnement {
                        eleve_id,
                        nom,
                        prenom,
                        minutes_notifiees,
                        minutes_planifiees,
                    }
                },
            )
            .collect())
    }

    // ── L'accompagnant (INC-183, 186) ──

    /// Mes élèves accompagnés : plages et libellés des mesures diffusées, rien d'autre (R-INC10).
    pub async fn inclusion_mes_accompagnes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<MonAccompagne>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mes = self
            .in4_mes_accompagnements(&mut tx, etab, acteur, role)
            .await?;
        let ids: Vec<Uuid> = mes.iter().map(|m| m.0).collect();
        let mut plages = plages_de(&mut tx, etab, &ids).await?;
        let mut v = Vec::with_capacity(mes.len());
        for (acc, eleve) in &mes {
            let (nom, prenom, type_accompagnement): (String, String, String) = sqlx::query_as(
                "SELECT e.nom, e.prenom, a.type FROM ent_inc_accompagnement a
                   JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id
                  WHERE a.etablissement_id = $1 AND a.id = $2",
            )
            .bind(etab)
            .bind(acc)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let codes: Vec<String> = sqlx::query_scalar(
                "SELECT code FROM ent_amenagement WHERE etablissement_id = $1 AND eleve_id = $2 AND actif AND inc_version_id IS NOT NULL ORDER BY code")
                .bind(etab).bind(eleve).fetch_all(&mut *tx).await.map_err(db)?;
            let mesures = codes
                .into_iter()
                .map(|code| MesureServie {
                    libelle: amenagement_du_catalogue(&code)
                        .map(|a| a.libelle.to_string())
                        .unwrap_or_else(|| code.clone()),
                    code,
                })
                .collect();
            // Une ligne de journal par élève et par heure : une appli qui rafraîchit ne noie pas le journal.
            let deja: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_inc_acces WHERE etablissement_id = $1 AND acteur_user_id = $2 AND eleve_id = $3
                                   AND objet = 'accompagnement' AND action = 'lire' AND le > now() - interval '1 hour')")
                .bind(etab).bind(acteur).bind(eleve).fetch_one(&mut *tx).await.map_err(db)?;
            if !deja {
                inc_tracer(
                    &mut tx,
                    etab,
                    acteur,
                    role,
                    Some(*eleve),
                    "accompagnement",
                    "lire",
                )
                .await?;
            }
            v.push(MonAccompagne {
                accompagnement_id: *acc,
                eleve_id: *eleve,
                nom,
                prenom,
                type_accompagnement,
                plages: plages.remove(acc).unwrap_or_default(),
                mesures,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Note d'observation de l'accompagnant sur un de **ses** accompagnements en cours (INC-186).
    pub async fn inclusion_accompagnement_noter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        n: NouvelleNote,
    ) -> Result<Uuid, EntDbError> {
        let texte = n.texte.trim().to_string();
        let nb = texte.chars().count();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mes = self
            .in4_mes_accompagnements(&mut tx, etab, acteur, role)
            .await?;
        let (_, eleve) = mes
            .into_iter()
            .find(|m| m.0 == id)
            .ok_or(EntDbError::Forbidden)?;
        if nb == 0 || nb > NOTE_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "Décrivez ce qui aide l'élève en 600 caractères au plus.",
            ));
        }
        if nomme_un_diagnostic(&texte) {
            return Err(refus(
                RefusMetier::Invalide,
                "Décrivez ce qui aide en classe, sans nommer de trouble ni de diagnostic.",
            ));
        }
        let note = Uuid::new_v4();
        let scelle = self
            .infirmerie_repo()
            .champs()
            .sceller(T_NOTE, "texte", note, &texte)?;
        sqlx::query("INSERT INTO ent_inc_note_accompagnement (id, etablissement_id, accompagnement_id, auteur, texte) VALUES ($1, $2, $3, $4, $5)")
            .bind(note).bind(etab).bind(id).bind(acteur).bind(scelle).execute(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "accompagnement",
            "creer",
        )
        .await?;
        evenement(&mut tx, etab, types::NOTE, note, Some(eleve), acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(note)
    }

    /// Les notes d'un accompagnement : le référent, ou l'accompagnant de cet accompagnement tant qu'il est en cours.
    pub async fn inclusion_accompagnement_notes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<NoteVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve = match self.in1_gestionnaire(&mut tx, etab, acteur, role).await {
            Ok(_) => sqlx::query_scalar::<_, Uuid>("SELECT eleve_id FROM ent_inc_accompagnement WHERE etablissement_id = $1 AND id = $2")
                .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?,
            Err(EntDbError::Forbidden) => {
                let mes = self.in4_mes_accompagnements(&mut tx, etab, acteur, role).await?;
                mes.into_iter().find(|m| m.0 == id).ok_or(EntDbError::Forbidden)?.1
            }
            Err(e) => return Err(e),
        };
        let l: Vec<(Uuid, DateTime<Utc>, String)> = sqlx::query_as(
            "SELECT id, cree_le, texte FROM ent_inc_note_accompagnement
              WHERE etablissement_id = $1 AND accompagnement_id = $2 ORDER BY cree_le DESC LIMIT 200")
            .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
        inc_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            Some(eleve),
            "accompagnement",
            "lire",
        )
        .await?;
        tx.commit().await.map_err(db)?;
        let champs = self.infirmerie_repo().champs();
        let mut v = Vec::with_capacity(l.len());
        for (nid, cree_le, stocke) in l {
            v.push(NoteVue {
                id: nid,
                cree_le,
                texte: champs.ouvrir(T_NOTE, "texte", nid, &stocke)?,
            });
        }
        Ok(v)
    }
}
