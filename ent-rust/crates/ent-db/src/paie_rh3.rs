//! Socle 49 (paie), lot RH3a (`docs/socles/49_PAIE.md` §20.4, §25, R-RH31 ; RHP-143, RHP-148, RHP-150, RHP-154) : types de
//! compteurs, mouvements (acquisition, prise, correction, reprise), soldes, régime de temps de travail d'un contrat.
//!
//! * **quantités en millièmes entiers** (R-RH31) : jamais de flottant ; le solde est la somme des mouvements ;
//! * **ajout seul** : un mouvement ne se modifie ni ne se supprime (déclencheur) ; une erreur se corrige par un mouvement de
//!   **correction motivé** ; `recalage_paie` est réservé au retour de paie (lot RH5) ;
//! * un solde de congés, de repos ou de CET **ne devient jamais négatif** (conflit) ; le compteur d'heures annualisées peut
//!   l'être (heures dues à rattraper) ;
//! * deux gestes simultanés sur un même salarié sont sérialisés (verrou de la ligne du salarié) ;
//! * **régime de temps** d'un contrat signé : annualisé (avec ses heures annuelles) ou non, par périodes sans chevauchement ;
//! * droits : `rh.temps.gerer` (gestion), `rh.dossier.lire` (lecture) ; « mes soldes » du salarié sans identifiant (§22.2).
//!
//! Hors de ce lot : acquisition automatique par règle paramétrée (RHP-150), congés posés et validés via le socle 15, heures
//! complémentaires et supplémentaires, régularisation de fin de période (RH3b), recalage sur le retour de paie (RH5).

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::paie_rh::*;
use uuid::Uuid;

pub const CODES_COMPTEUR: [&str; 4] = ["cp", "repos", "heures_annualisees", "cet"];

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn exclusion(e: &sqlx::Error) -> bool {
    matches!(e, sqlx::Error::Database(d) if d.code().as_deref() == Some("23P01"))
}

