//! Socle 49 (paie), lots RH4b et RH4c (`docs/socles/49_PAIE.md` §11 ; RHP-165 à 168, 171 à 180 ; R-RH16, R-RH22) : décisions
//! de la direction, variables posées à la main, contestation par le salarié, contrôles de la période, arrêté et réouverture.
//!
//! * une **prime ou indemnité** n'existe que par une **décision** (`paie.variables.decider`), jamais pour soi-même, et une
//!   décision ne finance qu'**une** variable vivante ;
//! * retenue, acompte, avance, transport : montant en centimes **et motif** ;
//! * le salarié **conteste** une variable qui le concerne, la gestion répond (un seul différend ouvert par variable) ;
//! * `controler_periode` (fonction pure du domaine) donne les anomalies ; une anomalie **bloquante** doit être **motivée**
//!   par la personne qui arrête avant l'arrêté ;
//! * **arrêté** (`paie.arreter`) : jamais par quelqu'un dont les propres variables sont dans la période (R-RH22), valide les
//!   brouillons restants puis fige la période (déclencheurs de 2988) ; rejoué, il rend la même période ;
//! * **réouverture** motivée, seulement si aucun calcul de paie n'existe pour le mois et si aucun mois suivant n'est arrêté.
//!
//! Hors de ce lot : ré-authentification par passkey (couche HTTP), pièce justificative d'une variable manuelle, notification
//! (socle 8), écrans (RH-W2, RH-W3).

use crate::internat_nuit::{conflit, db, refus};
use crate::paie_rh1::journaliser_detail;
use crate::paie_rh3b::{est_ma_fiche, est_soi_meme};
use crate::paie_rh4::variables_de;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::paie_rh::{controler_periode, SalarieCtl, SeuilsCtl, VariableCtl};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::paie_rh::*;
use uuid::Uuid;

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn texte_ok(t: &str, min: usize, max: usize) -> bool {
    let n = t.trim().chars().count();
    n >= min && n <= max && !t.chars().any(char::is_control)
}

/// Rubriques posables à la main : (code, origine, libellé).
const RUBRIQUES_MANUELLES: [(&str, &str, &str); 6] = [
    ("prime", "prime", "Prime décidée par la direction"),
    ("indemnite", "prime", "Indemnité décidée par la direction"),
    ("retenue", "retenue", "Retenue"),
    ("acompte", "retenue", "Acompte"),
    ("avance", "retenue", "Avance sur salaire"),
    ("indemnite_transport", "transport", "Indemnité de transport"),
];

/// Seuil d'alerte d'écart avec le mois précédent (S-4904), en pourcents ; paramétrable plus tard sans changer le contrôle.
const ECART_PCT: i64 = 30;

type LigneContestation = (Uuid, Uuid, Uuid, String, String, Option<String>);

fn contestation_dto(l: LigneContestation) -> ContestationDto {
    ContestationDto {
        id: l.0,
        variable_id: l.1,
        salarie_id: l.2,
        motif: l.3,
        etat: l.4,
        reponse: l.5,
    }
}

