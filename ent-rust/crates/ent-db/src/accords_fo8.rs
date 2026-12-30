//! Socle 18, lot FO8 — renouvellement de rentrée : « reprendre mes choix de l'an dernier », campagne d'août, suivi et revue
//! du catalogue (`docs/socles/18_FORMULAIRES.md` §10, FRM-209, FRM-268, CK-40, CK-76, S18-10).
//!
//! * **Un geste, mais explicite** : la famille voit, par enfant, les usages qu'elle avait accordés et que la validité
//!   (fin d'année scolaire) a fait tomber, le texte de l'an dernier **et** le texte en vigueur ; elle reprend ses choix en
//!   confirmant la **version qu'elle a lue** (`version_vue`). Si le texte a changé entre-temps, la reprise est refusée.
//! * **Nouveaux usages décochés** : un usage jamais décidé n'est jamais repris. Il reste « nouveau » et se décide par
//!   l'écran habituel des accords. Un refus n'est pas repris non plus : il protège déjà, sans date d'expiration.
//! * **Rien de nouveau n'est décidé à la place de la famille** : la reprise écrit une décision de la famille elle-même
//!   (qualité calculée, jamais choisie), journalisée « renouvellement », avec une date neuve, donc une validité neuve. Une
//!   décision d'août vaut pour l'année qui commence (voir `decision_expiree`).
//! * **Campagne** : une par établissement et par année, ouverte et close par le secrétariat ou la direction
//!   (`autorisations.gerer`). Elle porte un message d'accueil et permet le suivi (« combien restent à renouveler »),
//!   jamais le nom ni la décision d'un décideur.
//! * **Revue du catalogue** : avant d'ouvrir, la direction voit quels textes sont provisoires, anciens ou en brouillon.
//!
//! * **Relance** (FRM-209) : un geste confirmé du secrétariat ou de la direction, au plus un par jour, vers les seuls
//!   comptes ouverts qui ont encore un choix expiré et peuvent le décider. L'avis est neutre : ni nom, ni autorisation.
//!
//! Limite : la traduction des textes (FO8, « traductions ») relève de `ent_acc_traduction`, qui n'existe pas encore.

use crate::accords::*;
use crate::accords_service::{introuvable, journaliser, publier_evt, Preuve};
use crate::accords_verifier::{objet_par_code, version_en_cours};
use crate::notifications::{db, notifier_personne, EnvoiAPlanifier};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap};
use uuid::Uuid;

/// Ancienneté (en jours) au-delà de laquelle le texte d'un accord est à revoir avant la rentrée.
pub const TEXTE_ANCIEN_JOURS: i64 = 300;

/// Statuts d'un usage dans le plan de renouvellement.
pub const STATUT_VALIDE: &str = "valide";
pub const STATUT_A_REPRENDRE: &str = "a_reprendre";
pub const STATUT_NOUVEAU: &str = "nouveau";
pub const STATUT_REFUSE: &str = "refuse";

/// Année de début de l'année scolaire que vise une campagne ouverte le `jour` : août appartient déjà à la rentrée.
pub fn annee_de_rentree(jour: NaiveDate) -> i16 {
    let a = if jour.month() >= 8 {
        jour.year()
    } else {
        jour.year() - 1
    };
    i16::try_from(a).unwrap_or(2000)
}

/// Jour auquel on juge la validité pour proposer un renouvellement : en août, la validité de l'année qui s'achève tombe le
/// 1er septembre, c'est donc celle qu'on propose de renouveler.
pub fn jour_d_evaluation(jour: NaiveDate) -> NaiveDate {
    if jour.month() == 8 {
        NaiveDate::from_ymd_opt(jour.year(), 9, 1).unwrap_or(jour)
    } else {
        jour
    }
}

