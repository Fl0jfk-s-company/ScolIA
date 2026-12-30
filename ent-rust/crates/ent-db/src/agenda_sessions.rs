//! Sessions collectives à places limitées (socle 19, lot AG6, `19_AGENDA_RDV.md` §12) : atelier, réunion
//! d'information, portes ouvertes, manifestation. Créneaux à capacité, inscriptions par élève, liste
//! d'attente, pointage, messages aux inscrits.
//!
//! Droits : `agenda.sessions.gerer` pour créer ; tenir une session = l'avoir créée, ou diriger. Une famille
//! ou un élève ne voit qu'une session ouverte à l'un de ses élèves, et jamais les autres inscrits. Un
//! responsable ne voit pas l'inscription prise par un autre responsable (R-AG12) : ni l'heure ni le lieu.
//! La capacité est tenue en transaction, créneau verrouillé (R-AG4). Tout envoi aux familles demande
//! une confirmation avec le nombre de destinataires.

#![allow(clippy::too_many_arguments, clippy::type_complexity)]

use std::collections::BTreeSet;

use chrono::{NaiveDate, NaiveTime, Utc};
use ent_auth::Action;
use ent_events::{AggregateKind, MetierEventDraft};
use ent_types::agenda_sessions::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::agenda::{nettoyer, tz_sql};
use crate::campagnes::{eleves_de_audience, responsables_de, valider_audience};
use crate::notifications::{db, notifier_personne, EnvoiAPlanifier};
use crate::outbox::Publier;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

mod liens_voeux;

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

fn conflit(m: &'static str) -> EntDbError {
    EntDbError::ConflitDossier(m)
}

fn est_famille(role: &str) -> bool {
    matches!(role, "parent" | "eleve")
}

fn texte_libre(
    t: Option<&str>,
    max: usize,
    msg: &'static str,
) -> Result<Option<String>, EntDbError> {
    match t.map(str::trim) {
        None | Some("") => Ok(None),
        Some(t) if t.chars().count() <= max => Ok(Some(t.to_string())),
        Some(_) => Err(invalide(msg)),
    }
}

/// Place libre pour `demande` personnes ?
pub fn tient_dans(capacite: i64, prises: i64, demande: i64) -> bool {
    demande <= capacite - prises
}

