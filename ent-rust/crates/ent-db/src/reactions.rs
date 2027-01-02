//! Premières réactions entre domaines (socle 2, lot S2-0).
//!
//! Consommateur « notifications » (D0) : transforme des faits de vie scolaire
//! (D5) en notifications internes (`ent_notification`) pour les responsables
//! **autorisés** de l'élève, relus au moment du traitement :
//!
//! | Événement | Condition | Destinataires |
//! |---|---|---|
//! | `eleve.absence_declared` | source = appel (absence constatée) | responsables `peut_voir_vs` |
//! | `eleve.absence_justified` / `eleve.absence_refused` | — | responsables `peut_voir_vs` |
//! | `vs.retard` | — | responsables `peut_voir_vs` |
//!
//! Règles de la toile respectées : charge utile minimale relue (prénom de
//! l'élève relu dans l'établissement de l'événement) ; aucun texte libre de
//! l'événement recopié (ni motif, ni note de décision) ; écriture dans le seul
//! domaine D0 ; idempotence par la marque du distributeur **et** par la clé
//! unique (`source_event_id`, destinataire, kind) : un rejeu ne duplique rien.
//! Ce consommateur est rejouable (aucun envoi externe) ; le canal mail/SMS/push
//! viendra comme consommateur séparé, non rejouable.

use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::outbox::{Consommateur, EvenementDistribue, FutureTraitement};
use ent_events::types;
use chrono::{DateTime, Utc};
use sqlx::{PgConnection, PgPool};
use std::sync::Arc;
use uuid::Uuid;

pub const CONSOMMATEUR_NOTIFICATIONS: &str = "d0.notifications";

pub struct ConsommateurNotifications;

const TYPES_NOTIFICATIONS: &[&str] = &[
    types::ELEVE_ABSENCE_DECLARED,
    types::ELEVE_ABSENCE_JUSTIFIED,
    types::ELEVE_ABSENCE_REFUSED,
    types::RETARD_DECLARE,
    // S2-11 : information de la famille après un passage à l'infirmerie.
    "infirmerie.famille_informee",
    // La veille d'une retenue, et un candidat pointé absent à une épreuve.
    "discipline.retenue_rappel",
    "examens.absent_epreuve",
    // DIS (13/D2) : la famille apprend chaque punition, sa retenue datée et son annulation.
    "discipline.punition_donnee",
    "discipline.retenue_planifiee",
    "discipline.punition_annulee",
    "discipline.punition_levee",
    // DIS (13/D3, D4) : pièces d'une procédure, mesure conservatoire, sursis révoqué.
    "discipline.information_emise",
    "discipline.sanction_notifiee",
    "discipline.mesure_conservatoire",
    "discipline.sursis_revoque",
    // DIS (13/D9) : information de la famille de l'élève cible.
    "discipline.situation_etape",
];

/// Un rappel « de la veille » ou une absence à une épreuve relus trop tard ne partent plus.
const AGE_MAX_AVIS_DU_JOUR_HEURES: i64 = 24;

/// Consommateurs installés par défaut dans le distributeur de l'ENT.
pub fn consommateurs_standard() -> Vec<Arc<dyn Consommateur>> {
    vec![
        Arc::new(ConsommateurNotifications),
        Arc::new(ConsommateurArretDeces),
        Arc::new(ConsommateurRelanceAppel),
        Arc::new(crate::cahier_reactions::ConsommateurCahier),
        Arc::new(crate::edt_reactions::ConsommateurNotificationsEdt),
        Arc::new(crate::edt_notifications::ConsommateurNotificationsEdtT4),
        Arc::new(crate::edt_publication_notifications::ConsommateurNotificationsEdtT5),
        // Socle 10 T2 : les séances suivent calendrier, grilles et services.
        Arc::new(crate::edt_regeneration::ConsommateurRegenerationEdt),
        Arc::new(ConsommateurEvaluations),
        Arc::new(crate::voyages_reactions::ConsommateurVoyages),
        Arc::new(crate::voyages_repercussions::ConsommateurRepercussions),
        Arc::new(crate::afaire_service::ConsommateurAfaire),
        Arc::new(crate::documents_coffre::ConsommateurCoffre),
        // Socle 16 M11 (MSG-288) : les fils d'un élève parti se closent.
        crate::msg_conservation::consommateur_cloture_sortie(),
        // Socle 7 D5 : la famille est avertie d'une pièce demandée ou refusée.
        Arc::new(crate::documents_pieces_familles::ConsommateurPieces),
        // Socle 8 N1 : brique de notifications (bascule progressive par établissement et par nature).
        Arc::new(crate::ntf::consommateur::ConsommateurAvis::nouveau()),
        // Socle 12 AS5 : avis d'absence par demi-journée, démenti, décision modifiée (via le moteur ci-dessus).
        Arc::new(crate::assiduite_as5::ConsommateurFamilles),
        // Socle 12 AS6 : absence après présence (alerte interne), clôture des alertes.
        Arc::new(crate::assiduite_as6::ConsommateurVerification),
    ]
}

/// Avis d'une procédure disciplinaire : mêmes destinataires que la procédure (R-DS44, parents d'un majeur
/// seulement s'il l'a choisi) et l'élève lui-même, qui est partie.
const KIND_PROCEDURE: &str = "discipline_procedure";

struct Message {
    kind: &'static str,
    titre: String,
    corps: String,
    /// Les décisions et retards se regroupent en résumé quotidien ; une absence
    /// constatée part tout de suite.
    regroupable: bool,
}

/// « de Léa », « d'Anna » : élision devant voyelle (le h est laissé tel quel, faute de savoir s'il est aspiré).
fn de(prenom: &str) -> String {
    let voyelle = prenom.chars().next().is_some_and(|c| "AÀÂÄEÉÈÊËIÎÏOÔÖUÙÛÜ".contains(c.to_uppercase().next().unwrap_or(c)));
    if voyelle { format!("d'{prenom}") } else { format!("de {prenom}") }
}

fn jour_fr(iso: Option<&str>) -> String {
    iso.and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())
        .map(|d| d.format("%d/%m/%Y").to_string())
        .unwrap_or_else(|| "ce jour".into())
}

