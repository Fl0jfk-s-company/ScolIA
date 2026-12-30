//! Socle 40 (restauration), lot R1 — le droit au repas : services et formules, non-repas, calendrier des droits.
//!
//! * R-RS4 : horaires et jours d'ouverture sont des **réglages** du service, jamais des constantes ;
//! * R-RS5 : **une seule fonction de droit** (`domain_eleve::calculer_droit`) sert la prévision, le passage, la
//!   famille et la facture ; ce module ne fait que lui fournir ses entrées lues en base ;
//! * R-RS6 : les socles sources (sorties, stages, discipline, internat, absences) retirent des repas par le port
//!   [`PgEnt::retirer_repas`] / [`PgEnt::rendre_repas`], **idempotents** et à cause codée ;
//! * R-RS7 : jamais de motif libre.
//!
//! Limites assumées de R1 : la formule d'un élève est `forfait` quand une grille datée le couvre, sinon aucune
//! (réservations et tickets arrivent avec R4) ; une fermeture du calendrier qui ne couvre qu'une demi-journée en
//! bordure laisse le service ouvert.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Duration, NaiveDate, NaiveTime, Utc};
use domain_eleve::{
    calculer_droit, controle_jour_dispense, expliquer_droit, service_ouvert_le, CauseNonRepas,
    DispenseSource, Droit, EntreeDroit, FormuleCode, JoursMasque, PoserGrilleRepas, SourceNonRepas,
};
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::restauration_r0::refus_repas;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::TenantTx;

/// Plus longue période demandée en une fois (un an).
const PERIODE_MAX_JOURS: i64 = 366;

fn invalide(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, msg)
}

pub(crate) fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("restauration_r1", e))
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PointService {
    pub id: Uuid,
    pub libelle: String,
    pub actif: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FormuleRepas {
    pub id: Uuid,
    pub activite_id: Uuid,
    pub code: String,
    pub ouverte_dp: bool,
    pub ouverte_internes: bool,
    pub ouverte_externes: bool,
    pub ouverte_commensaux: bool,
    pub heure_limite_reservation: Option<NaiveTime>,
    pub veille: bool,
    pub heure_limite_annulation: Option<NaiveTime>,
    pub annulation_forfait_permise: bool,
}

#[derive(Debug, Clone)]
pub struct FormuleSaisie {
    pub activite_id: Uuid,
    pub code: FormuleCode,
    pub ouverte_dp: bool,
    pub ouverte_internes: bool,
    pub ouverte_externes: bool,
    pub ouverte_commensaux: bool,
    pub heure_limite_reservation: Option<NaiveTime>,
    pub veille: bool,
    pub heure_limite_annulation: Option<NaiveTime>,
    pub annulation_forfait_permise: bool,
}

/// Une ligne du calendrier des droits d'un élève : un jour, un service, un droit et sa phrase fixe.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LigneDroit {
    pub jour: NaiveDate,
    pub activite_id: Uuid,
    pub statut: &'static str,
    pub cause: Option<&'static str>,
    pub causes: Vec<&'static str>,
    pub explication: String,
}

/// Un non-repas posé par le personnel (secrétariat, vie scolaire) : cause codée, jamais de texte libre.
#[derive(Debug, Clone)]
pub struct NonRepasSaisi {
    pub eleve_id: Uuid,
    pub activite_id: Uuid,
    pub jour: NaiveDate,
    pub cause: CauseNonRepas,
}

/// Service lu pour le calcul : jours d'ouverture et code.
struct ServiceLu {
    id: Uuid,
    jours: JoursMasque,
}

