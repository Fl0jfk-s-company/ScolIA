#![allow(clippy::too_many_arguments, clippy::type_complexity)]
//! Socle 10 (emploi du temps), lot T13 — **demandes des professeurs** (`docs/socles/10_EMPLOI_DU_TEMPS.md` §13, EDT-180 à
//! EDT-185, CL-59, S-80, Q-EDT13).
//!
//! | Action | Fonction | Droit |
//! |---|---|---|
//! | 180 demander un déplacement | [`PgEnt::edt_demande_deposer`] (`deplacement`) | `edt.demande_faire` |
//! | 181 proposer un échange à un collègue ; le collègue répond | [`PgEnt::edt_demande_deposer`] (`echange`), [`PgEnt::edt_demande_repondre_echange`] | `edt.demande_faire` |
//! | 182 demander une salle | [`PgEnt::edt_demande_deposer`] (`salle`) | `edt.demande_faire` |
//! | 183 demander un rattrapage | [`PgEnt::edt_demande_deposer`] (`rattrapage`) | `edt.demande_faire` |
//! | 184 traiter (accepter, refuser avec motif) | [`PgEnt::edt_demande_traiter`], [`PgEnt::edt_demandes_lister`] | `edt.demande_traiter` |
//! | 185 voir l'état de ses demandes, retirer une demande | [`PgEnt::edt_demandes_mes`], [`PgEnt::edt_demande_annuler`] | `edt.demande_faire` |
//! | S-80 interrupteur de l'auto-acceptation | [`PgEnt::edt_demande_reglage_lire`], [`PgEnt::edt_demande_reglage_ecrire`] | `edt.demande_traiter` (lire), `edt.demande_reglage` (écrire) |
//!
//! **Un professeur demande, il ne modifie pas.** Il ne peut demander que pour SES séances à venir ; une demande refusée,
//! annulée ou refusée par le collègue (CL-59) ne change rien à l'emploi du temps. L'acceptation applique la modification par
//! le même chemin que la saisie directe ([`PgEnt::edt_modifier_seance`]) : mêmes contrôles (§9.3), journal du réel avec
//! l'origine `demande`, idempotence par une clé dérivée de la demande ; le forçage d'un conflit dur est impossible. Si un
//! conflit dur subsiste, la demande reste en attente et l'adjoint reçoit les conflits. La demande est verrouillée et la
//! modification validée **dans la même transaction** que la décision : jamais l'une sans l'autre.
//! **Auto-acceptation (S-80, Q-EDT13)** : un seul interrupteur par établissement (par défaut oui) : une demande de **salle** sans
//! aucun conflit ni avertissement est acceptée et appliquée à l'instant (`auto = true`). Les déplacements, rattrapages et
//! échanges restent soumis à l'adjoint.
//! **Échange** : le collègue accepte ou refuse d'abord, puis l'adjoint décide. Son accord applique les deux mouvements **dans la
//! même transaction** : chaque séance prend le créneau de l'autre (chaque professeur garde son cours et sa salle). Les
//! contrôles de la première ignorent la seconde, qui va se libérer. Un seul conflit sur l'un des deux mouvements et rien n'est
//! appliqué : la demande reste à l'adjoint.
//! **Rien ne se supprime** : une demande reste en base, ses transitions sont dans `ent_edt_demande_journal` (ajout seul, sans texte libre).

use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use domain_eleve::horloge::jour_paris;
use ent_auth::Action;
use ent_events::AggregateKind;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::FromRow;
use uuid::Uuid;

