//! Socle 49 (paie), lot RH23 (`docs/socles/49_PAIE.md` §36.4, §36.10 ; RHP-340 à 342, 360, 364, 367, 368) : régime d'un
//! engagement du socle 6 (ce que ScolIA fait pour lui : paie, suivi + état, suivi, rien).
//!
//! * le régime est **proposé par déduction** (nature et employeur de l'engagement) puis **confirmé ★** par la gestion : jamais
//!   deviné en silence ; une nature ambiguë (`a_preciser`, `mis_a_disposition`) exige un régime explicite ;
//! * **un changement de régime clôt l'ancien la veille et en ouvre un autre** (historique, E5) : un régime confirmé ne se
//!   réécrit pas (déclencheur) ;
//! * **R-RH81** : aucune rémunération pour un agent public, territorial, volontaire ou bénévole (contraintes de schéma et
//!   déclencheur sur `ent_rh_remuneration`) ; `traitement = paie` exige `payeur_type = organisme_gestion` (V1) ;
//! * « Mon dossier, mes engagements et qui me paie » (RHP-364) : l'agent lit les siens, sans identifiant, **sans montant** ;
//! * effectifs par régime (RHP-368) : agrégat masqué sous le seuil de diffusion (R-RH25, `K_STANDARD`) ;
//! * droits : `rh.regime.confirmer` (écriture), `rh.regime.lire` (lecture, inclus dans confirmer), `rh.rapports` (effectifs).
//!
//! Hors de ce lot : écrans (RH-W), bascule d'un établissement entier du contrat simple au contrat d'association (CRH-92, juriste).

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::pilotage::K_STANDARD;
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::paie_rh::*;
use uuid::Uuid;

pub const REGIMES_JURIDIQUES: [&str; 8] = [
    "droit_prive_ccn",
    "droit_prive_code_travail",
    "droit_public_contractuel",
    "agent_public_etat",
    "fonctionnaire_territorial",
    "maitre_agree_contrat_simple",
    "volontaire",
    "benevole",
];
pub const PAYEURS: [&str; 8] = [
    "organisme_gestion",
    "etat_rectorat",
    "etat_dsden",
    "eple_mutualisateur",
    "eple_lui_meme",
    "dgfip_paye_a_facon",
    "collectivite",
    "aucun",
];
pub const TRAITEMENTS: [&str; 4] = ["paie", "suivi_etat", "suivi", "rien"];