/// Qui peut s'inscrire selon le réglage de la session.
pub fn public_admet(qui: &str, role: &str) -> bool {
    match role {
        "parent" => qui == "familles" || qui == "familles_et_eleves",
        "eleve" => qui == "eleves" || qui == "familles_et_eleves",
        _ => false,
    }
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct Session {
    id: Uuid,
    titre: String,
    description: Option<String>,
    nature: String,
    qui: String,
    statut: String,
    limite_le: Option<NaiveDate>,
    accompagnants_max: i16,
    organisateur_user_id: Uuid,
    motif_annulation: Option<String>,
    par_voeux: bool,
    repartie_le: Option<chrono::DateTime<Utc>>,
}

const SESSION_COLS: &str =
    "id, titre, description, nature, qui, statut, limite_le, accompagnants_max,
    organisateur_user_id, motif_annulation, par_voeux, repartie_le";

async fn charger_session(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<Session, EntDbError> {
    sqlx::query_as(&format!(
        "SELECT {SESSION_COLS} FROM ent_agenda_session WHERE etablissement_id = $1 AND id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

/// Élèves que la session accepte.
async fn eleves_du_public(
    conn: &mut PgConnection,
    etab: Uuid,
    session: Uuid,
    jour: NaiveDate,
) -> Result<BTreeSet<Uuid>, EntDbError> {
    let publics: Vec<(String, Option<Uuid>)> = sqlx::query_as(
        "SELECT kind, cible_id FROM ent_agenda_session_public
          WHERE etablissement_id = $1 AND session_id = $2",
    )
    .bind(etab)
    .bind(session)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut eleves = BTreeSet::new();
    for (kind, cible) in publics {
        let cibles: Vec<Uuid> = cible.into_iter().collect();
        eleves.extend(eleves_de_audience(&mut *conn, etab, &kind, &cibles, jour).await?);
    }
    Ok(eleves)
}

/// Les élèves d'un parent ou d'un élève. `ecriture` : ceux au nom desquels il **agit** ; un lien `restreint`
/// (interdiction en cours, rubrique rouverte) lit et n'inscrit ni ne désinscrit (D-342).
async fn mes_eleves(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    role: &str,
    ecriture: bool,
) -> Result<BTreeSet<Uuid>, EntDbError> {
    let sql = match role {
        "parent" if ecriture => {
            "SELECT eleve_id FROM ent_eleve_lien_activites
              WHERE etablissement_id = $1 AND user_id = $2 AND autorite_parentale AND NOT restreint"
        }
        "parent" => {
            "SELECT eleve_id FROM ent_eleve_lien_activites
              WHERE etablissement_id = $1 AND user_id = $2 AND autorite_parentale"
        }
        "eleve" => {
            "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2"
        }
        _ => return Ok(BTreeSet::new()),
    };
    let ids: Vec<(Uuid,)> = sqlx::query_as(sql)
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    Ok(ids.into_iter().map(|(e,)| e).collect())
}

/// Destinataires de l'annonce d'ouverture : (compte, élève pour le contrôle du lien).
async fn destinataires_ouverture(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &Session,
    eleves: &[Uuid],
) -> Result<Vec<(Uuid, Option<Uuid>)>, EntDbError> {
    let mut d: Vec<(Uuid, Option<Uuid>)> = Vec::new();
    if public_admet(&s.qui, "parent") {
        d.extend(
            responsables_de(&mut *conn, etab, eleves)
                .await?
                .into_iter()
                .map(|r| (r.user_id, Some(r.eleve_id))),
        );
    }
    if public_admet(&s.qui, "eleve") {
        let comptes: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT DISTINCT user_id FROM ent_eleve_compte
              WHERE etablissement_id = $1 AND eleve_id = ANY($2)",
        )
        .bind(etab)
        .bind(eleves)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        d.extend(comptes.into_iter().map(|(u,)| (u, None)));
    }
    Ok(d)
}

/// Qui prévenir pour des inscriptions `(inscrit par, élève, origine)`. Une famille ou un élève : celui qui a
/// inscrit. Inscription prise par l'établissement : les responsables autorisés et/ou le compte de l'élève,
/// selon le public de la session.
async fn destinataires_inscrits(
    conn: &mut PgConnection,
    etab: Uuid,
    qui: &str,
    inscrits: Vec<(Uuid, Uuid, String)>,
) -> Result<Vec<(Uuid, Option<Uuid>)>, EntDbError> {
    let mut d: Vec<(Uuid, Option<Uuid>)> = Vec::new();
    let mut eleves: Vec<Uuid> = Vec::new();
    for (par, eleve, origine) in inscrits {
        match origine.as_str() {
            "personnel" => eleves.push(eleve),
            "famille" => d.push((par, Some(eleve))),
            _ => d.push((par, None)),
        }
    }
    if eleves.is_empty() {
        return Ok(d);
    }
    if public_admet(qui, "parent") {
        let responsables: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT DISTINCT l.user_id, l.eleve_id
               FROM ent_eleve_lien_activites_sollicitable l
               JOIN ent_membership m ON m.user_id = l.user_id AND m.etablissement_id = l.etablissement_id
              WHERE l.etablissement_id = $1 AND l.eleve_id = ANY($2) AND l.user_id IS NOT NULL
                AND l.autorite_parentale AND NOT l.restreint AND m.role = 'parent'
              ORDER BY l.user_id, l.eleve_id",
        )
        .bind(etab)
        .bind(&eleves)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        d.extend(responsables.into_iter().map(|(u, e)| (u, Some(e))));
    }
    if public_admet(qui, "eleve") {
        let comptes: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT DISTINCT user_id FROM ent_eleve_compte
              WHERE etablissement_id = $1 AND eleve_id = ANY($2)",
        )
        .bind(etab)
        .bind(&eleves)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        d.extend(comptes.into_iter().map(|(u,)| (u, None)));
    }
    Ok(d)
}

/// Publie un fait puis avise chaque destinataire (un avis par compte).
async fn prevenir(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    acteur: Uuid,
    session: Uuid,
    kind: &'static str,
    titre: &str,
    corps: &str,
    destinataires: &[(Uuid, Option<Uuid>)],
) -> Result<usize, EntDbError> {
    if destinataires.is_empty() {
        return Ok(0);
    }
    let evt = tx
        .publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: format!("agenda.{kind}"),
            aggregate: AggregateKind::AgendaEvenement,
            aggregate_id: session,
            eleve_id: None,
            payload: json!({ "session_id": session }),
            actor_user_id: Some(acteur.to_string()),
        })
        .await?;
    let maintenant = Utc::now();
    let mut vus = BTreeSet::new();
    for (u, eleve) in destinataires {
        if !vus.insert(*u) {
            continue;
        }
        notifier_personne(
            tx,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id: *u,
                kind,
                titre,
                corps,
                eleve_id: *eleve,
                notification_id: None,
                source_type: "evenement",
                source_id: session,
                cle_dedup: format!("{kind}:{session}:{}", evt.id),
                droit_requis: eleve.map(|_| "lien"),
                regroupable: false,
                canaux_voulus: &["email", "push"],
            },
            evt.id,
            maintenant,
        )
        .await?;
    }
    Ok(vus.len())
}

