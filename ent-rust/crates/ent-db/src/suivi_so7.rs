//! Socle 36, lot SO7 : **cellule de veille et GPDS** (niveau 1, derrière l'attestation du DPO). Conception :
//! `docs/socles/36_SUIVI_SOCIAL.md` §10.7 et §14.7 (SOC-210 à SOC-220) ; R-SOC4 ; Q-SOC13.
//!
//! * Tout est **codé** : motif, action, décision, clôture. Aucun texte libre, donc aucun contenu clinique ; les motifs forment une liste
//!   blanche sans code de vigilance psychique.
//! * Seuls les membres du cercle « veille » inscrivent, lisent le tableau, tiennent les réunions.
//! * Une situation vivante par élève ; la clôture est une ligne à part, une seule. Le référent se redésigne (le dernier fait foi) et
//!   doit être membre de la cellule.
//! * Information des titulaires de l'inscription ; leur opposition s'enregistre, une fois.
//! * Hors du lot : indicateurs d'assiduité et de résultats (liaisons 12 et 21), pastille « suivi en cours » du CPE (SOC-221),
//!   passerelles PPRE (35) et MLDS.

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

pub const MOTIFS: [&str; 7] = [
    "assiduite",
    "resultats",
    "comportement",
    "isolement_signale",
    "situation_familiale",
    "risque_decrochage",
    "autre",
];
pub const ACTIONS: [&str; 8] = [
    "tutorat",
    "entretien_famille",
    "orientation_psy",
    "orientation_ass",
    "amenagement_edt",
    "ppre",
    "stage_remobilisation",
    "liaison_mlds_psad",
];
pub const DECISIONS: [&str; 5] = ["maintenir", "clore", "ajouter_action", "orienter", "aucune"];
pub const MOTIFS_CLOTURE: [&str; 4] = [
    "objectifs_atteints",
    "sortie_etablissement",
    "orientation",
    "autre",
];

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn erreur_ecriture(e: sqlx::Error) -> EntDbError {
    match &e {
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => {
            conflit("déjà enregistré")
        }
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23514") => refus("valeur refusée"),
        _ => db(e),
    }
}

/// Une ligne du tableau des situations.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct SituationLigne {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub motif_code: String,
    pub ouverte_le: DateTime<Utc>,
    pub referent_user_id: Option<Uuid>,
    pub actions_ouvertes: i64,
    pub actions_en_retard: i64,
}

/// Un point du relevé d'une réunion.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PointReunion {
    pub situation_id: Uuid,
    pub decision_code: String,
}

/// Une action d'une situation (codée : aucune donnée clinique).
#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct ActionLigne {
    pub id: Uuid,
    pub action_code: String,
    pub responsable_user_id: Uuid,
    pub echeance: NaiveDate,
    pub faite_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, serde::Serialize, sqlx::FromRow)]
pub struct ReunionLigne {
    pub id: Uuid,
    pub prevue_le: NaiveDate,
    pub tenue_le: Option<DateTime<Utc>>,
    pub points: i64,
}

