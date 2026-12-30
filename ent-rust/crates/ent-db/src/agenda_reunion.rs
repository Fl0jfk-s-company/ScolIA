//! Réunions (socle 19, lot AG7) : ordre du jour, convocation, émargement, compte rendu et suites.
//!
//! Une réunion **complète un événement de l'agenda** (date, lieu, participants, réponses : lot AG1).
//! Droits : créer demande `agenda.evenements.creer` et d'être l'organisateur de l'événement ; l'ordre du
//! jour, les présences, le compte rendu et les suites sont tenus par l'organisateur ou le secrétaire de
//! séance ; convoquer et diffuser le compte rendu sont réservés à l'organisateur, avec confirmation.
//! Un lecteur qui n'est ni l'un d'eux ni participant d'un événement publié reçoit « introuvable ».
//! Une famille ne voit que sa propre présence et jamais les autres participants. Le compte rendu diffusé
//! fige ordre du jour, présences et texte.

#![allow(clippy::too_many_arguments, clippy::type_complexity)]

use std::collections::BTreeSet;

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use ent_auth::Action;
use ent_events::{AggregateKind, MetierEventDraft};
use ent_types::agenda_reunion::*;
use serde_json::json;
use uuid::Uuid;

use crate::agenda::{journaliser, nettoyer, tz_sql};
use crate::notifications::{db, notifier_personne, EnvoiAPlanifier};
use crate::outbox::Publier;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

pub const POINTS_MAX: usize = 40;
const COMPTE_RENDU_MAX: usize = 20_000;

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

fn est_famille(role: &str) -> bool {
    matches!(role, "parent" | "eleve")
}

fn code_connu(liste: &[(&str, &str)], code: &str) -> bool {
    liste.iter().any(|(c, _)| *c == code)
}

/// État affiché d'une réunion, déduit des faits.
pub fn etat_reunion(statut_evenement: &str, convoquee: bool, diffusee: bool) -> &'static str {
    if statut_evenement == "annule" {
        "annulee"
    } else if diffusee {
        "compte_rendu"
    } else if convoquee {
        "convoquee"
    } else {
        "preparation"
    }
}

/// Délai par défaut d'un type de réunion : (jours, jours en urgence). Le conseil pédagogique suit le code de
/// l'éducation (8 jours, 3 en urgence) ; les autres types n'imposent rien tant que l'établissement ne le règle pas.
pub fn delai_par_defaut(type_reunion: &str) -> (i16, Option<i16>) {
    match type_reunion {
        "conseil_pedagogique" => (8, Some(3)),
        _ => (0, None),
    }
}

/// Contrôle R-AG10 à la convocation. `Ok(true)` : convocation d'urgence à consigner avec son motif.
pub fn controler_delai(
    jours_avant: i64,
    delai: i16,
    urgence: Option<i16>,
    motif: Option<&str>,
) -> Result<bool, &'static str> {
    if delai == 0 || jours_avant >= i64::from(delai) {
        return Ok(false);
    }
    let Some(minimum) = urgence else {
        return Err("le délai de convocation n'est pas respecté : reportez la réunion, ou réglez le délai de ce type de réunion");
    };
    if jours_avant < i64::from(minimum) {
        return Err("trop tard, même en urgence : reportez la réunion");
    }
    if motif.is_none_or(|m| m.trim().is_empty()) {
        return Err("sous le délai de convocation : indiquez le motif de l'urgence");
    }
    Ok(true)
}

async fn delai_regle(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    type_reunion: &str,
) -> Result<(i16, Option<i16>), EntDbError> {
    let regle: Option<(i16, Option<i16>)> = sqlx::query_as(
        "SELECT delai_jours, urgence_jours FROM ent_reunion_delai
          WHERE etablissement_id = $1 AND type_reunion = $2",
    )
    .bind(etab)
    .bind(type_reunion)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(regle.unwrap_or_else(|| delai_par_defaut(type_reunion)))
}

/// Ordre du jour recevable : au plus 40 points, intitulé de 1 à 200 caractères, nature connue, durée
/// de 1 à 480 minutes.
pub fn controler_points(points: &[SaisiePoint]) -> Result<(), &'static str> {
    if points.len() > POINTS_MAX {
        return Err("ordre du jour : 40 points au plus");
    }
    for p in points {
        let n = p.intitule.trim().chars().count();
        if n == 0 || n > 200 {
            return Err("intitulé d'un point : 1 à 200 caractères");
        }
        if !code_connu(NATURES_POINT, &p.nature) {
            return Err("nature d'un point inconnue");
        }
        if p.duree_min.is_some_and(|d| !(1..=480).contains(&d)) {
            return Err("durée d'un point : 1 à 480 minutes");
        }
    }
    Ok(())
}

#[derive(Debug, Clone, sqlx::FromRow)]
struct Ligne {
    id: Uuid,
    evenement_id: Uuid,
    type_reunion: String,
    secretaire_user_id: Option<Uuid>,
    convoquee_le: Option<DateTime<Utc>>,
    compte_rendu: Option<String>,
    cr_diffuse_le: Option<DateTime<Utc>>,
    version: i32,
    titre: String,
    confidentialite: String,
    statut: String,
    motif_annulation: Option<String>,
    organisateur_user_id: Uuid,
    jour_debut: NaiveDate,
    urgence_motif: Option<String>,
    relancee_le: Option<DateTime<Utc>>,
}

impl Ligne {
    fn redige(&self, user: Uuid) -> bool {
        self.organisateur_user_id == user || self.secretaire_user_id == Some(user)
    }

