//! Encadrement de nuit de l'internat (socle 41, lot I6) : besoins d'effectif par bâtiment, chaîne d'astreinte, planning de nuit,
//! trous, prise et fin de service, transmission (`41_INTERNAT.md` §13 ; INT-210 à 214, 252 ; R-IT43). Migration 2836.
//!
//! * Les **besoins** sont déclarés par le responsable (`internat.gerer`), par bâtiment et jour de semaine, datés ; le plus récent applicable
//!   à la nuit fait foi.
//! * L'**astreinte** est une chaîne datée d'au moins deux niveaux (R-IT43) ; une nuit sans chaîne complète est signalée.
//! * Le **planning de nuit** est tenu ici en attendant que le socle 6 expose ses postes `internat_nuit` et son astreinte (D-069) ;
//!   les **trous** (effectif planifié inférieur au besoin) sont calculés par nuit et par bâtiment.
//! * **Prise et fin de service** : la personne planifiée seule ; la **transmission** n'est possible qu'après la fin, une fois.
//! * **Sans surveillant** (INT-214, migration 7256) : à l'heure d'ouverture, un bâtiment à surveiller sans personne planifiée est
//!   signalé ; une heure après, un bâtiment dont personne n'a pris son service aussi.
//! * **Honorabilité** (INT-219, S-4111) : si la garde est activée, on ne planifie que des personnes vérifiées (`internat_honorabilite`).
//!   Hors lot (D-069) : numéros professionnels (socle 6), faits proposés à la transmission.
//!
//! Chaque fonction `*_a` reçoit l'instant : aucun test ne dépend de l'heure réelle.

