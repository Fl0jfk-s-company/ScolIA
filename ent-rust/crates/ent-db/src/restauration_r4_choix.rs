//! Socle 40, lot R4 (suite) : choix du plat (RES-104, RES-144, S-4011), indisponibilité de la réservation qui prolonge
//! les heures limites (RES-111, R-RS28) et rappel « rien de réservé pour la semaine prochaine » (RES-148).
//!
//! Le plat par défaut est la ligne « par défaut » du menu publié, sinon l'option A, sinon le premier plat. Heures de Paris.

use std::collections::HashMap;

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, Timelike, Utc};
use domain_eleve::{DomainError, StatutDroit};
use serde::Serialize;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

fn refus(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, m)
}

/// R-RS28 : une indisponibilité qui touche la veille d'une heure limite la repousse de sa durée.
pub(crate) fn prolonger(
    limite: NaiveDateTime,
    incidents: &[(NaiveDateTime, NaiveDateTime)],
) -> NaiveDateTime {
    let mut l = limite;
    for (debut, fin) in incidents {
        if *debut < l && *fin > l - Duration::hours(24) {
            l += *fin - *debut;
        }
    }
    l
}

pub(crate) async fn incidents(
    conn: &mut PgConnection,
    etab: Uuid,
    du: NaiveDate,
) -> Result<Vec<(NaiveDateTime, NaiveDateTime)>, EntDbError> {
    sqlx::query_as(
        "SELECT debut, fin FROM ent_repas_incident WHERE etablissement_id = $1 AND fin >= $2 ORDER BY debut",
    )
    .bind(etab)
    .bind(du - Duration::days(14))
    .fetch_all(conn)
    .await
    .map_err(db)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlatChoix {
    pub id: Uuid,
    pub libelle: String,
    pub vegetarien: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ChoixJour {
    pub jour: NaiveDate,
    pub activite_id: Uuid,
    pub service: String,
    pub plats: Vec<PlatChoix>,
    pub choisi: Option<Uuid>,
    pub defaut: Uuid,
    pub limite: NaiveDateTime,
    pub modifiable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrevisionPlat {
    pub plat_id: Uuid,
    pub libelle: String,
    pub par_defaut: bool,
    pub nb_choix: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct IncidentReservation {
    pub id: Uuid,
    pub debut: NaiveDateTime,
    pub fin: NaiveDateTime,
    pub motif: String,
}

/// Plats (catégorie « plat ») du menu publié, dans l'ordre du menu.
async fn plats_du_menu(
    conn: &mut PgConnection,
    etab: Uuid,
    activite: Uuid,
    jour: NaiveDate,
) -> Result<Vec<PlatChoix>, EntDbError> {
    let l = sqlx::query(
        "SELECT p.id, p.libelle, p.vegetarien FROM ent_repas_menu m
           JOIN ent_repas_menu_version v ON v.etablissement_id = m.etablissement_id AND v.menu_id = m.id AND v.etat = 'publie'
           JOIN ent_repas_menu_ligne l ON l.etablissement_id = v.etablissement_id AND l.menu_version_id = v.id
           JOIN ent_repas_plat p ON p.etablissement_id = l.etablissement_id AND p.id = l.plat_id AND p.categorie = 'plat'
          LEFT JOIN ent_repas_menu_option o ON o.etablissement_id = l.etablissement_id AND o.id = l.option_id
          WHERE m.etablissement_id = $1 AND m.activite_id = $2 AND m.jour = $3
          ORDER BY CASE o.code WHEN 'defaut' THEN 0 WHEN 'a' THEN 1 ELSE 2 END, l.rang",
    )
    .bind(etab)
    .bind(activite)
    .bind(jour)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|r| PlatChoix {
            id: r.get("id"),
            libelle: r.get("libelle"),
            vegetarien: r.get("vegetarien"),
        })
        .collect())
}

impl PgEnt {
    /// Les jours où l'élève mange et où le menu propose plusieurs plats.
    #[allow(clippy::too_many_arguments)]
    pub async fn repas_choix_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        du: NaiveDate,
        au: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<ChoixJour>, EntDbError> {
        let personnel = Self::role_can_manage_repas(role);
        let jours = self
            .repas_calendrier_for_actor(etab, acteur, role, eleve, du, au, maintenant)
            .await?;
        let paris = domain_eleve::heure_paris(maintenant);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let coupures = incidents(&mut tx, etab, du).await?;
        let mut v = Vec::new();
        for j in jours {
            // Il mange : repas du forfait non dispensé, ou réservation active.
            if j.statut != "du" && j.reservation_id.is_none() {
                continue;
            }
            let plats = plats_du_menu(&mut tx, etab, j.activite_id, j.jour).await?;
            if plats.len() < 2 {
                continue;
            }
            let choisi: Option<Uuid> = sqlx::query_scalar(
                "SELECT plat_id FROM ent_repas_choix_plat
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND activite_id = $3 AND jour = $4",
            )
            .bind(etab)
            .bind(eleve)
            .bind(j.activite_id)
            .bind(j.jour)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            // La veille (S-4011) ; la restauration : jusqu'au jour même.
            let limite = prolonger(
                domain_eleve::limite_reservation(j.jour, None, true),
                &coupures,
            );
            let modifiable = if personnel {
                j.jour >= paris.date()
            } else {
                paris < limite
            };
            // Un choix devenu absent du menu (plat remplacé) revient au défaut.
            let choisi = choisi.filter(|c| plats.iter().any(|p| p.id == *c));
            v.push(ChoixJour {
                jour: j.jour,
                activite_id: j.activite_id,
                service: j.service,
                defaut: plats[0].id,
                choisi,
                plats,
                limite,
                modifiable,
            });
        }
        Ok(v)
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn repas_choisir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        activite: Uuid,
        jour: NaiveDate,
        plat: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        // Le droit d'agir (un élève mineur qui ne gère pas ses repas ne choisit pas).
        self.repas_acces_eleve(etab, acteur, role, eleve, true)
            .await?;
        let c = self
            .repas_choix_for_actor(etab, acteur, role, eleve, jour, jour, maintenant)
            .await?
            .into_iter()
            .find(|c| c.activite_id == activite)
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        if !c.plats.iter().any(|p| p.id == plat) {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        if !c.modifiable {
            return Err(refus("l'heure limite du choix est passée"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_repas_choix_plat (id, etablissement_id, eleve_id, activite_id, jour, plat_id, choisi_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7)
             ON CONFLICT (etablissement_id, eleve_id, activite_id, jour)
             DO UPDATE SET plat_id = excluded.plat_id, choisi_par = excluded.choisi_par, choisi_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(activite)
        .bind(jour)
        .bind(plat)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Les choix exprimés par plat, pour la cuisine (les autres repas prennent le plat par défaut).
    pub async fn repas_choix_previsions_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        activite: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<PrevisionPlat>, EntDbError> {
        if !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        let (_, ouverture) = self.repas_service(etab, activite).await?;
        let mangent: Vec<Uuid> = self
            .repas_eleves_du_jour(etab, activite, jour, ouverture)
            .await?
            .iter()
            .filter(|e| e.statut == StatutDroit::Du)
            .map(|e| e.eleve_id)
            .collect();
        let choix = self
            .repas_choix_comptes(etab, activite, jour, &mangent)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let plats = plats_du_menu(&mut tx, etab, activite, jour).await?;
        Ok(plats
            .into_iter()
            .enumerate()
            .map(|(i, p)| PrevisionPlat {
                nb_choix: choix.get(&p.id).copied().unwrap_or(0),
                plat_id: p.id,
                libelle: p.libelle,
                par_defaut: i == 0,
            })
            .collect())
    }

    /// Choix exprimés par plat, parmi les élèves qui mangent : le repas retiré ne compte plus.
    pub(crate) async fn repas_choix_comptes(
        &self,
        etab: Uuid,
        activite: Uuid,
        jour: NaiveDate,
        mangent: &[Uuid],
    ) -> Result<HashMap<Uuid, i64>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT plat_id, count(*) FROM ent_repas_choix_plat
              WHERE etablissement_id = $1 AND activite_id = $2 AND jour = $3 AND eleve_id = ANY($4)
              GROUP BY plat_id",
        )
        .bind(etab)
        .bind(activite)
        .bind(jour)
        .bind(mangent)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter().collect())
    }

    pub async fn repas_incident_declarer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        debut: NaiveDateTime,
        fin: NaiveDateTime,
        motif: &str,
    ) -> Result<(), EntDbError> {
        if !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        let motif = motif.trim();
        if motif.is_empty()
            || motif.chars().count() > 200
            || fin <= debut
            || fin - debut > Duration::days(7)
        {
            return Err(refus(
                "indiquez un début, une fin (sept jours au plus) et un motif",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_repas_incident (id, etablissement_id, debut, fin, motif, declare_par)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(debut)
        .bind(fin)
        .bind(motif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    pub async fn repas_incidents_for_actor(
        &self,
        etab: Uuid,
        role: &str,
    ) -> Result<Vec<IncidentReservation>, EntDbError> {
        if !Self::role_can_manage_repas(role) {
            return Err(EntDbError::Forbidden);
        }
        let l = sqlx::query(
            "SELECT id, debut, fin, motif FROM ent_repas_incident WHERE etablissement_id = $1 ORDER BY debut DESC LIMIT 50",
        )
        .bind(etab)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await.map_err(db)?)
        .await
        .map_err(db)?;
        Ok(l.into_iter()
            .map(|r| IncidentReservation {
                id: r.get("id"),
                debut: r.get("debut"),
                fin: r.get("fin"),
                motif: r.get("motif"),
            })
            .collect())
    }

    /// RES-148 : au jour choisi par l'établissement (jeudi par défaut), les familles (ou l'élève majeur) des habitués de la réservation qui n'ont rien réservé pour
    /// la semaine suivante reçoivent un rappel (une fois ; désactivable par l'établissement et par les préférences).
    pub async fn repas_rappels_reservation_a(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let paris = domain_eleve::heure_paris(maintenant);
        let jour = paris.date();
        if paris.hour() < 8 {
            return Ok(0);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !crate::structure_etab::structure::booleen(
            &mut tx,
            etab,
            "restauration.rappel_reservation",
        )
        .await?
        {
            return Ok(0);
        }
        let choisi = crate::structure_etab::structure::parametre(&mut tx, etab, "restauration.rappel_reservation_jour")
            .await?
            .as_i64()
            .unwrap_or(4);
        let Some(lundi) = lundi_du_rappel(jour, choisi) else {
            return Ok(0);
        };
        // Habitués : une réservation dans les six dernières semaines ; rien (ni réservation, ni forfait) la semaine
        // suivante.
        let eleves: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT r.eleve_id FROM ent_repas_reservation r
               JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
              WHERE r.etablissement_id = $1 AND r.annule_le IS NULL AND r.jour >= $2::date - 42 AND r.jour <= $2
                AND (e.date_sortie IS NULL OR e.date_sortie >= $3)
                AND NOT EXISTS (SELECT 1 FROM ent_repas_reservation s WHERE s.etablissement_id = r.etablissement_id
                      AND s.eleve_id = r.eleve_id AND s.annule_le IS NULL AND s.jour >= $3 AND s.jour < $3::date + 7)
                AND NOT EXISTS (SELECT 1 FROM ent_eleve_grille_repas g WHERE g.etablissement_id = r.etablissement_id
                      AND g.eleve_id = r.eleve_id AND g.date_debut < $3::date + 7 AND (g.date_fin IS NULL OR g.date_fin >= $3))",
        )
        .bind(etab)
        .bind(jour)
        .bind(lundi)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut total = 0;
        for eleve in eleves {
            let majeur =
                crate::eleve_photo::majeur_ou_emancipe_tx(&mut tx, etab, eleve, jour).await?;
            let comptes: Vec<Uuid> = sqlx::query_scalar(if majeur {
                "SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id IS NOT NULL"
            } else {
                "SELECT DISTINCT user_id FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND eleve_id = $2 AND autorite_parentale AND user_id IS NOT NULL"
            })
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let avis = Avis {
                etablissement_id: etab,
                kind: "restauration.rappel_reservation",
                titre: "Cantine : rien de réservé pour la semaine prochaine",
                corps: "Pensez à réserver les repas avant l'heure limite.",
                eleve_id: Some(eleve),
                objet_id: eleve,
                cle: format!("restauration.rappel:{eleve}:{lundi}"),
            };
            total += notifier_comptes(&mut tx, &avis, &comptes).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(total)
    }

    pub async fn repas_rappels_tache(&self) -> Result<usize, EntDbError> {
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("repas_rappels"),
        )
        .await
        .map_err(db)?
        {
            match self.repas_rappels_reservation_a(etab, Utc::now()).await {
                Ok(n) => total += n,
                Err(e) => {
                    tracing::warn!(nature = %crate::internat_sorties::nature_erreur(&e), "rappel de réservation non envoyé pour un établissement")
                }
            }
        }
        Ok(total)
    }
}

/// Lundi de la semaine suivante, si `jour` est le jour de rappel choisi (1 lundi … 7 dimanche).
fn lundi_du_rappel(jour: NaiveDate, choisi: i64) -> Option<NaiveDate> {
    let n = i64::from(jour.weekday().number_from_monday());
    (n == choisi).then(|| jour + Duration::days(8 - n))
}

#[cfg(test)]
mod tests_rappel {
    use super::*;

    #[test]
    fn le_rappel_part_au_jour_choisi_et_vise_le_lundi_suivant() {
        let j = |d| NaiveDate::from_ymd_opt(2027, 3, d).unwrap();
        // 4 mars 2027 : un jeudi ; 3 mars : un mercredi.
        assert_eq!(lundi_du_rappel(j(4), 4), Some(j(8)));
        assert_eq!(lundi_du_rappel(j(3), 4), None);
        assert_eq!(lundi_du_rappel(j(3), 3), Some(j(8)));
        assert_eq!(lundi_du_rappel(j(5), 5), Some(j(8)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(j: u32, h: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(2027, 3, j)
            .unwrap()
            .and_hms_opt(h, 0, 0)
            .unwrap()
    }

    #[test]
    fn une_panne_de_la_veille_repousse_l_heure_limite_de_sa_duree() {
        assert_eq!(prolonger(h(10, 18), &[(h(10, 14), h(10, 17))]), h(10, 21));
        // Ni une panne postérieure à l'heure limite, ni une panne ancienne.
        assert_eq!(prolonger(h(10, 18), &[(h(10, 19), h(10, 20))]), h(10, 18));
        assert_eq!(prolonger(h(10, 18), &[(h(2, 8), h(2, 12))]), h(10, 18));
    }
}
