//! Socle 12, lot AS7a : **retards, billets d'entrée numérotés, retards en lot** (`docs/socles/12_ASSIDUITE.md` §11, §22.5 ;
//! AS-141 à AS-145, AS-148, AS-149 ; R-AS7). Migration 2290.
//!
//! - **Billet d'entrée** : l'élève arrive après l'appel ; l'AED ou l'accueil (`localisation.poser`) enregistre l'heure
//!   d'arrivée. Les lignes d'appel `absent` des séances en cours à cette heure passent en `retard` (minutes calculées à
//!   partir du début de la séance), avec une entrée d'historique `billet_entree` : le professeur n'a rien à faire. Le billet
//!   porte un **numéro par établissement et par année scolaire**, jamais réutilisé.
//! - **Retard en lot** (transport collectif) : une déclaration pour tous les élèves de la ligne ; hors compteur, sans billet.
//! - **Motif** : liste courte (transport, rendez-vous, panne, personnel, autre).
//! - **Retards répétés** : lecture des élèves au-delà d'un seuil sur une période (jamais dans le décompte des demi-journées).
//! - **Limite** : seules les lignes des appels qui portent leurs horaires (activités, séances matérialisées) sont corrigées ;
//!   un appel de cours sans horaires reste à corriger par la vie scolaire (`appel.corriger`).
//! - Aucune donnée de santé ni texte libre dans le retard : un libellé de lot (80 caractères) et un motif d'annulation (200).

use chrono::{Datelike, NaiveDate, NaiveTime, Timelike};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::outbox::Publier;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::db;
use ent_auth::Action;

/// Motifs de retard (liste courte, §11).
pub const MOTIFS_RETARD: [&str; 5] = ["transport", "rendez_vous", "panne", "personnel", "autre"];
/// Effectif maximal d'un lot (une ligne de car).
pub const LOT_MAX: usize = 300;
/// Retards au-delà desquels un élève apparaît dans la liste des retards répétés (réglable à la lecture).
pub const SEUIL_REPETES_DEFAUT: i64 = 3;

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(m)
}

pub fn motif_retard_libelle(code: &str) -> &'static str {
    match code {
        "transport" => "Transport",
        "rendez_vous" => "Rendez-vous",
        "panne" => "Panne ou incident",
        "personnel" => "Raison personnelle",
        _ => "Autre",
    }
}

/// Année scolaire (`AAAA-AAAA`) d'un jour : la rentrée est comptée au 1er août.
pub fn annee_scolaire_du(jour: NaiveDate) -> String {
    let debut = if jour.month() >= 8 {
        jour.year()
    } else {
        jour.year() - 1
    };
    format!("{debut}-{}", debut + 1)
}

/// Libellé du billet : `2026-2027 n° 0042`.
pub fn billet_libelle(annee: &str, numero: i32) -> String {
    format!("{annee} n° {numero:04}")
}

/// Minutes de retard d'une arrivée à `arrivee` pour une séance qui commence à `debut` : 1 au moins, 600 au plus.
pub fn minutes_de_retard(debut: NaiveTime, arrivee: NaiveTime) -> i32 {
    let m = (arrivee.num_seconds_from_midnight() as i64 - debut.num_seconds_from_midnight() as i64)
        / 60;
    m.clamp(1, 600) as i32
}

