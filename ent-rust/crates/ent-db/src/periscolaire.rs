//! Socle 43, lots P0 et T0 : activités périscolaires et transports (`docs/socles/43_PERISCOLAIRE_TRANSPORTS.md` ;
//! PSC-100 à PSC-105 et PSC-200 à PSC-203 ; migration 6451).
//!
//! Droits : `periscolaire.gerer` / `periscolaire.lire`, `transport.gerer` / `transport.lire`. Le responsable désigné
//! d'une activité peut faire l'appel et annuler une séance sans droit de gestion (portée portée par la désignation).
//!
//! Garanties : jamais de surbooking (l'activité est verrouillée pendant l'inscription) ; un mineur sans autorisation
//! reste `attente_autorisation` et ne consomme pas de place (R-PS3) ; le retrait d'un inscrit fait monter le premier
//! de la liste dans la même transaction ; l'inscription confirmée à tarif crée une **ligne à facturer** (le socle 24
//! facture, rien n'est calculé ici) ; jours fermés lus au socle 5 ; les faits ne se suppriment pas ; l'import
//! d'abonnements refuse ligne par ligne avec un motif codé et n'écrase jamais ; aucun nom dans les événements.

use std::collections::HashMap;

use chrono::{Datelike, Duration, NaiveDate};
use ent_auth::Action;
use ent_events::{types, AggregateKind, MetierEventDraft};
use ent_types::periscolaire::*;
use serde_json::{json, Value};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::dossier_personnes::aujourdhui_tx;
use crate::outbox::Publier;
use crate::personnels::{agent_du_compte_tx, conflit, db, ecriture, introuvable, invalide};
use crate::postbac_pba10::{atelier_exiger_tx, atelier_manques_tx, CibleAtelier};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const NATURES: [&str; 7] = [
    "club",
    "association_sportive",
    "etude",
    "garderie",
    "atelier",
    "accompagnement",
    "autre",
];
const SOURCES_AUTORISATION: [&str; 4] = ["famille", "secretariat", "majeur", "direction"];
const MOTIFS_RETRAIT: [&str; 5] = ["famille", "eleve", "etablissement", "fin_activite", "autre"];
const MOTIFS_SEANCE: [&str; 5] = [
    "absence_animateur",
    "fermeture",
    "meteo",
    "effectif",
    "autre",
];
const ORGANISATEURS: [&str; 5] = ["region", "departement", "commune", "etablissement", "autre"];
const PERIODE_MAX_JOURS: i64 = 400;

fn jours_valides(j: &[i16]) -> bool {
    let mut vus = std::collections::HashSet::new();
    !j.is_empty() && j.len() <= 7 && j.iter().all(|d| (1..=7).contains(d) && vus.insert(*d))
}

fn code_valide(c: &str) -> bool {
    !c.is_empty()
        && c.len() <= 40
        && c.chars()
            .all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || x == '_')
}

pub(crate) async fn journal_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Option<Uuid>,
    action: &str,
    libelle: &str,
    payload: Value,
    actor: impl Into<Option<Uuid>>,
) -> Result<(), EntDbError> {
    let actor: Option<Uuid> = actor.into();
    sqlx::query(
        "INSERT INTO ent_journal_modif (id, etablissement_id, eleve_id, domaine, action, libelle, payload, visible_famille, actor_user_id, created_at)
         VALUES ($1, $2, $3, 'periscolaire', $4, $5, $6, false, $7, now())",
    )
    .bind(Uuid::new_v4()).bind(etab).bind(eleve).bind(action).bind(libelle).bind(payload).bind(actor)
    .execute(conn).await.map_err(db)?;
    Ok(())
}

async fn publier_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    type_name: &str,
    aggregate: AggregateKind,
    id: Uuid,
    eleve: Option<Uuid>,
    payload: Value,
    actor: impl Into<Option<Uuid>>,
) -> Result<(), EntDbError> {
    let actor: Option<Uuid> = actor.into();
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate,
        aggregate_id: id,
        eleve_id: eleve,
        payload,
        actor_user_id: actor.map(|a| a.to_string()),
    })
    .await?;
    Ok(())
}

#[derive(Debug, sqlx::FromRow)]
pub(crate) struct LigneActivite {
    pub(crate) id: Uuid,
    pub(crate) code: String,
    pub(crate) libelle: String,
    pub(crate) nature: String,
    pub(crate) site_id: Option<Uuid>,
    pub(crate) responsable_agent_id: Option<Uuid>,
    pub(crate) places: Option<i16>,
    pub(crate) jours: Vec<i16>,
    pub(crate) heure_debut: chrono::NaiveTime,
    pub(crate) heure_fin: chrono::NaiveTime,
    pub(crate) du: NaiveDate,
    pub(crate) au: NaiveDate,
    pub(crate) tarif_centimes: Option<i32>,
    pub(crate) etat: String,
}

pub(crate) const COLS_ACTIVITE: &str = "id, code, libelle, nature, site_id, responsable_agent_id, places, jours, heure_debut, heure_fin, du, au, tarif_centimes, etat";

pub(crate) async fn activite_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<LigneActivite, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {COLS_ACTIVITE} FROM ent_per_activite WHERE etablissement_id = $1 AND id = $2 {}",
        if verrou { "FOR UPDATE" } else { "" }
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

async fn compte_inscrits(
    conn: &mut PgConnection,
    etab: Uuid,
    activite: Uuid,
) -> Result<(i64, i64), EntDbError> {
    sqlx::query_as(
        "SELECT count(*) FILTER (WHERE etat = 'inscrit'), count(*) FILTER (WHERE etat = 'attente')
           FROM ent_per_inscription WHERE etablissement_id = $1 AND activite_id = $2",
    )
    .bind(etab)
    .bind(activite)
    .fetch_one(conn)
    .await
    .map_err(db)
}

pub(crate) async fn dto_activite_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    a: LigneActivite,
) -> Result<ActiviteDto, EntDbError> {
    let (inscrits, attente) = compte_inscrits(conn, etab, a.id).await?;
    Ok(ActiviteDto {
        id: a.id,
        code: a.code,
        libelle: a.libelle,
        nature: a.nature,
        site_id: a.site_id,
        responsable_agent_id: a.responsable_agent_id,
        places: a.places,
        inscrits,
        en_attente: attente,
        places_restantes: a.places.map(|p| (i64::from(p) - inscrits).max(0)),
        jours: a.jours,
        heure_debut: a.heure_debut,
        heure_fin: a.heure_fin,
        du: a.du,
        au: a.au,
        tarif_centimes: a.tarif_centimes,
        etat: a.etat,
    })
}

#[derive(Debug, sqlx::FromRow)]
struct LigneInscription {
    id: Uuid,
    activite_id: Uuid,
    eleve_id: Uuid,
    etat: String,
    rang_attente: Option<i32>,
    autorisee_le: Option<NaiveDate>,
}

impl LigneInscription {
    fn dto(&self, promue: Vec<Uuid>) -> InscriptionDto {
        InscriptionDto {
            id: self.id,
            activite_id: self.activite_id,
            eleve_id: self.eleve_id,
            etat: self.etat.clone(),
            rang_attente: self.rang_attente,
            autorisee_le: self.autorisee_le,
            promue,
            eleve_libelle: String::new(),
        }
    }
}

const COLS_INSCRIPTION: &str = "id, activite_id, eleve_id, etat, rang_attente, autorisee_le";

async fn inscription_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<LigneInscription, EntDbError> {
    sqlx::query_as(&format!("SELECT {COLS_INSCRIPTION} FROM ent_per_inscription WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"))
        .bind(etab).bind(id).fetch_optional(conn).await.map_err(db)?.ok_or_else(introuvable)
}

