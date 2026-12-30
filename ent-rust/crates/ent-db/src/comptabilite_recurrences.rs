//! Socle 48 (comptabilité), lot CG3b : **demandes d'achat récurrentes** (« lait le lundi »), **relances du valideur**, **propositions de
//! regroupement** de demandes validées en un bon de commande (`48_COMPTABILITE.md` §11.1, R-CG19, R-CG23).
//!
//! - Une récurrence est propre à son propriétaire (`achats.demander`). À chaque échéance elle prépare un **brouillon** (jamais une
//!   demande soumise) : le propriétaire le relit, l'ajuste et le soumet ; les contrôles d'enveloppe, de devis et de doublon jouent
//!   alors comme pour toute demande. Les lignes du modèle sont **résolues de nouveau à chaque échéance** (prix du catalogue du jour).
//! - **Idempotence** : une échéance a au plus une issue (clé primaire de `ent_cg_demande_occurrence`) ; la tâche planifiée et le geste
//!   manuel peuvent se croiser sans produire deux brouillons. Une échéance trop ancienne n'est pas rattrapée (`rattrapage_max_jours`).
//! - **Relances** : une demande soumise sans décision depuis `relance_apres_jours` prévient ceux qui peuvent encore décider (jamais
//!   son propre demandeur, R-CG23), puis toutes les `relance_intervalle_jours`, au plus `relance_max` fois ; le demandeur peut aussi
//!   relancer à la main (une fois par jour). Chaque relance est consignée en ajout seul.
//! - **Regroupement** : lecture seule ; la création du bon de commande reste `cg_creer_commande_a` (CG4a), qui accepte plusieurs demandes.
//!
//! Limite documentée : les destinataires d'une relance sont les détenteurs du droit par rôle de base ou attribution de rôle ; les
//! délégations datées ne sont pas consultées.

use crate::comptabilite::{entite_id, geste};
use crate::comptabilite_demandes::{fournisseur_actif, resoudre_lignes};
use crate::comptabilite_fournisseurs::{compteur, jour_paris_db, normaliser_nom};
use crate::internat_nuit::{conflit, db, refus};
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_types::comptabilite_achats::LigneDemandeBody;
use ent_types::comptabilite_recurrences::*;
use sqlx::PgConnection;
use uuid::Uuid;

const KIND_RECURRENCE: &str = "achats.recurrence";
const KIND_RELANCE: &str = "achats.relance";

// ───────────────────────── Calcul des échéances (pur) ─────────────────────────

/// Première échéance **égale ou postérieure** à `depuis`.
pub(crate) fn premiere_echeance(
    periodicite: &str,
    jour_semaine: Option<i16>,
    jour_du_mois: Option<i16>,
    depuis: NaiveDate,
) -> Option<NaiveDate> {
    match periodicite {
        "hebdomadaire" => {
            let cible = i64::from(jour_semaine.filter(|j| (1..=7).contains(j))?);
            let courant = i64::from(depuis.weekday().number_from_monday());
            Some(depuis + Duration::days((cible - courant).rem_euclid(7)))
        }
        "mensuelle" => {
            let jour = u32::try_from(jour_du_mois.filter(|j| (1..=28).contains(j))?).ok()?;
            let ce_mois = NaiveDate::from_ymd_opt(depuis.year(), depuis.month(), jour)?;
            if ce_mois >= depuis {
                return Some(ce_mois);
            }
            let (a, m) = if depuis.month() == 12 {
                (depuis.year() + 1, 1)
            } else {
                (depuis.year(), depuis.month() + 1)
            };
            NaiveDate::from_ymd_opt(a, m, jour)
        }
        _ => None,
    }
}

/// Échéance strictement postérieure à `apres`.
pub(crate) fn echeance_suivante(
    periodicite: &str,
    jour_semaine: Option<i16>,
    jour_du_mois: Option<i16>,
    apres: NaiveDate,
) -> Option<NaiveDate> {
    premiere_echeance(periodicite, jour_semaine, jour_du_mois, apres.succ_opt()?)
}

// ───────────────────────── Lectures ─────────────────────────

#[derive(sqlx::FromRow)]
struct RecurrenceBrute {
    id: Uuid,
    objet: String,
    demandeur_user_id: Uuid,
    fournisseur_id: Option<Uuid>,
    fournisseur_suggere: Option<String>,
    lieu_livraison: Option<String>,
    justification: Option<String>,
    periodicite: String,
    jour_semaine: Option<i16>,
    jour_du_mois: Option<i16>,
    date_debut: NaiveDate,
    date_fin: Option<NaiveDate>,
    prochaine_echeance: Option<NaiveDate>,
    etat: String,
    motif_etat: Option<String>,
    nb_lignes: i64,
}

const SELECT_RECURRENCE: &str = "SELECT r.id, r.objet, r.demandeur_user_id, r.fournisseur_id, r.fournisseur_suggere, r.lieu_livraison, r.justification, \
    r.periodicite, r.jour_semaine, r.jour_du_mois, r.date_debut, r.date_fin, r.prochaine_echeance, r.etat, r.motif_etat, \
    (SELECT count(*) FROM ent_cg_demande_recurrente_ligne l WHERE l.etablissement_id = r.etablissement_id AND l.recurrente_id = r.id) AS nb_lignes \
    FROM ent_cg_demande_recurrente r";

impl From<RecurrenceBrute> for RecurrenceDto {
    fn from(r: RecurrenceBrute) -> Self {
        Self {
            id: r.id,
            objet: r.objet,
            demandeur_user_id: r.demandeur_user_id,
            fournisseur_id: r.fournisseur_id,
            fournisseur_suggere: r.fournisseur_suggere,
            lieu_livraison: r.lieu_livraison,
            justification: r.justification,
            periodicite: r.periodicite,
            jour_semaine: r.jour_semaine,
            jour_du_mois: r.jour_du_mois,
            date_debut: r.date_debut,
            date_fin: r.date_fin,
            prochaine_echeance: r.prochaine_echeance,
            etat: r.etat,
            motif_etat: r.motif_etat,
            nb_lignes: r.nb_lignes,
        }
    }
}