use crate::internat_nuit::{conflit, db, nuit_a_tx, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const FONCTIONS: [&str; 4] = ["aed", "maitre_internat", "cpe_loge", "veilleur"];

#[derive(Debug, Clone, Deserialize)]
pub struct BesoinSaisie {
    pub batiment_id: Uuid,
    /// 1 lundi … 7 dimanche.
    pub jour_semaine: i16,
    pub effectif_min: i16,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BesoinVue {
    pub id: Uuid,
    pub batiment_id: Uuid,
    pub jour_semaine: i16,
    pub effectif_min: i16,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AstreinteSaisie {
    pub du: NaiveDate,
    pub au: NaiveDate,
    /// Personnes par niveau (1 d'abord) : au moins deux niveaux.
    pub chaine: Vec<Uuid>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AstreinteVue {
    pub niveau: i16,
    pub user_id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ServiceSaisie {
    pub batiment_id: Uuid,
    pub nuit: NaiveDate,
    pub user_id: Uuid,
    pub fonction: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ServiceVue {
    pub id: Uuid,
    pub batiment_id: Uuid,
    pub nuit: NaiveDate,
    pub user_id: Uuid,
    pub fonction: String,
    pub pris_le: Option<DateTime<Utc>>,
    pub fin_le: Option<DateTime<Utc>>,
    pub transmission_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Trou {
    pub batiment_id: Uuid,
    pub nuit: NaiveDate,
    pub besoin: i16,
    pub planifies: i16,
}

#[derive(Debug, Clone, Serialize)]
pub struct EtatNuit {
    pub nuit: NaiveDate,
    pub trous: Vec<Trou>,
    /// `false` : chaîne d'astreinte absente ou à un seul niveau (R-IT43).
    pub astreinte_complete: bool,
}

impl PgEnt {
    pub async fn besoin_encadrement_declarer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &BesoinSaisie,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::InternatGerer)
            .await?;
        if !(1..=7).contains(&b.jour_semaine)
            || !(0..=20).contains(&b.effectif_min)
            || b.au.is_some_and(|a| a < b.du)
        {
            return Err(refus(
                "jour de 1 à 7, effectif de 0 à 20, période cohérente",
            ));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Un nouveau besoin ferme celui qu'il remplace (même bâtiment et jour, encore ouvert, antérieur).
        sqlx::query("UPDATE ent_internat_besoin_encadrement SET au = $4 - 1 WHERE etablissement_id = $1 AND batiment_id = $2 AND jour_semaine = $3 AND du < $4 AND (au IS NULL OR au >= $4)")
            .bind(etab).bind(b.batiment_id).bind(b.jour_semaine).bind(b.du).execute(&mut *tx).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_internat_besoin_encadrement (id, etablissement_id, batiment_id, jour_semaine, effectif_min, du, au, cree_par) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)")
            .bind(id).bind(etab).bind(b.batiment_id).bind(b.jour_semaine).bind(b.effectif_min).bind(b.du).bind(b.au).bind(actor)
            .execute(&mut *tx).await.map_err(|e| match &e {
                sqlx::Error::Database(d) if d.is_foreign_key_violation() => refus("bâtiment inconnu"),
                _ => db(e),
            })?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn besoins_encadrement_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<BesoinVue>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::InternatLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, i16, i16, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT id, batiment_id, jour_semaine, effectif_min, du, au FROM ent_internat_besoin_encadrement WHERE etablissement_id = $1 ORDER BY batiment_id, jour_semaine, du DESC LIMIT 500")
            .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, batiment_id, jour_semaine, effectif_min, du, au)| BesoinVue {
                    id,
                    batiment_id,
                    jour_semaine,
                    effectif_min,
                    du,
                    au,
                },
            )
            .collect())
    }

    /// Déclare la chaîne d'astreinte d'une période (31 jours au plus) : au moins deux personnes distinctes, membres du personnel (R-IT43) ;
    /// remplace la chaîne déjà déclarée sur la période (elle est retirée, jamais supprimée).
    pub async fn astreinte_declarer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        a: &AstreinteSaisie,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::InternatGerer)
            .await?;
        let distincts: std::collections::HashSet<_> = a.chaine.iter().collect();
        if a.chaine.len() < 2
            || a.chaine.len() > 3
            || distincts.len() != a.chaine.len()
            || a.au < a.du
            || (a.au - a.du).num_days() > 31
        {
            return Err(refus(
                "chaîne de 2 ou 3 personnes distinctes, période de 31 jours au plus",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        for u in &a.chaine {
            let membre: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve'))")
                .bind(etab).bind(u).fetch_one(&mut *tx).await.map_err(db)?;
            if !membre {
                return Err(refus(
                    "l'astreinte se confie à un personnel de l'établissement",
                ));
            }
        }
        sqlx::query("UPDATE ent_internat_astreinte SET retire_le = now() WHERE etablissement_id = $1 AND retire_le IS NULL AND du <= $3 AND au >= $2")
            .bind(etab).bind(a.du).bind(a.au).execute(&mut *tx).await.map_err(db)?;
        for (i, u) in a.chaine.iter().enumerate() {
            sqlx::query("INSERT INTO ent_internat_astreinte (id, etablissement_id, niveau, user_id, du, au, cree_par) VALUES ($1,$2,$3,$4,$5,$6,$7)")
                .bind(Uuid::new_v4()).bind(etab).bind((i + 1) as i16).bind(u).bind(a.du).bind(a.au).bind(actor).execute(&mut *tx).await.map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// La chaîne d'astreinte de la nuit de l'instant (INT-126).
    pub async fn astreinte_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<AstreinteVue>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::InternatLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nuit = nuit_a_tx(&mut tx, etab, maintenant).await?;
        let l: Vec<(i16, Uuid, NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT niveau, user_id, du, au FROM ent_internat_astreinte WHERE etablissement_id = $1 AND retire_le IS NULL AND du <= $2 AND au >= $2 ORDER BY niveau")
            .bind(etab).bind(nuit).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(niveau, user_id, du, au)| AstreinteVue {
                niveau,
                user_id,
                du,
                au,
            })
            .collect())
    }

    /// Planifie une personne sur une nuit et un bâtiment (INT-212 côté tenue du planning).
    pub async fn service_nuit_planifier_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &ServiceSaisie,
    ) -> Result<Uuid, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::InternatGerer)
            .await?;
        if !FONCTIONS.contains(&s.fonction.as_str()) {
            return Err(refus(
                "fonction inconnue (aed, maitre_internat, cpe_loge, veilleur)",
            ));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let membre: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve'))")
            .bind(etab).bind(s.user_id).fetch_one(&mut *tx).await.map_err(db)?;
        if !membre {
            return Err(refus(
                "le service de nuit se confie à un personnel de l'établissement",
            ));
        }
        if crate::internat_hebergement::parametres_tx(&mut tx, etab)
            .await?
            .garde_honorabilite
            && !crate::internat_honorabilite::honorabilite_a_jour_tx(
                &mut tx, etab, s.user_id, s.nuit,
            )
            .await?
        {
            return Err(refus(
                "la vérification d'honorabilité de cette personne n'est pas à jour pour cette nuit",
            ));
        }
        sqlx::query("INSERT INTO ent_internat_service_nuit (id, etablissement_id, batiment_id, nuit, user_id, fonction, cree_par) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(id).bind(etab).bind(s.batiment_id).bind(s.nuit).bind(s.user_id).bind(&s.fonction).bind(actor)
            .execute(&mut *tx).await.map_err(|e| match &e {
                sqlx::Error::Database(d) if d.is_unique_violation() => conflit("cette personne est déjà planifiée sur ce bâtiment cette nuit"),
                sqlx::Error::Database(d) if d.is_foreign_key_violation() => refus("bâtiment inconnu"),
                _ => db(e),
            })?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Retire un service planifié et non commencé.
    pub async fn service_nuit_retirer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::InternatGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_internat_service_nuit SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL AND pris_le IS NULL")
            .bind(etab).bind(id).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(refus("service introuvable, retiré ou déjà commencé"));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Le planning d'une nuit (INT-212), tous bâtiments.
    pub async fn planning_nuit_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        nuit: NaiveDate,
    ) -> Result<Vec<ServiceVue>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::InternatLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, NaiveDate, Uuid, String, Option<DateTime<Utc>>, Option<DateTime<Utc>>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT id, batiment_id, nuit, user_id, fonction, pris_le, fin_le, transmission_le FROM ent_internat_service_nuit WHERE etablissement_id = $1 AND nuit = $2 AND retire_le IS NULL ORDER BY batiment_id, fonction, user_id")
            .bind(etab).bind(nuit).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, batiment_id, nuit, user_id, fonction, pris_le, fin_le, transmission_le)| {
                    ServiceVue {
                        id,
                        batiment_id,
                        nuit,
                        user_id,
                        fonction,
                        pris_le,
                        fin_le,
                        transmission_le,
                    }
                },
            )
            .collect())
    }

    /// Les trous d'une nuit (INT-211) : bâtiments dont l'effectif planifié est inférieur au besoin ; et l'état de la chaîne d'astreinte (R-IT43).
    pub async fn etat_nuit_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        nuit: NaiveDate,
    ) -> Result<EtatNuit, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::InternatLire)
            .await?;
        let jour = nuit.weekday().number_from_monday() as i16;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, i16, i64)> = sqlx::query_as(
            "SELECT b.batiment_id, b.effectif_min, (SELECT count(*) FROM ent_internat_service_nuit s WHERE s.etablissement_id = b.etablissement_id AND s.batiment_id = b.batiment_id AND s.nuit = $2 AND s.retire_le IS NULL)
               FROM ent_internat_besoin_encadrement b
              WHERE b.etablissement_id = $1 AND b.jour_semaine = $3 AND b.du <= $2 AND (b.au IS NULL OR b.au >= $2) AND b.effectif_min > 0
              ORDER BY b.batiment_id")
            .bind(etab).bind(nuit).bind(jour).fetch_all(&mut *tx).await.map_err(db)?;
        let niveaux: i64 = sqlx::query_scalar("SELECT count(DISTINCT niveau) FROM ent_internat_astreinte WHERE etablissement_id = $1 AND retire_le IS NULL AND du <= $2 AND au >= $2")
            .bind(etab).bind(nuit).fetch_one(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(EtatNuit {
            nuit,
            trous: l
                .into_iter()
                .filter(|(_, besoin, plan)| i64::from(*besoin) > *plan)
                .map(|(batiment_id, besoin, plan)| Trou {
                    batiment_id,
                    nuit,
                    besoin,
                    planifies: plan as i16,
                })
                .collect(),
            astreinte_complete: niveaux >= 2,
        })
    }

    /// INT-214 (tâche planifiée) : publie `internat.sans_surveillant`, une fois par bâtiment, nuit et motif, dès l'heure
    /// d'ouverture (heure prévue de l'appel d'arrivée, à défaut 17 h). Aucune alerte si aucun interne n'est attendu.
    /// Renvoie le nombre d'alertes émises.
    pub async fn alerter_sans_surveillant_a(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nuit = nuit_a_tx(&mut tx, etab, maintenant).await?;
        let ouverture: DateTime<Utc> = sqlx::query_scalar(
            "SELECT ($2::date + COALESCE((SELECT heure_prevue FROM ent_internat_type_appel_actif \
                       WHERE etablissement_id = $1 AND type = 'arrivee' AND actif), TIME '17:00')) AT TIME ZONE ent_internat_fuseau($1)")
            .bind(etab).bind(nuit).fetch_one(&mut *tx).await.map_err(db)?;
        if maintenant < ouverture {
            return Ok(0);
        }
        let attendus: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_internat_attendu_calcule($1, $2) WHERE statut <> 'retire')")
            .bind(etab).bind(nuit).fetch_one(&mut *tx).await.map_err(db)?;
        if !attendus {
            return Ok(0);
        }
        let jour = nuit.weekday().number_from_monday() as i16;
        let l: Vec<(Uuid, i64, i64)> = sqlx::query_as(
            "SELECT b.batiment_id, count(s.id), count(s.pris_le)
               FROM (SELECT DISTINCT batiment_id FROM ent_internat_besoin_encadrement
                      WHERE etablissement_id = $1 AND jour_semaine = $3 AND du <= $2 AND (au IS NULL OR au >= $2) AND effectif_min > 0) b
               LEFT JOIN ent_internat_service_nuit s ON s.etablissement_id = $1 AND s.batiment_id = b.batiment_id AND s.nuit = $2 AND s.retire_le IS NULL
              GROUP BY b.batiment_id ORDER BY b.batiment_id")
            .bind(etab).bind(nuit).bind(jour).fetch_all(&mut *tx).await.map_err(db)?;
        let mut emis = 0;
        for (batiment, planifies, pris) in l {
            let motif = match motif_sans_surveillant(planifies, pris, maintenant - ouverture) {
                Some(m) => m,
                None => continue,
            };
            let id: Option<Uuid> = sqlx::query_scalar(
                "INSERT INTO ent_internat_alerte_surveillance (id, etablissement_id, batiment_id, nuit, motif, emis_le) VALUES ($1,$2,$3,$4,$5,$6) \
                 ON CONFLICT (etablissement_id, batiment_id, nuit, motif) DO NOTHING RETURNING id")
                .bind(Uuid::new_v4()).bind(etab).bind(batiment).bind(nuit).bind(motif).bind(maintenant)
                .fetch_optional(&mut *tx).await.map_err(db)?;
            if let Some(id) = id {
                crate::finances::publier(
                    &mut tx,
                    etab,
                    ent_events::types::INTERNAT_SANS_SURVEILLANT,
                    ent_events::AggregateKind::Internat,
                    id,
                    None,
                    serde_json::json!({ "batiment_id": batiment, "nuit": nuit, "motif": motif }),
                    None,
                    crate::outbox::Causalite::default(),
                )
                .await?;
                emis += 1;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(emis)
    }

    /// Prise de service (la personne planifiée seule, la nuit de l'instant) ; sans effet si déjà prise.
    pub async fn service_nuit_prendre_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        batiment: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::InternatAppel)
            .await?;
        self.transition_service(
            etab,
            actor,
            batiment,
            maintenant,
            "pris_le = COALESCE(pris_le, now())",
            "retire_le IS NULL",
        )
        .await
    }

    /// Fin de service : après la prise ; sans effet si déjà close.
    pub async fn service_nuit_finir_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        batiment: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::InternatAppel)
            .await?;
        self.transition_service(
            etab,
            actor,
            batiment,
            maintenant,
            "fin_le = COALESCE(fin_le, now())",
            "retire_le IS NULL AND pris_le IS NOT NULL",
        )
        .await
    }

    /// Clôt la transmission de fin de service (INT-213) : après la fin, une seule fois.
    pub async fn service_nuit_transmettre_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        batiment: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::InternatAppel)
            .await?;
        self.transition_service(
            etab,
            actor,
            batiment,
            maintenant,
            "transmission_le = COALESCE(transmission_le, now())",
            "retire_le IS NULL AND fin_le IS NOT NULL",
        )
        .await
    }

    async fn transition_service(
        &self,
        etab: Uuid,
        actor: Uuid,
        batiment: Uuid,
        maintenant: DateTime<Utc>,
        set: &str,
        cond: &str,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nuit = nuit_a_tx(&mut tx, etab, maintenant).await?;
        let n = sqlx::query(&format!("UPDATE ent_internat_service_nuit SET {set} WHERE etablissement_id = $1 AND batiment_id = $2 AND nuit = $3 AND user_id = $4 AND {cond}"))
            .bind(etab).bind(batiment).bind(nuit).bind(actor).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(refus(
                "aucun service de nuit planifié pour vous sur ce bâtiment à cette étape",
            ));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

/// INT-214 : pourquoi un bâtiment à surveiller est signalé (`None` : rien à signaler).
fn motif_sans_surveillant(
    planifies: i64,
    pris: i64,
    depuis_ouverture: chrono::Duration,
) -> Option<&'static str> {
    if planifies == 0 {
        Some("personne_planifiee")
    } else if pris == 0 && depuis_ouverture >= chrono::Duration::minutes(60) {
        Some("service_non_pris")
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_batiment_sans_personne_est_signale_des_l_ouverture_un_service_non_pris_apres_une_heure() {
        let m = chrono::Duration::minutes;
        assert_eq!(
            motif_sans_surveillant(0, 0, m(0)),
            Some("personne_planifiee")
        );
        assert_eq!(motif_sans_surveillant(1, 0, m(59)), None);
        assert_eq!(
            motif_sans_surveillant(1, 0, m(60)),
            Some("service_non_pris")
        );
        assert_eq!(motif_sans_surveillant(2, 1, m(600)), None);
    }
}
