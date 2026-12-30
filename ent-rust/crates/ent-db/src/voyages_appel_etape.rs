//! Socle 42, lot V6a (migration 742) : appels d'étape, saisis en ligne ou **hors ligne puis synchronisés** (conception §15.2,
//! VOY-203, CV-39, CV-41).
//!
//! - L'appareil de l'encadrant génère une clé (`cle_client`) et l'heure du geste (`fait_le`). Le serveur conserve **les deux
//!   heures** : celle de l'appareil et celle de la synchronisation (CV-41). Un renvoi avec la même clé ne double rien et rend
//!   le résultat déjà enregistré.
//! - Un lot synchronise plusieurs appels ; **chaque appel est jugé seul** : une erreur (étape inconnue, heure impossible,
//!   participant étranger) refuse cet appel et rend sa cause, sans perdre les autres.
//! - Sont attendus à l'étape les participants **partis** (états `parti`, `rentre`, `remis`, `parti_seul_autorise`) : les
//!   absents sont rendus par identifiant de participant, jamais par nom (procédure d'élève perdu, CV-39). Aucun message aux
//!   familles (R-SV3).
//! - Sortie `en_cours`, ou terminée **si le geste précède le retour** (téléphone resté sans réseau pendant le séjour).

use chrono::{DateTime, Duration, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::ref_commun::{db, invalide, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_repo::{charger_avec_acces, interdit, journaliser, refus, tx, Fait};

/// Appels par lot de synchronisation.
pub const LOT_MAX: usize = 50;
/// Écart toléré entre l'horloge de l'appareil et celle du serveur (geste « dans le futur »).
pub const TOLERANCE_HORLOGE_MIN: i64 = 5;
/// Au-delà, l'appel est signalé « différé » (saisi hors ligne puis synchronisé).
pub const DIFFERE_APRES_MIN: i64 = 10;
/// États des participants qui sont partis avec la sortie.
const PARTIS: &[&str] = &["parti", "rentre", "remis", "parti_seul_autorise"];

#[derive(Debug, Clone, Deserialize)]
pub struct AppelEtapeSaisie {
    /// Clé générée par l'appareil : un renvoi ne double pas.
    pub cle_client: Uuid,
    pub etape_id: Uuid,
    /// Heure du geste, sur l'appareil.
    pub fait_le: DateTime<Utc>,
    /// Participants (`participant_id`) comptés présents.
    pub presents: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AppelEtapeResultat {
    pub cle_client: Uuid,
    /// Appel enregistré (ou déjà enregistré) : `true`. Sinon `erreur` dit pourquoi.
    pub accepte: bool,
    /// L'appel existait déjà (renvoi).
    pub deja: bool,
    pub erreur: Option<&'static str>,
    pub attendus: i32,
    pub presents: i32,
    pub absents: i32,
    /// Participants attendus et non comptés présents : à retrouver tout de suite (CV-39).
    pub absents_ids: Vec<Uuid>,
    /// Saisi hors ligne : synchronisé bien après le geste.
    pub differe: bool,
}

impl AppelEtapeResultat {
    fn refuse(cle_client: Uuid, erreur: &'static str) -> Self {
        Self {
            cle_client,
            accepte: false,
            deja: false,
            erreur: Some(erreur),
            attendus: 0,
            presents: 0,
            absents: 0,
            absents_ids: vec![],
            differe: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct AppelEtapeVue {
    pub id: Uuid,
    pub etape_id: Uuid,
    pub fait_appareil_le: DateTime<Utc>,
    pub synchronise_le: DateTime<Utc>,
    pub attendus: i32,
    pub presents: i32,
    pub absents: i32,
    #[sqlx(skip)]
    pub absents_ids: Vec<Uuid>,
    #[sqlx(skip)]
    pub differe: bool,
}

/// Règles pures.
pub mod regles {
    use super::*;

    /// Heure du geste : jamais dans le futur (tolérance d'horloge), jamais plus d'une heure avant le début de la sortie, et,
    /// si la sortie est terminée, jamais après son retour.
    pub fn heure_valide(
        fait_le: DateTime<Utc>,
        maintenant: DateTime<Utc>,
        debut: DateTime<Utc>,
        retour: Option<DateTime<Utc>>,
    ) -> Result<(), &'static str> {
        if fait_le > maintenant + Duration::minutes(TOLERANCE_HORLOGE_MIN) {
            return Err("heure_future");
        }
        if fait_le < debut - Duration::hours(1) {
            return Err("avant_la_sortie");
        }
        if retour.is_some_and(|r| fait_le > r) {
            return Err("apres_le_retour");
        }
        Ok(())
    }

    pub fn differe(fait_le: DateTime<Utc>, synchronise_le: DateTime<Utc>) -> bool {
        synchronise_le - fait_le > Duration::minutes(DIFFERE_APRES_MIN)
    }
}

async fn peut_appeler(acces: &crate::voyages_repo::Acces) -> bool {
    acces.porteur
        || acces.encadrant
        || acces.a(Action::VoyagesValider)
        || acces.a(Action::VoyagesParticipants)
}

impl PgEnt {
    /// VOY-203 : enregistrer (ou synchroniser) des appels d'étape.
    pub async fn voyage_appels_etape_synchroniser(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        lot: Vec<AppelEtapeSaisie>,
    ) -> Result<Vec<AppelEtapeResultat>, EntDbError> {
        if lot.is_empty() || lot.len() > LOT_MAX || lot.iter().any(|s| s.presents.len() > 2000) {
            return Err(invalide());
        }
        let maintenant = Utc::now();
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !peut_appeler(&acces).await {
            return Err(interdit());
        }
        if !matches!(s.etat.as_str(), "en_cours" | "rentree" | "close") {
            return Err(refus(
                RefusMetier::Conflit,
                "L'appel d'étape se fait pendant la sortie.",
            ));
        }
        let retour: Option<DateTime<Utc>> = if s.etat == "en_cours" {
            None
        } else {
            sqlx::query_scalar(
                "SELECT rentree_le FROM ent_sortie WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(a.etablissement_id)
            .bind(id)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?
        };
        let partis: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2 AND etat = ANY ($3) ORDER BY id",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(PARTIS)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let mut sorties = Vec::with_capacity(lot.len());
        for saisie in lot {
            sorties.push(
                self.appel_etape_un(&mut t, a, id, &partis, retour, s.debut, maintenant, saisie)
                    .await?,
            );
        }
        t.commit().await.map_err(db)?;
        Ok(sorties)
    }

    #[allow(clippy::too_many_arguments)]
    async fn appel_etape_un(
        &self,
        t: &mut sqlx::PgConnection,
        a: &Acteur<'_>,
        id: Uuid,
        partis: &[Uuid],
        retour: Option<DateTime<Utc>>,
        debut: DateTime<Utc>,
        maintenant: DateTime<Utc>,
        saisie: AppelEtapeSaisie,
    ) -> Result<AppelEtapeResultat, EntDbError> {
        let cle = saisie.cle_client;
        // Renvoi : la clé existe déjà, on rend ce qui a été enregistré.
        let existant: Option<(Uuid, DateTime<Utc>, DateTime<Utc>, i32, i32, i32)> = sqlx::query_as(
            "SELECT id, fait_appareil_le, synchronise_le, attendus, presents, absents FROM ent_sortie_appel_etape
              WHERE etablissement_id = $1 AND sortie_id = $2 AND cle_client = $3",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(cle)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        if let Some((appel, fait, sync, attendus, presents, absents)) = existant {
            let absents_ids = Self::appel_etape_absents(t, a, appel).await?;
            return Ok(AppelEtapeResultat {
                cle_client: cle,
                accepte: true,
                deja: true,
                erreur: None,
                attendus,
                presents,
                absents,
                absents_ids,
                differe: regles::differe(fait, sync),
            });
        }
        let ordre: Option<i16> = sqlx::query_scalar(
            "SELECT ordre FROM ent_sortie_etape WHERE etablissement_id = $1 AND sortie_id = $2 AND id = $3",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(saisie.etape_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        let Some(ordre) = ordre else {
            return Ok(AppelEtapeResultat::refuse(cle, "etape_inconnue"));
        };
        if let Err(e) = regles::heure_valide(saisie.fait_le, maintenant, debut, retour) {
            return Ok(AppelEtapeResultat::refuse(cle, e));
        }
        let mut presents: Vec<Uuid> = saisie.presents.clone();
        presents.sort_unstable();
        presents.dedup();
        if presents.iter().any(|p| !partis.contains(p)) {
            return Ok(AppelEtapeResultat::refuse(cle, "participant_inconnu"));
        }
        let absents_ids: Vec<Uuid> = partis
            .iter()
            .copied()
            .filter(|p| !presents.contains(p))
            .collect();
        let (attendus, nb_presents, nb_absents) = (
            partis.len() as i32,
            presents.len() as i32,
            absents_ids.len() as i32,
        );
        let appel = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_sortie_appel_etape (id, etablissement_id, sortie_id, etape_id, cle_client, fait_par_user_id,
                                                  fait_appareil_le, synchronise_le, attendus, presents, absents)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(appel)
        .bind(a.etablissement_id)
        .bind(id)
        .bind(saisie.etape_id)
        .bind(cle)
        .bind(a.user_id)
        .bind(saisie.fait_le)
        .bind(maintenant)
        .bind(attendus)
        .bind(nb_presents)
        .bind(nb_absents)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        for p in partis {
            sqlx::query(
                "INSERT INTO ent_sortie_appel_etape_ligne (id, etablissement_id, appel_id, participant_id, present)
                 VALUES ($1,$2,$3,$4,$5)",
            )
            .bind(Uuid::new_v4())
            .bind(a.etablissement_id)
            .bind(appel)
            .bind(p)
            .bind(presents.contains(p))
            .execute(&mut *t)
            .await
            .map_err(db)?;
        }
        let differe = regles::differe(saisie.fait_le, maintenant);
        journaliser(
            t,
            a,
            id,
            Fait {
                action: "appel_etape",
                etat_avant: None,
                etat_apres: None,
                champ: None,
                avant: None,
                apres: Some(format!(
                    "étape {ordre} : {nb_presents} présents, {nb_absents} absents{}",
                    if differe { " (saisi hors ligne)" } else { "" }
                )),
                motif: None,
            },
        )
        .await?;
        Ok(AppelEtapeResultat {
            cle_client: cle,
            accepte: true,
            deja: false,
            erreur: None,
            attendus,
            presents: nb_presents,
            absents: nb_absents,
            absents_ids,
            differe,
        })
    }

    async fn appel_etape_absents(
        t: &mut sqlx::PgConnection,
        a: &Acteur<'_>,
        appel: Uuid,
    ) -> Result<Vec<Uuid>, EntDbError> {
        sqlx::query_scalar(
            "SELECT participant_id FROM ent_sortie_appel_etape_ligne
              WHERE etablissement_id = $1 AND appel_id = $2 AND NOT present ORDER BY participant_id",
        )
        .bind(a.etablissement_id)
        .bind(appel)
        .fetch_all(t)
        .await
        .map_err(db)
    }

    /// Les appels d'étape de la sortie, du plus ancien au plus récent (heure de l'appareil).
    pub async fn voyage_appels_etape_lister(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<Vec<AppelEtapeVue>, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !peut_appeler(&acces).await {
            return Err(interdit());
        }
        let mut v: Vec<AppelEtapeVue> = sqlx::query_as(
            "SELECT id, etape_id, fait_appareil_le, synchronise_le, attendus, presents, absents FROM ent_sortie_appel_etape
              WHERE etablissement_id = $1 AND sortie_id = $2 ORDER BY fait_appareil_le, id",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        for x in &mut v {
            x.absents_ids = Self::appel_etape_absents(&mut t, a, x.id).await?;
            x.differe = regles::differe(x.fait_appareil_le, x.synchronise_le);
        }
        t.commit().await.map_err(db)?;
        Ok(v)
    }
}

#[cfg(test)]
mod tests {
    use super::regles::*;
    use chrono::{Duration, TimeZone, Utc};

    #[test]
    fn heure_du_geste() {
        let now = Utc.with_ymd_and_hms(2027, 5, 10, 12, 0, 0).unwrap();
        let debut = now - Duration::hours(6);
        assert_eq!(heure_valide(now, now, debut, None), Ok(()));
        assert_eq!(
            heure_valide(now + Duration::minutes(4), now, debut, None),
            Ok(()),
            "tolérance d'horloge"
        );
        assert_eq!(
            heure_valide(now + Duration::minutes(6), now, debut, None),
            Err("heure_future")
        );
        assert_eq!(
            heure_valide(debut - Duration::minutes(59), now, debut, None),
            Ok(())
        );
        assert_eq!(
            heure_valide(debut - Duration::hours(2), now, debut, None),
            Err("avant_la_sortie")
        );
        // Sortie terminée : un geste fait pendant le séjour passe, un geste après le retour non.
        let retour = now - Duration::hours(1);
        assert_eq!(
            heure_valide(retour - Duration::hours(2), now, debut, Some(retour)),
            Ok(())
        );
        assert_eq!(
            heure_valide(retour + Duration::minutes(1), now, debut, Some(retour)),
            Err("apres_le_retour")
        );
    }

    #[test]
    fn appel_differe() {
        let t = Utc.with_ymd_and_hms(2027, 5, 10, 12, 0, 0).unwrap();
        assert!(!differe(t, t + Duration::minutes(10)));
        assert!(differe(t, t + Duration::minutes(11)));
        assert!(
            differe(t, t + Duration::days(3)),
            "trois jours sans réseau (CV-41)"
        );
    }
}
