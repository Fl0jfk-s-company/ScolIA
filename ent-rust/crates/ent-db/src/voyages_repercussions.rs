//! Socle 42, lot V7a : le cœur bouge, le séjour suit (conception `42_SORTIES_VOYAGES.md` §6.4, R-SV3, R-SV35).
//!
//! Consommateur `d42.voyages_repercussions`, **rejouable** (clé unique événement × participant × effet).
//!
//! | Événement du cœur | Effet sur les séjours à venir de l'élève | Mode |
//! |---|---|---|
//! | `eleve.sortie` (départ constaté, `status = sorti`) | participant → `retire` (motif « autre », texte fixe) ; avoir **proposé** par la règle de désistement (V2a) ; attendu de l'internat et liste confirmée recalculés | auto |
//! | `eleve.decede` (ou `eleve.sortie` d'un élève décédé) | idem, motif « famille » (avoir à titre de motif légitime) ; aucune relance ne vise plus un participant retiré | auto |
//! | `scolarite.classe_changed` | si la sortie vise l'ancienne classe (de l'année de la sortie) et plus la nouvelle : tâche « garder ou retirer » pour l'organisateur | tâche |
//!
//! Les autres lignes du §6.4 (majorité, autorité parentale, PAI, EDT, engagement d'un agent…) relèvent des lots suivants ;
//! la **fusion** de fiches est déjà portée par le registre de fusion (`ent_sortie_participant` suit l'élève conservé).
//!
//! Règles tenues : chaque effet est journalisé **avec sa source** (`ent_sortie_repercussion`, journal de la sortie) ;
//! **rien n'est envoyé aux familles ni aux prestataires** (R-SV3) : seul le porteur reçoit un avis interne, au texte fixe,
//! **sans nom d'élève** ni motif ; un décès n'apparaît nulle part (aucun détail, R-E12). Un élève sorti ou décédé n'est
//! jamais retiré d'une sortie déjà partie (`en_cours`, `rentree`) ni close.