async fn recurrence_dto(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<RecurrenceDto, EntDbError> {
    let r: Option<RecurrenceBrute> = sqlx::query_as(&format!(
        "{SELECT_RECURRENCE} WHERE r.etablissement_id = $1 AND r.id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    r.map(RecurrenceDto::from)
        .ok_or(EntDbError::Domain(domain_eleve::DomainError::NotFound))
}

async fn lignes_modele(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Vec<LigneDemandeBody>, EntDbError> {
    let l: Vec<(Option<String>, i32, Option<String>, Option<i64>, Option<i32>, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT designation, quantite, unite, pu_ht_centimes, tva_bp, compte_numero, categorie_code, article_code \
           FROM ent_cg_demande_recurrente_ligne WHERE etablissement_id = $1 AND recurrente_id = $2 ORDER BY ordre",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|r| LigneDemandeBody {
            designation: r.0,
            quantite: r.1,
            unite: r.2,
            pu_ht_centimes: r.3,
            tva_bp: r.4,
            compte_numero: r.5,
            categorie_code: r.6,
            article_code: r.7,
        })
        .collect())
}

async fn occurrences(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Vec<OccurrenceDto>, EntDbError> {
    let l: Vec<(NaiveDate, String, Option<Uuid>, Option<String>, Option<String>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT o.echeance, o.issue, o.demande_id, d.numero, o.detail, o.le FROM ent_cg_demande_occurrence o \
           LEFT JOIN ent_cg_demande d ON d.etablissement_id = o.etablissement_id AND d.id = o.demande_id \
          WHERE o.etablissement_id = $1 AND o.recurrente_id = $2 ORDER BY o.echeance DESC LIMIT 20",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|r| OccurrenceDto {
            echeance: r.0,
            issue: r.1,
            demande_id: r.2,
            demande_numero: r.3,
            detail: r.4,
            le: r.5,
        })
        .collect())
}

async fn detail(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<RecurrenceDetailDto, EntDbError> {
    Ok(RecurrenceDetailDto {
        recurrence: recurrence_dto(conn, etab, id).await?,
        lignes: lignes_modele(conn, etab, id).await?,
        occurrences: occurrences(conn, etab, id).await?,
    })
}

async fn parametres_relance(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
) -> Result<AchatsParametreDto, EntDbError> {
    sqlx::query("INSERT INTO ent_cg_achat_relance_parametre (etablissement_id, entite_id) VALUES ($1, $2) ON CONFLICT DO NOTHING")
        .bind(etab)
        .bind(entite)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
    let r: (i32, i32, i32, i32) = sqlx::query_as(
        "SELECT relance_apres_jours, relance_intervalle_jours, relance_max, rattrapage_max_jours FROM ent_cg_achat_relance_parametre \
          WHERE etablissement_id = $1 AND entite_id = $2",
    )
    .bind(etab)
    .bind(entite)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    Ok(AchatsParametreDto {
        relance_apres_jours: r.0,
        relance_intervalle_jours: r.1,
        relance_max: r.2,
        rattrapage_max_jours: r.3,
    })
}

fn texte(t: &Option<String>, max: usize, msg: &'static str) -> Result<Option<String>, EntDbError> {
    match t.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) if s.chars().count() > max => Err(refus(msg)),
        Some(s) => Ok(Some(s.to_string())),
    }
}

fn motif(t: &Option<String>) -> Result<String, EntDbError> {
    texte(t, 300, "motif : 300 caractères au plus")?.ok_or_else(|| refus("motif obligatoire"))
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

/// Détenteurs d'un droit sur l'établissement entier : rôle de base (modèle par défaut) ou attribution de rôle en cours.
async fn titulaires(
    conn: &mut PgConnection,
    etab: Uuid,
    requis: Action,
) -> Result<Vec<Uuid>, EntDbError> {
    use crate::droits_ctx::accorde;
    use ent_auth::{modele_par_defaut, Portee};
    let suffit = |a: Action, p: Portee| p == Portee::Etablissement && accorde(a, requis);
    let membres: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT m.user_id, m.role FROM ent_membership m WHERE m.etablissement_id = $1 AND ent_acces_ouvert(m.user_id, $1)",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let attributions: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT a.user_id, d.action, d.portee FROM ent_role_attribution a \
           JOIN ent_role_droit d ON d.role_id = a.role_id AND d.etablissement_id = a.etablissement_id \
          WHERE a.etablissement_id = $1 AND a.clos_le IS NULL \
            AND a.debut <= ent_aujourdhui_etab($1) AND (a.fin IS NULL OR a.fin >= ent_aujourdhui_etab($1)) \
            AND ent_acces_ouvert(a.user_id, $1)",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let personnels: std::collections::HashSet<Uuid> = membres
        .iter()
        .filter(|(_, r)| Role::parse(r).is_some_and(|r| r.is_staff()))
        .map(|(u, _)| *u)
        .collect();
    let mut ids: Vec<Uuid> = membres
        .into_iter()
        .filter(|(_, r)| {
            Role::parse(r).is_some_and(|r| {
                r.is_staff() && modele_par_defaut(r).into_iter().any(|(a, p)| suffit(a, p))
            })
        })
        .map(|(u, _)| u)
        .collect();
    ids.extend(attributions.into_iter().filter_map(|(u, a, p)| {
        let (a, p) = (Action::parse(&a)?, Portee::parse(&p)?);
        (personnels.contains(&u) && suffit(a, p)).then_some(u)
    }));
    ids.sort_unstable();
    ids.dedup();
    Ok(ids)
}

// ───────────────────────── Génération d'une échéance ─────────────────────────

/// Message lisible d'un échec de génération (jamais le détail technique).
fn cause(e: &EntDbError) -> String {
    match e {
        EntDbError::Refus(RefusMetier::Invalide | RefusMetier::Conflit, m) => (*m).to_string(),
        EntDbError::Forbidden => "droit manquant".to_string(),
        _ => "erreur technique : à reprendre à la main".to_string(),
    }
}

/// Prépare le brouillon d'une échéance (dans un point de sauvegarde : un échec n'abîme pas la transaction).
async fn brouillon_pour(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    r: &RecurrenceBrute,
    lignes: &[LigneDemandeBody],
    echeance: NaiveDate,
    maintenant: DateTime<Utc>,
) -> Result<Uuid, EntDbError> {
    if let Some(f) = r.fournisseur_id {
        fournisseur_actif(conn, etab, f).await?;
    }
    let resolues = resoudre_lignes(conn, etab, entite, lignes).await?;
    let annee = echeance.format("%Y").to_string();
    let n = compteur(conn, etab, entite, &format!("demande:{annee}")).await?;
    let numero = format!("DA-{annee}-{n:05}");
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_cg_demande (id, etablissement_id, entite_id, numero, objet, objet_normalise, demandeur_user_id, fournisseur_id, \
            fournisseur_suggere, date_souhaitee, lieu_livraison, justification, cree_le, maj_le) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $13)",
    )
    .bind(id)
    .bind(etab)
    .bind(entite)
    .bind(&numero)
    .bind(&r.objet)
    .bind(normaliser_nom(&r.objet))
    .bind(r.demandeur_user_id)
    .bind(r.fournisseur_id)
    .bind(&r.fournisseur_suggere)
    .bind(echeance)
    .bind(&r.lieu_livraison)
    .bind(&r.justification)
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    crate::comptabilite_demandes::ecrire_lignes(conn, etab, id, &resolues).await?;
    Ok(id)
}

