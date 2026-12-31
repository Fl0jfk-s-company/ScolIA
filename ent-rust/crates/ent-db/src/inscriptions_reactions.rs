//! Réactions à `inscription.validee` (socle 2, lot S2-3 ; toile §4.3).
//!
//! | Consommateur | Domaine | Effet | Rejouable |
//! |---|---|---|---|
//! | `d1.affectation_inscription` | référentiel | affectation de l'élève à la classe cible (année de la classe) ; élève rendu actif dans la classe de l'année courante | oui |
//! | `d2.invitations_responsables` | personnes | une invitation par responsable avec e-mail et sans compte rattaché (second parent compris, D-014), et une invitation de **confirmation** envoyée au titulaire d'un compte existant dont le lien est en attente (I0) ; messages mis en file | **non** |
//! | `d9.fiche_rentree_inscription` | dossier administratif | INS-38 : l'élève rejoint la campagne de fiche de rentrée ouverte de l'année cible (une fiche par titulaire, tâche dans l'à-faire de la famille) | oui |
//! | `d8.accueil_inscription` | communication | message d'accueil : notification interne aux responsables déjà titulaires d'un compte, e-mail au déposant (mis en file) | **non** |
//!
//! **Aucun e-mail n'est envoyé dans la transaction du distributeur** (I0, §2.2 pt 17) : les
//! messages sont écrits dans `ent_inscription_envoi` avec le fait métier, puis expédiés après
//! validation par `expedier_envois` (reprise avec délai croissant, échecs tracés).
//!
//! Chaque réaction s'exécute dans la transaction du distributeur (marque
//! d'idempotence `ent_event_traitement` + effet) et ne touche que
//! l'établissement de l'événement. Les données sont **relues** (dossier,
//! responsables, classe) : la charge utile ne sert qu'à les retrouver.
//! Idempotence renforcée par des clés uniques : affectation ouverte par
//! (élève, année), invitation par (dossier, responsable), notification par
//! (événement, destinataire, type).

use crate::outbox::{Consommateur, EvenementDistribue, FutureTraitement};
use chrono::{Duration, Utc};
use ent_auth::hash_token;
use ent_events::types;
use ent_mail::{MailSendStatus, MailService, OutgoingMail};
use sqlx::PgConnection;
use std::sync::Arc;
use uuid::Uuid;

pub const CONSOMMATEUR_AFFECTATION: &str = "d1.affectation_inscription";
pub const CONSOMMATEUR_INVITATIONS: &str = "d2.invitations_responsables";
pub const CONSOMMATEUR_ACCUEIL: &str = "d8.accueil_inscription";
pub const CONSOMMATEUR_FICHE_RENTREE: &str = "d9.fiche_rentree_inscription";

pub const CONSOMMATEUR_PAIEMENT: &str = "i7.frais_inscription_regles";

const TYPES: &[&str] = &[types::INSCRIPTION_VALIDEE];
/// Le type historique et son nom canonique (D-010).
const TYPES_SOLDE: &[&str] = &[types::FAC_FACTURE_SOLDEE, types::FACTURATION_PIECE_SOLDEE];

/// Consommateurs du lot S2-3 (installés par `PgEnt::distributeur`).
pub fn consommateurs_inscriptions(
    mailer: MailService,
    dry_run_accepte: bool,
) -> Vec<Arc<dyn Consommateur>> {
    // L'envoi est fait par `expedier_envois` (après commit) : plus de messagerie ici.
    let _ = (mailer, dry_run_accepte);
    vec![
        Arc::new(Affectation),
        Arc::new(Invitations),
        Arc::new(Accueil),
        Arc::new(FicheRentree),
        Arc::new(Paiement),
        Arc::new(PassageDecide),
    ]
}

fn sql(e: sqlx::Error) -> String {
    e.to_string()
}

fn dossier_de(evt: &EvenementDistribue) -> Option<Uuid> {
    evt.event()
        .payload
        .get("dossier_id")
        .and_then(|v| v.as_str())
        .and_then(|s| Uuid::parse_str(s).ok())
}

#[derive(Clone)]
struct Envoi {
    mailer: MailService,
    dry_run_accepte: bool,
}