    fn modifiable(&self) -> Result<(), EntDbError> {
        if self.statut == "annule" {
            return Err(EntDbError::ConflitDossier("la réunion est annulée"));
        }
        if self.cr_diffuse_le.is_some() {
            return Err(EntDbError::ConflitDossier(
                "le compte rendu est diffusé : la réunion est figée",
            ));
        }
        Ok(())
    }
}

/// Charge la réunion et contrôle que le lecteur peut la voir (sinon « introuvable »).
async fn charger(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    id: Uuid,
    user: Uuid,
    verrou: bool,
) -> Result<Ligne, EntDbError> {
    let l: Ligne = sqlx::query_as(&format!(
        "SELECT r.id, r.evenement_id, r.type_reunion, r.secretaire_user_id, r.convoquee_le,
                r.compte_rendu, r.cr_diffuse_le, r.version, e.titre, e.confidentialite, e.statut,
                e.motif_annulation, e.organisateur_user_id, e.jour_debut, r.urgence_motif, r.relancee_le
           FROM ent_reunion r
           JOIN ent_agenda_evenement e
             ON e.etablissement_id = r.etablissement_id AND e.id = r.evenement_id
          WHERE r.etablissement_id = $1 AND r.id = $2{}",
        if verrou { " FOR UPDATE OF r, e" } else { "" }
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    if l.redige(user) {
        return Ok(l);
    }
    let (participe,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_agenda_participant
          WHERE etablissement_id = $1 AND evenement_id = $2 AND user_id = $3)",
    )
    .bind(etab)
    .bind(l.evenement_id)
    .bind(user)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if participe && l.statut != "brouillon" {
        Ok(l)
    } else {
        Err(introuvable())
    }
}

/// Secrétaire, rapporteurs, responsables de suite : comptes du personnel de l'établissement.
async fn controler_personnels(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    comptes: &BTreeSet<Uuid>,
) -> Result<(), EntDbError> {
    if comptes.is_empty() {
        return Ok(());
    }
    let ids: Vec<Uuid> = comptes.iter().copied().collect();
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(DISTINCT user_id) FROM ent_membership
          WHERE etablissement_id = $1 AND user_id = ANY($2) AND etat = 'ouvert'
            AND role NOT IN ('parent', 'eleve')",
    )
    .bind(etab)
    .bind(&ids)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if n as usize != ids.len() {
        return Err(invalide(
            "seuls des comptes du personnel de l'établissement peuvent être désignés",
        ));
    }
    Ok(())
}

/// Heure du jour (fuseau de l'établissement) : la feuille est-elle ouverte, et est-on en retard ?
async fn fenetre_emargement(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    evenement_id: Uuid,
) -> Result<(bool, bool), EntDbError> {
    let tz = tz_sql("$1");
    sqlx::query_as(&format!(
        "SELECT (now() AT TIME ZONE {tz})::date BETWEEN jour_debut AND jour_fin,
                NOT journee_entiere AND now() > debut + interval '10 minutes'
           FROM ent_agenda_evenement WHERE etablissement_id = $1 AND id = $2"
    ))
    .bind(etab)
    .bind(evenement_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

/// Avis à chaque participant autre que l'auteur. Un événement restreint ne montre pas son titre.
async fn prevenir(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    acteur: Uuid,
    l: &Ligne,
    kind: &'static str,
    titre: &str,
    texte: &str,
    sans_reponse_seulement: bool,
) -> Result<usize, EntDbError> {
    let tz = tz_sql("$1");
    let (quand,): (String,) = sqlx::query_as(&format!(
        "SELECT to_char(debut AT TIME ZONE {tz}, 'DD/MM/YYYY \"à\" HH24:MI')
           FROM ent_agenda_evenement WHERE etablissement_id = $1 AND id = $2"
    ))
    .bind(etab)
    .bind(l.evenement_id)
    .fetch_one(&mut **tx)
    .await
    .map_err(db)?;
    let nom = if l.confidentialite == "restreint" {
        "une réunion".to_string()
    } else {
        format!("la réunion « {} »", l.titre)
    };
    let corps = format!("{texte} : {nom} du {quand}. Ouvrez « Réunions » pour le détail.");
    let evt = tx
        .publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: format!("reunion.{kind}"),
            aggregate: AggregateKind::AgendaEvenement,
            aggregate_id: l.evenement_id,
            eleve_id: None,
            payload: json!({ "reunion_id": l.id }),
            actor_user_id: Some(acteur.to_string()),
        })
        .await?;
    let destinataires: Vec<(Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT user_id, eleve_contexte_id FROM ent_agenda_participant
          WHERE etablissement_id = $1 AND evenement_id = $2 AND user_id <> $3
            AND (NOT $4 OR reponse = 'en_attente')",
    )
    .bind(etab)
    .bind(l.evenement_id)
    .bind(acteur)
    .bind(sans_reponse_seulement)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    let maintenant = Utc::now();
    let nombre = destinataires.len();
    for (u, eleve) in destinataires {
        notifier_personne(
            tx,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id: u,
                kind,
                titre,
                corps: &corps,
                eleve_id: eleve,
                notification_id: None,
                source_type: "evenement",
                source_id: l.evenement_id,
                cle_dedup: format!("reunion:{}:{kind}:{}", l.id, evt.id),
                droit_requis: eleve.map(|_| "lien"),
                regroupable: false,
                canaux_voulus: &["email", "push"],
            },
            evt.id,
            maintenant,
        )
        .await?;
    }
    Ok(nombre)
}