/// Message à produire, ou `None` si l'événement n'appelle pas de notification.
fn message_pour(evt: &EvenementDistribue, prenom: &str) -> Option<Message> {
    let e = evt.event();
    let p = &e.payload;
    match e.type_name.as_str() {
        types::ELEVE_ABSENCE_DECLARED => {
            // Seule l'absence **constatée** à l'appel est notifiée : une absence
            // déclarée par la famille ou l'accueil est déjà connue de la famille.
            if p.get("source").and_then(|v| v.as_str()) != Some("appel") {
                return None;
            }
            // Absence déjà annoncée (déclaration de l'accueil ou de la famille
            // rapprochée à l'appel, S2-4) : la famille est déjà prévenue.
            if p.get("prevenue").and_then(|v| v.as_bool()) == Some(true) {
                return None;
            }
            let jour = jour_fr(p.get("debut").and_then(|v| v.as_str()));
            Some(Message {
                kind: "absence_constatee",
                regroupable: false,
                titre: format!("Absence {}", de(prenom)),
                corps: format!(
                    "{prenom} a été noté(e) absent(e) à l'appel le {jour}. \
                     Vous pouvez justifier cette absence depuis le portail famille."
                ),
            })
        }
        types::ELEVE_ABSENCE_JUSTIFIED => Some(Message {
            kind: "absence_justifiee",
            regroupable: true,
            titre: format!("Absence {} justifiée", de(prenom)),
            corps: format!("Le justificatif d'absence {} a été accepté.", de(prenom)),
        }),
        types::ELEVE_ABSENCE_REFUSED => Some(Message {
            kind: "absence_refusee",
            regroupable: true,
            titre: format!("Justificatif {} refusé", de(prenom)),
            corps: format!(
                "Le justificatif d'absence {} n'a pas été accepté. \
                 Consultez la vie scolaire depuis le portail famille.",
                de(prenom)
            ),
        }),
        types::RETARD_DECLARE => {
            let jour = jour_fr(p.get("jour").and_then(|v| v.as_str()));
            Some(Message {
                kind: "retard",
                regroupable: true,
                titre: format!("Retard {}", de(prenom)),
                corps: format!("{prenom} a été noté(e) en retard le {jour}."),
            })
        }
        "discipline.retenue_rappel" => {
            let jour = jour_fr(p.get("jour").and_then(|v| v.as_str()));
            Some(Message {
                kind: "retenue_rappel",
                regroupable: false,
                titre: format!("Retenue {} le {jour}", de(prenom)),
                corps: format!(
                    "Rappel : {prenom} est attendu(e) en retenue le {jour}. L'horaire est indiqué dans le portail famille."
                ),
            })
        }
        // Discipline : jamais de motif ni de texte libre (écran verrouillé, boîte partagée).
        "discipline.punition_donnee" => {
            if p.get("avis").and_then(|v| v.as_bool()) != Some(true) {
                return None;
            }
            let (titre, corps) = if p.get("nature").and_then(|v| v.as_str()) == Some("exclusion_cours") {
                (
                    format!("Exclusion de cours {}", de(prenom)),
                    format!("{prenom} a été exclu(e) d'un cours. Le détail est dans la vie scolaire du portail famille."),
                )
            } else {
                (
                    format!("Punition {}", de(prenom)),
                    format!("Une punition a été donnée à {prenom}. Le détail est dans la vie scolaire du portail famille."),
                )
            };
            Some(Message { kind: "punition", regroupable: false, titre, corps })
        }
        "discipline.retenue_planifiee" => {
            let jour = jour_fr(p.get("jour").and_then(|v| v.as_str()));
            Some(Message {
                kind: "retenue_planifiee",
                regroupable: false,
                titre: format!("Retenue {} le {jour}", de(prenom)),
                corps: format!(
                    "{prenom} est attendu(e) en retenue le {jour}. L'horaire est indiqué dans le portail famille."
                ),
            })
        }
        "discipline.punition_annulee" | "discipline.punition_levee" => {
            // Une nature que la famille n'a jamais apprise (mot au carnet) ne s'annonce pas en s'annulant.
            let nature = p.get("nature").and_then(|v| v.as_str()).and_then(ent_discipline::NaturePunition::parse);
            if nature.is_some_and(|n| !n.avis_famille()) {
                return None;
            }
            Some(Message {
                kind: "punition_annulee",
                regroupable: true,
                titre: format!("Punition {} annulée", de(prenom)),
                corps: format!("Une punition concernant {prenom} n'a plus à être faite."),
            })
        }
        "discipline.information_emise"
        | "discipline.sanction_notifiee"
        | "discipline.mesure_conservatoire"
        | "discipline.sursis_revoque" => Some(Message {
            kind: KIND_PROCEDURE,
            regroupable: false,
            titre: format!("Un document vous attend concernant {prenom}"),
            corps: format!(
                "Une décision ou un document concernant {prenom} est à lire dans ScolIA. Des délais peuvent courir."
            ),
        }),
        "discipline.situation_etape" => {
            if p.get("etape").and_then(|v| v.as_str()) != Some("information_famille_cible") {
                return None;
            }
            Some(Message {
                kind: "protection_information",
                regroupable: false,
                titre: format!("Information concernant {prenom}"),
                corps: format!("L'établissement vous transmet une information concernant {prenom}, à lire dans ScolIA."),
            })
        }
        // Aucun détail médical : ni motif, ni soins, ni issue (SAN-03).
        "infirmerie.famille_informee" => {
            let jour = jour_fr(p.get("jour").and_then(|v| v.as_str()));
            Some(Message {
                kind: "infirmerie_passage",
                regroupable: false,
                // Socle 34 S0 (SD-07) : enveloppe neutre (prestataire e-mail / SMS, écran verrouillé).
                titre: format!("Information concernant {prenom}"),
                corps: format!(
                    "L'établissement souhaite vous transmettre une information concernant {prenom} ({jour}). \
                     Contactez la vie scolaire."
                ),
            })
        }
        _ => None,
    }
}

/// Comptes « parent » à aviser pour un élève ($1 établissement, $2 élève, $3 information de santé).
const SQL_RESPONSABLES: &str = r#"
        SELECT DISTINCT l.user_id
        FROM ent_eleve_lien l
        JOIN ent_membership m
          ON m.user_id = l.user_id AND m.etablissement_id = l.etablissement_id
        WHERE l.etablissement_id = $1 AND l.eleve_id = $2
          AND m.role = 'parent'
          AND CASE WHEN $3 THEN EXISTS (SELECT 1 FROM ent_eleve_lien_famille f
                                         WHERE f.etablissement_id = l.etablissement_id AND f.id = l.id)
                   ELSE EXISTS (SELECT 1 FROM ent_eleve_lien_rubrique v
                                 WHERE v.rubrique = 'vie_scolaire' AND v.etablissement_id = l.etablissement_id AND v.id = l.id) END
          AND NOT EXISTS (SELECT 1 FROM ent_personne_reserve n
                           WHERE n.etablissement_id = l.etablissement_id AND n.personne_id = l.personne_id
                             AND n.ne_pas_solliciter)
          -- Socle 34 S0 (SD-08) : un avis de santé ne va qu'aux titulaires avec autorité, non visés par une
          -- interdiction, d'un élève mineur (même règle que la lecture, migration 720).
          AND (NOT $3 OR ent_san_famille_autorisee(l.etablissement_id, l.user_id, l.eleve_id))
        "#;