impl Envoi {
    /// `Ok` si le message est parti (dry-run accepté seulement en labo / test).
    async fn envoyer(&self, to: &str, subject: String, body_text: String) -> Result<(), String> {
        if !self.mailer.is_ready() {
            return Err("messagerie non prête".into());
        }
        match self
            .mailer
            .send(OutgoingMail {
                to: to.to_string(),
                subject,
                body_text,
                attachments: vec![],
            })
            .await
        {
            Ok(r) => match r.status {
                MailSendStatus::Sent => Ok(()),
                MailSendStatus::DryRun if self.dry_run_accepte => Ok(()),
                other => Err(format!("envoi non abouti ({other:?})")),
            },
            Err(e) => Err(format!("erreur d'envoi : {e}")),
        }
    }
}

/// Jeton d'invitation : dérivé (HMAC) de l'identifiant sous le secret serveur, de sorte que
/// l'e-mail puisse être composé APRÈS validation de la transaction sans stocker le jeton
/// en clair (seule son empreinte SHA-256 est en base).
pub(crate) fn jeton_invitation(invitation_id: Uuid) -> Result<String, String> {
    let sb = ent_auth::SecretBox::from_env().map_err(|e| e.to_string())?;
    sb.hmac_hex("invitation-v1", invitation_id.as_bytes())
        .map_err(|e| e.to_string())
}

const ENVOI_ESSAIS_MAX: i32 = 5;