impl PgEnt {
    /// Prend une décision de prime ou d'indemnité (`paie.variables.decider`) ; jamais pour soi-même.
    pub async fn rh_prendre_decision_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &PrendreDecisionBody,
        maintenant: DateTime<Utc>,
    ) -> Result<DecisionPaieDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieVariablesDecider)
            .await?;
        if !["prime", "indemnite"].contains(&s.nature.as_str()) {
            return Err(refus("nature de décision inconnue"));
        }
        if !(1..=100_000_000).contains(&s.montant_centimes) {
            return Err(refus("montant hors limites"));
        }
        if !texte_ok(&s.motif, 3, 200) {
            return Err(refus("motif de 3 à 200 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_scalar::<_, bool>(
            "SELECT true FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(s.salarie_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if est_soi_meme(&mut tx, etab, s.salarie_id, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_decision (id, etablissement_id, salarie_id, nature, montant_centimes, motif, decide_par_user_id, \
                    decide_le) VALUES ($1, $2, $3, $4, $5, btrim($6), $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(s.salarie_id)
        .bind(&s.nature)
        .bind(s.montant_centimes)
        .bind(&s.motif)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "decision_prise",
            Some(s.salarie_id),
            Some(id),
            Some(&s.nature),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(DecisionPaieDto {
            id,
            salarie_id: s.salarie_id,
            nature: s.nature.clone(),
            montant_centimes: s.montant_centimes,
            motif: s.motif.trim().to_string(),
        })
    }

    /// Pose une variable à la main dans une période ouverte (`paie.variables.gerer`).
    pub async fn rh_poser_variable_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        periode: Uuid,
        s: &PoserVariableBody,
        maintenant: DateTime<Utc>,
    ) -> Result<VariableDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieVariablesGerer)
            .await?;
        let (code, origine, libelle) = RUBRIQUES_MANUELLES
            .iter()
            .find(|r| r.0 == s.rubrique)
            .ok_or_else(|| refus("rubrique inconnue"))?;
        let motif = s.motif.as_deref().map(str::trim).filter(|m| !m.is_empty());
        if motif.is_some_and(|m| !texte_ok(m, 3, 200)) {
            return Err(refus("motif de 3 à 200 caractères"));
        }
        let decisionnelle = *origine == "prime";
        if decisionnelle && s.decision_id.is_none() {
            return Err(refus(
                "une prime ou indemnité exige une décision de la direction",
            ));
        }
        if !decisionnelle && (s.decision_id.is_some() || motif.is_none()) {
            return Err(refus(
                "une retenue, avance ou indemnité de transport est motivée, sans décision",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (employeur, mois, etat): (Uuid, NaiveDate, String) = sqlx::query_as(
            "SELECT employeur_id, mois, etat FROM ent_rh_periode WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(periode)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if etat != "ouverte" {
            return Err(conflit("la période est arrêtée"));
        }
        sqlx::query_scalar::<_, bool>(
            "SELECT true FROM ent_rh_salarie WHERE etablissement_id = $1 AND id = $2 AND employeur_id = $3",
        )
        .bind(etab)
        .bind(s.salarie_id)
        .bind(employeur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| refus("ce salarié n'est pas à cet employeur"))?;
        // R-RH41 : jamais ses propres variables.
        if est_soi_meme(&mut tx, etab, s.salarie_id, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        let (montant, source_type) = if let Some(d) = s.decision_id {
            let (nature, montant, salarie): (String, i64, Uuid) = sqlx::query_as(
                "SELECT nature, montant_centimes, salarie_id FROM ent_rh_decision WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(d)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(|| refus("décision inconnue"))?;
            if salarie != s.salarie_id || nature != *code {
                return Err(refus(
                    "la décision ne correspond ni au salarié ni à la rubrique",
                ));
            }
            (montant, "decision")
        } else {
            let m = s.montant_centimes.unwrap_or(0);
            if !(1..=100_000_000).contains(&m) {
                return Err(refus("montant hors limites"));
            }
            (if *origine == "retenue" { -m } else { m }, "manuelle")
        };
        sqlx::query(
            "INSERT INTO ent_rh_rubrique (id, etablissement_id, code, libelle, origine, unite) VALUES ($1, $2, $3, $4, $5, 'centimes') \
             ON CONFLICT (etablissement_id, code) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(code)
        .bind(libelle)
        .bind(origine)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_variable (id, etablissement_id, periode_id, salarie_id, rubrique_id, quantite, mois_fait, \
                    source_type, decision_id, motif, cree_par_user_id, cree_le, modifie_le) \
             SELECT $1, $2, $3, $4, r.id, $6, $7, $8, $9, $10, $11, $12, $12 FROM ent_rh_rubrique r \
              WHERE r.etablissement_id = $2 AND r.code = $5",
        )
        .bind(id)
        .bind(etab)
        .bind(periode)
        .bind(s.salarie_id)
        .bind(code)
        .bind(montant)
        .bind(mois)
        .bind(source_type)
        .bind(s.decision_id)
        .bind(motif)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23505") => {
                conflit("cette décision finance déjà une variable")
            }
            e => db(e),
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "variable_posee",
            Some(s.salarie_id),
            Some(id),
            Some(code),
            maintenant,
        )
        .await?;
        let l = variables_de(&mut tx, etab, periode)
            .await?
            .into_iter()
            .find(|v| v.id == id)
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Le salarié conteste une variable qui le concerne (sans droit particulier) ; une seule contestation ouverte à la fois.
    pub async fn rh_contester_variable_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        variable: Uuid,
        motif: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<ContestationDto, EntDbError> {
        if !texte_ok(motif, 3, 300) {
            return Err(refus("motif de 3 à 300 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (salarie, per): (Uuid, String) = sqlx::query_as(
            "SELECT v.salarie_id, p.etat FROM ent_rh_variable v \
               JOIN ent_rh_periode p ON p.etablissement_id = v.etablissement_id AND p.id = v.periode_id \
              WHERE v.etablissement_id = $1 AND v.id = $2 AND v.etat <> 'annulee'",
        )
        .bind(etab)
        .bind(variable)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        // Une variable d'autrui reste introuvable : on ne révèle pas son existence.
        if !est_ma_fiche(&mut tx, etab, salarie, actor).await? {
            return Err(introuvable());
        }
        if per != "ouverte" {
            return Err(conflit(
                "la période est arrêtée : signalez-le à la gestion pour le mois suivant",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_rh_contestation (id, etablissement_id, variable_id, salarie_id, motif, ouverte_le) \
             VALUES ($1, $2, $3, $4, btrim($5), $6)",
        )
        .bind(id)
        .bind(etab)
        .bind(variable)
        .bind(salarie)
        .bind(motif)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23505") => {
                conflit("une contestation est déjà ouverte sur cette variable")
            }
            e => db(e),
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "contestation_ouverte",
            Some(salarie),
            Some(id),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ContestationDto {
            id,
            variable_id: variable,
            salarie_id: salarie,
            motif: motif.trim().to_string(),
            etat: "ouverte".into(),
            reponse: None,
        })
    }

    /// La gestion répond à une contestation (`paie.variables.gerer`) ; réponse obligatoire, jamais pour sa propre paie.
    pub async fn rh_repondre_contestation_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        contestation: Uuid,
        s: &ReponseBody,
        maintenant: DateTime<Utc>,
    ) -> Result<ContestationDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieVariablesGerer)
            .await?;
        if !texte_ok(&s.reponse, 3, 300) {
            return Err(refus("réponse de 3 à 300 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (salarie, etat): (Uuid, String) = sqlx::query_as(
            "SELECT salarie_id, etat FROM ent_rh_contestation WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(contestation)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if est_soi_meme(&mut tx, etab, salarie, actor).await? {
            return Err(EntDbError::Forbidden);
        }
        if etat != "ouverte" {
            return Err(conflit("cette contestation a déjà une réponse"));
        }
        let l: LigneContestation = sqlx::query_as(
            "UPDATE ent_rh_contestation SET etat = 'repondue', reponse = btrim($3), repondue_par_user_id = $4, repondue_le = $5 \
              WHERE etablissement_id = $1 AND id = $2 RETURNING id, variable_id, salarie_id, motif, etat, reponse",
        )
        .bind(etab)
        .bind(contestation)
        .bind(&s.reponse)
        .bind(actor)
        .bind(maintenant)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "contestation_repondue",
            Some(salarie),
            Some(contestation),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(contestation_dto(l))
    }

    /// Contestations d'une période (`paie.variables.gerer` ou `paie.arreter`).
    pub async fn rh_contestations_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        periode: Uuid,
    ) -> Result<Vec<ContestationDto>, EntDbError> {
        self.rh_gerer_ou_arreter_pub(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<LigneContestation> = sqlx::query_as(
            "SELECT c.id, c.variable_id, c.salarie_id, c.motif, c.etat, c.reponse FROM ent_rh_contestation c \
               JOIN ent_rh_variable v ON v.etablissement_id = c.etablissement_id AND v.id = c.variable_id \
              WHERE c.etablissement_id = $1 AND v.periode_id = $2 ORDER BY c.ouverte_le, c.id",
        )
        .bind(etab)
        .bind(periode)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(contestation_dto).collect())
    }

    /// « Mes variables » : le salarié lit les siennes dans une période, sans identifiant de salarié en paramètre.
    pub async fn rh_mes_variables_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        periode: Uuid,
    ) -> Result<Vec<VariableDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT s.id FROM ent_rh_salarie s \
               JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
              WHERE s.etablissement_id = $1 AND p.user_id = $2",
        )
        .bind(etab)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if mes.is_empty() {
            return Err(introuvable());
        }
        let l = variables_de(&mut tx, etab, periode).await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .filter(|v| mes.contains(&v.salarie_id) && v.etat != "annulee")
            .collect())
    }

    /// « Mes périodes » : les périodes où j'ai au moins une variable vivante, la plus récente d'abord (le salarié n'a pas
    /// accès à la liste des périodes de l'établissement).
    pub async fn rh_mes_periodes_a(
        &self,
        etab: Uuid,
        actor: Uuid,
    ) -> Result<Vec<PeriodeDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<crate::paie_rh4::LignePeriode> = sqlx::query_as(
            "SELECT DISTINCT p.id, p.employeur_id, p.mois, p.etat \
               FROM ent_rh_periode p \
               JOIN ent_rh_variable v ON v.etablissement_id = p.etablissement_id AND v.periode_id = p.id \
               JOIN ent_rh_salarie s ON s.etablissement_id = v.etablissement_id AND s.id = v.salarie_id \
               JOIN ent_agent a ON a.etablissement_id = s.etablissement_id AND a.id = s.agent_id \
               JOIN ent_personne pe ON pe.etablissement_id = a.etablissement_id AND pe.id = a.personne_id \
              WHERE p.etablissement_id = $1 AND pe.user_id = $2 AND v.etat <> 'annulee' \
              ORDER BY p.mois DESC, p.id",
        )
        .bind(etab)
        .bind(actor)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter().map(crate::paie_rh4::periode_dto).collect())
    }

    /// Anomalies de la période (RHP-176) avec leur état de motivation (`paie.variables.gerer` ou `paie.arreter`).
    pub async fn rh_controles_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        periode: Uuid,
    ) -> Result<Vec<AnomaliePeriodeDto>, EntDbError> {
        self.rh_gerer_ou_arreter_pub(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = anomalies_de(&mut tx, etab, periode).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Motive une anomalie bloquante (`paie.arreter`) ; une fois, en ajout seul.
    pub async fn rh_motiver_anomalie_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        periode: Uuid,
        s: &MotiverAnomalieBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieArreter)
            .await?;
        if !texte_ok(&s.motif, 3, 300) {
            return Err(refus("motif de 3 à 300 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: String = sqlx::query_scalar(
            "SELECT etat FROM ent_rh_periode WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(periode)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if etat != "ouverte" {
            return Err(conflit("la période est arrêtée"));
        }
        let existe = anomalies_de(&mut tx, etab, periode)
            .await?
            .iter()
            .any(|a| a.code == s.code && a.salarie_id == s.salarie_id && a.gravite == "bloquante");
        if !existe {
            return Err(refus(
                "aucune anomalie bloquante de ce code pour ce salarié",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_rh_anomalie_motif (id, etablissement_id, periode_id, salarie_id, code, motif, par_user_id, le) \
             VALUES ($1, $2, $3, $4, $5, btrim($6), $7, $8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(periode)
        .bind(s.salarie_id)
        .bind(&s.code)
        .bind(&s.motif)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(|e| match e {
            sqlx::Error::Database(ref d) if d.code().as_deref() == Some("23505") => {
                conflit("cette anomalie est déjà motivée")
            }
            e => db(e),
        })?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "anomalie_motivee",
            Some(s.salarie_id),
            Some(periode),
            Some(&s.code),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Arrête la période (`paie.arreter`) : refusée s'il reste une anomalie bloquante non motivée, ou si l'acteur a ses
    /// propres variables dans la période (R-RH22). Valide les brouillons, fige. Rejoué : rend la même période.
    pub async fn rh_arreter_periode_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        periode: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<PeriodeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieArreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (employeur, mois, etat): (Uuid, NaiveDate, String) = sqlx::query_as(
            "SELECT employeur_id, mois, etat FROM ent_rh_periode WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(periode)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if etat == "arretee" {
            tx.commit().await.map_err(db)?;
            return Ok(PeriodeDto {
                id: periode,
                employeur_id: employeur,
                mois,
                etat,
            });
        }
        let concernes: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT salarie_id FROM ent_rh_variable WHERE etablissement_id = $1 AND periode_id = $2 AND etat <> 'annulee'",
        )
        .bind(etab)
        .bind(periode)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for s in concernes {
            if est_soi_meme(&mut tx, etab, s, actor).await? {
                return Err(refus(
                    "cette période comporte une variable vous concernant : un autre compte doit l'arrêter",
                ));
            }
        }
        // R-RH45 : une entrée du mois sans DPAE attestée bloque l'arrêté.
        crate::paie_rh_garanties::exiger_dpae_des_entrees(&mut tx, etab, employeur, mois).await?;
        let ouvertes: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_rh_contestation c JOIN ent_rh_variable v \
               ON v.etablissement_id = c.etablissement_id AND v.id = c.variable_id \
              WHERE c.etablissement_id = $1 AND v.periode_id = $2 AND c.etat = 'ouverte'",
        )
        .bind(etab)
        .bind(periode)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ouvertes > 0 {
            return Err(conflit("des contestations restent sans réponse"));
        }
        let bloquantes = anomalies_de(&mut tx, etab, periode)
            .await?
            .into_iter()
            .filter(|a| a.gravite == "bloquante" && !a.motivee)
            .count();
        if bloquantes > 0 {
            return Err(conflit(
                "des anomalies bloquantes sont à corriger ou à motiver avant l'arrêté",
            ));
        }
        sqlx::query(
            "UPDATE ent_rh_variable SET etat = 'validee', modifie_le = $3 \
              WHERE etablissement_id = $1 AND periode_id = $2 AND etat = 'brouillon'",
        )
        .bind(etab)
        .bind(periode)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE ent_rh_periode SET etat = 'arretee', arretee_le = $3, arretee_par_user_id = $4 \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(periode)
        .bind(maintenant)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "periode_arretee",
            None,
            Some(periode),
            Some(&mois.format("%Y-%m").to_string()),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(PeriodeDto {
            id: periode,
            employeur_id: employeur,
            mois,
            etat: "arretee".into(),
        })
    }

    /// Rouvre une période arrêtée (`paie.arreter`), motif obligatoire : refusée si la paie du mois est calculée ou si un mois
    /// suivant est arrêté.
    pub async fn rh_rouvrir_periode_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        periode: Uuid,
        s: &MotifBody,
        maintenant: DateTime<Utc>,
    ) -> Result<PeriodeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PaieArreter)
            .await?;
        if !texte_ok(&s.motif, 3, 200) {
            return Err(refus("motif de 3 à 200 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (employeur, mois, etat): (Uuid, NaiveDate, String) = sqlx::query_as(
            "SELECT employeur_id, mois, etat FROM ent_rh_periode WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(periode)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if etat != "arretee" {
            return Err(conflit("la période n'est pas arrêtée"));
        }
        let suivante: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_rh_periode WHERE etablissement_id = $1 AND employeur_id = $2 AND mois > $3 AND etat = 'arretee')",
        )
        .bind(etab)
        .bind(employeur)
        .bind(mois)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if suivante {
            return Err(conflit(
                "un mois suivant est déjà arrêté : rouvrez-le d'abord",
            ));
        }
        // Le calcul de la paie (RH12b) existe-t-il pour ce mois ? La table peut ne pas encore exister.
        let table: Option<String> =
            sqlx::query_scalar("SELECT to_regclass('public.ent_paie_calcul')::text")
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        if table.is_some() {
            let n: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM public.ent_paie_calcul WHERE etablissement_id = $1 AND employeur_id = $2 \
                    AND annee = EXTRACT(YEAR FROM $3::date)::int AND mois = EXTRACT(MONTH FROM $3::date)::int \
                    AND etat IN ('calcule', 'valide')",
            )
            .bind(etab)
            .bind(employeur)
            .bind(mois)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if n > 0 {
                return Err(conflit(
                    "la paie de ce mois est calculée : on régularise le mois suivant",
                ));
            }
        }
        sqlx::query(
            "UPDATE ent_rh_periode SET etat = 'ouverte', arretee_le = NULL, arretee_par_user_id = NULL \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(periode)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_detail(
            &mut tx,
            etab,
            actor,
            "periode_rouverte",
            None,
            Some(periode),
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(PeriodeDto {
            id: periode,
            employeur_id: employeur,
            mois,
            etat: "ouverte".into(),
        })
    }
}