use crate::edt_modif::{ChangementSeance, CmdModifierSeance, ConflitModif};
use crate::ref_commun::{conflit, db, introuvable, invalide, publier_agg, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

pub const EVT_DEMANDE_DEPOSEE: &str = "edt.demande_deposee";
pub const EVT_DEMANDE_DECIDEE: &str = "edt.demande_decidee";
pub const EVT_ECHANGE_ACCEPTE: &str = "edt.echange_accepte";

pub const NATURES_DEMANDE: [&str; 4] = ["deplacement", "echange", "salle", "rattrapage"];

const COLS: &str = "id, etablissement_id, nature, demandeur_user_id, seance_id, nouveau_jour, heure_debut, heure_fin, lieu_id,
        collegue_user_id, collegue_seance_id, collegue_accepte, collegue_repond_le, raison, etat, decide_par, decide_le,
        decision_motif, auto, modification_id, cree_le";

/// Ce qu'il faut savoir pour décider ou répondre, en clair : qui demande, quelle séance, quelle séance du collègue, quelle salle.
/// Calculé pour les deux listes seulement (l'adjoint ne décide jamais à l'aveugle) ; `d` désigne la demande.
const PRECISIONS: &str = "array_remove(ARRAY[
        (SELECT 'Demandé par ' || u.display_name FROM ent_user u WHERE u.id = d.demandeur_user_id),
        (SELECT 'Séance : ' || s.matiere_libelle || ', ' || s.classe || ', le ' || to_char(s.jour, 'DD/MM/YYYY') || ' de '
                || to_char(s.heure_debut, 'HH24:MI') || ' à ' || to_char(s.heure_fin, 'HH24:MI')
           FROM ent_edt_seance s WHERE s.etablissement_id = d.etablissement_id AND s.id = d.seance_id),
        (SELECT 'Séance de ' || coalesce(u.display_name, 'votre collègue') || ' : ' || s.matiere_libelle || ', ' || s.classe || ', le '
                || to_char(s.jour, 'DD/MM/YYYY') || ' de ' || to_char(s.heure_debut, 'HH24:MI') || ' à ' || to_char(s.heure_fin, 'HH24:MI')
           FROM ent_edt_seance s LEFT JOIN ent_user u ON u.id = d.collegue_user_id
          WHERE s.etablissement_id = d.etablissement_id AND s.id = d.collegue_seance_id),
        (SELECT 'Salle demandée : ' || l.libelle FROM ent_salle l WHERE l.etablissement_id = d.etablissement_id AND l.id = d.lieu_id)
      ], NULL) AS precisions";

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, PartialEq, Eq)]
pub struct Demande {
    pub id: Uuid,
    pub etablissement_id: Uuid,
    pub nature: String,
    pub demandeur_user_id: Uuid,
    pub seance_id: Uuid,
    pub nouveau_jour: Option<NaiveDate>,
    pub heure_debut: Option<NaiveTime>,
    pub heure_fin: Option<NaiveTime>,
    pub lieu_id: Option<Uuid>,
    pub collegue_user_id: Option<Uuid>,
    pub collegue_seance_id: Option<Uuid>,
    pub collegue_accepte: Option<bool>,
    pub collegue_repond_le: Option<DateTime<Utc>>,
    pub raison: Option<String>,
    pub etat: String,
    pub decide_par: Option<Uuid>,
    pub decide_le: Option<DateTime<Utc>>,
    pub decision_motif: Option<String>,
    pub auto: bool,
    pub modification_id: Option<Uuid>,
    pub cree_le: DateTime<Utc>,
    /// Lignes en clair (listes seulement ; vide ailleurs) : voir [`PRECISIONS`].
    #[sqlx(default)]
    #[serde(default)]
    pub precisions: Vec<String>,
}