/// Compte de l'élève **majeur** (même règle que `EleveDest::SiMajeur` de la brique), sauf « ne pas solliciter ».
async fn compte_eleve_majeur(tx: &mut PgConnection, etab: Uuid, eleve_id: Uuid) -> Result<Option<Uuid>, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT c.user_id FROM ent_eleve_compte c
          WHERE c.etablissement_id = $1 AND c.eleve_id = $2
            AND ent_internat_eleve_majeur($1, $2, ent_aujourdhui_etab($1, now()))
            AND NOT EXISTS (SELECT 1 FROM ent_personne_reserve n
                             WHERE n.etablissement_id = $1 AND n.personne_id = $2 AND n.ne_pas_solliciter)",
    )
    .bind(etab)
    .bind(eleve_id)
    .fetch_optional(tx)
    .await
}

/// Noms de ceux que l'avis d'infirmerie (sans détail médical) atteindra : les mêmes que le consommateur.
pub(crate) async fn noms_avises_infirmerie(tx: &mut PgConnection, etab: Uuid, eleve_id: Uuid) -> Result<Vec<String>, sqlx::Error> {
    let mut comptes: Vec<Uuid> = sqlx::query_scalar(SQL_RESPONSABLES)
        .bind(etab)
        .bind(eleve_id)
        .bind(true)
        .fetch_all(&mut *tx)
        .await?;
    comptes.extend(compte_eleve_majeur(&mut *tx, etab, eleve_id).await?);
    sqlx::query_scalar("SELECT display_name FROM ent_user WHERE id = ANY($1) ORDER BY display_name")
        .bind(&comptes)
        .fetch_all(tx)
        .await
}

/// Complète l'événement de discipline avec ce que sa charge minimale ne porte pas. `None` : rien à changer.
/// Une punition « retenue » déjà datée perd son avis (l'avis daté de la planification suffit).
async fn completer(tx: &mut PgConnection, evt: &EvenementDistribue) -> Result<Option<EvenementDistribue>, String> {
    let e = evt.event();
    let id = |cle: &str| e.payload.get(cle).and_then(|v| v.as_str()).and_then(|v| v.parse::<Uuid>().ok());
    match e.type_name.as_str() {
        "discipline.retenue_planifiee" => {
            let Some(seance) = id("seance_id") else { return Ok(None) };
            let jour: Option<chrono::NaiveDate> = sqlx::query_scalar(
                "SELECT (debut AT TIME ZONE coalesce((SELECT fuseau FROM ent_etablissement_parametre
                                                       WHERE etablissement_id = $1), 'Europe/Paris'))::date
                   FROM ent_dis_retenue_seance WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(e.etablissement_id)
            .bind(seance)
            .fetch_optional(tx)
            .await
            .map_err(|x| x.to_string())?;
            Ok(jour.map(|j| evt.avec_charge("jour", serde_json::Value::String(j.to_string()))))
        }
        "discipline.punition_donnee" if e.payload.get("nature").and_then(|v| v.as_str()) == Some("retenue") => {
            let Some(punition) = id("punition_id") else { return Ok(None) };
            let datee: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_dis_retenue_affectation
                                 WHERE etablissement_id = $1 AND punition_id = $2 AND etat = 'active')",
            )
            .bind(e.etablissement_id)
            .bind(punition)
            .fetch_one(tx)
            .await
            .map_err(|x| x.to_string())?;
            Ok(datee.then(|| evt.avec_charge("avis", serde_json::Value::Bool(false))))
        }
        _ => Ok(None),
    }
}

/// Retard plus court que le seuil réglé par l'établissement (`retards.avis_minutes_min`) : la famille n'est pas
/// prévenue. Sans durée connue, l'avis part comme avant ; de même si la famille a déjà reçu un avis d'absence pour ce
/// jour : le retard lui apprend que l'élève est arrivé.
pub(crate) async fn retard_sous_seuil(
    conn: &mut PgConnection,
    etab: Uuid,
    evt: &ent_events::MetierEvent,
) -> Result<bool, String> {
    let charge = &evt.payload;
    let Some(minutes) = charge.get("minutes").and_then(|v| v.as_i64()) else {
        return Ok(false);
    };
    let seuil = crate::structure_etab::structure::entier(&mut *conn, etab, "retards.avis_minutes_min")
        .await
        .map_err(|e| e.to_string())?;
    if minutes >= seuil {
        return Ok(false);
    }
    // Les deux chemins comptent. Par la brique, un avis d'absence encore dans son délai de confirmation n'est pas parti
    // (le retard le remplace, CN-01) : seul un avis dont le délai est écoulé a été annoncé à la famille.
    let absence_annoncee: bool = sqlx::query_scalar(
        "SELECT EXISTS (
            SELECT 1 FROM ent_notification n
              JOIN ent_metier_event e ON e.id = n.source_event_id AND e.etablissement_id = n.etablissement_id
             WHERE n.etablissement_id = $1 AND n.eleve_id = $2 AND n.kind = 'absence_constatee'
               AND left(e.payload->>'debut', 10) <= $3 AND left(e.payload->>'fin', 10) >= $3)
         OR EXISTS (
            SELECT 1 FROM ent_ntf_avis a
              JOIN ent_ntf_avis_param p ON p.etablissement_id = a.etablissement_id AND p.avis_id = a.id
             WHERE a.etablissement_id = $1 AND a.eleve_id = $2 AND a.nature = $4
               AND a.statut IN ('planifie', 'en_cours', 'termine') AND a.confirme_apres <= $5
               AND p.cle = 'jour' AND p.valeur_jour::text = $3)",
    )
    .bind(etab)
    .bind(evt.eleve_id)
    .bind(charge.get("jour").and_then(|v| v.as_str()))
    .bind(crate::ntf::catalogue::ABSENCE_CONSTATEE.code)
    .bind(evt.created_at)
    .fetch_one(conn)
    .await
    .map_err(|e| e.to_string())?;
    Ok(!absence_annoncee)
}