fn suite_vue(
    s: (
        Uuid,
        Uuid,
        String,
        String,
        Uuid,
        Option<String>,
        Option<NaiveDate>,
        bool,
    ),
    user: Uuid,
    redacteur: bool,
) -> SuiteVue {
    let (id, reunion_id, titre_reunion, texte, responsable, responsable_nom, echeance, faite) = s;
    SuiteVue {
        id,
        reunion_id,
        titre_reunion,
        texte,
        responsable_nom,
        echeance,
        faite,
        je_peux_cocher: redacteur || responsable == user,
    }
}

const SUITES_SQL: &str =
    "SELECT s.id, s.reunion_id, CASE WHEN e.confidentialite = 'restreint' THEN 'Réunion' ELSE e.titre END, s.texte, s.responsable_user_id, u.display_name, s.echeance,
            s.faite_le IS NOT NULL
       FROM ent_reunion_suite s
       JOIN ent_reunion r ON r.etablissement_id = s.etablissement_id AND r.id = s.reunion_id
       JOIN ent_agenda_evenement e
         ON e.etablissement_id = r.etablissement_id AND e.id = r.evenement_id
       LEFT JOIN ent_user u ON u.id = s.responsable_user_id";

impl PgEnt {
    /// Mes réunions (organisées, tenues en secrétariat, ou auxquelles je suis convié) et mes suites à faire.
    pub async fn reunions_miennes(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<ListeReunions, EntDbError> {
        let peut_creer = !est_famille(role)
            && self
                .exiger_action_etab(etab, user, role, Action::AgendaEvenementsCreer)
                .await
                .is_ok();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let tz = tz_sql("$1");
        let lignes: Vec<(Uuid, Uuid, String, String, NaiveDate, Option<NaiveTime>, String, bool, bool)> =
            sqlx::query_as(&format!(
                "SELECT r.id, r.evenement_id, r.type_reunion, e.titre, e.jour_debut,
                        CASE WHEN e.journee_entiere THEN NULL ELSE (e.debut AT TIME ZONE {tz})::time END,
                        e.statut, r.convoquee_le IS NOT NULL, r.cr_diffuse_le IS NOT NULL
                   FROM ent_reunion r
                   JOIN ent_agenda_evenement e
                     ON e.etablissement_id = r.etablissement_id AND e.id = r.evenement_id
                  WHERE r.etablissement_id = $1
                    AND (e.organisateur_user_id = $2 OR r.secretaire_user_id = $2
                         OR (e.statut <> 'brouillon' AND EXISTS (
                             SELECT 1 FROM ent_agenda_participant p
                              WHERE p.etablissement_id = r.etablissement_id
                                AND p.evenement_id = r.evenement_id AND p.user_id = $2)))
                  ORDER BY e.debut DESC LIMIT 200"
            ))
            .bind(etab)
            .bind(user)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let reunions = lignes
            .into_iter()
            .map(
                |(id, evenement_id, type_reunion, titre, jour, heure_debut, statut, conv, diff)| {
                    ReunionResume {
                        id,
                        evenement_id,
                        type_reunion,
                        titre,
                        jour,
                        heure_debut,
                        etat: etat_reunion(&statut, conv, diff).to_string(),
                    }
                },
            )
            .collect();
        let suites: Vec<(
            Uuid,
            Uuid,
            String,
            String,
            Uuid,
            Option<String>,
            Option<NaiveDate>,
            bool,
        )> = sqlx::query_as(&format!(
            "{SUITES_SQL} WHERE s.etablissement_id = $1 AND s.responsable_user_id = $2
                    AND s.faite_le IS NULL ORDER BY s.echeance NULLS LAST, s.created_at LIMIT 200"
        ))
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(ListeReunions {
            reunions,
            mes_suites: suites
                .into_iter()
                .map(|s| suite_vue(s, user, false))
                .collect(),
            peut_creer,
        })
    }

    /// Détail d'une réunion, minimisé selon la place du lecteur.
    pub async fn reunion_lire(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ReunionDetail, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = charger(&mut tx, etab, id, user, false).await?;
        let redacteur = l.redige(user);
        let famille = est_famille(role);
        let diffuse = l.cr_diffuse_le.is_some();
        let tz = tz_sql("$1");
        let (heure_debut, heure_fin, lieu): (Option<NaiveTime>, Option<NaiveTime>, Option<String>) =
            sqlx::query_as(&format!(
                "SELECT CASE WHEN e.journee_entiere THEN NULL ELSE (e.debut AT TIME ZONE {tz})::time END,
                        CASE WHEN e.journee_entiere THEN NULL ELSE (e.fin AT TIME ZONE {tz})::time END,
                        COALESCE(e.lieu_texte, (SELECT s.libelle FROM ent_salle s
                            WHERE s.etablissement_id = e.etablissement_id AND s.id = e.salle_id))
                   FROM ent_agenda_evenement e WHERE e.etablissement_id = $1 AND e.id = $2"
            ))
            .bind(etab)
            .bind(l.evenement_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let noms: Vec<(Uuid, Option<String>)> =
            sqlx::query_as("SELECT id, display_name FROM ent_user WHERE id = ANY($1)")
                .bind(
                    [Some(l.organisateur_user_id), l.secretaire_user_id]
                        .into_iter()
                        .flatten()
                        .collect::<Vec<Uuid>>(),
                )
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        let nom_de = |u: Uuid| {
            noms.iter()
                .find(|(i, _)| *i == u)
                .and_then(|(_, n)| n.clone())
        };
        let points: Vec<(String, String, Option<Uuid>, Option<String>, Option<i16>)> =
            sqlx::query_as(
                "SELECT p.intitule, p.nature, p.rapporteur_user_id, u.display_name, p.duree_min
                   FROM ent_reunion_point p LEFT JOIN ent_user u ON u.id = p.rapporteur_user_id
                  WHERE p.etablissement_id = $1 AND p.reunion_id = $2 ORDER BY p.rang",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let tous: Vec<(
            Uuid,
            Option<String>,
            String,
            String,
            Option<String>,
            Option<DateTime<Utc>>,
        )> = sqlx::query_as(
            "SELECT p.user_id, u.display_name, p.role, p.reponse, pr.etat, pr.emarge_le
                   FROM ent_agenda_participant p
                   JOIN ent_user u ON u.id = p.user_id
                   LEFT JOIN ent_reunion_presence pr
                     ON pr.etablissement_id = p.etablissement_id AND pr.reunion_id = $3
                        AND pr.user_id = p.user_id
                  WHERE p.etablissement_id = $1 AND p.evenement_id = $2
                  ORDER BY p.role, u.display_name NULLS LAST, p.user_id LIMIT 2000",
        )
        .bind(etab)
        .bind(l.evenement_id)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let sans_reponse = if redacteur {
            tous.iter()
                .filter(|p| p.0 != l.organisateur_user_id && p.3 == "en_attente")
                .count()
        } else {
            0
        };
        let ma_presence = tous.iter().find(|p| p.0 == user).and_then(|p| p.4.clone());
        // Une signature ne se refait pas : le bouton disparaît une fois la feuille signée.
        let deja_signe = tous.iter().any(|p| p.0 == user && p.5.is_some());
        let invite = tous.iter().any(|p| p.0 == user);
        let nb_destinataires = tous.iter().filter(|p| p.0 != user).count();
        let participants = tous
            .into_iter()
            .filter(|p| redacteur || p.0 == user || !famille)
            .map(|(user_id, nom, role, reponse, presence, emarge_le)| {
                // Réponses et présences des autres : réservées aux rédacteurs, puis au compte rendu diffusé.
                let voit = redacteur || user_id == user;
                ParticipantReunion {
                    user_id,
                    nom,
                    role,
                    reponse: if voit { reponse } else { String::new() },
                    presence: if voit || diffuse { presence } else { None },
                    emarge_le: if voit { emarge_le } else { None },
                }
            })
            .collect();
        let suites: Vec<(
            Uuid,
            Uuid,
            String,
            String,
            Uuid,
            Option<String>,
            Option<NaiveDate>,
            bool,
        )> = sqlx::query_as(&format!(
            "{SUITES_SQL} WHERE s.etablissement_id = $1 AND s.reunion_id = $2
                    ORDER BY s.created_at"
        ))
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let suites = suites
            .into_iter()
            .filter(|s| redacteur || s.4 == user || (diffuse && !famille))
            .map(|s| suite_vue(s, user, redacteur))
            .collect();
        let (ouverte, _) = fenetre_emargement(&mut tx, etab, l.evenement_id).await?;
        let (jours, urgence_jours) = delai_regle(&mut tx, etab, &l.type_reunion).await?;
        let delai = if jours == 0 || famille {
            None
        } else {
            let (jours_avant,): (i32,) = sqlx::query_as(&format!(
                "SELECT ($2::date - (COALESCE($3, now()) AT TIME ZONE {tz})::date)"
            ))
            .bind(etab)
            .bind(l.jour_debut)
            .bind(l.convoquee_le)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let jours_avant = i64::from(jours_avant);
            Some(DelaiConvocation {
                jours,
                urgence_jours,
                jours_avant,
                respecte: jours_avant >= i64::from(jours),
                urgence_motif: l.urgence_motif.clone(),
            })
        };
        Ok(ReunionDetail {
            id: l.id,
            evenement_id: l.evenement_id,
            type_reunion: l.type_reunion.clone(),
            titre: l.titre.clone(),
            jour: l.jour_debut,
            heure_debut,
            heure_fin,
            lieu,
            statut_evenement: l.statut.clone(),
            motif_annulation: l.motif_annulation.clone(),
            organisateur_nom: nom_de(l.organisateur_user_id),
            secretaire_nom: l.secretaire_user_id.and_then(nom_de),
            convoquee_le: l.convoquee_le,
            compte_rendu: if redacteur || diffuse {
                l.compte_rendu.clone()
            } else {
                None
            },
            compte_rendu_diffuse_le: l.cr_diffuse_le,
            version: l.version,
            points: points
                .into_iter()
                .map(
                    |(intitule, nature, rapporteur_user_id, rapporteur_nom, duree_min)| PointVue {
                        intitule,
                        nature,
                        rapporteur_user_id,
                        rapporteur_nom,
                        duree_min,
                    },
                )
                .collect(),
            participants,
            suites,
            je_suis_organisateur: l.organisateur_user_id == user,
            je_peux_rediger: redacteur,
            je_peux_emarger: invite && ouverte && l.statut == "publie" && !diffuse && !deja_signe,
            ma_presence,
            nb_destinataires,
            delai,
            sans_reponse,
            relancee_le: if redacteur { l.relancee_le } else { None },
        })
    }

    /// Crée la réunion, sur un événement nouveau ou sur un événement dont l'acteur est l'organisateur.
    pub async fn reunion_creer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleReunion,
    ) -> Result<ReunionDetail, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AgendaEvenementsCreer)
            .await?;
        if !code_connu(TYPES_REUNION, &n.type_reunion) {
            return Err(invalide("type de réunion inconnu"));
        }
        {
            // Secrétaire contrôlé avant de créer l'événement.
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            controler_personnels(&mut tx, etab, &n.secretaire_user_id.into_iter().collect())
                .await?;
        }
        let evenement_id = match (n.evenement, n.evenement_id) {
            (Some(mut e), None) => {
                // Le secrétaire de séance est convié : il reçoit la convocation.
                e.invites.extend(n.secretaire_user_id);
                self.agenda_creer_evenement(etab, acteur, role, e).await?.id
            }
            (None, Some(id)) => id,
            _ => {
                return Err(invalide(
                    "indiquez un événement nouveau ou existant, pas les deux",
                ))
            }
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT organisateur_user_id, statut FROM ent_agenda_evenement
              WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(evenement_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (organisateur, statut) = e.ok_or_else(introuvable)?;
        if organisateur != acteur {
            return Err(introuvable());
        }
        if !matches!(statut.as_str(), "brouillon" | "publie") {
            return Err(EntDbError::ConflitDossier("l'événement est annulé ou clos"));
        }
        let id = Uuid::new_v4();
        let insere = sqlx::query(
            "INSERT INTO ent_reunion (id, etablissement_id, evenement_id, type_reunion, secretaire_user_id)
             VALUES ($1,$2,$3,$4,$5) ON CONFLICT (etablissement_id, evenement_id) DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(evenement_id)
        .bind(&n.type_reunion)
        .bind(n.secretaire_user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if insere.rows_affected() == 0 {
            return Err(EntDbError::ConflitDossier(
                "cet événement a déjà son dossier de réunion",
            ));
        }
        journaliser(
            &mut tx,
            etab,
            "evenement",
            evenement_id,
            "reunion_creer",
            Some(acteur),
            None,
            Some(n.type_reunion.clone()),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.reunion_lire(etab, acteur, role, id).await
    }

    /// Remplace l'ordre du jour (rédacteurs ; refusé une fois le compte rendu diffusé).
    pub async fn reunion_ordre_du_jour(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        o: OrdreDuJour,
    ) -> Result<ReunionDetail, EntDbError> {
        controler_points(&o.points).map_err(invalide)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = charger(&mut tx, etab, id, acteur, true).await?;
        if !l.redige(acteur) {
            return Err(EntDbError::Forbidden);
        }
        l.modifiable()?;
        if l.version != o.version {
            return Err(EntDbError::ConflitDossier(
                "la réunion a changé depuis votre lecture : rechargez-la",
            ));
        }
        let rapporteurs: BTreeSet<Uuid> = o
            .points
            .iter()
            .filter_map(|p| p.rapporteur_user_id)
            .collect();
        controler_personnels(&mut tx, etab, &rapporteurs).await?;
        sqlx::query(
            "DELETE FROM ent_reunion_point WHERE etablissement_id = $1 AND reunion_id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (i, p) in o.points.iter().enumerate() {
            sqlx::query(
                "INSERT INTO ent_reunion_point
                    (id, etablissement_id, reunion_id, rang, intitule, nature, rapporteur_user_id, duree_min)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(i as i16 + 1)
            .bind(p.intitule.trim())
            .bind(&p.nature)
            .bind(p.rapporteur_user_id)
            .bind(p.duree_min)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        sqlx::query(
            "UPDATE ent_reunion SET version = version + 1 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.reunion_lire(etab, acteur, role, id).await
    }

    /// Convoque les participants (organisateur) : publie l'événement s'il est en brouillon, puis envoie
    /// l'avis. Le nombre de destinataires confirmé à l'écran doit être celui du serveur.
    pub async fn reunion_convoquer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        d: DemandeConvocation,
    ) -> Result<ReunionDetail, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AgendaEvenementsCreer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = charger(&mut tx, etab, id, acteur, true).await?;
        if l.organisateur_user_id != acteur {
            return Err(EntDbError::Forbidden);
        }
        l.modifiable()?;
        if !matches!(l.statut.as_str(), "brouillon" | "publie") {
            return Err(EntDbError::ConflitDossier("l'événement est clos"));
        }
        let (points, destinataires): (i64, i64) = sqlx::query_as(
            "SELECT (SELECT count(*) FROM ent_reunion_point
                      WHERE etablissement_id = $1 AND reunion_id = $2),
                    (SELECT count(*) FROM ent_agenda_participant
                      WHERE etablissement_id = $1 AND evenement_id = $3 AND user_id <> $4)",
        )
        .bind(etab)
        .bind(id)
        .bind(l.evenement_id)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if points == 0 {
            return Err(invalide("ajoutez l'ordre du jour avant de convoquer"));
        }
        if destinataires == 0 {
            return Err(invalide("aucun participant à convoquer"));
        }
        if destinataires as usize != d.nb_destinataires {
            return Err(EntDbError::ConflitDossier(
                "la liste des participants a changé : relisez-la avant de convoquer",
            ));
        }
        let (delai, urgence) = delai_regle(&mut tx, etab, &l.type_reunion).await?;
        let tz = tz_sql("$1");
        let (jours_avant,): (i32,) = sqlx::query_as(&format!(
            "SELECT ($2::date - (now() AT TIME ZONE {tz})::date)"
        ))
        .bind(etab)
        .bind(l.jour_debut)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let motif = d
            .urgence_motif
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty());
        if motif.is_some_and(|m| m.chars().count() > 300) {
            return Err(invalide("motif de l'urgence : 300 caractères au plus"));
        }
        let en_urgence =
            controler_delai(i64::from(jours_avant), delai, urgence, motif).map_err(invalide)?;
        sqlx::query(
            "UPDATE ent_reunion SET urgence_motif = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(en_urgence.then_some(motif).flatten())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if l.statut == "brouillon" {
            sqlx::query(
                "UPDATE ent_agenda_evenement SET statut = 'publie', publie_le = now(),
                        version = version + 1, updated_at = now()
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(l.evenement_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        sqlx::query(
            "UPDATE ent_reunion SET convoquee_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "evenement",
            l.evenement_id,
            "reunion_convoquer",
            Some(acteur),
            None,
            Some(format!("{destinataires} destinataires")),
        )
        .await?;
        prevenir(
            &mut tx,
            etab,
            acteur,
            &l,
            "reunion_convocation",
            "Convocation",
            "Vous êtes convoqué(e)",
            false,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.reunion_lire(etab, acteur, role, id).await
    }

    /// Rappelle les convoqués qui n'ont pas répondu (organisateur), au plus une fois par jour.
    pub async fn reunion_relancer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ReunionDetail, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AgendaEvenementsCreer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = charger(&mut tx, etab, id, acteur, true).await?;
        if l.organisateur_user_id != acteur {
            return Err(EntDbError::Forbidden);
        }
        l.modifiable()?;
        if l.statut != "publie" || l.convoquee_le.is_none() {
            return Err(EntDbError::ConflitDossier(
                "la réunion n'a pas été convoquée",
            ));
        }
        let relancees = sqlx::query(
            "UPDATE ent_reunion SET relancee_le = now()
              WHERE etablissement_id = $1 AND id = $2
                AND (relancee_le IS NULL OR relancee_le < now() - interval '20 hours')",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if relancees.rows_affected() == 0 {
            return Err(EntDbError::ConflitDossier(
                "une relance est déjà partie aujourd'hui",
            ));
        }
        let cibles = prevenir(
            &mut tx,
            etab,
            acteur,
            &l,
            "reunion_relance",
            "Réponse attendue",
            "Merci d'indiquer si vous serez présent(e)",
            true,
        )
        .await?;
        if cibles == 0 {
            return Err(invalide("tout le monde a répondu"));
        }
        journaliser(
            &mut tx,
            etab,
            "evenement",
            l.evenement_id,
            "reunion_relancer",
            Some(acteur),
            None,
            Some(format!("{cibles} destinataires")),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.reunion_lire(etab, acteur, role, id).await
    }

    /// Les délais de convocation en vigueur, type par type (personnel).
    pub async fn reunion_delais(
        &self,
        etab: Uuid,
        role: &str,
    ) -> Result<Vec<DelaiReunion>, EntDbError> {
        if est_famille(role) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut liste = Vec::with_capacity(TYPES_REUNION.len());
        for (code, _) in TYPES_REUNION {
            let (delai_jours, urgence_jours) = delai_regle(&mut tx, etab, code).await?;
            liste.push(DelaiReunion {
                type_reunion: (*code).to_string(),
                delai_jours,
                urgence_jours,
            });
        }
        Ok(liste)
    }

    /// Règle le délai d'un type de réunion (direction, administrateur).
    pub async fn reunion_delai_regler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        d: DelaiReunion,
    ) -> Result<Vec<DelaiReunion>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AgendaSemaineGerer)
            .await?;
        if !code_connu(TYPES_REUNION, &d.type_reunion) {
            return Err(invalide("type de réunion inconnu"));
        }
        if !(0..=60).contains(&d.delai_jours)
            || d.urgence_jours
                .is_some_and(|u| !(0..=d.delai_jours).contains(&u))
        {
            return Err(invalide(
                "délai : 0 à 60 jours, et le délai d'urgence ne le dépasse pas",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_reunion_delai (etablissement_id, type_reunion, delai_jours, urgence_jours)
             VALUES ($1,$2,$3,$4)
             ON CONFLICT (etablissement_id, type_reunion) DO UPDATE
                SET delai_jours = EXCLUDED.delai_jours, urgence_jours = EXCLUDED.urgence_jours,
                    modifie_le = now()",
        )
        .bind(etab)
        .bind(&d.type_reunion)
        .bind(d.delai_jours)
        .bind(d.urgence_jours)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.reunion_delais(etab, role).await
    }

    /// Signature de la feuille de présence par l'intéressé(e), le jour de la réunion. Une signature déjà
    /// posée ne bouge pas.
    pub async fn reunion_emarger(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<ReunionDetail, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = charger(&mut tx, etab, id, user, true).await?;
        l.modifiable()?;
        if l.statut != "publie" {
            return Err(EntDbError::ConflitDossier("la réunion n'est pas ouverte"));
        }
        let (invite,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_agenda_participant
              WHERE etablissement_id = $1 AND evenement_id = $2 AND user_id = $3)",
        )
        .bind(etab)
        .bind(l.evenement_id)
        .bind(user)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !invite {
            return Err(EntDbError::Forbidden);
        }
        let (ouverte, en_retard) = fenetre_emargement(&mut tx, etab, l.evenement_id).await?;
        if !ouverte {
            return Err(EntDbError::ConflitDossier(
                "la feuille de présence s'ouvre le jour de la réunion",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_reunion_presence
                (etablissement_id, reunion_id, user_id, etat, emarge_le, saisi_par_user_id)
             VALUES ($1,$2,$3,$4,now(),$3)
             ON CONFLICT (etablissement_id, reunion_id, user_id) DO UPDATE
                SET etat = EXCLUDED.etat, emarge_le = now(), saisi_par_user_id = EXCLUDED.saisi_par_user_id,
                    saisi_le = now()
              WHERE ent_reunion_presence.emarge_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(user)
        .bind(if en_retard { "retard" } else { "present" })
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.reunion_lire(etab, user, role, id).await
    }

    /// Présences saisies par un rédacteur (participants de la réunion seulement).
    pub async fn reunion_presences(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        s: SaisiePresences,
    ) -> Result<ReunionDetail, EntDbError> {
        if s.presences.len() > 2000 {
            return Err(invalide("trop de présences en une fois"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = charger(&mut tx, etab, id, acteur, true).await?;
        if !l.redige(acteur) {
            return Err(EntDbError::Forbidden);
        }
        l.modifiable()?;
        for p in &s.presences {
            if !code_connu(ETATS_PRESENCE, &p.etat) {
                return Err(invalide("état de présence inconnu"));
            }
            let ecrit = sqlx::query(
                "INSERT INTO ent_reunion_presence
                    (etablissement_id, reunion_id, user_id, etat, saisi_par_user_id)
                 SELECT $1, $2, a.user_id, $4, $5 FROM ent_agenda_participant a
                  WHERE a.etablissement_id = $1 AND a.evenement_id = $6 AND a.user_id = $3
                 ON CONFLICT (etablissement_id, reunion_id, user_id) DO UPDATE
                    SET etat = EXCLUDED.etat, saisi_par_user_id = EXCLUDED.saisi_par_user_id,
                        saisi_le = now()
                  WHERE ent_reunion_presence.emarge_le IS NULL OR EXCLUDED.etat IN ('present', 'retard')",
            )
            .bind(etab)
            .bind(id)
            .bind(p.user_id)
            .bind(&p.etat)
            .bind(acteur)
            .bind(l.evenement_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            if ecrit.rows_affected() == 0 {
                return Err(EntDbError::ConflitDossier(
                    "cette personne n'est pas convoquée, ou elle a déjà signé sa présence",
                ));
            }
        }
        journaliser(
            &mut tx,
            etab,
            "evenement",
            l.evenement_id,
            "reunion_presences",
            Some(acteur),
            None,
            Some(format!("{} saisies", s.presences.len())),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.reunion_lire(etab, acteur, role, id).await
    }

    /// Enregistre le brouillon du compte rendu (rédacteurs).
    pub async fn reunion_compte_rendu(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        s: SaisieCompteRendu,
    ) -> Result<ReunionDetail, EntDbError> {
        let texte = nettoyer(
            &s.texte,
            COMPTE_RENDU_MAX,
            "compte rendu : 1 à 20 000 caractères",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = charger(&mut tx, etab, id, acteur, true).await?;
        if !l.redige(acteur) {
            return Err(EntDbError::Forbidden);
        }
        l.modifiable()?;
        if l.version != s.version {
            return Err(EntDbError::ConflitDossier(
                "la réunion a changé depuis votre lecture : rechargez-la",
            ));
        }
        sqlx::query(
            "UPDATE ent_reunion SET compte_rendu = $3, version = version + 1
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(texte)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.reunion_lire(etab, acteur, role, id).await
    }

    /// Diffuse le compte rendu aux participants (organisateur, confirmation) : la réunion est figée.
    pub async fn reunion_diffuser(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        d: DiffusionCompteRendu,
    ) -> Result<ReunionDetail, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AgendaEvenementsCreer)
            .await?;
        if !d.confirmer {
            return Err(invalide("confirmation requise avant l'envoi"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = charger(&mut tx, etab, id, acteur, true).await?;
        if l.organisateur_user_id != acteur {
            return Err(EntDbError::Forbidden);
        }
        l.modifiable()?;
        if l.statut == "brouillon" {
            return Err(EntDbError::ConflitDossier(
                "la réunion n'a pas été convoquée",
            ));
        }
        if l.compte_rendu.is_none() {
            return Err(invalide("rédigez le compte rendu avant de le diffuser"));
        }
        if l.version != d.version {
            return Err(EntDbError::ConflitDossier(
                "le compte rendu a changé depuis votre lecture : relisez-le",
            ));
        }
        sqlx::query(
            "UPDATE ent_reunion SET cr_diffuse_le = now(), cr_diffuse_par_user_id = $3,
                    version = version + 1
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "evenement",
            l.evenement_id,
            "reunion_diffuser_cr",
            Some(acteur),
            None,
            None,
        )
        .await?;
        prevenir(
            &mut tx,
            etab,
            acteur,
            &l,
            "reunion_compte_rendu",
            "Compte rendu disponible",
            "Le compte rendu est disponible",
            false,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.reunion_lire(etab, acteur, role, id).await
    }

    /// Ajoute une suite décidée (rédacteurs ; possible après la diffusion).
    pub async fn reunion_suite_ajouter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        n: NouvelleSuite,
    ) -> Result<ReunionDetail, EntDbError> {
        let texte = nettoyer(&n.texte, 300, "suite : 1 à 300 caractères")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = charger(&mut tx, etab, id, acteur, true).await?;
        if !l.redige(acteur) {
            return Err(EntDbError::Forbidden);
        }
        if l.statut == "annule" {
            return Err(EntDbError::ConflitDossier("la réunion est annulée"));
        }
        controler_personnels(&mut tx, etab, &BTreeSet::from([n.responsable_user_id])).await?;
        let suite = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_reunion_suite
                (id, etablissement_id, reunion_id, texte, responsable_user_id, echeance)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(suite)
        .bind(etab)
        .bind(id)
        .bind(&texte)
        .bind(n.responsable_user_id)
        .bind(n.echeance)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        suite_afaire(
            &mut tx,
            etab,
            suite,
            &texte,
            n.responsable_user_id,
            n.echeance,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.reunion_lire(etab, acteur, role, id).await
    }

    /// Coche ou décoche une suite : son responsable ou un rédacteur de la réunion.
    pub async fn reunion_suite_marquer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        suite_id: Uuid,
        faite: bool,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ecrit = sqlx::query(
            "UPDATE ent_reunion_suite s SET faite_le = CASE WHEN $4 THEN now() ELSE NULL END
               FROM ent_reunion r
               JOIN ent_agenda_evenement e
                 ON e.etablissement_id = r.etablissement_id AND e.id = r.evenement_id
              WHERE s.etablissement_id = $1 AND s.id = $2
                AND r.etablissement_id = s.etablissement_id AND r.id = s.reunion_id
                AND (s.responsable_user_id = $3 OR r.secretaire_user_id = $3
                     OR e.organisateur_user_id = $3)",
        )
        .bind(etab)
        .bind(suite_id)
        .bind(acteur)
        .bind(faite)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if ecrit.rows_affected() == 0 {
            return Err(introuvable());
        }
        let (texte, responsable, echeance): (String, Uuid, Option<NaiveDate>) = sqlx::query_as(
            "SELECT texte, responsable_user_id, echeance FROM ent_reunion_suite WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(suite_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if faite {
            let maintenant = Utc::now();
            crate::afaire::fermer_tache(
                &mut tx,
                &crate::afaire::FermetureTache {
                    etablissement_id: etab,
                    nature: "agenda.suite_reunion",
                    objet_id: suite_id,
                    destinataire: None,
                    motif: crate::afaire::MotifClotureAfaire::Faite,
                    par_compte_id: Some(acteur),
                    version_source: crate::afaire::version_de(maintenant),
                    maintenant,
                },
            )
            .await?;
        } else {
            suite_afaire(&mut tx, etab, suite_id, &texte, responsable, echeance).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

/// AG7 : la suite d'une réunion apparaît dans « à faire » de son responsable.
async fn suite_afaire(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    suite: Uuid,
    texte: &str,
    responsable: Uuid,
    echeance: Option<NaiveDate>,
) -> Result<(), EntDbError> {
    let maintenant = Utc::now();
    crate::afaire::ouvrir_tache(
        conn,
        &crate::afaire::OuvertureTache {
            etablissement_id: etab,
            nature: "agenda.suite_reunion",
            objet_id: suite,
            eleve_id: None,
            valeurs: vec![(
                crate::afaire::Var::Libelle,
                texte.chars().take(100).collect(),
            )],
            destinataires: vec![crate::afaire::Destinataire::Compte(responsable)],
            echeance_le: echeance
                .and_then(|j| j.and_hms_opt(17, 0, 0))
                .map(|d| d.and_utc()),
            version_source: crate::afaire::version_de(maintenant),
            par_compte_id: None,
            maintenant,
        },
    )
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_delai_de_convocation_admet_une_urgence_motivee() {
        assert_eq!(controler_delai(8, 8, Some(3), None), Ok(false));
        assert!(controler_delai(5, 8, Some(3), None).is_err());
        assert_eq!(controler_delai(5, 8, Some(3), Some("crue")), Ok(true));
        assert!(controler_delai(2, 8, Some(3), Some("crue")).is_err());
        assert!(controler_delai(5, 8, None, Some("crue")).is_err());
        assert_eq!(controler_delai(0, 0, None, None), Ok(false));
        assert_eq!(delai_par_defaut("conseil_pedagogique"), (8, Some(3)));
        assert_eq!(delai_par_defaut("equipe"), (0, None));
    }

    fn point(intitule: &str, nature: &str, duree: Option<i16>) -> SaisiePoint {
        SaisiePoint {
            intitule: intitule.into(),
            nature: nature.into(),
            rapporteur_user_id: None,
            duree_min: duree,
        }
    }

    #[test]
    fn etat_deduit_des_faits() {
        assert_eq!(etat_reunion("brouillon", false, false), "preparation");
        assert_eq!(etat_reunion("publie", true, false), "convoquee");
        assert_eq!(etat_reunion("publie", true, true), "compte_rendu");
        assert_eq!(etat_reunion("annule", true, true), "annulee");
    }

    #[test]
    fn ordre_du_jour_borne() {
        assert!(controler_points(&[point("Budget", "vote", Some(15))]).is_ok());
        assert!(controler_points(&[]).is_ok());
        assert!(controler_points(&[point("  ", "vote", None)]).is_err());
        assert!(controler_points(&[point("Budget", "autre", None)]).is_err());
        assert!(controler_points(&[point("Budget", "debat", Some(0))]).is_err());
        let trop: Vec<SaisiePoint> = (0..41).map(|_| point("p", "debat", None)).collect();
        assert!(controler_points(&trop).is_err());
    }

    #[test]
    fn familles_reconnues() {
        assert!(est_famille("parent") && est_famille("eleve"));
        assert!(!est_famille("prof"));
    }
}