/// Fait monter la liste d'attente, dans l'ordre d'arrivée ; le premier qui ne tient pas arrête la montée.
async fn promouvoir(
    conn: &mut PgConnection,
    etab: Uuid,
    creneau: Uuid,
) -> Result<Vec<(Uuid, Uuid, String)>, EntDbError> {
    let (capacite, prises): (i64, i64) = sqlx::query_as(
        "SELECT c.capacite::bigint,
                COALESCE((SELECT sum(1 + i.accompagnants) FROM ent_agenda_session_inscription i
                   WHERE i.etablissement_id = $1 AND i.creneau_id = c.id AND i.statut = 'inscrit'), 0)::bigint
           FROM ent_agenda_session_creneau c WHERE c.etablissement_id = $1 AND c.id = $2",
    )
    .bind(etab)
    .bind(creneau)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let attente: Vec<(Uuid, i16, Uuid, Uuid, String)> = sqlx::query_as(
        "SELECT id, accompagnants, inscrit_par_user_id, eleve_id, origine
           FROM ent_agenda_session_inscription
          WHERE etablissement_id = $1 AND creneau_id = $2 AND statut = 'attente'
          ORDER BY created_at, id",
    )
    .bind(etab)
    .bind(creneau)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut prises = prises;
    let mut promus = Vec::new();
    for (id, accompagnants, par, eleve, origine) in attente {
        let demande = 1 + i64::from(accompagnants);
        if !tient_dans(capacite, prises, demande) {
            break;
        }
        sqlx::query(
            "UPDATE ent_agenda_session_inscription SET statut = 'inscrit'
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        prises += demande;
        promus.push((par, eleve, origine));
    }
    Ok(promus)
}

/// `JJ/MM/AAAA de HHhMM à HHhMM` pour un avis.
fn quand(jour: NaiveDate, debut: NaiveTime, fin: NaiveTime) -> String {
    format!(
        "{} de {} à {}",
        jour.format("%d/%m/%Y"),
        debut.format("%H:%M"),
        fin.format("%H:%M")
    )
}

impl PgEnt {
    async fn gere_sessions(&self, etab: Uuid, user: Uuid, role: &str) -> Result<bool, EntDbError> {
        Ok(!est_famille(role)
            && self
                .a_action_etablissement(etab, user, role, Action::AgendaSessionsGerer)
                .await?)
    }

    /// La session, si le lecteur la tient ; « introuvable » sinon.
    async fn session_tenue(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        verrou: bool,
    ) -> Result<Session, EntDbError> {
        if !self.gere_sessions(etab, user, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let s = charger_session(conn, etab, id, verrou).await?;
        if s.organisateur_user_id != user && !matches!(role, "admin" | "direction") {
            return Err(introuvable());
        }
        Ok(s)
    }

    pub async fn sessions_lister(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<ListeSessions, EntDbError> {
        let peut_gerer = self.gere_sessions(etab, user, role).await?;
        if !peut_gerer && !est_famille(role) {
            return Ok(ListeSessions {
                sessions: vec![],
                peut_gerer: false,
                niveaux: vec![],
                classes: vec![],
            });
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // La coupe à 300 vient après les filtres : en SQL pour ce qui s'y exprime, puis dans la boucle.
        let publics_admis: Vec<String> = PUBLICS_SESSION
            .iter()
            .filter(|(q, _)| public_admet(q, role))
            .map(|(q, _)| q.to_string())
            .collect();
        let tout = matches!(role, "admin" | "direction");
        let lignes: Vec<(Uuid, String, String, String, Option<NaiveDate>, i64)> = sqlx::query_as(
            "SELECT s.id, s.titre, s.nature, s.statut,
                    (SELECT min(c.jour) FROM ent_agenda_session_creneau c
                      WHERE c.etablissement_id = $1 AND c.session_id = s.id
                        AND c.annule_le IS NULL AND c.jour >= $2),
                    COALESCE((SELECT sum(GREATEST(c.capacite - COALESCE((
                                SELECT sum(1 + i.accompagnants) FROM ent_agenda_session_inscription i
                                 WHERE i.etablissement_id = $1 AND i.creneau_id = c.id
                                   AND i.statut = 'inscrit'), 0), 0))
                       FROM ent_agenda_session_creneau c
                      WHERE c.etablissement_id = $1 AND c.session_id = s.id
                        AND c.annule_le IS NULL AND c.jour >= $2), 0)::bigint
               FROM ent_agenda_session s
              WHERE s.etablissement_id = $1
                AND (NOT $3 OR $4 OR s.organisateur_user_id = $5)
                AND ($3 OR (s.statut <> 'brouillon' AND s.qui = ANY($6)))
              ORDER BY s.created_at DESC, s.id",
        )
        .bind(etab)
        .bind(jour)
        .bind(peut_gerer)
        .bind(tout)
        .bind(user)
        .bind(&publics_admis)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let miens = mes_eleves(&mut tx, etab, user, role, false).await?;
        let mut sessions = Vec::new();
        for (id, titre, nature, statut, prochain_jour, places_restantes) in lignes {
            if sessions.len() >= 300 {
                break;
            }
            if !peut_gerer {
                let public = eleves_du_public(&mut tx, etab, id, jour).await?;
                if !miens.iter().any(|e| public.contains(e)) {
                    continue;
                }
            }
            sessions.push(SessionResume {
                id,
                titre,
                nature,
                statut,
                prochain_jour,
                places_restantes,
            });
        }
        let (mut niveaux, mut classes) = (vec![], vec![]);
        if peut_gerer {
            let n: Vec<(Uuid, String)> = sqlx::query_as(
                "SELECT id, libelle FROM ent_niveau WHERE etablissement_id = $1 ORDER BY ordre, libelle",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let c: Vec<(Uuid, String)> = sqlx::query_as(
                "SELECT c.id, c.libelle FROM ent_classe c
                   JOIN ent_annee_scolaire a ON a.id = c.annee_id AND a.etablissement_id = c.etablissement_id
                  WHERE c.etablissement_id = $1 AND a.courante ORDER BY c.libelle",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            niveaux = n
                .into_iter()
                .map(|(id, libelle)| OptionLibelle { id, libelle })
                .collect();
            classes = c
                .into_iter()
                .map(|(id, libelle)| OptionLibelle { id, libelle })
                .collect();
        }
        Ok(ListeSessions {
            sessions,
            peut_gerer,
            niveaux,
            classes,
        })
    }

    pub async fn session_lire(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<SessionDetail, EntDbError> {
        let gerant = self.gere_sessions(etab, user, role).await?;
        if !gerant && !est_famille(role) {
            return Err(introuvable());
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = charger_session(&mut tx, etab, id, false).await?;
        let je_gere =
            gerant && (s.organisateur_user_id == user || matches!(role, "admin" | "direction"));
        if gerant && !je_gere {
            return Err(introuvable());
        }
        let public = eleves_du_public(&mut tx, etab, id, jour).await?;
        let cibles: Vec<Uuid> = if je_gere {
            public.iter().copied().collect()
        } else {
            let miens = mes_eleves(&mut tx, etab, user, role, false).await?;
            miens.into_iter().filter(|e| public.contains(e)).collect()
        };
        if !je_gere && (s.statut == "brouillon" || !public_admet(&s.qui, role) || cibles.is_empty())
        {
            return Err(introuvable());
        }
        let mut noms: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, btrim(nom || ' ' || prenom) FROM ent_eleve
              WHERE etablissement_id = $1 AND id = ANY($2) ORDER BY nom, prenom LIMIT 3000",
        )
        .bind(etab)
        .bind(&cibles)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // La famille ne choisit que parmi les élèves pour qui elle peut agir ; la lecture reste sur `cibles`.
        if !je_gere {
            let agit = mes_eleves(&mut tx, etab, user, role, true).await?;
            noms.retain(|(e, _)| agit.contains(e));
        }
        let tz = tz_sql("$1");
        let creneaux: Vec<(Uuid, NaiveDate, NaiveTime, NaiveTime, Option<String>, i32, bool, Option<String>, i64, i64, bool)> =
            sqlx::query_as(&format!(
                "SELECT c.id, c.jour, c.heure_debut, c.heure_fin, c.lieu, c.capacite,
                        c.annule_le IS NOT NULL, c.motif_annulation,
                        COALESCE((SELECT sum(1 + i.accompagnants) FROM ent_agenda_session_inscription i
                           WHERE i.etablissement_id = $1 AND i.creneau_id = c.id AND i.statut = 'inscrit'), 0)::bigint,
                        (SELECT count(*) FROM ent_agenda_session_inscription i
                           WHERE i.etablissement_id = $1 AND i.creneau_id = c.id AND i.statut = 'attente'),
                        ((c.jour + c.heure_debut) AT TIME ZONE {tz}) <= now()
                   FROM ent_agenda_session_creneau c
                  WHERE c.etablissement_id = $1 AND c.session_id = $2
                  ORDER BY c.jour, c.heure_debut, c.id"
            ))
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        // R-AG12 : un responsable ne voit que ce qu'il a pris lui-même ou que l'établissement a pris.
        let inscriptions: Vec<(Uuid, Uuid, Uuid, String, String, i16, Option<String>)> = sqlx::query_as(
            "SELECT i.id, i.creneau_id, i.eleve_id, btrim(e.nom || ' ' || e.prenom), i.statut,
                    i.accompagnants, i.presence
               FROM ent_agenda_session_inscription i
               JOIN ent_eleve e ON e.etablissement_id = i.etablissement_id AND e.id = i.eleve_id
              WHERE i.etablissement_id = $1 AND i.session_id = $2 AND i.statut <> 'annule'
                AND ($3 OR (i.eleve_id = ANY($4) AND (i.inscrit_par_user_id = $5 OR i.origine <> 'famille')))
              ORDER BY i.creneau_id, i.statut DESC, e.nom, e.prenom",
        )
        .bind(etab)
        .bind(id)
        .bind(je_gere)
        .bind(&cibles)
        .bind(user)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let dans_les_delais = s.limite_le.is_none_or(|l| jour <= l);
        let mut voeux =
            liens_voeux::voeux_du_detail(&mut tx, etab, user, &s, je_gere, &noms, dans_les_delais)
                .await?;
        if !voeux.desaccords.is_empty() {
            // Les responsables d'un élève protégé ne sont pas nommés à l'organisateur.
            let ids: Vec<Uuid> = voeux.desaccords.iter().map(|d| d.eleve_id).collect();
            let caches = self
                .eleves_caches_au_tiers_conn(&mut tx, etab, user, role, &ids)
                .await?;
            for d in voeux
                .desaccords
                .iter_mut()
                .filter(|d| caches.contains(&d.eleve_id))
            {
                for v in &mut d.versions {
                    v.auteur = "Un responsable".into();
                }
            }
        }
        // Tant que la répartition n'est pas faite, une famille classe des vœux et ne s'inscrit pas.
        let en_voeux = voeux.par_voeux && !voeux.repartie;
        let je_peux_inscrire = s.statut != "annulee"
            && !noms.is_empty()
            && (je_gere && s.statut != "brouillon"
                || !je_gere && !en_voeux && s.statut == "ouverte" && dans_les_delais);
        Ok(SessionDetail {
            id: s.id,
            titre: s.titre,
            description: s.description,
            nature: s.nature,
            qui: s.qui,
            statut: s.statut,
            limite_le: s.limite_le,
            accompagnants_max: s.accompagnants_max,
            motif_annulation: s.motif_annulation,
            je_gere,
            je_peux_inscrire,
            creneaux: creneaux
                .into_iter()
                .map(|c| CreneauSession {
                    id: c.0,
                    jour: c.1,
                    heure_debut: c.2,
                    heure_fin: c.3,
                    lieu: c.4,
                    capacite: c.5,
                    annule: c.6,
                    motif_annulation: c.7,
                    prises: c.8,
                    en_attente: if je_gere { c.9 } else { 0 },
                    passe: c.10,
                })
                .collect(),
            eleves: noms
                .into_iter()
                .map(|(eleve_id, nom)| EleveEligible { eleve_id, nom })
                .collect(),
            inscriptions: inscriptions
                .into_iter()
                .map(|i| InscriptionSession {
                    id: i.0,
                    creneau_id: i.1,
                    eleve_id: i.2,
                    eleve_nom: i.3,
                    statut: i.4,
                    accompagnants: i.5,
                    presence: if je_gere { i.6 } else { None },
                })
                .collect(),
            voeux,
        })
    }

    pub async fn session_creer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        n: NouvelleSession,
    ) -> Result<SessionDetail, EntDbError> {
        if !self.gere_sessions(etab, user, role).await? {
            return Err(EntDbError::Forbidden);
        }
        let titre = nettoyer(&n.titre, 160, "titre : 1 à 160 caractères")?;
        let description = texte_libre(
            n.description.as_deref(),
            2000,
            "description : 2000 caractères au plus",
        )?;
        if !NATURES_SESSION.iter().any(|(c, _)| *c == n.nature) {
            return Err(invalide("nature de session inconnue"));
        }
        if !PUBLICS_SESSION.iter().any(|(c, _)| *c == n.qui) {
            return Err(invalide("public inconnu"));
        }
        if !(0..=10).contains(&n.accompagnants_max) {
            return Err(invalide("accompagnants : 0 à 10"));
        }
        if n.audiences.is_empty() || n.audiences.len() > 50 {
            return Err(invalide("choisissez le public (50 cibles au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        for a in &n.audiences {
            if !matches!(a.kind.as_str(), "etablissement" | "niveau" | "classe") {
                return Err(invalide("public : établissement, niveaux ou classes"));
            }
            let cibles: Vec<Uuid> = a.cible_id.into_iter().collect();
            valider_audience(&mut tx, etab, &a.kind, &cibles).await?;
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_agenda_session (id, etablissement_id, titre, description, nature, qui,
                    limite_le, accompagnants_max, organisateur_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(titre)
        .bind(description)
        .bind(&n.nature)
        .bind(&n.qui)
        .bind(n.limite_le)
        .bind(n.accompagnants_max)
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for a in &n.audiences {
            sqlx::query(
                "INSERT INTO ent_agenda_session_public (id, etablissement_id, session_id, kind, cible_id)
                 VALUES ($1,$2,$3,$4,$5)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(&a.kind)
            .bind(a.cible_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.session_lire(etab, user, role, id).await
    }

    pub async fn session_creneau_ajouter(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        n: NouveauCreneau,
    ) -> Result<SessionDetail, EntDbError> {
        if n.heure_fin <= n.heure_debut {
            return Err(invalide("l'heure de fin suit l'heure de début"));
        }
        if !(1..=2000).contains(&n.capacite) {
            return Err(invalide("capacité : 1 à 2000 places"));
        }
        let lieu = texte_libre(n.lieu.as_deref(), 160, "lieu : 160 caractères au plus")?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        if n.jour < jour {
            return Err(invalide("un créneau ne se pose pas dans le passé"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = self
            .session_tenue(&mut tx, etab, user, role, id, true)
            .await?;
        if s.statut == "annulee" {
            return Err(conflit("la session est annulée"));
        }
        let (nb,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_agenda_session_creneau WHERE etablissement_id = $1 AND session_id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if nb >= 100 {
            return Err(conflit("100 créneaux au plus par session"));
        }
        sqlx::query(
            "INSERT INTO ent_agenda_session_creneau
                (id, etablissement_id, session_id, jour, heure_debut, heure_fin, lieu, capacite)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(n.jour)
        .bind(n.heure_debut)
        .bind(n.heure_fin)
        .bind(lieu)
        .bind(n.capacite)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.session_lire(etab, user, role, id).await
    }

    /// Ouvre les inscriptions et avise le public ; sans `confirmer`, ne fait que compter.
    pub async fn session_ouvrir(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        d: OuvertureSession,
    ) -> Result<ResultatEnvoi, EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = self
            .session_tenue(&mut tx, etab, user, role, id, true)
            .await?;
        if s.statut != "brouillon" && s.statut != "close" {
            return Err(conflit("la session est déjà ouverte ou annulée"));
        }
        let (nb,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_agenda_session_creneau
              WHERE etablissement_id = $1 AND session_id = $2 AND annule_le IS NULL AND jour >= $3",
        )
        .bind(etab)
        .bind(id)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if nb == 0 {
            return Err(conflit("ajoutez un créneau à venir avant d'ouvrir"));
        }
        let eleves: Vec<Uuid> = eleves_du_public(&mut tx, etab, id, jour)
            .await?
            .into_iter()
            .collect();
        let dest = destinataires_ouverture(&mut tx, etab, &s, &eleves).await?;
        let nombre = dest.iter().map(|d| d.0).collect::<BTreeSet<_>>().len();
        if !d.confirmer {
            return Ok(ResultatEnvoi {
                nb_destinataires: nombre,
                envoye: false,
            });
        }
        if d.nb_destinataires != Some(nombre) {
            return Err(conflit(
                "le public a changé : relisez le nombre de destinataires",
            ));
        }
        sqlx::query("UPDATE ent_agenda_session SET statut = 'ouverte' WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let corps = format!(
            "Les inscriptions sont ouvertes : « {} ». Ouvrez « Inscriptions aux séances » pour choisir un créneau.",
            s.titre
        );
        prevenir(
            &mut tx,
            etab,
            user,
            id,
            "session_ouverte",
            "Inscriptions ouvertes",
            &corps,
            &dest,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ResultatEnvoi {
            nb_destinataires: nombre,
            envoye: true,
        })
    }

    /// Ferme les inscriptions (sans envoi).
    pub async fn session_fermer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<SessionDetail, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = self
            .session_tenue(&mut tx, etab, user, role, id, true)
            .await?;
        if s.statut != "ouverte" {
            return Err(conflit("la session n'est pas ouverte"));
        }
        sqlx::query("UPDATE ent_agenda_session SET statut = 'close' WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.session_lire(etab, user, role, id).await
    }

    /// Annule toute la session (`creneau = None`) ou un créneau ; les inscrits sont avisés, comme les familles qui
    /// ont classé des vœux non encore répartis.
    pub async fn session_annuler(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        creneau: Option<Uuid>,
        a: AnnulationSession,
    ) -> Result<ResultatEnvoi, EntDbError> {
        let motif = nettoyer(&a.motif, 300, "motif obligatoire (300 caractères au plus)")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = self
            .session_tenue(&mut tx, etab, user, role, id, true)
            .await?;
        if s.statut == "annulee" {
            return Err(conflit("la session est déjà annulée"));
        }
        if let Some(c) = creneau {
            // Créneau verrouillé (après la session) avant de lire les inscrits.
            let verrou: Option<(Uuid,)> = sqlx::query_as(
                "SELECT id FROM ent_agenda_session_creneau
                  WHERE etablissement_id = $1 AND id = $2 AND session_id = $3 AND annule_le IS NULL FOR UPDATE",
            )
            .bind(etab)
            .bind(c)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if verrou.is_none() {
                return Err(introuvable());
            }
        }
        let inscrits: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT inscrit_par_user_id, eleve_id, origine FROM ent_agenda_session_inscription
              WHERE etablissement_id = $1 AND session_id = $2 AND statut <> 'annule'
                AND ($3::uuid IS NULL OR creneau_id = $3)
             UNION
             SELECT depose_par_user_id, eleve_id, origine FROM ent_agenda_session_voeu
              WHERE etablissement_id = $1 AND session_id = $2 AND $4
                AND ($3::uuid IS NULL OR creneau_id = $3)",
        )
        .bind(etab)
        .bind(id)
        .bind(creneau)
        .bind(s.par_voeux && s.repartie_le.is_none())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let dest = destinataires_inscrits(&mut tx, etab, &s.qui, inscrits).await?;
        let nombre = dest.iter().map(|d| d.0).collect::<BTreeSet<_>>().len();
        if !a.confirmer {
            return Ok(ResultatEnvoi {
                nb_destinataires: nombre,
                envoye: false,
            });
        }
        if a.nb_destinataires != Some(nombre) {
            return Err(conflit(
                "les inscriptions ont changé : relisez le nombre de destinataires",
            ));
        }
        match creneau {
            Some(c) => {
                sqlx::query(
                    "UPDATE ent_agenda_session_creneau SET annule_le = now(), motif_annulation = $3
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(c)
                .bind(&motif)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            None => {
                sqlx::query(
                    "UPDATE ent_agenda_session SET statut = 'annulee', motif_annulation = $3
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(&motif)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        // Les inscriptions visées sont annulées : la famille peut reprendre un autre créneau.
        sqlx::query(
            "UPDATE ent_agenda_session_inscription SET statut = 'annule', annule_le = now(), annule_par_user_id = $4
              WHERE etablissement_id = $1 AND session_id = $2 AND statut <> 'annule'
                AND ($3::uuid IS NULL OR creneau_id = $3)",
        )
        .bind(etab)
        .bind(id)
        .bind(creneau)
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let quoi = if creneau.is_some() {
            "Un créneau est annulé"
        } else {
            "La session est annulée"
        };
        let corps = format!("{quoi} : « {} ». Motif : {motif}.", s.titre);
        prevenir(
            &mut tx,
            etab,
            user,
            id,
            "session_annulee",
            quoi,
            &corps,
            &dest,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ResultatEnvoi {
            nb_destinataires: nombre,
            envoye: true,
        })
    }

    /// Inscrit un élève sur un créneau ; liste d'attente quand il n'y a plus de place.
    pub async fn session_inscrire(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        creneau: Uuid,
        n: InscrireSession,
    ) -> Result<SessionDetail, EntDbError> {
        let gerant = self.gere_sessions(etab, user, role).await?;
        if !gerant && !est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let tz = tz_sql("$1");
        // Session puis créneau, toujours dans cet ordre : l'annulation est exclue, deux inscriptions simultanées
        // ne dépassent pas la capacité et n'inscrivent pas deux fois un élève sur deux créneaux.
        let parent_session: Option<(Uuid,)> = sqlx::query_as(
            "SELECT session_id FROM ent_agenda_session_creneau WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(creneau)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((session,)) = parent_session else {
            return Err(introuvable());
        };
        let s = charger_session(&mut tx, etab, session, true).await?;
        let ligne: Option<(i32, bool, bool, NaiveDate, NaiveTime, NaiveTime)> =
            sqlx::query_as(&format!(
                "SELECT capacite, annule_le IS NOT NULL,
                    ((jour + heure_debut) AT TIME ZONE {tz}) <= now(), jour, heure_debut, heure_fin
               FROM ent_agenda_session_creneau WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
            ))
            .bind(etab)
            .bind(creneau)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let Some((capacite, annule, passe, j, debut, fin)) = ligne else {
            return Err(introuvable());
        };
        let origine = if gerant {
            if s.organisateur_user_id != user && !matches!(role, "admin" | "direction") {
                return Err(introuvable());
            }
            "personnel"
        } else {
            if s.statut == "brouillon" || !public_admet(&s.qui, role) {
                return Err(introuvable());
            }
            if !mes_eleves(&mut tx, etab, user, role, true)
                .await?
                .contains(&n.eleve_id)
            {
                return Err(introuvable());
            }
            if role == "parent" {
                "famille"
            } else {
                "eleve"
            }
        };
        if !eleves_du_public(&mut tx, etab, session, jour)
            .await?
            .contains(&n.eleve_id)
        {
            return Err(introuvable());
        }
        if s.statut == "annulee" || annule {
            return Err(conflit("ce créneau est annulé"));
        }
        if !gerant {
            if s.statut != "ouverte" || s.limite_le.is_some_and(|l| jour > l) {
                return Err(conflit("les inscriptions sont closes"));
            }
            if passe {
                return Err(conflit("ce créneau a commencé"));
            }
            if s.par_voeux && s.repartie_le.is_none() {
                return Err(conflit(
                    "classez vos créneaux : les places seront réparties ensuite",
                ));
            }
        } else if s.statut == "brouillon" {
            return Err(conflit("ouvrez la session avant d'inscrire"));
        }
        if !(0..=s.accompagnants_max).contains(&n.accompagnants) {
            return Err(invalide("trop d'accompagnants pour cette session"));
        }
        // L'établissement et l'élève voient toutes les inscriptions vivantes de l'élève ; seuls deux responsables
        // distincts restent indépendants (R-AG12).
        let (deja,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_agenda_session_inscription
              WHERE etablissement_id = $1 AND session_id = $2 AND eleve_id = $3 AND statut <> 'annule'
                AND ($4 OR inscrit_par_user_id = $5 OR origine <> 'famille'))",
        )
        .bind(etab)
        .bind(session)
        .bind(n.eleve_id)
        .bind(gerant || origine == "eleve")
        .bind(user)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(conflit("cet élève est déjà inscrit à cette session"));
        }
        let (prises, attente): (i64, i64) = sqlx::query_as(
            "SELECT COALESCE(sum(1 + accompagnants) FILTER (WHERE statut = 'inscrit'), 0)::bigint,
                    count(*) FILTER (WHERE statut = 'attente')
               FROM ent_agenda_session_inscription WHERE etablissement_id = $1 AND creneau_id = $2",
        )
        .bind(etab)
        .bind(creneau)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let demande = 1 + i64::from(n.accompagnants);
        if demande > i64::from(capacite) {
            return Err(invalide("plus de personnes que le créneau n'a de places"));
        }
        // Une place ne double jamais la file d'attente.
        let statut = if attente == 0 && tient_dans(capacite.into(), prises, demande) {
            "inscrit"
        } else {
            "attente"
        };
        sqlx::query(
            "INSERT INTO ent_agenda_session_inscription
                (id, etablissement_id, session_id, creneau_id, eleve_id, inscrit_par_user_id, origine,
                 statut, accompagnants)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(session)
        .bind(creneau)
        .bind(n.eleve_id)
        .bind(user)
        .bind(origine)
        .bind(statut)
        .bind(n.accompagnants)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if !gerant {
            let corps = format!(
                "{} : « {} », le {}.",
                if statut == "inscrit" {
                    "Inscription enregistrée"
                } else {
                    "Vous êtes sur la liste d'attente"
                },
                s.titre,
                quand(j, debut, fin)
            );
            prevenir(
                &mut tx,
                etab,
                user,
                session,
                "session_inscription",
                "Inscription",
                &corps,
                &[(user, (origine == "famille").then_some(n.eleve_id))],
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        self.session_lire(etab, user, role, session).await
    }

    /// Désinscription (famille : jusqu'au début du créneau) ; la liste d'attente monte et est avisée.
    pub async fn session_desinscrire(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        inscription: Uuid,
    ) -> Result<SessionDetail, EntDbError> {
        let gerant = self.gere_sessions(etab, user, role).await?;
        if !gerant && !est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ligne: Option<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT session_id, creneau_id FROM ent_agenda_session_inscription
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(inscription)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((session, creneau)) = ligne else {
            return Err(introuvable());
        };
        // Même ordre de verrous qu'à l'inscription : session puis créneau.
        let s = charger_session(&mut tx, etab, session, true).await?;
        let tz = tz_sql("$1");
        let (j, debut, fin, passe): (NaiveDate, NaiveTime, NaiveTime, bool) =
            sqlx::query_as(&format!(
            "SELECT jour, heure_debut, heure_fin, ((jour + heure_debut) AT TIME ZONE {tz}) <= now()
               FROM ent_agenda_session_creneau WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
        ))
            .bind(etab)
            .bind(creneau)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        // Relu sous verrou : le statut a pu changer pendant l'attente.
        let (eleve, par, origine, statut): (Uuid, Uuid, String, String) = sqlx::query_as(
            "SELECT eleve_id, inscrit_par_user_id, origine, statut
               FROM ent_agenda_session_inscription WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(inscription)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if gerant {
            if s.organisateur_user_id != user && !matches!(role, "admin" | "direction") {
                return Err(introuvable());
            }
        } else if !mes_eleves(&mut tx, etab, user, role, true)
            .await?
            .contains(&eleve)
            || (par != user && origine == "famille")
        {
            return Err(introuvable());
        }
        if statut == "annule" {
            return Err(conflit("déjà désinscrit"));
        }
        if !gerant && passe {
            return Err(conflit("ce créneau a commencé"));
        }
        sqlx::query(
            "UPDATE ent_agenda_session_inscription SET statut = 'annule', annule_le = now(), annule_par_user_id = $3
              WHERE etablissement_id = $1 AND id = $2 AND statut <> 'annule'",
        )
        .bind(etab)
        .bind(inscription)
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if !passe {
            if gerant {
                let dest =
                    destinataires_inscrits(&mut tx, etab, &s.qui, vec![(par, eleve, origine)])
                        .await?;
                let corps = format!(
                    "L'établissement a annulé l'inscription à « {} », le {}.",
                    s.titre,
                    quand(j, debut, fin)
                );
                prevenir(
                    &mut tx,
                    etab,
                    user,
                    session,
                    "session_annulee",
                    "Inscription annulée",
                    &corps,
                    &dest,
                )
                .await?;
            }
            let promus = promouvoir(&mut tx, etab, creneau).await?;
            let promus = destinataires_inscrits(&mut tx, etab, &s.qui, promus).await?;
            let corps = format!(
                "Une place s'est libérée : l'inscription à « {} », le {}, est confirmée.",
                s.titre,
                quand(j, debut, fin)
            );
            prevenir(
                &mut tx,
                etab,
                user,
                session,
                "session_place",
                "Une place pour vous",
                &corps,
                &promus,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        self.session_lire(etab, user, role, session).await
    }

    /// Pointage des présents, à partir du jour du créneau.
    pub async fn session_pointer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        creneau: Uuid,
        p: PointagesSession,
    ) -> Result<SessionDetail, EntDbError> {
        if p.pointages.len() > 2000 {
            return Err(invalide("trop de pointages"));
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ligne: Option<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT session_id, jour FROM ent_agenda_session_creneau WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(creneau)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((session, j)) = ligne else {
            return Err(introuvable());
        };
        self.session_tenue(&mut tx, etab, user, role, session, false)
            .await?;
        if j > jour {
            return Err(conflit("le pointage s'ouvre le jour du créneau"));
        }
        for x in &p.pointages {
            let r = sqlx::query(
                "UPDATE ent_agenda_session_inscription
                    SET presence = $4, pointe_par_user_id = $5, pointe_le = now()
                  WHERE etablissement_id = $1 AND id = $2 AND creneau_id = $3 AND statut = 'inscrit'",
            )
            .bind(etab)
            .bind(x.inscription_id)
            .bind(creneau)
            .bind(if x.present { "present" } else { "absent" })
            .bind(user)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            if r.rows_affected() == 0 {
                return Err(introuvable());
            }
        }
        tx.commit().await.map_err(db)?;
        self.session_lire(etab, user, role, session).await
    }

    /// Message de l'organisateur aux inscrits, ou aux seuls présents (message de suivi).
    pub async fn session_message(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        m: MessageSession,
    ) -> Result<ResultatEnvoi, EntDbError> {
        let texte = nettoyer(&m.texte, 1000, "message : 1 à 1000 caractères")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let s = self
            .session_tenue(&mut tx, etab, user, role, id, false)
            .await?;
        let inscrits: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT inscrit_par_user_id, eleve_id, origine FROM ent_agenda_session_inscription
              WHERE etablissement_id = $1 AND session_id = $2 AND statut = 'inscrit'
                AND (NOT $3 OR presence = 'present')",
        )
        .bind(etab)
        .bind(id)
        .bind(m.presents_seulement)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let dest = destinataires_inscrits(&mut tx, etab, &s.qui, inscrits).await?;
        let nombre = dest.iter().map(|d| d.0).collect::<BTreeSet<_>>().len();
        if !m.confirmer {
            return Ok(ResultatEnvoi {
                nb_destinataires: nombre,
                envoye: false,
            });
        }
        if m.nb_destinataires != Some(nombre) {
            return Err(conflit(
                "les inscriptions ont changé : relisez le nombre de destinataires",
            ));
        }
        if nombre == 0 {
            return Err(conflit("personne à prévenir"));
        }
        let titre = format!("À propos de « {} »", s.titre);
        prevenir(
            &mut tx,
            etab,
            user,
            id,
            "session_message",
            &titre,
            &texte,
            &dest,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ResultatEnvoi {
            nb_destinataires: nombre,
            envoye: true,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacite_et_public() {
        assert!(tient_dans(3, 1, 2));
        assert!(!tient_dans(3, 2, 2));
        assert!(public_admet("familles", "parent") && !public_admet("familles", "eleve"));
        assert!(public_admet("familles_et_eleves", "eleve"));
        assert!(!public_admet("eleves", "parent") && !public_admet("eleves", "prof"));
    }
}