/// Place l'inscription : `inscrit` s'il reste une place, sinon `attente` (rang suivant). Écrit la ligne à facturer si la
/// famille paie. Accord exigé non donné : `attente_autorisation` (aucune place). Tirage pas encore fait : `attente`.
pub(crate) async fn placer_tx(
    ent: &PgEnt,
    conn: &mut PgConnection,
    etab: Uuid,
    a: &LigneActivite,
    inscription: Uuid,
    eleve: Uuid,
) -> Result<String, EntDbError> {
    let regle =
        crate::periscolaire_regles::regle_placement_tx(ent, &mut *conn, etab, a.id, eleve).await?;
    if regle.accord_manquant {
        sqlx::query("UPDATE ent_per_inscription SET etat = 'attente_autorisation', rang_attente = NULL WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(inscription).execute(&mut *conn).await.map_err(ecriture)?;
        return Ok("attente_autorisation".into());
    }
    let (inscrits, _) = compte_inscrits(conn, etab, a.id).await?;
    if a.places
        .is_none_or(|p| inscrits < i64::from(p) && !regle.attend_tirage)
    {
        sqlx::query("UPDATE ent_per_inscription SET etat = 'inscrit', rang_attente = NULL WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(inscription).execute(&mut *conn).await.map_err(ecriture)?;
        if let Some(m) = a.tarif_centimes.filter(|m| *m > 0 && regle.facturer) {
            sqlx::query(
                "INSERT INTO ent_per_a_facturer (id, etablissement_id, inscription_id, activite_id, eleve_id, montant_centimes)
                 VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING",
            )
            .bind(Uuid::new_v4()).bind(etab).bind(inscription).bind(a.id).bind(eleve).bind(m)
            .execute(&mut *conn).await.map_err(ecriture)?;
        }
        Ok("inscrit".into())
    } else {
        let (rang,): (Option<i32>,) = sqlx::query_as(
            "SELECT max(rang_attente) FROM ent_per_inscription WHERE etablissement_id = $1 AND activite_id = $2",
        )
        .bind(etab).bind(a.id).fetch_one(&mut *conn).await.map_err(db)?;
        sqlx::query("UPDATE ent_per_inscription SET etat = 'attente', rang_attente = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(inscription).bind(rang.unwrap_or(0) + 1).execute(&mut *conn).await.map_err(ecriture)?;
        Ok("attente".into())
    }
}

async fn eleve_existe_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<(), EntDbError> {
    let ok: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    if ok {
        Ok(())
    } else {
        Err(introuvable())
    }
}

fn verifier_autorisation(
    date: Option<NaiveDate>,
    source: Option<&str>,
    jour: NaiveDate,
) -> Result<(), EntDbError> {
    match (date, source) {
        (None, None) => Ok(()),
        (Some(d), Some(s))
            if SOURCES_AUTORISATION.contains(&s)
                && d <= jour
                && d >= jour - Duration::days(366) =>
        {
            Ok(())
        }
        _ => Err(invalide(
            "Autorisation invalide (date passée et source connue).",
        )),
    }
}

impl PgEnt {
    // ---- Activités ------------------------------------------------------------------------------------------------

    pub async fn creer_activite_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerActiviteBody,
    ) -> Result<ActiviteDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        if !code_valide(&b.code) {
            return Err(invalide(
                "Code invalide (minuscules, chiffres et _, 40 caractères au plus).",
            ));
        }
        let libelle = b.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 100 {
            return Err(invalide("Libellé invalide (100 caractères au plus)."));
        }
        if !NATURES.contains(&b.nature.as_str())
            || !jours_valides(&b.jours)
            || b.heure_fin <= b.heure_debut
            || b.au < b.du
            || b.places.is_some_and(|p| !(1..=500).contains(&p))
            || b.tarif_centimes
                .is_some_and(|t| !(0..=1_000_000).contains(&t))
            || (b.au - b.du).num_days() > 400
        {
            return Err(invalide(
                "Activité invalide (nature, jours, heures, dates, places ou tarif).",
            ));
        }
        let mut jours = b.jours.clone();
        jours.sort_unstable();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(r) = b.responsable_agent_id {
            let n: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_agent WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(etab)
            .bind(r)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !n {
                return Err(introuvable());
            }
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_per_activite (id, etablissement_id, code, libelle, nature, site_id, responsable_agent_id, places, jours,
                                           heure_debut, heure_fin, du, au, tarif_centimes, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15)",
        )
        .bind(id).bind(etab).bind(&b.code).bind(libelle).bind(&b.nature).bind(b.site_id).bind(b.responsable_agent_id)
        .bind(b.places).bind(&jours).bind(b.heure_debut).bind(b.heure_fin).bind(b.du).bind(b.au).bind(b.tarif_centimes).bind(actor)
        .execute(&mut *tx).await
        .map_err(|e| {
            if matches!(&e, sqlx::Error::Database(d) if d.is_unique_violation()) { conflit("Une activité porte déjà ce code.") } else { ecriture(e) }
        })?;
        journal_tx(
            &mut tx,
            etab,
            None,
            "activite_creee",
            "Activité créée",
            json!({ "activite_id": id, "code": b.code }),
            actor,
        )
        .await?;
        let a = activite_tx(&mut tx, etab, id, false).await?;
        let dto = dto_activite_tx(&mut tx, etab, a).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// PSC-101 : modifier une activité. Les séances à venir qui ne tombent plus dans les jours ou la période sont
    /// annulées, les familles des inscrits sont prévenues d'un changement de jours, d'horaire ou de lieu. Un nouveau
    /// prix ne change jamais les lignes déjà créées pour les inscrits.
    pub async fn modifier_activite_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &CreerActiviteBody,
    ) -> Result<ActiviteDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        let libelle = b.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 100 {
            return Err(invalide("Libellé invalide (100 caractères au plus)."));
        }
        if !jours_valides(&b.jours)
            || b.heure_fin <= b.heure_debut
            || b.au < b.du
            || b.places.is_some_and(|p| !(1..=500).contains(&p))
            || b.tarif_centimes
                .is_some_and(|t| !(0..=1_000_000).contains(&t))
            || (b.au - b.du).num_days() > 400
        {
            return Err(invalide(
                "Activité invalide (jours, heures, dates, places ou tarif).",
            ));
        }
        let mut jours = b.jours.clone();
        jours.sort_unstable();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activite_tx(&mut tx, etab, id, true).await?;
        if a.etat == "annulee" {
            return Err(conflit("Une activité annulée ne se modifie plus."));
        }
        if let Some(p) = b.places {
            let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_per_inscription WHERE etablissement_id = $1 AND activite_id = $2 AND etat = 'inscrit'")
                .bind(etab).bind(id).fetch_one(&mut *tx).await.map_err(db)?;
            if i64::from(p) < n {
                return Err(conflit(
                    "Il y a déjà plus d'inscrits que ce nombre de places.",
                ));
            }
        }
        if let Some(r) = b.responsable_agent_id {
            let ok: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_agent WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(etab)
            .bind(r)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
        }
        let change = a.jours != jours
            || a.heure_debut != b.heure_debut
            || a.heure_fin != b.heure_fin
            || a.site_id != b.site_id;
        sqlx::query(
            "UPDATE ent_per_activite SET libelle = $3, site_id = $4, responsable_agent_id = $5, places = $6, jours = $7,
                    heure_debut = $8, heure_fin = $9, du = $10, au = $11, tarif_centimes = $12
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab).bind(id).bind(libelle).bind(b.site_id).bind(b.responsable_agent_id).bind(b.places).bind(&jours)
        .bind(b.heure_debut).bind(b.heure_fin).bind(b.du).bind(b.au).bind(b.tarif_centimes)
        .execute(&mut *tx).await.map_err(ecriture)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        sqlx::query(
            "UPDATE ent_per_seance SET etat = 'annulee', annulation_motif = 'autre'
              WHERE etablissement_id = $1 AND activite_id = $2 AND etat = 'prevue' AND jour >= $3
                AND (jour < $4 OR jour > $5 OR NOT (EXTRACT(ISODOW FROM jour)::smallint = ANY($6)))",
        )
        .bind(etab).bind(id).bind(jour).bind(b.du).bind(b.au).bind(&jours)
        .execute(&mut *tx).await.map_err(ecriture)?;
        if change {
            let inscrits: Vec<(Uuid,)> = sqlx::query_as("SELECT eleve_id FROM ent_per_inscription WHERE etablissement_id = $1 AND activite_id = $2 AND etat <> 'retire'")
                .bind(etab).bind(id).fetch_all(&mut *tx).await.map_err(db)?;
            crate::periscolaire_suites::prevenir_familles_tx(
                &mut tx,
                etab,
                &inscrits.iter().map(|x| x.0).collect::<Vec<_>>(),
                Uuid::new_v4(),
                "periscolaire.activite_modifiee",
                "Activité modifiée",
                &format!(
                    "Les jours, les horaires ou le lieu de l'activité « {libelle} » ont changé."
                ),
            )
            .await?;
        }
        journal_tx(
            &mut tx,
            etab,
            None,
            "activite_modifiee",
            "Activité modifiée",
            json!({ "activite_id": id }),
            actor,
        )
        .await?;
        let a = activite_tx(&mut tx, etab, id, false).await?;
        let dto = dto_activite_tx(&mut tx, etab, a).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// PSC-138 (tâche) : à la date de départ d'un élève, ses inscriptions et ses abonnements de car se ferment (plus
    /// rien à facturer, la place se libère). Renvoie le nombre de fermetures.
    pub async fn periscolaire_clore_departs_for_etab(
        &self,
        etab: Uuid,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let inscriptions: Vec<Uuid> = sqlx::query_scalar(
            "SELECT i.id FROM ent_per_inscription i JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id AND e.id = i.eleve_id
              WHERE i.etablissement_id = $1 AND i.etat <> 'retire' AND e.date_sortie IS NOT NULL AND e.date_sortie <= $2",
        )
        .bind(etab).bind(jour).fetch_all(&mut *tx).await.map_err(db)?;
        let cars = sqlx::query(
            "UPDATE ent_transport_abonnement t SET au = greatest(t.du, e.date_sortie - 1), clos_le = now()
               FROM ent_eleve e
              WHERE t.etablissement_id = $1 AND e.etablissement_id = t.etablissement_id AND e.id = t.eleve_id
                AND t.clos_le IS NULL AND e.date_sortie IS NOT NULL AND e.date_sortie <= $2",
        )
        .bind(etab).bind(jour).execute(&mut *tx).await.map_err(ecriture)?.rows_affected() as usize;
        tx.commit().await.map_err(db)?;
        let mut n = cars;
        for id in inscriptions {
            self.retirer_interne(
                etab,
                None,
                id,
                &RetirerBody {
                    motif: "etablissement".to_string(),
                },
            )
            .await?;
            n += 1;
        }
        Ok(n)
    }

    pub async fn activites_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ActiviteDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneActivite> = sqlx::query_as(&format!("SELECT {COLS_ACTIVITE} FROM ent_per_activite WHERE etablissement_id = $1 ORDER BY du DESC, code"))
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        let mut out = Vec::new();
        for a in l {
            out.push(dto_activite_tx(&mut tx, etab, a).await?);
        }
        Ok(out)
    }

    /// `ouverte` (depuis `brouillon`), `close` (depuis `ouverte`) ou `annulee` (depuis tout état non annulé).
    pub async fn changer_etat_activite_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        etat: &str,
    ) -> Result<ActiviteDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activite_tx(&mut tx, etab, id, true).await?;
        let permis = matches!(
            (a.etat.as_str(), etat),
            ("brouillon", "ouverte")
                | ("ouverte", "close")
                | ("brouillon" | "ouverte" | "close", "annulee")
        );
        if !permis {
            return Err(conflit(
                "Changement d'état impossible depuis l'état actuel.",
            ));
        }
        sqlx::query(
            "UPDATE ent_per_activite SET etat = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(etat)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if etat == "annulee" {
            solder_activite_annulee_tx(&mut tx, etab, &a).await?;
        }
        journal_tx(
            &mut tx,
            etab,
            None,
            "activite_etat",
            "État d'activité changé",
            json!({ "activite_id": id, "etat": etat }),
            actor,
        )
        .await?;
        let a = activite_tx(&mut tx, etab, id, false).await?;
        let dto = dto_activite_tx(&mut tx, etab, a).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    // ---- Inscriptions ---------------------------------------------------------------------------------------------

    pub async fn inscrire_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        activite_id: Uuid,
        b: &InscrireBody,
    ) -> Result<InscriptionDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        self.inscrire_interne(etab, actor, activite_id, b).await
    }

    /// Cœur de l'inscription, sans contrôle de droit : l'appelant (personnel ou responsable légal) a déjà vérifié.
    pub(crate) async fn inscrire_interne(
        &self,
        etab: Uuid,
        actor: Uuid,
        activite_id: Uuid,
        b: &InscrireBody,
    ) -> Result<InscriptionDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        verifier_autorisation(b.autorisee_le, b.autorisation_source.as_deref(), jour)?;
        let a = activite_tx(&mut tx, etab, activite_id, true).await?;
        if a.etat != "ouverte" {
            return Err(conflit(
                "Les inscriptions ne sont pas ouvertes pour cette activité.",
            ));
        }
        eleve_existe_tx(&mut tx, etab, b.eleve_id).await?;
        atelier_exiger_tx(
            &mut tx,
            etab,
            CibleAtelier::Activite(activite_id),
            b.eleve_id,
            jour,
        )
        .await?;
        if let Some(c) = crate::periscolaire_regles::critere_manquant_tx(
            &mut tx,
            etab,
            activite_id,
            b.eleve_id,
            jour.max(a.du),
        )
        .await?
        {
            return Err(conflit(crate::periscolaire_regles::message_critere(c)));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_per_inscription (id, etablissement_id, activite_id, eleve_id, etat, autorisee_le, autorisation_source, demande_par)
             VALUES ($1, $2, $3, $4, 'attente_autorisation', $5, $6, $7)",
        )
        .bind(id).bind(etab).bind(activite_id).bind(b.eleve_id).bind(b.autorisee_le).bind(&b.autorisation_source).bind(actor)
        .execute(&mut *tx).await
        .map_err(|e| {
            if matches!(&e, sqlx::Error::Database(d) if d.is_unique_violation()) { conflit("Cet élève est déjà inscrit ou en attente.") } else { ecriture(e) }
        })?;
        if b.autorisee_le.is_some() {
            placer_tx(self, &mut tx, etab, &a, id, b.eleve_id).await?;
        }
        let l = inscription_tx(&mut tx, etab, id).await?;
        let payload = json!({ "inscription_id": id, "activite_id": activite_id, "etat": l.etat });
        journal_tx(
            &mut tx,
            etab,
            Some(b.eleve_id),
            "activite_inscription",
            "Inscription à une activité",
            payload.clone(),
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::ACTIVITE_INSCRIPTION,
            AggregateKind::Eleve,
            b.eleve_id,
            Some(b.eleve_id),
            payload,
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(l.dto(Vec::new()))
    }

    /// L'autorisation arrive après la demande : la place est alors attribuée (ou la liste d'attente rejointe).
    pub async fn autoriser_inscription_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &AutoriserBody,
    ) -> Result<InscriptionDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        self.autoriser_interne(etab, actor, id, b).await
    }

    /// Cœur de l'autorisation, sans contrôle de droit (voir `inscrire_interne`).
    pub(crate) async fn autoriser_interne(
        &self,
        etab: Uuid,
        actor: Uuid,
        id: Uuid,
        b: &AutoriserBody,
    ) -> Result<InscriptionDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        verifier_autorisation(Some(b.autorisee_le), Some(&b.autorisation_source), jour)?;
        let l = inscription_tx(&mut tx, etab, id).await?;
        if l.etat != "attente_autorisation" {
            return Err(conflit("Cette inscription n'attend pas d'autorisation."));
        }
        let a = activite_tx(&mut tx, etab, l.activite_id, true).await?;
        if a.etat != "ouverte" {
            return Err(conflit(
                "Les inscriptions ne sont pas ouvertes pour cette activité.",
            ));
        }
        atelier_exiger_tx(
            &mut tx,
            etab,
            CibleAtelier::Activite(l.activite_id),
            l.eleve_id,
            jour,
        )
        .await?;
        sqlx::query("UPDATE ent_per_inscription SET autorisee_le = $3, autorisation_source = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(b.autorisee_le).bind(&b.autorisation_source).execute(&mut *tx).await.map_err(ecriture)?;
        placer_tx(self, &mut tx, etab, &a, id, l.eleve_id).await?;
        let l = inscription_tx(&mut tx, etab, id).await?;
        let payload = json!({ "inscription_id": id, "activite_id": l.activite_id, "etat": l.etat });
        journal_tx(
            &mut tx,
            etab,
            Some(l.eleve_id),
            "activite_autorisation",
            "Autorisation reçue",
            payload.clone(),
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::ACTIVITE_INSCRIPTION,
            AggregateKind::Eleve,
            l.eleve_id,
            Some(l.eleve_id),
            payload,
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(l.dto(Vec::new()))
    }

    /// Retire une inscription ; si elle occupait une place, le premier de la liste d'attente monte (R-PS2).
    pub async fn retirer_inscription_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &RetirerBody,
    ) -> Result<InscriptionDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        self.retirer_interne(etab, actor, id, b).await
    }

    /// Cœur du retrait, sans contrôle de droit (voir `inscrire_interne`).
    pub(crate) async fn retirer_interne(
        &self,
        etab: Uuid,
        actor: impl Into<Option<Uuid>>,
        id: Uuid,
        b: &RetirerBody,
    ) -> Result<InscriptionDto, EntDbError> {
        if !MOTIFS_RETRAIT.contains(&b.motif.as_str()) {
            return Err(invalide("Motif de retrait inconnu."));
        }
        let actor: Option<Uuid> = actor.into();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l0 = inscription_tx(&mut tx, etab, id).await?;
        let a = activite_tx(&mut tx, etab, l0.activite_id, true).await?;
        let l = inscription_tx(&mut tx, etab, id).await?;
        if l.etat == "retire" {
            return Err(conflit("Cette inscription est déjà retirée."));
        }
        let occupait = l.etat == "inscrit";
        sqlx::query(
            "UPDATE ent_per_inscription SET etat = 'retire', rang_attente = NULL, retire_motif = $3, retire_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab).bind(id).bind(&b.motif).execute(&mut *tx).await.map_err(ecriture)?;
        sqlx::query("UPDATE ent_per_a_facturer SET annule_le = now() WHERE etablissement_id = $1 AND inscription_id = $2 AND consomme_le IS NULL AND annule_le IS NULL")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(ecriture)?;
        let mut promues = Vec::new();
        if occupait && a.etat == "ouverte" {
            let file: Vec<(Uuid, Uuid)> = sqlx::query_as(
                "SELECT id, eleve_id FROM ent_per_inscription WHERE etablissement_id = $1 AND activite_id = $2 AND etat = 'attente'
                  ORDER BY rang_attente, created_at, id",
            )
            .bind(etab).bind(a.id).fetch_all(&mut *tx).await.map_err(db)?;
            let jour = aujourdhui_tx(&mut tx, etab).await?;
            // Le premier de la liste dont le dossier et l'accord tiennent encore : un dossier d'atelier à travaux
            // réglementés incomplet (R-PBA25) garde son rang, un accord retiré laisse la place au suivant.
            for (sid, seleve) in file {
                if !atelier_manques_tx(&mut tx, etab, CibleAtelier::Activite(a.id), seleve, jour)
                    .await?
                    .is_empty()
                {
                    continue;
                }
                match placer_tx(self, &mut tx, etab, &a, sid, seleve)
                    .await?
                    .as_str()
                {
                    "inscrit" => {}
                    "attente_autorisation" => continue,
                    _ => break,
                }
                let payload = json!({ "inscription_id": sid, "activite_id": a.id, "etat": "inscrit", "promue": true });
                journal_tx(
                    &mut tx,
                    etab,
                    Some(seleve),
                    "activite_promue",
                    "Place attribuée depuis la liste d'attente",
                    payload.clone(),
                    actor,
                )
                .await?;
                publier_tx(
                    &mut tx,
                    etab,
                    types::ACTIVITE_INSCRIPTION,
                    AggregateKind::Eleve,
                    seleve,
                    Some(seleve),
                    payload,
                    actor,
                )
                .await?;
                crate::periscolaire_suites::prevenir_familles_tx(
                    &mut tx,
                    etab,
                    &[seleve],
                    sid,
                    "periscolaire.place_attribuee",
                    "Une place s'est libérée",
                    &format!(
                        "Votre enfant est inscrit à l'activité « {} » : une place s'est libérée.",
                        a.libelle
                    ),
                )
                .await?;
                promues.push(sid);
                break;
            }
        }
        let payload = json!({ "inscription_id": id, "activite_id": a.id, "etat": "retire", "motif": b.motif });
        journal_tx(
            &mut tx,
            etab,
            Some(l.eleve_id),
            "activite_retrait",
            "Inscription retirée",
            payload.clone(),
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::ACTIVITE_INSCRIPTION,
            AggregateKind::Eleve,
            l.eleve_id,
            Some(l.eleve_id),
            payload,
            actor,
        )
        .await?;
        let l = inscription_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(l.dto(promues))
    }

    pub async fn inscriptions_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        activite_id: Uuid,
    ) -> Result<Vec<InscriptionDto>, EntDbError> {
        self.exiger_lecture_activite(etab, actor, role, activite_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        activite_tx(&mut tx, etab, activite_id, false).await?;
        let l: Vec<LigneInscription> = sqlx::query_as(&format!(
            "SELECT {COLS_INSCRIPTION} FROM ent_per_inscription WHERE etablissement_id = $1 AND activite_id = $2 AND etat <> 'retire'
              ORDER BY etat, rang_attente, created_at, id"
        ))
        .bind(etab).bind(activite_id).fetch_all(&mut *tx).await.map_err(db)?;
        let noms = libelles_eleves_tx(
            &mut tx,
            etab,
            &l.iter().map(|x| x.eleve_id).collect::<Vec<_>>(),
        )
        .await?;
        Ok(l.iter()
            .map(|x| InscriptionDto {
                eleve_libelle: noms.get(&x.eleve_id).cloned().unwrap_or_default(),
                ..x.dto(Vec::new())
            })
            .collect())
    }

    /// Lignes à facturer en attente (le socle 24 les consomme).
    pub async fn lignes_a_facturer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<LigneAFacturerDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, Uuid, Uuid, i32, bool)> = sqlx::query_as(
            "SELECT id, inscription_id, activite_id, eleve_id, montant_centimes, consomme_le IS NOT NULL FROM ent_per_a_facturer
              WHERE etablissement_id = $1 AND annule_le IS NULL ORDER BY cree_le, id",
        )
        .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, inscription_id, activite_id, eleve_id, montant_centimes, consommee)| {
                    LigneAFacturerDto {
                        id,
                        inscription_id,
                        activite_id,
                        eleve_id,
                        montant_centimes,
                        consommee,
                    }
                },
            )
            .collect())
    }

    // ---- Séances et appel -------------------------------------------------------------------------------------------

    pub async fn generer_seances_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        activite_id: Uuid,
        b: &GenererSeancesBody,
    ) -> Result<Vec<SeanceDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        if b.au < b.du || (b.au - b.du).num_days() > PERIODE_MAX_JOURS {
            return Err(invalide("Période invalide (au plus 400 jours)."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activite_tx(&mut tx, etab, activite_id, true).await?;
        if a.etat == "annulee" {
            return Err(conflit("Cette activité est annulée."));
        }
        let (debut, fin) = (b.du.max(a.du), b.au.min(a.au));
        let fermes: Vec<(NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT debut, fin FROM ent_periode_vacances WHERE etablissement_id = $1 AND debut <= $3 AND fin >= $2",
        )
        .bind(etab).bind(debut).bind(fin).fetch_all(&mut *tx).await.map_err(db)?;
        let mut j = debut;
        while j <= fin {
            let wd = j.weekday().number_from_monday() as i16;
            if a.jours.contains(&wd) && !fermes.iter().any(|(d, f)| *d <= j && j <= *f) {
                sqlx::query("INSERT INTO ent_per_seance (id, etablissement_id, activite_id, jour) VALUES ($1, $2, $3, $4) ON CONFLICT DO NOTHING")
                    .bind(Uuid::new_v4()).bind(etab).bind(activite_id).bind(j).execute(&mut *tx).await.map_err(ecriture)?;
            }
            j += Duration::days(1);
        }
        journal_tx(
            &mut tx,
            etab,
            None,
            "activite_seances_generees",
            "Séances générées",
            json!({ "activite_id": activite_id, "du": debut, "au": fin }),
            actor,
        )
        .await?;
        let s = seances_tx(&mut tx, etab, activite_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(s)
    }

    pub async fn seances_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        activite_id: Uuid,
    ) -> Result<Vec<SeanceDto>, EntDbError> {
        self.exiger_lecture_activite(etab, actor, role, activite_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        activite_tx(&mut tx, etab, activite_id, false).await?;
        seances_tx(&mut tx, etab, activite_id).await
    }

    /// Lire les inscrits et les séances : droit de lecture, ou responsable / suppléant de l'activité (R-PS11).
    pub(crate) async fn exiger_lecture_activite(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        activite_id: Uuid,
    ) -> Result<(), EntDbError> {
        {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let jour = aujourdhui_tx(&mut tx, etab).await?;
            if let Some(agent) = agent_du_compte_tx(&mut tx, etab, actor, jour)
                .await?
                .map(|x| x.agent_id)
            {
                let sien: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM ent_per_activite WHERE etablissement_id = $1 AND id = $2 AND responsable_agent_id = $3)
                         OR EXISTS (SELECT 1 FROM ent_per_seance WHERE etablissement_id = $1 AND activite_id = $2 AND (suppleant_agent_id = $3 OR $3 = ANY(renfort_agent_ids)) AND jour >= $4)",
                )
                .bind(etab).bind(activite_id).bind(agent).bind(jour).fetch_one(&mut *tx).await.map_err(db)?;
                if sien {
                    return Ok(());
                }
            }
        }
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireLire)
            .await
    }

    /// Le responsable désigné de l'activité, ou un droit de gestion.
    pub(crate) async fn exiger_responsable_ou_gestion(
        &self,
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        a: &LigneActivite,
        seance: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        let jour = aujourdhui_tx(tx, etab).await?;
        let propre = agent_du_compte_tx(tx, etab, actor, jour)
            .await?
            .map(|x| x.agent_id);
        if propre.is_some() && propre == a.responsable_agent_id {
            return Ok(());
        }
        if let (Some(p), Some(s)) = (propre, seance) {
            let suppleant: Option<Uuid> = sqlx::query_scalar("SELECT suppleant_agent_id FROM ent_per_seance WHERE etablissement_id = $1 AND id = $2")
                .bind(etab).bind(s).fetch_optional(&mut **tx).await.map_err(db)?.flatten();
            if suppleant == Some(p) {
                return Ok(());
            }
        }
        if let (Some(p), Some(s)) = (propre, seance) {
            let renfort: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_per_seance WHERE etablissement_id = $1 AND id = $2 AND $3 = ANY(renfort_agent_ids))")
                .bind(etab).bind(s).bind(p).fetch_one(&mut **tx).await.map_err(db)?;
            if renfort {
                return Ok(());
            }
        }
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer)
            .await
    }

    pub async fn annuler_seance_activite_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        seance_id: Uuid,
        b: &AnnulerSeanceBody,
    ) -> Result<SeanceDto, EntDbError> {
        if !MOTIFS_SEANCE.contains(&b.motif.as_str()) {
            return Err(invalide("Motif d'annulation inconnu."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (activite_id, etat): (Uuid, String) = sqlx::query_as("SELECT activite_id, etat FROM ent_per_seance WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab).bind(seance_id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        let a = activite_tx(&mut tx, etab, activite_id, false).await?;
        self.exiger_responsable_ou_gestion(&mut tx, etab, actor, role, &a, Some(seance_id))
            .await?;
        if etat != "prevue" {
            return Err(conflit("Seule une séance prévue s'annule."));
        }
        sqlx::query("UPDATE ent_per_seance SET etat = 'annulee', annulation_motif = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(seance_id).bind(&b.motif).execute(&mut *tx).await.map_err(ecriture)?;
        let payload =
            json!({ "seance_id": seance_id, "activite_id": activite_id, "motif": b.motif });
        journal_tx(
            &mut tx,
            etab,
            None,
            "activite_seance_annulee",
            "Séance annulée",
            payload.clone(),
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::ACTIVITE_SEANCE_ANNULEE,
            AggregateKind::Periscolaire,
            activite_id,
            None,
            payload,
            actor,
        )
        .await?;
        let inscrits: Vec<(Uuid,)> = sqlx::query_as("SELECT eleve_id FROM ent_per_inscription WHERE etablissement_id = $1 AND activite_id = $2 AND etat = 'inscrit'")
            .bind(etab).bind(activite_id).fetch_all(&mut *tx).await.map_err(db)?;
        let (jour_annule,): (NaiveDate,) = sqlx::query_as(
            "SELECT jour FROM ent_per_seance WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(seance_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        crate::periscolaire_suites::prevenir_familles_tx(
            &mut tx,
            etab,
            &inscrits.iter().map(|x| x.0).collect::<Vec<_>>(),
            seance_id,
            "periscolaire.seance_annulee",
            "Séance annulée",
            &format!(
                "La séance de « {} » du {} est annulée.",
                a.libelle,
                jour_annule.format("%d/%m/%Y")
            ),
        )
        .await?;
        let s = seance_dto_tx(&mut tx, etab, seance_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(s)
    }

    /// PSC-103 : l'appel. Les inscrits non cités sont `absent` ; un élève non inscrit est refusé. Rejouable (correction).
    pub async fn faire_appel_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        seance_id: Uuid,
        b: &AppelBody,
    ) -> Result<SeanceAppelDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (activite_id, etat, jour_seance): (Uuid, String, NaiveDate) =
            sqlx::query_as("SELECT activite_id, etat, jour FROM ent_per_seance WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab).bind(seance_id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        let a = activite_tx(&mut tx, etab, activite_id, false).await?;
        self.exiger_responsable_ou_gestion(&mut tx, etab, actor, role, &a, Some(seance_id))
            .await?;
        if etat == "annulee" {
            return Err(conflit("Cette séance est annulée."));
        }
        let (ouvert,): (bool,) = sqlx::query_as("SELECT appel_id IS NOT NULL FROM ent_per_seance WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(seance_id).fetch_one(&mut *tx).await.map_err(db)?;
        if ouvert {
            return Err(conflit(
                "L'appel de cette séance se fait dans l'assiduité (socle 12).",
            ));
        }
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        if jour_seance > jour {
            return Err(conflit("L'appel d'une séance à venir n'est pas possible."));
        }
        let inscrits: Vec<(Uuid,)> = sqlx::query_as("SELECT eleve_id FROM ent_per_inscription WHERE etablissement_id = $1 AND activite_id = $2 AND etat = 'inscrit'")
            .bind(etab).bind(activite_id).fetch_all(&mut *tx).await.map_err(db)?;
        let inscrits: std::collections::HashSet<Uuid> =
            inscrits.into_iter().map(|(e,)| e).collect();
        // Liste proposée (grille du jour et exceptions) : elle seule est `absent` par défaut.
        let attendus: std::collections::HashSet<Uuid> =
            crate::periscolaire_soir::attendus_tx(&mut tx, etab, seance_id)
                .await?
                .into_iter()
                .map(|x| x.eleve_id)
                .collect();
        let mut statuts: HashMap<Uuid, &str> = HashMap::new();
        for p in &b.presences {
            if !["present", "absent", "excuse"].contains(&p.statut.as_str()) {
                return Err(invalide("Statut de présence inconnu."));
            }
            if !inscrits.contains(&p.eleve_id) && !attendus.contains(&p.eleve_id) {
                return Err(invalide(
                    "Un élève de l'appel n'est pas inscrit à l'activité.",
                ));
            }
            if statuts.insert(p.eleve_id, &p.statut).is_some() {
                return Err(invalide("Un élève ne figure qu'une fois dans l'appel."));
            }
        }
        // R-PS34 : l'effectif présent ne dépasse pas l'encadrement, sauf dérogation motivée.
        let presents: Vec<Uuid> = statuts
            .iter()
            .filter(|(_, s)| **s == "present")
            .map(|(e, _)| *e)
            .collect();
        crate::periscolaire_encadrement::exiger_encadrement_tx(&mut tx, etab, seance_id, &presents)
            .await?;
        for e in attendus
            .iter()
            .chain(statuts.keys().filter(|e| !attendus.contains(*e)))
        {
            let st = statuts.get(e).copied().unwrap_or("absent");
            sqlx::query(
                "INSERT INTO ent_per_presence (id, etablissement_id, seance_id, eleve_id, statut, saisi_par) VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (etablissement_id, seance_id, eleve_id) DO UPDATE SET statut = EXCLUDED.statut, saisi_par = EXCLUDED.saisi_par, saisi_le = now()",
            )
            .bind(Uuid::new_v4()).bind(etab).bind(seance_id).bind(e).bind(st).bind(actor)
            .execute(&mut *tx).await.map_err(ecriture)?;
        }
        if etat == "prevue" {
            sqlx::query("UPDATE ent_per_seance SET etat = 'tenue', appel_par = $3, appel_le = now() WHERE etablissement_id = $1 AND id = $2")
                .bind(etab).bind(seance_id).bind(actor).execute(&mut *tx).await.map_err(ecriture)?;
        }
        let absents = attendus
            .iter()
            .filter(|e| statuts.get(*e).copied().unwrap_or("absent") == "absent")
            .count();
        let payload = json!({ "seance_id": seance_id, "activite_id": activite_id, "presents": statuts.values().filter(|s| **s == "present").count(), "absents": absents });
        journal_tx(
            &mut tx,
            etab,
            None,
            "activite_appel",
            "Appel d'une activité",
            payload.clone(),
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::ACTIVITE_APPEL_CLOTURE,
            AggregateKind::Periscolaire,
            activite_id,
            None,
            payload,
            actor,
        )
        .await?;
        let out = appel_tx(&mut tx, etab, seance_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    pub async fn lire_appel_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        seance_id: Uuid,
    ) -> Result<SeanceAppelDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (activite_id,): (Uuid,) = sqlx::query_as(
            "SELECT activite_id FROM ent_per_seance WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(seance_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let a = activite_tx(&mut tx, etab, activite_id, false).await?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let propre = agent_du_compte_tx(&mut tx, etab, actor, jour)
            .await?
            .map(|x| x.agent_id);
        self.exiger_responsable_ou_gestion(&mut tx, etab, actor, role, &a, Some(seance_id))
            .await?;
        let _ = propre;
        appel_tx(&mut tx, etab, seance_id).await
    }

    // ---- Transports -------------------------------------------------------------------------------------------------

    pub async fn creer_ligne_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerLigneBody,
    ) -> Result<LigneDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportGerer)
            .await?;
        let libelle = b.libelle.trim();
        if !code_valide(&b.code)
            || libelle.is_empty()
            || libelle.chars().count() > 100
            || !ORGANISATEURS.contains(&b.organisateur.as_str())
            || b.arrets.len() < 2
            || b.arrets.len() > 200
        {
            return Err(invalide(
                "Ligne invalide (code, libellé, organisateur, au moins deux arrêts).",
            ));
        }
        let mut ordres = std::collections::HashSet::new();
        if b.arrets.iter().any(|x| {
            !(1..=200).contains(&x.ordre)
                || !ordres.insert(x.ordre)
                || x.libelle.trim().is_empty()
                || x.libelle.chars().count() > 100
        }) {
            return Err(invalide(
                "Arrêts invalides (ordre unique, libellé de 100 caractères au plus).",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_transport_ligne (id, etablissement_id, code, libelle, organisateur, cree_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(id).bind(etab).bind(&b.code).bind(libelle).bind(&b.organisateur).bind(actor)
            .execute(&mut *tx).await
            .map_err(|e| {
                if matches!(&e, sqlx::Error::Database(d) if d.is_unique_violation()) { conflit("Une ligne porte déjà ce code.") } else { ecriture(e) }
            })?;
        for x in &b.arrets {
            sqlx::query("INSERT INTO ent_transport_arret (id, etablissement_id, ligne_id, ordre, libelle, heure_matin, heure_soir) VALUES ($1, $2, $3, $4, $5, $6, $7)")
                .bind(Uuid::new_v4()).bind(etab).bind(id).bind(x.ordre).bind(x.libelle.trim()).bind(x.heure_matin).bind(x.heure_soir)
                .execute(&mut *tx).await.map_err(ecriture)?;
        }
        journal_tx(
            &mut tx,
            etab,
            None,
            "transport_ligne_creee",
            "Ligne de transport créée",
            json!({ "ligne_id": id, "code": b.code }),
            actor,
        )
        .await?;
        let l = ligne_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    pub async fn lignes_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<LigneDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_transport_ligne WHERE etablissement_id = $1 ORDER BY code",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (id,) in ids {
            out.push(ligne_tx(&mut tx, etab, id).await?);
        }
        Ok(out)
    }

    pub async fn abonner_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        ligne_id: Uuid,
        b: &AbonnerBody,
    ) -> Result<AbonnementDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let d = abonner_tx(
            &mut tx,
            etab,
            ligne_id,
            b.eleve_id,
            b.arret_montee_id,
            b.arret_descente_id,
            b.jours.clone(),
            b.du,
            b.au,
            "saisie",
            actor,
            jour,
        )
        .await?;
        let payload = json!({ "abonnement_id": d.id, "ligne_id": ligne_id });
        journal_tx(
            &mut tx,
            etab,
            Some(b.eleve_id),
            "transport_abonnement_cree",
            "Abonnement créé",
            payload.clone(),
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::TRANSPORT_ABONNEMENT_CREE,
            AggregateKind::Eleve,
            b.eleve_id,
            Some(b.eleve_id),
            payload,
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Clôt un abonnement à une date (jamais de suppression).
    pub async fn clore_abonnement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        au: NaiveDate,
    ) -> Result<AbonnementDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, du, clos): (Uuid, NaiveDate, Option<chrono::DateTime<chrono::Utc>>) =
            sqlx::query_as("SELECT eleve_id, du, clos_le FROM ent_transport_abonnement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if clos.is_some() {
            return Err(conflit("Cet abonnement est déjà clos."));
        }
        if au < du {
            return Err(invalide("La fin précède le début."));
        }
        sqlx::query("UPDATE ent_transport_abonnement SET au = $3, clos_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(au).execute(&mut *tx).await.map_err(ecriture)?;
        let payload = json!({ "abonnement_id": id, "au": au });
        journal_tx(
            &mut tx,
            etab,
            Some(eleve),
            "transport_abonnement_clos",
            "Abonnement clos",
            payload.clone(),
            actor,
        )
        .await?;
        publier_tx(
            &mut tx,
            etab,
            types::TRANSPORT_ABONNEMENT_CLOS,
            AggregateKind::Eleve,
            eleve,
            Some(eleve),
            payload,
            actor,
        )
        .await?;
        let d = abonnement_dto_tx(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// R-PS10 : import avec aperçu ; chaque ligne est acceptée ou refusée avec un motif codé.
    pub async fn importer_abonnements_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ImporterBody,
    ) -> Result<ResultatImportDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportGerer)
            .await?;
        if b.lignes.is_empty() || b.lignes.len() > 5000 {
            return Err(invalide("Import vide ou trop gros (5 000 lignes au plus)."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let mut res = Vec::new();
        for (i, l) in b.lignes.iter().enumerate() {
            // Un point de sauvegarde par ligne : un refus n'abîme pas les lignes déjà acceptées.
            sqlx::query("SAVEPOINT ligne_import")
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            let refus = import_ligne_tx(&mut tx, etab, l, actor, jour).await?;
            if refus.is_some() {
                sqlx::query("ROLLBACK TO SAVEPOINT ligne_import")
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
            sqlx::query("RELEASE SAVEPOINT ligne_import")
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            res.push(ResultatImportLigneDto {
                rang: (i + 1) as i32,
                acceptee: refus.is_none(),
                refus: refus.map(String::from),
            });
        }
        let acceptees = res.iter().filter(|r| r.acceptee).count() as i32;
        let out = ResultatImportDto {
            applique: !b.apercu,
            acceptees,
            refusees: res.len() as i32 - acceptees,
            lignes: res,
        };
        if !b.apercu {
            let payload = json!({ "acceptees": out.acceptees, "refusees": out.refusees });
            journal_tx(
                &mut tx,
                etab,
                None,
                "transport_import",
                "Import d'abonnements",
                payload.clone(),
                actor,
            )
            .await?;
            publier_tx(
                &mut tx,
                etab,
                types::TRANSPORT_IMPORT_APPLIQUE,
                AggregateKind::Transport,
                Uuid::new_v4(),
                None,
                payload,
                actor,
            )
            .await?;
        }
        // L'aperçu rejoue tout (les lignes se voient entre elles) puis annule l'ensemble : rien n'est écrit.
        if b.apercu {
            tx.rollback().await.map_err(db)?;
        } else {
            tx.commit().await.map_err(db)?;
        }
        Ok(out)
    }

    /// PSC-203 : qui monte à un arrêt (ou sur toute la ligne) un jour donné.
    pub async fn qui_monte_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        ligne_id: Uuid,
        jour: NaiveDate,
        arret_id: Option<Uuid>,
    ) -> Result<Vec<MonteeDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportLire)
            .await?;
        let wd = jour.weekday().number_from_monday() as i16;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, Uuid, Uuid)> = sqlx::query_as(
            "SELECT eleve_id, id, arret_montee_id, arret_descente_id FROM ent_transport_abonnement
              WHERE etablissement_id = $1 AND ligne_id = $2 AND du <= $3 AND (au IS NULL OR au >= $3)
                AND $4 = ANY(jours) AND ($5::uuid IS NULL OR arret_montee_id = $5) ORDER BY id",
        )
        .bind(etab).bind(ligne_id).bind(jour).bind(wd).bind(arret_id).fetch_all(&mut *tx).await.map_err(db)?;
        let noms =
            libelles_eleves_tx(&mut tx, etab, &l.iter().map(|x| x.0).collect::<Vec<_>>()).await?;
        Ok(l.into_iter()
            .map(
                |(eleve_id, abonnement_id, arret_montee_id, arret_descente_id)| MonteeDto {
                    eleve_libelle: noms.get(&eleve_id).cloned().unwrap_or_default(),
                    eleve_id,
                    abonnement_id,
                    arret_montee_id,
                    arret_descente_id,
                },
            )
            .collect())
    }
}

/// Annulation d'une activité : les familles des inscrits sont prévenues, les lignes non facturées sont annulées,
/// les séances à venir annulées et les inscriptions en cours closes (`fin_activite`). Les lignes déjà facturées
/// restent (un avoir se fait côté finances).
async fn solder_activite_annulee_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    a: &LigneActivite,
) -> Result<(), EntDbError> {
    let inscrits: Vec<(Uuid,)> = sqlx::query_as("SELECT eleve_id FROM ent_per_inscription WHERE etablissement_id = $1 AND activite_id = $2 AND etat <> 'retire'")
        .bind(etab).bind(a.id).fetch_all(&mut *conn).await.map_err(db)?;
    crate::periscolaire_suites::prevenir_familles_tx(
        &mut *conn,
        etab,
        &inscrits.iter().map(|x| x.0).collect::<Vec<_>>(),
        a.id,
        "periscolaire.activite_annulee",
        "Activité annulée",
        &format!("L'activité « {} » est annulée.", a.libelle),
    )
    .await?;
    sqlx::query("UPDATE ent_per_a_facturer SET annule_le = now() WHERE etablissement_id = $1 AND activite_id = $2 AND consomme_le IS NULL AND annule_le IS NULL")
        .bind(etab).bind(a.id).execute(&mut *conn).await.map_err(ecriture)?;
    let jour = aujourdhui_tx(&mut *conn, etab).await?;
    sqlx::query("UPDATE ent_per_seance SET etat = 'annulee', annulation_motif = 'autre' WHERE etablissement_id = $1 AND activite_id = $2 AND etat = 'prevue' AND jour >= $3")
        .bind(etab).bind(a.id).bind(jour).execute(&mut *conn).await.map_err(ecriture)?;
    sqlx::query("UPDATE ent_per_inscription SET etat = 'retire', rang_attente = NULL, retire_motif = 'fin_activite', retire_le = now() WHERE etablissement_id = $1 AND activite_id = $2 AND etat <> 'retire'")
        .bind(etab).bind(a.id).execute(&mut *conn).await.map_err(ecriture)?;
    Ok(())
}

/// « Prénom Nom » des élèves d'une liste (le cloisonnement est celui de la transaction).
pub(crate) async fn libelles_eleves_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, String>, EntDbError> {
    if ids.is_empty() {
        return Ok(HashMap::new());
    }
    let l: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT id, btrim(coalesce(prenom, '') || ' ' || coalesce(nom, '')) FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)",
    )
    .bind(etab).bind(ids).fetch_all(conn).await.map_err(db)?;
    Ok(l.into_iter().collect())
}

