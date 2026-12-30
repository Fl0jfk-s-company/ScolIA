//! Rendez-vous individuels (socle 19, lot AG4) : demandes, propositions de créneaux, confirmation, report,
//! annulation, honoré / non venu, suite privée, avis, fil de faits en ajout seul.
//!
//! Règles tenues ici (`19_AGENDA_RDV.md` §10, §15, §20) :
//! * R-AG3 / piège 5 : chaque transition est un fait en ajout seul ; une annulation ne supprime rien.
//! * R-AG4 : la confirmation est transactionnelle (verrou de la ligne) et la contrainte d'exclusion de la base
//!   interdit deux rendez-vous confirmés d'un même hôte qui se chevauchent ; un conflit est dit, jamais une 500.
//! * R-AG5 / R-AG7 : un rendez-vous n'est lisible que de son hôte, de ses participants et — hors natures
//!   restreintes — du gestionnaire de son service. Une nature restreinte ne porte que la logistique (aucun
//!   motif saisi) et n'est jamais montrée aux parents d'un élève qui la prend seul.
//! * R-AG9 : le rendez-vous ne donne aucun droit nouveau sur l'élève.
//! * R-AG12 : même foyer → les co-responsables sont participants ; foyer distinct → informé de l'existence,
//!   sans heure ni lieu ; interdiction, mesure ou adresse protégée → aucune information croisée.
//! * R-AG13 : fin de lien, perte d'autorité, départ de l'élève → « à revoir » avec motif neutre.
//! * R-AG14 : élève majeur → lui seul est invité.
//! * R-AG22 : aucune coordonnée personnelle d'un personnel n'est communiquée.
//! * R-AG24 : plafonds de demandes ouvertes.

#![allow(clippy::too_many_arguments, clippy::type_complexity)]

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Utc};
use ent_auth::{Action, Role};
use ent_events::{AggregateKind, MetierEventDraft};
use ent_types::agenda::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::agenda::nettoyer;
use crate::champs_chiffres::ChampsSensibles;
use crate::edt_ports::RessourcePlan;
use crate::notifications::{db, notifier_personne, EnvoiAPlanifier};
use crate::outbox::Publier;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const T_RDV: &str = "ent_agenda_rdv";
const T_SUITE: &str = "ent_agenda_rdv_suite";

/// Un créneau proposé doit commencer au moins une heure après l'instant de la proposition (RD-02, R-AG15).
pub const DELAI_PROPOSITION_MIN_HEURES: i64 = 1;
/// Annulation libre par la famille jusqu'à N heures avant ; après, « prévenir d'un empêchement » (S19-02).
pub const DELAI_ANNULATION_FAMILLE_HEURES: i64 = 2;
/// Horizon d'une proposition.
pub const HORIZON_JOURS: i64 = 180;
/// Plafonds de demandes ouvertes (R-AG24, S19-06) : par couple demandeur-hôte (paramètre
/// `rendezvous.demandes_par_personne`), et au total par demandeur, ce multiple du premier.
pub const PLAFOND_TOTAL_PAR_PLAFOND: i64 = 3;

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

const MODALITES: [&str; 3] = ent_types::agenda::MODALITES_RDV;

fn est_exclusion(e: &sqlx::Error) -> bool {
    e.as_database_error()
        .and_then(|d| d.code())
        .is_some_and(|c| c == "23P01")
}

fn nature_restreinte(n: &str) -> bool {
    matches!(
        n,
        "psychologue" | "infirmerie" | "social" | "disciplinaire" | "protection"
    )
}

/// Un hôte de nature restreinte doit tenir le rôle du socle propriétaire (R-AG7).
fn hote_habilite(nature: &str, role: &str) -> bool {
    let r = Role::parse(role);
    match nature {
        "psychologue" => r == Some(Role::Psy),
        "infirmerie" => r == Some(Role::Infirmerie),
        "social" | "protection" | "disciplinaire" => {
            matches!(
                r,
                Some(Role::Cpe | Role::Direction | Role::Admin | Role::Psy)
            )
        }
        _ => true,
    }
}

fn nature_par_defaut(role: &str) -> &'static str {
    match Role::parse(role) {
        Some(Role::Psy) => "psychologue",
        Some(Role::Infirmerie) => "infirmerie",
        Some(Role::Cpe) => "vie_scolaire",
        Some(Role::Direction | Role::Admin) => "direction",
        _ => "scolaire",
    }
}

/// « Service » d'un hôte : le gestionnaire d'un service ne voit que les rendez-vous de son service (AGD-182).
fn groupe_service(role: &str) -> &str {
    match role {
        "admin" | "direction" | "administratif" => "direction",
        autre => autre,
    }
}

/// Valide une liste de créneaux proposés (1 à 5, futurs, plage de 10 minutes à 4 heures, dans l'horizon).
pub(crate) fn valider_creneaux(
    creneaux: &[CreneauPropose],
    maintenant: DateTime<Utc>,
    deja_convenu: bool,
) -> Result<(), EntDbError> {
    if creneaux.is_empty() || creneaux.len() > 5 {
        return Err(invalide("de 1 à 5 créneaux"));
    }
    if deja_convenu && creneaux.len() != 1 {
        return Err(invalide(
            "un rendez-vous déjà convenu porte un seul créneau",
        ));
    }
    let tot = if deja_convenu {
        Duration::zero()
    } else {
        Duration::hours(DELAI_PROPOSITION_MIN_HEURES)
    };
    for (i, c) in creneaux.iter().enumerate() {
        let d = c.fin - c.debut;
        if d < Duration::minutes(10) || d > Duration::hours(4) {
            return Err(invalide("un créneau dure de 10 minutes à 4 heures"));
        }
        if c.debut < maintenant + tot {
            return Err(invalide(
                "un créneau doit commencer dans le futur (au moins une heure)",
            ));
        }
        if c.debut > maintenant + Duration::days(HORIZON_JOURS) {
            return Err(invalide("créneau au-delà de l'horizon de 180 jours"));
        }
        if creneaux[..i].iter().any(|x| x.debut == c.debut) {
            return Err(invalide("deux créneaux identiques"));
        }
    }
    Ok(())
}

// ───────────────────────────── Lecture interne ─────────────────────────────

#[derive(sqlx::FromRow, Clone)]
struct LigneRdv {
    id: Uuid,
    eleve_id: Option<Uuid>,
    nature: String,
    restreint: bool,
    hote_user_id: Uuid,
    initiative: String,
    motif_categorie: String,
    motif_detail: Option<String>,
    modalite: String,
    salle_id: Option<Uuid>,
    lieu_texte: Option<String>,
    obligatoire: bool,
    statut: String,
    debut: Option<DateTime<Utc>>,
    fin: Option<DateTime<Utc>>,
}

const SELECT_RDV: &str = "SELECT id, eleve_id, nature, restreint, hote_user_id, initiative,
        motif_categorie, motif_detail, modalite, salle_id, lieu_texte, obligatoire, statut, debut, fin
   FROM ent_agenda_rdv WHERE etablissement_id = $1";

enum Rel {
    Hote,
    Gerant,
    Participant { informe: bool },
}

struct Invites {
    participants: Vec<Uuid>,
    informes: Vec<Uuid>,
}

