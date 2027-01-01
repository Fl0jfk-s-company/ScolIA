//! Socle 30 (assistant IA), lot CH1 : dépôt des réglages de l'IA de l'établissement (migration 2600) et porte de décision.
//!
//! - **Désactivée par défaut** : sans ligne, `ent_ia_reglage` vaut `ent_ia::Reglage::default()` (`actif = false`).
//! - **Coupe-circuit** (AST-221) : `ia_desactiver` est instantané, ne demande que `ia.parametrer` et n'efface rien ; chaque changement
//!   laisse une trace dans `ent_journal_modif` (domaine `ia`, identifiants seulement, jamais de contenu).
//! - **Décision** : `ia_decider` charge l'état et les droits **de la personne à cet instant** (moteur D-017) et appelle la politique pure de
//!   `ent-ia`. L'assistant n'a jamais plus de droits que la personne. Aucune tâche n'appelle de modèle avant le lot CH8 : seuls les
//!   plafonds et quotas (CH11) restent à brancher, ils valent « non atteints ».

use crate::ia_journal::{ia_journal_ecrire, DecisionJournal, EntreeJournal};
use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;
use ent_ia::{decider, Acteur, Decision, Etat, Ouverture, Profil, Refus, Reglage};
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::notif_modules::{notifier_comptes, Avis};

/// Mesure d'une demande avec modèle (jetons annoncés par le fournisseur, durée). Aucune mesure pour une demande sans modèle.
#[derive(Debug, Clone, Copy, Default)]
pub struct MesureIa {
    pub jetons_entree: Option<i32>,
    pub jetons_sortie: Option<i32>,
    pub duree_ms: Option<i32>,
}

/// Consommation de la personne aujourd'hui et de l'établissement ce mois-ci (heure de Paris), avec modèle seulement (CH11).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ConsommationIa {
    pub appels_aujourdhui: i64,
    /// Jetons (entrée et sortie) consommés par cette personne aujourd'hui (AST-285).
    pub jetons_personne_jour: i64,
    pub jetons_entree_mois: i64,
    pub jetons_sortie_mois: i64,
    pub cout_estime_mois_centimes: u64,
}

const JOUR_PARIS: &str = "(now() AT TIME ZONE 'Europe/Paris')::date";
const DEBUT_MOIS_PARIS: &str = "date_trunc('month', now() AT TIME ZONE 'Europe/Paris')::date";

/// Une ligne du tableau des coûts : une fonction de l'assistant sur le mois.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct LigneCoutIa {
    pub tache_code: String,
    pub demandes: i64,
    pub jetons_entree: i64,
    pub jetons_sortie: i64,
}

/// Lit la consommation (appels du jour de `acteur`, jetons du mois de l'établissement).
/// La limite du jour d'une personne : nombre de demandes, ou budget de jetons s'il y en a un (AST-285).
fn quota_du_jour_atteint(reglage: &Reglage, profil: Profil, conso: &ConsommationIa) -> bool {
    let budget = i64::from(reglage.budget_jetons_personne_jour);
    conso.appels_aujourdhui >= i64::from(reglage.quota_jour(profil))
        || (budget > 0 && conso.jetons_personne_jour >= budget)
}

pub(crate) async fn lire_consommation(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
) -> Result<ConsommationIa, EntDbError> {
    let appels: i64 = sqlx::query_scalar(&format!(
        "SELECT COALESCE(SUM(nb_avec_modele), 0)::bigint FROM ent_ia_consommation WHERE etablissement_id = $1 AND user_id = $2 AND jour = {JOUR_PARIS}"
    ))
    .bind(etab)
    .bind(acteur)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let jetons_personne_jour: i64 = sqlx::query_scalar(&format!(
        "SELECT COALESCE(SUM(jetons_entree + jetons_sortie), 0)::bigint FROM ent_ia_consommation \
         WHERE etablissement_id = $1 AND user_id = $2 AND jour = {JOUR_PARIS}"
    ))
    .bind(etab)
    .bind(acteur)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let (ent, sor): (i64, i64) = sqlx::query_as(&format!(
        "SELECT COALESCE(SUM(jetons_entree), 0)::bigint, COALESCE(SUM(jetons_sortie), 0)::bigint FROM ent_ia_consommation \
         WHERE etablissement_id = $1 AND jour >= {DEBUT_MOIS_PARIS}"
    ))
    .bind(etab)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(ConsommationIa {
        appels_aujourdhui: appels,
        jetons_personne_jour,
        jetons_entree_mois: ent,
        jetons_sortie_mois: sor,
        cout_estime_mois_centimes: ent_ia::politique::cout_estime_centimes(
            ent.max(0) as u64,
            sor.max(0) as u64,
        ),
    })
}

