//! Socle 49 (paie), RH11 : **saisie à l'écran des taux et paramètres nationaux** (RHP-280, RHP-281, R-RH53).
//!
//! Le référentiel est **commun à tous les établissements**. Aucun droit nouveau et aucun rôle par défaut élargi : il faut
//! `rh.parametrer` (aucun rôle historique ne l'a, RH0), **et** soit un compte d'opérateur de la plateforme (`plt_operateur`
//! actif), soit une instance à un seul établissement. Ainsi, sur une instance partagée, le personnel d'un établissement ne
//! change jamais les taux des autres. La saisie et la validation sont faites par deux individus différents.

use crate::internat_nuit::{conflit, db};
use crate::paie_rh1::journaliser;
use crate::paie_rh11::CATALOGUE_NATIONAL;
use crate::paie_rh13a::introuvable;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::paie_rh::{ParametreDto, SaisirParametreBody};
use ent_types::paie_virements::{CatalogueNationalDto, TauxNationauxDto};
use uuid::Uuid;

const PREFIXE: &str = "compte:";

#[derive(sqlx::FromRow)]
struct Ligne {
    id: Uuid,
    code: String,
    cle: String,
    idcc: Option<String>,
    version: i32,
    valeur: i64,
    unite: String,
    du: NaiveDate,
    au: Option<NaiveDate>,
    source_texte: String,
    source_url: Option<String>,
    etat: String,
    saisi_par: String,
    valide_par: Option<String>,
}

impl PgEnt {
    async fn peut_modifier_taux(&self, actor: Uuid) -> Result<bool, EntDbError> {
        let operateur: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM plt_operateur WHERE user_id = $1 AND actif AND role IN ('operateur', 'equipe'))",
        )
        .bind(actor)
        .fetch_one(self.pool())
        .await
        .map_err(db)?;
        if operateur {
            return Ok(true);
        }
        let n: i64 = sqlx::query_scalar(// Un établissement peut n'exister que par ses adhésions (voir `tenant_tx::etablissements_systeme`) : les deux comptent,
        // sinon une instance à plusieurs établissements passerait pour mono-établissement.
        "SELECT count(*) FROM (SELECT id FROM ent_etablissement UNION SELECT etablissement_id FROM ent_membership) e")
            .fetch_one(self.pool())
            .await
            .map_err(db)?;
        Ok(n <= 1)
    }

    async fn exiger_modifier_taux(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        if self.peut_modifier_taux(actor).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    async fn tracer_taux(
        &self,
        etab: Uuid,
        actor: Uuid,
        geste: &str,
        id: Uuid,
        le: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        journaliser(&mut tx, etab, actor, geste, None, Some(id), le).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Valeurs à valider et en vigueur à `date`, avec le catalogue (`rh.parametrer`).
    pub async fn rh_taux_nationaux_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        date: NaiveDate,
    ) -> Result<TauxNationauxDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        let l: Vec<Ligne> = sqlx::query_as(
            "SELECT id, code, cle, idcc, version, valeur, unite, du, au, source_texte, source_url, etat, saisi_par, valide_par \
               FROM ent_paie_parametre WHERE etat = 'saisi' OR (etat = 'valide' AND (au IS NULL OR au >= $1)) \
              ORDER BY (etat = 'saisi') DESC, code, cle, du",
        )
        .bind(date)
        .fetch_all(self.pool())
        .await
        .map_err(db)?;
        let moi = format!("{PREFIXE}{actor}");
        let mes_saisies = l
            .iter()
            .filter(|x| x.etat == "saisi" && x.saisi_par == moi)
            .map(|x| x.id)
            .collect();
        // Les identifiants de compte ne sortent pas.
        let nom = |s: String| {
            if s.starts_with(PREFIXE) {
                "un compte habilité".to_string()
            } else {
                s
            }
        };
        Ok(TauxNationauxDto {
            peut_modifier: self.peut_modifier_taux(actor).await?,
            catalogue: CATALOGUE_NATIONAL
                .iter()
                .map(|c| CatalogueNationalDto {
                    code: c.0.to_string(),
                    unite: c.1.to_string(),
                    conventionnel: c.2,
                    cle_requise: c.3,
                })
                .collect(),
            valeurs: l
                .into_iter()
                .map(|x| ParametreDto {
                    id: x.id,
                    code: x.code,
                    cle: x.cle,
                    idcc: x.idcc,
                    version: x.version,
                    valeur: x.valeur,
                    unite: x.unite,
                    du: x.du,
                    au: x.au,
                    source_texte: x.source_texte,
                    source_url: x.source_url,
                    etat: x.etat,
                    saisi_par: nom(x.saisi_par),
                    valide_par: x.valide_par.map(&nom),
                })
                .collect(),
            mes_saisies,
        })
    }

    pub async fn rh_taux_saisir_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        corps: &SaisirParametreBody,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.exiger_modifier_taux(etab, actor, role).await?;
        let id = self
            .paie_parametre_saisir(corps, &format!("{PREFIXE}{actor}"), maintenant)
            .await?;
        self.tracer_taux(etab, actor, "parametre_national_saisi", id, maintenant)
            .await?;
        Ok(id)
    }

    /// Valide une valeur : jamais par l'individu qui l'a saisie, à quelque compte que ce soit.
    pub async fn rh_taux_valider_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.exiger_modifier_taux(etab, actor, role).await?;
        let saisi: Option<String> =
            sqlx::query_scalar("SELECT saisi_par FROM ent_paie_parametre WHERE id = $1")
                .bind(id)
                .fetch_optional(self.pool())
                .await
                .map_err(db)?;
        let saisi = saisi.ok_or_else(introuvable)?;
        if let Some(auteur) = saisi
            .strip_prefix(PREFIXE)
            .and_then(|s| Uuid::parse_str(s).ok())
        {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let meme = crate::individu::meme_individu(&mut tx, etab, auteur, actor).await?;
            tx.commit().await.map_err(db)?;
            if meme {
                return Err(conflit(
                    "la validation est faite par une autre personne que la saisie",
                ));
            }
        }
        self.paie_parametre_valider(id, &format!("{PREFIXE}{actor}"), maintenant)
            .await?;
        self.tracer_taux(etab, actor, "parametre_national_valide", id, maintenant)
            .await
    }

    pub async fn rh_taux_retirer_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.exiger_modifier_taux(etab, actor, role).await?;
        self.paie_parametre_retirer(id).await?;
        self.tracer_taux(etab, actor, "parametre_national_retire", id, maintenant)
            .await
    }
}