/// Régime déduit : (régime juridique, payeur, traitement).
pub type RegimeDeduit = (&'static str, &'static str, &'static str);

/// Déduit le régime proposé d'un engagement de sa nature et de son employeur (§36.3). `None` : nature à préciser par la gestion.
/// Une proposition n'engage rien tant qu'elle n'est pas confirmée.
pub fn deduire_regime(nature: &str, employeur_type: &str) -> Option<RegimeDeduit> {
    Some(match nature {
        // PU-8 : service civique ; bénévole ; HP-1 : apprentis et stagiaires d'école, rien dans la paie V1 (D-052).
        "service_civique" => ("volontaire", "aucun", "suivi"),
        "benevole" => ("benevole", "aucun", "rien"),
        "apprenti" => ("droit_prive_code_travail", "aucun", "rien"),
        "stagiaire_ecole" => ("benevole", "aucun", "rien"),
        // PR-2 : maîtres sous contrat d'association et agents de l'État.
        "maitre_contractuel" | "delegue_auxiliaire" | "titulaire" | "stagiaire" | "contractuel" | "assistant_langue" => {
            ("agent_public_etat", "etat_rectorat", "suivi")
        }
        // PR-4 : maître agréé, contrat simple par défaut (à confirmer).
        "maitre_agree" => ("maitre_agree_contrat_simple", "etat_dsden", "suivi_etat"),
        // PU-3, PU-5 : AED et AESH, état mensuel au payeur.
        "aed" => ("droit_public_contractuel", "eple_mutualisateur", "suivi_etat"),
        "aesh" => ("droit_public_contractuel", "etat_rectorat", "suivi_etat"),
        // PU-2 : agents de la collectivité.
        "agent_collectivite" => ("fonctionnaire_territorial", "collectivite", "suivi"),
        // PR-1, PR-3 : salariés de droit privé de l'organisme de gestion (CCN EPNL).
        "salarie_organisme" => ("droit_prive_ccn", "organisme_gestion", "paie"),
        // PU-7 : vacataire ou intervenant ; payé par l'OGEC il relève de la paie, sinon de l'état au payeur public.
        "vacataire" | "intervenant" if employeur_type == "organisme_gestion" => {
            ("droit_prive_ccn", "organisme_gestion", "paie")
        }
        "vacataire" | "intervenant" => ("droit_public_contractuel", "eple_mutualisateur", "suivi_etat"),
        _ => return None,
    })
}

fn valider_regime(
    regime: &str,
    payeur: &str,
    traitement: &str,
) -> Result<(), EntDbError> {
    if !REGIMES_JURIDIQUES.contains(&regime) {
        return Err(refus("régime juridique inconnu"));
    }
    if !PAYEURS.contains(&payeur) {
        return Err(refus("type de payeur inconnu"));
    }
    if !TRAITEMENTS.contains(&traitement) {
        return Err(refus("traitement inconnu"));
    }
    if traitement == "paie" && payeur != "organisme_gestion" {
        return Err(refus(
            "la paie de ScolIA ne concerne que l'organisme de gestion (V1)",
        ));
    }
    if traitement == "paie"
        && !matches!(
            regime,
            "droit_prive_ccn" | "droit_prive_code_travail" | "maitre_agree_contrat_simple"
        )
    {
        return Err(refus(
            "aucune paie pour un agent public, territorial, volontaire ou bénévole (R-RH81)",
        ));
    }
    if matches!(regime, "volontaire" | "benevole") && !matches!(traitement, "suivi" | "rien") {
        return Err(refus("un volontaire ou un bénévole : suivi ou rien (R-RH81)"));
    }
    Ok(())
}

fn erreur_ecriture(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        match d.code().as_deref() {
            Some("23P01") => return conflit("un régime couvre déjà cette période de l'engagement"),
            Some("23514") => return refus("régime incohérent (R-RH81, V1)"),
            _ => {}
        }
    }
    db(e)
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

#[derive(sqlx::FromRow)]
struct LigneRegime {
    id: Uuid,
    engagement_id: Uuid,
    nature: String,
    du: NaiveDate,
    au: Option<NaiveDate>,
    regime_juridique: String,
    payeur_type: String,
    payeur_organisme_id: Option<Uuid>,
    traitement: String,
    idcc: Option<String>,
    etat: String,
}

impl From<LigneRegime> for RegimeEngagementDto {
    fn from(l: LigneRegime) -> Self {
        Self {
            id: l.id,
            engagement_id: l.engagement_id,
            nature_engagement: l.nature,
            du: l.du,
            au: l.au,
            regime_juridique: l.regime_juridique,
            payeur_type: l.payeur_type,
            payeur_organisme_id: l.payeur_organisme_id,
            traitement: l.traitement,
            idcc: l.idcc,
            etat: l.etat,
        }
    }
}

const SELECT_REGIME: &str = "SELECT r.id, r.engagement_id, e.nature, r.du, r.au, r.regime_juridique, r.payeur_type, \
    r.payeur_organisme_id, r.traitement, r.idcc, r.etat \
    FROM ent_rh_regime_engagement r \
    JOIN ent_agent_engagement e ON e.etablissement_id = r.etablissement_id AND e.id = r.engagement_id";

impl PgEnt {
    async fn rh_regime_lire_ou_confirmer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::RhRegimeConfirmer)
            .await
            .is_err()
        {
            self.fin_exiger(etab, actor, role, Action::RhRegimeLire)
                .await?;
        }
        Ok(())
    }

    /// Propose le régime d'un engagement à une date (`rh.regime.confirmer`). Sans régime fourni, le serveur le déduit de la
    /// nature et de l'employeur de l'engagement ; la proposition reste à confirmer.
    pub async fn rh_proposer_regime_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        engagement: Uuid,
        s: &ProposerRegimeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RegimeEngagementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhRegimeConfirmer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (nature, employeur, du, au): (String, String, NaiveDate, Option<NaiveDate>) = sqlx::query_as(
            "SELECT nature, employeur_type, du, au FROM ent_agent_engagement WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(engagement)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if s.du < du || au.is_some_and(|a| s.du > a) {
            return Err(refus("le régime doit commencer pendant l'engagement"));
        }
        let (regime, payeur, traitement) = match (&s.regime_juridique, &s.payeur_type, &s.traitement) {
            (Some(r), Some(p), Some(t)) => (r.clone(), p.clone(), t.clone()),
            (None, None, None) => {
                let (r, p, t) = deduire_regime(&nature, &employeur)
                    .ok_or_else(|| refus("nature d'engagement à préciser : fournir le régime"))?;
                (r.to_string(), p.to_string(), t.to_string())
            }
            _ => {
                return Err(refus(
                    "fournir régime, payeur et traitement ensemble, ou aucun (déduction)",
                ))
            }
        };
        valider_regime(&regime, &payeur, &traitement)?;
        let idcc = (regime == "droit_prive_ccn").then_some("3218");
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_regime_engagement (id, etablissement_id, engagement_id, du, regime_juridique, payeur_type, \
                    payeur_organisme_id, traitement, idcc, etat, propose_par_user_id, propose_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'propose', $10, $11)",
        )
        .bind(id)
        .bind(etab)
        .bind(engagement)
        .bind(s.du)
        .bind(&regime)
        .bind(&payeur)
        .bind(s.payeur_organisme_id)
        .bind(&traitement)
        .bind(idcc)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "regime_engagement_propose",
            None,
            Some(id),
            Some(&traitement),
            maintenant,
        )
        .await?;
        let l: LigneRegime = sqlx::query_as(&format!("{SELECT_REGIME} WHERE r.etablissement_id = $1 AND r.id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into())
    }

    /// Confirme un régime proposé ★ (`rh.regime.confirmer`).
    pub async fn rh_confirmer_regime_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        regime: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<RegimeEngagementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhRegimeConfirmer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let traitement: Option<String> = sqlx::query_scalar(
            "UPDATE ent_rh_regime_engagement SET etat = 'confirme', confirme_par_user_id = $3, confirme_le = $4 \
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'propose' RETURNING traitement",
        )
        .bind(etab)
        .bind(regime)
        .bind(actor)
        .bind(maintenant)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(traitement) = traitement else {
            let existe: Option<bool> = sqlx::query_scalar(
                "SELECT true FROM ent_rh_regime_engagement WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(regime)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            return Err(if existe.is_some() {
                conflit("ce régime est déjà confirmé")
            } else {
                introuvable()
            });
        };
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "regime_engagement_confirme",
            None,
            Some(regime),
            Some(&traitement),
            maintenant,
        )
        .await?;
        let l: LigneRegime = sqlx::query_as(&format!("{SELECT_REGIME} WHERE r.etablissement_id = $1 AND r.id = $2"))
            .bind(etab)
            .bind(regime)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into())
    }

    /// Change de régime à une date (`rh.regime.confirmer`) : clôt le régime ouvert la veille et ouvre le suivant, confirmé
    /// d'emblée par l'auteur du changement (RHP-342).
    pub async fn rh_changer_regime_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        regime: Uuid,
        s: &ChangerRegimeBody,
        maintenant: DateTime<Utc>,
    ) -> Result<RegimeEngagementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhRegimeConfirmer)
            .await?;
        valider_regime(&s.regime_juridique, &s.payeur_type, &s.traitement)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (engagement, du, au): (Uuid, NaiveDate, Option<NaiveDate>) = sqlx::query_as(
            "SELECT engagement_id, du, au FROM ent_rh_regime_engagement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(regime)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if au.is_some() {
            return Err(conflit("ce régime est déjà clos"));
        }
        if s.du <= du {
            return Err(refus("le nouveau régime commence après le début de l'ancien"));
        }
        let fin_eng: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT au FROM ent_agent_engagement WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(engagement)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if fin_eng.is_some_and(|f| s.du > f) {
            return Err(refus("le changement doit tomber pendant l'engagement"));
        }
        sqlx::query(
            "UPDATE ent_rh_regime_engagement SET au = $3 - 1 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(regime)
        .bind(s.du)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        let id = Uuid::new_v4();
        let idcc = (s.regime_juridique == "droit_prive_ccn").then_some("3218");
        sqlx::query(
            "INSERT INTO ent_rh_regime_engagement (id, etablissement_id, engagement_id, du, regime_juridique, payeur_type, \
                    payeur_organisme_id, traitement, idcc, etat, propose_par_user_id, propose_le, confirme_par_user_id, confirme_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, 'confirme', $10, $11, $10, $11)",
        )
        .bind(id)
        .bind(etab)
        .bind(engagement)
        .bind(s.du)
        .bind(&s.regime_juridique)
        .bind(&s.payeur_type)
        .bind(s.payeur_organisme_id)
        .bind(&s.traitement)
        .bind(idcc)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "regime_engagement_change",
            None,
            Some(id),
            Some(&s.traitement),
            maintenant,
        )
        .await?;
        let l: LigneRegime = sqlx::query_as(&format!("{SELECT_REGIME} WHERE r.etablissement_id = $1 AND r.id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into())
    }

    /// Historique des régimes d'un engagement (`rh.regime.lire` ou `rh.regime.confirmer`).
    pub async fn rh_regimes_engagement_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        engagement: Uuid,
    ) -> Result<Vec<RegimeEngagementDto>, EntDbError> {
        self.rh_regime_lire_ou_confirmer(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneRegime> = sqlx::query_as(&format!(
            "{SELECT_REGIME} WHERE r.etablissement_id = $1 AND r.engagement_id = $2 ORDER BY r.du"
        ))
        .bind(etab)
        .bind(engagement)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(Into::into).collect())
    }

    /// Revue annuelle (RHP-367) : engagements en cours sans régime, et régimes proposés non confirmés.
    pub async fn rh_regimes_a_revoir_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        au: NaiveDate,
    ) -> Result<Vec<EngagementARevoirDto>, EntDbError> {
        self.rh_regime_lire_ou_confirmer(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT e.id, e.nature, CASE WHEN r.id IS NULL THEN 'sans_regime' ELSE 'a_confirmer' END \
               FROM ent_agent_engagement e \
               LEFT JOIN ent_rh_regime_engagement r ON r.etablissement_id = e.etablissement_id AND r.engagement_id = e.id \
                    AND daterange(r.du, r.au, '[]') @> $2::date \
              WHERE e.etablissement_id = $1 AND daterange(e.du, e.au, '[]') @> $2::date \
                AND (r.id IS NULL OR r.etat = 'propose') \
              ORDER BY e.nature, e.id",
        )
        .bind(etab)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(engagement_id, nature_engagement, motif)| EngagementARevoirDto {
                engagement_id,
                nature_engagement,
                motif,
            })
            .collect())
    }

    /// « Mon dossier, mes engagements et qui me paie » (RHP-364) : l'agent lit les siens, sans identifiant, sans montant.
    pub async fn rh_mes_engagements_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        au: NaiveDate,
    ) -> Result<Vec<MonEngagementDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, NaiveDate, Option<NaiveDate>, Option<String>, Option<String>, Option<String>, Option<String>)> =
            sqlx::query_as(
                "SELECT e.nature, e.du, e.au, r.regime_juridique, r.payeur_type, r.traitement, r.etat \
                   FROM ent_agent_engagement e \
                   JOIN ent_agent a ON a.etablissement_id = e.etablissement_id AND a.id = e.agent_id \
                   JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
                   LEFT JOIN ent_rh_regime_engagement r ON r.etablissement_id = e.etablissement_id AND r.engagement_id = e.id \
                        AND daterange(r.du, r.au, '[]') @> $3::date \
                  WHERE e.etablissement_id = $1 AND p.user_id = $2 \
                    AND (e.au IS NULL OR e.au >= $3) \
                  ORDER BY e.du, e.id",
            )
            .bind(etab)
            .bind(actor)
            .bind(au)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if l.is_empty() {
            return Err(introuvable());
        }
        Ok(l.into_iter()
            .map(|(nature, du, fin, regime, payeur, traitement, etat)| MonEngagementDto {
                nature_engagement: nature,
                du,
                au: fin,
                regime_juridique: regime,
                payeur_type: payeur,
                traitement,
                confirme: etat.as_deref() == Some("confirme"),
            })
            .collect())
    }

    /// Engagements en cours ou à venir d'un agent, pour les choisir dans un formulaire (régimes, contrats publics, états).
    /// Droit de lecture RH : régime, confirmation, contrats de l'EPLE ou états aux payeurs. Aucun montant.
    pub async fn rh_engagements_agent_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        agent: Uuid,
        au: NaiveDate,
    ) -> Result<Vec<EngagementAgentDto>, EntDbError> {
        let mut permis = false;
        for action in [
            Action::RhRegimeLire,
            Action::RhRegimeConfirmer,
            Action::RhPublicGerer,
            Action::RhEtatsExporter,
        ] {
            if self.fin_exiger(etab, actor, role, action).await.is_ok() {
                permis = true;
                break;
            }
        }
        if !permis {
            self.fin_exiger(etab, actor, role, Action::RhRegimeLire).await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT e.id, e.nature, e.du, e.au FROM ent_agent_engagement e \
              WHERE e.etablissement_id = $1 AND e.agent_id = $2 AND (e.au IS NULL OR e.au >= $3) \
              ORDER BY e.du, e.id",
        )
        .bind(etab)
        .bind(agent)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(engagement_id, nature_engagement, du, fin)| EngagementAgentDto {
                engagement_id,
                nature_engagement,
                du,
                au: fin,
            })
            .collect())
    }

    /// Effectifs par régime à une date (RHP-368) : agents distincts d'un régime confirmé ; toute cellule inférieure à
    /// `K_STANDARD` est masquée (R-RH25). Aucun total n'est rendu, donc aucune déduction par différence.
    pub async fn rh_effectifs_par_regime_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        au: NaiveDate,
    ) -> Result<Vec<EffectifRegimeDto>, EntDbError> {
        if self
            .fin_exiger(etab, actor, role, Action::RhRapports)
            .await
            .is_err()
        {
            if self
                .fin_exiger(etab, actor, role, Action::RhRegimeLire)
                .await
                .is_err()
            {
                self.fin_exiger(etab, actor, role, Action::RhRegimeConfirmer)
                    .await?;
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, String, i64)> = sqlx::query_as(
            "SELECT r.regime_juridique, r.traitement, count(DISTINCT e.agent_id)::BIGINT \
               FROM ent_rh_regime_engagement r \
               JOIN ent_agent_engagement e ON e.etablissement_id = r.etablissement_id AND e.id = r.engagement_id \
              WHERE r.etablissement_id = $1 AND r.etat = 'confirme' AND daterange(r.du, r.au, '[]') @> $2::date \
              GROUP BY 1, 2 ORDER BY 1, 2",
        )
        .bind(etab)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(regime_juridique, traitement, n)| {
                let masque = n < K_STANDARD;
                EffectifRegimeDto {
                    regime_juridique,
                    traitement,
                    effectif: (!masque).then_some(n),
                    masque,
                }
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deduction_des_regimes() {
        assert_eq!(deduire_regime("salarie_organisme", "organisme_gestion"), Some(("droit_prive_ccn", "organisme_gestion", "paie")));
        assert_eq!(deduire_regime("maitre_contractuel", "etat"), Some(("agent_public_etat", "etat_rectorat", "suivi")));
        assert_eq!(deduire_regime("aed", "etat"), Some(("droit_public_contractuel", "eple_mutualisateur", "suivi_etat")));
        assert_eq!(deduire_regime("aesh", "etat"), Some(("droit_public_contractuel", "etat_rectorat", "suivi_etat")));
        assert_eq!(deduire_regime("agent_collectivite", "collectivite"), Some(("fonctionnaire_territorial", "collectivite", "suivi")));
        assert_eq!(deduire_regime("service_civique", "aucun"), Some(("volontaire", "aucun", "suivi")));
        assert_eq!(deduire_regime("apprenti", "organisme_gestion"), Some(("droit_prive_code_travail", "aucun", "rien")));
        // Un employeur OGEC l'emporte sur la nature, sauf volontaire et bénévole.
        assert_eq!(deduire_regime("intervenant", "organisme_gestion"), Some(("droit_prive_ccn", "organisme_gestion", "paie")));
        assert_eq!(deduire_regime("benevole", "organisme_gestion"), Some(("benevole", "aucun", "rien")));
        // Nature ambiguë : jamais deviné.
        assert_eq!(deduire_regime("a_preciser", "inconnu"), None);
        assert_eq!(deduire_regime("mis_a_disposition", "autre_etablissement"), None);
    }

    #[test]
    fn toute_deduction_est_valide() {
        for nature in [
            "titulaire", "stagiaire", "contractuel", "vacataire", "maitre_contractuel", "maitre_agree", "delegue_auxiliaire",
            "aed", "aesh", "assistant_langue", "salarie_organisme", "agent_collectivite", "intervenant", "benevole",
            "service_civique", "apprenti", "stagiaire_ecole",
        ] {
            for employeur in ["etat", "collectivite", "organisme_gestion", "association", "aucun", "inconnu"] {
                if let Some((r, p, t)) = deduire_regime(nature, employeur) {
                    valider_regime(r, p, t).unwrap_or_else(|_| panic!("{nature}/{employeur} : {r} {p} {t}"));
                }
            }
        }
    }

    #[test]
    fn garde_r_rh81() {
        for r in ["agent_public_etat", "fonctionnaire_territorial", "volontaire", "benevole"] {
            assert!(valider_regime(r, "organisme_gestion", "paie").is_err(), "{r}");
        }
        assert!(valider_regime("droit_prive_ccn", "etat_rectorat", "paie").is_err());
        assert!(valider_regime("volontaire", "aucun", "suivi_etat").is_err());
        assert!(valider_regime("droit_prive_ccn", "organisme_gestion", "paie").is_ok());
    }
}
