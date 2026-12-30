//! Socle 49 (paie), lot RH26 (`docs/socles/49_PAIE.md` RHP-357 à 359) : agents de la collectivité. **Aucune paie** (R-RH81).
//!
//! * habilitations (électrique, CACES, SST…) avec échéance, équipements de protection individuelle (EPI) remis et à renouveler ;
//! * accidents de service : **le fait seulement** (date, lieu, catégorie, transmission à la collectivité), jamais de description
//!   ni de lésion ni d'arrêt (R-RH6) ;
//! * export mensuel des absences vers la collectivité (RHP-359) : natures **codées non médicales**, sans motif ; seuls les agents dont
//!   l'engagement a pour payeur `collectivite` y figurent ;
//! * droit unique `rh.collectivite.gerer` ; la lecture de l'export est journalisée.
//!
//! Hors de ce lot : planning (emploi du temps du socle 20, non relu ici), formats propres à chaque collectivité (l'export est un CSV
//! `agent;nature;du;au` sur lequel on branchera un format demandé).

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::paie_rh::*;
use uuid::Uuid;

pub const HABILITATIONS: [&str; 8] = [
    "electrique",
    "caces",
    "sst",
    "incendie",
    "hygiene_alimentaire",
    "travail_en_hauteur",
    "produits_chimiques",
    "autre",
];
pub const EPI: [&str; 8] = [
    "chaussures",
    "gants",
    "casque",
    "vetement",
    "protection_auditive",
    "lunettes",
    "masque",
    "autre",
];
pub const LIEUX: [&str; 3] = ["etablissement", "trajet", "exterieur"];
pub const CATEGORIES_ACCIDENT: [&str; 6] = [
    "chute",
    "manutention",
    "outil",
    "circulation",
    "produit",
    "autre",
];

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