impl PgEnt {
    fn exiger_gestion_repas(role: &str) -> Result<(), EntDbError> {
        if Self::role_can_manage_repas(role) {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Définit ou modifie un point de service (RES-101). Sans `id`, en crée un.
    pub async fn point_service_poser_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        id: Option<Uuid>,
        libelle: &str,
        actif: bool,
    ) -> Result<PointService, EntDbError> {
        Self::exiger_gestion_repas(role)?;
        let libelle = libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 120 {
            return Err(invalide("libellé du point de service : 1 à 120 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let row = match id {
            None => {
                sqlx::query(
                    "INSERT INTO ent_repas_point_service (id, etablissement_id, libelle, actif)
                 VALUES ($1, $2, $3, $4) RETURNING id, libelle, actif",
                )
                .bind(Uuid::new_v4())
                .bind(etablissement_id)
                .bind(libelle)
                .bind(actif)
                .fetch_one(&mut *tx)
                .await
            }
            Some(id) => sqlx::query(
                "UPDATE ent_repas_point_service SET libelle = $3, actif = $4, modifie_le = now()
                  WHERE etablissement_id = $1 AND id = $2 RETURNING id, libelle, actif",
            )
            .bind(etablissement_id)
            .bind(id)
            .bind(libelle)
            .bind(actif)
            .fetch_one(&mut *tx)
            .await,
        };
        let row = match row {
            Ok(r) => r,
            Err(sqlx::Error::Database(d)) if d.is_unique_violation() => {
                return Err(EntDbError::Refus(
                    RefusMetier::Conflit,
                    "ce point de service existe déjà",
                ));
            }
            Err(e) => return Err(db(e)),
        };
        tx.commit().await.map_err(db)?;
        Ok(PointService {
            id: row.get("id"),
            libelle: row.get("libelle"),
            actif: row.get("actif"),
        })
    }

    pub async fn points_service_lister(
        &self,
        etablissement_id: Uuid,
    ) -> Result<Vec<PointService>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let rows = sqlx::query(
            "SELECT id, libelle, actif FROM ent_repas_point_service WHERE etablissement_id = $1 ORDER BY libelle",
        )
        .bind(etablissement_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| PointService {
                id: r.get("id"),
                libelle: r.get("libelle"),
                actif: r.get("actif"),
            })
            .collect())
    }

    /// Horaires et jours d'ouverture d'un service (RES-100) : réglages, jamais des constantes (R-RS4).
    pub async fn service_horaires_poser_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        activite_id: Uuid,
        horaires: Option<(NaiveTime, NaiveTime)>,
        jours: JoursMasque,
    ) -> Result<(), EntDbError> {
        Self::exiger_gestion_repas(role)?;
        if jours.aucun() {
            return Err(invalide(
                "un service est ouvert au moins un jour par semaine",
            ));
        }
        if let Some((d, f)) = horaires {
            if f <= d {
                return Err(invalide("l'heure de fin suit l'heure de début"));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_repas_activite
                SET heure_debut = $3, heure_fin = $4,
                    ouvert_lun = $5, ouvert_mar = $6, ouvert_mer = $7, ouvert_jeu = $8, ouvert_ven = $9,
                    ouvert_sam = $10, ouvert_dim = $11, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etablissement_id)
        .bind(activite_id)
        .bind(horaires.map(|h| h.0))
        .bind(horaires.map(|h| h.1))
        .bind(jours.lun)
        .bind(jours.mar)
        .bind(jours.mer)
        .bind(jours.jeu)
        .bind(jours.ven)
        .bind(jours.sam)
        .bind(jours.dim)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Pose (ou remplace) la formule d'un service pour un code donné (RES-102).
    pub async fn formule_poser_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        f: FormuleSaisie,
    ) -> Result<FormuleRepas, EntDbError> {
        Self::exiger_gestion_repas(role)?;
        if f.code != FormuleCode::Reservation && (f.heure_limite_reservation.is_some() || f.veille)
        {
            return Err(invalide(
                "heure limite de réservation : réservée à la formule « réservation »",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let row = sqlx::query(
            "INSERT INTO ent_repas_formule (id, etablissement_id, activite_id, code, ouverte_dp, ouverte_internes,
                    ouverte_externes, ouverte_commensaux, heure_limite_reservation, veille, heure_limite_annulation,
                    annulation_forfait_permise)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12)
             ON CONFLICT (etablissement_id, activite_id, code) DO UPDATE SET
                    ouverte_dp = EXCLUDED.ouverte_dp, ouverte_internes = EXCLUDED.ouverte_internes,
                    ouverte_externes = EXCLUDED.ouverte_externes, ouverte_commensaux = EXCLUDED.ouverte_commensaux,
                    heure_limite_reservation = EXCLUDED.heure_limite_reservation, veille = EXCLUDED.veille,
                    heure_limite_annulation = EXCLUDED.heure_limite_annulation,
                    annulation_forfait_permise = EXCLUDED.annulation_forfait_permise, modifie_le = now()
             RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(etablissement_id)
        .bind(f.activite_id)
        .bind(f.code.as_str())
        .bind(f.ouverte_dp)
        .bind(f.ouverte_internes)
        .bind(f.ouverte_externes)
        .bind(f.ouverte_commensaux)
        .bind(f.heure_limite_reservation)
        .bind(f.veille)
        .bind(f.heure_limite_annulation)
        .bind(f.annulation_forfait_permise)
        .fetch_one(&mut *tx)
        .await;
        let id: Uuid = match row {
            Ok(r) => r.get("id"),
            Err(sqlx::Error::Database(d)) if d.is_foreign_key_violation() => {
                return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
            }
            Err(e) => return Err(db(e)),
        };
        tx.commit().await.map_err(db)?;
        Ok(FormuleRepas {
            id,
            activite_id: f.activite_id,
            code: f.code.as_str().to_string(),
            ouverte_dp: f.ouverte_dp,
            ouverte_internes: f.ouverte_internes,
            ouverte_externes: f.ouverte_externes,
            ouverte_commensaux: f.ouverte_commensaux,
            heure_limite_reservation: f.heure_limite_reservation,
            veille: f.veille,
            heure_limite_annulation: f.heure_limite_annulation,
            annulation_forfait_permise: f.annulation_forfait_permise,
        })
    }

    pub async fn formules_lister(
        &self,
        etablissement_id: Uuid,
    ) -> Result<Vec<FormuleRepas>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let rows = sqlx::query(
            "SELECT id, activite_id, code, ouverte_dp, ouverte_internes, ouverte_externes, ouverte_commensaux,
                    heure_limite_reservation, veille, heure_limite_annulation, annulation_forfait_permise
               FROM ent_repas_formule WHERE etablissement_id = $1 ORDER BY activite_id, code",
        )
        .bind(etablissement_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| FormuleRepas {
                id: r.get("id"),
                activite_id: r.get("activite_id"),
                code: r.get("code"),
                ouverte_dp: r.get("ouverte_dp"),
                ouverte_internes: r.get("ouverte_internes"),
                ouverte_externes: r.get("ouverte_externes"),
                ouverte_commensaux: r.get("ouverte_commensaux"),
                heure_limite_reservation: r.get("heure_limite_reservation"),
                veille: r.get("veille"),
                heure_limite_annulation: r.get("heure_limite_annulation"),
                annulation_forfait_permise: r.get("annulation_forfait_permise"),
            })
            .collect())
    }

    /// **Port `retirer_repas`** (RES-131, R-RS6) : retire les repas d'un élève sur `du..=au` pour une cause codée
    /// venue d'un socle source, sur les services de repas actifs (midi et soir ; ni étude ni garderie). Idempotent : rejouer le même fait ne crée rien. Renvoie le nombre de lignes créées.
    /// Appelé par le système (sorties, stages, discipline, internat…), jamais par un utilisateur : pas de droit
    /// de rôle ici, l'appelant est un service du cœur.
    pub async fn retirer_repas(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        du: NaiveDate,
        au: NaiveDate,
        cause: CauseNonRepas,
        source: SourceNonRepas,
        source_id: Option<Uuid>,
    ) -> Result<u64, EntDbError> {
        if !source.automatique() {
            return Err(invalide(
                "retirer_repas : réservé aux faits des autres socles",
            ));
        }
        if au < du || (au - du).num_days() >= PERIODE_MAX_JOURS {
            return Err(invalide("période invalide (un an au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let n = sqlx::query(
            "INSERT INTO ent_repas_non_repas
                    (id, etablissement_id, eleve_id, activite_id, jour, cause, source_socle, source_id)
             SELECT gen_random_uuid(), a.etablissement_id, $2, a.id, j::date, $5, $6, $7
               FROM ent_repas_activite a, generate_series($3::date, $4::date, interval '1 day') j
              WHERE a.etablissement_id = $1 AND a.actif AND a.kind IN ('midi', 'soir')
             ON CONFLICT DO NOTHING",
        )
        .bind(etablissement_id)
        .bind(eleve_id)
        .bind(du)
        .bind(au)
        .bind(cause.as_str())
        .bind(source.as_str())
        .bind(source_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Réciproque de [`PgEnt::retirer_repas`] : le fait source disparaît (sortie annulée, exclusion levée) ; les
    /// non-repas qu'il avait posés sont annulés, jamais supprimés. Idempotent.
    pub async fn rendre_repas(
        &self,
        etablissement_id: Uuid,
        source: SourceNonRepas,
        source_id: Uuid,
        eleve_id: Option<Uuid>,
    ) -> Result<u64, EntDbError> {
        if !source.automatique() {
            return Err(invalide(
                "rendre_repas : réservé aux faits des autres socles",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_repas_non_repas SET annule_le = now()
              WHERE etablissement_id = $1 AND source_socle = $2 AND source_id = $3 AND annule_le IS NULL
                AND ($4::uuid IS NULL OR eleve_id = $4)",
        )
        .bind(etablissement_id)
        .bind(source.as_str())
        .bind(source_id)
        .bind(eleve_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Non-repas posé par le personnel de gestion (RES-126) : cause codée, jour dans le délai de saisie a
    /// posteriori, jamais de texte libre. Idempotent pour la même cause.
    pub async fn non_repas_poser_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        saisi: NonRepasSaisi,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        Self::exiger_gestion_repas(role)?;
        controle_jour_dispense(
            DispenseSource::Staff,
            saisi.jour,
            maintenant,
            domain_eleve::heure_limite_defaut(),
        )
        .map_err(refus_repas)?;
        if matches!(saisi.cause, CauseNonRepas::Fermeture) {
            return Err(invalide(
                "la fermeture vient du calendrier, elle ne se pose pas à la main",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let res = sqlx::query(
            "INSERT INTO ent_repas_non_repas
                    (id, etablissement_id, eleve_id, activite_id, jour, cause, source_socle, pose_par)
             VALUES ($1, $2, $3, $4, $5, $6, 'etablissement', $7)
             ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etablissement_id)
        .bind(saisi.eleve_id)
        .bind(saisi.activite_id)
        .bind(saisi.jour)
        .bind(saisi.cause.as_str())
        .bind(actor_user_id)
        .execute(&mut *tx)
        .await;
        match res {
            Ok(_) => {}
            Err(sqlx::Error::Database(d)) if d.is_foreign_key_violation() => {
                return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
            }
            Err(e) => return Err(db(e)),
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Annule un non-repas posé par le personnel (RES-127) : même délai que la pose.
    pub async fn non_repas_annuler_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        non_repas_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        Self::exiger_gestion_repas(role)?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let row = sqlx::query(
            "SELECT jour, source_socle FROM ent_repas_non_repas
              WHERE etablissement_id = $1 AND id = $2 AND annule_le IS NULL FOR UPDATE",
        )
        .bind(etablissement_id)
        .bind(non_repas_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(domain_eleve::DomainError::NotFound))?;
        let source: String = row.get("source_socle");
        if SourceNonRepas::parse(&source).is_some_and(SourceNonRepas::automatique) {
            return Err(EntDbError::Refus(
                RefusMetier::Interdit,
                "ce non-repas vient d'un autre module : il s'annule à la source",
            ));
        }
        let jour: NaiveDate = row.get("jour");
        controle_jour_dispense(
            DispenseSource::Staff,
            jour,
            maintenant,
            domain_eleve::heure_limite_defaut(),
        )
        .map_err(refus_repas)?;
        sqlx::query(
            "UPDATE ent_repas_non_repas SET annule_le = now(), annule_par = $3
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etablissement_id)
        .bind(non_repas_id)
        .bind(actor_user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Rétablit à la main un repas retiré (voyage, stage, exclusion calculés, ou saisie de l'établissement) : ce
    /// jour et ce service ne sont plus jamais retirés tout seuls pour cet élève (EQ035). Trace : une ligne annulée
    /// par la personne.
    pub async fn repas_retablir_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        actor_user_id: Uuid,
        eleve_id: Uuid,
        activite_id: Uuid,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        Self::exiger_gestion_repas(role)?;
        controle_jour_dispense(
            DispenseSource::Staff,
            jour,
            maintenant,
            domain_eleve::heure_limite_defaut(),
        )
        .map_err(refus_repas)?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        sqlx::query(
            "UPDATE ent_repas_non_repas SET annule_le = now(), annule_par = $5
              WHERE etablissement_id = $1 AND eleve_id = $2 AND activite_id = $3 AND jour = $4 AND annule_le IS NULL",
        )
        .bind(etablissement_id)
        .bind(eleve_id)
        .bind(activite_id)
        .bind(jour)
        .bind(actor_user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let res = sqlx::query(
            "INSERT INTO ent_repas_non_repas
                    (id, etablissement_id, eleve_id, activite_id, jour, cause, source_socle, pose_par, annule_le, annule_par)
             VALUES ($1, $2, $3, $4, $5, 'decision_etablissement', 'etablissement', $6, now(), $6)",
        )
        .bind(Uuid::new_v4())
        .bind(etablissement_id)
        .bind(eleve_id)
        .bind(activite_id)
        .bind(jour)
        .bind(actor_user_id)
        .execute(&mut *tx)
        .await;
        match res {
            Ok(_) => {}
            Err(sqlx::Error::Database(d)) if d.is_foreign_key_violation() => {
                return Err(EntDbError::Domain(domain_eleve::DomainError::NotFound));
            }
            Err(e) => return Err(db(e)),
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Non-repas actifs (tous socles) et jours de fermeture d'une période, pour la prévision de la cuisine.
    pub(crate) async fn non_repas_et_fermetures(
        &self,
        etablissement_id: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<(HashSet<(Uuid, Uuid, NaiveDate)>, Vec<NaiveDate>), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let retires: Vec<(Uuid, Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT eleve_id, activite_id, jour FROM ent_repas_non_repas_v
              WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3",
        )
        .bind(etablissement_id)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let fermetures = fermetures_restauration(&mut tx, etablissement_id, du, au).await?;
        Ok((retires.into_iter().collect(), fermetures))
    }

    /// **Calendrier des droits** d'un élève (RES-129, RES-130) : pour chaque jour de `du..=au` et chaque service
    /// actif, le droit calculé par la fonction unique et sa phrase fixe. `activite_id` restreint à un service.
    pub async fn droits_eleve(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        du: NaiveDate,
        au: NaiveDate,
        activite_id: Option<Uuid>,
    ) -> Result<Vec<LigneDroit>, EntDbError> {
        if au < du || (au - du).num_days() >= PERIODE_MAX_JOURS {
            return Err(invalide("période invalide (un an au plus)"));
        }
        let mut tx = TenantTx::begin_lecture_coherente(self.pool(), etablissement_id)
            .await
            .map_err(db)?;

        let services: Vec<ServiceLu> = sqlx::query(
            "SELECT id, ouvert_lun, ouvert_mar, ouvert_mer, ouvert_jeu, ouvert_ven, ouvert_sam, ouvert_dim
               FROM ent_repas_activite
              WHERE etablissement_id = $1 AND actif AND ($2::uuid IS NULL OR id = $2) ORDER BY code",
        )
        .bind(etablissement_id)
        .bind(activite_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| ServiceLu {
            id: r.get("id"),
            jours: JoursMasque {
                lun: r.get("ouvert_lun"),
                mar: r.get("ouvert_mar"),
                mer: r.get("ouvert_mer"),
                jeu: r.get("ouvert_jeu"),
                ven: r.get("ouvert_ven"),
                sam: r.get("ouvert_sam"),
                dim: r.get("ouvert_dim"),
            },
        })
        .collect();

        // Grilles (inscriptions datées) qui touchent la période.
        let grilles = sqlx::query(
            "SELECT activite_id, date_debut, date_fin, lun, mar, mer, jeu, ven, sam, dim
               FROM ent_eleve_grille_repas
              WHERE etablissement_id = $1 AND eleve_id = $2 AND date_debut <= $4 AND (date_fin IS NULL OR date_fin >= $3)",
        )
        .bind(etablissement_id)
        .bind(eleve_id)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut inscrit: HashMap<(Uuid, NaiveDate), ()> = HashMap::new();
        let mut jour = du;
        while jour <= au {
            for g in &grilles {
                let debut: NaiveDate = g.get("date_debut");
                let fin: Option<NaiveDate> = g.get("date_fin");
                let masque = JoursMasque {
                    lun: g.get("lun"),
                    mar: g.get("mar"),
                    mer: g.get("mer"),
                    jeu: g.get("jeu"),
                    ven: g.get("ven"),
                    sam: g.get("sam"),
                    dim: g.get("dim"),
                };
                if debut <= jour && fin.is_none_or(|f| f >= jour) && masque.actif_le(jour) {
                    inscrit.insert((g.get("activite_id"), jour), ());
                }
            }
            jour += Duration::days(1);
        }

        // Non-repas actifs : un seul flux (faits des socles + dispenses R0).
        let mut causes: HashMap<(Uuid, NaiveDate), Vec<CauseNonRepas>> = HashMap::new();
        for r in sqlx::query(
            "SELECT activite_id, jour, cause FROM ent_repas_non_repas_v
              WHERE etablissement_id = $1 AND eleve_id = $2 AND jour BETWEEN $3 AND $4",
        )
        .bind(etablissement_id)
        .bind(eleve_id)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        {
            let cause: String = r.get("cause");
            if let Some(c) = CauseNonRepas::parse(&cause) {
                causes
                    .entry((r.get("activite_id"), r.get("jour")))
                    .or_default()
                    .push(c);
            }
        }

        let passages: HashSet<(Uuid, NaiveDate)> = sqlx::query(
            "SELECT activite_id, jour FROM ent_repas_passage
              WHERE etablissement_id = $1 AND eleve_id = $2 AND jour BETWEEN $3 AND $4 AND NOT annule",
        )
        .bind(etablissement_id)
        .bind(eleve_id)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| (r.get("activite_id"), r.get("jour")))
        .collect();

        let reserves: HashSet<(Uuid, NaiveDate)> = sqlx::query(
            "SELECT activite_id, jour FROM ent_repas_reservation
              WHERE etablissement_id = $1 AND eleve_id = $2 AND jour BETWEEN $3 AND $4 AND annule_le IS NULL",
        )
        .bind(etablissement_id)
        .bind(eleve_id)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| (r.get("activite_id"), r.get("jour")))
        .collect();

        let fermetures = fermetures_restauration(&mut tx, etablissement_id, du, au).await?;
        drop(tx);

        let mut lignes = Vec::new();
        let mut jour = du;
        while jour <= au {
            for s in &services {
                let inscrit_ce_jour = inscrit.contains_key(&(s.id, jour));
                let entree = EntreeDroit {
                    formule: if inscrit_ce_jour {
                        Some(FormuleCode::Forfait)
                    } else if reserves.contains(&(s.id, jour)) {
                        Some(FormuleCode::Reservation)
                    } else {
                        None
                    },
                    service_ouvert: service_ouvert_le(s.jours, jour, &fermetures),
                    jour_inscrit: inscrit_ce_jour,
                    reservation_confirmee: reserves.contains(&(s.id, jour)),
                    causes: causes.get(&(s.id, jour)).cloned().unwrap_or_default(),
                    a_passe: passages.contains(&(s.id, jour)),
                };
                let d: Droit = calculer_droit(&entree);
                // Un jour sans aucun droit ni fait (week-end, hors inscription) n'est pas une ligne du calendrier.
                if matches!(d.statut, domain_eleve::StatutDroit::Rien)
                    && d.cause_principale.is_none()
                    && d.causes.is_empty()
                {
                    continue;
                }
                // Service simplement fermé ce jour-là pour tout le monde (nuit, week-end) : pas de ligne non plus,
                // sauf s'il est inscrit (une famille voit « pas de service » pour un jour inscrit).
                if matches!(d.statut, domain_eleve::StatutDroit::Rien)
                    && !inscrit_ce_jour
                    && !entree.a_passe
                {
                    continue;
                }
                lignes.push(LigneDroit {
                    jour,
                    activite_id: s.id,
                    statut: d.statut.as_str(),
                    cause: d.cause_principale.map(CauseNonRepas::as_str),
                    causes: d.causes.iter().map(|c| c.as_str()).collect(),
                    explication: expliquer_droit(&d),
                });
            }
            jour += Duration::days(1);
        }
        Ok(lignes)
    }

    /// Le droit d'un élève pour un jour et un service (le passage, la prévision et la facture appellent ceci).
    pub async fn droit_repas(
        &self,
        etablissement_id: Uuid,
        eleve_id: Uuid,
        activite_id: Uuid,
        jour: NaiveDate,
    ) -> Result<Option<LigneDroit>, EntDbError> {
        Ok(self
            .droits_eleve(etablissement_id, eleve_id, jour, jour, Some(activite_id))
            .await?
            .into_iter()
            .next())
    }
}

// ── EQ007 : jours de repas selon le régime ──────────────────────────────────────────────────────

/// Un élève dont les jours de repas ne vont pas avec son régime à la date demandée.
#[derive(Debug, Clone, serde::Serialize)]
pub struct EcartRegimeRepas {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    /// `externe`, `demi_pensionnaire`, `interne`, `interne_externe`.
    pub regime: &'static str,
    /// `sans_jours` (à poser), `a_retirer` (à clore), `atypique` (jours choisis à la main : jamais appliqué en lot).
    pub situation: &'static str,
    pub services: Vec<&'static str>,
}

/// Jours proposés (lun → dim) pour un service selon le régime : DP, tous les midis d'école ; interne, midis et
/// soirs du lundi soir au vendredi midi ; externe, aucun.
pub fn jours_proposes(regime: domain_eleve::RegimeCode, service: &str) -> [bool; 7] {
    use domain_eleve::RegimeCode as R;
    let semaine = [true, true, true, true, true, false, false];
    let soirs = [true, true, true, true, false, false, false];
    match (regime, service) {
        (R::Externe, _) => [false; 7],
        (_, "midi") => semaine,
        (R::Interne, "soir") => soirs,
        _ => [false; 7],
    }
}

#[derive(sqlx::FromRow)]
struct LigneRegime {
    id: Uuid,
    nom: String,
    prenom: String,
    classe: Option<String>,
    regime: Option<String>,
}

#[derive(sqlx::FromRow)]
struct LigneGrille {
    eleve_id: Uuid,
    activite_id: Uuid,
    kind: String,
    lun: bool,
    mar: bool,
    mer: bool,
    jeu: bool,
    ven: bool,
    sam: bool,
    dim: bool,
}

struct Situation {
    ecart: EcartRegimeRepas,
    /// Services à poser (kind, jours) et activités à clore.
    a_poser: Vec<(&'static str, [bool; 7])>,
    a_clore: Vec<Uuid>,
}

impl PgEnt {
    async fn situations_regime(
        &self,
        etab: Uuid,
        date: NaiveDate,
    ) -> Result<Vec<Situation>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actifs: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT kind FROM ent_repas_activite WHERE etablissement_id = $1 AND actif AND kind IN ('midi','soir')",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let eleves: Vec<LigneRegime> = sqlx::query_as(
            "SELECT id, nom, prenom, classe, regime FROM ent_eleve
              WHERE etablissement_id = $1 AND (date_sortie IS NULL OR date_sortie >= $2)
              ORDER BY classe, nom, prenom, id",
        )
        .bind(etab)
        .bind(date)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let grilles: Vec<LigneGrille> = sqlx::query_as(
            "SELECT g.eleve_id, g.activite_id, a.kind, g.lun, g.mar, g.mer, g.jeu, g.ven, g.sam, g.dim
               FROM ent_eleve_grille_repas g
               JOIN ent_repas_activite a ON a.etablissement_id = g.etablissement_id AND a.id = g.activite_id
              WHERE g.etablissement_id = $1 AND g.date_debut <= $2 AND (g.date_fin IS NULL OR g.date_fin >= $2)
                AND a.kind IN ('midi','soir')",
        )
        .bind(etab)
        .bind(date)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut par_eleve: HashMap<Uuid, Vec<LigneGrille>> = HashMap::new();
        for g in grilles {
            par_eleve.entry(g.eleve_id).or_default().push(g);
        }
        let mut v = Vec::new();
        for e in eleves {
            // Régime inconnu : on ne devine pas.
            let Some(regime) = e
                .regime
                .as_deref()
                .and_then(domain_eleve::RegimeCode::depuis_texte)
            else {
                continue;
            };
            let vides = Vec::new();
            let actuelles = par_eleve.get(&e.id).unwrap_or(&vides);
            let (mut a_poser, mut a_clore, mut services) = (Vec::new(), Vec::new(), Vec::new());
            let mut atypique = false;
            for kind in ["midi", "soir"] {
                if !actifs.iter().any(|k| k == kind) {
                    continue;
                }
                let voulu = jours_proposes(regime, kind);
                let du_kind: Vec<&LigneGrille> =
                    actuelles.iter().filter(|g| g.kind == kind).collect();
                let mut actuel = [false; 7];
                for g in &du_kind {
                    for (i, j) in [g.lun, g.mar, g.mer, g.jeu, g.ven, g.sam, g.dim]
                        .into_iter()
                        .enumerate()
                    {
                        actuel[i] |= j;
                    }
                }
                let (veut, a) = (voulu.contains(&true), actuel.contains(&true));
                if veut && !a {
                    a_poser.push((kind, voulu));
                } else if !veut && a {
                    a_clore.extend(du_kind.iter().map(|g| g.activite_id));
                } else if veut && a && actuel != voulu {
                    atypique = true;
                } else {
                    continue;
                }
                services.push(kind);
            }
            if services.is_empty() {
                continue;
            }
            let situation = if atypique {
                "atypique"
            } else if a_clore.is_empty() {
                "sans_jours"
            } else {
                "a_retirer"
            };
            v.push(Situation {
                ecart: EcartRegimeRepas {
                    eleve_id: e.id,
                    nom: e.nom,
                    prenom: e.prenom,
                    classe: e.classe,
                    regime: regime.as_str(),
                    situation,
                    services,
                },
                a_poser,
                a_clore,
            });
        }
        Ok(v)
    }

    /// Pose les services attendus du régime (jamais un retrait) pour les élèves donnés, sans acteur (tâche système).
    pub(crate) async fn repas_poser_selon_regime(
        &self,
        etab: Uuid,
        eleves: &[Uuid],
        date: NaiveDate,
    ) -> Result<usize, EntDbError> {
        let choisis: HashSet<Uuid> = eleves.iter().copied().collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let services: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT ON (kind) id, kind FROM ent_repas_activite
              WHERE etablissement_id = $1 AND actif AND kind IN ('midi','soir') ORDER BY kind, code, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut n = 0;
        for s in self.situations_regime(etab, date).await? {
            if s.ecart.situation != "sans_jours" || !choisis.contains(&s.ecart.eleve_id) {
                continue;
            }
            for (kind, j) in &s.a_poser {
                let Some((activite_id, _)) = services.iter().find(|a| a.1 == *kind) else {
                    continue;
                };
                self.poser_grille_repas(PoserGrilleRepas {
                    etablissement_id: etab,
                    eleve_id: s.ecart.eleve_id,
                    activite_id: *activite_id,
                    jours: JoursMasque {
                        lun: j[0],
                        mar: j[1],
                        mer: j[2],
                        jeu: j[3],
                        ven: j[4],
                        sam: j[5],
                        dim: j[6],
                    },
                    date_debut: date,
                    actor_user_id: None,
                })
                .await?;
            }
            n += 1;
        }
        Ok(n)
    }

    /// Les élèves dont les jours de repas ne vont pas avec leur régime (lecture seule).
    pub async fn repas_ecarts_regime_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        date: NaiveDate,
    ) -> Result<Vec<EcartRegimeRepas>, EntDbError> {
        Self::exiger_gestion_repas(role)?;
        Ok(self
            .situations_regime(etab, date)
            .await?
            .into_iter()
            .map(|s| s.ecart)
            .collect())
    }

    /// Applique le régime aux élèves confirmés par le secrétariat (un geste, en lot). Les jours choisis à la main
    /// (`atypique`) ne sont jamais touchés. Renvoie le nombre d'élèves mis à jour.
    pub async fn repas_appliquer_regime_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        actor_user_id: Uuid,
        eleve_ids: Vec<Uuid>,
        date: NaiveDate,
    ) -> Result<usize, EntDbError> {
        Self::exiger_gestion_repas(role)?;
        if eleve_ids.is_empty() || eleve_ids.len() > 3000 {
            return Err(invalide("choisissez entre 1 et 3000 élèves"));
        }
        let choisis: HashSet<Uuid> = eleve_ids.into_iter().collect();
        let services: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT ON (kind) id, kind FROM ent_repas_activite
              WHERE etablissement_id = $1 AND actif AND kind IN ('midi','soir') ORDER BY kind, code, id",
        )
        .bind(etab)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        let mut n = 0;
        for s in self.situations_regime(etab, date).await? {
            if s.ecart.situation == "atypique" || !choisis.contains(&s.ecart.eleve_id) {
                continue;
            }
            for (kind, j) in &s.a_poser {
                let Some((activite_id, _)) = services.iter().find(|a| a.1 == *kind) else {
                    continue;
                };
                self.poser_grille_repas(PoserGrilleRepas {
                    etablissement_id: etab,
                    eleve_id: s.ecart.eleve_id,
                    activite_id: *activite_id,
                    jours: JoursMasque {
                        lun: j[0],
                        mar: j[1],
                        mer: j[2],
                        jeu: j[3],
                        ven: j[4],
                        sam: j[5],
                        dim: j[6],
                    },
                    date_debut: date,
                    actor_user_id: Some(actor_user_id.to_string()),
                })
                .await?;
            }
            for activite in &s.a_clore {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                // La grille commencée avant la date s'arrête la veille ; celle qui commence ce jour-là ou après disparaît.
                sqlx::query(
                    "UPDATE ent_eleve_grille_repas SET date_fin = $4::date - 1
                      WHERE etablissement_id = $1 AND eleve_id = $2 AND activite_id = $3 AND date_debut < $4
                        AND (date_fin IS NULL OR date_fin >= $4)",
                )
                .bind(etab)
                .bind(s.ecart.eleve_id)
                .bind(activite)
                .bind(date)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                sqlx::query(
                    "DELETE FROM ent_eleve_grille_repas
                      WHERE etablissement_id = $1 AND eleve_id = $2 AND activite_id = $3 AND date_debut >= $4",
                )
                .bind(etab)
                .bind(s.ecart.eleve_id)
                .bind(activite)
                .bind(date)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                tx.commit().await.map_err(db)?;
            }
            n += 1;
        }
        Ok(n)
    }
}

/// Jours de fermeture de la restauration lus au calendrier du socle 5  : vacances, jours fériés, ponts, fermetures, sans cours ni élèves, pour tout l'établissement
/// ou ciblant la restauration. Le début d'après-midi et la fin de matinée en bordure ne ferment rien.
pub(crate) async fn fermetures_restauration(
    tx: &mut TenantTx<'static>,
    etablissement_id: Uuid,
    du: NaiveDate,
    au: NaiveDate,
) -> Result<Vec<NaiveDate>, EntDbError> {
    let mut v: Vec<NaiveDate> = Vec::new();
    let evenements = sqlx::query(
        "SELECT e.du, e.au, e.du_demi, e.au_demi, e.services_touches
           FROM ent_calendrier_evenement e
          WHERE e.etablissement_id = $1 AND e.annule_le IS NULL AND e.du <= $3 AND e.au >= $2
            AND e.type IN ('vacances', 'ferie', 'pont', 'fermeture', 'fermeture_exceptionnelle')
            AND e.effet IN ('sans_cours', 'sans_eleves')
            AND (NOT EXISTS (SELECT 1 FROM ent_calendrier_cible c
                              WHERE c.etablissement_id = e.etablissement_id AND c.evenement_id = e.id)
                 OR EXISTS (SELECT 1 FROM ent_calendrier_cible c
                             WHERE c.etablissement_id = e.etablissement_id AND c.evenement_id = e.id
                               AND c.service = 'restauration'))",
    )
    .bind(etablissement_id)
    .bind(du)
    .bind(au)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    for e in &evenements {
        let (d0, d1): (NaiveDate, NaiveDate) = (e.get("du"), e.get("au"));
        let du_demi: Option<String> = e.get("du_demi");
        let au_demi: Option<String> = e.get("au_demi");
        let touches: Vec<String> = e.get("services_touches");
        let mut j = d0.max(du);
        while j <= d1.min(au) {
            let demi_debut = j == d0 && du_demi.as_deref() == Some("apres_midi");
            let demi_fin = j == d1 && au_demi.as_deref() == Some("matin");
            if !demi_debut && !demi_fin {
                // `services_touches` vide : tout l'établissement ; sinon la restauration doit en faire partie.
                if touches.is_empty() || touches.iter().any(|s| s == "restauration") {
                    v.push(j);
                }
            }
            j += Duration::days(1);
        }
    }
    let anciennes = sqlx::query(
        "SELECT debut, fin FROM ent_periode_vacances WHERE etablissement_id = $1 AND debut <= $3 AND fin >= $2",
    )
    .bind(etablissement_id)
    .bind(du)
    .bind(au)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)?;
    for p in &anciennes {
        let (d0, d1): (NaiveDate, NaiveDate) = (p.get("debut"), p.get("fin"));
        let mut j = d0.max(du);
        while j <= d1.min(au) {
            v.push(j);
            j += Duration::days(1);
        }
    }
    Ok(v)
}