/// Incrémente **atomiquement** le compteur du jour (une ligne par jour × personne × tâche), dans la transaction de la demande.
async fn compter_appel(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    tache: &str,
    m: &MesureIa,
) -> Result<(), EntDbError> {
    sqlx::query(&format!(
        "INSERT INTO ent_ia_consommation (etablissement_id, jour, user_id, tache_code, nb_demandes, nb_avec_modele, jetons_entree, jetons_sortie) \
         VALUES ($1, {JOUR_PARIS}, $2, $3, 1, 1, $4, $5) \
         ON CONFLICT (etablissement_id, jour, user_id, tache_code) DO UPDATE SET nb_demandes = ent_ia_consommation.nb_demandes + 1, \
         nb_avec_modele = ent_ia_consommation.nb_avec_modele + 1, updated_at = now(), \
         jetons_entree = ent_ia_consommation.jetons_entree + EXCLUDED.jetons_entree, jetons_sortie = ent_ia_consommation.jetons_sortie + EXCLUDED.jetons_sortie"
    ))
    .bind(etab)
    .bind(acteur)
    .bind(tache)
    .bind(i64::from(m.jetons_entree.unwrap_or(0).max(0)))
    .bind(i64::from(m.jetons_sortie.unwrap_or(0).max(0)))
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

/// Domaine du journal métier pour les changements de réglage de l'IA.
pub const DOMAINE_JOURNAL_IA: &str = "ia";

/// Changement demandé : seuls les champs renseignés sont modifiés.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IaReglageModif {
    pub actif: Option<bool>,
    pub conservation_jours: Option<u8>,
    pub mention_retirable: Option<bool>,
    pub formation_obligatoire: Option<bool>,
    pub plafond_mensuel_centimes: Option<u32>,
    pub quota_personnel_jour: Option<u16>,
    pub quota_famille_jour: Option<u16>,
    pub quota_eleve_jour: Option<u16>,
    pub budget_jetons_personne_jour: Option<u32>,
    pub observation_automatique: Option<bool>,
}

#[derive(sqlx::FromRow)]
struct LigneReglage {
    actif: bool,
    conservation_jours: i16,
    mention_retirable: bool,
    formation_obligatoire: bool,
    plafond_mensuel_centimes: i32,
    quota_personnel_jour: i16,
    quota_famille_jour: i16,
    quota_eleve_jour: i16,
    budget_jetons_personne_jour: i32,
    observation_automatique: bool,
}

impl LigneReglage {
    fn en_reglage(self) -> Reglage {
        Reglage {
            actif: self.actif,
            conservation_jours: self.conservation_jours as u8,
            mention_retirable: self.mention_retirable,
            formation_obligatoire: self.formation_obligatoire,
            plafond_mensuel_centimes: self.plafond_mensuel_centimes as u32,
            quota_personnel_jour: self.quota_personnel_jour as u16,
            quota_famille_jour: self.quota_famille_jour as u16,
            quota_eleve_jour: self.quota_eleve_jour as u16,
            budget_jetons_personne_jour: self.budget_jetons_personne_jour as u32,
            observation_automatique: self.observation_automatique,
        }
    }
}

const COLONNES: &str = "actif, conservation_jours, mention_retirable, formation_obligatoire, plafond_mensuel_centimes, \
                        quota_personnel_jour, quota_famille_jour, quota_eleve_jour, \
                        budget_jetons_personne_jour, observation_automatique";

pub(crate) async fn lire_reglage(
    conn: &mut PgConnection,
    etab: Uuid,
    verrou: bool,
) -> Result<Reglage, EntDbError> {
    let sql = format!(
        "SELECT {COLONNES} FROM ent_ia_reglage WHERE etablissement_id = $1{}",
        if verrou { " FOR UPDATE" } else { "" }
    );
    let l: Option<LigneReglage> = sqlx::query_as(&sql)
        .bind(etab)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
    Ok(l.map(LigneReglage::en_reglage).unwrap_or_default())
}