#[derive(Debug, Clone, Deserialize)]
pub struct BilletEntree {
    pub eleve_id: Uuid,
    pub arrivee: NaiveTime,
    pub motif_code: String,
    /// Obligatoire seulement si aucune ligne d'appel n'est corrigée (aucune séance en cours à cette heure).
    pub minutes: Option<i32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct RetardsEnLot {
    pub eleve_ids: Vec<Uuid>,
    pub arrivee: NaiveTime,
    pub libelle: String,
    /// À préciser seulement si une ligne n'a aucune séance en cours à l'heure d'arrivée.
    pub minutes: Option<i32>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AnnulerRetard {
    pub motif: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct RetardVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub jour: NaiveDate,
    pub arrivee: NaiveTime,
    pub minutes: i32,
    pub motif_code: String,
    pub motif_libelle: String,
    pub billet: Option<String>,
    pub lot_id: Option<Uuid>,
    pub compte: bool,
    pub lignes_corrigees: i32,
    pub annule: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LotVue {
    pub lot_id: Uuid,
    pub libelle: String,
    pub retards: Vec<RetardVue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EleveRetardsRepetes {
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub retards: i64,
    pub minutes: i64,
}

const SELECT_RETARD: &str = "SELECT id, eleve_id, jour, arrivee_heure, minutes, motif_code, billet_annee, billet_numero, lot_id, compte, lignes_corrigees, annule_le,
       (SELECT trim(e.prenom || ' ' || e.nom) FROM ent_eleve e WHERE e.etablissement_id = ent_asd_retard.etablissement_id AND e.id = ent_asd_retard.eleve_id) AS eleve_nom
  FROM ent_asd_retard";

fn vue(r: &sqlx::postgres::PgRow) -> RetardVue {
    let motif: String = r.get("motif_code");
    let billet = match (
        r.get::<Option<String>, _>("billet_annee"),
        r.get::<Option<i32>, _>("billet_numero"),
    ) {
        (Some(a), Some(n)) => Some(billet_libelle(&a, n)),
        _ => None,
    };
    RetardVue {
        id: r.get("id"),
        eleve_id: r.get("eleve_id"),
        eleve_nom: r.get::<Option<String>, _>("eleve_nom").unwrap_or_default(),
        jour: r.get("jour"),
        arrivee: r.get("arrivee_heure"),
        minutes: r.get("minutes"),
        motif_libelle: motif_retard_libelle(&motif).to_string(),
        motif_code: motif,
        billet,
        lot_id: r.get("lot_id"),
        compte: r.get("compte"),
        lignes_corrigees: r.get("lignes_corrigees"),
        annule: r
            .get::<Option<chrono::DateTime<chrono::Utc>>, _>("annule_le")
            .is_some(),
    }
}

fn minutes_valides(m: Option<i32>) -> Result<Option<i32>, EntDbError> {
    match m {
        Some(v) if !(1..=600).contains(&v) => Err(invalide("minutes de retard : 1 à 600")),
        autre => Ok(autre),
    }
}

impl PgEnt {
    /// Corrige, dans la transaction de l'appelant, les lignes `absent` des séances en cours à `arrivee` : elles passent en
    /// `retard` avec l'historique `billet_entree`. Retourne les minutes de chaque ligne corrigée.
    async fn corriger_lignes_en_retard(
        &self,
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        eleve: Uuid,
        jour: NaiveDate,
        arrivee: NaiveTime,
        auteur: Uuid,
    ) -> Result<Vec<i32>, EntDbError> {
        let lignes = sqlx::query(
            "SELECT l.id AS ligne_id, l.appel_id, l.version, a.heure_debut
               FROM ent_appel_ligne l
               JOIN ent_appel a ON a.etablissement_id = l.etablissement_id AND a.id = l.appel_id
              WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND a.jour = $3 AND a.etat = 'valide'
                AND l.etat = 'absent' AND a.heure_debut IS NOT NULL AND a.heure_fin IS NOT NULL
                AND a.heure_debut <= $4 AND $4 < a.heure_fin
              ORDER BY a.heure_debut
                FOR UPDATE OF l",
        )
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .bind(arrivee)
        .fetch_all(&mut **tx)
        .await
        .map_err(db)?;
        let mut minutes = Vec::new();
        for l in lignes {
            let (ligne, appel, version, debut): (Uuid, Uuid, i32, NaiveTime) = (
                l.get("ligne_id"),
                l.get("appel_id"),
                l.get("version"),
                l.get("heure_debut"),
            );
            let m = minutes_de_retard(debut, arrivee);
            sqlx::query(
                "UPDATE ent_appel_ligne SET etat = 'retard', minutes_retard = $4, version = version + 1
                  WHERE etablissement_id = $1 AND id = $2 AND version = $3",
            )
            .bind(etab)
            .bind(ligne)
            .bind(version)
            .bind(m)
            .execute(&mut **tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_appel_ligne_histo (id, etablissement_id, appel_id, ligne_id, eleve_id, version, etat_avant, etat_apres, minutes, auteur_id, canal, motif_code)
                 VALUES ($1, $2, $3, $4, $5, $6, 'absent', 'retard', $7, $8, 'web', 'billet_entree')",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(appel)
            .bind(ligne)
            .bind(eleve)
            .bind(version + 1)
            .bind(m)
            .bind(auteur)
            .execute(&mut **tx)
            .await
            .map_err(db)?;
            minutes.push(m);
        }
        Ok(minutes)
    }

    #[allow(clippy::too_many_arguments)]
    async fn poser_retard(
        &self,
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        eleve: Uuid,
        jour: NaiveDate,
        arrivee: NaiveTime,
        minutes_saisies: Option<i32>,
        motif: &str,
        lot: Option<Uuid>,
        avec_billet: bool,
        auteur: Uuid,
    ) -> Result<RetardVue, EntDbError> {
        let existe: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(eleve)
                .fetch_optional(&mut **tx)
                .await
                .map_err(db)?;
        if existe.is_none() {
            return Err(crate::vie_scolaire::introuvable());
        }
        let corrigees = self
            .corriger_lignes_en_retard(tx, etab, eleve, jour, arrivee, auteur)
            .await?;
        let minutes = match (corrigees.first().copied(), minutes_saisies) {
            (Some(m), _) => m,
            (None, Some(m)) => m,
            (None, None) => {
                return Err(invalide(
                    "minutes de retard à préciser : aucune séance en cours à cette heure",
                ))
            }
        };
        let (annee, numero) = if avec_billet {
            let annee = annee_scolaire_du(jour);
            let n: i32 = sqlx::query_scalar(
                "INSERT INTO ent_asd_compteur (etablissement_id, nature, annee_scolaire, valeur) VALUES ($1, 'billet', $2, 1)
                 ON CONFLICT (etablissement_id, nature, annee_scolaire) DO UPDATE SET valeur = ent_asd_compteur.valeur + 1
                 RETURNING valeur",
            )
            .bind(etab)
            .bind(&annee)
            .fetch_one(&mut **tx)
            .await
            .map_err(db)?;
            (Some(annee), Some(n))
        } else {
            (None, None)
        };
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_asd_retard (id, etablissement_id, eleve_id, jour, arrivee_heure, minutes, motif_code, lot_id, billet_annee,
                                         billet_numero, compte, lignes_corrigees, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(id)
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .bind(arrivee)
        .bind(minutes)
        .bind(motif)
        .bind(lot)
        .bind(&annee)
        .bind(numero)
        .bind(lot.is_none())
        .bind(corrigees.len() as i32)
        .bind(auteur)
        .execute(&mut **tx)
        .await
        .map_err(db)?;
        if avec_billet {
            // Information à la famille par le moteur de notifications (nature `vie_scolaire.retard_constate`, regroupable
            // au résumé). Un retard collectif de transport ne prévient personne : il n'est pas imputable à l'élève.
            tx.publier(ent_events::MetierEventDraft {
                etablissement_id: etab,
                type_name: ent_events::types::RETARD_DECLARE.to_string(),
                aggregate: ent_events::AggregateKind::Eleve,
                aggregate_id: id,
                eleve_id: Some(eleve),
                payload: serde_json::json!({ "jour": jour.to_string(), "source": "billet_entree", "minutes": minutes }),
                actor_user_id: Some(auteur.to_string()),
            })
            .await?;
        }
        let row = sqlx::query(&format!(
            "{SELECT_RETARD} WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
        Ok(vue(&row))
    }

    /// Enregistre l'arrivée tardive d'un élève (billet d'entrée numéroté) et corrige ses lignes d'appel (AS-141, AS-142, AS-144).
    pub async fn retard_billet_enregistrer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: BilletEntree,
    ) -> Result<RetardVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::LocalisationPoser)
            .await?;
        if !MOTIFS_RETARD.contains(&cmd.motif_code.as_str()) {
            return Err(invalide("motif de retard inconnu"));
        }
        let minutes = minutes_valides(cmd.minutes)?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let v = self
            .poser_retard(
                &mut tx,
                etab,
                cmd.eleve_id,
                jour,
                cmd.arrivee,
                minutes,
                &cmd.motif_code,
                None,
                true,
                acteur,
            )
            .await?;
        tx.commit().await?;
        Ok(v)
    }

    /// Déclare un retard de transport collectif pour tous les élèves d'une ligne : hors compteur, sans billet (AS-145).
    pub async fn retards_lot_enregistrer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cmd: RetardsEnLot,
    ) -> Result<LotVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::LocalisationPoser)
            .await?;
        let libelle = cmd.libelle.trim().to_string();
        if libelle.is_empty() || libelle.chars().count() > 80 || libelle.contains(['\r', '\n']) {
            return Err(invalide("libellé du lot : 1 à 80 caractères sur une ligne"));
        }
        let mut eleves = cmd.eleve_ids.clone();
        eleves.sort();
        eleves.dedup();
        if eleves.is_empty() || eleves.len() > LOT_MAX {
            return Err(invalide("un lot compte de 1 à 300 élèves"));
        }
        let minutes = minutes_valides(cmd.minutes)?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let lot = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_asd_retard_lot (id, etablissement_id, jour, motif_code, libelle, nb_eleves, cree_par) VALUES ($1, $2, $3, 'transport', $4, $5, $6)")
            .bind(lot)
            .bind(etab)
            .bind(jour)
            .bind(&libelle)
            .bind(eleves.len() as i32)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let mut retards = Vec::with_capacity(eleves.len());
        for e in eleves {
            retards.push(
                self.poser_retard(
                    &mut tx,
                    etab,
                    e,
                    jour,
                    cmd.arrivee,
                    minutes,
                    "transport",
                    Some(lot),
                    false,
                    acteur,
                )
                .await?,
            );
        }
        tx.commit().await?;
        Ok(LotVue {
            lot_id: lot,
            libelle,
            retards,
        })
    }

    /// Annule un retard saisi par erreur : motif obligatoire, définitif ; le numéro du billet reste utilisé.
    pub async fn retard_annuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        retard: Uuid,
        cmd: AnnulerRetard,
    ) -> Result<RetardVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AppelVerifier)
            .await?;
        let motif = cmd.motif.trim().to_string();
        if motif.is_empty() || motif.chars().count() > 200 {
            return Err(invalide("motif d'annulation : 1 à 200 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let cur: Option<(Option<chrono::DateTime<chrono::Utc>>,)> =
            sqlx::query_as("SELECT annule_le FROM ent_asd_retard WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab)
                .bind(retard)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        match cur {
            None => return Err(crate::vie_scolaire::introuvable()),
            Some((Some(_),)) => return Err(invalide("ce retard est déjà annulé")),
            Some((None,)) => {}
        }
        sqlx::query("UPDATE ent_asd_retard SET annule_le = now(), annule_par = $3, annule_motif = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(retard)
            .bind(acteur)
            .bind(&motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let row = sqlx::query(&format!(
            "{SELECT_RETARD} WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(retard)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(vue(&row))
    }

    /// Retards d'un jour (aujourd'hui par défaut), pour la vie scolaire et l'accueil ; annulés compris (traçabilité).
    pub async fn retards_du_jour_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: Option<NaiveDate>,
    ) -> Result<Vec<RetardVue>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AppelVerifier)
            .await?;
        let jour = match jour {
            Some(j) => j,
            None => self.aujourdhui_etablissement(etab).await?,
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query(&format!("{SELECT_RETARD} WHERE etablissement_id = $1 AND jour = $2 ORDER BY arrivee_heure, id LIMIT 500"))
            .bind(etab)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await?;
        let mut retards: Vec<RetardVue> = rows.iter().map(vue).collect();
        self.retirer_eleves_caches(etab, acteur, role, &mut retards, |x| x.eleve_id)
            .await?;
        Ok(retards)
    }

    /// Retards d'un élève (60 derniers, plus récents d'abord), pour qui suit la vie scolaire.
    pub async fn retards_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<RetardVue>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AppelVerifier)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query(&format!("{SELECT_RETARD} WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY jour DESC, arrivee_heure DESC LIMIT 60"))
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await?;
        Ok(rows.iter().map(vue).collect())
    }

    /// Élèves à retards répétés : au moins `seuil` retards **comptés** (hors lots, hors annulés) sur les `jours` derniers jours
    /// (AS-149). Jamais dans le décompte des demi-journées.
    pub async fn retards_repetes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        seuil: Option<i64>,
        jours: Option<i64>,
    ) -> Result<Vec<EleveRetardsRepetes>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AppelVerifier)
            .await?;
        let seuil = seuil.unwrap_or(SEUIL_REPETES_DEFAUT);
        let jours = jours.unwrap_or(30);
        if !(1..=50).contains(&seuil) || !(1..=366).contains(&jours) {
            return Err(invalide("seuil : 1 à 50 retards ; période : 1 à 366 jours"));
        }
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query(
            "SELECT eleve_id, (SELECT trim(e.prenom || ' ' || e.nom) FROM ent_eleve e WHERE e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id) AS eleve_nom, count(*) AS n, COALESCE(sum(minutes), 0)::bigint AS minutes
               FROM ent_asd_retard r
              WHERE etablissement_id = $1 AND compte AND annule_le IS NULL AND jour > $2 AND jour <= $3
              GROUP BY eleve_id, etablissement_id HAVING count(*) >= $4
              ORDER BY count(*) DESC, sum(minutes) DESC, eleve_id LIMIT 200",
        )
        .bind(etab)
        .bind(aujourdhui - chrono::Duration::days(jours))
        .bind(aujourdhui)
        .bind(seuil)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let mut repetes: Vec<EleveRetardsRepetes> = rows
            .iter()
            .map(|r| EleveRetardsRepetes {
                eleve_id: r.get("eleve_id"),
                eleve_nom: r.get::<Option<String>, _>("eleve_nom").unwrap_or_default(),
                retards: r.get("n"),
                minutes: r.get("minutes"),
            })
            .collect();
        self.retirer_eleves_caches(etab, acteur, role, &mut repetes, |x| x.eleve_id)
            .await?;
        Ok(repetes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(h: u32, m: u32) -> NaiveTime {
        NaiveTime::from_hms_opt(h, m, 0).unwrap()
    }

    #[test]
    fn l_annee_scolaire_change_au_premier_aout() {
        assert_eq!(
            annee_scolaire_du(NaiveDate::from_ymd_opt(2026, 9, 1).unwrap()),
            "2026-2027"
        );
        assert_eq!(
            annee_scolaire_du(NaiveDate::from_ymd_opt(2027, 6, 30).unwrap()),
            "2026-2027"
        );
        assert_eq!(
            annee_scolaire_du(NaiveDate::from_ymd_opt(2027, 8, 1).unwrap()),
            "2027-2028"
        );
        assert_eq!(
            annee_scolaire_du(NaiveDate::from_ymd_opt(2027, 1, 15).unwrap()),
            "2026-2027"
        );
    }

    #[test]
    fn le_billet_se_lit_avec_son_numero_sur_quatre_chiffres() {
        assert_eq!(billet_libelle("2026-2027", 42), "2026-2027 n° 0042");
        assert_eq!(billet_libelle("2026-2027", 12345), "2026-2027 n° 12345");
    }

    #[test]
    fn les_minutes_de_retard_sont_bornees() {
        assert_eq!(minutes_de_retard(h(8, 0), h(8, 20)), 20);
        assert_eq!(
            minutes_de_retard(h(8, 0), h(8, 0)),
            1,
            "au moins une minute"
        );
        assert_eq!(minutes_de_retard(h(8, 0), h(7, 0)), 1);
        assert_eq!(minutes_de_retard(h(0, 0), h(23, 59)), 600);
    }

    #[test]
    fn chaque_motif_a_un_libelle_propre() {
        for m in MOTIFS_RETARD.iter().filter(|m| **m != "autre") {
            assert_ne!(motif_retard_libelle(m), "Autre", "{m}");
        }
        assert_eq!(motif_retard_libelle("inconnu"), "Autre");
    }

    #[test]
    fn les_minutes_saisies_sont_validees() {
        assert!(minutes_valides(Some(0)).is_err());
        assert!(minutes_valides(Some(601)).is_err());
        assert_eq!(minutes_valides(Some(15)).unwrap(), Some(15));
        assert_eq!(minutes_valides(None).unwrap(), None);
    }
}