/// Expédie les messages en file dont l'échéance est atteinte. À appeler HORS de toute
/// transaction métier (tâche de fond, ou explicitement dans les tests). Un échec est
/// consigné (`derniere_erreur`) et repris avec un délai croissant ; au-delà de
/// [`ENVOI_ESSAIS_MAX`] essais le message passe en `echec` et l'invitation en `non_envoyee`.
pub async fn expedier_envois(
    pool: &sqlx::PgPool,
    mailer: &MailService,
    dry_run_accepte: bool,
    limite: i64,
    // `None` en service : toute la file. Les tests la bornent à leurs établissements.
    seulement: Option<Vec<Uuid>>,
) -> Result<usize, sqlx::Error> {
    let envoi = Envoi {
        mailer: mailer.clone(),
        dry_run_accepte,
    };
    // R-07 : le lot est RÉSERVÉ dans une transaction courte (verrous relâchés avant tout envoi),
    // puis chaque message est envoyé hors transaction et marqué dans sa propre transaction.
    // Réservation = `prochain_essai` repoussé de 10 min : un processus qui meurt en cours de
    // route laisse les lignes se représenter plus tard, sans jamais bloquer ni rejouer le lot
    // entier (avant : un échec au 40ᵉ message annulait la transaction et renvoyait les 39 premiers).
    let mut tx = pool.begin().await?;
    #[allow(clippy::type_complexity)] // une ligne de file : colonnes lues telles quelles, sans type métier à nommer
    let mut lot: Vec<(Uuid, Uuid, Option<Uuid>, String, String, String, String, i32, Option<Uuid>, String)> =
        sqlx::query_as(
            "SELECT id, etablissement_id, invitation_id, kind, destinataire, sujet, corps, tentatives,
                    accord_demande_id, cle
               FROM ent_inscription_envoi
              WHERE statut = 'a_envoyer' AND prochain_essai <= now()
                AND ($2::uuid[] IS NULL OR etablissement_id = ANY($2))
                AND (invitation_id IS NULL OR EXISTS (
                      SELECT 1 FROM ent_inscription_invitation i
                       WHERE i.id = ent_inscription_envoi.invitation_id
                         AND i.etablissement_id = ent_inscription_envoi.etablissement_id
                         AND i.statut IN ('a_envoyer', 'non_envoyee', 'envoyee')
                         AND i.expire_le > now()))
              ORDER BY prochain_essai, created_at LIMIT $1
              FOR UPDATE SKIP LOCKED",
        )
        .bind(limite)
        .bind(seulement)
        .fetch_all(&mut *tx)
        .await?;
    // Une demande d'accord annulée, répondue ou expirée ne part plus (ni son code). `ent_inscription_accord_demande`
    // est sous RLS : la vérification se fait sous le contexte de l'établissement de chaque ligne (audit 2026-12-11,
    // P2-5 : une jointure sans contexte ne rendrait plus rien en RLS stricte, et plus aucun lien d'accord ne partirait).
    // Les lignes périmées ne bloquent pas la tête de file : elles sont repoussées d'un mois (statut inchangé).
    let mut perimes: Vec<(Uuid, Uuid)> = Vec::new();
    let mut gardes = Vec::with_capacity(lot.len());
    for l in lot.drain(..) {
        let Some(dm) = l.8 else {
            gardes.push(l);
            continue;
        };
        let mut ctx = crate::tenant_tx::TenantTx::begin(pool, l.1).await?;
        let (vivante,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_inscription_accord_demande
                             WHERE id = $1 AND etablissement_id = $2 AND etat = 'envoyee' AND expire_le > now())",
        )
        .bind(dm)
        .bind(l.1)
        .fetch_one(&mut *ctx)
        .await?;
        if vivante {
            gardes.push(l);
        } else {
            perimes.push((l.0, l.1));
        }
    }
    lot = gardes;
    if !perimes.is_empty() {
        let ids: Vec<Uuid> = perimes.iter().map(|p| p.0).collect();
        let etabs: Vec<Uuid> = perimes.iter().map(|p| p.1).collect();
        sqlx::query(
            "UPDATE ent_inscription_envoi e SET prochain_essai = now() + interval '30 days'
               FROM unnest($1::uuid[], $2::uuid[]) AS r(id, etablissement_id)
              WHERE e.id = r.id AND e.etablissement_id = r.etablissement_id",
        )
        .bind(&ids)
        .bind(&etabs)
        .execute(&mut *tx)
        .await?;
    }
    if !lot.is_empty() {
        let ids: Vec<Uuid> = lot.iter().map(|l| l.0).collect();
        let etabs: Vec<Uuid> = lot.iter().map(|l| l.1).collect();
        sqlx::query(
            "UPDATE ent_inscription_envoi e SET prochain_essai = now() + interval '10 minutes'
               FROM unnest($1::uuid[], $2::uuid[]) AS r(id, etablissement_id)
              WHERE e.id = r.id AND e.etablissement_id = r.etablissement_id",
        )
        .bind(&ids)
        .bind(&etabs)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    let mut traites = 0;
    for (id, etab, invitation_id, kind, to, sujet, corps, tentatives, accord_demande, cle) in lot {
        let corps = match (kind.as_str(), invitation_id) {
            (_, None) if cle.starts_with("accord:") => match accord_demande {
                Some(dm) => crate::inscriptions_accords::jeton_accord(dm).map(|j| {
                    corps.replace(
                        "{LIEN}",
                        &format!("{}/web/accord?d={dm}&t={j}", base_publique().trim_end_matches('/')),
                    )
                }),
                None => Err("demande d'accord absente".to_string()),
            },
            (_, None) if cle.starts_with("accord-code:") => match accord_demande {
                Some(dm) => {
                    // Le code de l'envoi en cours : celui du compteur de la demande (jamais stocké).
                    let compteur: Result<i16, String> = match crate::tenant_tx::TenantTx::begin(pool, etab).await {
                        Ok(mut tx) => sqlx::query_scalar(
                            "SELECT code_compteur FROM ent_inscription_accord_demande
                              WHERE id = $1 AND etablissement_id = $2",
                        )
                        .bind(dm)
                        .bind(etab)
                        .fetch_one(&mut *tx)
                        .await
                        .map_err(|e| e.to_string()),
                        Err(e) => Err(e.to_string()),
                    };
                    compteur
                        .and_then(|c| crate::inscriptions_accords::code_accord(dm, c))
                        .map(|code| corps.replace("{CODE}", &code))
                }
                None => Err("demande d'accord absente".to_string()),
            },
            ("invitation", Some(inv)) => jeton_invitation(inv).map(|j| {
                corps.replace(
                    "{LIEN}",
                    &format!(
                        "{}/web/invitation?jeton={j}",
                        base_publique().trim_end_matches('/')
                    ),
                )
            }),
            (_, None) if cle.starts_with("transmission:") => cle
                .trim_start_matches("transmission:")
                .parse::<Uuid>()
                .map_err(|e| e.to_string())
                .and_then(|a| {
                    crate::departs_transmission::jeton_transmission(a).map(|j| {
                        corps.replace(
                            "{LIEN}",
                            &format!(
                                "{}/web/dossier-transmis?d={a}&t={j}&etab={etab}",
                                base_publique().trim_end_matches('/')
                            ),
                        )
                    })
                }),
            (_, None) if cle.starts_with("avis-externe:") => cle
                .trim_start_matches("avis-externe:")
                .parse::<Uuid>()
                .map_err(|e| e.to_string())
                .and_then(|a| {
                    crate::inscriptions_avis_externe::jeton_avis_externe(a).map(|j| {
                        corps.replace(
                            "{LIEN}",
                            &format!(
                                "{}/web/avis-externe?d={a}&t={j}&etab={etab}",
                                base_publique().trim_end_matches('/')
                            ),
                        )
                    })
                }),
            _ => Ok(corps),
        };
        // Un jeton non dérivable (secret absent) compte comme un échec : tentative et délai
        // avancent, la ligne ne bloque pas la tête de file.
        let res = match corps {
            Ok(corps) => envoi.envoyer(&to, sujet, corps).await,
            Err(e) => Err(format!("jeton d'invitation non dérivable : {e}")),
        };
        // Marquage du résultat de CE message, dans sa propre transaction.
        let mut tx = pool.begin().await?;
        match res {
            Ok(()) => {
                sqlx::query(
                    "UPDATE ent_inscription_envoi SET statut = 'envoye', envoye_le = now(),
                            tentatives = tentatives + 1, derniere_erreur = NULL
                      WHERE id = $1 AND etablissement_id = $2",
                )
                .bind(id)
                .bind(etab)
                .execute(&mut *tx)
                .await?;
                if let Some(inv) = invitation_id {
                    sqlx::query(
                        "UPDATE ent_inscription_invitation SET statut = 'envoyee'
                          WHERE id = $1 AND etablissement_id = $2 AND statut IN ('a_envoyer', 'non_envoyee')",
                    )
                    .bind(inv)
                    .bind(etab)
                    .execute(&mut *tx)
                    .await?;
                }
            }
            Err(e) => {
                let n = tentatives + 1;
                let definitif = n >= ENVOI_ESSAIS_MAX;
                tracing::warn!(envoi = %id, tentative = n, "envoi inscription en échec : {e}");
                sqlx::query(
                    "UPDATE ent_inscription_envoi
                        SET tentatives = $2, derniere_erreur = left($3, 500),
                            statut = CASE WHEN $4 THEN 'echec' ELSE statut END,
                            prochain_essai = now() + make_interval(mins => $5::int)
                      WHERE id = $1 AND etablissement_id = $6",
                )
                .bind(id)
                .bind(n)
                .bind(&e)
                .bind(definitif)
                .bind(1_i32 << n.min(8))
                .bind(etab)
                .execute(&mut *tx)
                .await?;
                if definitif {
                    if let Some(inv) = invitation_id {
                        sqlx::query(
                            "UPDATE ent_inscription_invitation SET statut = 'non_envoyee'
                              WHERE id = $1 AND etablissement_id = $2 AND statut = 'a_envoyer'",
                        )
                        .bind(inv)
                        .bind(etab)
                        .execute(&mut *tx)
                        .await?;
                    }
                }
            }
        }
        tx.commit().await?;
        traites += 1;
    }
    Ok(traites)
}