/// Avis interne (et e-mail / push selon les préférences) sur une demande ; une fois par demande et par étape.
async fn prevenir(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    demande: Uuid,
    etape: &str,
    titre: &str,
    corps: &str,
    comptes: &[Uuid],
) -> Result<(), EntDbError> {
    let avis = crate::notif_modules::Avis {
        etablissement_id: etab,
        kind: "edt.demande",
        titre,
        corps,
        eleve_id: None,
        objet_id: demande,
        cle: format!("edt-demande:{demande}:{etape}"),
    };
    crate::notif_modules::notifier_comptes(conn, &avis, comptes).await?;
    Ok(())
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CmdDemande {
    pub nature: String,
    /// Séance du professeur (pour un rattrapage : la séance à rattraper).
    pub seance_id: Uuid,
    #[serde(default)]
    pub nouveau_jour: Option<NaiveDate>,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
    #[serde(default)]
    pub lieu_id: Option<Uuid>,
    /// Échange : la séance du collègue (son professeur est lu sur la séance).
    #[serde(default)]
    pub collegue_seance_id: Option<Uuid>,
    #[serde(default)]
    pub raison: Option<String>,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct CmdDecision {
    pub accepte: bool,
    /// Obligatoire pour un refus.
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResultatDemande {
    pub demande: Demande,
    /// La modification a été écrite dans le réel (acceptation directe ou auto-acceptation).
    pub appliquee: bool,
    /// Conflits qui ont empêché l'application (la demande reste en attente de l'adjoint).
    pub conflits: Vec<ConflitModif>,
}

#[derive(Debug, FromRow)]
struct SeanceDem {
    prof_user_id: Uuid,
    jour: NaiveDate,
    heure_debut: NaiveTime,
    heure_fin: NaiveTime,
    etat: String,
    cours_id: Option<Uuid>,
}

fn texte(t: Option<&str>, max: usize) -> Result<Option<String>, EntDbError> {
    match t.map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) if s.chars().count() <= max => Ok(Some(s.to_string())),
        Some(_) => Err(invalide()),
    }
}

async fn seance(
    tx: &mut sqlx::PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<SeanceDem, EntDbError> {
    sqlx::query_as("SELECT prof_user_id, jour, heure_debut, heure_fin, etat, cours_id FROM ent_edt_seance WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

async fn journal(
    tx: &mut sqlx::PgConnection,
    etab: Uuid,
    demande: Uuid,
    evenement: &str,
    par: Uuid,
) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO ent_edt_demande_journal (id, etablissement_id, demande_id, evenement, par) VALUES ($1,$2,$3,$4,$5)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(demande)
        .bind(evenement)
        .bind(par)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    Ok(())
}

async fn charger(
    tx: &mut sqlx::PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<Demande, EntDbError> {
    let sql = format!(
        "SELECT {COLS} FROM ent_edt_demande WHERE etablissement_id = $1 AND id = $2{}",
        if verrou { " FOR UPDATE" } else { "" }
    );
    sqlx::query_as(&sql)
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

/// Le changement de séance que la demande demande, ou `None` pour un échange (deux mouvements : voir `appliquer_echange`).
fn changement(d: &Demande, cours_id: Option<Uuid>) -> Result<Option<ChangementSeance>, EntDbError> {
    Ok(match d.nature.as_str() {
        "deplacement" => Some(ChangementSeance::Deplacement {
            nouveau_jour: d.nouveau_jour.ok_or_else(invalide)?,
            heure_debut: d.heure_debut.ok_or_else(invalide)?,
            heure_fin: d.heure_fin.ok_or_else(invalide)?,
            lieu_id: d.lieu_id,
        }),
        "salle" => Some(ChangementSeance::ChangementLieu {
            lieu_id: d.lieu_id.ok_or_else(invalide)?,
        }),
        "rattrapage" => Some(ChangementSeance::Ajout {
            cours_id: cours_id.ok_or_else(invalide)?,
            jour: d.nouveau_jour.ok_or_else(invalide)?,
            heure_debut: d.heure_debut.ok_or_else(invalide)?,
            heure_fin: d.heure_fin.ok_or_else(invalide)?,
            lieu_id: d.lieu_id,
        }),
        _ => None,
    })
}

fn commande(d: &Demande, ch: ChangementSeance, apercu: bool) -> CmdModifierSeance {
    CmdModifierSeance {
        seance_id: (d.nature != "rattrapage").then_some(d.seance_id),
        changement: ch,
        motif_public_code: "autre".to_string(),
        motif_public: None,
        motif_interne: None,
        origine: None,
        origine_ref: None,
        cle: Some(format!("demande-{}", d.id)),
        forcer: None,
        apercu,
    }
}

/// Ce qu'il faut faire pour mettre une séance à la place d'une autre : dans la journée elle change d'heures, sinon de jour.
fn mouvement(de: &SeanceDem, vers: &SeanceDem) -> ChangementSeance {
    if de.jour == vers.jour {
        ChangementSeance::ChangementHoraire {
            heure_debut: vers.heure_debut,
            heure_fin: vers.heure_fin,
        }
    } else {
        ChangementSeance::Deplacement {
            nouveau_jour: vers.jour,
            heure_debut: vers.heure_debut,
            heure_fin: vers.heure_fin,
            lieu_id: None,
        }
    }
}

/// Résultat d'un échange : la modification de la séance du demandeur, les événements, ou les conflits qui l'empêchent.
enum Echange {
    Fait(Option<Uuid>, Vec<ent_events::MetierEvent>),
    Bloque(Vec<ConflitModif>),
}

impl PgEnt {
    /// Les deux mouvements d'un échange, dans la transaction de l'appelant (qui l'abandonne si l'échange est bloqué).
    async fn appliquer_echange(
        &self,
        tx: &mut TenantTx<'_>,
        a: &Acteur<'_>,
        d: &Demande,
    ) -> Result<Echange, EntDbError> {
        let e = a.etablissement_id;
        let autre = d.collegue_seance_id.ok_or_else(invalide)?;
        let mienne = seance(tx, e, d.seance_id).await?;
        let sienne = seance(tx, e, autre).await?;
        // L'emploi du temps a pu changer depuis le dépôt : chacun doit toujours tenir la séance qu'il cède.
        if mienne.prof_user_id != d.demandeur_user_id
            || Some(sienne.prof_user_id) != d.collegue_user_id
        {
            return Err(conflit());
        }
        let mut evs = Vec::new();
        let mut modification = None;
        let mouvements = [
            (
                d.seance_id,
                mouvement(&mienne, &sienne),
                vec![autre],
                format!("demande-{}", d.id),
            ),
            (
                autre,
                mouvement(&sienne, &mienne),
                Vec::new(),
                format!("demande-{}-retour", d.id),
            ),
        ];
        for (seance_id, ch, ignorees, cle) in mouvements {
            let cmd = CmdModifierSeance {
                seance_id: Some(seance_id),
                cle: Some(cle),
                ..commande(d, ch, false)
            };
            let (r, ev) = self
                .edt_modifier_seance_demande(tx, a, &cmd, d.id, &ignorees)
                .await?;
            if !r.applique {
                return Ok(Echange::Bloque(r.conflits));
            }
            modification = modification.or(r.modification_id);
            evs.extend(ev);
        }
        Ok(Echange::Fait(modification, evs))
    }

    /// EDT-180 à EDT-183 : dépose une demande pour une de SES séances à venir. Une demande de salle sans conflit est acceptée
    /// seule si l'interrupteur de l'établissement le permet (S-80).
    pub async fn edt_demande_deposer(
        &self,
        a: &Acteur<'_>,
        cmd: &CmdDemande,
    ) -> Result<ResultatDemande, EntDbError> {
        self.exiger_edt(a, Action::EdtDemandeFaire).await?;
        let e = a.etablissement_id;
        if !NATURES_DEMANDE.contains(&cmd.nature.as_str()) {
            return Err(invalide());
        }
        let raison = texte(cmd.raison.as_deref(), 300)?;
        let forme_ok = match cmd.nature.as_str() {
            "deplacement" | "rattrapage" => {
                cmd.nouveau_jour.is_some()
                    && cmd.heure_debut.is_some()
                    && cmd
                        .heure_fin
                        .zip(cmd.heure_debut)
                        .is_some_and(|(f, d)| f > d)
                    && cmd.collegue_seance_id.is_none()
            }
            "salle" => {
                cmd.lieu_id.is_some()
                    && cmd.nouveau_jour.is_none()
                    && cmd.collegue_seance_id.is_none()
            }
            _ => {
                cmd.collegue_seance_id.is_some()
                    && cmd.nouveau_jour.is_none()
                    && cmd.lieu_id.is_none()
            }
        };
        if !forme_ok {
            return Err(invalide());
        }
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let s = seance(&mut tx, e, cmd.seance_id).await?;
        // Ce n'est pas sa séance : 404 (l'existence de la séance d'un collègue n'est pas révélée).
        if s.prof_user_id != a.user_id {
            return Err(introuvable());
        }
        let aujourdhui = jour_paris();
        let rattrape = cmd.nature == "rattrapage";
        // Une séance passée ne se déplace ni ne s'échange ; un rattrapage porte au contraire sur une séance annulée ou passée.
        if !rattrape
            && (s.jour < aujourdhui
                || !matches!(
                    s.etat.as_str(),
                    "prevue" | "modifiee" | "deplacee" | "ajoutee"
                ))
        {
            return Err(conflit());
        }
        if rattrape && s.cours_id.is_none() {
            return Err(invalide());
        }
        if cmd.nouveau_jour.is_some_and(|j| j < aujourdhui) {
            return Err(invalide());
        }
        let collegue = match cmd.collegue_seance_id {
            Some(cs) => {
                let c = seance(&mut tx, e, cs).await?;
                if c.prof_user_id == a.user_id
                    || c.jour < aujourdhui
                    || !matches!(
                        c.etat.as_str(),
                        "prevue" | "modifiee" | "deplacee" | "ajoutee"
                    )
                {
                    return Err(invalide());
                }
                // Le même créneau ne s'échange pas ; au-delà de soixante jours un déplacement n'est plus possible.
                if (c.jour, c.heure_debut, c.heure_fin) == (s.jour, s.heure_debut, s.heure_fin)
                    || (c.jour - s.jour).num_days().abs() > 60
                {
                    return Err(invalide());
                }
                Some(c.prof_user_id)
            }
            None => None,
        };
        let id = Uuid::new_v4();
        let etat = if cmd.nature == "echange" {
            "en_attente_collegue"
        } else {
            "en_attente_adjoint"
        };
        let ins = sqlx::query(
            "INSERT INTO ent_edt_demande (id, etablissement_id, nature, demandeur_user_id, seance_id, nouveau_jour, heure_debut,
                    heure_fin, lieu_id, collegue_user_id, collegue_seance_id, raison, etat)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13)",
        )
        .bind(id)
        .bind(e)
        .bind(&cmd.nature)
        .bind(a.user_id)
        .bind(cmd.seance_id)
        .bind(cmd.nouveau_jour)
        .bind(cmd.heure_debut)
        .bind(cmd.heure_fin)
        .bind(cmd.lieu_id)
        .bind(collegue)
        .bind(cmd.collegue_seance_id)
        .bind(raison)
        .bind(etat)
        .execute(&mut *tx)
        .await;
        if let Err(err) = ins {
            // Une demande vivante existe déjà pour cette séance et cette nature : deux clics = une demande.
            return Err(match &err {
                sqlx::Error::Database(d) if d.is_unique_violation() => conflit(),
                _ => db(err),
            });
        }
        journal(&mut tx, e, id, "deposee", a.user_id).await?;
        let ev = publier_agg(
            &mut tx,
            a,
            AggregateKind::Edt,
            EVT_DEMANDE_DEPOSEE,
            id,
            json!({ "demande_id": id, "nature": cmd.nature, "seance_id": cmd.seance_id, "collegue_user_id": collegue }),
        )
        .await?;
        // Le collègue (échange) ou ceux qui décident sont prévenus, sans nom ni raison.
        match collegue {
            Some(c) => prevenir(&mut tx, e, id, "propose", "Un échange vous est proposé", "Un collègue vous propose d'échanger une séance. Répondez dans vos demandes d'emploi du temps.", &[c]).await?,
            None => {
                let adjoints = self.porteurs_du_droit_conn(&mut tx, e, Action::EdtDemandeTraiter).await?;
                prevenir(&mut tx, e, id, "a_traiter", "Demande d'emploi du temps à traiter", "Un professeur attend votre décision.", &adjoints).await?;
            }
        }
        let auto: bool = sqlx::query_scalar("SELECT coalesce((SELECT salle_auto FROM ent_edt_demande_reglage WHERE etablissement_id = $1), true)")
            .bind(e)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let d = charger(&mut tx, e, id, false).await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        if d.nature == "salle" && auto {
            return self.auto_accepter(a, d, s.cours_id).await;
        }
        Ok(ResultatDemande {
            demande: d,
            appliquee: false,
            conflits: Vec::new(),
        })
    }

    /// Auto-acceptation : seulement si l'aperçu ne montre AUCUN conflit ni avertissement. Sinon la demande reste à l'adjoint.
    async fn auto_accepter(
        &self,
        a: &Acteur<'_>,
        d: Demande,
        cours: Option<Uuid>,
    ) -> Result<ResultatDemande, EntDbError> {
        let Some(ch) = changement(&d, cours)? else {
            return Ok(ResultatDemande {
                demande: d,
                appliquee: false,
                conflits: Vec::new(),
            });
        };
        let e = a.etablissement_id;
        // Demande verrouillée : la modification et l'acceptation sont validées ensemble, ou pas du tout.
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let d = charger(&mut tx, e, d.id, true).await?;
        if d.etat != "en_attente_adjoint" {
            return Ok(ResultatDemande {
                demande: d,
                appliquee: false,
                conflits: Vec::new(),
            });
        }
        let (apercu, _) = self
            .edt_modifier_seance_demande(&mut tx, a, &commande(&d, ch.clone(), true), d.id, &[])
            .await?;
        if !apercu.conflits.is_empty() {
            return Ok(ResultatDemande {
                demande: d,
                appliquee: false,
                conflits: apercu.conflits,
            });
        }
        let (r, mut evs) = self
            .edt_modifier_seance_demande(&mut tx, a, &commande(&d, ch, false), d.id, &[])
            .await?;
        if !r.applique {
            return Ok(ResultatDemande {
                demande: d,
                appliquee: false,
                conflits: r.conflits,
            });
        }
        let sql = format!(
            "UPDATE ent_edt_demande SET etat = 'acceptee', decide_par = $3, decide_le = now(), auto = true, modification_id = $4
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'en_attente_adjoint' RETURNING {COLS}"
        );
        let d2: Demande = sqlx::query_as(&sql)
            .bind(e)
            .bind(d.id)
            .bind(a.user_id)
            .bind(r.modification_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        journal(&mut tx, e, d.id, "acceptee_auto", a.user_id).await?;
        let ev = publier_agg(
            &mut tx,
            a,
            AggregateKind::Edt,
            EVT_DEMANDE_DECIDEE,
            d.id,
            json!({ "demande_id": d.id, "nature": d.nature, "decision": "acceptee", "auto": true }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        evs.push(ev);
        self.diffuser_apres_commit(&evs);
        Ok(ResultatDemande {
            demande: d2,
            appliquee: true,
            conflits: Vec::new(),
        })
    }

    /// EDT-181 : le collègue accepte ou refuse l'échange proposé. Refus : la demande est close, rien ne change (CL-59).
    pub async fn edt_demande_repondre_echange(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        accepte: bool,
    ) -> Result<Demande, EntDbError> {
        self.exiger_edt(a, Action::EdtDemandeFaire).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let d = charger(&mut tx, e, id, true).await?;
        if d.collegue_user_id != Some(a.user_id) {
            return Err(introuvable());
        }
        if d.etat != "en_attente_collegue" {
            return Err(conflit());
        }
        let sql = if accepte {
            format!(
                "UPDATE ent_edt_demande SET collegue_accepte = true, collegue_repond_le = now(), etat = 'en_attente_adjoint'
                  WHERE etablissement_id = $1 AND id = $2 RETURNING {COLS}"
            )
        } else {
            format!(
                "UPDATE ent_edt_demande SET collegue_accepte = false, collegue_repond_le = now(), etat = 'refusee',
                        decide_par = $3, decide_le = now()
                  WHERE etablissement_id = $1 AND id = $2 RETURNING {COLS}"
            )
        };
        let mut q = sqlx::query_as::<_, Demande>(&sql).bind(e).bind(id);
        if !accepte {
            q = q.bind(a.user_id);
        }
        let d2 = q.fetch_one(&mut *tx).await.map_err(db)?;
        journal(
            &mut tx,
            e,
            id,
            if accepte {
                "collegue_accepte"
            } else {
                "collegue_refuse"
            },
            a.user_id,
        )
        .await?;
        if accepte {
            prevenir(
                &mut tx,
                e,
                id,
                "collegue_accepte",
                "Votre échange est accepté par le collègue",
                "Il attend maintenant la décision de l'établissement.",
                &[d2.demandeur_user_id],
            )
            .await?;
            let adjoints = self
                .porteurs_du_droit_conn(&mut tx, e, Action::EdtDemandeTraiter)
                .await?;
            prevenir(
                &mut tx,
                e,
                id,
                "a_traiter",
                "Demande d'emploi du temps à traiter",
                "Un échange accepté par les deux professeurs attend votre décision.",
                &adjoints,
            )
            .await?;
        } else {
            prevenir(
                &mut tx,
                e,
                id,
                "collegue_refuse",
                "Échange refusé",
                "Le collègue a refusé l'échange : rien ne change.",
                &[d2.demandeur_user_id],
            )
            .await?;
        }
        let ev = publier_agg(
            &mut tx,
            a,
            AggregateKind::Edt,
            EVT_DEMANDE_DECIDEE,
            id,
            json!({ "demande_id": id, "nature": "echange", "decision": if accepte { "collegue_accepte" } else { "refusee" } }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(d2)
    }

    /// EDT-185 : le demandeur retire sa demande tant qu'elle n'est pas décidée.
    pub async fn edt_demande_annuler(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<Demande, EntDbError> {
        self.exiger_edt(a, Action::EdtDemandeFaire).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let d = charger(&mut tx, e, id, true).await?;
        if d.demandeur_user_id != a.user_id {
            return Err(introuvable());
        }
        if !matches!(
            d.etat.as_str(),
            "en_attente_collegue" | "en_attente_adjoint"
        ) {
            return Err(conflit());
        }
        let sql = format!("UPDATE ent_edt_demande SET etat = 'annulee' WHERE etablissement_id = $1 AND id = $2 RETURNING {COLS}");
        let d2: Demande = sqlx::query_as(&sql)
            .bind(e)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        journal(&mut tx, e, id, "annulee", a.user_id).await?;
        tx.commit().await.map_err(db)?;
        Ok(d2)
    }

    /// EDT-184 : l'adjoint accepte (la modification est appliquée avec les contrôles du §9.3) ou refuse avec un motif.
    pub async fn edt_demande_traiter(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        dec: &CmdDecision,
    ) -> Result<ResultatDemande, EntDbError> {
        self.exiger_edt(a, Action::EdtDemandeTraiter).await?;
        let e = a.etablissement_id;
        let motif = texte(dec.motif.as_deref(), 300)?;
        if !dec.accepte && motif.is_none() {
            return Err(invalide());
        }
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let d = charger(&mut tx, e, id, true).await?;
        if d.etat != "en_attente_adjoint" {
            return Err(conflit());
        }
        // Nul ne décide sa propre demande (contre-revue : séparation des rôles).
        if crate::individu::meme_individu(&mut tx, e, d.demandeur_user_id, a.user_id).await? {
            return Err(EntDbError::Forbidden);
        }
        let cours: Option<Uuid> = seance(&mut tx, e, d.seance_id).await?.cours_id;
        // La demande reste verrouillée jusqu'au commit : la modification et la décision sont validées ensemble (une annulation
        // ou une autre décision concurrente attend, puis trouve la demande décidée).
        let mut modification_id = None;
        let mut evs = Vec::new();
        if dec.accepte {
            let resultat = if d.nature == "echange" {
                self.appliquer_echange(&mut tx, a, &d).await?
            } else {
                let ch = changement(&d, cours)?.ok_or_else(invalide)?;
                let (r, ev) = self
                    .edt_modifier_seance_demande(&mut tx, a, &commande(&d, ch, false), id, &[])
                    .await?;
                if r.applique {
                    Echange::Fait(r.modification_id, ev)
                } else {
                    Echange::Bloque(r.conflits)
                }
            };
            match resultat {
                Echange::Fait(m, ev) => {
                    modification_id = m;
                    evs = ev;
                }
                Echange::Bloque(conflits) => {
                    drop(tx); // rien d'appliqué ; seul le blocage est journalisé
                    let mut tx = TenantTx::begin(self.pool(), e).await?;
                    journal(&mut tx, e, id, "bloquee", a.user_id).await?;
                    tx.commit().await.map_err(db)?;
                    return Ok(ResultatDemande {
                        demande: d,
                        appliquee: false,
                        conflits,
                    });
                }
            }
        }
        let sql = format!(
            "UPDATE ent_edt_demande SET etat = $3, decide_par = $4, decide_le = now(), decision_motif = $5, modification_id = $6
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'en_attente_adjoint' RETURNING {COLS}"
        );
        let d2: Demande = sqlx::query_as(&sql)
            .bind(e)
            .bind(id)
            .bind(if dec.accepte { "acceptee" } else { "refusee" })
            .bind(a.user_id)
            .bind(&motif)
            .bind(modification_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(conflit)?;
        journal(
            &mut tx,
            e,
            id,
            if dec.accepte { "acceptee" } else { "refusee" },
            a.user_id,
        )
        .await?;
        let mut concernes = vec![d2.demandeur_user_id];
        concernes.extend(d2.collegue_user_id);
        let (titre, corps) = if dec.accepte {
            (
                "Demande d'emploi du temps acceptée",
                "Votre demande a été acceptée.",
            )
        } else {
            (
                "Demande d'emploi du temps refusée",
                "Votre demande a été refusée : le motif est dans vos demandes.",
            )
        };
        prevenir(&mut tx, e, id, "decidee", titre, corps, &concernes).await?;
        evs.push(
            publier_agg(
                &mut tx,
                a,
                AggregateKind::Edt,
                EVT_DEMANDE_DECIDEE,
                id,
                json!({ "demande_id": id, "nature": d2.nature, "decision": if dec.accepte { "acceptee" } else { "refusee" }, "auto": false }),
            )
            .await?,
        );
        if dec.accepte && d2.nature == "echange" {
            evs.push(
                publier_agg(
                    &mut tx,
                    a,
                    AggregateKind::Edt,
                    EVT_ECHANGE_ACCEPTE,
                    id,
                    json!({ "demande_id": id, "seance_id": d2.seance_id, "collegue_seance_id": d2.collegue_seance_id }),
                )
                .await?,
            );
        }
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&evs);
        Ok(ResultatDemande {
            demande: d2,
            appliquee: modification_id.is_some(),
            conflits: Vec::new(),
        })
    }

    /// EDT-185 : ses demandes (déposées, et échanges proposés par un collègue). Filtrées sur le compte de l'appelant.
    pub async fn edt_demandes_mes(&self, a: &Acteur<'_>) -> Result<Vec<Demande>, EntDbError> {
        self.exiger_edt(a, Action::EdtDemandeFaire).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let sql = format!(
            "SELECT {COLS}, {PRECISIONS} FROM ent_edt_demande d
              WHERE etablissement_id = $1 AND (demandeur_user_id = $2 OR collegue_user_id = $2)
              ORDER BY cree_le DESC, id"
        );
        let v = sqlx::query_as(&sql)
            .bind(e)
            .bind(a.user_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// EDT-184 : la file de l'adjoint (par défaut les demandes en attente de sa décision).
    pub async fn edt_demandes_lister(
        &self,
        a: &Acteur<'_>,
        etat: Option<&str>,
    ) -> Result<Vec<Demande>, EntDbError> {
        self.exiger_edt(a, Action::EdtDemandeTraiter).await?;
        let etat = etat.unwrap_or("en_attente_adjoint");
        if ![
            "en_attente_collegue",
            "en_attente_adjoint",
            "acceptee",
            "refusee",
            "annulee",
        ]
        .contains(&etat)
        {
            return Err(invalide());
        }
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let sql = format!(
            "SELECT {COLS}, {PRECISIONS} FROM ent_edt_demande d WHERE etablissement_id = $1 AND etat = $2 ORDER BY cree_le, id LIMIT 500"
        );
        let v = sqlx::query_as(&sql)
            .bind(e)
            .bind(etat)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// S-80 : l'interrupteur (par défaut : oui, Q-EDT13).
    pub async fn edt_demande_reglage_lire(&self, a: &Acteur<'_>) -> Result<bool, EntDbError> {
        self.exiger_edt(a, Action::EdtDemandeTraiter).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let v = sqlx::query_scalar("SELECT coalesce((SELECT salle_auto FROM ent_edt_demande_reglage WHERE etablissement_id = $1), true)")
            .bind(e)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn edt_demande_reglage_ecrire(
        &self,
        a: &Acteur<'_>,
        salle_auto: bool,
    ) -> Result<bool, EntDbError> {
        self.exiger_edt(a, Action::EdtDemandeReglage).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        sqlx::query(
            "INSERT INTO ent_edt_demande_reglage (etablissement_id, salle_auto, modifie_par) VALUES ($1,$2,$3)
             ON CONFLICT (etablissement_id) DO UPDATE SET salle_auto = EXCLUDED.salle_auto, modifie_par = EXCLUDED.modifie_par,
                    modifie_le = now()",
        )
        .bind(e)
        .bind(salle_auto)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(salle_auto)
    }
}