async fn charger(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<LigneRdv, EntDbError> {
    let sql = format!(
        "{SELECT_RDV} AND id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    );
    sqlx::query_as::<_, LigneRdv>(&sql)
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

async fn role_de(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<Option<String>, EntDbError> {
    sqlx::query_scalar(
        "SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND etat = 'ouvert'",
    )
    .bind(etab)
    .bind(user)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)
}

async fn quand_txt(
    conn: &mut PgConnection,
    etab: Uuid,
    t: DateTime<Utc>,
) -> Result<String, EntDbError> {
    let tz = crate::agenda::tz_sql("$1");
    let (q,): (String,) = sqlx::query_as(&format!(
        "SELECT to_char($2::timestamptz AT TIME ZONE {tz}, 'DD/MM/YYYY \"à\" HH24:MI')"
    ))
    .bind(etab)
    .bind(t)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(q)
}

async fn fait(
    conn: &mut PgConnection,
    etab: Uuid,
    rdv: Uuid,
    fait: &str,
    par: Option<Uuid>,
    motif: Option<&str>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_agenda_rdv_fait (id, etablissement_id, rdv_id, fait, par_user_id, motif_public)
         VALUES ($1,$2,$3,$4,$5,$6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(rdv)
    .bind(fait)
    .bind(par)
    .bind(motif)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Compte de l'élève (s'il en a un).
async fn compte_eleve(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<Option<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2
          ORDER BY user_id LIMIT 1",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)
}

async fn majeur(conn: &mut PgConnection, etab: Uuid, eleve: Uuid, jour: NaiveDate) -> bool {
    crate::droits_demandes::eleve_majeur_le(conn, etab, eleve, jour)
        .await
        .ok()
        .flatten()
        .unwrap_or(false)
}

/// R-AG12 : qui inviter parmi les responsables de l'élève, et qui seulement informer.
/// `ancre` : le responsable qui prend le rendez-vous (ou, à l'initiative du personnel, le premier lien).
async fn responsables_a_inviter(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    ancre: Option<Uuid>,
) -> Result<Invites, EntDbError> {
    let rows: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT user_id, foyer_id FROM ent_eleve_lien_rendez_vous
          WHERE etablissement_id = $1 AND eleve_id = $2 AND autorite_parentale
          ORDER BY created_at, user_id",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let Some(premier) = rows.first() else {
        return Ok(Invites {
            participants: vec![],
            informes: vec![],
        });
    };
    let ancre_ligne = match ancre {
        Some(u) => *rows.iter().find(|(x, _)| *x == u).ok_or_else(introuvable)?,
        None => *premier,
    };
    // Interdiction en cours visant l'enfant, ou adresse protégée d'un de ses responsables : aucune
    // information croisée (R-AG12).
    let (garde,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (
             SELECT 1 FROM ent_eleve_interdiction i
              WHERE i.etablissement_id = $1 AND i.eleve_id = $2 AND i.levee_le IS NULL
                AND i.du <= ent_aujourdhui_etab($1) AND (i.au IS NULL OR i.au >= ent_aujourdhui_etab($1)))
           OR EXISTS (
             SELECT 1 FROM ent_adresse_protegee ap
              WHERE ap.etablissement_id = $1
                AND ap.personne_id IN (SELECT l.personne_id FROM ent_eleve_lien l
                                        WHERE l.etablissement_id = $1 AND l.eleve_id = $2))",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let mut participants = vec![ancre_ligne.0];
    let mut informes = vec![];
    if !garde {
        for (u, foyer) in &rows {
            if *u == ancre_ligne.0 {
                continue;
            }
            if foyer.is_some() && *foyer == ancre_ligne.1 {
                participants.push(*u);
            } else {
                informes.push(*u);
            }
        }
    }
    Ok(Invites {
        participants,
        informes,
    })
}

async fn inserer_participant(
    conn: &mut PgConnection,
    etab: Uuid,
    rdv: Uuid,
    user: Uuid,
    role: &str,
    informe: bool,
    par: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_agenda_rdv_participant
            (id, etablissement_id, rdv_id, user_id, role, informe_seulement, ajoute_par_user_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7)
         ON CONFLICT DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(rdv)
    .bind(user)
    .bind(role)
    .bind(informe)
    .bind(par)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Participant au titre de responsable dont le lien ne permet plus d'être sollicité (R-AG13), rendez-vous restreint compris.
async fn responsable_ecarte(
    conn: &mut PgConnection,
    etab: Uuid,
    rdv: &LigneRdv,
    user: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_agenda_rdv_participant p
                         WHERE p.etablissement_id = $1 AND p.rdv_id = $2 AND p.user_id = $3 AND p.role = 'responsable')
            AND NOT EXISTS (SELECT 1 FROM ent_eleve_lien_rubrique c
                             WHERE c.rubrique = 'rendez_vous' AND c.etablissement_id = $1 AND c.user_id = $3 AND c.eleve_id = $4 AND c.autorite_parentale)",
    )
    .bind(etab)
    .bind(rdv.id)
    .bind(user)
    .bind(rdv.eleve_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

/// Avis d'un rendez-vous. Aucun motif saisi n'y figure (minimisation, R-AG25).
async fn aviser(
    conn: &mut PgConnection,
    etab: Uuid,
    rdv: &LigneRdv,
    evt: Uuid,
    user: Uuid,
    famille: bool,
    kind: &'static str,
    titre: &str,
    corps: &str,
    canaux: &'static [&'static str],
) -> Result<(), EntDbError> {
    let eleve = if rdv.restreint { None } else { rdv.eleve_id };
    if famille && responsable_ecarte(&mut *conn, etab, rdv, user).await? {
        return Ok(());
    }
    notifier_personne(
        conn,
        EnvoiAPlanifier {
            etablissement_id: etab,
            user_id: user,
            kind,
            titre,
            corps,
            eleve_id: eleve,
            notification_id: None,
            source_type: "evenement",
            source_id: rdv.id,
            cle_dedup: format!("rdv:{}:{kind}:{evt}:{user}", rdv.id),
            droit_requis: if famille && eleve.is_some() {
                Some("lien")
            } else {
                None
            },
            regroupable: false,
            canaux_voulus: canaux,
        },
        evt,
        Utc::now(),
    )
    .await?;
    Ok(())
}

async fn publier_evt(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    rdv: &LigneRdv,
    nom: &str,
    par: Uuid,
) -> Result<Uuid, EntDbError> {
    let evt = tx
        .publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: nom.to_string(),
            aggregate: AggregateKind::AgendaRdv,
            aggregate_id: rdv.id,
            eleve_id: if rdv.restreint { None } else { rdv.eleve_id },
            payload: json!({ "rdv_id": rdv.id }),
            actor_user_id: Some(par.to_string()),
        })
        .await?;
    Ok(evt.id)
}

async fn participants_actifs(
    conn: &mut PgConnection,
    etab: Uuid,
    rdv: Uuid,
) -> Result<Vec<(Uuid, String, bool)>, EntDbError> {
    sqlx::query_as(
        "SELECT user_id, role, informe_seulement FROM ent_agenda_rdv_participant
          WHERE etablissement_id = $1 AND rdv_id = $2 AND retire_le IS NULL ORDER BY ajoute_le, user_id",
    )
    .bind(etab)
    .bind(rdv)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

mod campagne;
mod campagne_public;

impl PgEnt {
    async fn rdv_relation(
        &self,
        conn: &mut PgConnection,
        a: &Acteur<'_>,
        l: &LigneRdv,
    ) -> Result<Rel, EntDbError> {
        let e = a.etablissement_id;
        if l.hote_user_id == a.user_id {
            return Ok(Rel::Hote);
        }
        let p: Option<bool> = sqlx::query_scalar(
            "SELECT informe_seulement FROM ent_agenda_rdv_participant
              WHERE etablissement_id = $1 AND rdv_id = $2 AND user_id = $3 AND retire_le IS NULL",
        )
        .bind(e)
        .bind(l.id)
        .bind(a.user_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        if let Some(informe) = p {
            // Un responsable écarté (lien rompu, interdiction) perd l'accès tout de suite, sans attendre la révision.
            if responsable_ecarte(conn, e, l, a.user_id).await? {
                return Err(introuvable());
            }
            return Ok(Rel::Participant { informe });
        }
        // Gestionnaire de service : jamais sur une nature restreinte (R-AG7), seulement son service.
        if !l.restreint
            && self
                .a_action_etablissement_conn(
                    conn,
                    e,
                    a.user_id,
                    a.role,
                    Action::AgendaRdvGererService,
                )
                .await?
        {
            if let Some(role_hote) = role_de(conn, e, l.hote_user_id).await? {
                if groupe_service(&role_hote) == groupe_service(a.role) {
                    return Ok(Rel::Gerant);
                }
            }
        }
        Err(introuvable())
    }

    async fn rdv_vue(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        l: &LigneRdv,
        rel: &Rel,
        lecteur: Uuid,
    ) -> Result<RdvVue, EntDbError> {
        let informe = matches!(rel, Rel::Participant { informe: true });
        let (hote_nom,): (Option<String>,) =
            sqlx::query_as("SELECT display_name FROM ent_user WHERE id = $1")
                .bind(l.hote_user_id)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
        let eleve_nom: Option<String> = match l.eleve_id {
            Some(id) => {
                sqlx::query_scalar(
                    "SELECT prenom || ' ' || nom FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?
            }
            None => None,
        };
        let motif_detail = if informe {
            None
        } else {
            ChampsSensibles::depuis_env().ouvrir_opt(
                T_RDV,
                "motif_detail",
                l.id,
                l.motif_detail.clone(),
            )?
        };
        let salle_libelle: Option<String> = match (l.salle_id, informe) {
            (Some(s), false) => sqlx::query_scalar(
                "SELECT libelle FROM ent_salle WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(s)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?,
            _ => None,
        };
        let propositions: Vec<PropositionVue> = if informe || l.statut != "propose" {
            vec![]
        } else {
            let rows: Vec<(Uuid, DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
                "SELECT id, debut, fin FROM ent_agenda_rdv_proposition
                  WHERE etablissement_id = $1 AND rdv_id = $2 AND NOT choisie
                    AND serie = (SELECT max(serie) FROM ent_agenda_rdv_proposition
                                  WHERE etablissement_id = $1 AND rdv_id = $2)
                  ORDER BY rang",
            )
            .bind(etab)
            .bind(l.id)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            rows.into_iter()
                .map(|(id, debut, fin)| PropositionVue { id, debut, fin })
                .collect()
        };
        let mut participants = Vec::new();
        if !informe {
            let voit_tout = matches!(rel, Rel::Hote | Rel::Gerant);
            for (u, role, inf) in participants_actifs(conn, etab, l.id).await? {
                if !voit_tout && (inf || (role == "collegue" && u != lecteur)) {
                    continue;
                }
                let (nom,): (Option<String>,) =
                    sqlx::query_as("SELECT display_name FROM ent_user WHERE id = $1")
                        .bind(u)
                        .fetch_one(&mut *conn)
                        .await
                        .map_err(db)?;
                participants.push(ParticipantRdvVue {
                    user_id: u,
                    nom,
                    role,
                    informe_seulement: inf,
                });
            }
        }
        let motif_dernier_fait: Option<String> = if informe {
            None
        } else {
            sqlx::query_scalar(
                "SELECT motif_public FROM ent_agenda_rdv_fait
                  WHERE etablissement_id = $1 AND rdv_id = $2 AND motif_public IS NOT NULL
                  ORDER BY le DESC, id LIMIT 1",
            )
            .bind(etab)
            .bind(l.id)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?
        };
        Ok(RdvVue {
            id: l.id,
            eleve_id: l.eleve_id,
            eleve_nom,
            nature: l.nature.clone(),
            restreint: l.restreint,
            hote_user_id: l.hote_user_id,
            hote_nom,
            statut: l.statut.clone(),
            initiative: l.initiative.clone(),
            motif_categorie: l.motif_categorie.clone(),
            motif_detail,
            modalite: l.modalite.clone(),
            salle_libelle,
            lieu_texte: if informe { None } else { l.lieu_texte.clone() },
            debut: if informe { None } else { l.debut },
            fin: if informe { None } else { l.fin },
            obligatoire: l.obligatoire,
            propositions,
            participants,
            je_suis_hote: matches!(rel, Rel::Hote),
            informe_seulement: informe,
            motif_dernier_fait,
        })
    }

    /// Contrôles communs aux propositions : lieu, modalité, conflit avec les rendez-vous confirmés de l'hôte,
    /// emploi du temps de l'hôte quand c'est lui qui propose.
    async fn rdv_controler_creneaux(
        &self,
        conn: &mut PgConnection,
        a: &Acteur<'_>,
        hote: Uuid,
        hote_role: &str,
        exclure: Option<Uuid>,
        creneaux: &[CreneauPropose],
        verifier_edt: bool,
    ) -> Result<(), EntDbError> {
        let e = a.etablissement_id;
        for c in creneaux {
            let (pris,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_agenda_rdv
                  WHERE etablissement_id = $1 AND hote_user_id = $2
                    AND statut IN ('confirme', 'honore', 'non_venu') AND debut IS NOT NULL
                    AND ($5::uuid IS NULL OR id <> $5)
                    AND tstzrange(debut, fin) && tstzrange($3, $4))",
            )
            .bind(e)
            .bind(hote)
            .bind(c.debut)
            .bind(c.fin)
            .bind(exclure)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
            if pris {
                return Err(EntDbError::ConflitDossier(
                    "l'hôte a déjà un rendez-vous confirmé sur ce créneau",
                ));
            }
            // Suivi social (socle 36, SOC-221) : un entretien réservé occupe l'agenda, sans dire avec qui ni pourquoi.
            if !self
                .so9_occupation(e, hote, c.debut, c.fin)
                .await?
                .is_empty()
            {
                return Err(EntDbError::ConflitDossier(
                    "l'hôte a déjà un rendez-vous confirmé sur ce créneau",
                ));
            }
            let sante = matches!(Role::parse(hote_role), Some(Role::Psy | Role::Infirmerie));
            if verifier_edt && !sante && hote == a.user_id {
                let tz = crate::agenda::tz_sql("$1");
                let (jd, hd, jf, hf): (NaiveDate, NaiveTime, NaiveDate, NaiveTime) =
                    sqlx::query_as(&format!(
                        "SELECT ($2::timestamptz AT TIME ZONE {tz})::date,
                                ($2::timestamptz AT TIME ZONE {tz})::time,
                                ($3::timestamptz AT TIME ZONE {tz})::date,
                                ($3::timestamptz AT TIME ZONE {tz})::time"
                    ))
                    .bind(e)
                    .bind(c.debut)
                    .bind(c.fin)
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(db)?;
                if jd == jf {
                    let libres = self
                        .edt_plages_libres(
                            a,
                            RessourcePlan::Intervenant(hote),
                            jd,
                            jd,
                            (hf - hd).num_minutes().clamp(5, 600),
                        )
                        .await?;
                    if !libres.iter().any(|p| p.debut <= hd && hf <= p.fin) {
                        return Err(EntDbError::ConflitDossier(
                            "un cours ou une fermeture occupe ce créneau dans l'emploi du temps",
                        ));
                    }
                }
            }
        }
        Ok(())
    }

    async fn rdv_valider_lieu(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        modalite: &Option<String>,
        salle: Option<Uuid>,
        lieu: &Option<String>,
    ) -> Result<(String, Option<String>), EntDbError> {
        let m = modalite.clone().unwrap_or_else(|| "sur_place".into());
        if !MODALITES.contains(&m.as_str()) {
            return Err(invalide("modalité : sur_place, telephone ou visio"));
        }
        if let Some(s) = salle {
            let (ok,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_salle WHERE etablissement_id = $1 AND id = $2 AND actif)",
            )
            .bind(etab)
            .bind(s)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
        }
        let lieu = match lieu.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(t) if t.chars().count() <= 200 => Some(t.to_string()),
            Some(_) => return Err(invalide("lieu : 200 caractères au plus")),
        };
        Ok((m, lieu))
    }

    // ───── AGD-150, 159, 176 : le personnel propose ───────────────────────────────────────────

    /// Le personnel propose 1 à 5 créneaux à la famille (ou à l'élève majeur), ou crée un rendez-vous déjà
    /// convenu. Aucun droit nouveau n'est donné (R-AG9) : l'élève doit être dans le périmètre de l'acteur.
    pub async fn agenda_rdv_proposer(
        &self,
        a: &Acteur<'_>,
        p: ProposerRdv,
    ) -> Result<RdvVue, EntDbError> {
        let e = a.etablissement_id;
        if !self
            .autoriser_eleve(e, a.user_id, a.role, Action::AgendaRdvProposer, p.eleve_id)
            .await?
        {
            return Err(introuvable());
        }
        let maintenant = Utc::now();
        let nature = match p.nature.as_deref() {
            None if p.obligatoire => "convocation".to_string(),
            None => nature_par_defaut(a.role).to_string(),
            Some(n) if NATURES_RDV.contains(&n) => n.to_string(),
            Some(_) => return Err(invalide("nature de rendez-vous inconnue")),
        };
        if !hote_habilite(&nature, a.role) {
            return Err(EntDbError::Forbidden);
        }
        if p.obligatoire {
            if nature_restreinte(&nature) {
                return Err(invalide(
                    "une convocation n'est pas d'une nature restreinte",
                ));
            }
            if !self
                .a_action_etablissement(e, a.user_id, a.role, Action::AgendaRdvConvoquer)
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
        }
        let restreint = nature_restreinte(&nature);
        if !MOTIFS_RDV.contains(&p.motif_categorie.as_str()) {
            return Err(invalide("motif : valeur de la liste courte"));
        }
        let motif_cat = if restreint {
            "autre"
        } else {
            p.motif_categorie.as_str()
        };
        let motif_detail = match p.motif_detail.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(_) if restreint => {
                return Err(invalide(
                    "un rendez-vous restreint ne porte aucun motif : la logistique seule",
                ))
            }
            Some(t) if t.chars().count() <= 200 => Some(t.to_string()),
            Some(_) => return Err(invalide("motif : 200 caractères au plus")),
        };
        valider_creneaux(&p.creneaux, maintenant, p.deja_convenu)?;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let (modalite, lieu) = self
            .rdv_valider_lieu(&mut tx, e, &p.modalite, p.salle_id, &p.lieu_texte)
            .await?;
        // Un hôte à la fois : le verrou précède les contrôles (R-AG4).
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 19))")
            .bind(a.user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        self.rdv_controler_creneaux(
            &mut tx,
            a,
            a.user_id,
            a.role,
            None,
            &p.creneaux,
            !p.deja_convenu,
        )
        .await?;
        // Qui invite-t-on ? Élève majeur : lui seul (R-AG14). Mineur : ses responsables (R-AG12).
        let jour = self.aujourdhui_etablissement(e).await?;
        let eleve_majeur = majeur(&mut tx, e, p.eleve_id, jour).await;
        let compte = compte_eleve(&mut tx, e, p.eleve_id).await?;
        let mut invites = Invites {
            participants: vec![],
            informes: vec![],
        };
        if !eleve_majeur {
            invites = responsables_a_inviter(&mut tx, e, p.eleve_id, None).await?;
            // Nature restreinte : jamais d'information croisée (R-AG7), les responsables du foyer seulement.
            if restreint {
                invites.informes.clear();
            }
        }
        let eleve_invite = compte.filter(|_| eleve_majeur || p.inviter_eleve);
        if eleve_majeur && eleve_invite.is_none() {
            return Err(EntDbError::ConflitDossier(
                "l'élève majeur n'a pas de compte : aucun destinataire joignable",
            ));
        }
        if invites.participants.is_empty() && eleve_invite.is_none() {
            return Err(EntDbError::ConflitDossier(
                "aucun responsable joignable pour cet élève (lien, autorité ou sollicitation)",
            ));
        }
        let id = Uuid::new_v4();
        let scelle = ChampsSensibles::depuis_env().sceller_opt(
            T_RDV,
            "motif_detail",
            id,
            motif_detail.as_deref(),
        )?;
        let premier = &p.creneaux[0];
        let statut = if p.deja_convenu {
            "confirme"
        } else {
            "propose"
        };
        let r = sqlx::query(
            "INSERT INTO ent_agenda_rdv
                (id, etablissement_id, eleve_id, nature, hote_user_id, initiative, demande_par_user_id,
                 motif_categorie, motif_detail, modalite, salle_id, lieu_texte, obligatoire, statut, debut, fin)
             VALUES ($1,$2,$3,$4,$5,'personnel',$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)",
        )
        .bind(id)
        .bind(e)
        .bind(p.eleve_id)
        .bind(&nature)
        .bind(a.user_id)
        .bind(motif_cat)
        .bind(&scelle)
        .bind(&modalite)
        .bind(p.salle_id)
        .bind(&lieu)
        .bind(p.obligatoire)
        .bind(statut)
        .bind(p.deja_convenu.then_some(premier.debut))
        .bind(p.deja_convenu.then_some(premier.fin))
        .execute(&mut *tx)
        .await;
        if let Err(err) = r {
            return Err(if est_exclusion(&err) {
                EntDbError::ConflitDossier("l'hôte a déjà un rendez-vous confirmé sur ce créneau")
            } else {
                db(err)
            });
        }
        if !p.deja_convenu {
            for (i, c) in p.creneaux.iter().enumerate() {
                sqlx::query(
                    "INSERT INTO ent_agenda_rdv_proposition (id, etablissement_id, rdv_id, serie, rang, debut, fin)
                     VALUES ($1,$2,$3,1,$4,$5,$6)",
                )
                .bind(Uuid::new_v4())
                .bind(e)
                .bind(id)
                .bind((i + 1) as i16)
                .bind(c.debut)
                .bind(c.fin)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        for u in &invites.participants {
            inserer_participant(&mut tx, e, id, *u, "responsable", false, a.user_id).await?;
        }
        for u in &invites.informes {
            inserer_participant(&mut tx, e, id, *u, "responsable", true, a.user_id).await?;
        }
        if let Some(u) = eleve_invite {
            inserer_participant(&mut tx, e, id, u, "eleve", false, a.user_id).await?;
        }
        fait(
            &mut tx,
            e,
            id,
            if p.deja_convenu {
                "confirme"
            } else {
                "propose"
            },
            Some(a.user_id),
            None,
        )
        .await?;
        let l = charger(&mut tx, e, id, false).await?;
        let evt = publier_evt(
            &mut tx,
            e,
            &l,
            if p.deja_convenu {
                "agenda.rdv_confirme"
            } else {
                "agenda.rdv_propose"
            },
            a.user_id,
        )
        .await?;
        let (hote_nom,): (Option<String>,) =
            sqlx::query_as("SELECT display_name FROM ent_user WHERE id = $1")
                .bind(a.user_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        let hote_nom = hote_nom.unwrap_or_else(|| "un membre de l'équipe".into());
        for u in invites.participants.iter().copied().chain(eleve_invite) {
            if p.deja_convenu {
                let q = quand_txt(&mut tx, e, premier.debut).await?;
                aviser(
                    &mut tx,
                    e,
                    &l,
                    evt,
                    u,
                    true,
                    "rendezvous_confirme",
                    "Rendez-vous confirmé",
                    &format!("Rendez-vous avec {hote_nom} le {q}."),
                    &["email", "push"],
                )
                .await?;
            } else {
                aviser(
                    &mut tx,
                    e,
                    &l,
                    evt,
                    u,
                    true,
                    "rendezvous_propose",
                    if p.obligatoire {
                        "Convocation à un rendez-vous"
                    } else {
                        "Proposition de rendez-vous"
                    },
                    &format!(
                        "{hote_nom} vous propose {} créneau(x) de rendez-vous : choisissez-en un.",
                        p.creneaux.len()
                    ),
                    &["email", "push"],
                )
                .await?;
            }
        }
        for u in &invites.informes {
            aviser(
                &mut tx,
                e,
                &l,
                evt,
                *u,
                true,
                "rendezvous_autre_parent_informe",
                "Rendez-vous concernant votre enfant",
                &format!("Un rendez-vous a été proposé avec {hote_nom} à propos de votre enfant."),
                &["push"],
            )
            .await?;
        }
        let rel = Rel::Hote;
        let vue = self.rdv_vue(&mut tx, e, &l, &rel, a.user_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    // ───── AGD-151 : la famille ou l'élève demande ───────────────────────────────────────────

    pub async fn agenda_rdv_demander(
        &self,
        a: &Acteur<'_>,
        d: DemanderRdv,
    ) -> Result<RdvVue, EntDbError> {
        let e = a.etablissement_id;
        let role = Role::parse(a.role);
        if !matches!(role, Some(Role::Parent | Role::Eleve)) {
            return Err(EntDbError::Forbidden);
        }
        if !MOTIFS_RDV.contains(&d.motif_categorie.as_str()) {
            return Err(invalide("motif : valeur de la liste courte"));
        }
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        // Qui demande, et pour quel élève ?
        let initiative = if role == Some(Role::Parent) {
            let (ok,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_rendez_vous
                  WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3 AND autorite_parentale)",
            )
            .bind(e)
            .bind(a.user_id)
            .bind(d.eleve_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
            "famille"
        } else {
            let (ok,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_eleve_compte
                  WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3)",
            )
            .bind(e)
            .bind(a.user_id)
            .bind(d.eleve_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
            "eleve"
        };
        // L'hôte : un membre du personnel qui peut lui-même recevoir une demande sur cet élève (R-AG9).
        let Some(hote_role) = role_de(&mut tx, e, d.hote_user_id).await? else {
            return Err(introuvable());
        };
        if matches!(
            Role::parse(&hote_role),
            None | Some(Role::Parent | Role::Eleve)
        ) {
            return Err(introuvable());
        }
        if !self
            .autoriser_eleve(
                e,
                d.hote_user_id,
                &hote_role,
                Action::AgendaRdvProposer,
                d.eleve_id,
            )
            .await?
        {
            return Err(introuvable());
        }
        let nature = nature_par_defaut(&hote_role);
        let restreint = nature_restreinte(nature);
        let motif_detail = match d.motif_detail.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(_) if restreint => {
                return Err(invalide(
                    "un rendez-vous restreint ne porte aucun motif : la logistique seule",
                ))
            }
            Some(t) if t.chars().count() <= 200 => Some(t.to_string()),
            Some(_) => return Err(invalide("motif : 200 caractères au plus")),
        };
        let (modalite, _) = self
            .rdv_valider_lieu(&mut tx, e, &d.modalite, None, &None)
            .await?;
        // Plafonds anti-abus (R-AG24).
        let (par_hote, total): (i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE hote_user_id = $3), count(*) FROM ent_agenda_rdv
              WHERE etablissement_id = $1 AND demande_par_user_id = $2 AND statut IN ('demande', 'propose')",
        )
        .bind(e)
        .bind(a.user_id)
        .bind(d.hote_user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let plafond = crate::structure_etab::structure::entier(
            &mut tx,
            e,
            "rendezvous.demandes_par_personne",
        )
        .await?;
        if par_hote >= plafond || total >= plafond * PLAFOND_TOTAL_PAR_PLAFOND {
            return Err(EntDbError::ConflitDossier(
                "trop de demandes de rendez-vous en attente : attendez une réponse ou annulez-en une",
            ));
        }
        // Participants : jamais d'information croisée sur une nature restreinte (le demandeur seul).
        let jour = self.aujourdhui_etablissement(e).await?;
        let eleve_majeur = majeur(&mut tx, e, d.eleve_id, jour).await;
        let mut participants: Vec<Uuid> = vec![a.user_id];
        let mut informes: Vec<Uuid> = vec![];
        if initiative == "famille" && !restreint {
            let inv = responsables_a_inviter(&mut tx, e, d.eleve_id, Some(a.user_id)).await?;
            participants = inv.participants;
            informes = inv.informes;
        } else if initiative == "eleve" && !restreint && !eleve_majeur {
            // Élève mineur : ses responsables sont informés de l'existence (sans heure ni lieu).
            let inv = responsables_a_inviter(&mut tx, e, d.eleve_id, None).await?;
            informes = inv.participants;
        }
        let id = Uuid::new_v4();
        let scelle = ChampsSensibles::depuis_env().sceller_opt(
            T_RDV,
            "motif_detail",
            id,
            motif_detail.as_deref(),
        )?;
        sqlx::query(
            "INSERT INTO ent_agenda_rdv
                (id, etablissement_id, eleve_id, nature, hote_user_id, initiative, demande_par_user_id,
                 motif_categorie, motif_detail, modalite, accessibilite, interprete, statut)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,'demande')",
        )
        .bind(id)
        .bind(e)
        .bind(d.eleve_id)
        .bind(nature)
        .bind(d.hote_user_id)
        .bind(initiative)
        .bind(a.user_id)
        .bind(if restreint { "autre" } else { d.motif_categorie.as_str() })
        .bind(&scelle)
        .bind(&modalite)
        .bind(d.accessibilite)
        .bind(d.interprete)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for u in &participants {
            let r = if initiative == "eleve" && *u == a.user_id {
                "eleve"
            } else {
                "responsable"
            };
            inserer_participant(&mut tx, e, id, *u, r, false, a.user_id).await?;
        }
        for u in &informes {
            inserer_participant(&mut tx, e, id, *u, "responsable", true, a.user_id).await?;
        }
        fait(&mut tx, e, id, "demande", Some(a.user_id), None).await?;
        let l = charger(&mut tx, e, id, false).await?;
        let evt = publier_evt(&mut tx, e, &l, "agenda.rdv_demande", a.user_id).await?;
        aviser(
            &mut tx,
            e,
            &l,
            evt,
            d.hote_user_id,
            false,
            "rendezvous_demande",
            "Demande de rendez-vous",
            "Une famille demande un rendez-vous : répondez par des créneaux ou refusez.",
            &["push"],
        )
        .await?;
        for u in participants.iter().filter(|u| **u != a.user_id) {
            aviser(&mut tx, e, &l, evt, *u, true, "rendezvous_autre_parent_informe", "Demande de rendez-vous",
                "Une demande de rendez-vous concernant votre enfant a été déposée dans votre foyer.",
                &["push"]).await?;
        }
        for u in &informes {
            aviser(
                &mut tx,
                e,
                &l,
                evt,
                *u,
                true,
                "rendezvous_autre_parent_informe",
                "Demande de rendez-vous",
                "Une demande de rendez-vous concernant votre enfant a été déposée.",
                &["push"],
            )
            .await?;
        }
        let rel = Rel::Participant { informe: false };
        let vue = self.rdv_vue(&mut tx, e, &l, &rel, a.user_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    // ───── AGD-153, 161, 171, 177 : l'hôte propose des créneaux (réponse, report, suite) ────────

    pub async fn agenda_rdv_proposer_creneaux(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        p: ProposerCreneaux,
    ) -> Result<RdvVue, EntDbError> {
        let e = a.etablissement_id;
        let maintenant = Utc::now();
        valider_creneaux(&p.creneaux, maintenant, false)?;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let l = charger(&mut tx, e, id, true).await?;
        let rel = self.rdv_relation(&mut tx, a, &l).await?;
        if !matches!(rel, Rel::Hote | Rel::Gerant) {
            return Err(introuvable());
        }
        if !matches!(
            l.statut.as_str(),
            "demande" | "propose" | "confirme" | "a_revoir"
        ) {
            return Err(EntDbError::ConflitDossier(
                "ce rendez-vous n'accepte plus de proposition",
            ));
        }
        let actifs = participants_actifs(&mut tx, e, id).await?;
        if !actifs.iter().any(|(_, _, inf)| !inf) {
            return Err(EntDbError::ConflitDossier(
                "plus aucun participant joignable : ce rendez-vous est à revoir avec l'organisateur",
            ));
        }
        let hote_role = role_de(&mut tx, e, l.hote_user_id)
            .await?
            .unwrap_or_default();
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 19))")
            .bind(l.hote_user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        self.rdv_controler_creneaux(
            &mut tx,
            a,
            l.hote_user_id,
            &hote_role,
            Some(id),
            &p.creneaux,
            true,
        )
        .await?;
        let (modalite, lieu) = self
            .rdv_valider_lieu(
                &mut tx,
                e,
                &p.modalite.clone().or(Some(l.modalite.clone())),
                p.salle_id.or(l.salle_id),
                &p.lieu_texte.clone().or(l.lieu_texte.clone()),
            )
            .await?;
        let report = l.statut == "confirme";
        let (serie,): (i32,) = sqlx::query_as(
            "SELECT COALESCE(max(serie), 0) + 1 FROM ent_agenda_rdv_proposition
              WHERE etablissement_id = $1 AND rdv_id = $2",
        )
        .bind(e)
        .bind(id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        for (i, c) in p.creneaux.iter().enumerate() {
            sqlx::query(
                "INSERT INTO ent_agenda_rdv_proposition (id, etablissement_id, rdv_id, serie, rang, debut, fin)
                 VALUES ($1,$2,$3,$4,$5,$6,$7)",
            )
            .bind(Uuid::new_v4())
            .bind(e)
            .bind(id)
            .bind(serie)
            .bind((i + 1) as i16)
            .bind(c.debut)
            .bind(c.fin)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        sqlx::query(
            "UPDATE ent_agenda_rdv SET statut = 'propose', report_de_debut = CASE WHEN $3 THEN debut ELSE report_de_debut END,
                    debut = NULL, fin = NULL, modalite = $4, salle_id = $5, lieu_texte = $6,
                    version = version + 1, updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(id)
        .bind(report)
        .bind(&modalite)
        .bind(p.salle_id.or(l.salle_id))
        .bind(&lieu)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        fait(
            &mut tx,
            e,
            id,
            if report { "reporte" } else { "propose" },
            Some(a.user_id),
            None,
        )
        .await?;
        let l2 = charger(&mut tx, e, id, false).await?;
        let evt = publier_evt(
            &mut tx,
            e,
            &l2,
            if report {
                "agenda.rdv_reporte"
            } else {
                "agenda.rdv_propose"
            },
            a.user_id,
        )
        .await?;
        let (hote_nom,): (Option<String>,) =
            sqlx::query_as("SELECT display_name FROM ent_user WHERE id = $1")
                .bind(l.hote_user_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        let hote_nom = hote_nom.unwrap_or_else(|| "l'hôte".into());
        for (u, _, inf) in &actifs {
            if *inf {
                continue;
            }
            aviser(
                &mut tx,
                e,
                &l2,
                evt,
                *u,
                true,
                if report {
                    "rendezvous_reporte"
                } else {
                    "rendezvous_propose"
                },
                if report {
                    "Rendez-vous à reporter"
                } else {
                    "Proposition de rendez-vous"
                },
                &format!(
                    "{hote_nom} propose {} nouveau(x) créneau(x) : choisissez-en un.",
                    p.creneaux.len()
                ),
                &["email", "push"],
            )
            .await?;
        }
        let vue = self.rdv_vue(&mut tx, e, &l2, &rel, a.user_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    // ───── AGD-154 : refuser une demande ────────────────────────────────────────────────────

    pub async fn agenda_rdv_refuser(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        m: MotifRdv,
    ) -> Result<RdvVue, EntDbError> {
        let e = a.etablissement_id;
        let motif = nettoyer(&m.motif, 300, "motif : 1 à 300 caractères")?;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let l = charger(&mut tx, e, id, true).await?;
        let rel = self.rdv_relation(&mut tx, a, &l).await?;
        if !matches!(rel, Rel::Hote | Rel::Gerant) {
            return Err(introuvable());
        }
        if l.statut != "demande" {
            return Err(EntDbError::ConflitDossier(
                "seule une demande peut être refusée",
            ));
        }
        sqlx::query(
            "UPDATE ent_agenda_rdv SET statut = 'refuse', version = version + 1, updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        fait(&mut tx, e, id, "refuse", Some(a.user_id), Some(&motif)).await?;
        let l2 = charger(&mut tx, e, id, false).await?;
        let evt = publier_evt(&mut tx, e, &l2, "agenda.rdv_refuse", a.user_id).await?;
        for (u, _, inf) in participants_actifs(&mut tx, e, id).await? {
            if inf {
                continue;
            }
            aviser(&mut tx, e, &l2, evt, u, true, "rendezvous_refuse", "Demande de rendez-vous refusée",
                &format!("Votre demande n'a pas pu être acceptée : {motif}. Vous pouvez écrire par la messagerie."),
                &["email", "push"]).await?;
        }
        let vue = self.rdv_vue(&mut tx, e, &l2, &rel, a.user_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    // ───── AGD-156 : choisir un créneau ─────────────────────────────────────────────────────

    pub async fn agenda_rdv_choisir(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        c: ChoixCreneau,
    ) -> Result<RdvVue, EntDbError> {
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        // Le verrou de la ligne sérialise deux responsables qui choisissent en même temps (R-AG4).
        let l = charger(&mut tx, e, id, true).await?;
        let rel = self.rdv_relation(&mut tx, a, &l).await?;
        if !matches!(rel, Rel::Participant { informe: false }) {
            return Err(introuvable());
        }
        if l.statut != "propose" {
            return Err(EntDbError::ConflitDossier(
                "ce rendez-vous n'attend plus de choix (déjà confirmé, annulé ou modifié)",
            ));
        }
        let prop: Option<(DateTime<Utc>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT debut, fin FROM ent_agenda_rdv_proposition
              WHERE etablissement_id = $1 AND rdv_id = $2 AND id = $3 AND NOT choisie
                AND serie = (SELECT max(serie) FROM ent_agenda_rdv_proposition
                              WHERE etablissement_id = $1 AND rdv_id = $2)",
        )
        .bind(e)
        .bind(id)
        .bind(c.proposition_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((debut, fin)) = prop else {
            return Err(introuvable());
        };
        let choix =
            crate::structure_etab::structure::entier(&mut tx, e, "rendezvous.choix_heures").await?;
        if debut < Utc::now() + Duration::hours(choix) {
            return Err(EntDbError::ConflitDossier(
                "ce créneau est trop proche ou passé : demandez d'autres créneaux",
            ));
        }
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 19))")
            .bind(l.hote_user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let r = sqlx::query(
            "UPDATE ent_agenda_rdv SET statut = 'confirme', debut = $3, fin = $4, report_de_debut = NULL,
                    version = version + 1, updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(id)
        .bind(debut)
        .bind(fin)
        .execute(&mut *tx)
        .await;
        if let Err(err) = r {
            return Err(if est_exclusion(&err) {
                EntDbError::ConflitDossier(
                    "ce créneau n'est plus disponible : choisissez-en un autre",
                )
            } else {
                db(err)
            });
        }
        sqlx::query(
            "UPDATE ent_agenda_rdv_proposition SET choisie = true WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(c.proposition_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        fait(&mut tx, e, id, "confirme", Some(a.user_id), None).await?;
        let l2 = charger(&mut tx, e, id, false).await?;
        let evt = publier_evt(&mut tx, e, &l2, "agenda.rdv_confirme", a.user_id).await?;
        let quand = quand_txt(&mut tx, e, debut).await?;
        aviser(
            &mut tx,
            e,
            &l2,
            evt,
            l.hote_user_id,
            false,
            "rendezvous_confirme",
            "Rendez-vous confirmé",
            &format!("Rendez-vous confirmé le {quand}."),
            &["email", "push"],
        )
        .await?;
        for (u, _, inf) in participants_actifs(&mut tx, e, id).await? {
            if inf || u == a.user_id {
                continue;
            }
            aviser(
                &mut tx,
                e,
                &l2,
                evt,
                u,
                true,
                "rendezvous_confirme",
                "Rendez-vous confirmé",
                &format!("Rendez-vous confirmé le {quand}."),
                &["push"],
            )
            .await?;
        }
        let vue = self.rdv_vue(&mut tx, e, &l2, &rel, a.user_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    // ───── AGD-162, 163 : annuler ───────────────────────────────────────────────────────────

    /// Un participant annule jusqu'à `DELAI_ANNULATION_FAMILLE_HEURES` avant ; au-delà, il prévient d'un
    /// empêchement (`agenda_rdv_empechement`). L'hôte ou son gestionnaire annule avec un motif obligatoire,
    /// communiqué ; le jour même, l'avis part aussi par SMS (R-AG27). Rien n'est supprimé (piège 5).
    pub async fn agenda_rdv_annuler(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        m: Option<MotifRdv>,
    ) -> Result<RdvVue, EntDbError> {
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let l = charger(&mut tx, e, id, true).await?;
        let rel = self.rdv_relation(&mut tx, a, &l).await?;
        if !matches!(
            l.statut.as_str(),
            "demande" | "propose" | "confirme" | "a_revoir"
        ) {
            return Err(EntDbError::ConflitDossier(
                "ce rendez-vous ne peut plus être annulé",
            ));
        }
        let par_hote = matches!(rel, Rel::Hote | Rel::Gerant);
        let motif = match (&m, par_hote) {
            (Some(m), _) if !m.motif.trim().is_empty() => {
                Some(nettoyer(&m.motif, 300, "motif : 1 à 300 caractères")?)
            }
            (_, true) => return Err(invalide("l'annulation par l'établissement exige un motif")),
            _ => None,
        };
        if matches!(rel, Rel::Participant { informe: true }) {
            return Err(introuvable());
        }
        if !par_hote && l.statut == "confirme" {
            if let Some(d) = l.debut {
                let heures = crate::structure_etab::structure::entier(
                    &mut tx,
                    e,
                    "rendezvous.annulation_famille_heures",
                )
                .await?;
                if d < Utc::now() + Duration::hours(heures) {
                    return Err(EntDbError::ConflitDossier(
                        "trop tard pour annuler : prévenez d'un empêchement",
                    ));
                }
            }
        }
        sqlx::query(
            "UPDATE ent_agenda_rdv SET statut = 'annule', version = version + 1, updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        fait(
            &mut tx,
            e,
            id,
            if par_hote {
                "annule_hote"
            } else {
                "annule_participant"
            },
            Some(a.user_id),
            motif.as_deref(),
        )
        .await?;
        let l2 = charger(&mut tx, e, id, false).await?;
        let evt = publier_evt(&mut tx, e, &l2, "agenda.rdv_annule", a.user_id).await?;
        // Jour même ? (heure de l'établissement)
        let jour_meme = match l.debut {
            Some(d) => {
                let tz = crate::agenda::tz_sql("$1");
                let (b,): (bool,) = sqlx::query_as(&format!(
                    "SELECT ($2::timestamptz AT TIME ZONE {tz})::date = (now() AT TIME ZONE {tz})::date"
                ))
                .bind(e)
                .bind(d)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                b
            }
            None => false,
        };
        let suite_motif = motif
            .as_deref()
            .map(|t| format!(" Motif : {t}."))
            .unwrap_or_default();
        let quand = match l.debut {
            Some(d) => format!(" du {}", quand_txt(&mut tx, e, d).await?),
            None => String::new(),
        };
        if par_hote {
            let canaux: &'static [&'static str] = if jour_meme {
                &["email", "sms", "push"]
            } else {
                &["email", "push"]
            };
            for (u, _, inf) in participants_actifs(&mut tx, e, id).await? {
                if inf {
                    continue;
                }
                aviser(
                    &mut tx,
                    e,
                    &l2,
                    evt,
                    u,
                    true,
                    "rendezvous_annule",
                    "Rendez-vous annulé",
                    &format!("Le rendez-vous{quand} est annulé par l'établissement.{suite_motif}"),
                    canaux,
                )
                .await?;
            }
        } else {
            aviser(
                &mut tx,
                e,
                &l2,
                evt,
                l.hote_user_id,
                false,
                "rendezvous_annule",
                "Rendez-vous annulé",
                &format!("Le rendez-vous{quand} est annulé par la famille."),
                &["email", "push"],
            )
            .await?;
        }
        let vue = self.rdv_vue(&mut tx, e, &l2, &rel, a.user_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    // ───── AGD-164 : empêchement ou retard ─────────────────────────────────────────────────

    /// Prévient l'autre côté d'un empêchement ou d'un retard. Le créneau reste marqué « empêché » ; rien n'est
    /// annulé (l'hôte décide de la suite).
    pub async fn agenda_rdv_empechement(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        m: MotifRdv,
    ) -> Result<RdvVue, EntDbError> {
        let e = a.etablissement_id;
        let motif = nettoyer(&m.motif, 300, "précision : 1 à 300 caractères")?;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let l = charger(&mut tx, e, id, true).await?;
        let rel = self.rdv_relation(&mut tx, a, &l).await?;
        if matches!(rel, Rel::Participant { informe: true } | Rel::Gerant) {
            return Err(introuvable());
        }
        if l.statut != "confirme" {
            return Err(EntDbError::ConflitDossier(
                "seul un rendez-vous confirmé peut être empêché",
            ));
        }
        sqlx::query("UPDATE ent_agenda_rdv SET empeche_le = now(), updated_at = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(e)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        fait(&mut tx, e, id, "empechement", Some(a.user_id), Some(&motif)).await?;
        let l2 = charger(&mut tx, e, id, false).await?;
        let evt = publier_evt(&mut tx, e, &l2, "agenda.rdv_empechement", a.user_id).await?;
        if matches!(rel, Rel::Hote) {
            for (u, _, inf) in participants_actifs(&mut tx, e, id).await? {
                if inf {
                    continue;
                }
                aviser(
                    &mut tx,
                    e,
                    &l2,
                    evt,
                    u,
                    true,
                    "rendezvous_empechement",
                    "Rendez-vous : empêchement ou retard",
                    &format!(
                        "Votre interlocuteur prévient d'un empêchement ou d'un retard : {motif}."
                    ),
                    &["push"],
                )
                .await?;
            }
        } else {
            aviser(
                &mut tx,
                e,
                &l2,
                evt,
                l.hote_user_id,
                false,
                "rendezvous_empechement",
                "Rendez-vous : empêchement",
                "Un participant prévient d'un empêchement ou d'un retard.",
                &["push"],
            )
            .await?;
        }
        let vue = self.rdv_vue(&mut tx, e, &l2, &rel, a.user_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    // ───── AGD-169 : honoré / non venu ───────────────────────────────────────────────────────

    pub async fn agenda_rdv_marquer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        m: MarquerRdv,
    ) -> Result<RdvVue, EntDbError> {
        let e = a.etablissement_id;
        if !matches!(m.issue.as_str(), "honore" | "non_venu") {
            return Err(invalide("issue : honore ou non_venu"));
        }
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let l = charger(&mut tx, e, id, true).await?;
        let rel = self.rdv_relation(&mut tx, a, &l).await?;
        if !matches!(rel, Rel::Hote | Rel::Gerant) {
            return Err(introuvable());
        }
        let Some(debut) = l.debut.filter(|_| l.statut == "confirme") else {
            return Err(EntDbError::ConflitDossier(
                "seul un rendez-vous confirmé se marque",
            ));
        };
        if debut > Utc::now() {
            return Err(EntDbError::ConflitDossier(
                "le rendez-vous n'a pas encore commencé",
            ));
        }
        sqlx::query(
            "UPDATE ent_agenda_rdv SET statut = $3, version = version + 1, updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(id)
        .bind(&m.issue)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        fait(&mut tx, e, id, &m.issue, Some(a.user_id), None).await?;
        let l2 = charger(&mut tx, e, id, false).await?;
        publier_evt(
            &mut tx,
            e,
            &l2,
            if m.issue == "honore" {
                "agenda.rdv_honore"
            } else {
                "agenda.rdv_non_venu"
            },
            a.user_id,
        )
        .await?;
        let vue = self.rdv_vue(&mut tx, e, &l2, &rel, a.user_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    // ───── AGD-170 : la suite (privée au service, chiffrée) ─────────────────────────────────

    pub async fn agenda_rdv_noter_suite(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: SuiteRdv,
    ) -> Result<(), EntDbError> {
        let e = a.etablissement_id;
        let texte = nettoyer(&s.texte, 400, "suite : 1 à 400 caractères")?;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let l = charger(&mut tx, e, id, false).await?;
        let rel = self.rdv_relation(&mut tx, a, &l).await?;
        if !matches!(rel, Rel::Hote | Rel::Gerant) {
            return Err(introuvable());
        }
        if !matches!(l.statut.as_str(), "confirme" | "honore" | "non_venu") {
            return Err(EntDbError::ConflitDossier(
                "la suite se note après un rendez-vous confirmé",
            ));
        }
        let sid = Uuid::new_v4();
        let scelle = ChampsSensibles::depuis_env().sceller(T_SUITE, "texte", sid, &texte)?;
        sqlx::query(
            "INSERT INTO ent_agenda_rdv_suite (id, etablissement_id, rdv_id, texte, redige_par_user_id)
             VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(sid)
        .bind(e)
        .bind(id)
        .bind(&scelle)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ───── AGD-165 : ajouter un participant ─────────────────────────────────────────────────

    /// L'hôte ajoute un collègue (qui lit le rendez-vous), l'élève (compte) ou un responsable (règles R-AG12 :
    /// jamais un responsable sous interdiction ni sollicitation fermée, jamais à la place d'un majeur).
    pub async fn agenda_rdv_ajouter_participant(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        p: AjouterParticipantRdv,
    ) -> Result<RdvVue, EntDbError> {
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let l = charger(&mut tx, e, id, true).await?;
        let rel = self.rdv_relation(&mut tx, a, &l).await?;
        if !matches!(rel, Rel::Hote | Rel::Gerant) {
            return Err(introuvable());
        }
        if matches!(
            l.statut.as_str(),
            "annule" | "refuse" | "honore" | "non_venu"
        ) {
            return Err(EntDbError::ConflitDossier("ce rendez-vous est clos"));
        }
        let Some(role) = role_de(&mut tx, e, p.user_id).await? else {
            return Err(introuvable());
        };
        let (r, informe) = match Role::parse(&role) {
            Some(Role::Parent) => {
                let Some(eleve) = l.eleve_id else {
                    return Err(introuvable());
                };
                if l.restreint {
                    return Err(EntDbError::Forbidden);
                }
                let jour = self.aujourdhui_etablissement(e).await?;
                if majeur(&mut tx, e, eleve, jour).await {
                    return Err(EntDbError::ConflitDossier(
                        "élève majeur : ses responsables ne sont invités que sur son choix",
                    ));
                }
                // Le foyer du rendez-vous est celui de son premier responsable participant ; un responsable d'un
                // autre foyer est seulement informé, sans heure ni lieu (R-AG12).
                let deja = participants_actifs(&mut tx, e, id).await?;
                let ancre = deja
                    .iter()
                    .find(|(_, r, i)| r == "responsable" && !*i)
                    .map(|(u, _, _)| *u);
                let inv = responsables_a_inviter(&mut tx, e, eleve, ancre).await?;
                let meme_foyer = inv.participants.contains(&p.user_id);
                if !meme_foyer && !inv.informes.contains(&p.user_id) {
                    return Err(EntDbError::ConflitDossier(
                        "ce responsable ne peut pas être invité (lien, autorité, interdiction ou sollicitation)",
                    ));
                }
                ("responsable", !meme_foyer)
            }
            Some(Role::Eleve) => {
                let Some(eleve) = l.eleve_id else {
                    return Err(introuvable());
                };
                if compte_eleve(&mut tx, e, eleve).await? != Some(p.user_id) {
                    return Err(introuvable());
                }
                ("eleve", false)
            }
            Some(_) => {
                if l.restreint {
                    return Err(EntDbError::Forbidden);
                }
                ("collegue", false)
            }
            None => return Err(introuvable()),
        };
        inserer_participant(&mut tx, e, id, p.user_id, r, informe, a.user_id).await?;
        fait(&mut tx, e, id, "participant_ajoute", Some(a.user_id), None).await?;
        let evt = publier_evt(&mut tx, e, &l, "agenda.rdv_participant_ajoute", a.user_id).await?;
        let (corps, titre) = if informe {
            (
                "Un rendez-vous concernant votre enfant a été prévu.".to_string(),
                "Rendez-vous concernant votre enfant",
            )
        } else {
            (
                "Vous êtes invité(e) à un rendez-vous : ouvrez-le pour le consulter.".to_string(),
                "Invitation à un rendez-vous",
            )
        };
        aviser(
            &mut tx,
            e,
            &l,
            evt,
            p.user_id,
            r != "collegue",
            "rendezvous_invitation",
            titre,
            &corps,
            &["push"],
        )
        .await?;
        let vue = self.rdv_vue(&mut tx, e, &l, &rel, a.user_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(vue)
    }

    // ───── Lectures ──────────────────────────────────────────────────────────────────────────

    /// Mes rendez-vous (hôte ou participant), les 60 derniers jours et à venir (AGD-173).
    pub async fn agenda_rdv_miens(&self, a: &Acteur<'_>) -> Result<Vec<RdvVue>, EntDbError> {
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let ids: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT r.id FROM ent_agenda_rdv r
              WHERE r.etablissement_id = $1
                AND (r.hote_user_id = $2
                     OR EXISTS (SELECT 1 FROM ent_agenda_rdv_participant p
                                 WHERE p.etablissement_id = r.etablissement_id AND p.rdv_id = r.id
                                   AND p.user_id = $2 AND p.retire_le IS NULL))
                AND COALESCE(r.debut, r.created_at) >= now() - interval '60 days'
              ORDER BY COALESCE(r.debut, r.created_at) DESC, r.id LIMIT 200",
        )
        .bind(e)
        .bind(a.user_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (id,) in ids {
            let l = charger(&mut tx, e, id, false).await?;
            // Écarté de ce seul rendez-vous (interdiction, lien rompu) : il disparaît, les autres restent.
            let rel = match self.rdv_relation(&mut tx, a, &l).await {
                Ok(rel) => rel,
                Err(EntDbError::Domain(domain_eleve::DomainError::NotFound)) => continue,
                Err(erreur) => return Err(erreur),
            };
            out.push(self.rdv_vue(&mut tx, e, &l, &rel, a.user_id).await?);
        }
        Ok(out)
    }

    /// Un rendez-vous, projeté selon le lecteur ; 404 pour tout autre (autre établissement compris).
    pub async fn agenda_rdv_lire(&self, a: &Acteur<'_>, id: Uuid) -> Result<RdvVue, EntDbError> {
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let l = charger(&mut tx, e, id, false).await?;
        let rel = self.rdv_relation(&mut tx, a, &l).await?;
        self.rdv_vue(&mut tx, e, &l, &rel, a.user_id).await
    }

    /// Fiche de l'hôte (AGD-175, AGD-172) : faits, suites et rendez-vous précédents de cet élève **avec cet
    /// hôte ou son service** (jamais ceux d'un autre service, jamais un restreint d'un autre). Aucun droit
    /// nouveau (R-AG9) : pas de notes ni d'assiduité ici.
    pub async fn agenda_rdv_fiche(&self, a: &Acteur<'_>, id: Uuid) -> Result<FicheRdv, EntDbError> {
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let l = charger(&mut tx, e, id, false).await?;
        let rel = self.rdv_relation(&mut tx, a, &l).await?;
        if !matches!(rel, Rel::Hote | Rel::Gerant) {
            return Err(introuvable());
        }
        let rdv = self.rdv_vue(&mut tx, e, &l, &rel, a.user_id).await?;
        let faits: Vec<(String, DateTime<Utc>, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT f.fait, f.le, u.display_name, f.motif_public FROM ent_agenda_rdv_fait f
               LEFT JOIN ent_user u ON u.id = f.par_user_id
              WHERE f.etablissement_id = $1 AND f.rdv_id = $2 ORDER BY f.le, f.id",
        )
        .bind(e)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let suites_s: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, texte FROM ent_agenda_rdv_suite WHERE etablissement_id = $1 AND rdv_id = $2 ORDER BY le, id",
        )
        .bind(e)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ch = ChampsSensibles::depuis_env();
        let mut suites = Vec::new();
        for (sid, t) in suites_s {
            suites.push(ch.ouvrir(T_SUITE, "texte", sid, &t)?);
        }
        let mut precedents = Vec::new();
        if let Some(eleve) = l.eleve_id {
            let hote_role = role_de(&mut tx, e, l.hote_user_id)
                .await?
                .unwrap_or_default();
            let autres: Vec<(Uuid,)> = sqlx::query_as(
                "SELECT r.id FROM ent_agenda_rdv r
                   JOIN ent_membership m ON m.etablissement_id = r.etablissement_id AND m.user_id = r.hote_user_id
                  WHERE r.etablissement_id = $1 AND r.eleve_id = $2 AND r.id <> $3
                    AND NOT r.restreint
                    AND (r.hote_user_id = $4
                         OR CASE m.role WHEN 'admin' THEN 'direction' WHEN 'administratif' THEN 'direction' ELSE m.role END = $5)
                  ORDER BY COALESCE(r.debut, r.created_at) DESC LIMIT 20",
            )
            .bind(e)
            .bind(eleve)
            .bind(id)
            .bind(l.hote_user_id)
            .bind(groupe_service(&hote_role))
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for (pid,) in autres {
                let pl = charger(&mut tx, e, pid, false).await?;
                precedents.push(
                    self.rdv_vue(&mut tx, e, &pl, &Rel::Gerant, a.user_id)
                        .await?,
                );
            }
        }
        Ok(FicheRdv {
            rdv,
            faits: faits
                .into_iter()
                .map(|(fait, le, par_nom, motif_public)| FaitRdvVue {
                    fait,
                    le,
                    par_nom,
                    motif_public,
                })
                .collect(),
            suites,
            precedents,
        })
    }

    // ───── R-AG13 : liens rompus, élève parti ───────────────────────────────────────────────

    /// AG4 : rappel des rendez-vous confirmés à venir, au délai de l'établissement (`rendezvous.rappel_heures`, 0 : aucun).
    /// Une fois par date : un rendez-vous reporté est rappelé de nouveau. Le texte ne nomme ni motif ni hôte.
    pub async fn agenda_rappels_rdv(
        &self,
        maintenant: DateTime<Utc>,
        etablissement: Option<Uuid>,
    ) -> Result<usize, EntDbError> {
        let etabs = match etablissement {
            Some(e) => vec![e],
            None => crate::tenant_tx::etablissements_systeme(
                self.pool(),
                crate::tenant_tx::ContexteSysteme::JobPlanifie("rappels_rdv"),
            )
            .await
            .map_err(db)?,
        };
        let mut total = 0;
        for e in etabs {
            // Un établissement en erreur n'empêche pas les autres.
            match self.agenda_rappels_rdv_etab(maintenant, e).await {
                Ok(n) => total += n,
                Err(err) if etablissement.is_some() => return Err(err),
                Err(err) => tracing::warn!(etab = %e, erreur = %err, "rappels des rendez-vous"),
            }
        }
        Ok(total)
    }

    async fn agenda_rappels_rdv_etab(
        &self,
        maintenant: DateTime<Utc>,
        e: Uuid,
    ) -> Result<usize, EntDbError> {
        let mut total = 0;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let heures =
            crate::structure_etab::structure::entier(&mut tx, e, "rendezvous.rappel_heures")
                .await?;
        if heures <= 0 {
            return Ok(0);
        }
        let ids: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT r.id FROM ent_agenda_rdv r
              WHERE r.etablissement_id = $1 AND r.statut = 'confirme' AND r.debut > $2 AND r.debut <= $2 + make_interval(hours => $3::int)
                AND NOT EXISTS (SELECT 1 FROM ent_agenda_rdv_fait f
                                 WHERE f.etablissement_id = r.etablissement_id AND f.rdv_id = r.id AND f.fait = 'rappel'
                                   AND f.le >= r.debut - make_interval(hours => $3::int))
              ORDER BY r.debut LIMIT 500
              FOR UPDATE OF r SKIP LOCKED",
        )
        .bind(e)
        .bind(maintenant)
        .bind(heures as i32)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (id,) in &ids {
            let l = charger(&mut tx, e, *id, false).await?;
            let Some(debut) = l.debut else { continue };
            let corps = format!(
                "Vous avez un rendez-vous le {}.",
                quand_txt(&mut tx, e, debut).await?
            );
            let evt = Uuid::new_v4();
            let mut destinataires = vec![(l.hote_user_id, false)];
            for (user, role, informe) in participants_actifs(&mut tx, e, *id).await? {
                if !informe && user != l.hote_user_id {
                    destinataires.push((user, role != "collegue"));
                }
            }
            for (user, famille) in destinataires {
                aviser(
                    &mut tx,
                    e,
                    &l,
                    evt,
                    user,
                    famille,
                    "rdv_rappel",
                    "Rappel de rendez-vous",
                    &corps,
                    &["push"],
                )
                .await?;
            }
            sqlx::query(
                "INSERT INTO ent_agenda_rdv_fait (id, etablissement_id, rdv_id, fait, le) VALUES ($1,$2,$3,'rappel',$4)",
            )
            .bind(Uuid::new_v4())
            .bind(e)
            .bind(id)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            total += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(total)
    }

    /// Rendez-vous futurs dont plus aucun responsable (ni l'élève) n'est joignable : fin de lien, perte d'autorité,
    /// interdiction posée, élève effacé. Chaque participant qui n'est plus valide est retiré ; si plus personne du
    /// côté famille ne reste, le rendez-vous passe « à revoir » avec un motif neutre et l'hôte est prévenu (jamais
    /// maintenu en silence). Idempotent ; lancé avec les rappels.
    pub async fn agenda_reviser_rdv_liens(
        &self,
        maintenant: DateTime<Utc>,
        etablissement: Option<Uuid>,
    ) -> Result<usize, EntDbError> {
        let etabs = match etablissement {
            Some(e) => vec![e],
            None => crate::tenant_tx::etablissements_systeme(
                self.pool(),
                crate::tenant_tx::ContexteSysteme::JobPlanifie("rappels_rdv"),
            )
            .await
            .map_err(db)?,
        };
        let mut total = 0;
        for e in etabs {
            let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
            let ids: Vec<(Uuid,)> = sqlx::query_as(
                "SELECT r.id FROM ent_agenda_rdv r
                  WHERE r.etablissement_id = $1 AND r.statut IN ('demande', 'propose', 'confirme')
                    AND (r.debut IS NULL OR r.debut > $2)
                  ORDER BY r.created_at LIMIT 500
                  FOR UPDATE OF r SKIP LOCKED",
            )
            .bind(e)
            .bind(maintenant)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for (id,) in ids {
                let l = charger(&mut tx, e, id, false).await?;
                // Participants « responsable » qui ne sont plus sollicitables avec autorité.
                let perdus: Vec<(Uuid,)> = sqlx::query_as(
                    "SELECT p.user_id FROM ent_agenda_rdv_participant p
                      WHERE p.etablissement_id = $1 AND p.rdv_id = $2 AND p.role = 'responsable' AND p.retire_le IS NULL
                        AND NOT EXISTS (SELECT 1 FROM ent_eleve_lien_rubrique c
                                         WHERE c.rubrique = 'rendez_vous' AND c.etablissement_id = p.etablissement_id AND c.user_id = p.user_id
                                           AND c.eleve_id = $3 AND c.autorite_parentale)",
                )
                .bind(e)
                .bind(id)
                .bind(l.eleve_id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                if perdus.is_empty() && l.eleve_id.is_some() {
                    continue;
                }
                for (u,) in &perdus {
                    sqlx::query(
                        "UPDATE ent_agenda_rdv_participant SET retire_le = now()
                          WHERE etablissement_id = $1 AND rdv_id = $2 AND user_id = $3 AND retire_le IS NULL",
                    )
                    .bind(e)
                    .bind(id)
                    .bind(u)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                    fait(&mut tx, e, id, "participant_retire", None, None).await?;
                }
                let restants = participants_actifs(&mut tx, e, id).await?;
                if restants.iter().any(|(_, _, inf)| !inf) && l.eleve_id.is_some() {
                    continue;
                }
                sqlx::query(
                    "UPDATE ent_agenda_rdv SET statut = 'a_revoir', version = version + 1, updated_at = now()
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(e)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                fait(
                    &mut tx,
                    e,
                    id,
                    "a_revoir",
                    None,
                    Some("situation familiale ou scolaire modifiée"),
                )
                .await?;
                let l2 = charger(&mut tx, e, id, false).await?;
                let evt =
                    publier_evt(&mut tx, e, &l2, "agenda.rdv_a_revoir", l.hote_user_id).await?;
                aviser(
                    &mut tx,
                    e,
                    &l2,
                    evt,
                    l.hote_user_id,
                    false,
                    "rendezvous_a_revoir",
                    "Rendez-vous à revoir",
                    "Un rendez-vous est à revoir avec l'organisateur : sa situation a changé.",
                    &["push"],
                )
                .await?;
                total += 1;
            }
            tx.commit().await.map_err(db)?;
        }
        Ok(total)
    }
}