pub(crate) fn base_publique() -> String {
    std::env::var("ENT_PUBLIC_BASE_URL")
        .ok()
        .filter(|v| !v.trim().is_empty())
        .unwrap_or_else(|| "http://localhost:8088".into())
}

// ---------------------------------------------------------------------------
// D1 — affectation dans le référentiel
// ---------------------------------------------------------------------------

struct Affectation;

async fn affecter(tx: &mut PgConnection, evt: &EvenementDistribue) -> Result<(), String> {
    let etab = evt.etablissement_id();
    let p = &evt.event().payload;
    let (Some(eleve_id), Some(classe_id)) = (
        evt.event().eleve_id,
        p.get("classe_id")
            .and_then(|v| v.as_str())
            .and_then(|s| Uuid::parse_str(s).ok()),
    ) else {
        // Pas de classe : cas général avant la rentrée (inscription annuelle prévue seulement) ;
        // la constitution des classes relève du socle 5.
        return Ok(());
    };
    // Arrivée en cours d'année : l'événement ne porte `classe_id` que pour une classe de l'année
    // courante. L'écriture passe par la commande du référentiel, jamais par du SQL ici ; elle est
    // idempotente (rejeu de l'événement sans effet).
    crate::eleve_ports::affecter_arrivee_en_cours_d_annee_tx(tx, etab, eleve_id, classe_id, "saisie")
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

impl Consommateur for Affectation {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_AFFECTATION
    }
    fn types(&self) -> &'static [&'static str] {
        TYPES
    }
    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(affecter(tx, evt))
    }
}