async fn journaliser(
    conn: &mut PgConnection,
    etab: Uuid,
    action: &str,
    libelle: &str,
    acteur: Uuid,
    payload: serde_json::Value,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_journal_modif (id, etablissement_id, eleve_id, domaine, action, libelle, payload, visible_famille, actor_user_id, created_at)
         VALUES ($1,$2,NULL,$3,$4,$5,$6,false,$7, now())",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(DOMAINE_JOURNAL_IA)
    .bind(action)
    .bind(libelle)
    .bind(payload)
    .bind(acteur)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

fn controler(m: &IaReglageModif) -> Result<(), EntDbError> {
    if m.conservation_jours.is_some_and(|j| j > 30) {
        return Err(refus("la durée de conservation est de 0 à 30 jours"));
    }
    if m.plafond_mensuel_centimes.is_some_and(|p| p > 10_000_000) {
        return Err(refus("plafond mensuel hors limites"));
    }
    for q in [
        m.quota_personnel_jour,
        m.quota_famille_jour,
        m.quota_eleve_jour,
    ]
    .into_iter()
    .flatten()
    {
        if q > 1000 {
            return Err(refus("quota journalier hors limites (0 à 1000)"));
        }
    }
    if m.budget_jetons_personne_jour.is_some_and(|b| b > 10_000_000) {
        return Err(refus("budget de jetons hors limites (0 à 10 000 000)"));
    }
    Ok(())
}

impl PgEnt {
    async fn ia_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, action)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Réglage de l'établissement, pour qui peut utiliser ou paramétrer l'IA. Sans ligne : valeurs par défaut (IA coupée).
    pub async fn ia_reglage(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Reglage, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaUtiliser)
            .await?
        {
            self.ia_exiger(etab, acteur, role, Action::IaParametrer)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = lire_reglage(&mut tx, etab, false).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Modifie le réglage (`ia.parametrer`). Journalisé ; effective immédiatement. L'activation par ce chemin n'ouvre que le déterministe :
    /// aucun fournisseur n'existe avant le lot CH8, qui y ajoutera les conditions (contrat, AIPD, notice).
    pub async fn ia_parametrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        m: &IaReglageModif,
    ) -> Result<Reglage, EntDbError> {
        self.ia_exiger(etab, acteur, role, Action::IaParametrer)
            .await?;
        controler(m)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Assure la ligne (valeurs par défaut) puis la verrouille : deux changements simultanés se suivent.
        sqlx::query("INSERT INTO ent_ia_reglage (etablissement_id) VALUES ($1) ON CONFLICT (etablissement_id) DO NOTHING")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let avant = lire_reglage(&mut tx, etab, true).await?;
        let apres = Reglage {
            actif: m.actif.unwrap_or(avant.actif),
            conservation_jours: m.conservation_jours.unwrap_or(avant.conservation_jours),
            mention_retirable: m.mention_retirable.unwrap_or(avant.mention_retirable),
            formation_obligatoire: m
                .formation_obligatoire
                .unwrap_or(avant.formation_obligatoire),
            plafond_mensuel_centimes: m
                .plafond_mensuel_centimes
                .unwrap_or(avant.plafond_mensuel_centimes),
            quota_personnel_jour: m.quota_personnel_jour.unwrap_or(avant.quota_personnel_jour),
            quota_famille_jour: m.quota_famille_jour.unwrap_or(avant.quota_famille_jour),
            quota_eleve_jour: m.quota_eleve_jour.unwrap_or(avant.quota_eleve_jour),
            budget_jetons_personne_jour: m
                .budget_jetons_personne_jour
                .unwrap_or(avant.budget_jetons_personne_jour),
            observation_automatique: m
                .observation_automatique
                .unwrap_or(avant.observation_automatique),
        };
        if apres == avant {
            tx.commit().await.map_err(db)?;
            return Ok(apres);
        }
        sqlx::query(
            "UPDATE ent_ia_reglage SET actif = $2, conservation_jours = $3, mention_retirable = $4, formation_obligatoire = $5, \
                plafond_mensuel_centimes = $6, quota_personnel_jour = $7, quota_famille_jour = $8, quota_eleve_jour = $9, \
                modifie_par = $10, budget_jetons_personne_jour = $11, observation_automatique = $12, updated_at = now() WHERE etablissement_id = $1",
        )
        .bind(etab)
        .bind(apres.actif)
        .bind(i16::from(apres.conservation_jours))
        .bind(apres.mention_retirable)
        .bind(apres.formation_obligatoire)
        .bind(apres.plafond_mensuel_centimes as i32)
        .bind(apres.quota_personnel_jour as i16)
        .bind(apres.quota_famille_jour as i16)
        .bind(apres.quota_eleve_jour as i16)
        .bind(acteur)
        .bind(apres.budget_jetons_personne_jour as i32)
        .bind(apres.observation_automatique)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let (action, libelle) = match (avant.actif, apres.actif) {
            (false, true) => ("ia.active", "Assistant IA activé"),
            (true, false) => ("ia.desactive", "Assistant IA désactivé (coupe-circuit)"),
            _ => ("ia.parametre", "Réglages de l'assistant IA modifiés"),
        };
        let champs = [
            ("actif", avant.actif != apres.actif),
            (
                "conservation_jours",
                avant.conservation_jours != apres.conservation_jours,
            ),
            (
                "mention_retirable",
                avant.mention_retirable != apres.mention_retirable,
            ),
            (
                "formation_obligatoire",
                avant.formation_obligatoire != apres.formation_obligatoire,
            ),
            (
                "plafond_mensuel_centimes",
                avant.plafond_mensuel_centimes != apres.plafond_mensuel_centimes,
            ),
            (
                "quota_personnel_jour",
                avant.quota_personnel_jour != apres.quota_personnel_jour,
            ),
            (
                "quota_famille_jour",
                avant.quota_famille_jour != apres.quota_famille_jour,
            ),
            (
                "observation_automatique",
                avant.observation_automatique != apres.observation_automatique,
            ),
            (
                "budget_jetons_personne_jour",
                avant.budget_jetons_personne_jour != apres.budget_jetons_personne_jour,
            ),
            (
                "quota_eleve_jour",
                avant.quota_eleve_jour != apres.quota_eleve_jour,
            ),
        ];
        let changes: Vec<&str> = champs.iter().filter(|(_, c)| *c).map(|(n, _)| *n).collect();
        journaliser(
            &mut tx,
            etab,
            action,
            libelle,
            acteur,
            json!({ "champs": changes }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(apres)
    }

    /// Fournisseur de la classe « standard » (décision de Florian : Mistral, sans choix de l'établissement). `ia.parametrer`.
    /// `actif = true` pose la ligne en vigueur (modèle donné par l'exploitation), `false` la clôt. Journalisé, sans clé ni contenu.
    pub async fn ia_fournisseur_regler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        actif: bool,
        modele: &str,
        reference: Option<&str>,
    ) -> Result<bool, EntDbError> {
        self.ia_exiger(etab, acteur, role, Action::IaParametrer)
            .await?;
        if !ent_ia::fournisseur_autorise("mistral") {
            return Err(refus("fournisseur non autorisé"));
        }
        let reference = reference.map(str::trim).filter(|r| !r.is_empty());
        if reference.is_some_and(|r| r.chars().count() > 200) {
            return Err(refus("référence de contrat trop longue (200 caractères au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Rien ne se branche sans les deux déclarations de l'établissement : analyse d'impact et contrat.
        let reference: Option<String> = if actif {
            let contrat: Option<String> = match reference {
                Some(r) => Some(r.to_string()),
                None => sqlx::query_scalar(
                    "SELECT reference_contrat FROM ent_ia_fournisseur_autorise WHERE etablissement_id = $1 \
                       AND fournisseur_code = 'mistral' AND reference_contrat IS NOT NULL ORDER BY actif_du DESC LIMIT 1",
                )
                .bind(etab)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?,
            };
            if !Self::ia_aipd_attestee(&mut tx, etab).await? || contrat.is_none() {
                return Err(refus(
                    "avant de brancher le fournisseur, attestez l'analyse d'impact et enregistrez la référence du contrat (réglages de la traduction de l'assistant)",
                ));
            }
            contrat
        } else {
            None
        };
        sqlx::query("UPDATE ent_ia_fournisseur_autorise SET actif_au = now() + interval '1 millisecond' WHERE etablissement_id = $1 AND classe = 'standard' AND actif_au IS NULL")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if actif {
            sqlx::query(
                "INSERT INTO ent_ia_fournisseur_autorise (id, etablissement_id, classe, fournisseur_code, modele_code, actif_du, reference_contrat) \
                 VALUES ($1,$2,'standard','mistral',$3, now() + interval '2 milliseconds', $4)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(modele)
            .bind(reference)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let (action, libelle) = if actif {
            (
                "ia.fournisseur_actif",
                "Fournisseur de modèle de l'assistant activé",
            )
        } else {
            (
                "ia.fournisseur_coupe",
                "Fournisseur de modèle de l'assistant coupé",
            )
        };
        journaliser(
            &mut tx,
            etab,
            action,
            libelle,
            acteur,
            serde_json::json!({}),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(actif)
    }

    /// Référence du contrat du fournisseur en vigueur (`ia.parametrer`). Vide : effacée, plus rien ne part vers lui pour la traduction.
    pub async fn ia_fournisseur_reference(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        reference: &str,
    ) -> Result<(), EntDbError> {
        self.ia_exiger(etab, acteur, role, Action::IaParametrer)
            .await?;
        let reference = reference.trim();
        if reference.chars().count() > 200 {
            return Err(refus("référence de contrat trop longue (200 caractères au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_ia_fournisseur_autorise SET reference_contrat = NULLIF($2, '') \
              WHERE etablissement_id = $1 AND classe = 'standard' AND actif_au IS NULL",
        )
        .bind(etab)
        .bind(reference)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(refus("aucun fournisseur en vigueur : activez-le d'abord"));
        }
        journaliser(
            &mut tx,
            etab,
            "ia.fournisseur_contrat",
            "Référence du contrat du fournisseur modifiée",
            acteur,
            serde_json::json!({}),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    async fn ia_aipd_attestee(conn: &mut sqlx::PgConnection, etab: Uuid) -> Result<bool, EntDbError> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_ia_reglage WHERE etablissement_id = $1 AND aipd_attestee_le IS NOT NULL)",
        )
        .bind(etab)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)
    }

    /// Porte de l'envoi : vrai seulement si l'analyse d'impact est attestée **et** le contrat du fournisseur en vigueur
    /// déclaré. Relu à chaque envoi : retirer l'un des deux coupe tout de suite.
    pub async fn ia_envoi_declare(&self, etab: Uuid) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let aipd = Self::ia_aipd_attestee(&mut tx, etab).await?;
        let contrat: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_ia_fournisseur_autorise WHERE etablissement_id = $1 AND classe = 'standard' \
               AND actif_du <= now() AND (actif_au IS NULL OR actif_au > now()) AND reference_contrat IS NOT NULL)",
        )
        .bind(etab)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(aipd && contrat)
    }

    /// Atteste (ou retire l'attestation) que l'analyse d'impact est faite (`ia.parametrer`) : date et auteur.
    pub async fn ia_attester_aipd(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        attester: bool,
    ) -> Result<(), EntDbError> {
        self.ia_exiger(etab, acteur, role, Action::IaParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_ia_reglage (etablissement_id) VALUES ($1) ON CONFLICT (etablissement_id) DO NOTHING")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "UPDATE ent_ia_reglage SET aipd_attestee_le = CASE WHEN $2 THEN now() END, \
                    aipd_attestee_par = CASE WHEN $2 THEN $3::uuid END, updated_at = now() WHERE etablissement_id = $1",
        )
        .bind(etab)
        .bind(attester)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            "ia.aipd",
            if attester { "Analyse d'impact attestée" } else { "Attestation d'analyse d'impact retirée" },
            acteur,
            serde_json::json!({}),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Un fournisseur est-il en vigueur pour la classe « standard » ? (lecture pour l'écran des réglages).
    pub async fn ia_fournisseur_en_vigueur(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Option<String>, EntDbError> {
        self.ia_exiger(etab, acteur, role, Action::IaParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let m: Option<String> = sqlx::query_scalar(
            "SELECT modele_code FROM ent_ia_fournisseur_autorise WHERE etablissement_id = $1 AND classe = 'standard' \
             AND actif_du <= now() AND (actif_au IS NULL OR actif_au > now()) LIMIT 1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(m)
    }

    /// Tâches ouvertes à ce profil et ce qu'elles font (lecture pour le panneau et l'écran des réglages).
    pub async fn ia_taches_etat(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        profil: Profil,
    ) -> Result<Vec<(&'static str, bool, bool)>, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaUtiliser)
            .await?
        {
            self.ia_exiger(etab, acteur, role, Action::IaParametrer)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ouvertures = Self::ia_ouvertures(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(ent_ia::toutes_les_taches()
            .filter(|t| t.profils.contains(&profil) && !ent_ia::TACHES_A_VENIR.contains(&t.code))
            .map(|t| {
                let ligne = ouvertures
                    .iter()
                    .find(|o| o.tache_code == t.code && o.profil == profil);
                let ouverte =
                    ligne.map_or(!t.avec_modele && profil == Profil::Personnel, |o| o.ouverte);
                (t.code, t.avec_modele, ouverte)
            })
            .collect())
    }

    /// Demandes envoyées au modèle ce mois-ci, par fonction (tableau des coûts, `ia.journal.lire` ou `ia.parametrer`) : des
    /// compteurs seulement, jamais de personne ni de contenu.
    pub async fn ia_couts_du_mois(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<Vec<LigneCoutIa>, EntDbError> {
        if !self.a_action_etablissement(etab, acteur, role, Action::IaJournalLire).await?
            && !self.a_action_etablissement(etab, acteur, role, Action::IaParametrer).await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query_as::<_, LigneCoutIa>(&format!(
            "SELECT tache_code, COALESCE(SUM(nb_avec_modele), 0)::bigint AS demandes, \
                    COALESCE(SUM(jetons_entree), 0)::bigint AS jetons_entree, COALESCE(SUM(jetons_sortie), 0)::bigint AS jetons_sortie \
               FROM ent_ia_consommation WHERE etablissement_id = $1 AND jour >= {DEBUT_MOIS_PARIS} \
              GROUP BY tache_code ORDER BY 2 DESC, 1"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l)
    }

    /// Trace d'une demande sans détail de capacités (indisponibilité, tâche sans lecture). Voir [`PgEnt::ia_tracer_entree`].
    pub async fn ia_tracer_demande(
        &self,
        etab: Uuid,
        acteur: Uuid,
        tache_code: &str,
        avec_modele: bool,
        succes: bool,
        mesure: MesureIa,
    ) -> Result<(), EntDbError> {
        let tache = ent_ia::tache(tache_code).ok_or_else(|| refus("tâche inconnue"))?;
        let mut e = EntreeJournal::simple(
            acteur,
            Profil::Personnel,
            tache.code,
            if succes {
                DecisionJournal::Autorise
            } else {
                DecisionJournal::Indisponible
            },
        );
        e.avec_modele = avec_modele;
        e.fournisseur_code = avec_modele.then_some("mistral");
        e.appliquer_mesure(&mesure);
        self.ia_tracer_entree(etab, &e).await.map(|_| ())
    }

    /// Trace d'une demande : une ligne du journal de l'IA (2601), la trace métier et, si un modèle a été appelé, le compteur du jour, dans
    /// la même transaction. Jamais le texte de la question ni de la réponse (R-CH14). Les capacités et les classes sont celles réellement
    /// lues, fournies par l'appelant.
    pub async fn ia_tracer_entree(&self, etab: Uuid, e: &EntreeJournal) -> Result<Uuid, EntDbError> {
        self.ia_tracer_avec_reserve(etab, e, None).await
    }

    /// Réserve une demande au quota du jour **avant** l'envoi au fournisseur, avec sa trace métier : deux demandes simultanées
    /// ne dépassent pas le quota et un envoi ne reste jamais sans trace. `None` : quota atteint. Régulariser ensuite avec
    /// [`PgEnt::ia_tracer_envoi_reserve`].
    pub async fn ia_envoi_reserver(
        &self,
        etab: Uuid,
        acteur: Uuid,
        profil: Profil,
        tache_code: &str,
    ) -> Result<Option<chrono::NaiveDate>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Une réservation à la fois par personne : le total du jour est relu puis incrémenté sans concurrence.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 30))")
            .bind(format!("ia.quota:{etab}:{acteur}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let reglage = lire_reglage(&mut tx, etab, false).await?;
        let conso = lire_consommation(&mut tx, etab, acteur).await?;
        if quota_du_jour_atteint(&reglage, profil, &conso) {
            return Ok(None);
        }
        compter_appel(&mut tx, etab, acteur, tache_code, &MesureIa::default()).await?;
        journaliser(
            &mut tx,
            etab,
            "ia.envoi_reserve",
            &format!("Envoi à l'assistant : {tache_code}"),
            acteur,
            json!({ "tache_code": tache_code }),
        )
        .await?;
        let jour: chrono::NaiveDate = sqlx::query_scalar(&format!("SELECT {JOUR_PARIS}"))
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(Some(jour))
    }

    /// Trace la demande réservée et régularise : jetons ajoutés si le texte est parti, réservation rendue sinon.
    pub async fn ia_tracer_envoi_reserve(
        &self,
        etab: Uuid,
        e: &EntreeJournal,
        jour: chrono::NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        self.ia_tracer_avec_reserve(etab, e, Some(jour)).await
    }

    /// AST-257 : à 80 % du plafond mensuel, les personnes qui règlent l'assistant sont averties, une fois par mois.
    async fn ia_alerter_plafond(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
    ) -> Result<(), EntDbError> {
        let plafond = u64::from(
            lire_reglage(conn, etab, false)
                .await?
                .plafond_mensuel_centimes,
        );
        let cout = lire_consommation(conn, etab, Uuid::nil())
            .await?
            .cout_estime_mois_centimes;
        if plafond == 0 || cout.saturating_mul(100) < plafond.saturating_mul(80) {
            return Ok(());
        }
        let mois: String = sqlx::query_scalar(&format!("SELECT to_char({DEBUT_MOIS_PARIS}, 'YYYY-MM')"))
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
        let comptes = self
            .porteurs_du_droit_conn(conn, etab, Action::IaParametrer)
            .await?;
        let avis = Avis {
            etablissement_id: etab,
            kind: "ia.plafond_80",
            titre: "Assistant : plafond du mois bientôt atteint",
            corps: "La dépense de l'assistant a passé 80 % du plafond du mois. À 100 %, le modèle s'arrête ; le reste continue.",
            eleve_id: None,
            objet_id: etab,
            cle: format!("ia:plafond80:{etab}:{mois}"),
        };
        notifier_comptes(conn, &avis, &comptes).await?;
        Ok(())
    }

    async fn ia_tracer_avec_reserve(
        &self,
        etab: Uuid,
        e: &EntreeJournal,
        reserve: Option<chrono::NaiveDate>,
    ) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let libelle = format!(
            "Demande à l'assistant : {} ({}, {})",
            e.tache_code,
            if e.avec_modele {
                "avec modèle"
            } else {
                "sans modèle"
            },
            if matches!(
                e.decision,
                DecisionJournal::Autorise | DecisionJournal::Partielle
            ) {
                "réponse"
            } else {
                "sans réponse"
            }
        );
        journaliser(
            &mut tx,
            etab,
            "ia.demande",
            &libelle,
            e.user_id,
            serde_json::json!({}),
        )
        .await?;
        let journal_id = ia_journal_ecrire(&mut tx, etab, e).await?;
        // Seul un appel réellement parti chez le fournisseur consomme le quota (un refus avant envoi ne coûte rien).
        let parti = e.avec_modele && e.fournisseur_code.is_some();
        if let Some(jour) = reserve {
            let (rendu, entree, sortie) = if parti {
                (0_i32, i64::from(e.jetons_entree), i64::from(e.jetons_sortie))
            } else {
                (1, 0, 0)
            };
            sqlx::query(
                "UPDATE ent_ia_consommation SET nb_demandes = nb_demandes - $5, nb_avec_modele = nb_avec_modele - $5, \
                    jetons_entree = jetons_entree + $6, jetons_sortie = jetons_sortie + $7, updated_at = now() \
                  WHERE etablissement_id = $1 AND jour = $2 AND user_id = $3 AND tache_code = $4 AND nb_avec_modele >= $5",
            )
            .bind(etab)
            .bind(jour)
            .bind(e.user_id)
            .bind(e.tache_code)
            .bind(rendu)
            .bind(entree)
            .bind(sortie)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        } else if parti {
            let m = MesureIa {
                jetons_entree: i32::try_from(e.jetons_entree).ok(),
                jetons_sortie: i32::try_from(e.jetons_sortie).ok(),
                duree_ms: i32::try_from(e.duree_ms).ok(),
            };
            compter_appel(&mut tx, etab, e.user_id, e.tache_code, &m).await?;
        }
        if parti {
            self.ia_alerter_plafond(&mut tx, etab).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(journal_id)
    }

    /// Ma consommation du jour et celle de l'établissement ce mois-ci (`ia.utiliser` ou `ia.parametrer`). Compteurs seulement, aucun contenu.
    pub async fn ia_consommation(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ConsommationIa, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::IaUtiliser)
            .await?
        {
            self.ia_exiger(etab, acteur, role, Action::IaParametrer)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = lire_consommation(&mut tx, etab, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(c)
    }

    /// Reconstruit les compteurs depuis le journal de l'IA (`ia.parametrer`), après perte ou suppression volontaire de la table. Les demandes
    /// avec modèle du journal redonnent exactement les compteurs (une ligne de journal = un appel). Renvoie le nombre de lignes reconstruites.
    pub async fn ia_consommation_reconstruire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<u64, EntDbError> {
        self.ia_exiger(etab, acteur, role, Action::IaParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("DELETE FROM ent_ia_consommation WHERE etablissement_id = $1")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let n = sqlx::query(
            "INSERT INTO ent_ia_consommation (etablissement_id, jour, user_id, tache_code, nb_demandes, nb_avec_modele, jetons_entree, jetons_sortie) \
             SELECT etablissement_id, (created_at AT TIME ZONE 'Europe/Paris')::date, user_id, tache_code, count(*)::int, count(*)::int, \
             COALESCE(SUM(jetons_entree), 0), COALESCE(SUM(jetons_sortie), 0) FROM ent_ia_journal \
             WHERE etablissement_id = $1 AND avec_modele AND fournisseur_code IS NOT NULL GROUP BY 1, 2, 3, 4",
        )
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// Coupe-circuit (AST-221) : coupe l'assistant tout de suite, sans rien effacer. Redemander est sans effet.
    pub async fn ia_desactiver(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Reglage, EntDbError> {
        self.ia_parametrer(
            etab,
            acteur,
            role,
            &IaReglageModif {
                actif: Some(false),
                ..IaReglageModif::default()
            },
        )
        .await
    }

    /// Ouvre ou ferme une tâche pour un profil (`ia.parametrer`). Le niveau de confirmation ne fait que monter (N1 → N3).
    /// Une tâche inconnue du registre compilé est refusée.
    pub async fn ia_tache_ouvrir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        tache_code: &str,
        profil: Profil,
        ouverte: bool,
        niveau_minimal: Option<ent_ia::NiveauConfirmation>,
    ) -> Result<(), EntDbError> {
        self.ia_exiger(etab, acteur, role, Action::IaParametrer)
            .await?;
        let tache = ent_ia::tache(tache_code).ok_or_else(|| refus("tâche inconnue"))?;
        // L'ouverture aux familles et aux élèves dépend de `ent_ia_ouverture` (conditions §15.1) : lots CH12 et CH13.
        if !tache.profils.contains(&profil) || profil != Profil::Personnel {
            return Err(refus("cette tâche n'existe pas pour ce profil"));
        }
        if ent_ia::TACHES_A_VENIR.contains(&tache.code) {
            return Err(refus("cette fonction n'est pas encore disponible"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_ia_tache_ouverte (id, etablissement_id, tache_code, profil, ouverte, niveau_minimal) VALUES ($1,$2,$3,$4,$5,$6) \
             ON CONFLICT (etablissement_id, tache_code, profil) DO UPDATE SET ouverte = EXCLUDED.ouverte, \
                niveau_minimal = GREATEST(ent_ia_tache_ouverte.niveau_minimal, EXCLUDED.niveau_minimal), updated_at = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(tache.code)
        .bind(profil.code())
        .bind(ouverte)
        .bind(niveau_minimal.map(|n| n.code()))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let (action, libelle) = if ouverte {
            ("ia.tache_ouverte", "Tâche de l'assistant ouverte")
        } else {
            ("ia.tache_fermee", "Tâche de l'assistant fermée")
        };
        journaliser(
            &mut tx,
            etab,
            action,
            libelle,
            acteur,
            json!({ "tache_code": tache.code, "profil": profil.code(), "ouverte": ouverte }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    async fn ia_ouvertures(
        conn: &mut PgConnection,
        etab: Uuid,
    ) -> Result<Vec<Ouverture>, EntDbError> {
        let lignes: Vec<(String, String, bool, Option<String>)> =
            sqlx::query_as("SELECT tache_code, profil, ouverte, niveau_minimal FROM ent_ia_tache_ouverte WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_all(&mut *conn)
                .await
                .map_err(db)?;
        Ok(lignes
            .into_iter()
            .filter_map(|(tache_code, profil, ouverte, niveau)| {
                Some(Ouverture {
                    tache_code,
                    profil: Profil::depuis(&profil)?,
                    ouverte,
                    niveau_minimal: niveau
                        .as_deref()
                        .and_then(ent_ia::NiveauConfirmation::depuis),
                })
            })
            .collect())
    }

    /// Porte unique de décision : cette personne, avec ce profil, peut-elle lancer cette tâche, et avec ou sans modèle ?
    /// Les droits sont relus **maintenant** auprès du moteur D-017 (aucune mémoire de droits). `Ok(Err(refus))` = refus métier.
    pub async fn ia_decider(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        profil: Profil,
        tache_code: &str,
    ) -> Result<Result<Decision, Refus>, EntDbError> {
        let Some(tache) = ent_ia::tache(tache_code) else {
            return Err(refus("tâche inconnue"));
        };
        // Le profil doit correspondre au rôle : un rôle famille ou élève n'est jamais « personnel ».
        if profil == Profil::Personnel && matches!(role, "parent" | "eleve") {
            return Ok(Err(Refus::ProfilNonPrevu));
        }
        let mut droits = Vec::new();
        for a in std::iter::once(Action::IaUtiliser).chain(tache.droits_requis()) {
            if droits.contains(&a) {
                continue;
            }
            let mut tenu = self.a_action_etablissement(etab, acteur, role, a).await?;
            // Lecture filtrée au périmètre : un droit limité (« mes classes ») suffit, s'il désigne au moins un élève.
            if !tenu
                && (ent_ia::TACHES_PORTEE_FILTREE.contains(&tache.code)
                    || ent_ia::metier(tache.code).is_some_and(|m| m.portee_filtree))
            {
                tenu = self
                    .eleves_autorises(etab, acteur, role, a)
                    .await?
                    .is_none_or(|e| !e.is_empty());
            }
            if tenu {
                droits.push(a);
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let reglage = lire_reglage(&mut tx, etab, false).await?;
        // AST-226 : la formation est exigée avant tout usage du modèle, quelle que soit la route.
        if tache.avec_modele && reglage.actif && reglage.formation_obligatoire {
            let formee: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_ia_formation WHERE etablissement_id = $1 AND user_id = $2 AND version_support >= $3)",
            )
            .bind(etab)
            .bind(acteur)
            .bind(crate::ia_conversations::VERSION_SUPPORT_FORMATION)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !formee {
                return Ok(Err(Refus::FormationRequise));
            }
        }
        let mut ouvertures = Self::ia_ouvertures(&mut tx, etab).await?;
        // Tâche en observation (AST-244) : fermée à tous, sauf à qui règle l'assistant.
        if crate::ia_observation::en_observation(&mut tx, etab, tache_code).await?
            && !self.a_action_etablissement(etab, acteur, role, Action::IaParametrer).await?
        {
            ouvertures.retain(|o| !(o.tache_code == tache_code && o.profil == profil));
            ouvertures.push(Ouverture {
                tache_code: tache_code.to_string(),
                profil,
                ouverte: false,
                niveau_minimal: None,
            });
        }
        let fournisseur_disponible: bool = if tache.avec_modele {
            sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_ia_fournisseur_autorise WHERE etablissement_id = $1 AND classe = $2 \
                 AND actif_du <= now() AND (actif_au IS NULL OR actif_au > now()))",
            )
            .bind(etab)
            .bind(tache.classe.code())
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?
        } else {
            true
        };
        let conso = if tache.avec_modele {
            lire_consommation(&mut tx, etab, acteur).await?
        } else {
            ConsommationIa::default()
        };
        tx.commit().await.map_err(db)?;
        // Dépassement : arrêt propre du **modèle** seulement ; le déterministe continue (R-CH25).
        let plafond_atteint = tache.avec_modele
            && conso.cout_estime_mois_centimes >= u64::from(reglage.plafond_mensuel_centimes);
        let quota_atteint = tache.avec_modele && quota_du_jour_atteint(&reglage, profil, &conso);
        let etat = Etat {
            reglage: &reglage,
            ouvertures: &ouvertures,
            plafond_atteint,
            quota_atteint,
            fournisseur_disponible,
        };
        Ok(decider(
            &etat,
            &Acteur {
                profil,
                droits: &droits,
            },
            tache,
        ))
    }
}

/// Une tâche telle qu'ouverte (ou fermée) par l'établissement pour un profil.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TacheOuverteVue {
    pub tache_code: String,
    pub profil: String,
    pub ouverte: bool,
    pub niveau_minimal: Option<String>,
}

/// Un fournisseur autorisé (liste blanche du code) et sa période. Aucune clé : les clés sont des secrets d'exploitation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FournisseurAutoriseVue {
    pub classe: String,
    pub fournisseur_code: String,
    pub modele_code: String,
    pub actif_du: chrono::DateTime<chrono::Utc>,
    pub actif_au: Option<chrono::DateTime<chrono::Utc>>,
    pub reference_contrat: Option<String>,
    /// Le code figure encore dans la liste blanche du code (sinon la ligne est tenue pour inerte).
    pub dans_liste_blanche: bool,
}

impl PgEnt {
    /// Tâches ouvertes ou fermées par l'établissement (`ia.parametrer`). Une tâche inconnue du registre compilé est ignorée.
    pub async fn ia_taches_ouvertes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<TacheOuverteVue>, EntDbError> {
        self.ia_exiger(etab, acteur, role, Action::IaParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(String, String, bool, Option<String>)> = sqlx::query_as(
            "SELECT tache_code, profil, ouverte, niveau_minimal FROM ent_ia_tache_ouverte WHERE etablissement_id = $1 ORDER BY tache_code, profil",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .filter(|(code, ..)| ent_ia::tache(code).is_some())
            .map(
                |(tache_code, profil, ouverte, niveau_minimal)| TacheOuverteVue {
                    tache_code,
                    profil,
                    ouverte,
                    niveau_minimal,
                },
            )
            .collect())
    }

    /// Fournisseurs autorisés pour l'établissement (`ia.parametrer`). Vide tant que le lot CH8 n'a pas branché d'adaptateur.
    pub async fn ia_fournisseurs_autorises(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<FournisseurAutoriseVue>, EntDbError> {
        self.ia_exiger(etab, acteur, role, Action::IaParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(String, String, String, chrono::DateTime<chrono::Utc>, Option<chrono::DateTime<chrono::Utc>>, Option<String>)> =
            sqlx::query_as(
                "SELECT classe, fournisseur_code, modele_code, actif_du, actif_au, reference_contrat
                   FROM ent_ia_fournisseur_autorise WHERE etablissement_id = $1 ORDER BY classe, actif_du DESC",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(
                |(classe, fournisseur_code, modele_code, actif_du, actif_au, reference_contrat)| {
                    FournisseurAutoriseVue {
                        dans_liste_blanche: ent_ia::fournisseur_autorise(&fournisseur_code),
                        classe,
                        fournisseur_code,
                        modele_code,
                        actif_du,
                        actif_au,
                        reference_contrat,
                    }
                },
            )
            .collect())
    }
}