pub(crate) async fn seance_dto_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<SeanceDto, EntDbError> {
    let (id, activite_id, jour, etat, motif, suppleant): (Uuid, Uuid, NaiveDate, String, Option<String>, Option<Uuid>) =
        sqlx::query_as("SELECT id, activite_id, jour, etat, annulation_motif, suppleant_agent_id FROM ent_per_seance WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).fetch_one(conn).await.map_err(db)?;
    Ok(SeanceDto {
        id,
        activite_id,
        jour,
        etat,
        annulation_motif: motif,
        suppleant_agent_id: suppleant,
    })
}

async fn seances_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    activite: Uuid,
) -> Result<Vec<SeanceDto>, EntDbError> {
    let l: Vec<(Uuid, Uuid, NaiveDate, String, Option<String>, Option<Uuid>)> = sqlx::query_as(
        "SELECT id, activite_id, jour, etat, annulation_motif, suppleant_agent_id FROM ent_per_seance WHERE etablissement_id = $1 AND activite_id = $2 ORDER BY jour",
    )
    .bind(etab).bind(activite).fetch_all(conn).await.map_err(db)?;
    Ok(l.into_iter()
        .map(
            |(id, activite_id, jour, etat, annulation_motif, suppleant_agent_id)| SeanceDto {
                id,
                activite_id,
                jour,
                etat,
                annulation_motif,
                suppleant_agent_id,
            },
        )
        .collect())
}