// ---------------------------------------------------------------------------
// I7 — frais et acompte réglés : la condition du dossier se remplit
// ---------------------------------------------------------------------------

struct Paiement;

impl Consommateur for Paiement {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_PAIEMENT
    }
    fn types(&self) -> &'static [&'static str] {
        TYPES_SOLDE
    }
    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(async move {
            crate::inscriptions_frais::facture_soldee_tx(
                tx,
                evt.etablissement_id(),
                evt.event().aggregate_id,
            )
            .await
            .map_err(|e| e.to_string())
        })
    }
}

// ---------------------------------------------------------------------------
// I8 (INS-09) — la décision de passage donne le niveau de la réinscription
// ---------------------------------------------------------------------------

pub const CONSOMMATEUR_PASSAGE: &str = "i8.niveau_apres_conseil";
const TYPES_PASSAGE: &[&str] = &[crate::evaluations::types_eva::CONSEIL_DECISION];

struct PassageDecide;

impl Consommateur for PassageDecide {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_PASSAGE
    }
    fn types(&self) -> &'static [&'static str] {
        TYPES_PASSAGE
    }
    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(async move {
            let decision = evt.event().payload.get("decision_code").and_then(|v| v.as_str());
            let Some(eleve) = evt.event().eleve_id else {
                return Ok(());
            };
            niveau_apres_conseil_tx(tx, evt.etablissement_id(), eleve, decision.unwrap_or_default())
                .await
                .map_err(|e| e.to_string())
        })
    }
}