/// Candidat toujours pointé absent ? Si oui, la vie scolaire (droit « justifier une absence ») est prévenue tout de suite,
/// sans nom (R-EX18). La famille n'est **pas** prévenue ici : dans les premières minutes
/// d'une épreuve, « absent » est souvent un retard ; la vie scolaire vérifie, puis l'appelle.
async fn prevenir_absence_epreuve(tx: &mut PgConnection, etab: Uuid, evt: &EvenementDistribue) -> Result<(), String> {
    let e = evt.event();
    let Some(candidat) = e.payload.get("candidat_id").and_then(|v| v.as_str()).and_then(|v| v.parse::<Uuid>().ok()) else {
        return Ok(());
    };
    let absent: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_exa_emargement WHERE etablissement_id = $1 AND candidat_id = $2 AND statut = 'absent')",
    )
    .bind(etab)
    .bind(candidat)
    .fetch_one(&mut *tx)
    .await
    .map_err(|x| x.to_string())?;
    if !absent {
        return Ok(());
    }
    let action = ent_auth::Action::AbsencesJustifier;
    let roles: Vec<String> = crate::voyages_reactions::roles_avec_action(action).into_iter().map(String::from).collect();
    let equipe: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT m.user_id FROM ent_membership m
          WHERE m.etablissement_id = $1
            AND (m.role = ANY($2)
                 OR EXISTS (SELECT 1 FROM ent_role_attribution a
                              JOIN ent_role_droit d ON d.role_id = a.role_id AND d.etablissement_id = a.etablissement_id
                             WHERE a.etablissement_id = m.etablissement_id AND a.user_id = m.user_id
                               AND a.clos_le IS NULL AND d.action = $3 AND d.portee = 'etablissement'
                               AND a.debut <= ent_aujourdhui_etab($1) AND (a.fin IS NULL OR a.fin >= ent_aujourdhui_etab($1))))
          ORDER BY m.user_id",
    )
    .bind(etab)
    .bind(&roles)
    .bind(action.code())
    .fetch_all(&mut *tx)
    .await
    .map_err(|x| x.to_string())?;
    for user_id in equipe {
        notifier_personne(
            &mut *tx,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id,
                kind: "absence_epreuve_equipe",
                titre: "Un candidat est absent à une épreuve",
                corps: "Un candidat a été pointé absent : ouvrez l'appel de l'épreuve.",
                eleve_id: None,
                notification_id: None,
                source_type: "evenement",
                source_id: e.id,
                cle_dedup: format!("evt:{}:equipe", e.id),
                droit_requis: None,
                regroupable: false,
                canaux_voulus: &["push", "email"],
            },
            e.id,
            Utc::now(),
        )
        .await
        .map_err(|x| x.to_string())?;
    }
    Ok(())
}

async fn notifier(tx: &mut PgConnection, evt: &EvenementDistribue) -> Result<(), String> {
    let etab = evt.etablissement_id();
    let Some(eleve_id) = evt.event().eleve_id else {
        return Ok(());
    };
    // Relecture dans l'établissement de l'événement : un élève d'un autre
    // établissement est introuvable ici, donc aucune notification.
    let prenom: Option<(String,)> =
        sqlx::query_as("SELECT prenom FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(eleve_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
    let Some((prenom,)) = prenom else {
        return Ok(());
    };
    let type_name = evt.event().type_name.as_str();
    if matches!(type_name, "discipline.retenue_rappel" | "examens.absent_epreuve")
        && evt.event().created_at < Utc::now() - chrono::Duration::hours(AGE_MAX_AVIS_DU_JOUR_HEURES)
    {
        return Ok(());
    }
    if type_name == "examens.absent_epreuve" {
        return prevenir_absence_epreuve(tx, etab, evt).await;
    }
    // La date d'une retenue se lit à la séance au moment de l'envoi ; une retenue déjà datée
    // n'envoie que l'avis daté.
    let complete = completer(tx, evt).await?;
    let evt = complete.as_ref().unwrap_or(evt);
    let Some(m) = message_pour(evt, &prenom) else {
        return Ok(());
    };
    if m.kind == "retard" && retard_sous_seuil(tx, etab, evt.event()).await? {
        return Ok(());
    }
    // Socle 8 N1 : quand la brique de notifications sert cette nature pour l'établissement, l'ancien chemin
    // se tait (jamais les deux). Bascule par établissement : `ent_ntf_nature_etab.via_brique`.
    if let Some(nature) = crate::ntf::catalogue::nature_de_kind_ancien(m.kind) {
        let r = crate::ntf::service::reglage_nature(&mut *tx, etab, nature).await.map_err(|e| e.to_string())?;
        // Une nature tue par la direction ne part par aucun des deux chemins.
        if r.via_brique || r.desactivee {
            return Ok(());
        }
    }
    // Droits relus maintenant : lien ACTIF (vue unique, S2-1 : ni suspendu ni
    // hors de ses dates) dans cet établissement, droit de voir
    // la vie scolaire, compte « parent » membre de l'établissement.
    // Information de santé : tous les responsables au lien actif, indépendamment du droit « vie scolaire » (la
    // famille doit savoir, sans détail) ; un élève majeur est avisé lui-même.
    let sante = evt.event().type_name == "infirmerie.famille_informee";
    let destinataires: Vec<(Uuid,)> = sqlx::query_as(SQL_RESPONSABLES)
        .bind(etab)
        .bind(eleve_id)
        .bind(sante)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| e.to_string())?;
    let eleve_majeur = if sante {
        compte_eleve_majeur(&mut *tx, etab, eleve_id).await.map_err(|e| e.to_string())?
    } else {
        None
    };
    let mut destinataires: Vec<Uuid> = destinataires.into_iter().map(|r| r.0).collect();
    if m.kind == KIND_PROCEDURE {
        let jour = evt.event().created_at.date_naive();
        destinataires = crate::discipline_d3::destinataires_dus(tx, etab, eleve_id, jour)
            .await
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter_map(|(_, u, _)| u)
            .collect();
        destinataires.sort_unstable();
        destinataires.dedup();
    }
    destinataires.extend(eleve_majeur);
    for user_id in destinataires {
        // Dans l'ENT (idempotent) puis envois e-mail / SMS / push planifiés selon les
        // préférences de la personne (S2-8). Les envois sont expédiés plus tard, hors
        // de cette transaction : ce consommateur reste rejouable.
        notifier_personne(
            &mut *tx,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id,
                kind: m.kind,
                titre: &m.titre,
                corps: &m.corps,
                eleve_id: Some(eleve_id),
                notification_id: None,
                source_type: "evenement",
                source_id: evt.event().id,
                cle_dedup: format!("evt:{}:{}", evt.event().id, m.kind),
                // Avis d'infirmerie : destinataires choisis sans `peut_voir_vs` (« la famille doit savoir ») ;
                // l'envoi ne doit donc pas non plus l'exiger (socle 8 N0b, E6).
                // L'élève avisé de ce qui le concerne n'a pas de « lien » avec lui-même.
                droit_requis: if m.kind == KIND_PROCEDURE || eleve_majeur == Some(user_id) {
                    None
                } else if evt.event().type_name == "infirmerie.famille_informee" {
                    Some("lien")
                } else {
                    Some("peut_voir_vs")
                },
                regroupable: m.regroupable,
                canaux_voulus: &["email", "sms", "push"],
            },
            evt.event().id,
            Utc::now(),
        )
        .await
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

impl Consommateur for ConsommateurNotifications {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_NOTIFICATIONS
    }

    fn types(&self) -> &'static [&'static str] {
        TYPES_NOTIFICATIONS
    }

    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(notifier(tx, evt))
    }
}

/// Socle 8 N0b (E14) : le décès d'un élève arrête tout envoi automatique qui le concerne.
/// Les envois `en_attente` (résumé du lendemain, relance planifiée…) passent à `annule` avec
/// le motif `deces` ; rien n'est supprimé (preuve), rien n'est envoyé. Rejouable : idempotent.
pub const CONSOMMATEUR_ARRET_DECES: &str = "d0.notifications_deces";

pub struct ConsommateurArretDeces;