async fn anomalies_de(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    periode: Uuid,
) -> Result<Vec<AnomaliePeriodeDto>, EntDbError> {
    let (employeur, mois): (Uuid, NaiveDate) = sqlx::query_as(
        "SELECT employeur_id, mois FROM ent_rh_periode WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(periode)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    #[allow(clippy::type_complexity)]
    let lignes: Vec<(Uuid, String, String, String, i64, NaiveDate, String, Option<Uuid>, bool, bool)> =
        sqlx::query_as(
            "SELECT v.salarie_id, r.code, r.origine, r.unite, v.quantite, v.mois_fait, v.source_type, v.source_id, \
                    v.decision_id IS NOT NULL, v.motif IS NOT NULL \
               FROM ent_rh_variable v JOIN ent_rh_rubrique r ON r.etablissement_id = v.etablissement_id AND r.id = v.rubrique_id \
              WHERE v.etablissement_id = $1 AND v.periode_id = $2 AND v.etat <> 'annulee' ORDER BY v.cree_le, v.id",
        )
        .bind(etab)
        .bind(periode)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    let variables: Vec<VariableCtl> = lignes
        .into_iter()
        .map(|l| VariableCtl {
            salarie: l.0,
            rubrique: l.1,
            origine: l.2,
            unite: l.3,
            quantite: l.4,
            mois_fait: l.5,
            source_type: l.6,
            source_id: l.7,
            a_decision: l.8,
            a_motif: l.9,
        })
        .collect();
    // Salariés concernés : ceux qui ont une variable ou des heures en attente dans le mois.
    let ctx: Vec<(Uuid, bool, i64, i64)> = sqlx::query_as(
        "SELECT s.id, \
                NOT EXISTS (SELECT 1 FROM ent_rh_contrat k WHERE k.etablissement_id = s.etablissement_id AND k.salarie_id = s.id \
                    AND k.etat IN ('signe', 'en_cours', 'rompu', 'termine') AND k.du < ($3::date + interval '1 month')::date \
                    AND (COALESCE(k.fin_le, k.au) IS NULL OR COALESCE(k.fin_le, k.au) >= $3::date)), \
                (SELECT count(*) FROM ent_rh_heure h WHERE h.etablissement_id = s.etablissement_id AND h.salarie_id = s.id \
                    AND h.etat = 'demandee' AND h.le >= $3::date AND h.le < ($3::date + interval '1 month')::date), \
                COALESCE((SELECT sum(abs(pv.quantite)) FROM ent_rh_variable pv \
                    JOIN ent_rh_periode pp ON pp.etablissement_id = pv.etablissement_id AND pp.id = pv.periode_id \
                    JOIN ent_rh_rubrique pr ON pr.etablissement_id = pv.etablissement_id AND pr.id = pv.rubrique_id \
                   WHERE pv.etablissement_id = s.etablissement_id AND pv.salarie_id = s.id AND pv.etat <> 'annulee' \
                     AND pr.unite = 'centimes' AND pp.employeur_id = $2 \
                     AND pp.mois = ($3::date - interval '1 month')::date), 0)::BIGINT \
           FROM ent_rh_salarie s WHERE s.etablissement_id = $1 AND s.employeur_id = $2 \
            AND (EXISTS (SELECT 1 FROM ent_rh_variable v WHERE v.etablissement_id = s.etablissement_id AND v.salarie_id = s.id \
                           AND v.periode_id = $4 AND v.etat <> 'annulee') \
                 OR EXISTS (SELECT 1 FROM ent_rh_heure h WHERE h.etablissement_id = s.etablissement_id AND h.salarie_id = s.id \
                           AND h.etat = 'demandee' AND h.le >= $3::date AND h.le < ($3::date + interval '1 month')::date))",
    )
    .bind(etab)
    .bind(employeur)
    .bind(mois)
    .bind(periode)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let salaries: Vec<SalarieCtl> = ctx
        .into_iter()
        .map(|(id, sorti, h, prec)| SalarieCtl {
            salarie: id,
            sorti,
            heures_en_attente: u32::try_from(h).unwrap_or(0),
            montants_mois_precedent: prec,
        })
        .collect();
    let anomalies = controler_periode(
        &variables,
        &salaries,
        SeuilsCtl {
            ecart_pct: ECART_PCT,
            heures_max_milli: None,
        },
    );
    let motivees: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT salarie_id, code FROM ent_rh_anomalie_motif WHERE etablissement_id = $1 AND periode_id = $2",
    )
    .bind(etab)
    .bind(periode)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(anomalies
        .into_iter()
        .map(|a| AnomaliePeriodeDto {
            motivee: motivees.iter().any(|(s, c)| *s == a.salarie && c == a.code),
            code: a.code.to_string(),
            gravite: a.gravite.to_string(),
            salarie_id: a.salarie,
            message: a.message,
        })
        .collect())
}