/// Statut d'un usage pour **ma** dernière décision : `nouveau` (jamais décidé), `refuse` (protège), `a_reprendre`
/// (accordé, mais expiré à l'évaluation) ou `valide`.
pub fn statut_usage(
    validite: &str,
    valide_jusqu_au: Option<NaiveDate>,
    ma_decision: Option<bool>,
    decide_le: Option<DateTime<Utc>>,
    jour: NaiveDate,
    maintenant: DateTime<Utc>,
) -> &'static str {
    match (ma_decision, decide_le) {
        (None, _) => STATUT_NOUVEAU,
        (Some(false), _) => STATUT_REFUSE,
        (Some(true), None) => STATUT_VALIDE,
        (Some(true), Some(le)) => {
            if validite != "evenement"
                && decision_expiree(
                    validite,
                    domain_eleve::horloge::date_paris(le),
                    jour_d_evaluation(jour),
                    valide_jusqu_au,
                    None,
                    maintenant,
                )
            {
                STATUT_A_REPRENDRE
            } else {
                STATUT_VALIDE
            }
        }
    }
}

/// Un objet « jusqu'à une date » dont la date est passée ne se renouvelle pas : la nouvelle décision naîtrait expirée.
pub fn echeance_objet_passee(
    validite: &str,
    valide_jusqu_au: Option<NaiveDate>,
    jour: NaiveDate,
) -> bool {
    // Même jour d'évaluation que le statut (1er septembre pendant août), sinon l'accord serait reproposé sans fin.
    validite == "jusqu_a" && valide_jusqu_au.is_some_and(|fin| fin < jour_d_evaluation(jour))
}

