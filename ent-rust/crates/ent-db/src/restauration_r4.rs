//! Socle 40, lot R4 : ce que la famille voit et fait sur les repas. Le **calendrier** dit, pour chaque jour et chaque
//! service, ce qui est compté et pourquoi (droit unique du lot R1) et ce que l'on peut encore changer : réserver un
//! repas (formule « réservation »), annuler sa réservation, ou prévenir qu'un repas du forfait ne sera pas pris
//! (dispense du lot R0). Les heures limites sont en heure de Paris ; rien ne se supprime.

use chrono::{DateTime, Duration, NaiveDate, NaiveDateTime, Utc};
use domain_eleve::{DomainError, FormuleCode, RegimeCode, limite_reservation};
use ent_auth::Role;
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::restauration_r1::{FormuleRepas, fermetures_restauration};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Nombre de jours d'un calendrier demandé (neuf semaines).
pub const CALENDRIER_MAX_JOURS: i64 = 63;
/// Jours réservés en une fois (« tous les mardis » d'un trimestre).
pub const RESERVATIONS_MAX: usize = 40;

/// Une ligne du calendrier des repas.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JourRepas {
    pub jour: NaiveDate,
    pub activite_id: Uuid,
    pub service: String,
    /// `du`, `non_du`, `hors_droit` ou `rien`.
    pub statut: String,
    pub explication: String,
    /// `forfait`, `reservation` ou aucune.
    pub formule: Option<String>,
    pub peut_reserver: bool,
    pub reservation_id: Option<Uuid>,
    pub peut_annuler_reservation: bool,
    /// Repas du forfait que l'on peut annoncer comme non pris.
    pub peut_prevenir: bool,
    pub dispense_id: Option<Uuid>,
    pub peut_reprendre: bool,
    /// Jusqu'à quand le geste proposé est possible (heure de Paris).
    pub limite: Option<NaiveDateTime>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ResultatReservation {
    pub jour: NaiveDate,
    pub reservee: bool,
    pub motif: Option<String>,
}

fn refus(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, m)
}

fn formule_ouverte(f: &FormuleRepas, regime: Option<RegimeCode>) -> bool {
    match regime {
        Some(RegimeCode::Interne | RegimeCode::InterneExterne) => f.ouverte_internes,
        Some(RegimeCode::DemiPensionnaire) => f.ouverte_dp,
        _ => f.ouverte_externes,
    }
}

/// Ce que la fonction de calendrier sait d'un élève et d'un service.
struct Contexte {
    formules: Vec<FormuleRepas>,
    regime: Option<RegimeCode>,
    fermetures: Vec<NaiveDate>,
    /// `(service, jour)` où l'élève est inscrit au forfait.
    inscrit: std::collections::HashSet<(Uuid, NaiveDate)>,
    entree: Option<NaiveDate>,
    sortie: Option<NaiveDate>,
    /// Indisponibilités de la réservation (R-RS28) : elles repoussent les heures limites.
    coupures: Vec<(NaiveDateTime, NaiveDateTime)>,
}

impl Contexte {
    /// L'élève est dans l'établissement ce jour-là (le jour de sortie compris, comme la prévision).
    fn present(&self, jour: NaiveDate) -> bool {
        self.entree.is_none_or(|d| d <= jour) && self.sortie.is_none_or(|d| jour <= d)
    }

    fn reservation(&self, activite: Uuid) -> Option<&FormuleRepas> {
        self.formules
            .iter()
            .find(|f| f.activite_id == activite && f.code == FormuleCode::Reservation.as_str())
    }

    fn forfait(&self, activite: Uuid) -> Option<&FormuleRepas> {
        self.formules
            .iter()
            .find(|f| f.activite_id == activite && f.code == FormuleCode::Forfait.as_str())
    }

    fn limite_de_reservation(&self, activite: Uuid, jour: NaiveDate) -> Option<NaiveDateTime> {
        let f = self.reservation(activite)?;
        formule_ouverte(f, self.regime)
            .then(|| {
                crate::restauration_r4_choix::prolonger(
                    limite_reservation(jour, f.heure_limite_reservation, f.veille),
                    &self.coupures,
                )
            })
    }
}

