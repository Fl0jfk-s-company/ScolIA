//! Socle 44, lot M3 (migration 4401) : réservation de matériel mobile (chariot de tablettes, vidéoprojecteur) et
//! prêt à une classe (le prêt lui-même vit dans `materiel_m1` : emprunteur élève, agent OU classe + responsable nommé).
//!
//! - **Droits** : comme M1 (catalogue existant). Marquer un bien réservable = gérer ; réserver, lister et annuler la
//!   sienne = tout le personnel ; annuler celle d'un collègue = gérer.
//! - Aucune double réservation d'un même bien, même en concurrence (contrainte d'exclusion en base, comme les salles) ;
//!   un bien hors service, perdu, réformé, non réservable ou prêté sur la plage ne se réserve pas (R-M3).
//! - Aucun message automatique (R-M7) ; la liste des réservations ne montre jamais un nom, seulement `mienne` ; l'intitulé libre n'est lu que par son auteur et les gestionnaires.

use chrono::{DateTime, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::ref_commun::{conflit, db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_repo::{interdit, texte, tx};

#[derive(Debug, Clone, Deserialize)]
pub struct ReservableSaisie {
    pub reservable: bool,
    pub version: i32,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReservationSaisie {
    pub bien_id: Uuid,
    /// Instants absolus (clients qui connaissent le fuseau) …
    #[serde(default)]
    pub debut: Option<DateTime<Utc>>,
    #[serde(default)]
    pub fin: Option<DateTime<Utc>>,
    /// … ou heures murales de l'établissement (formulaire web) ; une seule des deux paires.
    #[serde(default)]
    pub debut_locale: Option<NaiveDateTime>,
    #[serde(default)]
    pub fin_locale: Option<NaiveDateTime>,
    pub intitule: String,
}

/// Un bien réservable (tout le personnel le voit pour réserver).
#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ReservableVue {
    pub id: Uuid,
    pub etiquette: String,
    pub categorie: String,
    pub libelle: String,
    pub lieu_libelle: Option<String>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ReservationVue {
    pub id: Uuid,
    pub bien_id: Uuid,
    pub etiquette: String,
    pub libelle: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub intitule: String,
    pub statut: String,
    pub version: i32,
    /// Le demandeur est l'acteur (le nom d'un collègue n'est jamais exposé).
    pub mienne: bool,
}

/// Règles pures.
pub mod regles {
    use chrono::{DateTime, Duration, Utc};

    /// Une plage valide : fin après début, 14 jours au plus, début pas dans le passé (tolérance de cinq minutes).
    pub fn plage_valide(
        debut: DateTime<Utc>,
        fin: DateTime<Utc>,
        maintenant: DateTime<Utc>,
    ) -> bool {
        fin > debut
            && fin - debut <= Duration::days(14)
            && debut >= maintenant - Duration::minutes(5)
    }

    /// Seul un bien en service et marqué réservable se réserve.
    pub fn reservable(etat: &str, marque: bool) -> bool {
        etat == "en_service" && marque
    }
}

const SELECT_RESERVATION: &str = "SELECT r.id, r.bien_id, b.etiquette, b.libelle, r.debut, r.fin, r.intitule, r.statut, r.version,
    (r.demandeur_user_id = $2) AS mienne
    FROM ent_materiel_reservation r JOIN ent_materiel_bien b ON b.etablissement_id = r.etablissement_id AND b.id = r.bien_id";

impl PgEnt {
    /// Marque (ou démarque) un bien comme réservable (gestionnaire). Refusé si une réservation à venir existe au démarquage.
    pub async fn materiel_bien_reservable(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: ReservableSaisie,
    ) -> Result<ReservableVue, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let (version,): (i32,) = sqlx::query_as(
            "SELECT version FROM ent_materiel_bien WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if version != s.version {
            return Err(conflit());
        }
        if !s.reservable {
            let futures: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_materiel_reservation WHERE etablissement_id = $1 AND bien_id = $2 AND statut = 'confirmee' AND fin > now())")
                .bind(a.etablissement_id)
                .bind(id)
                .fetch_one(&mut *t)
                .await
                .map_err(db)?;
            if futures {
                return Err(conflit());
            }
        }
        sqlx::query("UPDATE ent_materiel_bien SET reservable = $3, version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .bind(s.reservable)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        sqlx::query("INSERT INTO ent_materiel_journal (id, etablissement_id, bien_id, action, detail, par_user_id) VALUES ($1,$2,$3,'etat_change',$4,$5)")
            .bind(Uuid::new_v4())
            .bind(a.etablissement_id)
            .bind(id)
            .bind(if s.reservable { "réservable" } else { "non réservable" })
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        let v = sqlx::query_as::<_, ReservableVue>("SELECT id, etiquette, categorie, libelle, lieu_libelle FROM ent_materiel_bien WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Les biens réservables et en service (tout le personnel).
    pub async fn materiel_reservables(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<ReservableVue>, EntDbError> {
        self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query_as::<_, ReservableVue>("SELECT id, etiquette, categorie, libelle, lieu_libelle FROM ent_materiel_bien WHERE etablissement_id = $1 AND reservable AND etat = 'en_service' ORDER BY etiquette LIMIT 500")
            .bind(a.etablissement_id)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Réserve un bien mobile (tout le personnel). Confirmée d'emblée : aucune validation, la base refuse le chevauchement.
    pub async fn materiel_reservation_creer(
        &self,
        a: &Acteur<'_>,
        s: ReservationSaisie,
    ) -> Result<ReservationVue, EntDbError> {
        self.materiel_signaler(a).await?;
        let intitule = texte(&s.intitule, 200)?;
        let mut t = tx(self, a).await?;
        let (debut, fin) = match (s.debut, s.fin, s.debut_locale, s.fin_locale) {
            (Some(d), Some(f), None, None) => (d, f),
            (None, None, Some(d), Some(f)) => {
                let conv = "SELECT ($2::timestamp AT TIME ZONE COALESCE((SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1), 'Europe/Paris'))";
                let d_utc: DateTime<Utc> = sqlx::query_scalar(conv)
                    .bind(a.etablissement_id)
                    .bind(d)
                    .fetch_one(&mut *t)
                    .await
                    .map_err(db)?;
                let f_utc: DateTime<Utc> = sqlx::query_scalar(conv)
                    .bind(a.etablissement_id)
                    .bind(f)
                    .fetch_one(&mut *t)
                    .await
                    .map_err(db)?;
                (d_utc, f_utc)
            }
            _ => return Err(invalide()),
        };
        if !regles::plage_valide(debut, fin, Utc::now()) {
            return Err(invalide());
        }
        let (etat, marque): (String, bool) = sqlx::query_as(
            "SELECT etat, reservable FROM ent_materiel_bien WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(a.etablissement_id)
        .bind(s.bien_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if !regles::reservable(&etat, marque) {
            return Err(conflit());
        }
        crate::materiel_resa::controle_vehicule(&mut t, a.etablissement_id, a.user_id, s.bien_id, fin).await?;
        // Un prêt ouvert couvre le bien de son début à son retour prévu (ou jusqu'au retour effectif, s'il est en retard).
        let prete: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_materiel_pret p WHERE p.etablissement_id = $1 AND p.bien_id = $2 AND p.retour_le IS NULL
               AND (ent_aujourdhui_etab($1, $3) <= p.retour_prevu OR p.retour_prevu < ent_aujourdhui_etab($1)))",
        )
        .bind(a.etablissement_id)
        .bind(s.bien_id)
        .bind(debut)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if prete {
            return Err(EntDbError::Refus(RefusMetier::Conflit, "Ce matériel est sorti et pas encore rendu sur ce créneau."));
        }
        let id = Uuid::new_v4();
        let ins = sqlx::query("INSERT INTO ent_materiel_reservation (id, etablissement_id, bien_id, debut, fin, demandeur_user_id, intitule) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(id)
            .bind(a.etablissement_id)
            .bind(s.bien_id)
            .bind(debut)
            .bind(fin)
            .bind(a.user_id)
            .bind(&intitule)
            .execute(&mut *t)
            .await;
        if let Err(e) = ins {
            // 23P01 : violation de la contrainte d'exclusion (plage déjà prise).
            let chevauche = e
                .as_database_error()
                .and_then(|d| d.code())
                .is_some_and(|c| c == "23P01");
            return Err(if chevauche {
                EntDbError::Refus(RefusMetier::Conflit, "Ce matériel est déjà réservé sur ce créneau : choisissez une autre heure.")
            } else {
                db(e)
            });
        }
        let v = reservation(&mut t, a, id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Planning des réservations confirmées d'un bien (ou de tous) à partir d'aujourd'hui (tout le personnel).
    pub async fn materiel_reservations(
        &self,
        a: &Acteur<'_>,
        bien_id: Option<Uuid>,
        seulement_miennes: bool,
    ) -> Result<Vec<ReservationVue>, EntDbError> {
        let gerer = self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        let mut l = sqlx::query_as::<_, ReservationVue>(&format!(
            "{SELECT_RESERVATION} WHERE r.etablissement_id = $1 AND r.statut = 'confirmee' AND r.fin > now()
               AND ($3::uuid IS NULL OR r.bien_id = $3) AND (NOT $4 OR r.demandeur_user_id = $2)
             ORDER BY r.debut LIMIT 500"
        ))
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .bind(bien_id)
        .bind(seulement_miennes)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        // L'intitulé est un texte libre (« Mme X, 4B ») : seul son auteur ou un gestionnaire le lit.
        for r in l.iter_mut().filter(|r| !r.mienne && !gerer) {
            r.intitule = "Occupé".to_string();
        }
        Ok(l)
    }

    /// Annule une réservation : celle de l'acteur, ou n'importe laquelle pour un gestionnaire.
    pub async fn materiel_reservation_annuler(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<ReservationVue, EntDbError> {
        let gerer = self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        let (demandeur, statut): (Uuid, String) = sqlx::query_as(
            "SELECT demandeur_user_id, statut FROM ent_materiel_reservation WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if demandeur != a.user_id && !gerer {
            return Err(interdit());
        }
        if statut != "confirmee" {
            return Err(conflit());
        }
        sqlx::query("UPDATE ent_materiel_reservation SET statut = 'annulee', annule_par_user_id = $3, annule_le = now(), version = version + 1 WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id)
            .bind(id)
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        let v = reservation(&mut t, a, id).await?;
        t.commit().await.map_err(db)?;
        Ok(v)
    }
}

async fn reservation(
    c: &mut sqlx::PgConnection,
    a: &Acteur<'_>,
    id: Uuid,
) -> Result<ReservationVue, EntDbError> {
    sqlx::query_as::<_, ReservationVue>(&format!(
        "{SELECT_RESERVATION} WHERE r.etablissement_id = $1 AND r.id = $3"
    ))
    .bind(a.etablissement_id)
    .bind(a.user_id)
    .bind(id)
    .fetch_optional(c)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

#[cfg(test)]
mod tests {
    use super::regles::*;
    use chrono::{Duration, TimeZone, Utc};

    #[test]
    fn plage_bornee_et_pas_dans_le_passe() {
        let n = Utc.with_ymd_and_hms(2026, 12, 9, 8, 0, 0).unwrap();
        assert!(plage_valide(
            n + Duration::hours(1),
            n + Duration::hours(3),
            n
        ));
        assert!(plage_valide(
            n - Duration::minutes(3),
            n + Duration::hours(1),
            n
        ));
        assert!(!plage_valide(
            n - Duration::hours(1),
            n + Duration::hours(1),
            n
        ));
        assert!(!plage_valide(
            n + Duration::hours(2),
            n + Duration::hours(2),
            n
        ));
        assert!(!plage_valide(
            n + Duration::hours(2),
            n + Duration::hours(1),
            n
        ));
        assert!(plage_valide(n, n + Duration::days(14), n));
        assert!(!plage_valide(
            n,
            n + Duration::days(14) + Duration::minutes(1),
            n
        ));
    }

    #[test]
    fn seul_un_bien_en_service_et_marque_se_reserve() {
        assert!(reservable("en_service", true));
        assert!(!reservable("en_service", false));
        assert!(!reservable("en_reparation", true));
        assert!(!reservable("perdu", true));
        assert!(!reservable("reforme", true));
    }
}
