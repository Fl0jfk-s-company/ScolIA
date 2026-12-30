//! Socle 40 (restauration), lot R2 (self) : passage en une seconde (carte verte ou orange), réglages,
//! attestation hebdomadaire des consignes et rapport des écarts du jour.
//!
//! * le passage accepte le badge de restauration (`ent_repas_badge`), l'ancien badge du dossier et le choix par le
//!   nom ; le droit vient de la fonction unique (R-RS5), réservations comprises ;
//! * carte orange : on sert par défaut (S-4007) ; un re-passage est noté à part et n'est pas un passage (R-RS10) ;
//! * rien sur l'argent, les motifs d'absence ni la santé hors consignes codées (R-RS14, R-RS15).

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use domain_eleve::{
    decider_carte, empreinte_badge, est_qr_repas, normaliser_code_badge, CausePassage, DomainError,
    FaitsCarte, PassageRepas, PassageSource, RepasActiviteKind, StatutDroit,
};
use ent_events::{types, AggregateKind, MetierEventDraft};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::Row;
use uuid::Uuid;

use crate::eleve_repo::BadgeResolu;
use crate::ref_commun::db;
use crate::restauration_r0::ConsignesPassage;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Réglages de la restauration d'un établissement (valeurs par défaut tant que rien n'est saisi).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReglageRepas {
    pub servir_hors_droit: bool,
    pub part_option_pct: i16,
    pub semaines_coefficient: i16,
    pub temoin_jours: i16,
    pub froid_max_dixiemes: i32,
    pub chaud_min_dixiemes: i32,
}

impl Default for ReglageRepas {
    fn default() -> Self {
        Self {
            servir_hors_droit: true,
            part_option_pct: 20,
            semaines_coefficient: 6,
            temoin_jours: 5,
            froid_max_dixiemes: 30,
            chaud_min_dixiemes: 630,
        }
    }
}

/// Ce que le surveillant voit après un badge ou un nom.
#[derive(Debug, Clone, Serialize)]
pub struct CarteSelf {
    pub verte: bool,
    /// Le passage a été enregistré.
    pub enregistre: bool,
    pub raisons: Vec<&'static str>,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub passage_id: Option<Uuid>,
    /// Heure du premier passage du jour, en cas de re-passage.
    pub premier_passage: Option<DateTime<Utc>>,
    pub consignes: ConsignesPassage,
}