impl PgEnt {
    async fn rh_lire_ou_gerer_temps(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::RhTempsGerer)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::RhDossierLire)
                .await?;
        }
        Ok(())
    }

    /// Déclare un type de compteur de l'établissement (`rh.temps.gerer`).
    pub async fn rh_declarer_compteur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &DeclarerCompteurBody,
        maintenant: DateTime<Utc>,
    ) -> Result<CompteurTypeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhTempsGerer)
            .await?;
        if !CODES_COMPTEUR.contains(&s.code.as_str()) {
            return Err(refus("type de compteur inconnu"));
        }
        let libelle = s.libelle.trim();
        if libelle.is_empty()
            || libelle.chars().count() > 80
            || libelle.chars().any(char::is_control)
        {
            return Err(refus("libellé obligatoire (80 caractères au plus)"));
        }
        let unite_ok = match s.code.as_str() {
            "cp" | "repos" => s.unite == "jours",
            "heures_annualisees" => s.unite == "heures",
            _ => s.unite == "jours" || s.unite == "heures",
        };
        if !unite_ok {
            return Err(refus("unité incompatible avec ce type de compteur"));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_rh_compteur_type (id, etablissement_id, code, libelle, unite, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(&s.code)
        .bind(libelle)
        .bind(&s.unite)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23505") => {
                conflit("ce type de compteur est déjà déclaré")
            }
            e => db(e),
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "compteur_declare",
            None,
            Some(id),
            Some(&s.code),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(CompteurTypeDto {
            id,
            code: s.code.clone(),
            libelle: libelle.to_string(),
            unite: s.unite.clone(),
        })
    }

    /// Types de compteurs de l'établissement (`rh.temps.gerer` ou `rh.dossier.lire`).
    pub async fn rh_types_compteur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CompteurTypeDto>, EntDbError> {
        self.rh_lire_ou_gerer_temps(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String, String)> = sqlx::query_as(
            "SELECT id, code, libelle, unite FROM ent_rh_compteur_type WHERE etablissement_id = $1 ORDER BY code",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, code, libelle, unite)| CompteurTypeDto {
                id,
                code,
                libelle,
                unite,
            })
            .collect())
    }

    /// Enregistre un mouvement (`rh.temps.gerer`) et rend le nouveau solde du compteur.
    pub async fn rh_mouvement_compteur_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        code: &str,
        s: &MouvementCompteurBody,
        maintenant: DateTime<Utc>,
    ) -> Result<SoldeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhTempsGerer)
            .await?;
        let signe: i64 = match s.origine.as_str() {
            "acquisition" => 1,
            "prise" => -1,
            "correction" | "reprise" => 1,
            "recalage_paie" => {
                return Err(refus("le recalage est réservé au retour de paie"));
            }
            _ => return Err(refus("origine de mouvement inconnue")),
        };
        let signee = matches!(s.origine.as_str(), "correction" | "reprise");
        if s.quantite_milli == 0 || s.quantite_milli.abs() > 1_000_000_000 {
            return Err(refus("quantité nulle ou hors limites"));
        }
        if !signee && s.quantite_milli < 0 {
            return Err(refus(
                "la quantité d'une acquisition ou d'une prise est positive",
            ));
        }
        let motif = s.motif.as_deref().map(str::trim).filter(|m| !m.is_empty());
        if s.origine == "correction" && motif.is_none() {
            return Err(refus("une correction est toujours motivée"));
        }
        if motif.is_some_and(|m| {
            m.chars().count() < 3 || m.chars().count() > 200 || m.chars().any(char::is_control)
        }) {
            return Err(refus("motif de 3 à 200 caractères"));
        }
        let quantite = signe * s.quantite_milli;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Sérialise les gestes concurrents du même salarié.
        let ok: Option<bool> = sqlx::query_scalar(
            "SELECT true FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ok.is_none() {
            return Err(introuvable());
        }
        // R-RH41 : personne n'écrit dans ses propres compteurs.
        if crate::paie_rh3b::est_soi_meme(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        let (type_id, libelle, unite): (Uuid, String, String) = sqlx::query_as(
            "SELECT id, libelle, unite FROM ent_rh_compteur_type WHERE etablissement_id = $1 AND code = $2",
        )
        .bind(etab)
        .bind(code)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| refus("ce type de compteur n'est pas déclaré"))?;
        let courant: i64 = sqlx::query_scalar(
            "SELECT COALESCE(sum(quantite_milli), 0)::BIGINT FROM ent_rh_compteur_mvt \
              WHERE etablissement_id = $1 AND salarie_id = $2 AND type_id = $3",
        )
        .bind(etab)
        .bind(salarie)
        .bind(type_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let nouveau = courant + quantite;
        if nouveau < 0 && code != "heures_annualisees" {
            return Err(conflit(
                "solde insuffisant : un compteur de congés ou de repos ne devient pas négatif",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_compteur_mvt (id, etablissement_id, salarie_id, type_id, date_mvt, quantite_milli, origine, \
                    motif, par_user_id, cree_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(id)
        .bind(etab)
        .bind(salarie)
        .bind(type_id)
        .bind(s.date)
        .bind(quantite)
        .bind(&s.origine)
        .bind(motif)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "compteur_mouvement",
            Some(salarie),
            Some(id),
            Some(code),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(SoldeDto {
            code: code.to_string(),
            libelle,
            unite,
            solde_milli: nouveau,
        })
    }

    /// Soldes d'un salarié (`rh.temps.gerer` ou `rh.dossier.lire`).
    pub async fn rh_soldes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
    ) -> Result<Vec<SoldeDto>, EntDbError> {
        self.rh_lire_ou_gerer_temps(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: Option<bool> = sqlx::query_scalar(
            "SELECT true FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(salarie)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ok.is_none() {
            return Err(introuvable());
        }
        let r = soldes_de(&mut tx, etab, salarie).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// « Mes soldes » : le salarié lit les siens, **sans identifiant en paramètre** (§22.2).
    pub async fn rh_mes_soldes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<Vec<SoldeDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT s.id FROM ent_rh_salarie s \
               JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
              WHERE s.etablissement_id = $1 AND p.user_id = $2 ORDER BY s.cree_le, s.id",
        )
        .bind(etab)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if ids.is_empty() {
            return Err(introuvable());
        }
        let mut r: Vec<SoldeDto> = Vec::new();
        for s in ids {
            for l in soldes_de(&mut tx, etab, s).await? {
                match r.iter_mut().find(|x| x.code == l.code) {
                    Some(x) => x.solde_milli += l.solde_milli,
                    None => r.push(l),
                }
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Définit le régime de temps d'un contrat signé (`rh.temps.gerer`) ; clôt la période ouverte la veille.
    pub async fn rh_definir_regime_temps_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contrat: Uuid,
        s: &DefinirRegimeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RegimeTempsDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhTempsGerer)
            .await?;
        if s.annualise != s.heures_annuelles_milli.is_some() {
            return Err(refus(
                "les heures annuelles accompagnent un régime annualisé, et lui seul",
            ));
        }
        if s.heures_annuelles_milli
            .is_some_and(|h| !(1_000..=3_000_000).contains(&h))
        {
            return Err(refus("heures annuelles hors limites (1 à 3 000 heures)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (salarie, du, fin): (Uuid, NaiveDate, Option<NaiveDate>) = sqlx::query_as(
            "SELECT salarie_id, du, COALESCE(fin_le, au) FROM ent_rh_contrat WHERE etablissement_id = $1 AND id = $2 \
                AND etat IN ('signe', 'en_cours')",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| refus("le régime de temps se définit sur un contrat signé"))?;
        // Personne n'agit sur son propre temps de travail ni sur ses compteurs (R-RH41).
        if crate::paie_rh3b::est_soi_meme(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        if s.du < du || fin.is_some_and(|f| s.du > f) {
            return Err(refus("le régime doit commencer pendant le contrat"));
        }
        sqlx::query(
            "UPDATE ent_rh_regime_temps SET au = $3 - 1 WHERE etablissement_id = $1 AND contrat_id = $2 \
                AND au IS NULL AND du < $3",
        )
        .bind(etab)
        .bind(contrat)
        .bind(s.du)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_regime_temps (id, etablissement_id, contrat_id, du, annualise, heures_annuelles_milli, \
                    decide_par_user_id, decide_le) VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(contrat)
        .bind(s.du)
        .bind(s.annualise)
        .bind(s.heures_annuelles_milli)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| {
            if exclusion(&e) {
                conflit("un régime couvre déjà cette période")
            } else {
                db(e)
            }
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "regime_defini",
            Some(salarie),
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(RegimeTempsDto {
            id,
            du: s.du,
            au: None,
            annualise: s.annualise,
            heures_annuelles_milli: s.heures_annuelles_milli,
        })
    }

    /// Régimes de temps d'un contrat (`rh.temps.gerer` ou `rh.dossier.lire`).
    pub async fn rh_regimes_temps_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contrat: Uuid,
    ) -> Result<Vec<RegimeTempsDto>, EntDbError> {
        self.rh_lire_ou_gerer_temps(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, NaiveDate, Option<NaiveDate>, bool, Option<i64>)> = sqlx::query_as(
            "SELECT id, du, au, annualise, heures_annuelles_milli FROM ent_rh_regime_temps \
              WHERE etablissement_id = $1 AND contrat_id = $2 ORDER BY du",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, du, au, annualise, heures_annuelles_milli)| RegimeTempsDto {
                    id,
                    du,
                    au,
                    annualise,
                    heures_annuelles_milli,
                },
            )
            .collect())
    }
}

async fn soldes_de(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    salarie: Uuid,
) -> Result<Vec<SoldeDto>, EntDbError> {
    let l: Vec<(String, String, String, i64)> = sqlx::query_as(
        "SELECT t.code, t.libelle, t.unite, COALESCE(sum(m.quantite_milli), 0)::BIGINT \
           FROM ent_rh_compteur_type t \
           LEFT JOIN ent_rh_compteur_mvt m ON m.etablissement_id = t.etablissement_id AND m.type_id = t.id AND m.salarie_id = $2 \
          WHERE t.etablissement_id = $1 GROUP BY t.code, t.libelle, t.unite ORDER BY t.code",
    )
    .bind(etab)
    .bind(salarie)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(code, libelle, unite, solde_milli)| SoldeDto {
            code,
            libelle,
            unite,
            solde_milli,
        })
        .collect())
}
