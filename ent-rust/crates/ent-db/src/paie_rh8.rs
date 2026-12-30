//! Socle 49 (paie), lot RH8 (`docs/socles/49_PAIE.md` RR-14, RHP-211 à 222) : entretiens professionnels et formation.
//!
//! * **Échéances calculées** (RHP-211) : entretien de parcours dans les **12 mois** suivant l'embauche puis **tous les 4 ans**
//!   (un bilan à 8 ans compte comme entretien de parcours), **bilan à 8 ans** d'ancienneté ; accords plus courts non gérés ici ;
//! * **retour d'absence longue** (RHP-215) : toute absence d'au moins 180 jours [NV] (réglage d'établissement, comme la périodicité et le délai) qui s'est terminée récemment ouvre une
//!   échéance, **sans jamais lire la nature** de l'absence (R-RH6) ; les natures que la loi retient ne sont donc pas triées ;
//! * **compte rendu en deux parties** (RHP-214) : chaque partie est écrite puis signée par son auteur ; l'entretien ne se clôt que
//!   quand les deux sont signées (jamais signable seul) ; la direction ne signe pas pour le salarié ni l'inverse, et l'agent
//!   qui est lui-même le salarié ne signe pas la partie de l'employeur ; le salarié ne lit la partie de l'employeur qu'une fois
//!   signée ;
//! * **formation** : demande (salarié, responsable ou entretien), décision ★ (`rh.formation.gerer`, jamais sur sa propre demande,
//!   refus motivé), inscription, attestation, prise en charge OPCO, plan de développement des compétences annuel (totaux), historique
//!   personnel du salarié (RHP-222).
//! * droits : `rh.entretiens.gerer` (entretiens), `rh.formation.gerer` (décisions et plan) ; le salarié agit sur ses propres lignes.
//!
//! Hors de ce lot : rendez-vous dans l'agenda du socle 19 (la date prévue suffit ici), budget du socle 48, brouillon d'IA.

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Days, Months, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::paie_rh::*;
use sqlx::PgConnection;
use uuid::Uuid;

pub const TYPES_ENTRETIEN: [&str; 4] = ["parcours", "bilan_8_ans", "retour_absence", "annuel"];

/// Échéance de l'entretien de parcours : 12 mois après l'embauche, puis 4 ans après le dernier entretien de parcours ou bilan.
pub fn echeance_parcours(
    anciennete: NaiveDate,
    dernier: Option<NaiveDate>,
    periode_mois: u32,
) -> NaiveDate {
    match dernier {
        Some(d) => d
            .checked_add_months(Months::new(periode_mois))
            .unwrap_or(NaiveDate::MAX),
        None => anciennete
            .checked_add_months(Months::new(12))
            .unwrap_or(NaiveDate::MAX),
    }
}