use chrono::Utc;
use ent_auth::Action;
use ent_events::types;
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::outbox::{Consommateur, EvenementDistribue, FutureTraitement};
use crate::ref_commun::{conflit, db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_argent_repo::{avant_depart_participant, verrou_sortie, ETATS_PAYANTS};
use crate::voyages_argent_v3::internat_resynchroniser;
use crate::voyages_repo::{
    charger_avec_acces, fait_participant_a, interdit, journaliser, rouvrir_liste, tx, Fait,
    SortieLigne,
};

pub const CONSOMMATEUR_REPERCUSSIONS: &str = "d42.voyages_repercussions";

const TYPES: &[&str] = &[
    types::ELEVE_SORTIE,
    types::ELEVE_DECEDE,
    types::SCOLARITE_CLASSE_CHANGED,
    types::PERSONNEL_ENGAGEMENT_SUSPENDU,
    types::REFERENTIEL_ANNEE_CLOTUREE,
    types::ELEVE_MAJEUR,
    types::ELEVE_LIEN_UPDATED,
];

/// États d'un participant que l'on peut encore retirer d'une liste (ni parti, ni rentré, ni déjà sorti de la liste).
const ETATS_RETIRABLES: [&str; 5] = ["propose", "inscrit", "liste_attente", "pret", "bloque"];

/// Texte fixe du fait de retrait : aucune donnée de l'élève, aucun motif de départ.
const TEXTE_RETRAIT: &str = "Répercussion automatique d'un changement de la scolarité";

pub struct ConsommateurRepercussions;

fn sql(e: sqlx::Error) -> String {
    e.to_string()
}

fn erreur(e: EntDbError) -> String {
    format!("{e:?}")
}

/// Sorties encore modifiables par le cœur : ni partie, ni terminée.
const SORTIE_A_VENIR: &str = "s.etat NOT IN ('close', 'refusee', 'annulee', 'en_cours', 'rentree')";

#[derive(FromRow)]
struct Cible {
    participant_id: Uuid,
    sortie_id: Uuid,
}

/// Acteur système : l'auteur de l'événement s'il est connu, sinon le créateur de la sortie. Aucun droit n'est consulté
/// (c'est le cœur qui a décidé) ; l'identité sert à la trace.
async fn acteur_de(
    tx: &mut PgConnection,
    etab: Uuid,
    evt_actor: Option<&str>,
    sortie: Uuid,
) -> Result<Option<Uuid>, String> {
    if let Some(u) = evt_actor.and_then(|a| Uuid::parse_str(a).ok()) {
        return Ok(Some(u));
    }
    // Sans auteur exploitable (événement d'un import, identifiant non UUID) : le créateur de la sortie, puis le porteur.
    sqlx::query_scalar(
        "SELECT COALESCE(s.cree_par_user_id, p.user_id)
           FROM ent_sortie s
           LEFT JOIN ent_personne p ON p.etablissement_id = s.etablissement_id AND p.id = s.porteur_personne_id
          WHERE s.etablissement_id = $1 AND s.id = $2",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_optional(&mut *tx)
    .await
    .map(Option::flatten)
    .map_err(sql)
}

async fn avis_porteur(
    tx: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
    evt: Uuid,
    nature: &'static str,
    titre: &str,
    corps: &str,
) -> Result<(), String> {
    let porteur: Option<Uuid> = sqlx::query_scalar(
        "SELECT p.user_id FROM ent_sortie s
           JOIN ent_personne p ON p.etablissement_id = s.etablissement_id AND p.id = s.porteur_personne_id
           JOIN ent_membership m ON m.etablissement_id = s.etablissement_id AND m.user_id = p.user_id
          WHERE s.etablissement_id = $1 AND s.id = $2",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_optional(&mut *tx)
    .await
    .map_err(sql)?
    .flatten();
    let Some(user_id) = porteur else {
        return Ok(());
    };
    notifier_personne(
        &mut *tx,
        EnvoiAPlanifier {
            etablissement_id: etab,
            user_id,
            kind: nature,
            titre,
            corps,
            eleve_id: None,
            notification_id: None,
            source_type: "evenement",
            source_id: evt,
            cle_dedup: format!("evt:{evt}:{nature}:{sortie}"),
            droit_requis: None,
            regroupable: false,
            canaux_voulus: &["email", "push"],
        },
        evt,
        Utc::now(),
    )
    .await
    .map(|_| ())
    .map_err(|x| x.to_string())
}

/// Départ constaté ou décès : retire l'élève des listes des sorties à venir.
async fn retirer_des_sorties(
    tx: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    evt: &EvenementDistribue,
    motif_code: &'static str,
) -> Result<(), String> {
    let e = evt.event();
    // R-E12 : un décès n'apparaît nulle part ; la trace et le journal portent toujours `eleve.sortie`.
    let source_type = types::ELEVE_SORTIE;
    let cibles: Vec<Cible> = sqlx::query_as(&format!(
        "SELECT p.id AS participant_id, p.sortie_id
           FROM ent_sortie_participant p
           JOIN ent_sortie s ON s.etablissement_id = p.etablissement_id AND s.id = p.sortie_id
          WHERE p.etablissement_id = $1 AND p.eleve_id = $2 AND p.etat = ANY($3) AND {SORTIE_A_VENIR}
          ORDER BY p.sortie_id, p.id"
    ))
    .bind(etab)
    .bind(eleve)
    .bind(ETATS_RETIRABLES.iter().map(|x| x.to_string()).collect::<Vec<_>>())
    .fetch_all(&mut *tx)
    .await
    .map_err(sql)?;
    for c in cibles {
        // Même ordre de verrous que les commandes de la liste (M1 de V2a) : verrou de la sortie, puis la ligne.
        verrou_sortie(tx, c.sortie_id).await.map_err(erreur)?;
        let s: Option<SortieLigne> = sqlx::query_as(&format!(
            "SELECT s.* FROM ent_sortie s WHERE s.etablissement_id = $1 AND s.id = $2 AND {SORTIE_A_VENIR} FOR UPDATE"
        ))
        .bind(etab)
        .bind(c.sortie_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(sql)?;
        let Some(s) = s else { continue };
        let actuel: Option<String> = sqlx::query_scalar(
            "SELECT etat FROM ent_sortie_participant
              WHERE etablissement_id = $1 AND id = $2 AND etat = ANY($3) FOR UPDATE",
        )
        .bind(etab)
        .bind(c.participant_id)
        .bind(
            ETATS_RETIRABLES
                .iter()
                .map(|x| x.to_string())
                .collect::<Vec<_>>(),
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(sql)?;
        let Some(actuel) = actuel else { continue };
        // Idempotence : la trace est posée la première, un rejeu s'arrête ici.
        let pose = sqlx::query(
            "INSERT INTO ent_sortie_repercussion
                 (id, etablissement_id, sortie_id, participant_id, eleve_id, evenement_id, evenement_type, effet, mode, etat)
             VALUES ($1,$2,$3,$4,$5,$6,$7,'participant_retire','auto','appliquee')
             ON CONFLICT (etablissement_id, evenement_id, participant_id, effet) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(c.sortie_id)
        .bind(c.participant_id)
        .bind(eleve)
        .bind(e.id)
        .bind(source_type)
        .execute(&mut *tx)
        .await
        .map_err(sql)?;
        if pose.rows_affected() == 0 {
            continue;
        }
        let Some(user) = acteur_de(tx, etab, e.actor_user_id.as_deref(), c.sortie_id).await? else {
            tracing::warn!(sortie = %c.sortie_id, "répercussion sans auteur connu : transaction annulée");
            return Err("auteur introuvable pour la trace de la répercussion".into());
        };
        let a = Acteur {
            etablissement_id: etab,
            user_id: user,
            role: "systeme",
        };
        let maintenant = Utc::now();
        if ETATS_PAYANTS.contains(&actuel.as_str()) {
            avant_depart_participant(tx, &a, &s, c.participant_id, "retire", motif_code)
                .await
                .map_err(erreur)?;
        }
        sqlx::query("UPDATE ent_sortie_participant SET etat = 'retire', rang_attente = NULL, modifie_le = now() WHERE id = $1 AND etablissement_id = $2")
            .bind(c.participant_id)
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(sql)?;
        internat_resynchroniser(tx, &a, c.sortie_id, maintenant)
            .await
            .map_err(erreur)?;
        fait_participant_a(
            tx,
            &a,
            c.participant_id,
            "retrait",
            Some(&actuel),
            "retire",
            Some(motif_code),
            Some(TEXTE_RETRAIT),
            maintenant,
        )
        .await
        .map_err(erreur)?;
        journaliser(
            tx,
            &a,
            c.sortie_id,
            Fait {
                motif: Some(source_type),
                ..Fait::simple("repercussion_participant_retire")
            },
        )
        .await
        .map_err(erreur)?;
        rouvrir_liste(tx, &a, &s, "participant_retire", 1)
            .await
            .map_err(erreur)?;
        avis_porteur(
            tx,
            etab,
            c.sortie_id,
            e.id,
            "voyages_repercussion_retrait",
            "Un participant a été retiré de la liste",
            "La scolarité d'un élève inscrit à une de vos sorties a changé : il a été retiré de la liste, qui est à reconfirmer. \
             Ouvrez la sortie pour voir la répercussion ; rien n'a été envoyé aux familles ni aux prestataires.",
        )
        .await?;
    }
    Ok(())
}

/// Changement de classe : tâche « garder ou retirer » quand la sortie visait l'ancienne classe (code, année de la sortie)
/// et ne vise plus la nouvelle.
async fn classe_changee(
    tx: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    evt: &EvenementDistribue,
) -> Result<(), String> {
    let e = evt.event();
    if e.payload.get("kind").and_then(|v| v.as_str()) != Some("classe") {
        return Ok(());
    }
    let (Some(ancienne), Some(nouvelle)) = (
        e.payload.get("ancienne_valeur").and_then(|v| v.as_str()),
        e.payload.get("nouvelle_valeur").and_then(|v| v.as_str()),
    ) else {
        return Ok(());
    };
    let cibles: Vec<Cible> = sqlx::query_as(&format!(
        "SELECT p.id AS participant_id, p.sortie_id
           FROM ent_sortie_participant p
           JOIN ent_sortie s ON s.etablissement_id = p.etablissement_id AND s.id = p.sortie_id
          WHERE p.etablissement_id = $1 AND p.eleve_id = $2 AND p.etat = ANY($3) AND {SORTIE_A_VENIR}
            AND EXISTS (SELECT 1 FROM ent_sortie_public sp JOIN ent_classe c ON c.id = sp.classe_id
                         WHERE sp.etablissement_id = s.etablissement_id AND sp.sortie_id = s.id
                           AND c.etablissement_id = s.etablissement_id AND c.annee_id = s.annee_id AND c.code = $4)
            AND NOT EXISTS (SELECT 1 FROM ent_sortie_public sp JOIN ent_classe c ON c.id = sp.classe_id
                             WHERE sp.etablissement_id = s.etablissement_id AND sp.sortie_id = s.id
                               AND c.etablissement_id = s.etablissement_id AND c.annee_id = s.annee_id AND c.code = $5)
          ORDER BY p.sortie_id, p.id"
    ))
    .bind(etab)
    .bind(eleve)
    .bind(ETATS_RETIRABLES.iter().map(|x| x.to_string()).collect::<Vec<_>>())
    .bind(ancienne)
    .bind(nouvelle)
    .fetch_all(&mut *tx)
    .await
    .map_err(sql)?;
    for c in cibles {
        let pose = sqlx::query(
            "INSERT INTO ent_sortie_repercussion
                 (id, etablissement_id, sortie_id, participant_id, eleve_id, evenement_id, evenement_type, effet, mode, etat)
             VALUES ($1,$2,$3,$4,$5,$6,$7,'garder_ou_retirer','tache','a_traiter')
             ON CONFLICT (etablissement_id, evenement_id, participant_id, effet) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(c.sortie_id)
        .bind(c.participant_id)
        .bind(eleve)
        .bind(e.id)
        .bind(&e.type_name)
        .execute(&mut *tx)
        .await
        .map_err(sql)?;
        if pose.rows_affected() == 0 {
            continue;
        }
        avis_porteur(
            tx,
            etab,
            c.sortie_id,
            e.id,
            "voyages_repercussion_classe",
            "Un participant a changé de classe",
            "Un élève inscrit à une de vos sorties a changé de classe, que la sortie ne vise plus : décidez de le garder ou de le \
             retirer depuis la liste des répercussions de la sortie.",
        )
        .await?;
    }
    Ok(())
}

/// Journal de la sortie avec sa source, une seule fois par (événement, sortie) : la source est `type:identifiant`.
async fn journaliser_source(
    tx: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
    action: &str,
    evt: &EvenementDistribue,
) -> Result<bool, String> {
    let e = evt.event();
    let source = format!("{}:{}", e.type_name, e.id);
    let deja: bool = sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_sortie_journal WHERE etablissement_id = $1 AND sortie_id = $2 AND action = $3 AND motif = $4)",
    )
    .bind(etab)
    .bind(sortie)
    .bind(action)
    .bind(&source)
    .fetch_one(&mut *tx)
    .await
    .map_err(sql)?;
    if deja {
        return Ok(false);
    }
    let acteur = acteur_de(tx, etab, e.actor_user_id.as_deref(), sortie).await?;
    sqlx::query(
        "INSERT INTO ent_sortie_journal (id, etablissement_id, sortie_id, acteur_user_id, action, motif)
         VALUES ($1,$2,$3,$4,$5,$6)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(sortie)
    .bind(acteur)
    .bind(action)
    .bind(&source)
    .execute(&mut *tx)
    .await
    .map_err(sql)?;
    Ok(true)
}

/// Engagement d'un agent suspendu : s'il encadre une sortie à venir qui chevauche la suspension, le porteur est prévenu
/// (tâche : remplacer ou garder). Le motif de la suspension n'est jamais lu ni recopié ; le journal porte la source.
async fn encadrant_indisponible(
    tx: &mut PgConnection,
    etab: Uuid,
    evt: &EvenementDistribue,
) -> Result<(), String> {
    let e = evt.event();
    let Some(agent) = e
        .payload
        .get("agent_id")
        .and_then(|v| v.as_str())
        .and_then(|v| Uuid::parse_str(v).ok())
    else {
        return Ok(());
    };
    let du = e
        .payload
        .get("du")
        .and_then(|v| v.as_str())
        .and_then(|v| v.parse::<chrono::NaiveDate>().ok());
    let au = e
        .payload
        .get("au")
        .and_then(|v| v.as_str())
        .and_then(|v| v.parse::<chrono::NaiveDate>().ok());
    let Some(du) = du else { return Ok(()) };
    let sorties: Vec<Uuid> = sqlx::query_scalar(&format!(
        "SELECT s.id FROM ent_sortie s
           JOIN ent_sortie_encadrant en ON en.etablissement_id = s.etablissement_id AND en.sortie_id = s.id
           JOIN ent_agent a ON a.etablissement_id = en.etablissement_id AND a.personne_id = en.personne_id
          WHERE s.etablissement_id = $1 AND a.id = $2 AND {SORTIE_A_VENIR}
            AND (s.fin AT TIME ZONE 'Europe/Paris')::date >= $3
            AND ($4::date IS NULL OR (s.debut AT TIME ZONE 'Europe/Paris')::date <= $4)
          ORDER BY s.id"
    ))
    .bind(etab)
    .bind(agent)
    .bind(du)
    .bind(au)
    .fetch_all(&mut *tx)
    .await
    .map_err(sql)?;
    for sortie in sorties {
        if !journaliser_source(tx, etab, sortie, "repercussion_encadrant_indisponible", evt).await?
        {
            continue;
        }
        avis_porteur(
            tx,
            etab,
            sortie,
            e.id,
            "voyages_repercussion_encadrant",
            "Un encadrant n'est plus disponible",
            "Un encadrant d'une de vos sorties est indisponible pendant la sortie : vérifiez l'encadrement et remplacez-le si besoin \
             depuis la sortie. Rien n'a été modifié ni envoyé.",
        )
        .await?;
    }
    Ok(())
}

/// Majorité atteinte ou lien familial modifié : qui signe pour l'élève change. Pour chaque sortie à venir où il est
/// participant, journal avec source et avis interne au porteur (sans nom ni motif), **une fois par événement et par sortie**.
/// Rien n'est modifié ni envoyé aux familles : les autorisations déjà données restent lisibles, le porteur vérifie les exigences.
async fn signataires_modifies(
    tx: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    evt: &EvenementDistribue,
    majeur: bool,
) -> Result<(), String> {
    let e = evt.event();
    let sorties: Vec<Uuid> = sqlx::query_scalar(&format!(
        "SELECT DISTINCT p.sortie_id
           FROM ent_sortie_participant p
           JOIN ent_sortie s ON s.etablissement_id = p.etablissement_id AND s.id = p.sortie_id
          WHERE p.etablissement_id = $1 AND p.eleve_id = $2 AND p.etat = ANY($3) AND {SORTIE_A_VENIR}
          ORDER BY p.sortie_id"
    ))
    .bind(etab)
    .bind(eleve)
    .bind(ETATS_RETIRABLES.iter().map(|x| x.to_string()).collect::<Vec<_>>())
    .fetch_all(&mut *tx)
    .await
    .map_err(sql)?;
    for sortie in sorties {
        let action = if majeur {
            "repercussion_participant_majeur"
        } else {
            "repercussion_signataires_modifies"
        };
        if !journaliser_source(tx, etab, sortie, action, evt).await? {
            continue;
        }
        // Un import ou une fiche reprise en plusieurs fois modifie beaucoup de liens le même jour : un seul avis par sortie et
        // par jour, le journal garde chaque modification.
        let deja_avise: bool = sqlx::query_scalar(
            "SELECT count(*) > 1 FROM ent_sortie_journal
              WHERE etablissement_id = $1 AND sortie_id = $2 AND action = $3
                AND ent_aujourdhui_etab($1, a) = ent_aujourdhui_etab($1, now())",
        )
        .bind(etab)
        .bind(sortie)
        .bind(action)
        .fetch_one(&mut *tx)
        .await
        .map_err(sql)?;
        if !majeur && deja_avise {
            continue;
        }
        let (nature, titre, corps) = if majeur {
            (
                "voyages_repercussion_majeur",
                "Un participant est devenu majeur",
                "Un élève inscrit à une de vos sorties est devenu majeur : il signe désormais lui-même ses autorisations. Vérifiez les \
                 exigences de la sortie. Rien n'a été modifié ni envoyé.",
            )
        } else {
            (
                "voyages_repercussion_signataires",
                "Les responsables d'un participant ont changé",
                "Les responsables légaux d'un élève inscrit à une de vos sorties ont été modifiés : vérifiez qui doit signer ses \
                 autorisations. Rien n'a été modifié ni envoyé.",
            )
        };
        avis_porteur(tx, etab, sortie, e.id, nature, titre, corps).await?;
    }
    Ok(())
}

/// Année scolaire clôturée : les sorties de cette année qui ne sont pas closes sont signalées à la direction (une fois par
/// sortie), qui décide de les clore ou de les annuler.
async fn annee_cloturee(
    tx: &mut PgConnection,
    etab: Uuid,
    evt: &EvenementDistribue,
) -> Result<(), String> {
    let e = evt.event();
    let sorties: Vec<Uuid> = sqlx::query_scalar(
        "SELECT s.id FROM ent_sortie s
          WHERE s.etablissement_id = $1 AND s.annee_id = $2 AND s.etat NOT IN ('close', 'refusee', 'annulee', 'brouillon')
          ORDER BY s.id",
    )
    .bind(etab)
    .bind(e.aggregate_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(sql)?;
    if sorties.is_empty() {
        return Ok(());
    }
    let roles: Vec<String> = crate::voyages_reactions::roles_avec_action(Action::VoyagesValider)
        .into_iter()
        .map(String::from)
        .collect();
    let direction: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT m.user_id FROM ent_membership m WHERE m.etablissement_id = $1 AND m.role = ANY($2) ORDER BY m.user_id",
    )
    .bind(etab)
    .bind(&roles)
    .fetch_all(&mut *tx)
    .await
    .map_err(sql)?;
    let mut nouvelles = 0usize;
    for sortie in &sorties {
        if journaliser_source(tx, etab, *sortie, "repercussion_annee_cloturee", evt).await? {
            nouvelles += 1;
        }
    }
    if nouvelles == 0 {
        return Ok(());
    }
    let corps = format!(
        "L'année scolaire est clôturée et {nouvelles} sortie(s) de cette année ne sont pas closes : ouvrez le tableau des sorties pour les clore ou les annuler."
    );
    for user_id in direction {
        notifier_personne(
            &mut *tx,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id,
                kind: "voyages_repercussion_annee",
                titre: "Des sorties ne sont pas closes",
                corps: &corps,
                eleve_id: None,
                notification_id: None,
                source_type: "evenement",
                source_id: e.id,
                cle_dedup: format!("evt:{}:voyages_repercussion_annee", e.id),
                droit_requis: None,
                regroupable: false,
                canaux_voulus: &["email", "push"],
            },
            e.id,
            Utc::now(),
        )
        .await
        .map_err(|x| x.to_string())?;
    }
    Ok(())
}

async fn traiter(tx: &mut PgConnection, evt: &EvenementDistribue) -> Result<(), String> {
    let etab = evt.etablissement_id();
    let e = evt.event();
    sqlx::query("SELECT set_config('app.etablissement_id', $1, true)")
        .bind(etab.to_string())
        .execute(&mut *tx)
        .await
        .map_err(sql)?;
    match e.type_name.as_str() {
        t if t == types::PERSONNEL_ENGAGEMENT_SUSPENDU => {
            return encadrant_indisponible(tx, etab, evt).await
        }
        t if t == types::REFERENTIEL_ANNEE_CLOTUREE => return annee_cloturee(tx, etab, evt).await,
        _ => {}
    }
    let Some(eleve) = e.eleve_id else {
        return Ok(());
    };
    match e.type_name.as_str() {
        t if t == types::ELEVE_DECEDE => retirer_des_sorties(tx, etab, eleve, evt, "famille").await,
        t if t == types::ELEVE_SORTIE => {
            // Une sortie datée du futur (`status` « actif ») n'a encore rien changé.
            if e.payload.get("status").and_then(|v| v.as_str()) != Some("sorti") {
                return Ok(());
            }
            // Le décès émet aussi `eleve.sortie` : le motif légitime l'emporte, quel que soit l'ordre de distribution.
            let deces: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_metier_event WHERE etablissement_id = $1 AND eleve_id = $2 AND type = $3)",
            )
            .bind(etab)
            .bind(eleve)
            .bind(types::ELEVE_DECEDE)
            .fetch_one(&mut *tx)
            .await
            .map_err(sql)?;
            retirer_des_sorties(
                tx,
                etab,
                eleve,
                evt,
                if deces { "famille" } else { "autre" },
            )
            .await
        }
        t if t == types::SCOLARITE_CLASSE_CHANGED => classe_changee(tx, etab, eleve, evt).await,
        t if t == types::ELEVE_MAJEUR => signataires_modifies(tx, etab, eleve, evt, true).await,
        t if t == types::ELEVE_LIEN_UPDATED => {
            signataires_modifies(tx, etab, eleve, evt, false).await
        }
        _ => Ok(()),
    }
}

impl Consommateur for ConsommateurRepercussions {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_REPERCUSSIONS
    }

    fn types(&self) -> &'static [&'static str] {
        TYPES
    }

    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(traiter(tx, evt))
    }
}