impl PgEnt {
    /// Les titulaires de l'élève suivi, pour informer la famille.
    pub async fn so7_titulaires(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        situation: Uuid,
    ) -> Result<Vec<crate::suivi_so5::TitulaireLigne>, EntDbError> {
        let mut tx = self
            .vei_ouvrir(etab, acteur, role, Action::SuiviVeilleInscrire)
            .await?;
        let l = sqlx::query_as::<_, crate::suivi_so5::TitulaireLigne>(
            "SELECT DISTINCT u.id AS user_id, u.display_name AS nom FROM ent_sui_veille_situation s \
               JOIN ent_eleve_lien_famille l ON l.etablissement_id = s.etablissement_id AND l.eleve_id = s.eleve_id AND l.autorite_parentale \
               JOIN ent_user u ON u.id = l.user_id \
              WHERE s.etablissement_id = $1 AND s.id = $2 ORDER BY 2, 1",
        )
        .bind(etab)
        .bind(situation)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "veille",
            "titulaires_lus",
            Some(situation),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Les actions d'une situation, les ouvertes d'abord.
    pub async fn so7_actions(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        situation: Uuid,
    ) -> Result<Vec<ActionLigne>, EntDbError> {
        let mut tx = self
            .vei_ouvrir(etab, acteur, role, Action::SuiviVeilleLire)
            .await?;
        let l = sqlx::query_as::<_, ActionLigne>(
            "SELECT id, action_code, responsable_user_id, echeance, faite_le FROM ent_sui_veille_action \
              WHERE etablissement_id = $1 AND situation_id = $2 ORDER BY (faite_le IS NOT NULL), echeance, id",
        )
        .bind(etab)
        .bind(situation)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "veille",
            "veille_actions_lues",
            Some(situation),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Les réunions de la cellule, la plus récente d'abord.
    pub async fn so7_reunions(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<ReunionLigne>, EntDbError> {
        let mut tx = self
            .vei_ouvrir(etab, acteur, role, Action::SuiviVeilleLire)
            .await?;
        let l = sqlx::query_as::<_, ReunionLigne>(
            "SELECT r.id, r.prevue_le, r.tenue_le, \
                    (SELECT count(*) FROM ent_sui_veille_reunion_point p WHERE p.etablissement_id = r.etablissement_id AND p.reunion_id = r.id) AS points \
               FROM ent_sui_veille_reunion r WHERE r.etablissement_id = $1 ORDER BY r.prevue_le DESC, r.id LIMIT 50",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Droit, niveau 1 actif, appartenance au cercle « veille » : la porte de toutes les opérations du lot.
    async fn vei_ouvrir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<crate::tenant_tx::TenantTx<'_>, EntDbError> {
        let mut tx = self.psy_ouvrir(etab, acteur, role, action).await?;
        if !Self::fs_membre(&mut tx, etab, acteur, "veille").await? {
            return Err(EntDbError::Forbidden);
        }
        Ok(tx)
    }

    /// Vrai si la situation existe et n'est pas close.
    async fn vei_vivante(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        situation: Uuid,
    ) -> Result<bool, EntDbError> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_sui_veille_situation s WHERE s.etablissement_id = $1 AND s.id = $2 \
               AND NOT EXISTS (SELECT 1 FROM ent_sui_veille_cloture c WHERE c.etablissement_id = s.etablissement_id AND c.situation_id = s.id))",
        )
        .bind(etab)
        .bind(situation)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)
    }

    /// Vrai si l'utilisateur est membre actif de la cellule.
    async fn vei_membre(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        user: Uuid,
    ) -> Result<bool, EntDbError> {
        Self::fs_membre(conn, etab, user, "veille").await
    }