/// « passage » : le niveau suivant (ordre du référentiel) ; « redoublement » : le même. Les autres décisions
/// (orientation, réserve, aucune) ne disent pas le niveau : rien ne change. Seuls les dossiers de réinscription
/// encore ouverts sont touchés, et la famille voit la ligne dans son suivi.
pub(crate) async fn niveau_apres_conseil_tx(
    tx: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    decision: &str,
) -> Result<(), crate::service::EntDbError> {
    if decision != "passage" && decision != "redoublement" {
        return Ok(());
    }
    let actuel: Option<(String, i16)> = sqlx::query_as(
        "SELECT n.code, n.ordre FROM ent_eleve_inscription i
           JOIN ent_niveau n ON n.etablissement_id = i.etablissement_id AND n.id = i.niveau_id
           JOIN ent_annee_scolaire a ON a.etablissement_id = i.etablissement_id AND a.id = i.annee_id
          WHERE i.etablissement_id = $1 AND i.eleve_id = $2 AND i.etat <> 'annulee' AND a.date_debut <= ent_aujourdhui_etab($1)
          ORDER BY a.date_debut DESC, i.cree_le DESC LIMIT 1",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_optional(&mut *tx)
    .await
    .map_err(crate::inscriptions::db)?;
    let Some((code, ordre)) = actuel else {
        return Ok(());
    };
    let cible = if decision == "redoublement" {
        Some(code)
    } else {
        sqlx::query_scalar(
            "SELECT code FROM ent_niveau WHERE etablissement_id = $1 AND actif AND ordre > $2
              ORDER BY ordre, code LIMIT 1",
        )
        .bind(etab)
        .bind(ordre)
        .fetch_optional(&mut *tx)
        .await
        .map_err(crate::inscriptions::db)?
    };
    let Some(cible) = cible else { return Ok(()) };
    let dossiers: Vec<Uuid> = sqlx::query_scalar(
        "UPDATE ent_inscription_dossier SET niveau_demande = $3, updated_at = now()
          WHERE etablissement_id = $1 AND eleve_id = $2 AND nature = 'reinscription'
            AND etat IN ('a_confirmer', 'confirmee', 'en_attente_passage')
            AND niveau_demande IS DISTINCT FROM $3
          RETURNING id",
    )
    .bind(etab)
    .bind(eleve)
    .bind(&cible)
    .fetch_all(&mut *tx)
    .await
    .map_err(crate::inscriptions::db)?;
    for dossier in dossiers {
        crate::inscriptions::suivi_tx(
            tx,
            etab,
            dossier,
            "commentaire",
            None,
            Some(&format!("Niveau pour la rentrée prochaine : {cible} (conseil de classe)")),
            true,
            None,
        )
        .await?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// D2 — invitations des responsables (second parent compris)
// ---------------------------------------------------------------------------

struct Invitations;

async fn inviter(tx: &mut PgConnection, evt: &EvenementDistribue) -> Result<(), String> {
    let etab = evt.etablissement_id();
    let Some(dossier_id) = dossier_de(evt) else {
        return Ok(());
    };
    // Responsables à inviter : personne sans compte (création / rattachement), ou lien en
    // attente vers une personne qui a déjà un compte (confirmation : le message va à
    // l'adresse du COMPTE, jamais à celle saisie dans le dossier).
    let cibles: Vec<(Uuid, Uuid, String, String, String, i16, bool)> = sqlx::query_as(
        "SELECT r.id, r.personne_id, COALESCE(u.email, p.email, r.email), d.eleve_prenom, d.eleve_nom, r.rang,
                (la.id IS NOT NULL) AS confirmation
           FROM ent_inscription_responsable r
           JOIN ent_inscription_dossier d ON d.id = r.dossier_id AND d.etablissement_id = r.etablissement_id
           JOIN ent_personne p ON p.id = r.personne_id AND p.etablissement_id = r.etablissement_id
           LEFT JOIN ent_user u ON u.id = p.user_id
           LEFT JOIN ent_lien_attente la
                  ON la.etablissement_id = r.etablissement_id AND la.source = 'inscription'
                 AND la.source_ref = r.id AND la.statut = 'en_attente'
          WHERE r.etablissement_id = $1 AND r.dossier_id = $2 AND d.statut = 'validee'
            AND ((r.email IS NOT NULL AND p.user_id IS NULL) OR la.id IS NOT NULL)
            -- A0-c : AUCUNE invitation ni demande d'accord vers une personne « ne pas solliciter »
            -- (déclarée sur le dossier ou posée sur la fiche) : l'invitation révélerait l'élève
            -- et l'établissement à la personne dont la famille est protégée.
            AND NOT r.ne_pas_solliciter
            AND NOT EXISTS (SELECT 1 FROM ent_personne_reserve nps
                             WHERE nps.etablissement_id = r.etablissement_id
                               AND nps.personne_id = r.personne_id AND nps.ne_pas_solliciter)
          ORDER BY r.rang",
    )
    .bind(etab)
    .bind(dossier_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(sql)?;
    let validite =
        crate::structure_etab::structure::entier(&mut *tx, etab, "inscriptions.invitation_jours")
            .await
            .map_err(|e| e.to_string())?;
    for (resp_id, personne_id, email, prenom, nom, rang, confirmation) in cibles {
        let id = Uuid::new_v4();
        let hashed = hash_token(&jeton_invitation(id)?);
        let ins = sqlx::query(
            "INSERT INTO ent_inscription_invitation
                (id, etablissement_id, dossier_id, responsable_id, personne_id, email, jeton_hash,
                 statut, expire_le, source_event_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,'a_envoyer',$8,$9)
             ON CONFLICT (dossier_id, responsable_id) DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(dossier_id)
        .bind(resp_id)
        .bind(personne_id)
        .bind(&email)
        .bind(&hashed)
        .bind(Utc::now() + Duration::days(validite))
        .bind(evt.event().id)
        .execute(&mut *tx)
        .await
        .map_err(sql)?;
        if ins.rows_affected() == 0 {
            continue; // déjà invité (rejeu) : aucun nouveau message
        }
        let qui = if rang == 1 { "votre" } else { "le" };
        let corps = if confirmation {
            format!(
                "Bonjour,\n\nL'établissement a enregistré l'inscription de {prenom} {nom} et vous indique comme \
responsable. Aucun accès n'est ouvert tant que vous n'avez pas confirmé. Si vous êtes bien responsable de cet \
enfant, confirmez ici :\n{{LIEN}}\n\nSi ce n'est pas le cas, ignorez ce message ou refusez depuis la même page.\n\
Ce lien est personnel et valable {} jours.\n",
                validite
            )
        } else {
            format!(
                "Bonjour,\n\nL'inscription de {prenom} {nom} est validée. Vous êtes invité(e) à confirmer \
{qui} adresse et à créer votre compte (ou à rattacher votre compte existant) :\n{{LIEN}}\n\n\
Ce lien est personnel et valable {} jours.\n",
                validite
            )
        };
        sqlx::query(
            "INSERT INTO ent_inscription_envoi
                (id, etablissement_id, dossier_id, invitation_id, cle, kind, destinataire, sujet, corps)
             VALUES ($1,$2,$3,$4,$5,'invitation',$6,$7,$8)
             ON CONFLICT (etablissement_id, cle) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(dossier_id)
        .bind(id)
        .bind(format!("invitation:{id}"))
        .bind(&email)
        .bind(if confirmation {
            "Confirmez votre lien avec un élève"
        } else {
            "Invitation à l'espace famille de l'établissement"
        })
        .bind(corps)
        .execute(&mut *tx)
        .await
        .map_err(sql)?;
    }
    Ok(())
}

impl Consommateur for Invitations {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_INVITATIONS
    }
    fn types(&self) -> &'static [&'static str] {
        TYPES
    }
    fn rejouable(&self) -> bool {
        false
    }
    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(inviter(tx, evt))
    }
}

// ---------------------------------------------------------------------------
// D8 — message d'accueil
// ---------------------------------------------------------------------------

struct Accueil;

async fn accueillir(tx: &mut PgConnection, evt: &EvenementDistribue) -> Result<(), String> {
    let etab = evt.etablissement_id();
    let (Some(dossier_id), Some(eleve_id)) = (dossier_de(evt), evt.event().eleve_id) else {
        return Ok(());
    };
    let d: Option<(String, String, String, Option<String>)> = sqlx::query_as(
        "SELECT d.nature, d.eleve_prenom, c.annee_cible, d.deposant_email
           FROM ent_inscription_dossier d
           JOIN ent_inscription_campagne c ON c.id = d.campagne_id AND c.etablissement_id = d.etablissement_id
          WHERE d.etablissement_id = $1 AND d.id = $2 AND d.statut = 'validee' AND d.eleve_id = $3",
    )
    .bind(etab)
    .bind(dossier_id)
    .bind(eleve_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(sql)?;
    let Some((nature, prenom, annee, deposant)) = d else {
        return Ok(());
    };
    let (kind, titre, corps) = if nature == "reinscription" {
        (
            "reinscription_validee",
            format!("Réinscription de {prenom} validée"),
            format!("La réinscription de {prenom} pour l'année {annee} est validée."),
        )
    } else {
        (
            "inscription_validee",
            format!("Bienvenue à {prenom}"),
            format!(
                "L'inscription de {prenom} pour l'année {annee} est validée. Bienvenue dans l'établissement ! \
Les informations de rentrée vous seront communiquées dans votre espace."
            ),
        )
    };
    let cle = if nature == "reinscription" {
        "inscriptions.message_reinscription"
    } else {
        "inscriptions.message_bienvenue"
    };
    if !crate::structure_etab::structure::booleen(&mut *tx, etab, cle)
        .await
        .map_err(|e| e.to_string())?
    {
        return Ok(());
    }
    // Responsables déjà titulaires d'un compte (lien actif, profil parent).
    let destinataires: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT DISTINCT l.user_id FROM ent_eleve_lien_famille l
           JOIN ent_membership m ON m.user_id = l.user_id AND m.etablissement_id = l.etablissement_id
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND m.role = 'parent'",
    )
    .bind(etab)
    .bind(eleve_id)
    .fetch_all(&mut *tx)
    .await
    .map_err(sql)?;
    for (user_id,) in destinataires {
        sqlx::query(
            "INSERT INTO ent_notification (id, etablissement_id, destinataire_user_id, eleve_id, kind, titre,
                                           corps, source_event_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)
             ON CONFLICT (source_event_id, destinataire_user_id, kind) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(user_id)
        .bind(eleve_id)
        .bind(kind)
        .bind(&titre)
        .bind(&corps)
        .bind(evt.event().id)
        .execute(&mut *tx)
        .await
        .map_err(sql)?;
    }
    if let Some(to) = deposant {
        sqlx::query(
            "INSERT INTO ent_inscription_envoi
                (id, etablissement_id, dossier_id, cle, kind, destinataire, sujet, corps)
             VALUES ($1,$2,$3,$4,'accueil',$5,$6,$7)
             ON CONFLICT (etablissement_id, cle) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(dossier_id)
        .bind(format!("accueil:{}", evt.event().id))
        .bind(&to)
        .bind(&titre)
        .bind(format!("Bonjour,\n\n{corps}\n"))
        .execute(&mut *tx)
        .await
        .map_err(sql)?;
    }
    Ok(())
}

impl Consommateur for Accueil {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_ACCUEIL
    }
    fn types(&self) -> &'static [&'static str] {
        TYPES
    }
    fn rejouable(&self) -> bool {
        false
    }
    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(accueillir(tx, evt))
    }
}

// ---------------------------------------------------------------------------
// D9 — fiche de rentrée (INS-38)
// ---------------------------------------------------------------------------

struct FicheRentree;

/// L'élève validé rejoint la campagne de fiche de rentrée ouverte de l'année cible de son dossier (rejouable :
/// fiches, sections et enfants sont insérés sans doublon). Aucune campagne ouverte : rien à faire, l'élève sera pris
/// à l'ouverture de la campagne.
async fn ouvrir_fiche_rentree(tx: &mut PgConnection, evt: &EvenementDistribue) -> Result<(), String> {
    let etab = evt.etablissement_id();
    let (Some(dossier_id), Some(eleve_id)) = (dossier_de(evt), evt.event().eleve_id) else {
        return Ok(());
    };
    let annee: Option<String> = sqlx::query_scalar(
        "SELECT c.annee_cible FROM ent_inscription_dossier d
           JOIN ent_inscription_campagne c ON c.id = d.campagne_id AND c.etablissement_id = d.etablissement_id
          WHERE d.etablissement_id = $1 AND d.id = $2 AND d.statut = 'validee'",
    )
    .bind(etab)
    .bind(dossier_id)
    .fetch_optional(&mut *tx)
    .await
    .map_err(sql)?;
    let Some(annee) = annee else {
        return Ok(());
    };
    crate::fiche_rentree::rejoindre_campagne_ouverte_tx(tx, etab, eleve_id, &annee, Utc::now())
        .await
        .map(|_| ())
        .map_err(|e| e.to_string())
}

impl Consommateur for FicheRentree {
    fn nom(&self) -> &'static str {
        CONSOMMATEUR_FICHE_RENTREE
    }
    fn types(&self) -> &'static [&'static str] {
        TYPES
    }
    fn traiter<'a>(
        &'a self,
        tx: &'a mut PgConnection,
        evt: &'a EvenementDistribue,
    ) -> FutureTraitement<'a> {
        Box::pin(ouvrir_fiche_rentree(tx, evt))
    }
}