// ───────────────────────── Lecture et décision (organisateur) ─────────────────────────

/// Une répercussion du cœur sur la sortie. Ni nom ni motif : `eleve_id` et `participant_id` se résolvent dans la liste des
/// participants, qui applique déjà les protections de la fiche.
#[derive(Debug, Clone, Serialize, FromRow)]
pub struct RepercussionVue {
    pub id: Uuid,
    pub participant_id: Uuid,
    pub eleve_id: Uuid,
    pub evenement_type: String,
    pub effet: String,
    pub mode: String,
    pub etat: String,
    pub decision: Option<String>,
    pub cree_le: chrono::DateTime<Utc>,
    pub traitee_le: Option<chrono::DateTime<Utc>>,
}

impl PgEnt {
    /// R-SV35 : répercussions du cœur sur la sortie (porteur et gestionnaires des participants). Les tâches à traiter en tête.
    pub async fn voyage_repercussions(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<Vec<RepercussionVue>, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !(acces.porteur || acces.a(Action::VoyagesParticipants)) {
            return Err(introuvable());
        }
        let v = sqlx::query_as::<_, RepercussionVue>(
            "SELECT id, participant_id, eleve_id, evenement_type, effet, mode, etat, decision, cree_le, traitee_le
               FROM ent_sortie_repercussion WHERE etablissement_id = $1 AND sortie_id = $2
              ORDER BY (etat = 'a_traiter') DESC, cree_le DESC, id LIMIT 500",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Décide une tâche « garder ou retirer » : `garder`, `retirer` (retrait motivé par l'établissement, comme VOY-146) ou
    /// `ecarter` (sans suite). Une tâche déjà décidée est un conflit.
    pub async fn voyage_repercussion_decider(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        repercussion_id: Uuid,
        decision: &str,
    ) -> Result<(), EntDbError> {
        if !matches!(decision, "garder" | "retirer" | "ecarter") {
            return Err(invalide());
        }
        let (participant, etat): (Uuid, String) = {
            let mut t = tx(self, a).await?;
            let (_s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
            if !acces.gere(Action::VoyagesParticipants) {
                return Err(interdit());
            }
            let r: Option<(Uuid, String)> = sqlx::query_as(
                "SELECT participant_id, etat FROM ent_sortie_repercussion
                  WHERE etablissement_id = $1 AND sortie_id = $2 AND id = $3 AND mode = 'tache'",
            )
            .bind(a.etablissement_id)
            .bind(id)
            .bind(repercussion_id)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?;
            t.commit().await.map_err(db)?;
            r.ok_or_else(introuvable)?
        };
        if etat != "a_traiter" {
            return Err(conflit());
        }
        if decision == "retirer" {
            match self
                .voyage_participant_retirer(
                    a,
                    id,
                    participant,
                    "decision_etablissement",
                    Some("Changement de classe"),
                )
                .await
            {
                Ok(()) => {}
                // Déjà retiré entre-temps : la décision reste vraie, la tâche se clôt.
                Err(EntDbError::Domain(domain_eleve::DomainError::Conflit)) => {}
                Err(e) => return Err(e),
            }
        }
        let mut t = tx(self, a).await?;
        let n = sqlx::query(
            "UPDATE ent_sortie_repercussion
                SET etat = CASE WHEN $4 = 'ecarter' THEN 'ecartee' ELSE 'traitee' END,
                    decision = CASE WHEN $4 = 'ecarter' THEN NULL ELSE $4 END,
                    traitee_le = now(), traitee_par_user_id = $5
              WHERE etablissement_id = $1 AND sortie_id = $2 AND id = $3 AND etat = 'a_traiter'",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(repercussion_id)
        .bind(decision)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit());
        }
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                motif: Some(decision),
                ..Fait::simple("repercussion_decidee")
            },
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(())
    }
}