async fn appel_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    seance: Uuid,
) -> Result<SeanceAppelDto, EntDbError> {
    let s = seance_dto_tx(&mut *conn, etab, seance).await?;
    let p: Vec<(Uuid, String)> = sqlx::query_as("SELECT eleve_id, statut FROM ent_per_presence WHERE etablissement_id = $1 AND seance_id = $2 ORDER BY eleve_id")
        .bind(etab).bind(seance).fetch_all(&mut *conn).await.map_err(db)?;
    let noms =
        libelles_eleves_tx(conn, etab, &p.iter().map(|(e, _)| *e).collect::<Vec<_>>()).await?;
    Ok(SeanceAppelDto {
        seance: s,
        presences: p
            .into_iter()
            .map(|(eleve_id, statut)| PresenceDto {
                eleve_libelle: noms.get(&eleve_id).cloned().unwrap_or_default(),
                eleve_id,
                statut,
            })
            .collect(),
    })
}

async fn ligne_tx(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<LigneDto, EntDbError> {
    let (code, libelle, organisateur, ferme_le): (String, String, String, Option<NaiveDate>) =
        sqlx::query_as("SELECT code, libelle, organisateur, ferme_le FROM ent_transport_ligne WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).fetch_optional(&mut *conn).await.map_err(db)?.ok_or_else(introuvable)?;
    let arrets: Vec<(Uuid, i16, String, Option<chrono::NaiveTime>, Option<chrono::NaiveTime>)> = sqlx::query_as(
        "SELECT id, ordre, libelle, heure_matin, heure_soir FROM ent_transport_arret WHERE etablissement_id = $1 AND ligne_id = $2 ORDER BY ordre",
    )
    .bind(etab).bind(id).fetch_all(&mut *conn).await.map_err(db)?;
    let aujourdhui = aujourdhui_tx(&mut *conn, etab).await?;
    let (abonnes,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_transport_abonnement WHERE etablissement_id = $1 AND ligne_id = $2 AND (au IS NULL OR au >= $3)")
        .bind(etab).bind(id).bind(aujourdhui).fetch_one(conn).await.map_err(db)?;
    Ok(LigneDto {
        id,
        code,
        libelle,
        organisateur,
        ferme_le,
        abonnes,
        arrets: arrets
            .into_iter()
            .map(|(id, ordre, libelle, heure_matin, heure_soir)| ArretDto {
                id,
                ordre,
                libelle,
                heure_matin,
                heure_soir,
            })
            .collect(),
    })
}

async fn abonnement_dto_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<AbonnementDto, EntDbError> {
    let r: (Uuid, Uuid, Uuid, Uuid, Vec<i16>, NaiveDate, Option<NaiveDate>, String) = sqlx::query_as(
        "SELECT ligne_id, eleve_id, arret_montee_id, arret_descente_id, jours, du, au, source FROM ent_transport_abonnement WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab).bind(id).fetch_one(conn).await.map_err(db)?;
    Ok(AbonnementDto {
        id,
        ligne_id: r.0,
        eleve_id: r.1,
        arret_montee_id: r.2,
        arret_descente_id: r.3,
        jours: r.4,
        du: r.5,
        au: r.6,
        source: r.7,
    })
}

#[allow(clippy::too_many_arguments)]
async fn abonner_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    ligne: Uuid,
    eleve: Uuid,
    montee: Uuid,
    descente: Uuid,
    jours: Option<Vec<i16>>,
    du: NaiveDate,
    au: Option<NaiveDate>,
    source: &str,
    actor: Uuid,
    jour: NaiveDate,
) -> Result<AbonnementDto, EntDbError> {
    if au.is_some_and(|a| a < du)
        || du < jour - Duration::days(366)
        || du > jour + Duration::days(366 * 2)
    {
        return Err(invalide("Dates d'abonnement invalides."));
    }
    let jours = match jours {
        Some(mut j) => {
            if !jours_valides(&j) {
                return Err(invalide("Jours invalides."));
            }
            j.sort_unstable();
            j
        }
        None => vec![1, 2, 3, 4, 5],
    };
    let l: Option<(Option<NaiveDate>,)> = sqlx::query_as(
        "SELECT ferme_le FROM ent_transport_ligne WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(ligne)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let (ferme,) = l.ok_or_else(introuvable)?;
    if ferme.is_some_and(|f| du >= f) {
        return Err(conflit("Cette ligne est fermée à cette date."));
    }
    eleve_existe_tx(&mut *conn, etab, eleve).await?;
    let arrets: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_transport_arret WHERE etablissement_id = $1 AND ligne_id = $2 AND id = ANY($3)")
        .bind(etab).bind(ligne).bind(vec![montee, descente]).fetch_all(&mut *conn).await.map_err(db)?;
    if arrets.len() != 2 {
        return Err(invalide(
            "Arrêt inconnu sur cette ligne (montée et descente distinctes).",
        ));
    }
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_transport_abonnement (id, etablissement_id, ligne_id, eleve_id, arret_montee_id, arret_descente_id, jours, du, au, source, cree_par)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
    )
    .bind(id).bind(etab).bind(ligne).bind(eleve).bind(montee).bind(descente).bind(&jours).bind(du).bind(au).bind(source).bind(actor)
    .execute(&mut *conn).await
    .map_err(|e| {
        if matches!(&e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23P01")) {
            conflit("Cet élève a déjà un abonnement actif sur cette ligne pour cette période.")
        } else {
            ecriture(e)
        }
    })?;
    abonnement_dto_tx(conn, etab, id).await
}

/// Renvoie le motif codé du refus, ou `None` si la ligne est acceptée (et écrite).
async fn import_ligne_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    l: &LigneImportBody,
    actor: Uuid,
    jour: NaiveDate,
) -> Result<Option<&'static str>, EntDbError> {
    if l.au.is_some_and(|a| a < l.du) {
        return Ok(Some("dates"));
    }
    let ligne: Option<(Uuid,)> = sqlx::query_as(
        "SELECT id FROM ent_transport_ligne WHERE etablissement_id = $1 AND code = $2",
    )
    .bind(etab)
    .bind(&l.ligne_code)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((ligne,)) = ligne else {
        return Ok(Some("ligne_inconnue"));
    };
    let eleve_ok: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2)",
    )
    .bind(etab)
    .bind(l.eleve_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if !eleve_ok {
        return Ok(Some("eleve_inconnu"));
    }
    let arrets: Vec<(i16, Uuid)> = sqlx::query_as("SELECT ordre, id FROM ent_transport_arret WHERE etablissement_id = $1 AND ligne_id = $2 AND ordre = ANY($3)")
        .bind(etab).bind(ligne).bind(vec![l.ordre_montee, l.ordre_descente]).fetch_all(&mut *conn).await.map_err(db)?;
    let trouve = |o: i16| arrets.iter().find(|(x, _)| *x == o).map(|(_, id)| *id);
    let (Some(m), Some(d)) = (trouve(l.ordre_montee), trouve(l.ordre_descente)) else {
        return Ok(Some("arret_inconnu"));
    };
    if m == d {
        return Ok(Some("arret_inconnu"));
    }
    match abonner_tx(
        conn,
        etab,
        ligne,
        l.eleve_id,
        m,
        d,
        l.jours.clone(),
        l.du,
        l.au,
        "import",
        actor,
        jour,
    )
    .await
    {
        Ok(_) => Ok(None),
        Err(EntDbError::Refus(crate::service::RefusMetier::Conflit, _)) => {
            Ok(Some("chevauchement"))
        }
        Err(EntDbError::Refus(crate::service::RefusMetier::Invalide, _)) => Ok(Some("dates")),
        Err(e) => Err(e),
    }
}