impl Consommateur for ConsommateurArretDeces {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_ARRET_DECES
    }

    fn types(&self) -> &'static [&'static str] {
        &[types::ELEVE_DECEDE]
    }

    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(async move {
            let e = evt.event();
            let Some(eleve_id) = e.eleve_id else {
                return Ok(());
            };
            sqlx::query(
                "UPDATE ent_notification_envoi
                    SET statut = 'annule', motif = 'deces', traite_le = now()
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND statut = 'en_attente'",
            )
            .bind(e.etablissement_id)
            .bind(eleve_id)
            .execute(&mut *tx)
            .await
            .map_err(|err| err.to_string())?;
            // Socle 8 N2 (CN-13) : gel tracé du sujet, puis annulation des avis et remises de la brique.
            let ok = |r: Result<sqlx::postgres::PgQueryResult, sqlx::Error>| r.map(|_| ()).map_err(|err| err.to_string());
            ok(sqlx::query(
                "INSERT INTO ent_ntf_gel (id, etablissement_id, sujet_type, sujet_id, motif_code)
                 VALUES ($1, $2, 'eleve', $3, 'deces') ON CONFLICT DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(e.etablissement_id)
            .bind(eleve_id)
            .execute(&mut *tx)
            .await)?;
            ok(sqlx::query(
                "UPDATE ent_ntf_remise SET statut = 'annulee', motif = 'deces'
                  WHERE etablissement_id = $1 AND statut IN ('planifiee', 'reservee')
                    AND destinataire_id IN (SELECT d.id FROM ent_ntf_destinataire d
                                              JOIN ent_ntf_avis a ON a.etablissement_id = d.etablissement_id AND a.id = d.avis_id
                                             WHERE a.etablissement_id = $1 AND a.eleve_id = $2)",
            )
            .bind(e.etablissement_id)
            .bind(eleve_id)
            .execute(&mut *tx)
            .await)?;
            ok(sqlx::query(
                "UPDATE ent_ntf_destinataire SET statut = 'annule'
                  WHERE etablissement_id = $1 AND statut = 'a_remettre'
                    AND avis_id IN (SELECT id FROM ent_ntf_avis WHERE etablissement_id = $1 AND eleve_id = $2)",
            )
            .bind(e.etablissement_id)
            .bind(eleve_id)
            .execute(&mut *tx)
            .await)?;
            ok(sqlx::query(
                "UPDATE ent_ntf_avis SET statut = 'annule', annule_le = $3, annule_motif = 'deces'
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND statut IN ('planifie', 'en_cours')",
            )
            .bind(e.etablissement_id)
            .bind(eleve_id)
            .bind(e.created_at)
            .execute(&mut *tx)
            .await)?;
            Ok(())
        })
    }
}

/// Notification interne telle que lue par son destinataire.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct NotificationInterne {
    pub id: Uuid,
    pub eleve_id: Option<Uuid>,
    pub kind: String,
    pub titre: String,
    pub corps: String,
    pub source_event_id: Uuid,
    pub lu_le: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

pub(crate) async fn notifications_de(
    pool: &PgPool,
    etablissement_id: Uuid,
    user_id: Uuid,
    limite: i64,
) -> Result<Vec<NotificationInterne>, sqlx::Error> {
    sqlx::query_as::<_, NotificationInterne>(
        r#"
        SELECT id, eleve_id, kind, titre, corps, source_event_id, lu_le, created_at
        FROM ent_notification
        WHERE etablissement_id = $1 AND destinataire_user_id = $2
        ORDER BY created_at DESC, id
        LIMIT $3
        "#,
    )
    .bind(etablissement_id)
    .bind(user_id)
    .bind(limite.clamp(1, 200))
    .fetch_all(&mut *crate::tenant_tx::TenantTx::begin(pool, etablissement_id).await?)
    .await
}

// ---------------------------------------------------------------------------
// Relance d'un appel non fait (S2-4, VS-04 / A2) : notifie l'enseignant.
// ---------------------------------------------------------------------------

pub const CONSOMMATEUR_RELANCE_APPEL: &str = "d5.relance_appel";

pub struct ConsommateurRelanceAppel;

const TYPES_RELANCE: &[&str] = &["vs.appel_relance"];

/// Le destinataire est **relu** dans la relance de l'établissement de l'événement
/// (jamais pris dans la charge utile) : un événement forgé ne notifie personne.
async fn notifier_relance(tx: &mut PgConnection, evt: &EvenementDistribue) -> Result<(), String> {
    let etab = evt.etablissement_id();
    let Some(relance_id) = evt
        .event()
        .payload
        .get("relance_id")
        .and_then(|v| v.as_str())
        .and_then(|s| Uuid::parse_str(s).ok())
    else {
        return Ok(());
    };
    // Rappel groupé de fin de journée : nombre d'autres appels manquants (texte seulement, jamais le destinataire).
    let autres = evt.event().payload.get("nb").and_then(|v| v.as_u64()).unwrap_or(1).saturating_sub(1);
    let row: Option<(Uuid, chrono::NaiveDate, String, String, chrono::NaiveTime)> = sqlx::query_as(
        r#"
        SELECT r.destinataire_user_id, r.jour, c.classe, c.matiere_libelle, c.heure_debut
        FROM ent_appel_relance r
        JOIN ent_edt_creneau c
          ON c.id = r.creneau_id AND c.etablissement_id = r.etablissement_id
        JOIN ent_membership m
          ON m.user_id = r.destinataire_user_id AND m.etablissement_id = r.etablissement_id
        WHERE r.etablissement_id = $1 AND r.id = $2
        "#,
    )
    .bind(etab)
    .bind(relance_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    let Some((user_id, jour, classe, matiere, heure)) = row else {
        return Ok(());
    };
    sqlx::query(
        r#"
        INSERT INTO ent_notification (
            id, etablissement_id, destinataire_user_id, eleve_id,
            kind, titre, corps, source_event_id
        ) VALUES ($1,$2,$3,NULL,'appel_a_faire',$4,$5,$6)
        ON CONFLICT (source_event_id, destinataire_user_id, kind) DO NOTHING
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(user_id)
    .bind(if autres > 0 { format!("Appels non faits : {}", autres + 1) } else { format!("Appel à faire : {classe}") })
    .bind(format!(
        "L'appel de {matiere} ({classe}) du {} à {} n'est pas fait{}. Merci de le faire dès que possible.",
        jour_fr(Some(&jour.to_string())),
        heure.format("%H:%M"),
        if autres > 0 { format!(", et {autres} autre(s) de la journée non plus") } else { String::new() }
    ))
    .bind(evt.event().id)
    .execute(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
}

impl Consommateur for ConsommateurRelanceAppel {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_RELANCE_APPEL
    }

    fn types(&self) -> &'static [&'static str] {
        TYPES_RELANCE
    }

    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(notifier_relance(tx, evt))
    }
}

// ---------------------------------------------------------------------------
// Évaluations (S2-7) : évaluation publiée, bulletin publié → familles et élève.
// ---------------------------------------------------------------------------

pub const CONSOMMATEUR_EVALUATIONS: &str = "d6.evaluations";