/// Premier jour du mois suivant.
fn mois_suivant(m: NaiveDate) -> NaiveDate {
    if m.month() == 12 {
        NaiveDate::from_ymd_opt(m.year() + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(m.year(), m.month() + 1, 1)
    }
    .unwrap_or(NaiveDate::MAX)
}

/// Protège une cellule CSV : jamais de séparateur ni de saut de ligne dans une valeur.
fn csv_sur(v: &str) -> String {
    v.chars()
        .map(|c| if c == ';' || c.is_control() { ' ' } else { c })
        .collect()
}

impl PgEnt {
    async fn rh_agent_existe(
        tx: &mut sqlx::PgConnection,
        etab: Uuid,
        agent: Uuid,
    ) -> Result<(), EntDbError> {
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_agent WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(agent)
        .fetch_one(tx)
        .await
        .map_err(db)?;
        if ok {
            Ok(())
        } else {
            Err(introuvable())
        }
    }

    /// Déclare une habilitation d'un agent (`rh.collectivite.gerer`).
    pub async fn rh_declarer_habilitation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        agent: Uuid,
        s: &DeclarerHabilitationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<HabilitationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhCollectiviteGerer)
            .await?;
        if !HABILITATIONS.contains(&s.type_habilitation.as_str()) {
            return Err(refus("type d'habilitation inconnu"));
        }
        if s.valide_jusqu_au.is_some_and(|v| v < s.obtenue_le) {
            return Err(refus("la validité précède l'obtention"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Self::rh_agent_existe(&mut tx, etab, agent).await?;
        // R-RH41 : personne ne s'attribue sa propre habilitation.
        if crate::individu::compte_est_agent(&mut tx, etab, actor, agent).await? {
            return Err(EntDbError::Forbidden);
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_habilitation (id, etablissement_id, agent_id, type_habilitation, obtenue_le, valide_jusqu_au, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(agent)
        .bind(&s.type_habilitation)
        .bind(s.obtenue_le)
        .bind(s.valide_jusqu_au)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "habilitation_declaree",
            None,
            Some(id),
            Some(&s.type_habilitation),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(HabilitationDto {
            id,
            agent_id: agent,
            type_habilitation: s.type_habilitation.clone(),
            obtenue_le: s.obtenue_le,
            valide_jusqu_au: s.valide_jusqu_au,
            expiree: s
                .valide_jusqu_au
                .is_some_and(|v| v < domain_eleve::horloge::date_paris(maintenant)),
        })
    }

    /// Habilitations d'un agent, ou toutes celles qui expirent avant `avant` (`rh.collectivite.gerer`).
    pub async fn rh_habilitations_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        agent: Option<Uuid>,
        expirent_avant: Option<NaiveDate>,
        au: NaiveDate,
    ) -> Result<Vec<HabilitationDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhCollectiviteGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT id, agent_id, type_habilitation, obtenue_le, valide_jusqu_au FROM ent_rh_habilitation \
              WHERE etablissement_id = $1 AND ($2::uuid IS NULL OR agent_id = $2) \
                AND ($3::date IS NULL OR (valide_jusqu_au IS NOT NULL AND valide_jusqu_au <= $3)) \
              ORDER BY valide_jusqu_au NULLS LAST, id",
        )
        .bind(etab)
        .bind(agent)
        .bind(expirent_avant)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, agent_id, t, o, v)| HabilitationDto {
                id,
                agent_id,
                type_habilitation: t,
                obtenue_le: o,
                valide_jusqu_au: v,
                expiree: v.is_some_and(|v| v < au),
            })
            .collect())
    }

    /// Enregistre la remise d'un EPI (`rh.collectivite.gerer`).
    pub async fn rh_remettre_epi_agent_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        agent: Uuid,
        s: &RemettreEpiBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EpiDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhCollectiviteGerer)
            .await?;
        if !EPI.contains(&s.categorie.as_str()) {
            return Err(refus("catégorie d'EPI inconnue"));
        }
        if s.a_renouveler_le.is_some_and(|r| r < s.remis_le) {
            return Err(refus("le renouvellement précède la remise"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Self::rh_agent_existe(&mut tx, etab, agent).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_epi_agent (id, etablissement_id, agent_id, categorie, remis_le, a_renouveler_le, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(agent)
        .bind(&s.categorie)
        .bind(s.remis_le)
        .bind(s.a_renouveler_le)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "epi_remis",
            None,
            Some(id),
            Some(&s.categorie),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(EpiDto {
            id,
            agent_id: agent,
            categorie: s.categorie.clone(),
            remis_le: s.remis_le,
            a_renouveler_le: s.a_renouveler_le,
            a_renouveler: s
                .a_renouveler_le
                .is_some_and(|r| r <= domain_eleve::horloge::date_paris(maintenant)),
        })
    }

    /// EPI d'un agent, ou tous ceux à renouveler à la date donnée (`rh.collectivite.gerer`).
    pub async fn rh_epi_agent_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        agent: Option<Uuid>,
        seulement_a_renouveler: bool,
        au: NaiveDate,
    ) -> Result<Vec<EpiDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhCollectiviteGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT id, agent_id, categorie, remis_le, a_renouveler_le FROM ent_rh_epi_agent \
              WHERE etablissement_id = $1 AND ($2::uuid IS NULL OR agent_id = $2) \
                AND (NOT $3 OR (a_renouveler_le IS NOT NULL AND a_renouveler_le <= $4)) \
              ORDER BY remis_le DESC, id",
        )
        .bind(etab)
        .bind(agent)
        .bind(seulement_a_renouveler)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(id, agent_id, categorie, remis_le, r)| EpiDto {
                id,
                agent_id,
                categorie,
                remis_le,
                a_renouveler_le: r,
                a_renouveler: r.is_some_and(|r| r <= au),
            })
            .collect())
    }

    /// Déclare un accident de service : le fait seulement (`rh.collectivite.gerer`).
    pub async fn rh_declarer_accident_service_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        agent: Uuid,
        s: &DeclarerAccidentServiceBody,
        maintenant: DateTime<Utc>,
    ) -> Result<AccidentServiceDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhCollectiviteGerer)
            .await?;
        if !LIEUX.contains(&s.lieu.as_str()) || !CATEGORIES_ACCIDENT.contains(&s.categorie.as_str())
        {
            return Err(refus("lieu ou catégorie d'accident inconnu"));
        }
        if s.survenu_le > domain_eleve::horloge::date_paris(maintenant) {
            return Err(refus("un accident ne se déclare pas avant d'être survenu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Self::rh_agent_existe(&mut tx, etab, agent).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_accident_service (id, etablissement_id, agent_id, survenu_le, lieu, categorie, declare_par_user_id, declare_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(agent)
        .bind(s.survenu_le)
        .bind(&s.lieu)
        .bind(&s.categorie)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "accident_service_declare",
            None,
            Some(id),
            Some(&s.categorie),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(AccidentServiceDto {
            id,
            agent_id: agent,
            survenu_le: s.survenu_le,
            lieu: s.lieu.clone(),
            categorie: s.categorie.clone(),
            transmis_collectivite_le: None,
        })
    }

    /// Note la transmission d'un accident à la collectivité (`rh.collectivite.gerer`), une seule fois.
    pub async fn rh_transmettre_accident_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        accident: Uuid,
        le: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhCollectiviteGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_rh_accident_service SET transmis_collectivite_le = $3 \
              WHERE etablissement_id = $1 AND id = $2 AND transmis_collectivite_le IS NULL AND survenu_le <= $3",
        )
        .bind(etab)
        .bind(accident)
        .bind(le)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_rh_accident_service WHERE etablissement_id = $1 AND id = $2)")
                .bind(etab)
                .bind(accident)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            return Err(if existe {
                conflit("accident déjà transmis, ou date antérieure à l'accident")
            } else {
                introuvable()
            });
        }
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "accident_service_transmis",
            None,
            Some(accident),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Accidents de service (un agent, ou tous ceux pas encore transmis) (`rh.collectivite.gerer`).
    pub async fn rh_accidents_service_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        agent: Option<Uuid>,
        seulement_non_transmis: bool,
    ) -> Result<Vec<AccidentServiceDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhCollectiviteGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, NaiveDate, String, String, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT id, agent_id, survenu_le, lieu, categorie, transmis_collectivite_le FROM ent_rh_accident_service \
              WHERE etablissement_id = $1 AND ($2::uuid IS NULL OR agent_id = $2) AND (NOT $3 OR transmis_collectivite_le IS NULL) \
              ORDER BY survenu_le DESC, id",
        )
        .bind(etab)
        .bind(agent)
        .bind(seulement_non_transmis)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(id, agent_id, survenu_le, lieu, categorie, t)| AccidentServiceDto {
                    id,
                    agent_id,
                    survenu_le,
                    lieu,
                    categorie,
                    transmis_collectivite_le: t,
                },
            )
            .collect())
    }

    /// Export mensuel des absences des agents de la collectivité (RHP-359) : natures codées, jamais médicales. Journalisé.
    pub async fn rh_export_collectivite_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mois: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<ExportCollectiviteDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhCollectiviteGerer)
            .await?;
        if mois.day() != 1 {
            return Err(refus("le mois s'indique par son premier jour"));
        }
        let fin = mois_suivant(mois);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, String, NaiveDate, NaiveDate)> = sqlx::query_as(
            "WITH f AS (SELECT COALESCE((SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1), 'Europe/Paris') AS z) \
             SELECT g.agent_id, \
                    CASE n.famille WHEN 'conges' THEN 'conge_paye' WHEN 'greve' THEN 'greve' \
                         WHEN 'autorisation' THEN 'autorisation_absence' WHEN 'representation' THEN 'autorisation_absence' \
                         ELSE 'absence' END, \
                    GREATEST((a.debut AT TIME ZONE f.z)::date, $2::date), \
                    LEAST(((a.fin - interval '1 microsecond') AT TIME ZONE f.z)::date, ($3::date - 1)) \
               FROM ent_absp_absence a \
               CROSS JOIN f \
               LEFT JOIN ent_absp_nature n ON n.id = a.nature_id \
               JOIN ent_agent_engagement g ON g.etablissement_id = a.etablissement_id AND g.id = a.engagement_id \
              WHERE a.etablissement_id = $1 AND a.cause = 'rh' \
                AND a.etat IN ('validee', 'prise_en_compte', 'decision_employeur', 'traitee', 'close', 'passee') \
                AND (a.debut AT TIME ZONE f.z) < $3::date AND (a.fin AT TIME ZONE f.z) > $2::date \
                AND EXISTS (SELECT 1 FROM ent_rh_regime_engagement r WHERE r.etablissement_id = a.etablissement_id AND r.engagement_id = a.engagement_id \
                              AND r.etat = 'confirme' AND r.payeur_type = 'collectivite' \
                              AND daterange(r.du, r.au, '[]') && daterange($2::date, $3::date, '[)')) \
              ORDER BY 1, 3, 2",
        )
        .bind(etab)
        .bind(mois)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "export_collectivite_lu",
            None,
            None,
            Some("mensuel"),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        let mut csv = String::from("agent;nature;du;au\n");
        let mut lignes = Vec::with_capacity(l.len());
        for (agent_id, nature_code, du, au) in l {
            csv.push_str(&format!(
                "{};{};{};{}\n",
                agent_id,
                csv_sur(&nature_code),
                du,
                au
            ));
            lignes.push(ExportCollectiviteLigneDto {
                agent_id,
                nature_code,
                du,
                au,
            });
        }
        Ok(ExportCollectiviteDto { mois, lignes, csv })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mois_suivant_et_csv() {
        let d = |a, m, j| NaiveDate::from_ymd_opt(a, m, j).unwrap();
        assert_eq!(mois_suivant(d(2026, 12, 1)), d(2027, 1, 1));
        assert_eq!(mois_suivant(d(2026, 2, 1)), d(2026, 3, 1));
        assert_eq!(csv_sur("a;b\nc"), "a b c");
    }
}