#[derive(Debug, Clone, Serialize)]
pub struct EcartSelf {
    /// `saisi_apres_coup`, `annule` ou `re_passage`.
    pub nature: &'static str,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub cause: Option<String>,
    pub a: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AttestationConsignes {
    pub semaine_du: NaiveDate,
    /// `n1_actif`, `liste_papier` ou rien.
    pub mode: Option<String>,
    pub sante_active: bool,
}

fn lundi(j: NaiveDate) -> NaiveDate {
    j - chrono::Duration::days(i64::from(j.weekday().num_days_from_monday()))
}

impl PgEnt {
    pub(crate) fn exiger_self(role: &str) -> Result<(), EntDbError> {
        if Self::role_can_scan_repas(role) || Self::role_can_manage_repas(role) {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    pub(crate) fn exiger_restauration(role: &str) -> Result<(), EntDbError> {
        if Self::role_can_manage_repas(role) {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Réglages en vigueur (lecture interne, sans contrôle de droit).
    pub(crate) async fn repas_reglage(&self, etab: Uuid) -> Result<ReglageRepas, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query(
            "SELECT servir_hors_droit, part_option_pct, semaines_coefficient, temoin_jours, froid_max_dixiemes,
                    chaud_min_dixiemes
               FROM ent_repas_reglage WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.map(|r| ReglageRepas {
            servir_hors_droit: r.get("servir_hors_droit"),
            part_option_pct: r.get("part_option_pct"),
            semaines_coefficient: r.get("semaines_coefficient"),
            temoin_jours: r.get("temoin_jours"),
            froid_max_dixiemes: r.get("froid_max_dixiemes"),
            chaud_min_dixiemes: r.get("chaud_min_dixiemes"),
        })
        .unwrap_or_default())
    }

    pub async fn repas_reglage_for_actor(
        &self,
        etab: Uuid,
        role: &str,
    ) -> Result<ReglageRepas, EntDbError> {
        Self::exiger_self(role)?;
        self.repas_reglage(etab).await
    }

    pub async fn repas_reglage_poser_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        r: ReglageRepas,
    ) -> Result<(), EntDbError> {
        Self::exiger_restauration(role)?;
        if !(0..=100).contains(&r.part_option_pct)
            || !(1..=26).contains(&r.semaines_coefficient)
            || !(3..=30).contains(&r.temoin_jours)
            || !(-50..=100).contains(&r.froid_max_dixiemes)
            || !(500..=1000).contains(&r.chaud_min_dixiemes)
        {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "réglage hors des bornes permises",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_repas_reglage (etablissement_id, servir_hors_droit, part_option_pct, semaines_coefficient,
                                            temoin_jours, froid_max_dixiemes, chaud_min_dixiemes, modifie_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
             ON CONFLICT (etablissement_id) DO UPDATE SET servir_hors_droit = EXCLUDED.servir_hors_droit,
                 part_option_pct = EXCLUDED.part_option_pct, semaines_coefficient = EXCLUDED.semaines_coefficient,
                 temoin_jours = EXCLUDED.temoin_jours, froid_max_dixiemes = EXCLUDED.froid_max_dixiemes,
                 chaud_min_dixiemes = EXCLUDED.chaud_min_dixiemes, modifie_par = EXCLUDED.modifie_par,
                 modifie_le = now()",
        )
        .bind(etab)
        .bind(r.servir_hors_droit)
        .bind(r.part_option_pct)
        .bind(r.semaines_coefficient)
        .bind(r.temoin_jours)
        .bind(r.froid_max_dixiemes)
        .bind(r.chaud_min_dixiemes)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Passage au self (RES-160, 163, 169) : un badge **ou** un élève choisi par son nom.
    #[allow(clippy::too_many_arguments)]
    pub async fn self_passage_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        code: Option<&str>,
        eleve_choisi: Option<Uuid>,
        kind: RepasActiviteKind,
        maintenant: DateTime<Utc>,
    ) -> Result<CarteSelf, EntDbError> {
        self.self_passage_interne(
            etab,
            role,
            acteur,
            code,
            eleve_choisi,
            kind,
            maintenant,
            None,
        )
        .await
    }

    /// Même passage, avec la cause « après coup » d'un geste pris sans réseau un autre jour.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn self_passage_interne(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        code: Option<&str>,
        eleve_choisi: Option<Uuid>,
        kind: RepasActiviteKind,
        maintenant: DateTime<Utc>,
        a_posteriori: Option<CausePassage>,
    ) -> Result<CarteSelf, EntDbError> {
        Self::exiger_self(role)?;
        let jour = domain_eleve::horloge::date_paris(maintenant);
        let mut badge_clos = false;
        let mut source = PassageSource::Badge;
        let (eleve_id, empreinte) = match (
            code.map(str::trim).filter(|c| !c.is_empty()),
            eleve_choisi,
        ) {
            // QR du jour montré par l'appli de l'élève (R10).
            (Some(saisi), None) if est_qr_repas(saisi) => {
                let id =
                    self.repas_qr_resoudre(etab, saisi, jour)
                        .await?
                        .ok_or(EntDbError::Refus(
                            RefusMetier::Invalide,
                            "QR périmé ou inconnu : l'élève rouvre son appli",
                        ))?;
                (id, empreinte_badge(etab, saisi))
            }
            (Some(saisi), None) => {
                let mut trouve = None;
                if let Some(c) = normaliser_code_badge(saisi) {
                    if let Some(id) = self.badge_resoudre(etab, &c).await? {
                        trouve = Some((id, empreinte_badge(etab, &c)));
                    } else {
                        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                        let clos: Option<Uuid> = sqlx::query_scalar(
                            "SELECT eleve_id FROM ent_repas_badge
                              WHERE etablissement_id = $1 AND empreinte = $2 AND actif_au IS NOT NULL",
                        )
                        .bind(etab)
                        .bind(empreinte_badge(etab, &c))
                        .fetch_optional(&mut *tx)
                        .await
                        .map_err(db)?;
                        if let Some(id) = clos {
                            badge_clos = true;
                            trouve = Some((id, empreinte_badge(etab, &c)));
                        }
                    }
                }
                match trouve {
                    Some(t) => t,
                    None => match self.eleves.resoudre_badge(etab, saisi).await? {
                        BadgeResolu::Eleve(e) => (e.id, empreinte_badge(etab, saisi)),
                        BadgeResolu::Conteste => {
                            return Err(EntDbError::Refus(
                                RefusMetier::Conflit,
                                "badge contesté : le secrétariat doit trancher",
                            ))
                        }
                        BadgeResolu::Inconnu => return Err(DomainError::BadgeRepasInconnu.into()),
                    },
                }
            }
            (None, Some(id)) => {
                self.exiger_eleve_visible(etab, acteur, role, id).await?;
                source = PassageSource::Manuel;
                (id, empreinte_badge(etab, &format!("manuel:{id}")))
            }
            _ => {
                return Err(EntDbError::Refus(
                    RefusMetier::Invalide,
                    "badge ou élève, l'un des deux",
                ))
            }
        };
        let eleve = self
            .eleves
            .get(etab, eleve_id)
            .await?
            .ok_or(DomainError::NotFound)?;
        let activites = self.repas.list_activites(etab).await?;
        let act = activites
            .iter()
            .find(|a| a.actif && a.kind == kind)
            .ok_or(DomainError::NotFound)?;
        let parti = eleve.status != domain_eleve::EleveStatus::Actif
            || eleve.date_sortie.is_some_and(|d| d < jour)
            || eleve.date_entree.is_some_and(|d| d > jour);
        let premier_passage: Option<DateTime<Utc>> = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query_scalar(
                "SELECT created_at FROM ent_repas_passage
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND activite_id = $3 AND jour = $4 AND NOT annule",
            )
            .bind(etab)
            .bind(eleve_id)
            .bind(act.id)
            .bind(jour)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
        };
        let droit = self
            .droit_repas(etab, eleve_id, act.id, jour)
            .await?
            .map(|l| match l.statut {
                "du" => StatutDroit::Du,
                "non_du" => StatutDroit::NonDu,
                _ => StatutDroit::Rien,
            });
        let reglage = self.repas_reglage(etab).await?;
        let carte = decider_carte(&FaitsCarte {
            deja_passe: premier_passage.is_some(),
            badge_clos,
            parti,
            droit,
            servir_hors_droit: reglage.servir_hors_droit,
        });
        let mut passage_id = None;
        if carte.enregistrer {
            let p = PassageRepas {
                id: Uuid::new_v4(),
                etablissement_id: etab,
                eleve_id,
                activite_id: act.id,
                jour,
                badge_empreinte: empreinte,
                source,
                annule: false,
                a_posteriori,
                annule_cause: None,
            };
            self.repas.insert_passage(&p, Some(acteur)).await?;
            passage_id = Some(p.id);
            // Socle 25 : débit du porte-monnaie au mieux, jamais bloquant.
            if let Err(e) = self
                .porte_monnaie_debiter_passage(etab, eleve_id, p.id, kind.as_str(), jour)
                .await
            {
                tracing::warn!(error = %e, "débit du porte-monnaie impossible : le repas est servi quand même");
            }
            self.events
                .publish(MetierEventDraft {
                    etablissement_id: etab,
                    type_name: types::ELEVE_REPAS_PASSAGE.to_string(),
                    aggregate: AggregateKind::Repas,
                    aggregate_id: p.id,
                    eleve_id: Some(eleve_id),
                    payload: json!({ "activite_id": act.id.to_string(), "kind": kind.as_str(), "jour": jour.to_string() }),
                    actor_user_id: Some(acteur.to_string()),
                })
                .await?;
        } else if premier_passage.is_some() && !badge_clos {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_repas_repassage (id, etablissement_id, eleve_id, activite_id, jour, vu_par)
                 VALUES ($1, $2, $3, $4, $5, $6)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(eleve_id)
            .bind(act.id)
            .bind(jour)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
        }
        // Un badge désactivé n'est pas forcément dans la main de son titulaire : pas de consignes à l'écran.
        let consignes = if badge_clos {
            ConsignesPassage::Indisponibles
        } else {
            self.consignes_pour_passage(etab, role, acteur, eleve_id)
                .await
        };
        Ok(CarteSelf {
            verte: carte.verte,
            enregistre: passage_id.is_some(),
            raisons: carte.raisons.iter().map(|r| r.libelle()).collect(),
            eleve_id,
            nom: eleve.nom,
            prenom: eleve.prenom,
            classe: eleve.classe,
            passage_id,
            premier_passage,
            consignes,
        })
    }

    /// Saisies après coup, annulations et re-passages du jour (RES-175, RES-244).
    pub async fn repas_ecarts_jour_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<EcartSelf>, EntDbError> {
        Self::exiger_restauration(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes = sqlx::query(
            "SELECT x.nature, x.eleve_id, e.nom, e.prenom, e.classe, x.cause, x.a
               FROM (
                 SELECT 'saisi_apres_coup' AS nature, eleve_id, a_posteriori_cause AS cause, created_at AS a
                   FROM ent_repas_passage
                  WHERE etablissement_id = $1 AND jour = $2 AND a_posteriori_cause IS NOT NULL
                 UNION ALL
                 SELECT 'annule', eleve_id, annule_cause, COALESCE(annule_le, created_at)
                   FROM ent_repas_passage WHERE etablissement_id = $1 AND jour = $2 AND annule
                 UNION ALL
                 SELECT 're_passage', eleve_id, NULL, cree_le
                   FROM ent_repas_repassage WHERE etablissement_id = $1 AND jour = $2
               ) x
               JOIN ent_eleve e ON e.etablissement_id = $1 AND e.id = x.eleve_id
              ORDER BY x.a",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let ids: Vec<Uuid> = lignes.iter().map(|r| r.get("eleve_id")).collect();
        let caches = self
            .eleves_caches_au_tiers(etab, acteur, role, &ids)
            .await?;
        Ok(lignes
            .iter()
            .filter(|r| !caches.contains(&r.get::<Uuid, _>("eleve_id")))
            .map(|r| {
                let nature: String = r.get("nature");
                EcartSelf {
                    nature: match nature.as_str() {
                        "saisi_apres_coup" => "saisi_apres_coup",
                        "annule" => "annule",
                        _ => "re_passage",
                    },
                    eleve_id: r.get("eleve_id"),
                    nom: r.get("nom"),
                    prenom: r.get("prenom"),
                    classe: r.get("classe"),
                    cause: r.get("cause"),
                    a: r.get("a"),
                }
            })
            .collect())
    }

    /// Attestation des consignes de la semaine qui contient `jour` (R-RS33).
    pub async fn repas_attestation_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<AttestationConsignes, EntDbError> {
        Self::exiger_self(role)?;
        let semaine_du = lundi(jour);
        let sante_active = self.module_sante_actif(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mode: Option<String> = sqlx::query_scalar(
            "SELECT mode FROM ent_repas_attestation_consignes WHERE etablissement_id = $1 AND semaine_du = $2",
        )
        .bind(etab)
        .bind(semaine_du)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok(AttestationConsignes {
            semaine_du,
            mode,
            sante_active,
        })
    }

    /// La direction ou le responsable atteste que les consignes de la semaine sont bien en cuisine (RES-242).
    pub async fn repas_attester_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        jour: NaiveDate,
        mode: &str,
    ) -> Result<(), EntDbError> {
        Self::exiger_restauration(role)?;
        if !matches!(mode, "n1_actif" | "liste_papier") {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "mode d'attestation inconnu",
            ));
        }
        if mode == "n1_actif" && !self.module_sante_actif(etab).await? {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "le module santé est désactivé : seule la liste papier de l'infirmière peut être attestée",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_repas_attestation_consignes (id, etablissement_id, semaine_du, mode, atteste_par)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (etablissement_id, semaine_du) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(lundi(jour))
        .bind(mode)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