/// Date du bilan à 8 ans d'ancienneté.
pub fn echeance_bilan(anciennete: NaiveDate) -> NaiveDate {
    anciennete
        .checked_add_months(Months::new(96))
        .unwrap_or(NaiveDate::MAX)
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

#[derive(sqlx::FromRow)]
struct LigneEntretien {
    id: Uuid,
    salarie_id: Uuid,
    type_entretien: String,
    prevu_le: NaiveDate,
    tenu_le: Option<NaiveDate>,
    etat: String,
    reprise_le: Option<NaiveDate>,
}

const SELECT_ENTRETIEN: &str = "SELECT id, salarie_id, type_entretien, prevu_le, tenu_le, etat, reprise_le FROM ent_rh_entretien";

#[derive(sqlx::FromRow)]
struct LignePartie {
    partie: String,
    texte: String,
    signe_le: Option<DateTime<Utc>>,
}

/// Salariés (un par employeur) dont l'utilisateur est l'agent.
async fn mes_salaries(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT s.id FROM ent_rh_salarie s \
           JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
           JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
          WHERE s.etablissement_id = $1 AND p.user_id = $2",
    )
    .bind(etab)
    .bind(user)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn charger(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<LigneEntretien, EntDbError> {
    sqlx::query_as(&format!(
        "{SELECT_ENTRETIEN} WHERE etablissement_id = $1 AND id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

/// Compose l'entretien et ses parties selon le regard du lecteur : le salarié ne voit la partie de l'employeur qu'une fois signée.
async fn composer(
    conn: &mut PgConnection,
    etab: Uuid,
    l: LigneEntretien,
    regard_salarie: bool,
) -> Result<EntretienDto, EntDbError> {
    let parties: Vec<LignePartie> = sqlx::query_as(
        "SELECT partie, texte, signe_le FROM ent_rh_entretien_partie \
          WHERE etablissement_id = $1 AND entretien_id = $2 ORDER BY partie",
    )
    .bind(etab)
    .bind(l.id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(EntretienDto {
        id: l.id,
        salarie_id: l.salarie_id,
        type_entretien: l.type_entretien,
        prevu_le: l.prevu_le,
        tenu_le: l.tenu_le,
        etat: l.etat,
        reprise_le: l.reprise_le,
        parties: parties
            .into_iter()
            .filter(|p| !(regard_salarie && p.partie == "employeur" && p.signe_le.is_none()))
            .map(|p| EntretienPartieDto {
                partie: p.partie,
                texte: p.texte,
                signee: p.signe_le.is_some(),
                signee_le: p.signe_le,
            })
            .collect(),
    })
}

#[derive(sqlx::FromRow)]
struct LigneFormation {
    id: Uuid,
    salarie_id: Uuid,
    origine: String,
    intitule: String,
    organisme: Option<String>,
    heures: i32,
    cout_centimes: i64,
    annee_plan: i32,
    etat: String,
    motif_refus: Option<String>,
    inscrit_du: Option<NaiveDate>,
    inscrit_au: Option<NaiveDate>,
    attestation_le: Option<NaiveDate>,
    opco_etat: String,
}

impl From<LigneFormation> for FormationDto {
    fn from(l: LigneFormation) -> Self {
        Self {
            id: l.id,
            salarie_id: l.salarie_id,
            origine: l.origine,
            intitule: l.intitule,
            organisme: l.organisme,
            heures: l.heures,
            cout_centimes: l.cout_centimes,
            annee_plan: l.annee_plan,
            etat: l.etat,
            motif_refus: l.motif_refus,
            inscrit_du: l.inscrit_du,
            inscrit_au: l.inscrit_au,
            attestation_le: l.attestation_le,
            opco_etat: l.opco_etat,
        }
    }
}

const SELECT_FORMATION: &str = "SELECT id, salarie_id, origine, intitule, organisme, heures, cout_centimes, annee_plan, etat, motif_refus, \
    inscrit_du, inscrit_au, attestation_le, opco_etat FROM ent_rh_formation_demande";

async fn charger_formation(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<LigneFormation, EntDbError> {
    sqlx::query_as(&format!(
        "{SELECT_FORMATION} WHERE etablissement_id = $1 AND id = $2 FOR UPDATE"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

fn texte_valide(t: &str, max: usize) -> bool {
    let t = t.trim();
    !t.is_empty() && t.chars().count() <= max && !t.chars().any(|c| c.is_control() && c != '\n')
}

impl PgEnt {
    async fn rh_gere_entretiens(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        self.a_action_etablissement(etab, actor, role, Action::RhEntretiensGerer)
            .await
    }

    async fn rh_gere_formation(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<bool, EntDbError> {
        self.a_action_etablissement(etab, actor, role, Action::RhFormationGerer)
            .await
    }

    /// Échéances d'entretien à venir dans `horizon_jours`, ou en retard (`rh.entretiens.gerer`).
    pub async fn rh_echeances_entretiens_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        au: NaiveDate,
        horizon_jours: u32,
    ) -> Result<Vec<EcheanceEntretienDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhEntretiensGerer)
            .await?;
        if horizon_jours > 730 {
            return Err(refus("horizon de 730 jours au plus"));
        }
        let limite = au
            .checked_add_days(Days::new(u64::from(horizon_jours)))
            .unwrap_or(au);
        let reglages = self.reglages_suivi(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Ancienneté (la plus ancienne des contrats en cours à la date), dernier entretien de parcours ou bilan tenu, bilan déjà tenu.
        let l: Vec<(Uuid, NaiveDate, Option<NaiveDate>, bool)> = sqlx::query_as(
            "SELECT c.salarie_id, min(c.anciennete_du), \
                    (SELECT max(e.tenu_le) FROM ent_rh_entretien e WHERE e.etablissement_id = c.etablissement_id AND e.salarie_id = c.salarie_id \
                        AND e.type_entretien IN ('parcours', 'bilan_8_ans') AND e.etat IN ('tenu', 'clos')), \
                    EXISTS (SELECT 1 FROM ent_rh_entretien e WHERE e.etablissement_id = c.etablissement_id AND e.salarie_id = c.salarie_id \
                        AND e.type_entretien = 'bilan_8_ans' AND e.etat IN ('tenu', 'clos')) \
               FROM ent_rh_contrat c \
              WHERE c.etablissement_id = $1 AND c.etat IN ('signe', 'en_cours') AND daterange(c.du, c.au, '[]') @> $2::date \
              GROUP BY c.etablissement_id, c.salarie_id ORDER BY 1",
        )
        .bind(etab)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut sortie = Vec::new();
        for (salarie, anciennete, dernier, bilan_fait) in l {
            let p = echeance_parcours(anciennete, dernier, reglages.parcours_mois.unsigned_abs());
            if p <= limite {
                sortie.push(EcheanceEntretienDto {
                    salarie_id: salarie,
                    type_entretien: "parcours".into(),
                    echeance_le: p,
                    en_retard: p < au,
                });
            }
            let b = echeance_bilan(anciennete);
            if !bilan_fait && b <= limite {
                sortie.push(EcheanceEntretienDto {
                    salarie_id: salarie,
                    type_entretien: "bilan_8_ans".into(),
                    echeance_le: b,
                    en_retard: b < au,
                });
            }
        }
        // Retour d'absence longue : seule la durée compte, jamais la nature.
        let r: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
            "WITH f AS (SELECT COALESCE((SELECT fuseau FROM ent_etablissement_parametre WHERE etablissement_id = $1), 'Europe/Paris') AS z) \
             SELECT DISTINCT s.id, (a.fin AT TIME ZONE f.z)::date \
               FROM ent_absp_absence a \
               CROSS JOIN f \
               JOIN ent_agent_engagement g ON g.etablissement_id = a.etablissement_id AND g.id = a.engagement_id \
               JOIN ent_rh_salarie s ON s.etablissement_id = g.etablissement_id AND s.agent_id = g.agent_id \
              WHERE a.etablissement_id = $1 AND a.cause = 'rh' \
                AND a.etat IN ('validee', 'prise_en_compte', 'decision_employeur', 'traitee', 'close', 'passee') \
                AND a.fin - a.debut >= make_interval(days => $3) \
                AND (a.fin AT TIME ZONE f.z)::date <= $2::date \
                AND (a.fin AT TIME ZONE f.z)::date >= ($2::date - 120) \
                AND NOT EXISTS (SELECT 1 FROM ent_rh_entretien e WHERE e.etablissement_id = s.etablissement_id AND e.salarie_id = s.id \
                                  AND e.type_entretien = 'retour_absence' AND e.etat <> 'annule' \
                                  AND e.reprise_le = (a.fin AT TIME ZONE f.z)::date) \
              ORDER BY 1, 2",
        )
        .bind(etab)
        .bind(au)
        .bind(reglages.retour_absence_jours)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        for (salarie, reprise) in r {
            let due = reprise
                .checked_add_days(Days::new(u64::from(
                    reglages.delai_retour_jours.unsigned_abs(),
                )))
                .unwrap_or(reprise);
            sortie.push(EcheanceEntretienDto {
                salarie_id: salarie,
                type_entretien: "retour_absence".into(),
                echeance_le: due,
                en_retard: due < au,
            });
        }
        sortie.sort_by(|a, b| {
            (a.echeance_le, a.salarie_id, &a.type_entretien).cmp(&(
                b.echeance_le,
                b.salarie_id,
                &b.type_entretien,
            ))
        });
        Ok(sortie)
    }

    /// Planifie un entretien (`rh.entretiens.gerer`).
    pub async fn rh_planifier_entretien_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        s: &PlanifierEntretienBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EntretienDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhEntretiensGerer)
            .await?;
        if !TYPES_ENTRETIEN.contains(&s.type_entretien.as_str()) {
            return Err(refus("type d'entretien inconnu"));
        }
        if (s.type_entretien == "retour_absence") != s.reprise_le.is_some() {
            return Err(refus(
                "la date de reprise ne va qu'avec l'entretien de retour d'absence",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_entretien (id, etablissement_id, salarie_id, type_entretien, prevu_le, reprise_le, cree_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(salarie)
        .bind(&s.type_entretien)
        .bind(s.prevu_le)
        .bind(s.reprise_le)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23505") => {
                conflit("un entretien de ce type est déjà planifié pour ce salarié")
            }
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23503") => refus("salarié inconnu dans cet établissement"),
            e => db(e),
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "entretien_planifie",
            Some(salarie),
            Some(id),
            Some(&s.type_entretien),
            maintenant,
        )
        .await?;
        let l = charger(&mut tx, etab, id).await?;
        let dto = composer(&mut tx, etab, l, false).await?;
        // Un entretien saisi après coup ne s'annonce pas.
        if s.prevu_le >= domain_eleve::horloge::date_paris(maintenant) {
            let corps = format!(
                "Un entretien est prévu le {}. Le détail est dans « Mon espace salarié ».",
                s.prevu_le.format("%d/%m/%Y")
            );
            let avis = crate::paie_rh_avis::Avis {
                kind: "rh_entretien",
                titre: "Un entretien est prévu",
                corps: &corps,
            };
            crate::paie_rh_avis::avertir_salarie(&mut tx, etab, salarie, avis, id, maintenant)
                .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Constate que l'entretien a eu lieu (`rh.entretiens.gerer`) ; le compte rendu peut alors être signé.
    pub async fn rh_tenir_entretien_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        entretien: Uuid,
        tenu_le: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<EntretienDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhEntretiensGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = charger(&mut tx, etab, entretien).await?;
        if cur.etat != "planifie" {
            return Err(conflit("l'entretien n'est plus à tenir"));
        }
        sqlx::query("UPDATE ent_rh_entretien SET etat = 'tenu', tenu_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(entretien)
            .bind(tenu_le)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "entretien_tenu",
            Some(cur.salarie_id),
            Some(entretien),
            Some(&cur.type_entretien),
            maintenant,
        )
        .await?;
        let l = charger(&mut tx, etab, entretien).await?;
        let dto = composer(&mut tx, etab, l, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Annule un entretien non clos (`rh.entretiens.gerer`).
    pub async fn rh_annuler_entretien_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        entretien: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhEntretiensGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = charger(&mut tx, etab, entretien).await?;
        if cur.etat != "planifie" {
            return Err(conflit("seul un entretien planifié s'annule"));
        }
        sqlx::query(
            "UPDATE ent_rh_entretien SET etat = 'annule' WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(entretien)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "entretien_annule",
            Some(cur.salarie_id),
            Some(entretien),
            Some(&cur.type_entretien),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Qui parle : la direction (partie `employeur`) ou le salarié lui-même (partie `salarie`). Renvoie l'entretien chargé.
    async fn rh_garde_partie(
        &self,
        tx: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        entretien: Uuid,
        partie: &str,
    ) -> Result<LigneEntretien, EntDbError> {
        let cur = charger(tx, etab, entretien).await?;
        let mes = mes_salaries(tx, etab, actor).await?;
        let suis_le_salarie = mes.contains(&cur.salarie_id);
        match partie {
            "salarie" => {
                if !suis_le_salarie {
                    return Err(EntDbError::Forbidden);
                }
            }
            "employeur" => {
                if suis_le_salarie
                    || crate::paie_rh3b::est_soi_meme(tx, etab, cur.salarie_id, actor).await?
                    || !self.rh_gere_entretiens(etab, actor, role).await?
                {
                    return Err(EntDbError::Forbidden);
                }
            }
            _ => return Err(refus("partie inconnue (employeur ou salarie)")),
        }
        Ok(cur)
    }

    /// Écrit (ou réécrit, tant qu'elle n'est pas signée) sa partie du compte rendu.
    pub async fn rh_ecrire_partie_entretien_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        entretien: Uuid,
        s: &EcrirePartieBody,
        maintenant: DateTime<Utc>,
    ) -> Result<EntretienDto, EntDbError> {
        if !texte_valide(&s.texte, 4000) {
            return Err(refus("texte de 1 à 4 000 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = self
            .rh_garde_partie(&mut tx, etab, actor, role, entretien, &s.partie)
            .await?;
        if !matches!(cur.etat.as_str(), "planifie" | "tenu") {
            return Err(conflit("le compte rendu de cet entretien est figé"));
        }
        let signee: Option<bool> = sqlx::query_scalar(
            "SELECT signe_le IS NOT NULL FROM ent_rh_entretien_partie WHERE etablissement_id = $1 AND entretien_id = $2 AND partie = $3",
        )
        .bind(etab)
        .bind(entretien)
        .bind(&s.partie)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if signee == Some(true) {
            return Err(conflit("cette partie est signée : elle ne se modifie plus"));
        }
        sqlx::query(
            "INSERT INTO ent_rh_entretien_partie (id, etablissement_id, entretien_id, partie, texte, redige_par_user_id, modifie_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7) \
             ON CONFLICT (etablissement_id, entretien_id, partie) DO UPDATE \
                SET texte = EXCLUDED.texte, redige_par_user_id = EXCLUDED.redige_par_user_id, modifie_le = EXCLUDED.modifie_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(entretien)
        .bind(&s.partie)
        .bind(s.texte.trim())
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "entretien_partie_ecrite",
            Some(cur.salarie_id),
            Some(entretien),
            Some(&s.partie),
            maintenant,
        )
        .await?;
        let l = charger(&mut tx, etab, entretien).await?;
        let dto = composer(&mut tx, etab, l, s.partie == "salarie").await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Signe sa partie du compte rendu ★ ; la seconde signature clôt l'entretien. Exige un entretien tenu.
    pub async fn rh_signer_partie_entretien_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        entretien: Uuid,
        partie: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<EntretienDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = self
            .rh_garde_partie(&mut tx, etab, actor, role, entretien, partie)
            .await?;
        if cur.etat != "tenu" {
            return Err(conflit("le compte rendu ne se signe qu'après l'entretien"));
        }
        let n = sqlx::query(
            "UPDATE ent_rh_entretien_partie SET signe_le = $4, signe_par_user_id = $5 \
              WHERE etablissement_id = $1 AND entretien_id = $2 AND partie = $3 AND signe_le IS NULL",
        )
        .bind(etab)
        .bind(entretien)
        .bind(partie)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit(
                "partie absente ou déjà signée : écrire le texte avant de signer",
            ));
        }
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "entretien_partie_signee",
            Some(cur.salarie_id),
            Some(entretien),
            Some(partie),
            maintenant,
        )
        .await?;
        let deux: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_rh_entretien_partie WHERE etablissement_id = $1 AND entretien_id = $2 AND signe_le IS NOT NULL",
        )
        .bind(etab)
        .bind(entretien)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deux == 2 {
            sqlx::query(
                "UPDATE ent_rh_entretien SET etat = 'clos' WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(entretien)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            journaliser_detail(
                &mut tx,
                etab,
                actor,
                "entretien_clos",
                Some(cur.salarie_id),
                Some(entretien),
                Some(&cur.type_entretien),
                maintenant,
            )
            .await?;
        }
        let l = charger(&mut tx, etab, entretien).await?;
        let dto = composer(&mut tx, etab, l, partie == "salarie").await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Lit un entretien : la direction (`rh.entretiens.gerer`) voit tout ; le salarié le sien, sans la partie de l'employeur non signée.
    pub async fn rh_entretien_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        entretien: Uuid,
    ) -> Result<EntretienDto, EntDbError> {
        let gere = self.rh_gere_entretiens(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = charger(&mut tx, etab, entretien).await?;
        let mine = mes_salaries(&mut tx, etab, actor)
            .await?
            .contains(&cur.salarie_id);
        if !gere && !mine {
            return Err(EntDbError::Forbidden);
        }
        // Sur son propre entretien, même la direction a le regard du salarié (partie employeur non signée masquée).
        let soi = crate::paie_rh3b::est_soi_meme(&mut tx, etab, cur.salarie_id, actor).await?;
        let dto = composer(&mut tx, etab, cur, !gere || mine || soi).await?;
        tx.commit().await.map_err(db)?;
        Ok(dto)
    }

    /// Entretiens d'un salarié : les siens, ou ceux d'un autre pour la direction.
    pub async fn rh_entretiens_du_salarie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
    ) -> Result<Vec<EntretienDto>, EntDbError> {
        let gere = self.rh_gere_entretiens(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mine = mes_salaries(&mut tx, etab, actor).await?.contains(&salarie);
        if !gere && !mine {
            return Err(EntDbError::Forbidden);
        }
        let ls: Vec<LigneEntretien> = sqlx::query_as(&format!(
            "{SELECT_ENTRETIEN} WHERE etablissement_id = $1 AND salarie_id = $2 AND etat <> 'annule' ORDER BY prevu_le DESC, id"
        ))
        .bind(etab)
        .bind(salarie)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut sortie = Vec::new();
        for l in ls {
            sortie.push(composer(&mut tx, etab, l, !gere || mine).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(sortie)
    }

    // ───────────────────────── Listes, « mon suivi » et réglages ─────────────────────────

    /// Entretiens de l'établissement, à venir d'abord (`rh.entretiens.gerer`), sans le texte des parties.
    pub async fn rh_entretiens_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<EntretienListeDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhEntretiensGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, String, NaiveDate, Option<NaiveDate>, String, bool, bool)> = sqlx::query_as(
            "SELECT e.id, e.salarie_id, e.type_entretien, e.prevu_le, e.tenu_le, e.etat, \
                    EXISTS (SELECT 1 FROM ent_rh_entretien_partie p WHERE p.etablissement_id = e.etablissement_id \
                              AND p.entretien_id = e.id AND p.partie = 'employeur' AND p.signe_le IS NOT NULL), \
                    EXISTS (SELECT 1 FROM ent_rh_entretien_partie p WHERE p.etablissement_id = e.etablissement_id \
                              AND p.entretien_id = e.id AND p.partie = 'salarie' AND p.signe_le IS NOT NULL) \
               FROM ent_rh_entretien e WHERE e.etablissement_id = $1 AND e.etat <> 'annule' \
              ORDER BY (e.etat = 'clos'), e.prevu_le, e.id LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    salarie_id,
                    type_entretien,
                    prevu_le,
                    tenu_le,
                    etat,
                    employeur_signee,
                    salarie_signee,
                )| EntretienListeDto {
                    id,
                    salarie_id,
                    type_entretien,
                    prevu_le,
                    tenu_le,
                    etat,
                    employeur_signee,
                    salarie_signee,
                },
            )
            .collect())
    }

    /// Salariés à choisir pour un entretien ou une formation (`rh.entretiens.gerer` ou `rh.formation.gerer`).
    pub async fn rh_suivi_salaries_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ent_types::paie_rh7::SalarieChoixDto>, EntDbError> {
        if !self.rh_gere_entretiens(etab, actor, role).await?
            && !self.rh_gere_formation(etab, actor, role).await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.rh_salaries_choix(etab).await
    }

    /// « Mon suivi » : mes entretiens (partie de l'employeur masquée tant qu'elle n'est pas signée) et mes formations.
    pub async fn rh_mon_suivi_a(&self, etab: Uuid, actor: Uuid) -> Result<MonSuiviDto, EntDbError> {
        let demande_ouverte = self.reglages_suivi(etab).await?.demande_par_salarie;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let salaries = mes_salaries(&mut tx, etab, actor).await?;
        let ls: Vec<LigneEntretien> = sqlx::query_as(&format!(
            "{SELECT_ENTRETIEN} WHERE etablissement_id = $1 AND salarie_id = ANY($2) AND etat <> 'annule' ORDER BY prevu_le DESC, id"
        ))
        .bind(etab)
        .bind(&salaries)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut entretiens = Vec::new();
        for l in ls {
            entretiens.push(composer(&mut tx, etab, l, true).await?);
        }
        let formations: Vec<LigneFormation> = sqlx::query_as(&format!(
            "{SELECT_FORMATION} WHERE etablissement_id = $1 AND salarie_id = ANY($2) ORDER BY annee_plan DESC, cree_le DESC, id"
        ))
        .bind(etab)
        .bind(&salaries)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(MonSuiviDto {
            salaries,
            entretiens,
            formations: formations.into_iter().map(Into::into).collect(),
            demande_ouverte,
        })
    }

    /// Réglages en vigueur (valeurs par défaut sans ligne). Droits contrôlés par l'appelant.
    async fn reglages_suivi(&self, etab: Uuid) -> Result<ReglagesSuiviDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(i32, i32, i32, bool)> = sqlx::query_as(
            "SELECT parcours_mois, retour_absence_jours, delai_retour_jours, demande_par_salarie \
               FROM ent_rh_suivi_reglage WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.map_or_else(
            ReglagesSuiviDto::default,
            |(parcours_mois, retour_absence_jours, delai_retour_jours, demande_par_salarie)| {
                ReglagesSuiviDto {
                    parcours_mois,
                    retour_absence_jours,
                    delai_retour_jours,
                    demande_par_salarie,
                }
            },
        ))
    }

    /// Lit les réglages (`rh.entretiens.gerer`, `rh.formation.gerer` ou `rh.parametrer`).
    pub async fn rh_reglages_suivi_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<ReglagesSuiviDto, EntDbError> {
        if !self.rh_gere_entretiens(etab, actor, role).await?
            && !self.rh_gere_formation(etab, actor, role).await?
            && !self
                .a_action_etablissement(etab, actor, role, Action::RhParametrer)
                .await?
        {
            return Err(EntDbError::Forbidden);
        }
        self.reglages_suivi(etab).await
    }

    /// Fixe les réglages (`rh.parametrer`), journalisé.
    pub async fn rh_fixer_reglages_suivi_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &ReglagesSuiviDto,
        maintenant: DateTime<Utc>,
    ) -> Result<ReglagesSuiviDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhParametrer)
            .await?;
        if !(12..=48).contains(&s.parcours_mois)
            || !(30..=730).contains(&s.retour_absence_jours)
            || !(1..=180).contains(&s.delai_retour_jours)
        {
            return Err(refus(
                "périodicité de 12 à 48 mois, absence de 30 à 730 jours, délai de 1 à 180 jours",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_rh_suivi_reglage (etablissement_id, parcours_mois, retour_absence_jours, delai_retour_jours, \
                    demande_par_salarie, modifie_par_user_id, modifie_le) VALUES ($1, $2, $3, $4, $5, $6, $7) \
             ON CONFLICT (etablissement_id) DO UPDATE SET parcours_mois = EXCLUDED.parcours_mois, \
                    retour_absence_jours = EXCLUDED.retour_absence_jours, delai_retour_jours = EXCLUDED.delai_retour_jours, \
                    demande_par_salarie = EXCLUDED.demande_par_salarie, modifie_par_user_id = EXCLUDED.modifie_par_user_id, \
                    modifie_le = EXCLUDED.modifie_le",
        )
        .bind(etab)
        .bind(s.parcours_mois)
        .bind(s.retour_absence_jours)
        .bind(s.delai_retour_jours)
        .bind(s.demande_par_salarie)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "suivi_reglage_modifie",
            None,
            None,
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(s.clone())
    }

    // ───────────────────────── Formation ─────────────────────────

    /// Demande de formation : le salarié pour lui-même, ou la direction pour un salarié (responsable ou issue d'un entretien).
    pub async fn rh_demander_formation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
        s: &DemanderFormationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<FormationDto, EntDbError> {
        if !texte_valide(&s.intitule, 120) || s.intitule.trim().chars().count() < 2 {
            return Err(refus("intitulé de 2 à 120 caractères"));
        }
        if s.organisme
            .as_deref()
            .is_some_and(|o| !texte_valide(o, 120) || o.trim().chars().count() < 2)
        {
            return Err(refus("organisme de 2 à 120 caractères"));
        }
        if !(1..=2000).contains(&s.heures)
            || !(0..=10_000_000).contains(&s.cout_centimes)
            || !(2020..=2100).contains(&s.annee_plan)
        {
            return Err(refus("durée, coût ou année hors limites"));
        }
        let gere = self.rh_gere_entretiens(etab, actor, role).await?
            || self.rh_gere_formation(etab, actor, role).await?;
        let ouverte = self.reglages_suivi(etab).await?.demande_par_salarie;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let pour_moi = mes_salaries(&mut tx, etab, actor).await?.contains(&salarie);
        if !pour_moi && !gere {
            return Err(EntDbError::Forbidden);
        }
        if pour_moi && !gere && !ouverte {
            return Err(refus(
                "dans cet établissement, la demande de formation passe par le responsable",
            ));
        }
        let origine = if pour_moi {
            "salarie"
        } else if s.entretien_id.is_some() {
            "entretien"
        } else {
            "responsable"
        };
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_formation_demande (id, etablissement_id, salarie_id, entretien_id, origine, intitule, organisme, heures, \
                    cout_centimes, souhaitee_du, annee_plan, demande_par_user_id, cree_le) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)",
        )
        .bind(id)
        .bind(etab)
        .bind(salarie)
        .bind(s.entretien_id)
        .bind(origine)
        .bind(s.intitule.trim())
        .bind(s.organisme.as_deref().map(str::trim))
        .bind(s.heures)
        .bind(s.cout_centimes)
        .bind(s.souhaitee_du)
        .bind(s.annee_plan)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23503") => refus("salarié ou entretien inconnu dans cet établissement"),
            e => db(e),
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "formation_demandee",
            Some(salarie),
            Some(id),
            Some(origine),
            maintenant,
        )
        .await?;
        let l = charger_formation(&mut tx, etab, id).await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into())
    }

    /// Décide une demande ★ (`rh.formation.gerer`) : jamais sa propre demande, refus motivé.
    pub async fn rh_decider_formation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        formation: Uuid,
        s: &DeciderFormationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<FormationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhFormationGerer)
            .await?;
        let motif = s
            .motif_refus
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty());
        if s.accepter == motif.is_some() {
            return Err(refus(
                "un refus est motivé ; une acceptation n'a pas de motif",
            ));
        }
        if motif.is_some_and(|m| !texte_valide(m, 300) || m.chars().count() < 3) {
            return Err(refus("motif de 3 à 300 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = charger_formation(&mut tx, etab, formation).await?;
        if crate::paie_rh3b::est_soi_meme(&mut tx, etab, cur.salarie_id, actor).await? {
            return Err(refus("on ne décide pas de sa propre demande de formation"));
        }
        if cur.etat != "demandee" {
            return Err(conflit("cette demande est déjà décidée"));
        }
        sqlx::query(
            "UPDATE ent_rh_formation_demande SET etat = $3, motif_refus = $4, decide_par_user_id = $5, decide_le = $6 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(formation)
        .bind(if s.accepter { "acceptee" } else { "refusee" })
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
            "formation_decidee",
            Some(cur.salarie_id),
            Some(formation),
            Some(if s.accepter { "acceptee" } else { "refusee" }),
            maintenant,
        )
        .await?;
        let l = charger_formation(&mut tx, etab, formation).await?;
        let avis = crate::paie_rh_avis::Avis {
            kind: "rh_formation_decision",
            titre: "Décision sur une formation",
            corps: "La réponse est dans « Mon espace salarié ».",
        };
        crate::paie_rh_avis::avertir_salarie(
            &mut tx,
            etab,
            cur.salarie_id,
            avis,
            formation,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into())
    }

    /// Inscrit à une session (`rh.formation.gerer`) : la demande doit être acceptée.
    pub async fn rh_inscrire_formation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        formation: Uuid,
        s: &InscrireFormationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<FormationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhFormationGerer)
            .await?;
        if s.au < s.du {
            return Err(refus("la fin précède le début"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = charger_formation(&mut tx, etab, formation).await?;
        if !matches!(cur.etat.as_str(), "acceptee" | "inscrite") {
            return Err(conflit(
                "seule une demande acceptée s'inscrit à une session",
            ));
        }
        sqlx::query(
            "UPDATE ent_rh_formation_demande SET etat = 'inscrite', inscrit_du = $3, inscrit_au = $4 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(formation)
        .bind(s.du)
        .bind(s.au)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "formation_inscrite",
            Some(cur.salarie_id),
            Some(formation),
            None,
            maintenant,
        )
        .await?;
        let l = charger_formation(&mut tx, etab, formation).await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into())
    }

    /// Dépose l'attestation de suivi (`rh.formation.gerer`) : la formation devient réalisée.
    pub async fn rh_attester_formation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        formation: Uuid,
        attestation_le: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<FormationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhFormationGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = charger_formation(&mut tx, etab, formation).await?;
        if cur.etat != "inscrite" {
            return Err(conflit("l'attestation suit une inscription"));
        }
        if cur.inscrit_du.is_some_and(|d| attestation_le < d) {
            return Err(refus(
                "l'attestation ne peut précéder le début de la session",
            ));
        }
        sqlx::query("UPDATE ent_rh_formation_demande SET etat = 'realisee', attestation_le = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(formation)
            .bind(attestation_le)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "formation_realisee",
            Some(cur.salarie_id),
            Some(formation),
            None,
            maintenant,
        )
        .await?;
        let l = charger_formation(&mut tx, etab, formation).await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into())
    }

    /// Suit la prise en charge par l'OPCO (`rh.formation.gerer`).
    pub async fn rh_opco_formation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        formation: Uuid,
        s: &OpcoFormationBody,
        maintenant: DateTime<Utc>,
    ) -> Result<FormationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhFormationGerer)
            .await?;
        if !matches!(
            s.opco_etat.as_str(),
            "a_demander" | "demandee" | "accordee" | "refusee"
        ) {
            return Err(refus("état OPCO inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = charger_formation(&mut tx, etab, formation).await?;
        if matches!(cur.etat.as_str(), "refusee" | "annulee") {
            return Err(conflit("demande refusée ou annulée"));
        }
        sqlx::query("UPDATE ent_rh_formation_demande SET opco_etat = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(formation)
            .bind(&s.opco_etat)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "formation_opco",
            Some(cur.salarie_id),
            Some(formation),
            Some(&s.opco_etat),
            maintenant,
        )
        .await?;
        let l = charger_formation(&mut tx, etab, formation).await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into())
    }

    /// Annule une demande non réalisée : le salarié la sienne tant qu'elle n'est pas décidée, la gestion jusqu'à la réalisation.
    pub async fn rh_annuler_formation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        formation: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let gere = self.rh_gere_formation(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cur = charger_formation(&mut tx, etab, formation).await?;
        let mine = mes_salaries(&mut tx, etab, actor)
            .await?
            .contains(&cur.salarie_id);
        if !gere && !(mine && cur.etat == "demandee") {
            return Err(EntDbError::Forbidden);
        }
        if matches!(cur.etat.as_str(), "realisee" | "annulee" | "refusee") {
            return Err(conflit("demande réalisée, refusée ou déjà annulée"));
        }
        sqlx::query("UPDATE ent_rh_formation_demande SET etat = 'annulee' WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(formation)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "formation_annulee",
            Some(cur.salarie_id),
            Some(formation),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Plan de développement des compétences d'une année (`rh.formation.gerer`) : demandes et totaux acceptés.
    pub async fn rh_plan_formation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: i32,
    ) -> Result<PlanFormationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::RhFormationGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ls: Vec<LigneFormation> = sqlx::query_as(&format!(
            "{SELECT_FORMATION} WHERE etablissement_id = $1 AND annee_plan = $2 ORDER BY cree_le, id"
        ))
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let compte =
            |l: &LigneFormation| matches!(l.etat.as_str(), "acceptee" | "inscrite" | "realisee");
        let budget = ls
            .iter()
            .filter(|l| compte(l))
            .map(|l| l.cout_centimes)
            .sum();
        let heures = ls
            .iter()
            .filter(|l| compte(l))
            .map(|l| i64::from(l.heures))
            .sum();
        Ok(PlanFormationDto {
            annee,
            demandes: ls.into_iter().map(Into::into).collect(),
            budget_accepte_centimes: budget,
            heures_acceptees: heures,
        })
    }

    /// Historique de formation d'un salarié (RHP-222) : le sien, ou celui d'un autre pour la gestion.
    pub async fn rh_historique_formation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        salarie: Uuid,
    ) -> Result<Vec<FormationDto>, EntDbError> {
        let gere = self.rh_gere_entretiens(etab, actor, role).await?
            || self.rh_gere_formation(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !gere && !mes_salaries(&mut tx, etab, actor).await?.contains(&salarie) {
            return Err(EntDbError::Forbidden);
        }
        let ls: Vec<LigneFormation> = sqlx::query_as(&format!(
            "{SELECT_FORMATION} WHERE etablissement_id = $1 AND salarie_id = $2 ORDER BY annee_plan DESC, cree_le DESC, id"
        ))
        .bind(etab)
        .bind(salarie)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ls.into_iter().map(Into::into).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(a: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, d).unwrap()
    }

    #[test]
    fn echeances_de_parcours_et_de_bilan() {
        // Première échéance : 12 mois après l'embauche ; ensuite 4 ans après le dernier entretien de parcours.
        assert_eq!(echeance_parcours(j(2024, 9, 1), None, 48), j(2025, 9, 1));
        assert_eq!(
            echeance_parcours(j(2024, 9, 1), Some(j(2025, 10, 3)), 48),
            j(2029, 10, 3)
        );
        assert_eq!(echeance_bilan(j(2024, 9, 1)), j(2032, 9, 1));
        // 29 février : retombe sur le dernier jour du mois.
        assert_eq!(
            echeance_parcours(j(2024, 1, 1), Some(j(2024, 2, 29)), 48),
            j(2028, 2, 29)
        );
        // Accord plus court : deux ans.
        assert_eq!(
            echeance_parcours(j(2024, 9, 1), Some(j(2025, 10, 3)), 24),
            j(2027, 10, 3)
        );
    }

    #[test]
    fn textes_valides() {
        assert!(texte_valide("Bilan : objectifs atteints.", 4000));
        assert!(!texte_valide("   ", 4000));
        assert!(!texte_valide(&"a".repeat(4001), 4000));
        assert!(!texte_valide("tab\tinterdit", 4000));
    }
}