    /// Inscrit un élève (SOC-210) avec un motif codé ; une seule situation vivante par élève. Le référent (membre de la cellule) est
    /// l'acteur par défaut.
    pub async fn so7_inscrire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        motif: &str,
        referent: Option<Uuid>,
    ) -> Result<Uuid, EntDbError> {
        if !MOTIFS.contains(&motif) {
            return Err(refus("motif inconnu"));
        }
        let referent = referent.unwrap_or(acteur);
        let mut tx = self
            .vei_ouvrir(etab, acteur, role, Action::SuiviVeilleInscrire)
            .await?;
        if !Self::vei_membre(&mut tx, etab, referent).await? {
            return Err(refus("le référent doit être membre de la cellule"));
        }
        sqlx::query("SELECT pg_advisory_xact_lock(hashtext($1::text))")
            .bind(eleve)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_sui_veille_situation s WHERE s.etablissement_id = $1 AND s.eleve_id = $2 \
               AND NOT EXISTS (SELECT 1 FROM ent_sui_veille_cloture c WHERE c.etablissement_id = s.etablissement_id AND c.situation_id = s.id))",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(conflit("cet élève est déjà suivi par la cellule"));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_sui_veille_situation (id, etablissement_id, eleve_id, motif_code, inscrit_par) VALUES ($1,$2,$3,$4,$5)")
            .bind(id).bind(etab).bind(eleve).bind(motif).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        sqlx::query("INSERT INTO ent_sui_veille_referent (id, etablissement_id, situation_id, referent_user_id, designe_par) VALUES ($1,$2,$3,$4,$5)")
            .bind(Uuid::new_v4()).bind(etab).bind(id).bind(referent).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "veille",
            "veille_inscription",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Désigne un nouveau référent (SOC-211), membre de la cellule.
    pub async fn so7_referent_designer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        situation: Uuid,
        referent: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self
            .vei_ouvrir(etab, acteur, role, Action::SuiviVeilleInscrire)
            .await?;
        if !Self::vei_membre(&mut tx, etab, referent).await? {
            return Err(refus("le référent doit être membre de la cellule"));
        }
        if !Self::vei_vivante(&mut tx, etab, situation).await? {
            return Err(introuvable());
        }
        sqlx::query("INSERT INTO ent_sui_veille_referent (id, etablissement_id, situation_id, referent_user_id, designe_par) VALUES ($1,$2,$3,$4,$5)")
            .bind(Uuid::new_v4()).bind(etab).bind(situation).bind(referent).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "veille",
            "veille_referent",
            Some(situation),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ajoute une action codée avec son responsable (membre) et son échéance (SOC-212).
    pub async fn so7_action_ajouter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        situation: Uuid,
        action_code: &str,
        responsable: Uuid,
        echeance: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        if !ACTIONS.contains(&action_code) {
            return Err(refus("action inconnue"));
        }
        let mut tx = self
            .vei_ouvrir(etab, acteur, role, Action::SuiviVeilleInscrire)
            .await?;
        if !Self::vei_membre(&mut tx, etab, responsable).await? {
            return Err(refus("le responsable doit être membre de la cellule"));
        }
        if !Self::vei_vivante(&mut tx, etab, situation).await? {
            return Err(introuvable());
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_sui_veille_action (id, etablissement_id, situation_id, action_code, responsable_user_id, echeance, ajoutee_par) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(id).bind(etab).bind(situation).bind(action_code).bind(responsable).bind(echeance).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "veille",
            "veille_action",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Marque une action faite (une fois) : son responsable ou tout membre.
    pub async fn so7_action_faite(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self
            .vei_ouvrir(etab, acteur, role, Action::SuiviVeilleInscrire)
            .await?;
        let r = sqlx::query("UPDATE ent_sui_veille_action SET faite_le = now() WHERE etablissement_id = $1 AND id = $2 AND faite_le IS NULL")
            .bind(etab).bind(action)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "veille",
            "veille_action_faite",
            Some(action),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Tableau des situations vivantes (SOC-220) : motif, référent, actions ouvertes et en retard. Lecture tracée.
    pub async fn so7_tableau(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<SituationLigne>, EntDbError> {
        let mut tx = self
            .vei_ouvrir(etab, acteur, role, Action::SuiviVeilleLire)
            .await?;
        let l: Vec<(Uuid, Uuid, String, String, DateTime<Utc>, Option<Uuid>, i64, i64)> = sqlx::query_as(
            "SELECT s.id, s.eleve_id, trim(e.prenom || ' ' || e.nom), s.motif_code, s.ouverte_le, \
                    (SELECT r.referent_user_id FROM ent_sui_veille_referent r WHERE r.etablissement_id = s.etablissement_id AND r.situation_id = s.id ORDER BY r.le DESC, r.id DESC LIMIT 1), \
                    (SELECT count(*) FROM ent_sui_veille_action a WHERE a.etablissement_id = s.etablissement_id AND a.situation_id = s.id AND a.faite_le IS NULL), \
                    (SELECT count(*) FROM ent_sui_veille_action a WHERE a.etablissement_id = s.etablissement_id AND a.situation_id = s.id AND a.faite_le IS NULL AND a.echeance < ent_aujourdhui_etab(s.etablissement_id)) \
               FROM ent_sui_veille_situation s JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id \
              WHERE s.etablissement_id = $1 AND NOT EXISTS (SELECT 1 FROM ent_sui_veille_cloture c WHERE c.etablissement_id = s.etablissement_id AND c.situation_id = s.id) \
              ORDER BY s.ouverte_le, s.id LIMIT 300",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "veille",
            "veille_tableau_lu",
            None,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    eleve_id,
                    eleve_nom,
                    motif_code,
                    ouverte_le,
                    referent_user_id,
                    actions_ouvertes,
                    actions_en_retard,
                )| SituationLigne {
                    id,
                    eleve_id,
                    eleve_nom,
                    motif_code,
                    ouverte_le,
                    referent_user_id,
                    actions_ouvertes,
                    actions_en_retard,
                },
            )
            .collect())
    }

    /// Prépare une réunion (SOC-214).
    pub async fn so7_reunion_creer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        prevue_le: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = self
            .vei_ouvrir(etab, acteur, role, Action::SuiviVeilleInscrire)
            .await?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_sui_veille_reunion (id, etablissement_id, prevue_le, cree_par) VALUES ($1,$2,$3,$4)")
            .bind(id).bind(etab).bind(prevue_le).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "veille",
            "veille_reunion",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Inscrit la décision codée prise pour une situation pendant une réunion non tenue ; une décision « clore » ne clôt pas
    /// d'elle-même (la clôture est un acte distinct, motivé).
    pub async fn so7_reunion_point(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        reunion: Uuid,
        situation: Uuid,
        decision: &str,
    ) -> Result<(), EntDbError> {
        if !DECISIONS.contains(&decision) {
            return Err(refus("décision inconnue"));
        }
        let mut tx = self
            .vei_ouvrir(etab, acteur, role, Action::SuiviVeilleInscrire)
            .await?;
        if !Self::vei_vivante(&mut tx, etab, situation).await? {
            return Err(introuvable());
        }
        let ouverte: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_sui_veille_reunion WHERE etablissement_id = $1 AND id = $2 AND tenue_le IS NULL)",
        )
        .bind(etab)
        .bind(reunion)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !ouverte {
            return Err(conflit("la réunion est introuvable ou déjà tenue"));
        }
        sqlx::query("INSERT INTO ent_sui_veille_reunion_point (id, etablissement_id, reunion_id, situation_id, decision_code, inscrit_par) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(Uuid::new_v4()).bind(etab).bind(reunion).bind(situation).bind(decision).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "veille",
            "veille_point",
            Some(reunion),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Déclare la réunion tenue (une fois) : le relevé est figé.
    pub async fn so7_reunion_tenir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        reunion: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self
            .vei_ouvrir(etab, acteur, role, Action::SuiviVeilleInscrire)
            .await?;
        let r = sqlx::query("UPDATE ent_sui_veille_reunion SET tenue_le = now() WHERE etablissement_id = $1 AND id = $2 AND tenue_le IS NULL")
            .bind(etab).bind(reunion)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "veille",
            "veille_reunion_tenue",
            Some(reunion),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Le relevé de décisions d'une réunion.
    pub async fn so7_reunion_releve(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        reunion: Uuid,
    ) -> Result<Vec<PointReunion>, EntDbError> {
        let mut tx = self
            .vei_ouvrir(etab, acteur, role, Action::SuiviVeilleLire)
            .await?;
        let l: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT situation_id, decision_code FROM ent_sui_veille_reunion_point WHERE etablissement_id = $1 AND reunion_id = $2 ORDER BY le, id",
        )
        .bind(etab)
        .bind(reunion)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(situation_id, decision_code)| PointReunion {
                situation_id,
                decision_code,
            })
            .collect())
    }

    /// Informe un titulaire de l'inscription (SOC-215) : titulaire à autorité parentale active de l'élève, une fois chacun.
    pub async fn so7_famille_informer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        situation: Uuid,
        titulaire: Uuid,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = self
            .vei_ouvrir(etab, acteur, role, Action::SuiviVeilleInscrire)
            .await?;
        let eleve: Option<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_sui_veille_situation WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(situation)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let eleve = eleve.ok_or_else(introuvable)?;
        if !Self::psy_titulaire(&mut tx, etab, eleve, titulaire).await? {
            return Err(refus(
                "ce compte n'est pas titulaire de l'autorité parentale",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_sui_veille_famille (id, etablissement_id, situation_id, titulaire_user_id, informe_par) VALUES ($1,$2,$3,$4,$5)")
            .bind(id).bind(etab).bind(situation).bind(titulaire).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "veille",
            "veille_famille",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Enregistre l'opposition d'un titulaire informé (une fois).
    pub async fn so7_famille_opposition(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        information: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = self
            .vei_ouvrir(etab, acteur, role, Action::SuiviVeilleInscrire)
            .await?;
        let r = sqlx::query("UPDATE ent_sui_veille_famille SET opposition_le = now() WHERE etablissement_id = $1 AND id = $2 AND opposition_le IS NULL")
            .bind(etab).bind(information)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "veille",
            "veille_opposition",
            Some(information),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Clôt une situation avec un motif codé (SOC-219) ; une seule fois.
    pub async fn so7_clore(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        situation: Uuid,
        motif: &str,
    ) -> Result<(), EntDbError> {
        if !MOTIFS_CLOTURE.contains(&motif) {
            return Err(refus("motif de clôture inconnu"));
        }
        let mut tx = self
            .vei_ouvrir(etab, acteur, role, Action::SuiviVeilleInscrire)
            .await?;
        if !Self::vei_vivante(&mut tx, etab, situation).await? {
            return Err(introuvable());
        }
        sqlx::query("INSERT INTO ent_sui_veille_cloture (id, etablissement_id, situation_id, motif_cloture_code, close_par) VALUES ($1,$2,$3,$4,$5)")
            .bind(Uuid::new_v4()).bind(etab).bind(situation).bind(motif).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "veille",
            "veille_close",
            Some(situation),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