impl PgEnt {
    /// Qui peut voir et changer les repas d'un élève : la famille liée, l'élève lui-même (majeur, ou mineur si
    /// l'établissement l'autorise pour les gestes), ou la restauration.
    pub(crate) async fn repas_acces_eleve(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        geste: bool,
    ) -> Result<bool, EntDbError> {
        if Self::role_can_manage_repas(role) {
            // Une fiche protégée reste cachée au personnel qui n'est pas habilité à la voir.
            self.exiger_eleve_visible(etab, acteur, role, eleve).await?;
            return Ok(true);
        }
        match Role::parse(role) {
            Some(Role::Parent) if self.lien_parent_eleve(etab, acteur, eleve).await?.is_some() => {
                Ok(false)
            }
            Some(Role::Eleve) if self.eleve_id_for_compte(etab, acteur).await? == Some(eleve) => {
                if geste {
                    self.exiger_eleve_gere_ses_repas(etab, eleve).await?;
                }
                Ok(false)
            }
            _ => Err(EntDbError::Forbidden),
        }
    }

    async fn repas_contexte(
        &self,
        etab: Uuid,
        eleve: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Contexte, EntDbError> {
        let formules = self.formules_lister(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type Fiche = (Option<String>, Option<NaiveDate>, Option<NaiveDate>);
        let (regime, entree, sortie): Fiche = sqlx::query_as(
            "SELECT regime, date_entree, date_sortie FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let fermetures = fermetures_restauration(&mut tx, etab, du, au).await?;
        let coupures = crate::restauration_r4_choix::incidents(&mut tx, etab, du).await?;
        let grilles = sqlx::query(
            "SELECT activite_id, date_debut, date_fin, lun, mar, mer, jeu, ven, sam, dim FROM ent_eleve_grille_repas
              WHERE etablissement_id = $1 AND eleve_id = $2 AND date_debut <= $4 AND (date_fin IS NULL OR date_fin >= $3)",
        )
        .bind(etab)
        .bind(eleve)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut inscrit = std::collections::HashSet::new();
        let mut jour = du;
        while jour <= au {
            for g in &grilles {
                let debut: NaiveDate = g.get("date_debut");
                let fin: Option<NaiveDate> = g.get("date_fin");
                let masque = domain_eleve::JoursMasque {
                    lun: g.get("lun"),
                    mar: g.get("mar"),
                    mer: g.get("mer"),
                    jeu: g.get("jeu"),
                    ven: g.get("ven"),
                    sam: g.get("sam"),
                    dim: g.get("dim"),
                };
                if debut <= jour && fin.is_none_or(|f| f >= jour) && masque.actif_le(jour) {
                    inscrit.insert((g.get("activite_id"), jour));
                }
            }
            jour += Duration::days(1);
        }
        Ok(Contexte {
            formules,
            regime: regime.as_deref().and_then(RegimeCode::depuis_texte),
            fermetures,
            inscrit,
            entree,
            sortie,
            coupures,
        })
    }

    /// Services actifs avec leurs jours d'ouverture.
    pub(crate) async fn repas_services_ouverts(
        &self,
        etab: Uuid,
    ) -> Result<Vec<(Uuid, String, domain_eleve::JoursMasque)>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query(
            "SELECT id, libelle, ouvert_lun, ouvert_mar, ouvert_mer, ouvert_jeu, ouvert_ven, ouvert_sam, ouvert_dim
               FROM ent_repas_activite WHERE etablissement_id = $1 AND actif ORDER BY code",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.iter()
            .map(|r| {
                (
                    r.get("id"),
                    r.get("libelle"),
                    domain_eleve::JoursMasque {
                        lun: r.get("ouvert_lun"),
                        mar: r.get("ouvert_mar"),
                        mer: r.get("ouvert_mer"),
                        jeu: r.get("ouvert_jeu"),
                        ven: r.get("ouvert_ven"),
                        sam: r.get("ouvert_sam"),
                        dim: r.get("ouvert_dim"),
                    },
                )
            })
            .collect())
    }

    /// Calendrier des repas d'un élève de `du` à `au`.
    pub async fn repas_calendrier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        du: NaiveDate,
        au: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<JourRepas>, EntDbError> {
        if au < du || (au - du).num_days() >= CALENDRIER_MAX_JOURS {
            return Err(refus("période invalide (neuf semaines au plus)"));
        }
        let personnel = self
            .repas_acces_eleve(etab, acteur, role, eleve, false)
            .await?;
        // Un élève qui ne gère pas ses repas voit son calendrier sans les boutons.
        let peut_agir = self
            .repas_acces_eleve(etab, acteur, role, eleve, true)
            .await
            .is_ok();
        let droits = self.droits_eleve(etab, eleve, du, au, None).await?;
        let ctx = self.repas_contexte(etab, eleve, du, au).await?;
        let services = self.repas_services_ouverts(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let reservations: std::collections::HashMap<(Uuid, NaiveDate), Uuid> = sqlx::query(
            "SELECT id, activite_id, jour FROM ent_repas_reservation
              WHERE etablissement_id = $1 AND eleve_id = $2 AND jour BETWEEN $3 AND $4 AND annule_le IS NULL",
        )
        .bind(etab)
        .bind(eleve)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| ((r.get("activite_id"), r.get("jour")), r.get("id")))
        .collect();
        // Seules les dispenses posées par la famille se reprennent par la famille.
        let dispenses: std::collections::HashMap<(Uuid, NaiveDate), (Uuid, String)> = sqlx::query(
            "SELECT id, activite_id, jour, source FROM ent_eleve_dispense_repas
              WHERE etablissement_id = $1 AND eleve_id = $2 AND jour BETWEEN $3 AND $4 AND NOT annulee",
        )
        .bind(etab)
        .bind(eleve)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| ((r.get("activite_id"), r.get("jour")), (r.get("id"), r.get("source"))))
        .collect();
        tx.commit().await.map_err(db)?;

        let paris = domain_eleve::heure_paris(maintenant);
        let mut v = Vec::new();
        let mut jour = du;
        while jour <= au {
            for (activite, service, masque) in &services {
                let ouvert = masque.actif_le(jour) && !ctx.fermetures.contains(&jour);
                let droit = droits
                    .iter()
                    .find(|d| d.jour == jour && d.activite_id == *activite);
                let inscrit = ctx.inscrit.contains(&(*activite, jour));
                let reservation_id = reservations.get(&(*activite, jour)).copied();
                let dispense = dispenses.get(&(*activite, jour));
                let limite_resa = ctx.limite_de_reservation(*activite, jour);
                let ouvrable = ouvert
                    && ctx.present(jour)
                    && !inscrit
                    && reservation_id.is_none()
                    && limite_resa.is_some_and(|l| paris < l);
                if droit.is_none() && !ouvrable && reservation_id.is_none() {
                    continue;
                }
                let limite_forfait = ctx
                    .forfait(*activite)
                    .filter(|f| f.annulation_forfait_permise)
                    .map(|f| crate::restauration_r4_choix::prolonger(limite_reservation(jour, f.heure_limite_annulation, false), &ctx.coupures));
                let avant_forfait = personnel || limite_forfait.is_some_and(|l| paris < l);
                let annulation_resa = limite_resa.is_some_and(|l| paris < l);
                let peut_annuler_reservation =
                    peut_agir && reservation_id.is_some() && (personnel || annulation_resa);
                let peut_prevenir = peut_agir
                    && inscrit
                    && ouvert
                    && dispense.is_none()
                    && avant_forfait
                    && droit.is_some_and(|d| d.statut == "du");
                let peut_reprendre = peut_agir
                    && dispense.is_some_and(|(_, source)| personnel || source == "parent")
                    && avant_forfait;
                let limite = if ouvrable || peut_annuler_reservation {
                    limite_resa
                } else if peut_prevenir || peut_reprendre {
                    limite_forfait
                } else {
                    None
                };
                v.push(JourRepas {
                    jour,
                    activite_id: *activite,
                    service: service.clone(),
                    statut: droit.map_or("rien", |d| d.statut).to_string(),
                    explication: match droit {
                        Some(d) if d.statut == "du" && reservation_id.is_some() => {
                            "Repas réservé : il sera compté.".to_string()
                        }
                        Some(d) => d.explication.to_string(),
                        None => "Pas de repas réservé".to_string(),
                    },
                    formule: if inscrit {
                        Some("forfait".to_string())
                    } else if reservation_id.is_some() || ouvrable {
                        Some("reservation".to_string())
                    } else {
                        None
                    },
                    peut_reserver: peut_agir && ouvrable,
                    reservation_id,
                    peut_annuler_reservation,
                    peut_prevenir,
                    dispense_id: dispense.map(|(id, _)| *id),
                    peut_reprendre,
                    limite,
                });
            }
            jour += Duration::days(1);
        }
        Ok(v)
    }

    /// Réserve un ou plusieurs repas ; chaque jour est jugé seul, un refus n'empêche pas les autres.
    pub async fn repas_reserver_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        activite: Uuid,
        jours: &[NaiveDate],
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<ResultatReservation>, EntDbError> {
        if jours.is_empty() || jours.len() > RESERVATIONS_MAX {
            return Err(refus("choisissez de 1 à 40 jours"));
        }
        let personnel = self
            .repas_acces_eleve(etab, acteur, role, eleve, true)
            .await?;
        let (du, au) = (
            *jours.iter().min().expect("non vide"),
            *jours.iter().max().expect("non vide"),
        );
        if (au - du).num_days() > 366 {
            return Err(refus("jours trop éloignés"));
        }
        let ctx = self.repas_contexte(etab, eleve, du, au).await?;
        let services = self.repas_services_ouverts(etab).await?;
        let Some((_, _, masque)) = services.iter().find(|s| s.0 == activite) else {
            return Err(EntDbError::Domain(DomainError::NotFound));
        };
        let paris = domain_eleve::heure_paris(maintenant);
        let aujourd_hui = paris.date();
        let mut v = Vec::with_capacity(jours.len());
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        for &jour in jours {
            let motif = if !masque.actif_le(jour) || ctx.fermetures.contains(&jour) {
                Some("le service est fermé ce jour")
            } else if !ctx.present(jour) {
                Some("l'élève n'est pas dans l'établissement ce jour")
            } else if ctx.inscrit.contains(&(activite, jour)) {
                Some("le repas est déjà compris dans le forfait")
            } else if personnel
                && jour < aujourd_hui - Duration::days(domain_eleve::DELAI_A_POSTERIORI_JOURS)
            {
                Some("saisie trop ancienne")
            } else if !personnel && ctx.limite_de_reservation(activite, jour).is_none() {
                Some("la réservation n'est pas ouverte à cet élève")
            } else if !personnel
                && ctx
                    .limite_de_reservation(activite, jour)
                    .is_some_and(|l| paris >= l)
            {
                Some("l'heure limite de réservation est passée")
            } else {
                None
            };
            if let Some(m) = motif {
                v.push(ResultatReservation {
                    jour,
                    reservee: false,
                    motif: Some(m.to_string()),
                });
                continue;
            }
            let n = sqlx::query(
                "INSERT INTO ent_repas_reservation (id, etablissement_id, eleve_id, activite_id, jour, reserve_par)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 ON CONFLICT (etablissement_id, eleve_id, activite_id, jour) WHERE annule_le IS NULL DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(eleve)
            .bind(activite)
            .bind(jour)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            v.push(ResultatReservation {
                jour,
                reservee: n > 0,
                motif: (n == 0).then(|| "déjà réservé".to_string()),
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Annule une réservation de l'élève désigné, avant l'heure limite (la restauration : jusqu'à sept jours après).
    pub async fn repas_reservation_annuler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        reservation: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let personnel = self
            .repas_acces_eleve(etab, acteur, role, eleve, true)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (activite, jour): (Uuid, NaiveDate) = sqlx::query_as(
            "SELECT activite_id, jour FROM ent_repas_reservation
              WHERE etablissement_id = $1 AND id = $2 AND eleve_id = $3 AND annule_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(reservation)
        .bind(eleve)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let paris = domain_eleve::heure_paris(maintenant);
        if personnel {
            if jour < paris.date() - Duration::days(domain_eleve::DELAI_A_POSTERIORI_JOURS) {
                return Err(refus("annulation trop tardive : voyez la comptabilité"));
            }
        } else {
            let ctx = self.repas_contexte(etab, eleve, jour, jour).await?;
            if !ctx
                .limite_de_reservation(activite, jour)
                .is_some_and(|l| paris < l)
            {
                return Err(refus("l'heure limite d'annulation est passée"));
            }
        }
        sqlx::query("UPDATE ent_repas_reservation SET annule_le = now(), annule_par = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(reservation)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Réservations actives à ajouter aux effectifs prévus : `(service, jour, nombre)`. Un élève déjà compté au
    /// forfait ce jour-là, dispensé (sortie, stage, absence annoncée…) ou parti n'est pas compté.
    pub(crate) async fn repas_reservations_par_jour(
        &self,
        etab: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<(Uuid, NaiveDate, i64)>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query_as(
            "SELECT r.activite_id, r.jour, count(*)
               FROM ent_repas_reservation r
               JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id
              WHERE r.etablissement_id = $1 AND r.jour BETWEEN $2 AND $3 AND r.annule_le IS NULL
                AND (e.date_sortie IS NULL OR e.date_sortie >= r.jour) AND (e.date_entree IS NULL OR e.date_entree <= r.jour)
                AND NOT EXISTS (SELECT 1 FROM ent_repas_non_repas_v n
                                 WHERE n.etablissement_id = r.etablissement_id AND n.eleve_id = r.eleve_id
                                   AND n.activite_id = r.activite_id AND n.jour = r.jour)
                AND NOT EXISTS (SELECT 1 FROM ent_eleve_grille_repas g
                                 WHERE g.etablissement_id = r.etablissement_id AND g.eleve_id = r.eleve_id
                                   AND g.activite_id = r.activite_id AND g.date_debut <= r.jour
                                   AND (g.date_fin IS NULL OR g.date_fin >= r.jour)
                                   AND (ARRAY[g.lun, g.mar, g.mer, g.jeu, g.ven, g.sam, g.dim])
                                       [EXTRACT(ISODOW FROM r.jour)::int])
              GROUP BY r.activite_id, r.jour",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }
}