pub struct ConsommateurEvaluations;

const TYPES_EVALUATIONS: &[&str] = &[
    "evaluation.publiee",
    "evaluations.publiee",
    types::NOTE_BULLETIN_PUBLIE,
    crate::evaluations_v14::evenements::BULLETIN_TIERS_DISTRIBUE,
    crate::evaluations_v7::types_v7::REVISION_DEMANDEE,
    crate::evaluations_v7::types_v7::REVISION_REPONDUE,
    crate::evaluations_v8::types_v8::RELANCE,
    crate::evaluations_v8::types_v8::RAPPEL_SAISIE,
    crate::evaluations_v8::types_v8::CORRECTION_DECIDEE,
    crate::evaluations_v4::types_v4::RATTRAPAGE_CONVOQUE,
    crate::evaluations_v4::types_v4::REMPLACEMENT_CONVOQUE,
    crate::evaluations_v4b::types_v4b::RATTRAPAGE_INSCRIT,
];

/// Destinataires d'un élève relus au traitement : responsables au lien ACTIF avec
/// `peut_voir_notes` (compte parent membre) et le compte de l'élève lui-même.
async fn destinataires_notes(
    tx: &mut PgConnection,
    etab: Uuid,
    eleve_id: Uuid,
) -> Result<Vec<Uuid>, String> {
    let mut comptes = crate::dossier_destinataires::comptes_a_prevenir(
        &mut *tx,
        etab,
        eleve_id,
        Some(crate::foyer_repo::DroitLien::Notes),
        true,
    )
    .await
    .map_err(|e| e.to_string())?;
    let eleve: Vec<Uuid> = sqlx::query_scalar(
        "SELECT c.user_id
           FROM ent_eleve_compte c
           JOIN ent_membership m ON m.user_id = c.user_id AND m.etablissement_id = c.etablissement_id
          WHERE c.etablissement_id = $1 AND c.eleve_id = $2 AND m.role = 'eleve'",
    )
    .bind(etab)
    .bind(eleve_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    comptes.extend(eleve);
    comptes.sort();
    comptes.dedup();
    Ok(comptes)
}

#[allow(clippy::too_many_arguments)]
async fn inserer_notification(
    tx: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    eleve: Uuid,
    kind: &str,
    titre: &str,
    corps: &str,
    source: Uuid,
) -> Result<(), String> {
    sqlx::query(
        r#"
        INSERT INTO ent_notification (
            id, etablissement_id, destinataire_user_id, eleve_id, kind, titre, corps, source_event_id
        ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
        ON CONFLICT (source_event_id, destinataire_user_id, kind) DO NOTHING
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(user)
    .bind(eleve)
    .bind(kind)
    .bind(titre)
    .bind(corps)
    .bind(source)
    .execute(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Avis à un membre du personnel, rattaché à aucun élève (V8 : relances, rappels, décisions de correction).
async fn inserer_notification_personnel(
    tx: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    kind: &str,
    titre: &str,
    corps: &str,
    source: Uuid,
) -> Result<(), String> {
    sqlx::query(
        r#"
        INSERT INTO ent_notification (
            id, etablissement_id, destinataire_user_id, eleve_id, kind, titre, corps, source_event_id
        ) VALUES ($1,$2,$3,NULL,$4,$5,$6,$7)
        ON CONFLICT (source_event_id, destinataire_user_id, kind) DO NOTHING
        "#,
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(user)
    .bind(kind)
    .bind(titre)
    .bind(corps)
    .bind(source)
    .execute(&mut *tx)
    .await
    .map_err(|e| e.to_string())?;
    Ok(())
}

/// Aucune note ni appréciation recopiée : la famille consulte le portail (droits relus).
async fn notifier_evaluations(tx: &mut PgConnection, evt: &EvenementDistribue) -> Result<(), String> {
    let etab = evt.etablissement_id();
    let e = evt.event();
    match e.type_name.as_str() {
        types::NOTE_BULLETIN_PUBLIE => {
            let Some(eleve_id) = e.eleve_id else {
                return Ok(());
            };
            let Some(bulletin_id) = e
                .payload
                .get("bulletin_id")
                .and_then(|v| v.as_str())
                .and_then(|s| Uuid::parse_str(s).ok())
            else {
                return Ok(());
            };
            // Relu dans l'établissement de l'événement : bulletin publié de CET élève.
            let row: Option<(String, String)> = sqlx::query_as(
                r#"
                SELECT el.prenom, p.libelle
                  FROM ent_bulletin b
                  JOIN ent_eleve el ON el.id = b.eleve_id AND el.etablissement_id = b.etablissement_id
                  JOIN ent_note_periode p ON p.id = b.periode_id AND p.etablissement_id = b.etablissement_id
                 WHERE b.etablissement_id = $1 AND b.id = $2 AND b.eleve_id = $3 AND b.statut = 'publie'
                "#,
            )
            .bind(etab)
            .bind(bulletin_id)
            .bind(eleve_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            let Some((prenom, periode)) = row else {
                return Ok(());
            };
            // V15 : l'avis relit les destinataires du bulletin à l'instant (mêmes règles que la publication : une
            // ordonnance de protection, une interdiction de communication, une fiche absorbée visée, un gel : jamais
            // d'avis). Seuls les comptes ENT retenus sont avisés.
            let retenus: std::collections::HashSet<Uuid> =
                crate::evaluations_v15::calculer_destinataires(tx, etab, eleve_id, chrono::Utc::now())
                    .await
                    .map_err(|e| e.to_string())?
                    .retenus
                    .into_iter()
                    .filter(|d| d.canal == "ent")
                    .filter_map(|d| d.user_id)
                    .collect();
            for user in destinataires_notes(tx, etab, eleve_id).await? {
                if !retenus.contains(&user) {
                    continue;
                }
                inserer_notification(
                    tx,
                    etab,
                    user,
                    eleve_id,
                    "bulletin_publie",
                    &format!("Bulletin {} disponible", de(&prenom)),
                    &format!("Le bulletin « {periode} » {} est disponible dans l'espace évaluations.", de(&prenom)),
                    e.id,
                )
                .await?;
            }
        }
        // V14 : bulletin du logiciel tiers distribué. Avis aux destinataires FIGÉS à la distribution qui le restent au
        // traitement (lien encore sollicitable avec « voir les notes », ou compte de l'élève) ; bulletin encore distribué.
        crate::evaluations_v14::evenements::BULLETIN_TIERS_DISTRIBUE => {
            let Some(eleve_id) = e.eleve_id else {
                return Ok(());
            };
            let Some(bulletin_id) = e
                .payload
                .get("bulletin_id")
                .and_then(|v| v.as_str())
                .and_then(|s| Uuid::parse_str(s).ok())
            else {
                return Ok(());
            };
            let row: Option<(String, String)> = sqlx::query_as(
                r#"
                SELECT el.prenom, p.libelle
                  FROM eva_tiers_bulletin b
                  JOIN ent_eleve el ON el.id = b.eleve_id AND el.etablissement_id = b.etablissement_id
                  JOIN ent_periode p ON p.id = b.periode_id AND p.etablissement_id = b.etablissement_id
                 WHERE b.etablissement_id = $1 AND b.id = $2 AND b.eleve_id = $3 AND b.statut = 'distribue'
                "#,
            )
            .bind(etab)
            .bind(bulletin_id)
            .bind(eleve_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            let Some((prenom, periode)) = row else {
                return Ok(());
            };
            let figes: Vec<(Uuid,)> = sqlx::query_as(
                "SELECT user_id FROM eva_tiers_destinataire WHERE etablissement_id = $1 AND bulletin_id = $2",
            )
            .bind(etab)
            .bind(bulletin_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            let actuels = destinataires_notes(tx, etab, eleve_id).await?;
            for (user,) in figes {
                if !actuels.contains(&user) {
                    continue;
                }
                inserer_notification(
                    tx,
                    etab,
                    user,
                    eleve_id,
                    "bulletin_publie",
                    &format!("Bulletin {} disponible", de(&prenom)),
                    &format!("Le bulletin « {periode} » {} est disponible dans ses documents.", de(&prenom)),
                    e.id,
                )
                .await?;
            }
        }
        // Convocation à un rattrapage ou à une évaluation de remplacement : élève et familles (jamais la note ni le
        // motif de l'absence). La charge porte l'identifiant de séance (convocation groupée) ou de la ligne.
        crate::evaluations_v4::types_v4::RATTRAPAGE_CONVOQUE
        | crate::evaluations_v4::types_v4::REMPLACEMENT_CONVOQUE
        | crate::evaluations_v4b::types_v4b::RATTRAPAGE_INSCRIT => {
            let Some(cle) = e
                .payload
                .get("rattrapage_id")
                .and_then(|v| v.as_str())
                .and_then(|s| Uuid::parse_str(s).ok())
            else {
                return Ok(());
            };
            let lignes: Vec<(Uuid, String, String, chrono::NaiveDate, Option<chrono::NaiveTime>, Option<String>)> =
                sqlx::query_as(
                    "SELECT r.eleve_id, el.prenom, ev.titre, r.prevu_le, r.heure, r.lieu
                       FROM eva_rattrapage r
                       JOIN eva_evaluation ev ON ev.id = r.evaluation_id AND ev.etablissement_id = r.etablissement_id
                       JOIN ent_eleve el ON el.id = r.eleve_id AND el.etablissement_id = r.etablissement_id
                      WHERE r.etablissement_id = $1 AND r.evaluation_id = $2 AND (r.seance_id = $3 OR r.id = $3)
                        AND r.etat = 'convoque'
                      ORDER BY el.prenom, r.eleve_id",
                )
                .bind(etab)
                .bind(e.aggregate_id)
                .bind(cle)
                .fetch_all(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
            // Un avis par destinataire (frères et sœurs regroupés).
            let mut par_user: Vec<(Uuid, Uuid, Vec<String>)> = Vec::new();
            for (eleve_id, prenom, titre, jour, heure, lieu) in lignes {
                let mut corps = format!("{prenom} est convoqué(e) le {}", jour.format("%d/%m/%Y"));
                if let Some(h) = heure {
                    corps.push_str(&format!(" à {}", h.format("%H h %M")));
                }
                if let Some(l) = lieu {
                    corps.push_str(&format!(", {l}"));
                }
                corps.push_str(&format!(", pour « {titre} »."));
                for user in destinataires_notes(tx, etab, eleve_id).await? {
                    match par_user.iter_mut().find(|(u, _, _)| *u == user) {
                        Some((_, _, c)) => c.push(corps.clone()),
                        None => par_user.push((user, eleve_id, vec![corps.clone()])),
                    }
                }
            }
            for (user, eleve_id, corps) in par_user {
                inserer_notification(
                    tx,
                    etab,
                    user,
                    eleve_id,
                    "evaluation_rattrapage",
                    "Convocation à une évaluation",
                    &corps.join(" "),
                    e.id,
                )
                .await?;
            }
        }
        // `evaluations.publiee` : publication V3 (charge neutre, agrégat = évaluation) ; `evaluation.publiee` : ancien
        // événement. Les deux se lisent par les vues de compatibilité (`ent_devoir`, `ent_note` : lecture seule sur `eva_*`).
        "evaluation.publiee" | "evaluations.publiee" => {
            if !crate::structure_etab::structure::booleen(&mut *tx, etab, "evaluations.avis_note")
                .await
                .map_err(|e| e.to_string())?
            {
                return Ok(());
            }
            let row: Option<(String, String)> = sqlx::query_as(
                r#"
                SELECT d.titre, m.libelle
                  FROM ent_devoir d
                  JOIN ent_matiere m ON m.id = d.matiere_id AND m.etablissement_id = d.etablissement_id
                 WHERE d.etablissement_id = $1 AND d.id = $2 AND d.publie_le IS NOT NULL
                "#,
            )
            .bind(etab)
            .bind(e.aggregate_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            let Some((titre, matiere)) = row else {
                return Ok(());
            };
            let eleves: Vec<(Uuid, String)> = sqlx::query_as(
                r#"
                SELECT DISTINCT n.eleve_id, el.prenom
                  FROM ent_note n
                  JOIN ent_eleve el ON el.id = n.eleve_id AND el.etablissement_id = n.etablissement_id
                 WHERE n.etablissement_id = $1 AND n.devoir_id = $2
                   -- V3c : seul un élève qui a une NOTE est prévenu « nouvelle note » ; un absent, un dispensé, un
                   -- non-noté ou un résultat annulé n'est pas concerné (et son statut ne se déduit pas d'un avis).
                   AND n.statut = 'note'
                 ORDER BY el.prenom
                "#,
            )
            .bind(etab)
            .bind(e.aggregate_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            // Une notification par destinataire (frères et sœurs regroupés).
            let mut par_user: Vec<(Uuid, Uuid, Vec<String>)> = Vec::new();
            for (eleve_id, prenom) in eleves {
                for user in destinataires_notes(tx, etab, eleve_id).await? {
                    match par_user.iter_mut().find(|(u, _, _)| *u == user) {
                        Some((_, _, p)) => p.push(prenom.clone()),
                        None => par_user.push((user, eleve_id, vec![prenom.clone()])),
                    }
                }
            }
            for (user, eleve_id, prenoms) in par_user {
                inserer_notification(
                    tx,
                    etab,
                    user,
                    eleve_id,
                    "evaluation_publiee",
                    &format!("Nouvelle note en {matiere}"),
                    &format!(
                        "Les résultats de « {titre} » ({matiere}) sont disponibles pour {}.",
                        prenoms.join(", ")
                    ),
                    e.id,
                )
                .await?;
            }
        }
        // V7 (EVA-166) : demande de révision → les professeurs du cours ; réponse → le seul demandeur, s'il a encore le
        // droit de lire les notes de l'élève (lien relu au traitement). Ni note, ni message, ni réponse dans l'avis.
        crate::evaluations_v7::types_v7::REVISION_DEMANDEE | crate::evaluations_v7::types_v7::REVISION_REPONDUE => {
            let Some(revision_id) = e
                .payload
                .get("revision_id")
                .and_then(|v| v.as_str())
                .and_then(|s| Uuid::parse_str(s).ok())
            else {
                return Ok(());
            };
            let row: Option<(Uuid, Uuid, String, String, Uuid, String, chrono::NaiveDate)> = sqlx::query_as(
                r#"
                SELECT r.eleve_id, ev.cours_id, ev.titre, COALESCE(m.libelle, 'Autre enseignement'), d.demandeur, d.etat,
                       ev.date_eval
                  FROM eva_revision_demande d
                  JOIN eva_resultat r ON r.id = d.resultat_id AND r.etablissement_id = d.etablissement_id
                  JOIN eva_evaluation ev ON ev.id = r.evaluation_id AND ev.etablissement_id = r.etablissement_id
                  JOIN ent_cours co ON co.id = ev.cours_id AND co.etablissement_id = ev.etablissement_id
                  LEFT JOIN ent_matiere m ON m.id = co.matiere_id AND m.etablissement_id = co.etablissement_id
                 WHERE d.etablissement_id = $1 AND d.id = $2
                "#,
            )
            .bind(etab)
            .bind(revision_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            let Some((eleve_id, cours_id, titre, matiere, demandeur, etat, date_eval)) = row else {
                return Ok(());
            };
            if e.type_name == crate::evaluations_v7::types_v7::REVISION_DEMANDEE {
                if etat != "ouverte" {
                    return Ok(());
                }
                // M4 : seuls les services en vigueur (ouverts ou clos) dont le titulaire est ENCORE sur le cours au jour de
                // l'établissement (jamais avant la date de l'évaluation : une évaluation datée plus tard garde le
                // titulaire de son jour) ; un professeur réaffecté ou parti n'est plus prévenu, un service vacant non
                // plus. Le suppléant reste non prévenu (D-069 point 8 ; l'étendre est une décision du socle 8).
                let profs: Vec<(Uuid,)> = sqlx::query_as(
                    "SELECT DISTINCT s.prof_user_id FROM ent_service_enseignement s
                      WHERE s.etablissement_id = $1 AND s.cours_id = $2 AND s.etat IN ('ouvert', 'clos')
                        AND ent_prof_sur_cours($1, $2, s.prof_user_id, GREATEST(ent_jour_etablissement($1), $3), false)",
                )
                .bind(etab)
                .bind(cours_id)
                .bind(date_eval)
                .fetch_all(&mut *tx)
                .await
                .map_err(|e| e.to_string())?;
                for (prof,) in profs {
                    inserer_notification(
                        tx,
                        etab,
                        prof,
                        eleve_id,
                        "revision_demandee",
                        &format!("Demande de révision en {matiere}"),
                        &format!("Une demande de révision vous est adressée sur « {titre} » ({matiere}). Elle est à lire dans l'espace évaluations."),
                        e.id,
                    )
                    .await?;
                }
            } else {
                if etat != "repondue" || !destinataires_notes(tx, etab, eleve_id).await?.contains(&demandeur) {
                    return Ok(());
                }
                inserer_notification(
                    tx,
                    etab,
                    demandeur,
                    eleve_id,
                    "revision_repondue",
                    "Réponse à votre demande de révision",
                    &format!("Une réponse a été donnée à votre demande sur « {titre} » ({matiere}). Elle est à lire dans l'espace évaluations."),
                    e.id,
                )
                .await?;
            }
        }
        // V8 (EVA-179, EVA-239) : relance ou rappel J-7 / J-2 → le professeur visé, relu au traitement. Des nombres,
        // jamais un nom d'élève ; l'avis n'est rattaché à aucun élève.
        crate::evaluations_v8::types_v8::RELANCE | crate::evaluations_v8::types_v8::RAPPEL_SAISIE => {
            let Some(relance_id) = e.payload.get("relance_id").and_then(|v| v.as_str()).and_then(|s| Uuid::parse_str(s).ok())
            else {
                return Ok(());
            };
            let row: Option<(Uuid, String, Option<String>, String)> = sqlx::query_as(
                "SELECT r.prof_user_id, r.nature, r.message, c.libelle
                   FROM eva_relance r JOIN ent_classe c ON c.id = r.classe_id AND c.etablissement_id = r.etablissement_id
                  WHERE r.etablissement_id = $1 AND r.id = $2",
            )
            .bind(etab)
            .bind(relance_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            let Some((prof, nature, message, classe)) = row else {
                return Ok(());
            };
            let titre = if nature == "manuelle" {
                format!("Relance de la direction : classe {classe}")
            } else {
                format!("Arrêt des notes bientôt : classe {classe}")
            };
            inserer_notification_personnel(
                tx,
                etab,
                prof,
                if nature == "manuelle" { "evaluations_relance" } else { "evaluations_rappel_saisie" },
                &titre,
                message.as_deref().unwrap_or("Des évaluations restent à compléter pour cette classe."),
                e.id,
            )
            .await?;
        }
        // V8 (EVA-190) : décision sur une demande de correction → son demandeur.
        crate::evaluations_v8::types_v8::CORRECTION_DECIDEE => {
            let Some(demande_id) = e.payload.get("demande_id").and_then(|v| v.as_str()).and_then(|s| Uuid::parse_str(s).ok())
            else {
                return Ok(());
            };
            let row: Option<(Uuid, String, String)> = sqlx::query_as(
                "SELECT d.demandeur, d.etat, ev.titre
                   FROM eva_correction_demande d
                   JOIN eva_resultat r ON r.id = d.resultat_id AND r.etablissement_id = d.etablissement_id
                   JOIN eva_evaluation ev ON ev.id = r.evaluation_id AND ev.etablissement_id = r.etablissement_id
                  WHERE d.etablissement_id = $1 AND d.id = $2",
            )
            .bind(etab)
            .bind(demande_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| e.to_string())?;
            let Some((demandeur, etat, titre)) = row else {
                return Ok(());
            };
            if !["acceptee", "refusee"].contains(&etat.as_str()) {
                return Ok(());
            }
            inserer_notification_personnel(
                tx,
                etab,
                demandeur,
                "evaluations_correction_decidee",
                "Décision sur votre demande de correction",
                &format!(
                    "Votre demande de correction sur « {titre} » a été {}. Le détail est dans l'espace évaluations.",
                    if etat == "acceptee" { "acceptée" } else { "refusée" }
                ),
                e.id,
            )
            .await?;
        }
        _ => {}
    }
    Ok(())
}

impl Consommateur for ConsommateurEvaluations {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_EVALUATIONS
    }

    fn types(&self) -> &'static [&'static str] {
        TYPES_EVALUATIONS
    }

    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(notifier_evaluations(tx, evt))
    }
}