/// Génère toutes les échéances dues d'une récurrence (verrouillée) jusqu'à `jour` ; renvoie les issues enregistrées.
async fn generer_une(
    conn: &mut PgConnection,
    etab: Uuid,
    entite: Uuid,
    id: Uuid,
    jour: NaiveDate,
    maintenant: DateTime<Utc>,
    rattrapage: i32,
) -> Result<Vec<OccurrenceDto>, EntDbError> {
    let r: Option<RecurrenceBrute> = sqlx::query_as(&format!(
        "{SELECT_RECURRENCE} WHERE r.etablissement_id = $1 AND r.id = $2 FOR UPDATE OF r"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some(r) = r else {
        return Err(introuvable());
    };
    let lignes = lignes_modele(conn, etab, id).await?;
    let mut sortie = Vec::new();
    let mut prochaine = r.prochaine_echeance;
    let mut termine = false;
    let mut garde = 0;
    while r.etat == "active" && !termine && garde < 60 {
        let Some(e) = prochaine.filter(|p| *p <= jour) else {
            break;
        };
        garde += 1;
        if r.date_fin.is_some_and(|f| e > f) {
            termine = true;
            break;
        }
        let deja: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cg_demande_occurrence WHERE etablissement_id = $1 AND recurrente_id = $2 AND echeance = $3)")
            .bind(etab)
            .bind(id)
            .bind(e)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
        if !deja {
            let (issue, demande, detail_txt): (&str, Option<Uuid>, Option<String>) =
                if (jour - e).num_days() > i64::from(rattrapage) {
                    (
                        "ignoree",
                        None,
                        Some("échéance trop ancienne : non rattrapée".to_string()),
                    )
                } else {
                    sqlx::query("SAVEPOINT cg3b_occurrence")
                        .execute(&mut *conn)
                        .await
                        .map_err(db)?;
                    match brouillon_pour(conn, etab, entite, &r, &lignes, e, maintenant).await {
                        Ok(d) => {
                            sqlx::query("RELEASE SAVEPOINT cg3b_occurrence")
                                .execute(&mut *conn)
                                .await
                                .map_err(db)?;
                            ("generee", Some(d), None)
                        }
                        Err(err) => {
                            // Seul un refus métier (fournisseur bloqué, article désactivé…) est une issue définitive de l'échéance ;
                            // une erreur technique remonte : la transaction est annulée et l'échéance sera reprise à l'heure suivante.
                            if !matches!(
                                err,
                                EntDbError::Refus(RefusMetier::Invalide | RefusMetier::Conflit, _)
                            ) {
                                return Err(err);
                            }
                            sqlx::query("ROLLBACK TO SAVEPOINT cg3b_occurrence")
                                .execute(&mut *conn)
                                .await
                                .map_err(db)?;
                            sqlx::query("RELEASE SAVEPOINT cg3b_occurrence")
                                .execute(&mut *conn)
                                .await
                                .map_err(db)?;
                            ("echec", None, Some(cause(&err)))
                        }
                    }
                };
            sqlx::query("INSERT INTO ent_cg_demande_occurrence (etablissement_id, recurrente_id, echeance, issue, demande_id, detail, le) VALUES ($1, $2, $3, $4, $5, $6, $7)")
                .bind(etab)
                .bind(id)
                .bind(e)
                .bind(issue)
                .bind(demande)
                .bind(&detail_txt)
                .bind(maintenant)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
            if issue != "ignoree" {
                geste(
                    conn,
                    etab,
                    r.demandeur_user_id,
                    "demande_recurrente_generee",
                    Some(id),
                    Some(issue),
                    maintenant,
                )
                .await?;
                let (titre, corps) = if let Some(d) = demande {
                    let numero: String = sqlx::query_scalar(
                        "SELECT numero FROM ent_cg_demande WHERE etablissement_id = $1 AND id = $2",
                    )
                    .bind(etab)
                    .bind(d)
                    .fetch_one(&mut *conn)
                    .await
                    .map_err(db)?;
                    (
                        "Demande récurrente préparée",
                        format!("Le brouillon {numero} « {} » est prêt pour le {} : relisez-le puis soumettez-le.", r.objet, e.format("%d/%m/%Y")),
                    )
                } else {
                    (
                        "Demande récurrente non préparée",
                        format!(
                            "L'échéance du {} de « {} » n'a pas pu être préparée : {}.",
                            e.format("%d/%m/%Y"),
                            r.objet,
                            detail_txt.clone().unwrap_or_default()
                        ),
                    )
                };
                let evenement = Uuid::new_v4();
                notifier_personne(
                    conn,
                    EnvoiAPlanifier {
                        etablissement_id: etab,
                        user_id: r.demandeur_user_id,
                        kind: KIND_RECURRENCE,
                        titre,
                        corps: &corps,
                        eleve_id: None,
                        notification_id: None,
                        source_type: "systeme",
                        source_id: id,
                        cle_dedup: format!("achats:recurrence:{id}:{e}"),
                        droit_requis: None,
                        regroupable: false,
                        canaux_voulus: &["push"],
                    },
                    evenement,
                    maintenant,
                )
                .await?;
            }
            sortie.push(OccurrenceDto {
                echeance: e,
                issue: issue.to_string(),
                demande_id: demande,
                demande_numero: None,
                detail: detail_txt,
                le: maintenant,
            });
        }
        prochaine = echeance_suivante(&r.periodicite, r.jour_semaine, r.jour_du_mois, e);
    }
    if let (Some(f), Some(p)) = (r.date_fin, prochaine) {
        if p > f {
            termine = true;
        }
    }
    if r.etat != "active" {
        return Ok(sortie);
    }
    if termine || prochaine.is_none() {
        sqlx::query("UPDATE ent_cg_demande_recurrente SET etat = 'terminee', prochaine_echeance = NULL, motif_etat = 'date de fin atteinte', maj_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(maintenant)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        geste(
            conn,
            etab,
            r.demandeur_user_id,
            "demande_recurrente_terminee",
            Some(id),
            Some("date_fin"),
            maintenant,
        )
        .await?;
    } else if prochaine != r.prochaine_echeance {
        sqlx::query("UPDATE ent_cg_demande_recurrente SET prochaine_echeance = $3, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(prochaine)
            .bind(maintenant)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    Ok(sortie)
}

// ───────────────────────── Relances ─────────────────────────

/// Relance une demande soumise : prévient ceux qui peuvent encore décider, consigne la relance. Renvoie le nombre de destinataires.
async fn relancer(
    conn: &mut PgConnection,
    etab: Uuid,
    demande: Uuid,
    mode: &str,
    par: Option<Uuid>,
    parametres: Option<&AchatsParametreDto>,
    maintenant: DateTime<Utc>,
) -> Result<Option<i64>, EntDbError> {
    let d: (String, String, Uuid, String, Option<Uuid>, DateTime<Utc>) = sqlx::query_as(
        "SELECT numero, objet, demandeur_user_id, COALESCE(etape_attendue, 'responsable'), valide_1_par_user_id, soumise_le FROM ent_cg_demande \
          WHERE etablissement_id = $1 AND id = $2 AND etat = 'soumise' AND soumise_le IS NOT NULL FOR UPDATE",
    )
    .bind(etab)
    .bind(demande)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(|| conflit("seule une demande soumise, sans décision, se relance"))?;
    let (numero, objet, demandeur, etape, valide_1, soumise_le) = d;
    // Sous le verrou de la demande : seules les relances de la soumission en cours comptent (une demande renvoyée puis soumise de nouveau
    // repart à zéro), et la tâche revérifie délai et plafond (deux instances ou un geste manuel ne doublent pas une relance).
    let (nb_depuis, derniere): (i64, Option<DateTime<Utc>>) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE mode = 'auto'), max(le) FROM ent_cg_demande_relance WHERE etablissement_id = $1 AND demande_id = $2 AND le >= $3",
    )
    .bind(etab)
    .bind(demande)
    .bind(soumise_le)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let total: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_cg_demande_relance WHERE etablissement_id = $1 AND demande_id = $2")
        .bind(etab)
        .bind(demande)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    match parametres {
        Some(p) => {
            let du = derniere.map_or(
                soumise_le + Duration::days(i64::from(p.relance_apres_jours)),
                |l| l + Duration::days(i64::from(p.relance_intervalle_jours)),
            );
            if nb_depuis >= i64::from(p.relance_max) || du > maintenant {
                return Ok(None);
            }
        }
        None => {
            if derniere.is_some_and(|l| maintenant - l < Duration::days(1)) {
                return Err(conflit("demande déjà relancée il y a moins d'un jour"));
            }
        }
    }
    let requis = if etape == "direction" {
        Action::BudgetVoter
    } else {
        Action::AchatsValider
    };
    // R-CG23 : jamais le demandeur ; à l'étape direction, jamais celui qui vient de valider l'étape du responsable.
    let destinataires: Vec<Uuid> = titulaires(conn, etab, requis)
        .await?
        .into_iter()
        .filter(|u| *u != demandeur && Some(*u) != valide_1)
        .collect();
    let relance = Uuid::new_v4();
    let jours = (maintenant - soumise_le).num_days().max(0);
    let corps =
        format!("La demande {numero} « {objet} » attend votre décision depuis {jours} jour(s).");
    for u in &destinataires {
        notifier_personne(
            conn,
            EnvoiAPlanifier {
                etablissement_id: etab,
                user_id: *u,
                kind: KIND_RELANCE,
                titre: "Demande d'achat en attente de décision",
                corps: &corps,
                eleve_id: None,
                notification_id: None,
                source_type: "systeme",
                source_id: demande,
                cle_dedup: format!("achats:relance:{demande}:{}:{u}", total + 1),
                droit_requis: None,
                regroupable: false,
                canaux_voulus: &["push", "email"],
            },
            relance,
            maintenant,
        )
        .await?;
    }
    // Personne à prévenir : rien n'est consigné (la relance ne compte ni pour le plafond ni pour la limite du jour).
    if destinataires.is_empty() {
        return Ok(None);
    }
    let nb = i64::try_from(destinataires.len()).unwrap_or(i64::MAX);
    sqlx::query(
        "INSERT INTO ent_cg_demande_relance (id, etablissement_id, demande_id, mode, etape, par_user_id, nb_destinataires, le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(relance)
    .bind(etab)
    .bind(demande)
    .bind(mode)
    .bind(&etape)
    .bind(par)
    .bind(i32::try_from(nb).unwrap_or(i32::MAX))
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    geste(
        conn,
        etab,
        par.unwrap_or(demandeur),
        "demande_relancee",
        Some(demande),
        Some(mode),
        maintenant,
    )
    .await?;
    Ok(Some(nb))
}

impl PgEnt {
    async fn rec_a_droit(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        a: Action,
    ) -> Result<bool, EntDbError> {
        self.a_action_etablissement(etab, actor, role, a).await
    }

    async fn rec_valideur(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<bool, EntDbError> {
        Ok(self
            .rec_a_droit(etab, actor, role, Action::AchatsValider)
            .await?
            || self
                .rec_a_droit(etab, actor, role, Action::AchatsCommander)
                .await?
            || self
                .rec_a_droit(etab, actor, role, Action::BudgetVoter)
                .await?)
    }

    // ───────────── Réglages ─────────────

    /// Réglages de relance et de rattrapage (lecture : tout acteur d'achats ou de comptabilité).
    pub async fn cg_achats_relance_parametres_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<AchatsParametreDto, EntDbError> {
        self.cg_exiger_un(
            etab,
            actor,
            role,
            &[
                Action::AchatsDemander,
                Action::AchatsValider,
                Action::AchatsCommander,
                Action::BudgetVoter,
                Action::ComptabiliteParametrer,
            ],
        )
        .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let p = parametres_relance(&mut tx, etab, entite).await?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    pub async fn cg_achats_relance_parametres_modifier_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ModifierAchatsParametreBody,
        maintenant: DateTime<Utc>,
    ) -> Result<AchatsParametreDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::ComptabiliteParametrer)
            .await?;
        let bornes =
            |v: Option<i32>, min: i32, max: i32, m: &'static str| -> Result<(), EntDbError> {
                match v {
                    Some(x) if !(min..=max).contains(&x) => Err(refus(m)),
                    _ => Ok(()),
                }
            };
        bornes(
            b.relance_apres_jours,
            1,
            60,
            "première relance : 1 à 60 jours",
        )?;
        bornes(
            b.relance_intervalle_jours,
            1,
            60,
            "intervalle entre relances : 1 à 60 jours",
        )?;
        bornes(b.relance_max, 1, 20, "nombre de relances : 1 à 20")?;
        bornes(b.rattrapage_max_jours, 0, 60, "rattrapage : 0 à 60 jours")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let _ = parametres_relance(&mut tx, etab, entite).await?;
        sqlx::query(
            "UPDATE ent_cg_achat_relance_parametre SET relance_apres_jours = COALESCE($3, relance_apres_jours), \
                relance_intervalle_jours = COALESCE($4, relance_intervalle_jours), relance_max = COALESCE($5, relance_max), \
                rattrapage_max_jours = COALESCE($6, rattrapage_max_jours), maj_le = $7 WHERE etablissement_id = $1 AND entite_id = $2",
        )
        .bind(etab)
        .bind(entite)
        .bind(b.relance_apres_jours)
        .bind(b.relance_intervalle_jours)
        .bind(b.relance_max)
        .bind(b.rattrapage_max_jours)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "achats_parametre_modifie",
            None,
            Some("relances"),
            maintenant,
        )
        .await?;
        let p = parametres_relance(&mut tx, etab, entite).await?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    // ───────────── Récurrences ─────────────

    async fn valider_recurrence(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        entite: Uuid,
        b: &CreerRecurrenceBody,
        jour: NaiveDate,
        creation: bool,
    ) -> Result<
        (
            String,
            Option<String>,
            Option<String>,
            Option<String>,
            NaiveDate,
        ),
        EntDbError,
    > {
        let objet = b.objet.trim();
        if objet.is_empty() || objet.chars().count() > 200 {
            return Err(refus("objet : 1 à 200 caractères"));
        }
        let suggere = texte(
            &b.fournisseur_suggere,
            160,
            "fournisseur suggéré : 160 caractères au plus",
        )?;
        let lieu = texte(
            &b.lieu_livraison,
            120,
            "lieu de livraison : 120 caractères au plus",
        )?;
        let justification = texte(
            &b.justification,
            500,
            "justification : 500 caractères au plus",
        )?;
        match b.periodicite.as_str() {
            "hebdomadaire"
                if b.jour_semaine.is_some_and(|j| (1..=7).contains(&j))
                    && b.jour_du_mois.is_none() => {}
            "mensuelle"
                if b.jour_du_mois.is_some_and(|j| (1..=28).contains(&j))
                    && b.jour_semaine.is_none() => {}
            "hebdomadaire" => return Err(refus(
                "hebdomadaire : jour de la semaine de 1 (lundi) à 7 (dimanche), sans jour du mois",
            )),
            "mensuelle" => {
                return Err(refus(
                    "mensuelle : jour du mois de 1 à 28, sans jour de la semaine",
                ))
            }
            _ => return Err(refus("périodicité : hebdomadaire ou mensuelle")),
        }
        if b.lignes.is_empty() {
            return Err(refus("au moins une ligne"));
        }
        if creation && b.date_debut < jour - Duration::days(1) {
            return Err(refus("la date de début ne peut pas être dans le passé"));
        }
        let depuis = b.date_debut.max(jour);
        let premiere = premiere_echeance(&b.periodicite, b.jour_semaine, b.jour_du_mois, depuis)
            .ok_or_else(|| refus("échéance impossible"))?;
        if b.date_fin.is_some_and(|f| f < premiere) {
            return Err(refus("aucune échéance avant la date de fin"));
        }
        if let Some(f) = b.fournisseur_id {
            fournisseur_actif(tx, etab, f).await?;
        }
        // Le modèle doit être valide dès aujourd'hui (article du catalogue, compte, TVA…) : on évite un échec dès la première échéance.
        resoudre_lignes(tx, etab, entite, &b.lignes).await?;
        Ok((objet.to_string(), suggere, lieu, justification, premiere))
    }

    async fn ecrire_modele(
        tx: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
        lignes: &[LigneDemandeBody],
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        sqlx::query("DELETE FROM ent_cg_demande_recurrente_ligne WHERE etablissement_id = $1 AND recurrente_id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for (i, l) in lignes.iter().enumerate() {
            let net = |t: &Option<String>| {
                t.as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(String::from)
            };
            sqlx::query(
                "INSERT INTO ent_cg_demande_recurrente_ligne (id, etablissement_id, recurrente_id, ordre, designation, quantite, unite, pu_ht_centimes, tva_bp, \
                    compte_numero, categorie_code, article_code, cree_le, maj_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $13)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(i16::try_from(i + 1).unwrap_or(i16::MAX))
            .bind(net(&l.designation))
            .bind(l.quantite)
            .bind(net(&l.unite))
            .bind(l.pu_ht_centimes)
            .bind(l.tva_bp)
            .bind(net(&l.compte_numero))
            .bind(net(&l.categorie_code))
            .bind(net(&l.article_code))
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        Ok(())
    }

    /// Crée une demande récurrente (`achats.demander`) : son propriétaire est l'acteur.
    pub async fn cg_creer_recurrence_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CreerRecurrenceBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RecurrenceDetailDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        let (objet, suggere, lieu, justification, premiere) = self
            .valider_recurrence(&mut tx, etab, entite, b, jour, true)
            .await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::TEXT, 0))")
            .bind(format!("rec-creation:{etab}:{actor}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let nb: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_cg_demande_recurrente WHERE etablissement_id = $1 AND demandeur_user_id = $2 AND etat <> 'terminee'",
        )
        .bind(etab)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if nb >= 50 {
            return Err(conflit(
                "50 demandes récurrentes en cours au plus par personne",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_cg_demande_recurrente (id, etablissement_id, entite_id, objet, demandeur_user_id, fournisseur_id, fournisseur_suggere, lieu_livraison, \
                justification, periodicite, jour_semaine, jour_du_mois, date_debut, date_fin, prochaine_echeance, cree_le, maj_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $16)",
        )
        .bind(id)
        .bind(etab)
        .bind(entite)
        .bind(&objet)
        .bind(actor)
        .bind(b.fournisseur_id)
        .bind(&suggere)
        .bind(&lieu)
        .bind(&justification)
        .bind(&b.periodicite)
        .bind(b.jour_semaine)
        .bind(b.jour_du_mois)
        .bind(b.date_debut)
        .bind(b.date_fin)
        .bind(premiere)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        Self::ecrire_modele(&mut tx, etab, id, &b.lignes, maintenant).await?;
        geste(
            &mut tx,
            etab,
            actor,
            "demande_recurrente_creee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Propriétaire d'une récurrence encore en cours, ou introuvable (on ne révèle pas l'existence de celle d'un autre).
    async fn recurrence_a_moi(
        tx: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        id: Uuid,
    ) -> Result<(String, NaiveDate), EntDbError> {
        let r: Option<(Uuid, String, NaiveDate)> = sqlx::query_as(
            "SELECT demandeur_user_id, etat, date_debut FROM ent_cg_demande_recurrente WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match r {
            Some((p, etat, debut)) if p == actor => Ok((etat, debut)),
            _ => Err(introuvable()),
        }
    }

    /// Remplace le modèle et le calendrier d'une récurrence (son propriétaire ; pas une récurrence terminée).
    pub async fn cg_modifier_recurrence_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &CreerRecurrenceBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RecurrenceDetailDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let (etat, _) = Self::recurrence_a_moi(&mut tx, etab, actor, id).await?;
        if etat == "terminee" {
            return Err(conflit(
                "une récurrence terminée ne se modifie plus : en créer une nouvelle",
            ));
        }
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        let (objet, suggere, lieu, justification, premiere) = self
            .valider_recurrence(&mut tx, etab, entite, b, jour, false)
            .await?;
        sqlx::query(
            "UPDATE ent_cg_demande_recurrente SET objet = $3, fournisseur_id = $4, fournisseur_suggere = $5, lieu_livraison = $6, justification = $7, \
                periodicite = $8, jour_semaine = $9, jour_du_mois = $10, date_debut = $11, date_fin = $12, prochaine_echeance = $13, maj_le = $14 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&objet)
        .bind(b.fournisseur_id)
        .bind(&suggere)
        .bind(&lieu)
        .bind(&justification)
        .bind(&b.periodicite)
        .bind(b.jour_semaine)
        .bind(b.jour_du_mois)
        .bind(b.date_debut)
        .bind(b.date_fin)
        .bind(premiere)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        Self::ecrire_modele(&mut tx, etab, id, &b.lignes, maintenant).await?;
        geste(
            &mut tx,
            etab,
            actor,
            "demande_recurrente_modifiee",
            Some(id),
            None,
            maintenant,
        )
        .await?;
        let d = detail(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Suspend (motif obligatoire), reprend ou termine (motif obligatoire) une récurrence. `geste_etat` : `suspendre`, `reprendre`, `terminer`.
    pub async fn cg_changer_etat_recurrence_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        geste_etat: &str,
        b: &EtatRecurrenceBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RecurrenceDetailDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, debut) = Self::recurrence_a_moi(&mut tx, etab, actor, id).await?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        match (geste_etat, etat.as_str()) {
            ("suspendre", "active") => {
                let m = motif(&b.motif)?;
                sqlx::query("UPDATE ent_cg_demande_recurrente SET etat = 'suspendue', motif_etat = $3, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .bind(&m)
                    .bind(maintenant)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                geste(
                    &mut tx,
                    etab,
                    actor,
                    "demande_recurrente_suspendue",
                    Some(id),
                    None,
                    maintenant,
                )
                .await?;
            }
            ("reprendre", "suspendue") => {
                // Pas de rattrapage de la période suspendue : la reprise repart de la prochaine échéance à venir.
                let (per, js, jm, fin): (String, Option<i16>, Option<i16>, Option<NaiveDate>) = sqlx::query_as(
                    "SELECT periodicite, jour_semaine, jour_du_mois, date_fin FROM ent_cg_demande_recurrente WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                let prochaine = premiere_echeance(&per, js, jm, jour.max(debut))
                    .ok_or_else(|| refus("échéance impossible"))?;
                if fin.is_some_and(|f| f < prochaine) {
                    return Err(conflit(
                        "la date de fin est dépassée : modifier la récurrence ou la terminer",
                    ));
                }
                sqlx::query("UPDATE ent_cg_demande_recurrente SET etat = 'active', motif_etat = NULL, prochaine_echeance = $3, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .bind(prochaine)
                    .bind(maintenant)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                geste(
                    &mut tx,
                    etab,
                    actor,
                    "demande_recurrente_reprise",
                    Some(id),
                    None,
                    maintenant,
                )
                .await?;
            }
            ("terminer", "active" | "suspendue") => {
                let m = motif(&b.motif)?;
                sqlx::query("UPDATE ent_cg_demande_recurrente SET etat = 'terminee', prochaine_echeance = NULL, motif_etat = $3, maj_le = $4 WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .bind(&m)
                    .bind(maintenant)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                geste(
                    &mut tx,
                    etab,
                    actor,
                    "demande_recurrente_terminee",
                    Some(id),
                    None,
                    maintenant,
                )
                .await?;
            }
            ("suspendre" | "reprendre" | "terminer", _) => {
                return Err(conflit(
                    "cette action n'est pas possible dans l'état actuel de la récurrence",
                ))
            }
            _ => return Err(refus("action inconnue : suspendre, reprendre ou terminer")),
        }
        let d = detail(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Liste : `mes` (défaut) ou `toutes` (valideur, commandeur, direction).
    pub async fn cg_recurrences_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        f: &FiltreRecurrences,
    ) -> Result<Vec<RecurrenceDto>, EntDbError> {
        let portee = f.portee.as_deref().unwrap_or("mes");
        match portee {
            "mes" => {
                self.fin_exiger(etab, actor, role, Action::AchatsDemander)
                    .await?
            }
            "toutes" => {
                if !self.rec_valideur(etab, actor, role).await? {
                    return Err(EntDbError::Forbidden);
                }
            }
            _ => return Err(refus("portée inconnue : mes ou toutes")),
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<RecurrenceBrute> = sqlx::query_as(&format!(
            "{SELECT_RECURRENCE} WHERE r.etablissement_id = $1 AND ($3 = 'toutes' OR r.demandeur_user_id = $2) \
              ORDER BY (r.etat = 'terminee'), r.prochaine_echeance NULLS LAST, r.objet LIMIT 500"
        ))
        .bind(etab)
        .bind(actor)
        .bind(portee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(RecurrenceDto::from).collect())
    }

    /// Détail : son propriétaire, ou un valideur (lecture). Sinon introuvable.
    pub async fn cg_recurrence_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<RecurrenceDetailDto, EntDbError> {
        let valideur = self.rec_valideur(etab, actor, role).await?;
        let demandeur = self
            .rec_a_droit(etab, actor, role, Action::AchatsDemander)
            .await?;
        if !valideur && !demandeur {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = detail(&mut tx, etab, id).await?;
        if d.recurrence.demandeur_user_id != actor && !valideur {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// Prépare maintenant les échéances dues d'une récurrence (son propriétaire). Idempotent : une échéance déjà traitée est sautée.
    pub async fn cg_generer_recurrence_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<GenerationRecurrenceDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        Self::recurrence_a_moi(&mut tx, etab, actor, id).await?;
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        let p = parametres_relance(&mut tx, etab, entite).await?;
        let o = generer_une(
            &mut tx,
            etab,
            entite,
            id,
            jour,
            maintenant,
            p.rattrapage_max_jours,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(GenerationRecurrenceDto { occurrences: o })
    }

    // ───────────── Relances ─────────────

    /// Demandes soumises en attente : `mes` (les miennes) ou `a_traiter` (celles que je dois décider).
    pub async fn cg_demandes_en_attente_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        f: &FiltreEnAttente,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<DemandeEnAttenteDto>, EntDbError> {
        let portee = f.portee.as_deref().unwrap_or("mes");
        let (valideur, direction) = (
            self.rec_a_droit(etab, actor, role, Action::AchatsValider)
                .await?,
            self.rec_a_droit(etab, actor, role, Action::BudgetVoter)
                .await?,
        );
        match portee {
            "mes" => {
                self.fin_exiger(etab, actor, role, Action::AchatsDemander)
                    .await?
            }
            "a_traiter" if valideur || direction => {}
            "a_traiter" => return Err(EntDbError::Forbidden),
            _ => return Err(refus("portée inconnue : mes ou a_traiter")),
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, Uuid, i64, String, DateTime<Utc>, i64, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT d.id, d.numero, d.objet, d.demandeur_user_id, d.total_ht_centimes, COALESCE(d.etape_attendue, 'responsable'), d.soumise_le, \
                    (SELECT count(*) FROM ent_cg_demande_relance r WHERE r.etablissement_id = d.etablissement_id AND r.demande_id = d.id AND r.le >= d.soumise_le), \
                    (SELECT max(r.le) FROM ent_cg_demande_relance r WHERE r.etablissement_id = d.etablissement_id AND r.demande_id = d.id AND r.le >= d.soumise_le) \
               FROM ent_cg_demande d \
              WHERE d.etablissement_id = $1 AND d.etat = 'soumise' AND d.soumise_le IS NOT NULL \
                AND (($4 = 'mes' AND d.demandeur_user_id = $2) \
                  OR ($4 = 'a_traiter' AND d.demandeur_user_id <> $2 AND ((d.etape_attendue = 'responsable' AND $5) \
                       OR (d.etape_attendue = 'direction' AND $6 AND d.valide_1_par_user_id IS DISTINCT FROM $2)))) \
              ORDER BY d.soumise_le LIMIT 500",
        )
        .bind(etab)
        .bind(actor)
        .bind(maintenant)
        .bind(portee)
        .bind(valideur)
        .bind(direction)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|r| DemandeEnAttenteDto {
                demande_id: r.0,
                numero: r.1,
                objet: r.2,
                demandeur_user_id: r.3,
                total_ht_centimes: r.4,
                etape_attendue: r.5,
                soumise_le: r.6,
                jours_attente: (maintenant - r.6).num_days().max(0),
                nb_relances: r.7,
                derniere_relance_le: r.8,
                relance_possible: r.3 == actor
                    && r.8.is_none_or(|d| maintenant - d >= Duration::days(1)),
            })
            .collect())
    }

    /// Relance à la main (le demandeur de la demande, au plus une fois par jour).
    pub async fn cg_relancer_demande_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        demande: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<RelanceResultatDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d: Option<Uuid> = sqlx::query_scalar("SELECT demandeur_user_id FROM ent_cg_demande WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(demande)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        if d != Some(actor) {
            return Err(introuvable());
        }
        let nb = relancer(
            &mut tx,
            etab,
            demande,
            "manuelle",
            Some(actor),
            None,
            maintenant,
        )
        .await?
        .ok_or_else(|| conflit("personne à prévenir : aucun valideur ne détient le droit"))?;
        tx.commit().await.map_err(db)?;
        Ok(RelanceResultatDto {
            nb_destinataires: nb,
        })
    }

    // ───────────── Regroupement ─────────────

    /// Demandes validées d'un même fournisseur, non encore commandées (`achats.commander`). Lecture seule.
    pub async fn cg_demandes_regroupables_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<GroupeRegroupableDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsCommander)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = entite_id(&mut tx, etab).await?;
        let l: Vec<(Uuid, String, Uuid, String, String, i64, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT f.id, f.numero, d.id, d.numero, d.objet, d.total_ht_centimes, d.date_souhaitee \
               FROM ent_cg_demande d JOIN ent_cg_fournisseur f ON f.etablissement_id = d.etablissement_id AND f.id = d.fournisseur_id \
              WHERE d.etablissement_id = $1 AND d.entite_id = $2 AND d.etat = 'validee' \
                AND NOT EXISTS (SELECT 1 FROM ent_cg_commande_demande cd WHERE cd.etablissement_id = d.etablissement_id AND cd.demande_id = d.id) \
              ORDER BY f.numero, d.date_souhaitee NULLS LAST, d.numero LIMIT 500",
        )
        .bind(etab)
        .bind(entite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut groupes: Vec<GroupeRegroupableDto> = Vec::new();
        for r in l {
            let d = DemandeRegroupableDto {
                demande_id: r.2,
                numero: r.3,
                objet: r.4,
                total_ht_centimes: r.5,
                date_souhaitee: r.6,
            };
            match groupes.last_mut().filter(|g| g.fournisseur_id == r.0) {
                Some(g) => {
                    g.nb_demandes += 1;
                    g.total_ht_centimes += d.total_ht_centimes;
                    g.demandes.push(d);
                }
                None => groupes.push(GroupeRegroupableDto {
                    fournisseur_id: r.0,
                    fournisseur_numero: r.1,
                    nb_demandes: 1,
                    total_ht_centimes: d.total_ht_centimes,
                    demandes: vec![d],
                }),
            }
        }
        // Une proposition n'a de sens qu'à partir de deux demandes.
        groupes.retain(|g| g.nb_demandes >= 2);
        Ok(groupes)
    }

    // ───────────── Tâche planifiée ─────────────

    /// Génère les échéances dues et relance les demandes en retard dans un établissement. Renvoie (brouillons préparés, relances).
    pub async fn cg_achats_systeme(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(usize, usize), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let entite = match entite_id(&mut tx, etab).await {
            Ok(e) => e,
            Err(_) => return Ok((0, 0)),
        };
        let jour = jour_paris_db(&mut tx, maintenant).await?;
        let p = parametres_relance(&mut tx, etab, entite).await?;
        tx.commit().await.map_err(db)?;
        let mut generes = 0;
        let dues: Vec<Uuid> = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let l = sqlx::query_scalar(
                "SELECT id FROM ent_cg_demande_recurrente WHERE etablissement_id = $1 AND entite_id = $2 AND etat = 'active' AND prochaine_echeance <= $3 ORDER BY prochaine_echeance LIMIT 200",
            )
            .bind(etab)
            .bind(entite)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            l
        };
        // Une transaction par récurrence : l'échec de l'une n'arrête pas les autres.
        for id in dues {
            let r: Result<Vec<OccurrenceDto>, EntDbError> = async {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let o = generer_une(
                    &mut tx,
                    etab,
                    entite,
                    id,
                    jour,
                    maintenant,
                    p.rattrapage_max_jours,
                )
                .await?;
                tx.commit().await.map_err(db)?;
                Ok(o)
            }
            .await;
            match r {
                Ok(o) => generes += o.iter().filter(|x| x.issue == "generee").count(),
                Err(e) => tracing::warn!(%etab, %id, "récurrence d'achat : {e}"),
            }
        }
        let retard: Vec<Uuid> = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let l = sqlx::query_scalar(
                "SELECT d.id FROM ent_cg_demande d \
                  WHERE d.etablissement_id = $1 AND d.entite_id = $2 AND d.etat = 'soumise' AND d.soumise_le IS NOT NULL \
                    AND (SELECT count(*) FROM ent_cg_demande_relance r WHERE r.etablissement_id = d.etablissement_id AND r.demande_id = d.id AND r.mode = 'auto' AND r.le >= d.soumise_le) < $5 \
                    AND COALESCE( \
                          (SELECT max(r.le) + make_interval(days => $4) FROM ent_cg_demande_relance r WHERE r.etablissement_id = d.etablissement_id AND r.demande_id = d.id AND r.le >= d.soumise_le), \
                          d.soumise_le + make_interval(days => $3)) <= $6 \
                  ORDER BY d.soumise_le LIMIT 200",
            )
            .bind(etab)
            .bind(entite)
            .bind(p.relance_apres_jours)
            .bind(p.relance_intervalle_jours)
            .bind(i64::from(p.relance_max))
            .bind(maintenant)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            l
        };
        let mut relances = 0;
        for d in retard {
            let r: Result<Option<i64>, EntDbError> = async {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let n = relancer(&mut tx, etab, d, "auto", None, Some(&p), maintenant).await?;
                tx.commit().await.map_err(db)?;
                Ok(n)
            }
            .await;
            match r {
                Ok(Some(_)) => relances += 1,
                Ok(None) => {}
                Err(e) => tracing::warn!(%etab, demande = %d, "relance d'achat : {e}"),
            }
        }
        Ok((generes, relances))
    }

    /// Tâche système : tous les établissements ; l'erreur de l'un n'arrête pas les suivants.
    pub async fn cg_achats_tache(&self) -> Result<(usize, usize), EntDbError> {
        let (mut generes, mut relances) = (0, 0);
        for etab in etablissements_systeme(
            self.pool(),
            ContexteSysteme::JobPlanifie("comptabilite_achats_recurrences"),
        )
        .await
        .map_err(db)?
        {
            if let Err(e) = self
                .cg_solliciter_suppleants_systeme(etab, Utc::now())
                .await
            {
                tracing::warn!(%etab, "suppléance des valideurs : {e}");
            }
            match self.cg_achats_systeme(etab, Utc::now()).await {
                Ok((g, r)) => {
                    generes += g;
                    relances += r;
                }
                Err(e) => tracing::warn!(%etab, "achats récurrents et relances : {e}"),
            }
        }
        Ok((generes, relances))
    }
}

#[cfg(test)]
mod tests_purs {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).unwrap()
    }

    #[test]
    fn hebdomadaire_cherche_le_prochain_jour() {
        // 2026-12-18 est un vendredi ; le lundi suivant est le 21.
        assert_eq!(
            premiere_echeance("hebdomadaire", Some(1), None, d(2026, 12, 18)),
            Some(d(2026, 12, 21))
        );
        // Le jour même compte pour « première » mais pas pour « suivante ».
        assert_eq!(
            premiere_echeance("hebdomadaire", Some(5), None, d(2026, 12, 18)),
            Some(d(2026, 12, 18))
        );
        assert_eq!(
            echeance_suivante("hebdomadaire", Some(5), None, d(2026, 12, 18)),
            Some(d(2026, 12, 25))
        );
    }

    #[test]
    fn mensuelle_passe_au_mois_suivant_et_a_l_annee() {
        assert_eq!(
            premiere_echeance("mensuelle", None, Some(10), d(2026, 12, 18)),
            Some(d(2027, 1, 10))
        );
        assert_eq!(
            premiere_echeance("mensuelle", None, Some(28), d(2026, 12, 18)),
            Some(d(2026, 12, 28))
        );
        assert_eq!(
            echeance_suivante("mensuelle", None, Some(28), d(2026, 12, 28)),
            Some(d(2027, 1, 28))
        );
        assert_eq!(
            premiere_echeance("mensuelle", None, Some(31), d(2026, 12, 18)),
            None
        );
        assert_eq!(
            premiere_echeance("annuelle", None, None, d(2026, 12, 18)),
            None
        );
    }
}