/// Raisons pour lesquelles un objet est à revoir avant la rentrée (codes courts, jamais de texte libre).
pub fn raisons_revue(
    version_publiee: bool,
    texte_relu: bool,
    publiee_le: Option<DateTime<Utc>>,
    brouillon_en_attente: bool,
    maintenant: DateTime<Utc>,
) -> Vec<&'static str> {
    let mut r = Vec::new();
    if !version_publiee {
        r.push("sans_version_publiee");
    } else {
        if !texte_relu {
            r.push("texte_provisoire");
        }
        if publiee_le.is_some_and(|p| (maintenant - p).num_days() > TEXTE_ANCIEN_JOURS) {
            r.push("texte_ancien");
        }
    }
    if brouillon_en_attente {
        r.push("brouillon_en_attente");
    }
    r
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct CampagneVue {
    pub id: Uuid,
    pub annee_scolaire: i16,
    pub message: Option<String>,
    pub ouverte_le: DateTime<Utc>,
    pub cloturee_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RenouvellementUsage {
    pub code: String,
    pub libelle: String,
    /// `valide`, `a_reprendre`, `nouveau` ou `refuse`.
    pub statut: String,
    pub ma_decision: Option<bool>,
    pub decide_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RenouvellementAccord {
    pub objet_code: String,
    pub libelle: String,
    pub nature: String,
    pub version_courante: i32,
    /// Version de ma dernière décision, et son texte : « le texte de l'année » affiché à côté du texte en vigueur.
    pub version_precedente: Option<i32>,
    pub texte_precedent: Option<String>,
    pub texte: String,
    pub texte_provisoire: bool,
    pub usages: Vec<RenouvellementUsage>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RenouvellementSujet {
    pub eleve_id: Option<Uuid>,
    pub prenom: String,
    pub accords: Vec<RenouvellementAccord>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PlanRenouvellement {
    /// Campagne ouverte, s'il y en a une : son message d'accueil s'affiche en tête.
    pub campagne: Option<CampagneVue>,
    pub sujets: Vec<RenouvellementSujet>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReprendreSaisie {
    pub objet_code: String,
    pub eleve_id: Option<Uuid>,
    /// Numéro de version du texte que la famille vient de lire.
    pub version_vue: i32,
    /// Usages accordés l'an dernier que la famille reprend. Jamais un usage nouveau, jamais un refus.
    pub usages: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SuiviObjet {
    pub objet_code: String,
    pub libelle: String,
    /// Choix (sujet, décideur, usage) accordés dont la validité tombe : restent à renouveler.
    pub a_reprendre: i64,
    /// Choix accordés depuis l'ouverture de la campagne.
    pub renouveles: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct SuiviCampagne {
    pub campagne: CampagneVue,
    pub objets: Vec<SuiviObjet>,
    pub total_a_reprendre: i64,
    pub total_renouveles: i64,
    /// Comptes qu'une relance préviendrait aujourd'hui.
    pub a_relancer: i64,
    /// Jour de la dernière relance envoyée.
    pub derniere_relance: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RelanceBilan {
    pub destinataires: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct RevueObjet {
    pub objet_code: String,
    pub libelle: String,
    pub nature: String,
    pub validite: String,
    pub version: Option<i32>,
    pub publiee_le: Option<DateTime<Utc>>,
    pub nb_usages: i64,
    pub raisons: Vec<String>,
}

impl PgEnt {
    /// Plan de renouvellement de **ma** famille : par sujet et par accord, les usages à reprendre, les usages nouveaux et
    /// les refus maintenus. Seuls les accords qui ont au moins un usage à reprendre y figurent.
    pub async fn accords_renouvellement_plan(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<PlanRenouvellement, EntDbError> {
        let mes = self.accords_mes_accords(etab, user).await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let maintenant = Utc::now();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let campagne: Option<CampagneVue> = sqlx::query_as(
            "SELECT id, annee_scolaire, message, ouverte_le, cloturee_le FROM ent_acc_campagne
              WHERE etablissement_id = $1 AND cloturee_le IS NULL ORDER BY annee_scolaire DESC LIMIT 1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let mut sujets = Vec::new();
        for s in mes {
            let mut accords = Vec::new();
            for a in s.accords {
                let Some(o) = objet_par_code(&mut tx, etab, &a.objet_code).await? else {
                    continue;
                };
                if !o.actif
                    || o.validite == "evenement"
                    || echeance_objet_passee(&o.validite, o.valide_jusqu_au, jour)
                {
                    continue;
                }
                // Un titulaire visé par une interdiction ne peut plus que retirer ses accords (D-342) : rien à reprendre.
                if let Some(e) = s.eleve_id {
                    if self
                        .qualite_decideur(&mut tx, etab, user, e, &o, jour, false)
                        .await?
                        .is_none()
                    {
                        continue;
                    }
                }
                let usages: Vec<RenouvellementUsage> = a
                    .usages
                    .iter()
                    .map(|u| RenouvellementUsage {
                        code: u.code.clone(),
                        libelle: u.libelle.clone(),
                        statut: statut_usage(
                            &o.validite,
                            o.valide_jusqu_au,
                            u.ma_decision,
                            u.decide_le,
                            jour,
                            maintenant,
                        )
                        .to_string(),
                        ma_decision: u.ma_decision,
                        decide_le: u.decide_le,
                    })
                    .collect();
                if !usages.iter().any(|u| u.statut == STATUT_A_REPRENDRE) {
                    continue;
                }
                let sujet = self.sujet_de(&mut tx, etab, user, &o, s.eleve_id).await?;
                let precedente: Option<(i32, String)> = sqlx::query_as(
                    "SELECT v.numero, v.texte FROM ent_acc_decision x
                       JOIN ent_acc_version v ON v.etablissement_id = x.etablissement_id AND v.id = x.version_id
                      WHERE x.etablissement_id = $1 AND x.objet_id = $2 AND x.decideur_user_id = $3
                        AND COALESCE(x.sujet_eleve_id, x.sujet_personne_id) = $4 AND x.decision <> 'annulee_par_etablissement'
                      ORDER BY x.decide_le DESC, x.id DESC LIMIT 1",
                )
                .bind(etab)
                .bind(o.id)
                .bind(user)
                .bind(sujet)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                accords.push(RenouvellementAccord {
                    objet_code: a.objet_code,
                    libelle: a.libelle,
                    nature: a.nature,
                    version_courante: a.version_courante,
                    version_precedente: precedente.as_ref().map(|p| p.0),
                    texte_precedent: precedente.map(|p| p.1),
                    texte: a.texte,
                    texte_provisoire: a.texte_provisoire,
                    usages,
                });
            }
            if !accords.is_empty() {
                sujets.push(RenouvellementSujet {
                    eleve_id: s.eleve_id,
                    prenom: s.prenom,
                    accords,
                });
            }
        }
        Ok(PlanRenouvellement { campagne, sujets })
    }

    /// « Reprendre mes choix de l'an dernier » : réécrit, avec une date neuve, les usages accordés que la famille a relus
    /// sur la version en vigueur. Le décideur et sa qualité sont calculés ; un usage qui n'est pas **accordé et expiré**
    /// pour ce décideur est refusé (jamais un usage nouveau, jamais un refus repris à sa place).
    pub async fn accords_renouveler(
        &self,
        etab: Uuid,
        user: Uuid,
        d: ReprendreSaisie,
    ) -> Result<MaDecision, EntDbError> {
        if d.usages.is_empty() || d.usages.len() > 40 {
            return Err(EntDbError::SaisieInvalide(
                "au moins un usage à reprendre (40 au plus)",
            ));
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let maintenant = Utc::now();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let o = objet_par_code(&mut tx, etab, &d.objet_code)
            .await?
            .ok_or_else(introuvable)?;
        if !o.actif
            || o.validite == "evenement"
            || echeance_objet_passee(&o.validite, o.valide_jusqu_au, jour)
        {
            return Err(EntDbError::ConflitDossier(
                "cet accord ne se renouvelle pas à la rentrée",
            ));
        }
        let (_, numero, _, _, _) = version_en_cours(&mut tx, etab, o.id)
            .await?
            .ok_or(EntDbError::ConflitDossier("aucune version publiée"))?;
        if numero != d.version_vue {
            return Err(EntDbError::ConflitDossier(
                "le texte a changé depuis votre lecture : relisez-le avant de reprendre",
            ));
        }
        let sujet = self.sujet_de(&mut tx, etab, user, &o, d.eleve_id).await?;
        let dernieres: Vec<(String, bool, DateTime<Utc>)> = sqlx::query_as(
            "SELECT us.code, r.accorde, r.decide_le FROM (
                SELECT DISTINCT ON (u.usage_id) u.usage_id, u.accorde, x.decide_le
                  FROM ent_acc_decision x
                  JOIN ent_acc_decision_usage u ON u.decision_id = x.id AND u.etablissement_id = x.etablissement_id
                 WHERE x.etablissement_id = $1 AND x.objet_id = $2 AND x.decideur_user_id = $3
                   AND COALESCE(x.sujet_eleve_id, x.sujet_personne_id) = $4 AND x.decision <> 'annulee_par_etablissement'
                 ORDER BY u.usage_id, x.decide_le DESC, x.id DESC) r
              JOIN ent_acc_usage us ON us.id = r.usage_id AND us.etablissement_id = $1",
        )
        .bind(etab)
        .bind(o.id)
        .bind(user)
        .bind(sujet)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut choix: Vec<ChoixUsage> = Vec::new();
        for code in &d.usages {
            if choix.iter().any(|c| &c.code == code) {
                return Err(EntDbError::SaisieInvalide("usage en double"));
            }
            let a_reprendre =
                dernieres
                    .iter()
                    .find(|(c, _, _)| c == code)
                    .is_some_and(|(_, acc, le)| {
                        statut_usage(
                            &o.validite,
                            o.valide_jusqu_au,
                            Some(*acc),
                            Some(*le),
                            jour,
                            maintenant,
                        ) == STATUT_A_REPRENDRE
                    });
            if !a_reprendre {
                return Err(EntDbError::ConflitDossier(
                    "seul un accord donné et expiré se reprend : décidez les autres usages à part",
                ));
            }
            choix.push(ChoixUsage {
                code: code.clone(),
                accorde: true,
            });
        }
        let saisie = DecisionSaisie {
            objet_code: d.objet_code,
            eleve_id: d.eleve_id,
            usages: choix,
        };
        let (objet, eleve) = (saisie.objet_code.clone(), saisie.eleve_id);
        let (tx, m) = self
            .decider_dans_tx_ex(
                tx,
                etab,
                user,
                saisie,
                Preuve::Port(&SignatureAbsente),
                false,
                None,
                true,
            )
            .await?;
        tx.commit().await.map_err(db)?;
        self.accords_reverifier(etab, &objet, eleve).await;
        Ok(m)
    }

    /// Ouvre la campagne de renouvellement de l'année de rentrée (une seule par année).
    pub async fn accords_campagne_ouvrir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        message: Option<String>,
    ) -> Result<CampagneVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AutorisationsGerer)
            .await?;
        let message = message
            .map(|m| m.trim().to_string())
            .filter(|m| !m.is_empty());
        if message.as_ref().is_some_and(|m| m.chars().count() > 500) {
            return Err(EntDbError::SaisieInvalide(
                "message trop long (500 caractères au plus)",
            ));
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let annee = annee_de_rentree(jour);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 14))")
            .bind(format!("campagne:{etab}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let existe: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 FROM ent_acc_campagne WHERE etablissement_id = $1 AND annee_scolaire = $2",
        )
        .bind(etab)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if existe.is_some() {
            return Err(EntDbError::ConflitDossier(
                "la campagne de cette rentrée existe déjà",
            ));
        }
        let v: CampagneVue = sqlx::query_as(
            "INSERT INTO ent_acc_campagne (id, etablissement_id, annee_scolaire, message, ouverte_par_user_id)
             VALUES ($1,$2,$3,$4,$5) RETURNING id, annee_scolaire, message, ouverte_le, cloturee_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(annee)
        .bind(message)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Clôt la campagne ouverte.
    pub async fn accords_campagne_cloturer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<CampagneVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AutorisationsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v: Option<CampagneVue> = sqlx::query_as(
            "UPDATE ent_acc_campagne SET cloturee_le = now(), cloturee_par_user_id = $2
              WHERE etablissement_id = $1 AND cloturee_le IS NULL
              RETURNING id, annee_scolaire, message, ouverte_le, cloturee_le",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let v = v.ok_or(EntDbError::ConflitDossier("aucune campagne ouverte"))?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Suivi de la campagne la plus récente : par objet, combien de choix restent à renouveler et combien l'ont été. Des
    /// **comptes** seulement : ni élève, ni famille, ni décision individuelle. La lecture est journalisée.
    pub async fn accords_campagne_suivi(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Option<SuiviCampagne>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AutorisationsGerer)
            .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let maintenant = Utc::now();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let campagne: Option<CampagneVue> = sqlx::query_as(
            "SELECT id, annee_scolaire, message, ouverte_le, cloturee_le FROM ent_acc_campagne
              WHERE etablissement_id = $1 ORDER BY annee_scolaire DESC LIMIT 1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(campagne) = campagne else {
            return Ok(None);
        };
        let objets: Vec<(Uuid, String, String, String, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT id, code, libelle, validite, valide_jusqu_au FROM ent_acc_objet
              WHERE etablissement_id = $1 AND actif AND validite <> 'evenement' ORDER BY libelle",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let lignes: Vec<(Uuid, bool, DateTime<Utc>)> = sqlx::query_as(
            "SELECT DISTINCT ON (x.objet_id, COALESCE(x.sujet_eleve_id, x.sujet_personne_id), x.decideur_user_id, u.usage_id)
                    x.objet_id, u.accorde, x.decide_le
               FROM ent_acc_decision x
               JOIN ent_acc_decision_usage u ON u.decision_id = x.id AND u.etablissement_id = x.etablissement_id
               JOIN ent_acc_objet o ON o.etablissement_id = x.etablissement_id AND o.id = x.objet_id
              WHERE x.etablissement_id = $1 AND o.actif AND o.validite <> 'evenement' AND x.decision <> 'annulee_par_etablissement'
              ORDER BY x.objet_id, COALESCE(x.sujet_eleve_id, x.sujet_personne_id), x.decideur_user_id, u.usage_id,
                       x.decide_le DESC, x.id DESC",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut comptes: HashMap<Uuid, (i64, i64)> = HashMap::new();
        for (objet_id, accorde, le) in &lignes {
            let Some((_, _, _, validite, jusqu)) = objets.iter().find(|o| o.0 == *objet_id) else {
                continue;
            };
            if echeance_objet_passee(validite, *jusqu, jour) {
                continue;
            }
            let c = comptes.entry(*objet_id).or_default();
            match statut_usage(
                validite,
                *jusqu,
                Some(*accorde),
                Some(*le),
                jour,
                maintenant,
            ) {
                STATUT_A_REPRENDRE => c.0 += 1,
                STATUT_VALIDE if *accorde && *le >= campagne.ouverte_le => c.1 += 1,
                _ => {}
            }
        }
        let mut sortie = Vec::new();
        let (mut total_a, mut total_r) = (0, 0);
        for (id, code, libelle, _, _) in &objets {
            let (a, r) = comptes.get(id).copied().unwrap_or((0, 0));
            if a == 0 && r == 0 {
                continue;
            }
            total_a += a;
            total_r += r;
            sortie.push(SuiviObjet {
                objet_code: code.clone(),
                libelle: libelle.clone(),
                a_reprendre: a,
                renouveles: r,
            });
        }
        journaliser(
            &mut tx,
            etab,
            "lecture_detaillee",
            None,
            None,
            None,
            None,
            acteur,
            Some(i32::try_from(lignes.len()).unwrap_or(i32::MAX)),
            Some("campagne_suivi"),
        )
        .await?;
        let a_relancer = self
            .comptes_a_relancer(&mut tx, etab, jour, maintenant)
            .await?
            .len();
        let derniere_relance: Option<NaiveDate> =
            sqlx::query_scalar("SELECT max(jour) FROM ent_acc_relance WHERE etablissement_id = $1 AND campagne_id = $2")
                .bind(etab)
                .bind(campagne.id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(Some(SuiviCampagne {
            campagne,
            objets: sortie,
            total_a_reprendre: total_a,
            total_renouveles: total_r,
            a_relancer: i64::try_from(a_relancer).unwrap_or(i64::MAX),
            derniere_relance,
        }))
    }

    /// Comptes ouverts qui ont encore un choix expiré **et** peuvent toujours le décider (mêmes règles que le plan de
    /// renouvellement : objet actif, échéance non passée, qualité de décideur actuelle).
    async fn comptes_a_relancer(
        &self,
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<Uuid>, EntDbError> {
        #[allow(clippy::type_complexity)]
        let lignes: Vec<(Uuid, String, Option<Uuid>, bool, DateTime<Utc>)> = sqlx::query_as(
            "SELECT DISTINCT ON (x.objet_id, COALESCE(x.sujet_eleve_id, x.sujet_personne_id), x.decideur_user_id, u.usage_id)
                    x.decideur_user_id, o.code, x.sujet_eleve_id, u.accorde, x.decide_le
               FROM ent_acc_decision x
               JOIN ent_acc_decision_usage u ON u.decision_id = x.id AND u.etablissement_id = x.etablissement_id
               JOIN ent_acc_objet o ON o.etablissement_id = x.etablissement_id AND o.id = x.objet_id
               JOIN ent_membership m ON m.etablissement_id = x.etablissement_id AND m.user_id = x.decideur_user_id
                    AND m.etat = 'ouvert' AND (m.date_fin IS NULL OR m.date_fin >= $2)
              WHERE x.etablissement_id = $1 AND o.actif AND o.validite <> 'evenement' AND x.decision <> 'annulee_par_etablissement'
              ORDER BY x.objet_id, COALESCE(x.sujet_eleve_id, x.sujet_personne_id), x.decideur_user_id, u.usage_id,
                       x.decide_le DESC, x.id DESC",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let mut comptes: BTreeSet<Uuid> = BTreeSet::new();
        for (user, code, eleve, accorde, le) in lignes {
            if comptes.contains(&user) {
                continue;
            }
            let Some(o) = objet_par_code(&mut *conn, etab, &code).await? else {
                continue;
            };
            if echeance_objet_passee(&o.validite, o.valide_jusqu_au, jour)
                || statut_usage(
                    &o.validite,
                    o.valide_jusqu_au,
                    Some(accorde),
                    Some(le),
                    jour,
                    maintenant,
                ) != STATUT_A_REPRENDRE
            {
                continue;
            }
            if let Some(e) = eleve {
                if self
                    .qualite_decideur(&mut *conn, etab, user, e, &o, jour, false)
                    .await?
                    .is_none()
                {
                    continue;
                }
            }
            comptes.insert(user);
        }
        Ok(comptes.into_iter().collect())
    }

    /// Relance les familles qui n'ont pas renouvelé. Campagne ouverte exigée, un envoi par jour au plus.
    pub async fn accords_campagne_relancer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<RelanceBilan, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AutorisationsGerer)
            .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let maintenant = Utc::now();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let campagne: Uuid = sqlx::query_scalar(
            "SELECT id FROM ent_acc_campagne WHERE etablissement_id = $1 AND cloturee_le IS NULL
              ORDER BY annee_scolaire DESC LIMIT 1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::ConflitDossier("aucune campagne ouverte"))?;
        let comptes = self
            .comptes_a_relancer(&mut tx, etab, jour, maintenant)
            .await?;
        if comptes.is_empty() {
            return Err(EntDbError::ConflitDossier("personne à relancer"));
        }
        let nb = i32::try_from(comptes.len()).unwrap_or(i32::MAX);
        let relance = Uuid::new_v4();
        let inseree = sqlx::query(
            "INSERT INTO ent_acc_relance (id, etablissement_id, campagne_id, jour, nb_destinataires, envoyee_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6) ON CONFLICT (etablissement_id, campagne_id, jour) DO NOTHING",
        )
        .bind(relance)
        .bind(etab)
        .bind(campagne)
        .bind(jour)
        .bind(nb)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if inseree == 0 {
            return Err(EntDbError::ConflitDossier(
                "une relance a déjà été envoyée aujourd'hui",
            ));
        }
        let evt = publier_evt(
            &mut tx,
            etab,
            "accords.campagne_relancee",
            campagne,
            None,
            acteur,
            serde_json::json!({ "relance_id": relance, "destinataires": nb }),
        )
        .await?;
        for user in &comptes {
            notifier_personne(
                &mut tx,
                EnvoiAPlanifier {
                    etablissement_id: etab,
                    user_id: *user,
                    kind: "campagne_accords_relance",
                    titre: "Autorisations à renouveler",
                    corps: "Des autorisations de l'an dernier attendent votre choix. Ouvrez « Accords » pour les relire.",
                    eleve_id: None,
                    notification_id: None,
                    source_type: "campagne",
                    source_id: campagne,
                    cle_dedup: format!("acc_relance:{relance}"),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                evt,
                maintenant,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(RelanceBilan {
            destinataires: i64::from(nb),
        })
    }

    /// Revue du catalogue avant la rentrée : pour chaque objet actif, la version en vigueur et ce qui est à revoir.
    pub async fn accords_revue_catalogue(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<RevueObjet>, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::AutorisationsGerer)
            .await?;
        let maintenant = Utc::now();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        #[allow(clippy::type_complexity)]
        let lignes: Vec<(String, String, String, String, Option<i32>, Option<DateTime<Utc>>, Option<bool>, i64, bool)> =
            sqlx::query_as(
                "SELECT o.code, o.libelle, o.nature, o.validite, v.numero, v.publiee_le, v.relue,
                        COALESCE(v.nb_usages, 0),
                        EXISTS (SELECT 1 FROM ent_acc_version b
                                 WHERE b.etablissement_id = o.etablissement_id AND b.objet_id = o.id AND b.publiee_le IS NULL)
                   FROM ent_acc_objet o
                   LEFT JOIN LATERAL (
                        SELECT x.numero, x.publiee_le, x.texte_relu_le IS NOT NULL AS relue,
                               (SELECT count(*) FROM ent_acc_version_usage vu
                                 WHERE vu.etablissement_id = x.etablissement_id AND vu.version_id = x.id) AS nb_usages
                          FROM ent_acc_version x
                         WHERE x.etablissement_id = o.etablissement_id AND x.objet_id = o.id AND x.publiee_le IS NOT NULL
                         ORDER BY x.numero DESC LIMIT 1) v ON true
                  WHERE o.etablissement_id = $1 AND o.actif ORDER BY o.libelle",
            )
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let sortie: Vec<RevueObjet> = lignes
            .into_iter()
            .map(
                |(
                    code,
                    libelle,
                    nature,
                    validite,
                    version,
                    publiee_le,
                    relue,
                    nb_usages,
                    brouillon,
                )| RevueObjet {
                    raisons: raisons_revue(
                        version.is_some(),
                        relue.unwrap_or(false),
                        publiee_le,
                        brouillon,
                        maintenant,
                    )
                    .into_iter()
                    .map(String::from)
                    .collect(),
                    objet_code: code,
                    libelle,
                    nature,
                    validite,
                    version,
                    publiee_le,
                    nb_usages,
                },
            )
            .collect();
        journaliser(
            &mut tx,
            etab,
            "lecture_detaillee",
            None,
            None,
            None,
            None,
            acteur,
            Some(i32::try_from(sortie.len()).unwrap_or(i32::MAX)),
            Some("revue_catalogue"),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(sortie)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn j(a: i32, m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, d).unwrap()
    }
    fn t(a: i32, m: u32, d: u32) -> DateTime<Utc> {
        j(a, m, d).and_hms_opt(10, 0, 0).unwrap().and_utc()
    }

    #[test]
    fn la_rentree_commence_en_aout() {
        assert_eq!(annee_de_rentree(j(2027, 8, 1)), 2027);
        assert_eq!(annee_de_rentree(j(2027, 7, 31)), 2026);
        assert_eq!(annee_de_rentree(j(2027, 12, 1)), 2027);
        assert_eq!(jour_d_evaluation(j(2027, 8, 20)), j(2027, 9, 1));
        assert_eq!(jour_d_evaluation(j(2027, 9, 20)), j(2027, 9, 20));
    }

    #[test]
    fn statut_d_un_usage() {
        let m = t(2027, 9, 1);
        // Jamais décidé : nouveau, jamais repris.
        assert_eq!(
            statut_usage("annee_scolaire", None, None, None, j(2027, 9, 10), m),
            STATUT_NOUVEAU
        );
        // Un refus protège et ne se reprend pas.
        assert_eq!(
            statut_usage(
                "annee_scolaire",
                None,
                Some(false),
                Some(t(2026, 10, 1)),
                j(2027, 9, 10),
                m
            ),
            STATUT_REFUSE
        );
        // Accordé l'an dernier, septembre : à reprendre. Accordé cette année : valide.
        assert_eq!(
            statut_usage(
                "annee_scolaire",
                None,
                Some(true),
                Some(t(2026, 10, 1)),
                j(2027, 9, 10),
                m
            ),
            STATUT_A_REPRENDRE
        );
        assert_eq!(
            statut_usage(
                "annee_scolaire",
                None,
                Some(true),
                Some(t(2027, 9, 5)),
                j(2027, 9, 10),
                m
            ),
            STATUT_VALIDE
        );
        // En août, la validité qui s'achève est déjà proposée ; un renouvellement d'août vaut pour l'année qui commence.
        assert_eq!(
            statut_usage(
                "annee_scolaire",
                None,
                Some(true),
                Some(t(2027, 3, 1)),
                j(2027, 8, 20),
                m
            ),
            STATUT_A_REPRENDRE
        );
        assert_eq!(
            statut_usage(
                "annee_scolaire",
                None,
                Some(true),
                Some(t(2027, 8, 10)),
                j(2027, 8, 20),
                m
            ),
            STATUT_VALIDE
        );
        // Sans terme : jamais expiré. Événement : hors renouvellement de rentrée.
        assert_eq!(
            statut_usage(
                "sans_terme",
                None,
                Some(true),
                Some(t(2020, 1, 1)),
                j(2027, 9, 10),
                m
            ),
            STATUT_VALIDE
        );
        assert_eq!(
            statut_usage(
                "evenement",
                None,
                Some(true),
                Some(t(2020, 1, 1)),
                j(2027, 9, 10),
                m
            ),
            STATUT_VALIDE
        );
    }

    #[test]
    fn objet_a_echeance_passee() {
        let jour = j(2026, 9, 1);
        assert!(echeance_objet_passee("jusqu_a", Some(j(2026, 8, 31)), jour));
        assert!(!echeance_objet_passee("jusqu_a", Some(jour), jour));
        assert!(!echeance_objet_passee("jusqu_a", None, jour));
        assert!(!echeance_objet_passee(
            "annee_scolaire",
            Some(j(2026, 8, 31)),
            jour
        ));
        // Le 20 août, on juge au 1er septembre.
        let aout = j(2026, 8, 20);
        assert!(echeance_objet_passee("jusqu_a", Some(j(2026, 8, 31)), aout));
        assert!(!echeance_objet_passee("jusqu_a", Some(j(2026, 9, 1)), aout));
    }

    #[test]
    fn raisons_de_revue() {
        let m = t(2027, 8, 1);
        assert_eq!(
            raisons_revue(false, false, None, false, m),
            vec!["sans_version_publiee"]
        );
        assert_eq!(
            raisons_revue(true, false, Some(t(2027, 6, 1)), false, m),
            vec!["texte_provisoire"]
        );
        assert_eq!(
            raisons_revue(true, true, Some(t(2026, 6, 1)), true, m),
            vec!["texte_ancien", "brouillon_en_attente"]
        );
        assert!(raisons_revue(true, true, Some(t(2027, 6, 1)), false, m).is_empty());
    }
}
