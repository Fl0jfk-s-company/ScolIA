//! Socle 23, lots B8b, B8c et B9 : **fiches de dialogue** (`23_BULLETINS.md` §9, §17.7 à §17.10). Migration 6940.
//!
//! * Une fiche par élève et par campagne. La famille (responsables avec autorité parentale, ou l'élève majeur) dépose ses
//!   vœux et **signe** ; chaque dépôt est une nouvelle version, jamais réécrite.
//! * Le second responsable confirme ou contredit. **Accord tacite** seulement s'il a été réellement informé (trace
//!   `orn_information`) ; un désaccord est résolu par la direction.
//! * Le conseil **propose** (brouillon du professeur principal), la direction **publie** et **décide** ; une décision
//!   contraire à la demande est motivée ; un avenant remplace, sans effacer.
//! * La famille accepte ou refuse ; un refus ouvre l'**appel** et prévient le professeur principal et l'établissement.
//! * Le dernier dépôt est recopié dans `ent_voeu_inscription` (vœux lus par le conseil de classe existant).
//! * Notifications : textes génériques, aucun nom d'élève ni motif.

use base64::Engine as _;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_events::{types, AggregateKind};
use ent_types::orientation::*;
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::finances::publier;
use crate::internat_nuit::{conflit, db, refus};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};
use crate::structure_calendrier::echeance_pour;
use crate::tenant_tx::TenantTx;

fn introuvable() -> EntDbError {
    EntDbError::Domain(domain_eleve::DomainError::NotFound)
}

fn texte_borne(t: &str, max: usize, msg: &'static str) -> Result<String, EntDbError> {
    let t = t.trim();
    if t.is_empty() || t.chars().count() > max {
        return Err(refus(msg));
    }
    Ok(t.to_string())
}

fn optionnel(
    t: &Option<String>,
    max: usize,
    msg: &'static str,
) -> Result<Option<String>, EntDbError> {
    match t.as_deref().map(str::trim) {
        None | Some("") => Ok(None),
        Some(x) if x.chars().count() <= max => Ok(Some(x.to_string())),
        _ => Err(refus(msg)),
    }
}

/// Qui agit sur une fiche.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Qui {
    /// Responsable avec autorité parentale.
    Parent,
    Eleve,
    /// Direction, secrétariat, administration (droit de gérer les campagnes).
    Gestion,
    /// Professeur principal de la classe de l'élève.
    ProfPrincipal,
    /// Droit de suivre seulement (CPE) : lecture.
    Suivi,
}

#[derive(sqlx::FromRow, Clone)]
pub(crate) struct Fiche {
    pub id: Uuid,
    pub campagne_id: Uuid,
    pub eleve_id: Uuid,
    pub eleve_nom: String,
    pub eleve_prenom: String,
    pub classe: Option<String>,
    pub avis_eleve: Option<String>,
    pub retiree_le: Option<DateTime<Utc>>,
    pub campagne: String,
    pub campagne_etat: String,
    pub annee_libelle: String,
    pub delai_tacite_jours: i16,
    pub delai_reponse_jours_ouvres: i16,
    pub procedure_appel: String,
    pub passkey_exigee: bool,
    pub lien_sans_compte: bool,
    pub pdf_courriel: bool,
    pub majeur: bool,
}

const SQL_FICHE: &str = "SELECT f.id, f.campagne_id, f.eleve_id, e.nom AS eleve_nom, e.prenom AS eleve_prenom, \
    (SELECT cl.libelle FROM ent_affectation a JOIN ent_classe cl ON cl.etablissement_id = a.etablissement_id AND cl.id = a.classe_id \
      WHERE a.etablissement_id = f.etablissement_id AND a.eleve_id = f.eleve_id AND a.annee_id = c.annee_id \
      ORDER BY a.date_debut DESC LIMIT 1) AS classe, \
    f.avis_eleve, f.retiree_le, c.libelle AS campagne, c.etat AS campagne_etat, an.libelle AS annee_libelle, \
    c.delai_tacite_jours, c.delai_reponse_jours_ouvres, c.procedure_appel, c.passkey_exigee, c.lien_sans_compte, c.pdf_courriel, \
    coalesce(e.date_naissance IS NOT NULL AND ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab(f.etablissement_id)), false) \
      OR EXISTS (SELECT 1 FROM ent_eleve_capacite k WHERE k.etablissement_id = f.etablissement_id AND k.eleve_id = f.eleve_id AND k.nature = 'emancipation' \
           AND k.levee_le IS NULL AND k.du <= ent_aujourdhui_etab(f.etablissement_id) AND (k.au IS NULL OR k.au > ent_aujourdhui_etab(f.etablissement_id))) AS majeur \
    FROM orn_fiche f \
    JOIN orn_campagne c ON c.etablissement_id = f.etablissement_id AND c.id = f.campagne_id \
    JOIN ent_annee_scolaire an ON an.etablissement_id = f.etablissement_id AND an.id = c.annee_id \
    JOIN ent_eleve e ON e.etablissement_id = f.etablissement_id AND e.id = f.eleve_id \
    WHERE f.etablissement_id = $1";

#[derive(sqlx::FromRow)]
pub(crate) struct LigneDepot {
    pub id: Uuid,
    pub fiche_id: Uuid,
    pub etape: String,
    pub depose_par: Uuid,
    pub signataire: String,
    pub papier: bool,
    pub commentaire: Option<String>,
    pub depose_le: DateTime<Utc>,
    pub resolution: Option<String>,
}

/// Tout ce qui sert à dire où en est un lot de fiches, lu en quelques requêtes.
#[derive(Default)]
pub(crate) struct Faits {
    depots: Vec<LigneDepot>,
    confirmations: Vec<(Uuid, Uuid, String, Option<String>)>,
    informations: Vec<(Uuid, Uuid, DateTime<Utc>)>,
    titulaires: Vec<(Uuid, Uuid)>,
    etapes: Vec<(Uuid, Uuid, String, i16, DateTime<Utc>, DateTime<Utc>)>,
    avis: Vec<(
        Uuid,
        String,
        Uuid,
        String,
        String,
        Option<String>,
        Option<String>,
        bool,
    )>,
    decisions: Vec<(
        Uuid,
        Uuid,
        Uuid,
        String,
        bool,
        Option<String>,
        Option<String>,
        DateTime<Utc>,
        NaiveDate,
        DateTime<Utc>,
    )>,
    /// (décision, auteur, sens, motif, retirée)
    reponses: Vec<(Uuid, Uuid, String, Option<String>, bool)>,
    /// (décision, titulaire, mode, notifié le, date limite)
    notifications: Vec<(Uuid, Uuid, String, DateTime<Utc>, NaiveDate, DateTime<Utc>)>,
    /// Désaccords portés sur des versions remplacées : (fiche, étape, auteur, motif).
    anciens: Vec<(Uuid, String, Uuid, Option<String>)>,
    /// Étapes dont un désaccord a été tranché par la direction : (fiche, étape).
    tranches: Vec<(Uuid, String)>,
    /// Fiche, décision, état, maintien demandé et pas encore enregistré.
    appels: Vec<(Uuid, Uuid, String, bool)>,
}

impl Faits {
    pub(crate) async fn lire(
        conn: &mut PgConnection,
        etab: Uuid,
        fiches: &[Fiche],
    ) -> Result<Faits, EntDbError> {
        let ids: Vec<Uuid> = fiches.iter().map(|f| f.id).collect();
        let eleves: Vec<Uuid> = fiches.iter().map(|f| f.eleve_id).collect();
        let campagnes: Vec<Uuid> = fiches.iter().map(|f| f.campagne_id).collect();
        let depots: Vec<LigneDepot> = sqlx::query_as(
            "SELECT id, fiche_id, etape, depose_par, signataire, papier, commentaire, depose_le, resolution FROM orn_depot \
              WHERE etablissement_id = $1 AND fiche_id = ANY($2) AND remplace_le IS NULL ORDER BY depose_le")
            .bind(etab).bind(&ids).fetch_all(&mut *conn).await.map_err(db)?;
        let dids: Vec<Uuid> = depots.iter().map(|d| d.id).collect();
        Ok(Faits {
            confirmations: sqlx::query_as("SELECT depot_id, user_id, sens, motif FROM orn_confirmation WHERE etablissement_id = $1 AND depot_id = ANY($2)")
                .bind(etab).bind(&dids).fetch_all(&mut *conn).await.map_err(db)?,
            informations: sqlx::query_as("SELECT depot_id, user_id, informe_le FROM orn_information WHERE etablissement_id = $1 AND depot_id = ANY($2)")
                .bind(etab).bind(&dids).fetch_all(&mut *conn).await.map_err(db)?,
            titulaires: sqlx::query_as("SELECT DISTINCT eleve_id, coalesce(user_id, personne_id) FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND eleve_id = ANY($2) AND autorite_parentale")
                .bind(etab).bind(&eleves).fetch_all(&mut *conn).await.map_err(db)?,
            etapes: sqlx::query_as("SELECT campagne_id, id, nature, ordre, ouvre_le, ferme_le FROM orn_etape WHERE etablissement_id = $1 AND campagne_id = ANY($2) ORDER BY ordre")
                .bind(etab).bind(&campagnes).fetch_all(&mut *conn).await.map_err(db)?,
            avis: sqlx::query_as("SELECT a.fiche_id, a.moment, a.destination_id, d.libelle, a.avis, a.options, a.motif, a.publie_le IS NOT NULL FROM orn_avis a \
                  JOIN orn_destination d ON d.etablissement_id = a.etablissement_id AND d.id = a.destination_id \
                  WHERE a.etablissement_id = $1 AND a.fiche_id = ANY($2) ORDER BY a.moment, d.ordre, d.libelle")
                .bind(etab).bind(&ids).fetch_all(&mut *conn).await.map_err(db)?,
            decisions: sqlx::query_as("SELECT x.fiche_id, x.id, x.destination_id, d.libelle, x.conforme, x.motivation, x.motif_avenant, x.decide_le, x.limite_reponse, \
                  ((x.limite_reponse + 1)::timestamp AT TIME ZONE coalesce((SELECT p.fuseau FROM ent_etablissement_parametre p WHERE p.etablissement_id = $1), 'Europe/Paris')) FROM orn_decision x \
                  JOIN orn_destination d ON d.etablissement_id = x.etablissement_id AND d.id = x.destination_id \
                  WHERE x.etablissement_id = $1 AND x.fiche_id = ANY($2) AND x.remplacee_le IS NULL")
                .bind(etab).bind(&ids).fetch_all(&mut *conn).await.map_err(db)?,
            // Un responsable qui a répondu ou été notifié sur papier, puis reçu un compte, reste la même personne.
            reponses: sqlx::query_as("SELECT r.decision_id, coalesce(r.repondu_par, (SELECT p.user_id FROM ent_personne p WHERE p.etablissement_id = r.etablissement_id AND p.id = r.personne_id), r.personne_id), r.sens, r.motif, r.retire_le IS NOT NULL FROM orn_reponse_decision r JOIN orn_decision x ON x.etablissement_id = r.etablissement_id AND x.id = r.decision_id \
                  WHERE r.etablissement_id = $1 AND x.fiche_id = ANY($2)")
                .bind(etab).bind(&ids).fetch_all(&mut *conn).await.map_err(db)?,
            notifications: sqlx::query_as("SELECT n.decision_id, coalesce(n.user_id, (SELECT p.user_id FROM ent_personne p WHERE p.etablissement_id = n.etablissement_id AND p.id = n.personne_id), n.personne_id), n.mode, n.notifie_le, n.date_limite, \
                  ((n.date_limite + 1)::timestamp AT TIME ZONE coalesce((SELECT p.fuseau FROM ent_etablissement_parametre p WHERE p.etablissement_id = $1), 'Europe/Paris')) FROM orn_notification n JOIN orn_decision x ON x.etablissement_id = n.etablissement_id AND x.id = n.decision_id \
                  WHERE n.etablissement_id = $1 AND x.fiche_id = ANY($2)")
                .bind(etab).bind(&ids).fetch_all(&mut *conn).await.map_err(db)?,
            anciens: sqlx::query_as("SELECT d.fiche_id, d.etape, c.user_id, c.motif FROM orn_confirmation c JOIN orn_depot d ON d.etablissement_id = c.etablissement_id AND d.id = c.depot_id \
                  WHERE d.etablissement_id = $1 AND d.fiche_id = ANY($2) AND d.remplace_le IS NOT NULL AND d.resolution IS NULL AND c.sens = 'contradiction'")
                .bind(etab).bind(&ids).fetch_all(&mut *conn).await.map_err(db)?,
            tranches: sqlx::query_as("SELECT DISTINCT fiche_id, etape FROM orn_depot WHERE etablissement_id = $1 AND fiche_id = ANY($2) AND resolution IS NOT NULL")
                .bind(etab).bind(&ids).fetch_all(&mut *conn).await.map_err(db)?,
            appels: sqlx::query_as("SELECT fiche_id, decision_id, etat, maintien_demande_le IS NOT NULL AND maintien_accorde_le IS NULL FROM orn_appel WHERE etablissement_id = $1 AND fiche_id = ANY($2) AND etat <> 'retire'")
                .bind(etab).bind(&ids).fetch_all(&mut *conn).await.map_err(db)?,
            depots,
        })
    }

    fn depot(&self, fiche: Uuid, etape: &str) -> Option<&LigneDepot> {
        self.depots
            .iter()
            .find(|d| d.fiche_id == fiche && d.etape == etape)
    }

    /// Le dépôt le plus avancé : la demande définitive l'emporte sur la provisoire.
    pub(crate) fn dernier_depot(&self, fiche: Uuid) -> Option<&LigneDepot> {
        self.depot(fiche, "demande_definitive")
            .or_else(|| self.depot(fiche, "demande_provisoire"))
    }

    fn etape(&self, campagne: Uuid, nature: &str) -> Option<(DateTime<Utc>, DateTime<Utc>)> {
        self.etapes
            .iter()
            .find(|e| e.0 == campagne && e.2 == nature)
            .map(|e| (e.4, e.5))
    }

    /// Les autres responsables à consulter sur ce dépôt (l'élève majeur décide seul).
    fn autres(&self, f: &Fiche, d: &LigneDepot) -> Vec<Uuid> {
        if f.majeur {
            return Vec::new();
        }
        self.titulaires
            .iter()
            .filter(|t| t.0 == f.eleve_id && t.1 != d.depose_par)
            .map(|t| t.1)
            .collect()
    }

    /// `en_attente_second`, `confirmee`, `accord_tacite`, `conflit` ou `resolue`.
    pub(crate) fn etat_accord(
        &self,
        f: &Fiche,
        d: &LigneDepot,
        maintenant: DateTime<Utc>,
    ) -> &'static str {
        if d.resolution.is_some() {
            return "resolue";
        }
        if self
            .confirmations
            .iter()
            .any(|c| c.0 == d.id && c.2 == "contradiction")
            || !self.desaccords_maintenus(d).is_empty()
        {
            return "conflit";
        }
        let mut tacite = false;
        for u in self.autres(f, d) {
            if self.confirmations.iter().any(|c| c.0 == d.id && c.1 == u) {
                continue;
            }
            // Pas d'ouverture de la fiche par ce responsable, ou accord tacite désactivé : on attend.
            let Some(informe) = self
                .informations
                .iter()
                .find(|i| i.0 == d.id && i.1 == u)
                .map(|i| i.2)
                .filter(|_| f.delai_tacite_jours > 0)
            else {
                return "en_attente_second";
            };
            // Le délai court toujours en entier : des vœux déposés la veille de la clôture n'engagent pas l'autre en un jour.
            if maintenant < informe + Duration::days(i64::from(f.delai_tacite_jours)) {
                return "en_attente_second";
            }
            tacite = true;
        }
        if tacite {
            "accord_tacite"
        } else {
            "confirmee"
        }
    }

    /// Désaccords exprimés sur une version précédente que leur auteur n'a ni levés en confirmant la version courante, ni
    /// remplacés par la sienne.
    fn desaccords_maintenus(&self, d: &LigneDepot) -> Vec<(Uuid, Option<String>)> {
        self.anciens
            .iter()
            .filter(|a| a.0 == d.fiche_id && a.1 == d.etape && a.2 != d.depose_par)
            .filter(|a| {
                !self
                    .confirmations
                    .iter()
                    .any(|c| c.0 == d.id && c.1 == a.2 && c.2 == "accord")
            })
            .map(|a| (a.2, a.3.clone()))
            .collect()
    }

    pub(crate) fn decision(
        &self,
        fiche: Uuid,
    ) -> Option<&(
        Uuid,
        Uuid,
        Uuid,
        String,
        bool,
        Option<String>,
        Option<String>,
        DateTime<Utc>,
        NaiveDate,
        DateTime<Utc>,
    )> {
        self.decisions.iter().find(|d| d.0 == fiche)
    }

    /// Qui doit répondre à la décision : l'élève majeur, sinon chaque titulaire de l'autorité parentale.
    fn titulaires_decision(&self, f: &Fiche) -> Vec<Uuid> {
        self.titulaires
            .iter()
            .filter(|t| !f.majeur && t.0 == f.eleve_id)
            .map(|t| t.1)
            .collect()
    }

    fn reponse_de(
        &self,
        decision: Uuid,
        qui: Uuid,
    ) -> Option<&(Uuid, Uuid, String, Option<String>, bool)> {
        self.reponses.iter().find(|r| r.0 == decision && r.1 == qui)
    }

    fn notification_de(
        &self,
        decision: Uuid,
        qui: Uuid,
    ) -> Option<&(Uuid, Uuid, String, DateTime<Utc>, NaiveDate, DateTime<Utc>)> {
        self.notifications
            .iter()
            .find(|n| n.0 == decision && n.1 == qui)
    }

    /// Le refus en cours d'un responsable (non retiré).
    fn refus_actifs(&self, decision: Uuid) -> usize {
        self.reponses
            .iter()
            .filter(|r| r.0 == decision && r.2 == "refuse" && !r.4)
            .count()
    }

    /// `refuse`, `constatee` (la direction a constaté le silence), `accepte` (chacun a accepté ou retiré son refus), sinon
    /// rien : **aucune acceptation n'est déduite du seul écoulement d'un délai**.
    pub(crate) fn issue(&self, f: &Fiche, decision: Uuid) -> Option<&'static str> {
        if self.refus_actifs(decision) > 0 {
            return Some("refuse");
        }
        if self
            .reponses
            .iter()
            .any(|r| r.0 == decision && r.2 == "constatee")
        {
            return Some("constatee");
        }
        let titulaires = self.titulaires_decision(f);
        let acquis = |r: &(Uuid, Uuid, String, Option<String>, bool)| r.2 == "accepte" || r.4;
        let tous = if titulaires.is_empty() {
            self.reponses.iter().any(|r| r.0 == decision && acquis(r))
        } else {
            titulaires
                .iter()
                .all(|t| self.reponse_de(decision, *t).is_some_and(acquis))
        };
        tous.then_some("accepte")
    }

    /// Au moins un responsable notifié, et tous les délais ouverts par une notification sont passés sans réponse de refus.
    fn delais_passes(&self, decision: Uuid, maintenant: DateTime<Utc>) -> bool {
        let mut notifie = false;
        for n in self.notifications.iter().filter(|n| n.0 == decision) {
            notifie = true;
            if maintenant < n.5 {
                return false;
            }
        }
        notifie
    }

    /// Code de statut et « prochaine action » en une phrase.
    fn statut(&self, f: &Fiche, maintenant: DateTime<Utc>) -> (&'static str, String) {
        if f.retiree_le.is_some() {
            return ("retiree", "Fiche retirée de la campagne".into());
        }
        if let Some(a) = self.appels.iter().find(|a| a.0 == f.id) {
            return match a.2.as_str() {
                "ouvert" => (
                    "appel",
                    "Appel reçu : compléter le dossier et le transmettre".into(),
                ),
                "transmis" => ("appel", "Appel transmis : attendre la commission".into()),
                _ if a.3 => (
                    "appel",
                    "Maintien demandé par la famille : à enregistrer par la direction".into(),
                ),
                _ => ("definitive", "Décision définitive après appel".into()),
            };
        }
        if let Some(d) = self.decision(f.id) {
            return match self.issue(f, d.1) {
                Some("accepte") => ("definitive", "Décision acceptée".into()),
                Some("constatee") => (
                    "definitive",
                    "Décision définitive (silence constaté par la direction)".into(),
                ),
                Some(_) => ("refusee", "Décision refusée : appel à suivre".into()),
                None if self.delais_passes(d.1, maintenant) => (
                    "delai_passe",
                    "Délai d'appel passé sans réponse : à constater par la direction".into(),
                ),
                None if !self.notifications.iter().any(|n| n.0 == d.1) => (
                    "a_notifier",
                    "Décision à notifier : ouverture par la famille ou remise en main propre"
                        .into(),
                ),
                None => (
                    "attente_reponse",
                    "Réponse des responsables attendue".into(),
                ),
            };
        }
        if let Some(d) = self.dernier_depot(f.id) {
            match self.etat_accord(f, d, maintenant) {
                "conflit" => {
                    return (
                        "conflit",
                        "Désaccord entre responsables : à résoudre par la direction".into(),
                    )
                }
                "en_attente_second" => {
                    return (
                        "attente_second",
                        "Réponse du second responsable attendue".into(),
                    )
                }
                _ => {}
            }
        }
        // Étape de saisie ouverte et pas encore de dépôt pour elle.
        for n in ["demande_definitive", "demande_provisoire"] {
            if let Some((ouvre, ferme)) = self.etape(f.campagne_id, n) {
                if ouvre <= maintenant && maintenant <= ferme && self.depot(f.id, n).is_none() {
                    return (
                        "attente_famille",
                        format!(
                            "Vœux de la famille attendus avant le {}",
                            ferme.format("%d/%m/%Y")
                        ),
                    );
                }
            }
        }
        if self.dernier_depot(f.id).is_none() {
            return ("attente_famille", "Vœux de la famille attendus".into());
        }
        if self
            .avis
            .iter()
            .any(|a| a.0 == f.id && a.1 == "proposition" && a.7)
        {
            (
                "attente_decision",
                "Décision du chef d'établissement attendue".into(),
            )
        } else {
            (
                "attente_conseil",
                "Avis du conseil de classe attendu".into(),
            )
        }
    }
}

pub(crate) async fn charger_fiche(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    verrou: bool,
) -> Result<Fiche, EntDbError> {
    if verrou {
        sqlx::query("SELECT 1 FROM orn_fiche WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
    }
    let sql = format!("{SQL_FICHE} AND f.id = $2");
    sqlx::query_as(&sql)
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
}

/// Ce que la fiche de dialogue dit du passage d'un élève, pour la montée (lot B10).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Passage {
    /// Une fiche existe mais la décision n'est pas définitive (réponse, appel ou conseil attendus).
    EnAttente,
    Passe,
    Maintien,
    Depart,
}

/// Passage de chaque élève ayant une fiche dans une campagne ouverte, gelée ou close de l'année `annee`.
/// S'il a plusieurs fiches, la plus contraignante l'emporte (attente, puis maintien, puis départ).
pub(crate) async fn passages_de_l_annee(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<std::collections::HashMap<Uuid, Passage>, EntDbError> {
    let sql = format!(
        "{SQL_FICHE} AND c.annee_id = $2 AND c.etat IN ('active', 'gelee', 'close') AND f.retiree_le IS NULL"
    );
    let fiches: Vec<Fiche> = sqlx::query_as(&sql)
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    let faits = Faits::lire(conn, etab, &fiches).await?;
    let natures: Vec<(Uuid, String, bool)> = sqlx::query_as(
        "SELECT id, nature, interne FROM orn_destination WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    // Réformations en appel : la destination de la commission remplace celle de la décision.
    let reformes: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT fiche_id, destination_id FROM orn_appel WHERE etablissement_id = $1 AND fiche_id = ANY($2) \
          AND issue = 'reformation' AND destination_id IS NOT NULL",
    )
    .bind(etab)
    .bind(fiches.iter().map(|f| f.id).collect::<Vec<_>>())
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    // Maintien dans la classe d'origine accordé après appel : l'élève ne monte pas.
    let maintenus: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT fiche_id FROM orn_appel WHERE etablissement_id = $1 AND fiche_id = ANY($2) AND maintien_accorde_le IS NOT NULL",
    )
    .bind(etab)
    .bind(fiches.iter().map(|f| f.id).collect::<Vec<_>>())
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut sortie = std::collections::HashMap::new();
    for f in &fiches {
        let destination = reformes
            .iter()
            .find(|r| r.0 == f.id)
            .map(|r| r.1)
            .or_else(|| faits.decision(f.id).map(|d| d.2));
        let passage = match (faits.statut(f, maintenant).0, destination) {
            ("definitive", Some(d)) => match natures.iter().find(|n| n.0 == d) {
                Some(n) if n.1 == "maintien" => Passage::Maintien,
                Some(n) if !n.2 => Passage::Depart,
                _ => Passage::Passe,
            },
            _ => Passage::EnAttente,
        };
        let passage = if maintenus.iter().any(|m| m.0 == f.id) {
            Passage::Maintien
        } else {
            passage
        };
        let rang = |p: Passage| match p {
            Passage::EnAttente => 3,
            Passage::Maintien => 2,
            Passage::Depart => 1,
            Passage::Passe => 0,
        };
        sortie
            .entry(f.eleve_id)
            .and_modify(|p| {
                if rang(passage) > rang(*p) {
                    *p = passage
                }
            })
            .or_insert(passage);
    }
    Ok(sortie)
}

/// Comptes à qui l'établissement écrit pour cet élève : l'élève majeur, sinon les responsables sollicitables.
async fn destinataires(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    majeur: bool,
) -> Result<Vec<Uuid>, EntDbError> {
    let sql = if majeur {
        "SELECT user_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id IS NOT NULL"
    } else {
        "SELECT DISTINCT user_id FROM ent_eleve_lien_famille_sollicitable WHERE etablissement_id = $1 AND eleve_id = $2 AND autorite_parentale AND user_id IS NOT NULL"
    };
    sqlx::query_scalar(sql)
        .bind(etab)
        .bind(eleve)
        .fetch_all(conn)
        .await
        .map_err(db)
}

async fn profs_principaux(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT pe.user_id FROM ent_mission m
           JOIN ent_agent ag ON ag.etablissement_id = m.etablissement_id AND ag.id = m.agent_id
           JOIN ent_personne pe ON pe.etablissement_id = ag.etablissement_id AND pe.id = ag.personne_id AND pe.user_id IS NOT NULL
           JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'professeur_principal'
           JOIN ent_mission_perimetre p ON p.etablissement_id = m.etablissement_id AND p.mission_id = m.id
           JOIN ent_affectation a ON a.etablissement_id = m.etablissement_id AND a.classe_id = p.cible_id
          WHERE m.etablissement_id = $1 AND m.annule_le IS NULL AND m.du <= ent_aujourdhui_etab($1)
            AND (m.au IS NULL OR m.au >= ent_aujourdhui_etab($1)) AND p.nature = 'classe' AND a.eleve_id = $2
            AND a.date_debut <= ent_aujourdhui_etab($1) AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1))")
        .bind(etab).bind(eleve).fetch_all(conn).await.map_err(db)
}

async fn prevenir(
    conn: &mut PgConnection,
    etab: Uuid,
    kind: &str,
    corps: &str,
    eleve: Uuid,
    objet: Uuid,
    cle: String,
    comptes: &[Uuid],
) -> Result<(), EntDbError> {
    notifier_comptes(
        conn,
        &Avis {
            etablissement_id: etab,
            kind,
            titre: "Fiche de dialogue",
            corps,
            eleve_id: Some(eleve),
            objet_id: objet,
            cle,
        },
        comptes,
    )
    .await?;
    Ok(())
}

async fn evenement(
    conn: &mut PgConnection,
    etab: Uuid,
    nom: &str,
    fiche: &Fiche,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    publier(
        conn,
        etab,
        nom,
        AggregateKind::Orientation,
        fiche.id,
        Some(fiche.eleve_id),
        json!({ "fiche_id": fiche.id, "campagne_id": fiche.campagne_id }),
        Some(acteur),
        Causalite::default(),
    )
    .await?;
    Ok(())
}

/// Recopie les vœux du dernier dépôt dans `ent_voeu_inscription`, que le conseil de classe lit déjà.
async fn recopier_voeux(
    conn: &mut PgConnection,
    etab: Uuid,
    f: &Fiche,
    depot: Uuid,
    acteur: Uuid,
) -> Result<(), EntDbError> {
    let voeux: Vec<(i16, String, String)> = sqlx::query_as(
        "SELECT v.rang, d.code, d.libelle FROM orn_voeu v JOIN orn_destination d ON d.etablissement_id = v.etablissement_id AND d.id = v.destination_id \
          WHERE v.etablissement_id = $1 AND v.depot_id = $2 ORDER BY v.rang")
        .bind(etab).bind(depot).fetch_all(&mut *conn).await.map_err(db)?;
    for (rang, code, libelle) in &voeux {
        let filiere: Uuid = sqlx::query_scalar(
            "INSERT INTO ent_filiere (id, etablissement_id, code, libelle, created_by_user_id) VALUES ($1, $2, $3, $4, $5) \
             ON CONFLICT (etablissement_id, code) DO UPDATE SET libelle = EXCLUDED.libelle RETURNING id")
            .bind(Uuid::new_v4()).bind(etab).bind(format!("orn_{code}")).bind(libelle).bind(acteur).fetch_one(&mut *conn).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_voeu_inscription (id, etablissement_id, eleve_id, filiere_id, rang, annee_scolaire, created_by_user_id) VALUES ($1, $2, $3, $4, $5, $6, $7) \
             ON CONFLICT (etablissement_id, eleve_id, annee_scolaire, rang) DO UPDATE SET filiere_id = EXCLUDED.filiere_id, created_by_user_id = EXCLUDED.created_by_user_id, created_at = now() \
             WHERE NOT EXISTS (SELECT 1 FROM ent_orientation_avis a WHERE a.etablissement_id = ent_voeu_inscription.etablissement_id AND a.voeu_id = ent_voeu_inscription.id)")
            .bind(Uuid::new_v4()).bind(etab).bind(f.eleve_id).bind(filiere).bind(rang).bind(&f.annee_libelle).bind(acteur).execute(&mut *conn).await.map_err(db)?;
    }
    // Les rangs en trop ne s'effacent que s'ils ne portent aucun avis du conseil (la suppression l'emporterait avec eux).
    sqlx::query(
        "DELETE FROM ent_voeu_inscription v USING ent_filiere fi WHERE v.etablissement_id = $1 AND v.eleve_id = $2 AND v.annee_scolaire = $3 AND v.rang > $4 \
           AND fi.etablissement_id = v.etablissement_id AND fi.id = v.filiere_id AND left(fi.code, 4) = 'orn_' \
           AND NOT EXISTS (SELECT 1 FROM ent_orientation_avis a WHERE a.etablissement_id = v.etablissement_id AND a.voeu_id = v.id)")
        .bind(etab).bind(f.eleve_id).bind(&f.annee_libelle).bind(voeux.len() as i16).execute(&mut *conn).await.map_err(db)?;
    Ok(())
}

impl PgEnt {
    // ───────────────────────── Accès ─────────────────────────

    async fn orn_droit(&self, etab: Uuid, acteur: Uuid, role: &str, a: Action) -> bool {
        self.fin_exiger(etab, acteur, role, a).await.is_ok()
    }

    pub(crate) async fn orn_gerer(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::OrientationCampagnesGerer)
            .await
    }

    pub(crate) async fn orn_decideur(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        self.fin_exiger(etab, acteur, role, Action::OrientationDecider)
            .await
    }

    async fn orn_qui(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        f: &Fiche,
    ) -> Result<Qui, EntDbError> {
        match Role::parse(role) {
            Some(Role::Parent) => {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3 AND autorite_parentale)")
                    .bind(etab).bind(acteur).bind(f.eleve_id).fetch_one(&mut *tx).await.map_err(db)?;
                if ok {
                    Ok(Qui::Parent)
                } else {
                    Err(introuvable())
                }
            }
            Some(Role::Eleve) => {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3)")
                    .bind(etab).bind(acteur).bind(f.eleve_id).fetch_one(&mut *tx).await.map_err(db)?;
                if ok {
                    Ok(Qui::Eleve)
                } else {
                    Err(introuvable())
                }
            }
            _ => {
                if self
                    .orn_droit(etab, acteur, role, Action::OrientationCampagnesGerer)
                    .await
                {
                    return Ok(Qui::Gestion);
                }
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                if profs_principaux(&mut tx, etab, f.eleve_id)
                    .await?
                    .contains(&acteur)
                {
                    return Ok(Qui::ProfPrincipal);
                }
                drop(tx);
                if self
                    .orn_droit(etab, acteur, role, Action::OrientationSuivre)
                    .await
                {
                    return Ok(Qui::Suivi);
                }
                Err(EntDbError::Forbidden)
            }
        }
    }

    async fn orn_fiche_pour(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(Fiche, Qui), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = charger_fiche(&mut tx, etab, id, false).await?;
        drop(tx);
        let qui = self.orn_qui(etab, acteur, role, &f).await?;
        Ok((f, qui))
    }

    /// Seul l'élève majeur agit pour lui ; sinon seuls les responsables.
    fn orn_demandeur(f: &Fiche, qui: Qui) -> Result<(), EntDbError> {
        match qui {
            Qui::Parent if !f.majeur => Ok(()),
            Qui::Eleve if f.majeur => Ok(()),
            Qui::Parent => Err(conflit("l'élève est majeur : c'est à lui de répondre")),
            _ => Err(EntDbError::Forbidden),
        }
    }

    // ───────────────────────── Paramétrage d'une campagne ─────────────────────────

    pub async fn orientation_questions_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
    ) -> Result<Vec<QuestionDto>, EntDbError> {
        if !self
            .orn_droit(etab, acteur, role, Action::OrientationSuivre)
            .await
        {
            self.orn_gerer(etab, acteur, role).await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        lire_questions(&mut tx, etab, campagne).await
    }

    pub async fn orientation_question_creer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        q: QuestionSaisieDto,
    ) -> Result<Uuid, EntDbError> {
        self.orn_gerer(etab, acteur, role).await?;
        let libelle = texte_borne(&q.libelle, 160, "libellé de question (1 à 160 caractères)")?;
        if !["option", "langue", "specialite", "texte"].contains(&q.nature.as_str()) {
            return Err(refus("nature de question inconnue"));
        }
        let choix: Vec<String> = q
            .choix
            .iter()
            .map(|c| c.trim().to_string())
            .filter(|c| !c.is_empty())
            .collect();
        if choix.iter().any(|c| c.chars().count() > 120) || choix.len() > 60 {
            return Err(refus("60 choix au plus, 120 caractères chacun"));
        }
        let (min, max) = if q.nature == "texte" {
            (q.min_choix.clamp(0, 1), 1)
        } else {
            (q.min_choix, q.max_choix)
        };
        if min < 0 || max < 1 || min > max || max > 20 {
            return Err(refus("nombre de choix minimum et maximum incohérent"));
        }
        if q.nature != "texte" && choix.len() < usize::try_from(min.max(1)).unwrap_or(1) {
            return Err(refus(
                "proposez au moins autant de choix que le minimum demandé",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        campagne_en_brouillon(&mut tx, etab, campagne).await?;
        if let Some(d) = q.destination_id {
            let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM orn_campagne_destination WHERE etablissement_id = $1 AND campagne_id = $2 AND destination_id = $3)")
                .bind(etab).bind(campagne).bind(d).fetch_one(&mut *tx).await.map_err(db)?;
            if !ok {
                return Err(refus("destination absente de la campagne"));
            }
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO orn_question (id, etablissement_id, campagne_id, destination_id, nature, libelle, min_choix, max_choix, ordre) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, (SELECT coalesce(max(ordre), 0) + 1 FROM orn_question WHERE etablissement_id = $2 AND campagne_id = $3))")
            .bind(id).bind(etab).bind(campagne).bind(q.destination_id).bind(&q.nature).bind(&libelle).bind(min).bind(max).execute(&mut *tx).await.map_err(db)?;
        if q.nature != "texte" {
            for (i, c) in choix.iter().enumerate() {
                sqlx::query("INSERT INTO orn_question_choix (id, etablissement_id, question_id, libelle, ordre) VALUES ($1, $2, $3, $4, $5)")
                    .bind(Uuid::new_v4()).bind(etab).bind(id).bind(c).bind(i as i16).execute(&mut *tx).await.map_err(db)?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn orientation_question_supprimer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        question: Uuid,
    ) -> Result<(), EntDbError> {
        self.orn_gerer(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let campagne: Uuid = sqlx::query_scalar(
            "SELECT campagne_id FROM orn_question WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(question)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        campagne_en_brouillon(&mut tx, etab, campagne).await?;
        sqlx::query("DELETE FROM orn_question WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(question)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }

    pub async fn orientation_campagne_regler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        r: ReglagesCampagneDto,
    ) -> Result<(), EntDbError> {
        self.orn_gerer(etab, acteur, role).await?;
        let proc = texte_borne(
            &r.procedure_appel,
            3000,
            "texte de la procédure d'appel (1 à 3000 caractères)",
        )?;
        if !(0..=60).contains(&r.delai_tacite_jours)
            || !(1..=30).contains(&r.delai_reponse_jours_ouvres)
        {
            return Err(refus(
                "accord tacite : 0 à 60 jours ; réponse à la décision : 1 à 30 jours ouvrés",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE orn_campagne SET delai_tacite_jours = $3, delai_reponse_jours_ouvres = $4, procedure_appel = $5, passkey_exigee = $6, lien_sans_compte = $7, pdf_courriel = $8, version = version + 1, modifie_le = now() \
              WHERE etablissement_id = $1 AND id = $2 AND etat IN ('brouillon', 'active', 'gelee')")
            .bind(etab).bind(campagne).bind(r.delai_tacite_jours).bind(r.delai_reponse_jours_ouvres).bind(proc).bind(r.passkey_exigee).bind(r.lien_sans_compte).bind(r.pdf_courriel).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(conflit("campagne introuvable ou close"));
        }
        tx.commit().await.map_err(db)
    }

    pub async fn orientation_campagne_reglages_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
    ) -> Result<ReglagesCampagneDto, EntDbError> {
        if !self
            .orn_droit(etab, acteur, role, Action::OrientationSuivre)
            .await
        {
            self.orn_gerer(etab, acteur, role).await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: (i16, i16, String, bool, bool, bool) = sqlx::query_as("SELECT delai_tacite_jours, delai_reponse_jours_ouvres, procedure_appel, passkey_exigee, lien_sans_compte, pdf_courriel FROM orn_campagne WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(campagne).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        Ok(ReglagesCampagneDto {
            delai_tacite_jours: r.0,
            delai_reponse_jours_ouvres: r.1,
            procedure_appel: r.2,
            passkey_exigee: r.3,
            lien_sans_compte: r.4,
            pdf_courriel: r.5,
        })
    }

    // ───────────────────────── Génération, envoi, gel, clôture ─────────────────────────

    /// Crée la fiche de chaque élève actif du niveau de la campagne (rejouable : les fiches existantes restent).
    pub async fn orientation_fiches_generer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
    ) -> Result<GenerationDto, EntDbError> {
        self.orn_gerer(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (etat, annee, niveau): (String, Uuid, Uuid) = sqlx::query_as("SELECT etat, annee_id, niveau_id FROM orn_campagne WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab).bind(campagne).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        if etat != "brouillon" && etat != "active" {
            return Err(conflit(
                "les fiches se génèrent avant le gel de la campagne",
            ));
        }
        let eleves: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT e.id FROM ent_eleve e WHERE e.etablissement_id = $1 AND e.status = 'actif' AND (
                EXISTS (SELECT 1 FROM ent_affectation a JOIN ent_classe cl ON cl.etablissement_id = a.etablissement_id AND cl.id = a.classe_id
                         WHERE a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id AND a.annee_id = $2 AND cl.niveau_id = $3
                           AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1)))
                OR EXISTS (SELECT 1 FROM ent_eleve_inscription i WHERE i.etablissement_id = e.etablissement_id AND i.eleve_id = e.id AND i.annee_id = $2 AND i.niveau_id = $3 AND i.date_fin IS NULL))")
            .bind(etab).bind(annee).bind(niveau).fetch_all(&mut *tx).await.map_err(db)?;
        let mut creees = 0i64;
        for e in &eleves {
            creees += sqlx::query("INSERT INTO orn_fiche (id, etablissement_id, campagne_id, eleve_id) VALUES ($1, $2, $3, $4) ON CONFLICT (etablissement_id, campagne_id, eleve_id) DO NOTHING")
                .bind(Uuid::new_v4()).bind(etab).bind(campagne).bind(e).execute(&mut *tx).await.map_err(db)?.rows_affected() as i64;
        }
        publier(
            &mut tx,
            etab,
            types::ORIENTATION_FICHES_GENEREES,
            AggregateKind::Orientation,
            campagne,
            None,
            json!({ "campagne_id": campagne, "nombre": creees }),
            Some(acteur),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(GenerationDto {
            creees,
            deja: eleves.len() as i64 - creees,
        })
    }

    /// Ajoute un élève oublié (ou rétablit une fiche retirée).
    pub async fn orientation_fiche_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        eleve: Uuid,
    ) -> Result<Uuid, EntDbError> {
        self.orn_gerer(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM orn_campagne WHERE etablissement_id = $1 AND id = $2 AND etat IN ('brouillon', 'active', 'gelee')) \
              AND EXISTS (SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $3)")
            .bind(etab).bind(campagne).bind(eleve).fetch_one(&mut *tx).await.map_err(db)?;
        if !ok {
            return Err(introuvable());
        }
        let id: Uuid = sqlx::query_scalar("INSERT INTO orn_fiche (id, etablissement_id, campagne_id, eleve_id) VALUES ($1, $2, $3, $4) \
              ON CONFLICT (etablissement_id, campagne_id, eleve_id) DO UPDATE SET retiree_le = NULL, retiree_motif = NULL, modifie_le = now() RETURNING id")
            .bind(Uuid::new_v4()).bind(etab).bind(campagne).bind(eleve).fetch_one(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn orientation_fiche_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        fiche: Uuid,
        motif: String,
    ) -> Result<(), EntDbError> {
        self.orn_gerer(etab, acteur, role).await?;
        let motif = texte_borne(&motif, 500, "motif du retrait obligatoire")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE orn_fiche SET retiree_le = now(), retiree_motif = $3, modifie_le = now() WHERE etablissement_id = $1 AND id = $2 AND retiree_le IS NULL")
            .bind(etab).bind(fiche).bind(motif).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        // La fiche retirée coupe ses liens pour de bon, même si l'élève est réinscrit ensuite.
        sqlx::query("UPDATE orn_lien SET annule_le = now() WHERE etablissement_id = $1 AND fiche_id = $2 AND annule_le IS NULL")
            .bind(etab).bind(fiche).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Prévient les familles (ou les élèves majeurs) des fiches en attente ; `tous` écrit aussi à celles déjà remplies.
    /// Rejouable dans la journée sans doublon.
    pub async fn orientation_envoyer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        fiches: Option<Vec<Uuid>>,
        tous: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<EnvoiDto, EntDbError> {
        self.orn_gerer(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: String = sqlx::query_scalar(
            "SELECT etat FROM orn_campagne WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if etat != "active" && etat != "gelee" {
            return Err(conflit("activez la campagne avant d'écrire aux familles"));
        }
        let liste = fiches_de(&mut tx, etab, campagne).await?;
        let faits = Faits::lire(&mut tx, etab, &liste).await?;
        let mut r = EnvoiDto {
            envoyes: 0,
            sans_destinataire: Vec::new(),
            liens: 0,
        };
        let mut a_lier: Vec<Uuid> = Vec::new();
        let mut sans_compte: Vec<(Uuid, String)> = Vec::new();
        for f in liste
            .iter()
            .filter(|f| fiches.as_ref().is_none_or(|l| l.contains(&f.id)))
        {
            let statut = faits.statut(f, maintenant).0;
            if statut == "retiree" || statut == "definitive" {
                continue;
            }
            if !tous
                && !matches!(
                    statut,
                    "attente_famille" | "attente_second" | "attente_reponse" | "a_notifier"
                )
            {
                continue;
            }
            let comptes = destinataires(&mut tx, etab, f.eleve_id, f.majeur).await?;
            a_lier.push(f.id);
            if comptes.is_empty() {
                sans_compte.push((f.id, format!("{} {}", f.eleve_nom, f.eleve_prenom)));
                continue;
            }
            prevenir(
                &mut tx,
                etab,
                "orientation.fiche_attendue",
                "Une fiche de dialogue attend votre réponse.",
                f.eleve_id,
                f.id,
                format!("orn-envoi:{}:{}", f.id, maintenant.date_naive()),
                &comptes,
            )
            .await?;
            r.envoyes += 1;
        }
        publier(
            &mut tx,
            etab,
            types::ORIENTATION_RELANCE,
            AggregateKind::Orientation,
            campagne,
            None,
            json!({ "campagne_id": campagne, "nombre": r.envoyes }),
            Some(acteur),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        let lies = self
            .orn_liens_apres_geste(etab, &a_lier, acteur, maintenant)
            .await;
        r.liens = lies.len() as i64;
        r.sans_destinataire = sans_compte
            .into_iter()
            .filter(|(id, _)| !lies.contains(id))
            .map(|(_, nom)| nom)
            .collect();
        Ok(r)
    }

    /// Gèle (les familles ne saisissent plus), dégèle ou clôt la campagne. Le gel refuse les désaccords non résolus.
    pub async fn orientation_campagne_passer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        vers: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.orn_decideur(etab, acteur, role).await?;
        let (de, nouvel) = match vers {
            "geler" => ("active", "gelee"),
            "degeler" => ("gelee", "active"),
            "clore" => ("gelee", "close"),
            _ => return Err(refus("geste inconnu")),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: String = sqlx::query_scalar(
            "SELECT etat FROM orn_campagne WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if etat != de {
            return Err(conflit(
                "la campagne n'est pas dans le bon état pour ce geste",
            ));
        }
        if vers == "geler" {
            let liste = fiches_de(&mut tx, etab, campagne).await?;
            let faits = Faits::lire(&mut tx, etab, &liste).await?;
            let bloquees = liste
                .iter()
                .filter(|f| faits.statut(f, maintenant).0 == "conflit")
                .count();
            if bloquees > 0 {
                return Err(conflit(
                    "des désaccords entre responsables sont à résoudre avant le gel",
                ));
            }
        }
        sqlx::query("UPDATE orn_campagne SET etat = $3, version = version + 1, modifie_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(campagne).bind(nouvel).bind(maintenant).execute(&mut *tx).await.map_err(db)?;
        publier(
            &mut tx,
            etab,
            types::ORIENTATION_CAMPAGNE_ETAT,
            AggregateKind::Orientation,
            campagne,
            None,
            json!({ "campagne_id": campagne, "etat": nouvel }),
            Some(acteur),
            Causalite::default(),
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Le tableau de la campagne. La gestion et le suivi voient tout ; un professeur principal, ses élèves.
    pub async fn orientation_tableau_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<FicheLigneDto>, EntDbError> {
        if matches!(Role::parse(role), Some(Role::Parent | Role::Eleve) | None) {
            return Err(EntDbError::Forbidden);
        }
        let tout = self
            .orn_droit(etab, acteur, role, Action::OrientationCampagnesGerer)
            .await
            || self
                .orn_droit(etab, acteur, role, Action::OrientationSuivre)
                .await;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut liste = fiches_de(&mut tx, etab, campagne).await?;
        if !tout {
            let mut miens = Vec::new();
            for f in liste {
                if profs_principaux(&mut tx, etab, f.eleve_id)
                    .await?
                    .contains(&acteur)
                {
                    miens.push(f);
                }
            }
            if miens.is_empty() {
                return Err(EntDbError::Forbidden);
            }
            liste = miens;
        }
        let faits = Faits::lire(&mut tx, etab, &liste).await?;
        let premiers: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT v.depot_id, d.libelle FROM orn_voeu v JOIN orn_destination d ON d.etablissement_id = v.etablissement_id AND d.id = v.destination_id \
              WHERE v.etablissement_id = $1 AND v.depot_id = ANY($2) AND v.rang = 1")
            .bind(etab).bind(faits.depots.iter().map(|d| d.id).collect::<Vec<_>>()).fetch_all(&mut *tx).await.map_err(db)?;
        Ok(liste
            .iter()
            .map(|f| {
                let (statut, prochaine) = faits.statut(f, maintenant);
                FicheLigneDto {
                    id: f.id,
                    eleve_id: f.eleve_id,
                    eleve_nom: format!("{} {}", f.eleve_nom, f.eleve_prenom),
                    classe: f.classe.clone(),
                    statut: statut.into(),
                    prochaine_action: prochaine,
                    voeu: faits
                        .dernier_depot(f.id)
                        .and_then(|d| premiers.iter().find(|p| p.0 == d.id))
                        .map(|p| p.1.clone()),
                }
            })
            .collect())
    }

    // ───────────────────────── La fiche ─────────────────────────

    /// Les fiches de la famille ou de l'élève connecté (campagnes non en brouillon).
    pub async fn orientation_mes_fiches_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<MaFicheDto>, EntDbError> {
        let filtre = match Role::parse(role) {
            Some(Role::Parent) => "f.eleve_id IN (SELECT eleve_id FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND user_id = $2 AND autorite_parentale)",
            Some(Role::Eleve) => "f.eleve_id IN (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2)",
            // Personnel : les élèves dont il est professeur principal, pour préparer l'avis du conseil.
            Some(_) => "f.eleve_id IN (SELECT a.eleve_id FROM ent_mission m \
                JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'professeur_principal' \
                JOIN ent_mission_perimetre p ON p.etablissement_id = m.etablissement_id AND p.mission_id = m.id AND p.nature = 'classe' \
                JOIN ent_affectation a ON a.etablissement_id = m.etablissement_id AND a.classe_id = p.cible_id \
               WHERE m.etablissement_id = $1 AND m.agent_id IN (SELECT ag.id FROM ent_agent ag JOIN ent_personne pe ON pe.etablissement_id = ag.etablissement_id AND pe.id = ag.personne_id WHERE ag.etablissement_id = $1 AND pe.user_id = $2) AND m.annule_le IS NULL AND m.du <= ent_aujourdhui_etab($1) \
                 AND (m.au IS NULL OR m.au >= ent_aujourdhui_etab($1)) AND a.date_debut <= ent_aujourdhui_etab($1) \
                 AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1)))",
            None => return Err(EntDbError::Forbidden),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = format!("{SQL_FICHE} AND {filtre} AND c.etat IN ('active', 'gelee', 'close') AND f.retiree_le IS NULL ORDER BY c.cree_le DESC, e.prenom");
        let liste: Vec<Fiche> = sqlx::query_as(&sql)
            .bind(etab)
            .bind(acteur)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let faits = Faits::lire(&mut tx, etab, &liste).await?;
        let parent = Role::parse(role) == Some(Role::Parent);
        let personnel = !matches!(Role::parse(role), Some(Role::Parent | Role::Eleve));
        Ok(liste
            .iter()
            .map(|f| {
                let (statut, prochaine) = faits.statut(f, maintenant);
                let demandeur = if parent { !f.majeur } else { f.majeur };
                let a_confirmer = faits.dernier_depot(f.id).is_some_and(|d| {
                    d.depose_par != acteur
                        && faits.etat_accord(f, d, maintenant) == "en_attente_second"
                        && !faits
                            .confirmations
                            .iter()
                            .any(|c| c.0 == d.id && c.1 == acteur)
                });
                let a_faire = f.campagne_etat != "close"
                    && demandeur
                    && (statut == "attente_famille"
                        || statut == "attente_reponse"
                        || statut == "a_notifier"
                        || (statut == "attente_second" && a_confirmer));
                let a_faire = if personnel {
                    f.campagne_etat != "close" && statut == "attente_conseil"
                } else {
                    a_faire
                };
                let eleve_prenom = if personnel {
                    format!("{} {}", f.eleve_prenom, f.eleve_nom)
                } else {
                    f.eleve_prenom.clone()
                };
                MaFicheDto {
                    id: f.id,
                    eleve_id: f.eleve_id,
                    eleve_prenom,
                    campagne: f.campagne.clone(),
                    statut: statut.into(),
                    prochaine_action: prochaine,
                    a_faire,
                }
            })
            .collect())
    }

    pub async fn orientation_dialogue_fiche_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<FicheDto, EntDbError> {
        let (f, qui) = self.orn_fiche_pour(etab, acteur, role, id).await?;
        let famille = matches!(qui, Qui::Parent | Qui::Eleve);
        if famille && (f.campagne_etat == "brouillon" || f.retiree_le.is_some()) {
            return Err(introuvable());
        }
        let decideur = !famille
            && self
                .orn_droit(etab, acteur, role, Action::OrientationDecider)
                .await;
        if famille && Self::orn_demandeur(&f, qui).is_ok() {
            self.orn_tracer_ouverture(etab, &f, acteur, maintenant)
                .await?;
        }
        self.orn_vue(etab, f, qui, decideur, acteur, maintenant)
            .await
    }

    /// La fiche telle que `qui` la voit ; le contrôle d'accès est fait par l'appelant.
    pub(crate) async fn orn_vue(
        &self,
        etab: Uuid,
        f: Fiche,
        qui: Qui,
        decideur: bool,
        acteur: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<FicheDto, EntDbError> {
        let famille = matches!(qui, Qui::Parent | Qui::Eleve);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let faits = Faits::lire(&mut tx, etab, std::slice::from_ref(&f)).await?;
        let (statut, prochaine_action) = faits.statut(&f, maintenant);
        let destinations: Vec<(Uuid, String, String, String, bool, Option<Uuid>, i16)> = sqlx::query_as(
            "SELECT d.id, d.code, d.libelle, d.nature, d.interne, d.niveau_cible_id, d.ordre FROM orn_campagne_destination cd \
               JOIN orn_destination d ON d.etablissement_id = cd.etablissement_id AND d.id = cd.destination_id \
              WHERE cd.etablissement_id = $1 AND cd.campagne_id = $2 ORDER BY cd.par_defaut DESC, d.ordre, d.libelle")
            .bind(etab).bind(f.campagne_id).fetch_all(&mut *tx).await.map_err(db)?;
        let questions = lire_questions(&mut tx, etab, f.campagne_id).await?;
        let mut depots = Vec::new();
        for d in &faits.depots {
            depots.push(DepotDto {
                id: d.id,
                etape: d.etape.clone(),
                signataire: d.signataire.clone(),
                papier: d.papier,
                depose_le: d.depose_le,
                // Le commentaire libre d'un responsable n'est lu que par lui et par le personnel (R-B20).
                commentaire: d
                    .commentaire
                    .clone()
                    .filter(|_| !famille || d.depose_par == acteur),
                voeux: lire_voeux(&mut tx, etab, d.id).await?,
                etat_accord: faits.etat_accord(&f, d, maintenant).into(),
                // Le motif d'un désaccord n'est lu que par son auteur et par le personnel ; les autres savent qu'il existe.
                contradictions: faits
                    .confirmations
                    .iter()
                    .filter(|c| c.0 == d.id && c.2 == "contradiction")
                    .map(|c| (c.1, c.3.clone()))
                    .chain(faits.desaccords_maintenus(d))
                    // Le motif reste entre son auteur et l'établissement.
                    .filter(|(auteur, _)| !famille || *auteur == acteur)
                    .filter_map(|(_, motif)| motif)
                    .collect(),
                resolution: d.resolution.clone(),
            });
        }
        let avis = faits
            .avis
            .iter()
            .filter(|a| a.7 || !famille)
            .map(|a| AvisDto {
                moment: a.1.clone(),
                destination_id: a.2,
                destination: a.3.clone(),
                avis: a.4.clone(),
                options: a.5.clone(),
                motif: a.6.clone(),
                publie: a.7,
            })
            .collect();
        let mut titulaires = Vec::new();
        if let (false, Some(d)) = (famille, faits.decision(f.id)) {
            let qui_repond: Vec<(Uuid, String, bool)> = sqlx::query_as(
                "SELECT DISTINCT coalesce(l.user_id, l.personne_id), btrim(concat_ws(' ', p.prenom, p.nom)), l.user_id IS NOT NULL
                   FROM ent_eleve_lien_famille l JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
                  WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.autorite_parentale ORDER BY 2")
                .bind(etab).bind(f.eleve_id).fetch_all(&mut *tx).await.map_err(db)?;
            for (id, nom, a_un_compte) in qui_repond.into_iter().filter(|_| !f.majeur) {
                let n = faits.notification_de(d.1, id);
                titulaires.push(TitulaireDecisionDto {
                    id,
                    nom,
                    a_un_compte,
                    notifie_le: n.map(|n| n.3),
                    mode: n.map(|n| n.2.clone()),
                    date_limite: n.map(|n| n.4),
                    reponse: faits.reponse_de(d.1, id).map(|r| {
                        if r.4 {
                            "accepte".into()
                        } else {
                            r.2.clone()
                        }
                    }),
                });
            }
        }
        let signature: Option<String> = sqlx::query_scalar(
            "SELECT signature_mention FROM orn_decision WHERE etablissement_id = $1 AND fiche_id = $2 AND remplacee_le IS NULL",
        )
        .bind(etab)
        .bind(f.id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .flatten();
        let decision = faits.decision(f.id).map(|d| {
            let ma = famille
                .then(|| faits.reponse_de(d.1, acteur))
                .flatten()
                .map(|r| {
                    if r.4 {
                        "accepte".to_string()
                    } else {
                        r.2.clone()
                    }
                });
            let ma_limite = faits.notification_de(d.1, acteur).map(|n| n.4);
            DecisionDto {
                signature: signature.clone(),
                id: d.1,
                destination_id: d.2,
                destination: d.3.clone(),
                conforme: d.4,
                motivation: d.5.clone(),
                motif_avenant: d.6.clone(),
                decide_le: d.7,
                limite_reponse: ma_limite.unwrap_or(d.8),
                reponse: faits.issue(&f, d.1).map(str::to_string),
                reponse_motif: faits
                    .reponses
                    .iter()
                    .find(|r| r.0 == d.1 && (!famille || r.1 == acteur))
                    .and_then(|r| r.3.clone()),
                ma_limite,
                ma_reponse: ma,
                titulaires: std::mem::take(&mut titulaires),
            }
        });
        let appel = lire_appel(&mut tx, etab, f.id, famille.then_some(acteur)).await?;
        let entretiens = if famille {
            Vec::new()
        } else {
            let l: Vec<(NaiveDate, String, String)> = sqlx::query_as("SELECT tenu_le, participants, compte_rendu FROM orn_entretien WHERE etablissement_id = $1 AND fiche_id = $2 ORDER BY tenu_le")
                .bind(etab).bind(f.id).fetch_all(&mut *tx).await.map_err(db)?;
            l.into_iter()
                .map(|x| EntretienSaisieDto {
                    tenu_le: x.0,
                    participants: x.1,
                    compte_rendu: x.2,
                })
                .collect()
        };

        let eligible_maintien = palier_maintien(&mut tx, etab, f.campagne_id).await?;
        // Ce que l'acteur peut faire maintenant.
        let demandeur = Self::orn_demandeur(&f, qui).is_ok();
        let ouverte = f.campagne_etat == "active" && f.retiree_le.is_none();
        let vivante =
            matches!(f.campagne_etat.as_str(), "active" | "gelee") && f.retiree_le.is_none();
        let deposer =
            if ouverte && faits.decision(f.id).is_none() && (demandeur || qui == Qui::Gestion) {
                etape_de_saisie(&faits, f.campagne_id, maintenant)
            } else {
                None
            };
        let dernier = faits.dernier_depot(f.id);
        let actions = ActionsFicheDto {
            deposer,
            confirmer: vivante
                && qui == Qui::Parent
                && demandeur
                && faits.decision(f.id).is_none()
                && dernier.is_some_and(|d| {
                    d.depose_par != acteur
                        && d.resolution.is_none()
                        && !faits
                            .confirmations
                            .iter()
                            .any(|c| c.0 == d.id && c.1 == acteur)
                }),
            avis_eleve: ouverte && qui == Qui::Eleve && faits.decision(f.id).is_none(),
            repondre_decision: vivante
                && demandeur
                && appel.as_ref().is_none_or(|a| a.etat == "ouvert")
                && decision.as_ref().is_some_and(|d| {
                    d.ma_reponse.is_none()
                        && d.reponse.as_deref() != Some("constatee")
                        && faits
                            .notification_de(d.id, acteur)
                            .is_none_or(|n| maintenant < n.5)
                }),
            retirer_appel: vivante
                && demandeur
                && appel.as_ref().is_some_and(|a| a.etat == "ouvert")
                && decision
                    .as_ref()
                    .is_some_and(|d| d.ma_reponse.as_deref() == Some("refuse")),
            demander_maintien: vivante
                && demandeur
                && eligible_maintien
                && appel.as_ref().is_some_and(|a| {
                    a.issue.as_deref() == Some("maintien_decision")
                        && a.maintien_demande_le.is_none()
                }),
            preuve_passkey: demandeur && f.passkey_exigee,
            constater: vivante
                && decideur
                && appel.is_none()
                && faits.decision(f.id).is_some_and(|d| {
                    faits.issue(&f, d.1).is_none() && faits.delais_passes(d.1, maintenant)
                }),
            preparer_avis: vivante && matches!(qui, Qui::Gestion | Qui::ProfPrincipal),
            publier_avis: vivante && decideur,
            // Un appel ouvert ou jugé fige la décision : le serveur la refuserait.
            decider: vivante && decideur && !faits.appels.iter().any(|a| a.0 == f.id),
            resoudre_conflit: vivante
                && decideur
                && dernier.is_some_and(|d| {
                    faits.etat_accord(&f, d, maintenant) == "conflit"
                        || faits.etat_accord(&f, d, maintenant) == "en_attente_second"
                }),
            gerer: qui == Qui::Gestion,
            // `decider` est faux dès qu'un appel existe : conduire et juger l'appel ont leurs propres droits.
            conduire_appel: vivante && qui == Qui::Gestion && appel.is_some(),
            juger_appel: vivante && decideur && appel.is_some(),
        };
        let etapes = faits
            .etapes
            .iter()
            .filter(|e| e.0 == f.campagne_id)
            .map(|e| EtapeDto {
                id: e.1,
                nature: e.2.clone(),
                ordre: e.3,
                ouvre_le: e.4,
                ferme_le: e.5,
            })
            .collect();
        // La famille ne découvre le dossier de redoublement qu'avec la décision : une préparation n'annonce rien.
        let redoublement: Option<(String, bool)> = sqlx::query_as("SELECT accompagnement, document_id IS NOT NULL FROM orn_redoublement WHERE etablissement_id = $1 AND fiche_id = $2 \
              AND (NOT $3 OR EXISTS (SELECT 1 FROM orn_decision x JOIN orn_destination d ON d.etablissement_id = x.etablissement_id AND d.id = x.destination_id \
                   WHERE x.etablissement_id = $1 AND x.fiche_id = $2 AND x.remplacee_le IS NULL AND d.nature = 'maintien'))")
            .bind(etab).bind(f.id).bind(famille).fetch_optional(&mut *tx).await.map_err(db)?;
        Ok(FicheDto {
            id: f.id,
            campagne_id: f.campagne_id,
            campagne: f.campagne.clone(),
            campagne_etat: f.campagne_etat.clone(),
            eleve_id: f.eleve_id,
            eleve_nom: format!("{} {}", f.eleve_prenom, f.eleve_nom),
            classe: f.classe.clone(),
            statut: statut.into(),
            prochaine_action,
            etapes,
            destinations: destinations
                .into_iter()
                .map(|d| DestinationDto {
                    id: d.0,
                    code: d.1,
                    libelle: d.2,
                    nature: d.3,
                    interne: d.4,
                    niveau_cible_id: d.5,
                    ordre: d.6,
                    archivee: false,
                })
                .collect(),
            questions,
            depots,
            avis,
            avis_eleve: f.avis_eleve.clone(),
            decision,
            appel,
            entretiens,
            procedure_appel: f.procedure_appel.clone(),
            actions,
            accord_dasen: redoublement.as_ref().is_some_and(|r| r.1),
            accompagnement: redoublement.map(|r| r.0),
        })
    }

    // ───────────────────────── La famille ─────────────────────────

    /// Dépose et signe les vœux (nouvelle version), ou les saisit d'après un formulaire papier (gestion).
    pub async fn orientation_deposer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        s: DepotSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        let (f, qui) = self.orn_fiche_pour(etab, acteur, role, id).await?;
        let papier = qui == Qui::Gestion;
        if !papier {
            Self::orn_demandeur(&f, qui)?;
        }
        if s.etape != "demande_provisoire" && s.etape != "demande_definitive" {
            return Err(refus("étape de saisie inconnue"));
        }
        // En ligne, la signature est l'identité du compte ; sur papier, le nom porté sur le formulaire signé.
        let signataire = if papier {
            texte_borne(&s.signature, 120, "indiquez le nom du signataire")?
        } else {
            self.orn_identite(etab, &f, qui, acteur).await?
        };
        let commentaire = optionnel(
            &s.commentaire,
            2000,
            "commentaire de 2000 caractères au plus",
        )?;
        if s.voeux.is_empty() || s.voeux.len() > 5 {
            return Err(refus("de 1 à 5 vœux"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = charger_fiche(&mut tx, etab, f.id, true).await?;
        if f.campagne_etat != "active" || f.retiree_le.is_some() {
            return Err(conflit("la campagne n'est pas ouverte à la saisie"));
        }
        let faits = Faits::lire(&mut tx, etab, std::slice::from_ref(&f)).await?;
        if faits.decision(f.id).is_some() {
            return Err(conflit(
                "la décision est rendue : les vœux ne changent plus",
            ));
        }
        if !papier && faits.tranches.iter().any(|x| x.0 == f.id && x.1 == s.etape) {
            return Err(conflit(
                "la direction a tranché un désaccord sur ces vœux : voyez l'établissement",
            ));
        }
        if papier && !s.remplace_en_ligne && faits.depot(f.id, &s.etape).is_some_and(|d| !d.papier)
        {
            return Err(conflit(
                "des vœux ont été déposés en ligne : confirmez leur remplacement",
            ));
        }
        let remplace = faits
            .depot(f.id, &s.etape)
            .filter(|d| papier && !d.papier)
            .map(|d| d.depose_par);
        // La saisie papier peut rattraper une étape passée ; une famille, seulement l'étape ouverte.
        if faits
            .etape(f.campagne_id, &s.etape)
            .is_none_or(|(o, c)| maintenant < o || (!papier && maintenant > c))
        {
            return Err(conflit("cette étape n'est pas ouverte"));
        }
        let questions = lire_questions(&mut tx, etab, f.campagne_id).await?;
        let destinations: Vec<Uuid> = sqlx::query_scalar("SELECT destination_id FROM orn_campagne_destination WHERE etablissement_id = $1 AND campagne_id = $2")
            .bind(etab).bind(f.campagne_id).fetch_all(&mut *tx).await.map_err(db)?;
        let mut vues = std::collections::HashSet::new();
        for v in &s.voeux {
            if !destinations.contains(&v.destination_id) {
                return Err(refus("destination non proposée dans cette campagne"));
            }
            if !vues.insert(v.destination_id) {
                return Err(refus("une destination ne se demande qu'une fois"));
            }
            controler_reponses(&questions, v)?;
        }
        let piece = if papier {
            let p = s
                .piece
                .as_deref()
                .ok_or_else(|| refus("joignez le formulaire signé (PDF)"))?;
            Some(
                self.orn_ranger_piece(
                    &mut tx,
                    etab,
                    f.eleve_id,
                    &format!("Fiche de dialogue signée - {}", f.campagne),
                    &octets_pdf(p)?,
                    acteur,
                )
                .await?,
            )
        } else {
            None
        };
        sqlx::query("UPDATE orn_depot SET remplace_le = $4 WHERE etablissement_id = $1 AND fiche_id = $2 AND etape = $3 AND remplace_le IS NULL")
            .bind(etab).bind(f.id).bind(&s.etape).bind(maintenant).execute(&mut *tx).await.map_err(db)?;
        let depot = Uuid::new_v4();
        sqlx::query("INSERT INTO orn_depot (id, etablissement_id, fiche_id, etape, depose_par, signataire, papier, commentaire, empreinte, depose_le) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)")
            .bind(depot).bind(etab).bind(f.id).bind(&s.etape).bind(acteur).bind(&signataire).bind(papier).bind(&commentaire).bind("").bind(maintenant)
            .execute(&mut *tx).await.map_err(db)?;
        for (i, v) in s.voeux.iter().enumerate() {
            let vid = Uuid::new_v4();
            let souhaite = optionnel(
                &v.etablissement_souhaite,
                200,
                "nom d'établissement de 200 caractères au plus",
            )?;
            sqlx::query("INSERT INTO orn_voeu (id, etablissement_id, depot_id, rang, destination_id, etablissement_souhaite) VALUES ($1,$2,$3,$4,$5,$6)")
                .bind(vid).bind(etab).bind(depot).bind(i as i16 + 1).bind(v.destination_id).bind(souhaite).execute(&mut *tx).await.map_err(db)?;
            for r in &v.reponses {
                let texte = optionnel(&r.texte, 1000, "réponse de 1000 caractères au plus")?;
                for c in &r.choix {
                    inserer_reponse(&mut tx, etab, vid, r.question_id, Some(*c), None).await?;
                }
                if let Some(t) = texte {
                    inserer_reponse(&mut tx, etab, vid, r.question_id, None, Some(t)).await?;
                }
            }
        }
        // L'empreinte se recalcule à partir de ce qui est conservé.
        sqlx::query(&format!(
            "UPDATE orn_depot d SET document_id = $3, empreinte = encode(sha256(convert_to({SQL_SOURCE_EMPREINTE}, 'UTF8')), 'hex') \
              WHERE d.etablissement_id = $1 AND d.id = $2"
        ))
        .bind(etab)
        .bind(depot)
        .bind(piece)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        recopier_voeux(&mut tx, etab, &f, depot, acteur).await?;
        if let Some(premier) = remplace {
            prevenir(&mut tx, etab, "orientation.a_confirmer", "Vos vœux déposés en ligne ont été remplacés d'après un formulaire papier signé. Vérifiez la fiche.", f.eleve_id, f.id, format!("orn-remplace:{depot}"), &[premier]).await?;
        }
        // Accusé au déposant ; information tracée des autres responsables (condition de l'accord tacite).
        if !papier {
            prevenir(
                &mut tx,
                etab,
                "orientation.accuse_depot",
                "Vos vœux sont enregistrés. Vous les retrouvez dans la fiche de dialogue.",
                f.eleve_id,
                f.id,
                format!("orn-accuse:{depot}"),
                &[acteur],
            )
            .await?;
        }
        if !f.majeur {
            let comptes: Vec<Uuid> = destinataires(&mut tx, etab, f.eleve_id, false)
                .await?
                .into_iter()
                .filter(|u| *u != acteur || papier)
                .collect();
            prevenir(&mut tx, etab, "orientation.a_confirmer", "Des vœux ont été déposés sur la fiche de dialogue : confirmez-les ou signalez votre désaccord.", f.eleve_id, f.id, format!("orn-confirmer:{depot}"), &comptes).await?;
        }
        evenement(
            &mut tx,
            etab,
            types::ORIENTATION_DEMANDE_DEPOSEE,
            &f,
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        // Les responsables sans compte reçoivent un lien pour lire la fiche.
        self.orn_liens_apres_geste(etab, &[f.id], acteur, maintenant)
            .await;
        Ok(depot)
    }

    /// Le second responsable confirme, ou signale son désaccord (avec motif).
    pub async fn orientation_confirmer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        accord: bool,
        motif: Option<String>,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (f, qui) = self.orn_fiche_pour(etab, acteur, role, id).await?;
        Self::orn_demandeur(&f, qui)?;
        if qui != Qui::Parent {
            return Err(EntDbError::Forbidden);
        }
        let motif = optionnel(&motif, 1000, "motif de 1000 caractères au plus")?;
        if !accord && motif.is_none() {
            return Err(refus("dites pourquoi vous n'êtes pas d'accord"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = charger_fiche(&mut tx, etab, f.id, true).await?;
        // Le gel arrête la saisie des vœux, pas la réponse du second responsable : son délai court encore.
        if !matches!(f.campagne_etat.as_str(), "active" | "gelee") || f.retiree_le.is_some() {
            return Err(conflit("la campagne n'est pas ouverte"));
        }
        let faits = Faits::lire(&mut tx, etab, std::slice::from_ref(&f)).await?;
        let d = faits
            .dernier_depot(f.id)
            .ok_or_else(|| conflit("aucun vœu à confirmer"))?;
        if faits.decision(f.id).is_some() || d.resolution.is_some() {
            return Err(conflit("ce dépôt ne se confirme plus"));
        }
        if d.depose_par == acteur {
            return Err(refus("la confirmation vient de l'autre responsable"));
        }
        let n = sqlx::query("INSERT INTO orn_confirmation (id, etablissement_id, depot_id, user_id, sens, motif, le) VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT (etablissement_id, depot_id, user_id) DO NOTHING")
            .bind(Uuid::new_v4()).bind(etab).bind(d.id).bind(acteur).bind(if accord { "accord" } else { "contradiction" }).bind(&motif).bind(maintenant)
            .execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(conflit("vous avez déjà répondu sur ce dépôt"));
        }
        if !accord {
            let mut equipe = profs_principaux(&mut tx, etab, f.eleve_id).await?;
            equipe.extend(
                self.porteurs_du_droit_conn(&mut tx, etab, Action::OrientationDecider)
                    .await?,
            );
            prevenir(
                &mut tx,
                etab,
                "orientation.conflit",
                "Un désaccord entre responsables est signalé sur une fiche de dialogue.",
                f.eleve_id,
                f.id,
                format!("orn-conflit:{}", d.id),
                &equipe,
            )
            .await?;
            let parents = destinataires(&mut tx, etab, f.eleve_id, false).await?;
            prevenir(&mut tx, etab, "orientation.conflit_famille", "Un désaccord est enregistré sur la fiche de dialogue. La direction va prendre contact avec vous.", f.eleve_id, f.id, format!("orn-conflit-f:{}", d.id), &parents).await?;
        }
        evenement(
            &mut tx,
            etab,
            if accord {
                types::ORIENTATION_DEMANDE_CONFIRMEE
            } else {
                types::ORIENTATION_CONFLIT
            },
            &f,
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// La direction tranche un désaccord, ou constate qu'un responsable ne peut être joint.
    pub async fn orientation_resoudre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        resolution: &str,
        motif: String,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.orn_decideur(etab, acteur, role).await?;
        if resolution != "maintien_famille" && resolution != "avis_conseil" {
            return Err(refus("résolution inconnue"));
        }
        let motif = texte_borne(&motif, 1000, "motivez la résolution")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = charger_fiche(&mut tx, etab, id, true).await?;
        if !matches!(f.campagne_etat.as_str(), "active" | "gelee") {
            return Err(conflit("la campagne est close"));
        }
        let faits = Faits::lire(&mut tx, etab, std::slice::from_ref(&f)).await?;
        let d = faits
            .dernier_depot(f.id)
            .ok_or_else(|| conflit("aucun vœu à résoudre"))?;
        if !matches!(
            faits.etat_accord(&f, d, maintenant),
            "conflit" | "en_attente_second"
        ) {
            return Err(conflit("aucun désaccord à résoudre"));
        }
        sqlx::query("UPDATE orn_depot SET resolution = $3, resolution_motif = $4, resolu_par = $5, resolu_le = $6 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(d.id).bind(resolution).bind(motif).bind(acteur).bind(maintenant).execute(&mut *tx).await.map_err(db)?;
        let parents = destinataires(&mut tx, etab, f.eleve_id, f.majeur).await?;
        prevenir(
            &mut tx,
            etab,
            "orientation.conflit_resolu",
            "La direction a répondu au désaccord sur la fiche de dialogue.",
            f.eleve_id,
            f.id,
            format!("orn-resolu:{}", d.id),
            &parents,
        )
        .await?;
        evenement(&mut tx, etab, types::ORIENTATION_CONFLIT_RESOLU, &f, acteur).await?;
        tx.commit().await.map_err(db)
    }

    /// L'avis de l'élève (« ce que je souhaite »), recueilli avant la décision (D. 331-32).
    pub async fn orientation_dialogue_avis_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        texte: String,
    ) -> Result<(), EntDbError> {
        let (f, qui) = self.orn_fiche_pour(etab, acteur, role, id).await?;
        if qui != Qui::Eleve {
            return Err(EntDbError::Forbidden);
        }
        let texte = texte_borne(&texte, 2000, "votre avis (1 à 2000 caractères)")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE orn_fiche SET avis_eleve = $3, avis_eleve_le = now(), modifie_le = now() WHERE etablissement_id = $1 AND id = $2 \
               AND NOT EXISTS (SELECT 1 FROM orn_decision x WHERE x.etablissement_id = $1 AND x.fiche_id = $2) \
               AND EXISTS (SELECT 1 FROM orn_campagne c WHERE c.etablissement_id = $1 AND c.id = orn_fiche.campagne_id AND c.etat = 'active')")
            .bind(etab).bind(f.id).bind(texte).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(conflit("la fiche n'accepte plus d'avis"));
        }
        evenement(&mut tx, etab, types::ORIENTATION_AVIS_ELEVE, &f, acteur).await?;
        tx.commit().await.map_err(db)
    }

    // ───────────────────────── Le conseil ─────────────────────────

    /// Enregistre le brouillon des avis d'un moment (professeur principal ou gestion). Un avis publié ne change plus ici.
    pub async fn orientation_avis_preparer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        moment: &str,
        avis: Vec<AvisSaisieDto>,
    ) -> Result<(), EntDbError> {
        let (f, qui) = self.orn_fiche_pour(etab, acteur, role, id).await?;
        if !matches!(qui, Qui::Gestion | Qui::ProfPrincipal) {
            return Err(EntDbError::Forbidden);
        }
        if moment != "provisoire" && moment != "proposition" {
            return Err(refus("moment inconnu"));
        }
        if avis.is_empty() || avis.len() > 10 {
            return Err(refus("de 1 à 10 avis"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = charger_fiche(&mut tx, etab, f.id, true).await?;
        if !matches!(f.campagne_etat.as_str(), "active" | "gelee") {
            return Err(conflit("la campagne n'est pas ouverte"));
        }
        let publie: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM orn_avis WHERE etablissement_id = $1 AND fiche_id = $2 AND moment = $3 AND publie_le IS NOT NULL)")
            .bind(etab).bind(f.id).bind(moment).fetch_one(&mut *tx).await.map_err(db)?;
        if publie {
            return Err(conflit("ces avis sont publiés à la famille"));
        }
        sqlx::query(
            "DELETE FROM orn_avis WHERE etablissement_id = $1 AND fiche_id = $2 AND moment = $3",
        )
        .bind(etab)
        .bind(f.id)
        .bind(moment)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for a in &avis {
            if !["favorable", "reserve", "defavorable", "autre"].contains(&a.avis.as_str()) {
                return Err(refus("avis inconnu"));
            }
            let options = optionnel(&a.options, 500, "options : 500 caractères au plus")?;
            let motif = optionnel(&a.motif, 2000, "motif : 2000 caractères au plus")?;
            if a.avis != "favorable" && motif.is_none() {
                return Err(refus("un avis réservé, défavorable ou autre est motivé"));
            }
            destination_de_campagne(&mut tx, etab, f.campagne_id, a.destination_id).await?;
            let n = sqlx::query("INSERT INTO orn_avis (id, etablissement_id, fiche_id, moment, destination_id, avis, options, motif, prepare_par) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) \
                    ON CONFLICT (etablissement_id, fiche_id, moment, destination_id) DO NOTHING")
                .bind(Uuid::new_v4()).bind(etab).bind(f.id).bind(moment).bind(a.destination_id).bind(&a.avis).bind(options).bind(motif).bind(acteur)
                .execute(&mut *tx).await.map_err(db)?.rows_affected();
            if n == 0 {
                return Err(refus("une destination ne reçoit qu'un avis par moment"));
            }
        }
        tx.commit().await.map_err(db)
    }

    /// Publie aux familles les avis préparés (une fiche, ou toute la campagne). Réservé à la direction. Rend le nombre de fiches.
    pub async fn orientation_avis_publier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        fiche: Option<Uuid>,
        moment: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<i64, EntDbError> {
        let ids = self
            .orientation_avis_publier_sans_courriers(
                etab, acteur, role, campagne, fiche, moment, maintenant,
            )
            .await?;
        self.orientation_courriers_avis(etab, &ids, acteur, maintenant)
            .await;
        Ok(ids.len() as i64)
    }

    /// Range la fiche au dossier de chaque élève et l'envoie si la campagne le demande. Pour toute une classe,
    /// l'appelant le lance en tâche de fond pour ne pas retenir la réponse.
    pub async fn orientation_courriers_avis(
        &self,
        etab: Uuid,
        fiches: &[Uuid],
        acteur: Uuid,
        maintenant: DateTime<Utc>,
    ) {
        for id in fiches {
            self.orn_courrier(etab, *id, "fiche", acteur, None, maintenant)
                .await;
        }
    }

    /// Publie les avis préparés et prévient les familles dans l'ENT ; rend les fiches concernées.
    pub async fn orientation_avis_publier_sans_courriers(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        fiche: Option<Uuid>,
        moment: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<Uuid>, EntDbError> {
        self.orn_decideur(etab, acteur, role).await?;
        if moment != "provisoire" && moment != "proposition" {
            return Err(refus("moment inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let etat: String = sqlx::query_scalar(
            "SELECT etat FROM orn_campagne WHERE etablissement_id = $1 AND id = $2 FOR SHARE",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if etat != "active" && etat != "gelee" {
            return Err(conflit("la campagne n'est pas ouverte"));
        }
        let fiches: Vec<Uuid> = sqlx::query_scalar(
            "UPDATE orn_avis a SET publie_par = $4, publie_le = $5, modifie_le = $5 FROM orn_fiche f \
              WHERE a.etablissement_id = $1 AND f.etablissement_id = $1 AND f.id = a.fiche_id AND f.campagne_id = $2 AND f.retiree_le IS NULL \
                AND a.moment = $3 AND a.publie_le IS NULL AND ($6::uuid IS NULL OR f.id = $6) RETURNING a.fiche_id")
            .bind(etab).bind(campagne).bind(moment).bind(acteur).bind(maintenant).bind(fiche).fetch_all(&mut *tx).await.map_err(db)?;
        let mut uniques = fiches;
        uniques.sort();
        uniques.dedup();
        if uniques.is_empty() {
            return Err(conflit("aucun avis préparé à publier"));
        }
        for id in &uniques {
            let f = charger_fiche(&mut tx, etab, *id, false).await?;
            let comptes = destinataires(&mut tx, etab, f.eleve_id, f.majeur).await?;
            prevenir(
                &mut tx,
                etab,
                "orientation.avis_publie",
                "L'avis du conseil de classe est disponible sur la fiche de dialogue.",
                f.eleve_id,
                f.id,
                format!("orn-avis:{}:{moment}", f.id),
                &comptes,
            )
            .await?;
            evenement(&mut tx, etab, types::ORIENTATION_AVIS_PUBLIE, &f, acteur).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(uniques)
    }

    // ───────────────────────── La décision ─────────────────────────

    /// Décision du chef d'établissement. Une seconde décision est un **avenant** (motif obligatoire, nouvelle réponse).
    pub async fn orientation_decider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        destination: Uuid,
        motivation: Option<String>,
        motif_avenant: Option<String>,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        self.orn_decideur(etab, acteur, role).await?;
        let motivation = optionnel(&motivation, 4000, "motivation : 4000 caractères au plus")?;
        let motif_avenant = optionnel(
            &motif_avenant,
            1000,
            "motif de l'avenant : 1000 caractères au plus",
        )?;
        let pouvoir = self
            .peut_signer_compte(etab, acteur, "decision_orientation")
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = charger_fiche(&mut tx, etab, id, true).await?;
        if !matches!(f.campagne_etat.as_str(), "active" | "gelee") || f.retiree_le.is_some() {
            return Err(conflit("la campagne n'est pas ouverte"));
        }
        destination_de_campagne(&mut tx, etab, f.campagne_id, destination).await?;
        let faits = Faits::lire(&mut tx, etab, std::slice::from_ref(&f)).await?;
        if faits.appels.iter().any(|a| a.0 == f.id) {
            return Err(conflit(
                "un appel est en cours ou jugé : la décision ne se change plus ici",
            ));
        }
        let ancienne = faits.decision(f.id).map(|d| d.1);
        if ancienne.is_some() && motif_avenant.is_none() {
            return Err(refus("un avenant est motivé"));
        }
        let dernier = faits.dernier_depot(f.id);
        if dernier.is_some_and(|d| faits.etat_accord(&f, d, maintenant) == "conflit") {
            return Err(conflit("résolvez d'abord le désaccord entre responsables"));
        }
        let demande: Option<Uuid> = match dernier {
            Some(d) => sqlx::query_scalar("SELECT destination_id FROM orn_voeu WHERE etablissement_id = $1 AND depot_id = $2 AND rang = 1")
                .bind(etab).bind(d.id).fetch_optional(&mut *tx).await.map_err(db)?,
            None => None,
        };
        let conforme = demande == Some(destination);
        if !conforme && motivation.as_ref().is_none_or(|m| m.chars().count() < 10) {
            return Err(refus(
                "la décision s'écarte de la demande : motivez-la par écrit",
            ));
        }
        let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, $2)")
            .bind(etab)
            .bind(maintenant)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let limite = echeance_pour(&mut tx, etab, jour, f.delai_reponse_jours_ouvres).await?;
        if let Some(a) = ancienne {
            sqlx::query(
                "UPDATE orn_decision SET remplacee_le = $3 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(a)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        crate::orientation_redoublement::exiger_dossier(&mut tx, etab, f.id, destination).await?;
        let decision = Uuid::new_v4();
        let nom: String = sqlx::query_scalar("SELECT display_name FROM ent_user WHERE id = $1")
            .bind(acteur)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let signature = match (&pouvoir.formule, pouvoir.origine.as_deref()) {
            (Some(formule), _) => format!("{formule} : {nom}"),
            (None, Some("fonction")) => format!("{nom}, chef d'établissement"),
            _ => nom,
        };
        sqlx::query("INSERT INTO orn_decision (id, etablissement_id, fiche_id, destination_id, conforme, motivation, motif_avenant, decide_par, decide_le, limite_reponse, signature_mention) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)")
            .bind(decision).bind(etab).bind(f.id).bind(destination).bind(conforme).bind(&motivation).bind(if ancienne.is_some() { motif_avenant } else { None }).bind(acteur).bind(maintenant).bind(limite).bind(&signature)
            .execute(&mut *tx).await.map_err(db)?;
        // Un redoublement décidé demande son dispositif d'accompagnement à ceux qui les ouvrent (R-B09).
        let redouble: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM orn_destination WHERE etablissement_id = $1 AND id = $2 AND nature = 'maintien')")
            .bind(etab)
            .bind(destination)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if redouble {
            let charges = self
                .porteurs_du_droit_conn(&mut tx, etab, Action::AccompagnementGerer)
                .await?;
            prevenir(
                &mut tx,
                etab,
                "orientation.accompagnement",
                "Un redoublement est décidé : le dispositif d'accompagnement prévu est à ouvrir.",
                f.eleve_id,
                f.id,
                format!("orn-accompagnement:{}", f.id),
                &charges,
            )
            .await?;
        }
        let comptes = destinataires(&mut tx, etab, f.eleve_id, f.majeur).await?;
        prevenir(
            &mut tx,
            etab,
            "orientation.decision",
            "La décision d'orientation est disponible. Ouvrez la fiche : votre délai de réponse court à partir de là.",
            f.eleve_id,
            f.id,
            format!("orn-decision:{decision}"),
            &comptes,
        )
        .await?;
        evenement(&mut tx, etab, types::ORIENTATION_DECISION, &f, acteur).await?;
        tx.commit().await.map_err(db)?;
        self.orn_liens_apres_geste(etab, &[f.id], acteur, maintenant)
            .await;
        self.orn_courrier(etab, f.id, "decision", acteur, None, maintenant)
            .await;
        Ok(decision)
    }

    /// Rend en une fois toutes les décisions **conformes** : proposition publiée favorable au premier vœu. Rend leur nombre.
    pub async fn orientation_decider_conformes_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<i64, EntDbError> {
        self.orn_decideur(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM orn_campagne WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        let liste = fiches_de(&mut tx, etab, campagne).await?;
        let faits = Faits::lire(&mut tx, etab, &liste).await?;
        let mut eligibles = Vec::new();
        for f in liste
            .iter()
            .filter(|f| f.retiree_le.is_none() && faits.decision(f.id).is_none())
        {
            let Some(d) = faits.depot(f.id, "demande_definitive") else {
                continue;
            };
            if !matches!(
                faits.etat_accord(f, d, maintenant),
                "confirmee" | "accord_tacite" | "resolue"
            ) {
                continue;
            }
            let premier: Option<Uuid> = sqlx::query_scalar("SELECT destination_id FROM orn_voeu WHERE etablissement_id = $1 AND depot_id = $2 AND rang = 1")
                .bind(etab).bind(d.id).fetch_optional(&mut *tx).await.map_err(db)?;
            let Some(premier) = premier else { continue };
            // Un redoublement se décide toujours un par un, après dialogue.
            let maintien: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM orn_destination WHERE etablissement_id = $1 AND id = $2 AND nature = 'maintien')")
                .bind(etab).bind(premier).fetch_one(&mut *tx).await.map_err(db)?;
            if maintien {
                continue;
            }
            if faits.avis.iter().any(|a| {
                a.0 == f.id && a.1 == "proposition" && a.7 && a.2 == premier && a.4 == "favorable"
            }) {
                eligibles.push((f.id, premier));
            }
        }
        drop(tx);
        for (f, dest) in &eligibles {
            self.orientation_decider_for_actor(
                etab, acteur, role, *f, *dest, None, None, maintenant,
            )
            .await?;
        }
        Ok(eligibles.len() as i64)
    }

    pub async fn orientation_entretien_tracer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        e: EntretienSaisieDto,
    ) -> Result<(), EntDbError> {
        let (f, qui) = self.orn_fiche_pour(etab, acteur, role, id).await?;
        if !matches!(qui, Qui::Gestion | Qui::ProfPrincipal) {
            return Err(EntDbError::Forbidden);
        }
        let participants = texte_borne(&e.participants, 300, "participants (1 à 300 caractères)")?;
        let cr = texte_borne(&e.compte_rendu, 2000, "compte rendu (1 à 2000 caractères)")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO orn_entretien (id, etablissement_id, fiche_id, tenu_le, participants, compte_rendu, saisi_par) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(Uuid::new_v4()).bind(etab).bind(f.id).bind(e.tenu_le).bind(participants).bind(cr).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        evenement(&mut tx, etab, types::ORIENTATION_ENTRETIEN_TENU, &f, acteur).await?;
        tx.commit().await.map_err(db)
    }

    /// La famille (ou l'élève majeur) accepte la décision, ou la refuse : le refus ouvre l'appel.
    #[allow(clippy::too_many_arguments)]
    pub async fn orientation_repondre_decision_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        accepte: bool,
        motif: Option<String>,
        preuve: Option<PreuvePasskeyDto>,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (f, qui) = self.orn_fiche_pour(etab, acteur, role, id).await?;
        Self::orn_demandeur(&f, qui)?;
        let geste = if accepte { "accepter" } else { "contester" };
        let motif = optionnel(&motif, 2000, "motif : 2000 caractères au plus")?;
        if !accepte && motif.is_none() {
            return Err(refus("indiquez le motif de votre refus : il ouvre l'appel"));
        }
        if f.passkey_exigee {
            let decision = self.orn_decision_en_cours(etab, &f).await?;
            self.orn_defi_consommer(etab, f.id, decision, geste, acteur, preuve)
                .await?;
        }
        // Répondre en ligne vaut ouverture authentifiée.
        self.orn_tracer_ouverture(etab, &f, acteur, maintenant)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = charger_fiche(&mut tx, etab, f.id, true).await?;
        if !matches!(f.campagne_etat.as_str(), "active" | "gelee") || f.retiree_le.is_some() {
            return Err(conflit("la campagne est close"));
        }
        let faits = Faits::lire(&mut tx, etab, std::slice::from_ref(&f)).await?;
        let d = faits
            .decision(f.id)
            .ok_or_else(|| conflit("aucune décision à laquelle répondre"))?;
        let decision = d.1;
        if faits.reponse_de(decision, acteur).is_some() {
            return Err(conflit("vous avez déjà répondu à cette décision"));
        }
        if faits.issue(&f, decision) == Some("constatee")
            || faits.appels.iter().any(|a| a.0 == f.id && a.2 != "ouvert")
            || faits
                .notification_de(decision, acteur)
                .is_some_and(|n| maintenant >= n.5)
        {
            return Err(conflit(
                "le délai est passé ou l'affaire est déjà transmise : voyez la direction",
            ));
        }
        self.orn_ecrire_reponse(
            &mut tx,
            etab,
            &f,
            &faits,
            Signataire::Compte(acteur),
            accepte,
            motif,
            "en_ligne",
            None,
            acteur,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        if !accepte {
            // La procédure d'appel va à celui qui fait appel.
            self.orn_courrier(etab, f.id, "appel", acteur, Some(acteur), maintenant)
                .await;
        }
        Ok(())
    }

    /// Écrit la réponse d'un responsable ; un refus ouvre l'appel s'il ne l'est pas déjà et prévient les autres.
    #[allow(clippy::too_many_arguments)]
    async fn orn_ecrire_reponse(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        f: &Fiche,
        faits: &Faits,
        qui: Signataire,
        accepte: bool,
        motif: Option<String>,
        mode: &str,
        piece: Option<Uuid>,
        saisi_par: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let decision = faits
            .decision(f.id)
            .ok_or_else(|| conflit("aucune décision à laquelle répondre"))?
            .1;
        let (compte, personne, identite) = match qui {
            Signataire::Compte(u) => (Some(u), None, u),
            Signataire::Personne(p) => (None, Some(p), p),
        };
        sqlx::query("INSERT INTO orn_reponse_decision (id, etablissement_id, decision_id, repondu_par, sens, motif, le, personne_id, mode, document_id) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)")
            .bind(Uuid::new_v4()).bind(etab).bind(decision).bind(compte).bind(if accepte { "accepte" } else { "refuse" }).bind(&motif).bind(maintenant).bind(personne).bind(mode).bind(piece)
            .execute(&mut *conn).await.map_err(db)?;
        let famille = destinataires(conn, etab, f.eleve_id, f.majeur).await?;
        let auteurs: Vec<Uuid> = famille.iter().copied().filter(|u| *u == identite).collect();
        let autres: Vec<Uuid> = famille.iter().copied().filter(|u| *u != identite).collect();
        if let (false, Some(motif)) = (accepte, motif) {
            if !faits.appels.iter().any(|a| a.0 == f.id && a.1 == decision) {
                sqlx::query("INSERT INTO orn_appel (id, etablissement_id, fiche_id, decision_id, motif_famille, demande_par, demande_le) VALUES ($1,$2,$3,$4,$5,$6,$7)")
                    .bind(Uuid::new_v4()).bind(etab).bind(f.id).bind(decision).bind(motif).bind(compte.unwrap_or(saisi_par)).bind(maintenant).execute(&mut *conn).await.map_err(db)?;
                let mut equipe = profs_principaux(conn, etab, f.eleve_id).await?;
                equipe.extend(
                    self.porteurs_du_droit_conn(conn, etab, Action::OrientationDecider)
                        .await?,
                );
                equipe.extend(
                    self.porteurs_du_droit_conn(conn, etab, Action::OrientationCampagnesGerer)
                        .await?,
                );
                prevenir(
                    conn,
                    etab,
                    "orientation.refus",
                    "Une famille refuse une décision d'orientation et fait appel.",
                    f.eleve_id,
                    f.id,
                    format!("orn-refus:{decision}"),
                    &equipe,
                )
                .await?;
                prevenir(conn, etab, "orientation.procedure_appel", "Votre appel est enregistré. La procédure d'appel est à télécharger dans la fiche de dialogue.", f.eleve_id, f.id, format!("orn-procedure:{decision}"), &auteurs).await?;
                prevenir(conn, etab, "orientation.procedure_appel", "Un autre responsable fait appel de la décision d'orientation : elle n'est pas définitive.", f.eleve_id, f.id, format!("orn-procedure-autre:{decision}"), &autres).await?;
                evenement(
                    conn,
                    etab,
                    types::ORIENTATION_APPEL_RECU,
                    f,
                    compte.unwrap_or(saisi_par),
                )
                .await?;
            }
        } else {
            prevenir(
                conn,
                etab,
                "orientation.acceptation",
                "La réponse à la décision d'orientation est enregistrée.",
                f.eleve_id,
                f.id,
                format!("orn-accepte:{decision}:{identite}"),
                &auteurs,
            )
            .await?;
            evenement(
                conn,
                etab,
                types::ORIENTATION_REPONSE_DECISION,
                f,
                compte.unwrap_or(saisi_par),
            )
            .await?;
        }
        Ok(())
    }

    // ───────────── Notification, papier et constat (R-B23 à R-B27) ─────────────

    async fn orn_decision_en_cours(&self, etab: Uuid, f: &Fiche) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let faits = Faits::lire(&mut tx, etab, std::slice::from_ref(f)).await?;
        Ok(faits
            .decision(f.id)
            .ok_or_else(|| conflit("aucune décision à laquelle répondre"))?
            .1)
    }

    /// Le défi à signer avant d'accepter, de contester ou de retirer (§28 C).
    pub async fn orientation_defi_decision_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        geste: &str,
    ) -> Result<DefiOrientationDto, EntDbError> {
        if !matches!(geste, "accepter" | "contester" | "retirer") {
            return Err(refus("geste inconnu"));
        }
        let (f, qui) = self.orn_fiche_pour(etab, acteur, role, id).await?;
        Self::orn_demandeur(&f, qui)?;
        let decision = self.orn_decision_en_cours(etab, &f).await?;
        self.orn_defi_creer(etab, f.id, decision, geste, acteur)
            .await
    }

    async fn orn_identite(
        &self,
        etab: Uuid,
        f: &Fiche,
        qui: Qui,
        compte: Uuid,
    ) -> Result<String, EntDbError> {
        if qui == Qui::Eleve {
            return Ok(format!("{} {}", f.eleve_prenom, f.eleve_nom));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nom: Option<String> = sqlx::query_scalar(
            "SELECT coalesce(
                (SELECT nullif(btrim(concat_ws(' ', p.prenom, p.nom)), '') FROM ent_personne p
                  WHERE p.etablissement_id = $1 AND p.user_id = u.id AND p.fusionnee_dans IS NULL LIMIT 1),
                nullif(btrim(u.display_name), ''), u.email)
               FROM ent_user u WHERE u.id = $2",
        )
        .bind(etab)
        .bind(compte)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        nom.ok_or_else(introuvable)
    }

    /// Ouvrir la fiche avec son compte : le second responsable est alors informé du dépôt, et la décision notifiée.
    async fn orn_tracer_ouverture(
        &self,
        etab: Uuid,
        f: &Fiche,
        compte: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let faits = Faits::lire(&mut tx, etab, std::slice::from_ref(f)).await?;
        if let Some(d) = faits.dernier_depot(f.id) {
            if faits.autres(f, d).contains(&compte) {
                informer(&mut tx, etab, d.id, compte, maintenant).await?;
            }
        }
        if let Some(d) = faits.decision(f.id) {
            if faits.notification_de(d.1, compte).is_none() {
                self.orn_notifier_conn(
                    &mut tx,
                    etab,
                    f,
                    d.1,
                    Signataire::Compte(compte),
                    "ouverture_authentifiee",
                    None,
                    None,
                    maintenant,
                )
                .await?;
            }
        }
        tx.commit().await.map_err(db)
    }

    #[allow(clippy::too_many_arguments)]
    async fn orn_notifier_conn(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        f: &Fiche,
        decision: Uuid,
        qui: Signataire,
        mode: &str,
        piece: Option<Uuid>,
        saisi_par: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1, $2)")
            .bind(etab)
            .bind(maintenant)
            .fetch_one(&mut *conn)
            .await
            .map_err(db)?;
        let limite = echeance_pour(conn, etab, jour, f.delai_reponse_jours_ouvres).await?;
        let (compte, personne) = match qui {
            Signataire::Compte(u) => (Some(u), None),
            Signataire::Personne(p) => (None, Some(p)),
        };
        sqlx::query("INSERT INTO orn_notification (id, etablissement_id, decision_id, user_id, personne_id, mode, notifie_le, date_limite, document_id, saisi_par) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) ON CONFLICT DO NOTHING")
            .bind(Uuid::new_v4()).bind(etab).bind(decision).bind(compte).bind(personne).bind(mode).bind(maintenant).bind(limite).bind(piece).bind(saisi_par)
            .execute(conn).await.map_err(db)?;
        Ok(())
    }

    /// Le responsable désigné : avec son compte, sinon sa fiche personne.
    async fn orn_titulaire(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        f: &Fiche,
        titulaire: Uuid,
    ) -> Result<Signataire, EntDbError> {
        if f.majeur {
            return Err(refus("l'élève est majeur : c'est à lui de répondre"));
        }
        let l: Option<(Option<Uuid>, Uuid)> = sqlx::query_as(
            "SELECT user_id, personne_id FROM ent_eleve_lien_famille WHERE etablissement_id = $1 AND eleve_id = $2
                AND autorite_parentale AND coalesce(user_id, personne_id) = $3 LIMIT 1",
        )
        .bind(etab)
        .bind(f.eleve_id)
        .bind(titulaire)
        .fetch_optional(conn)
        .await
        .map_err(db)?;
        match l {
            Some((Some(u), _)) => Ok(Signataire::Compte(u)),
            Some((None, p)) => Ok(Signataire::Personne(p)),
            None => Err(introuvable()),
        }
    }

    pub(crate) async fn orn_ranger_piece(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        eleve: Uuid,
        titre: &str,
        octets: &[u8],
        acteur: Uuid,
    ) -> Result<Uuid, EntDbError> {
        let cle = ent_object::ObjectStore::key_for(etab, "orientation", Uuid::new_v4(), "pdf");
        let info = self.objet_put(&cle, octets).await?;
        crate::objets::enregistrer_objet(&mut *conn, etab, &info, Some("application/pdf")).await?;
        let doc = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_eleve_document (id, etablissement_id, eleve_id, tiroir, titre, code, mime_type,
                                             storage_key, confidentialite, source, created_by_user_id)
             VALUES ($1, $2, $3, 'administratif', $4, $5, 'application/pdf', $6, 'standard', 'orientation', $7)",
        )
        .bind(doc)
        .bind(etab)
        .bind(eleve)
        .bind(titre)
        .bind(format!("orientation:{doc}"))
        .bind(&cle)
        .bind(acteur)
        .execute(conn)
        .await
        .map_err(db)?;
        Ok(doc)
    }

    /// Décision remise en main propre contre émargement : elle vaut notification de ce responsable.
    pub async fn orientation_remise_main_propre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        s: RemiseSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.orn_gerer(etab, acteur, role).await?;
        let octets = octets_pdf(&s.piece)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = charger_fiche(&mut tx, etab, id, true).await?;
        let faits = Faits::lire(&mut tx, etab, std::slice::from_ref(&f)).await?;
        let decision = faits
            .decision(f.id)
            .ok_or_else(|| conflit("aucune décision à remettre"))?
            .1;
        let qui = self.orn_titulaire(&mut tx, etab, &f, s.titulaire).await?;
        if faits.notification_de(decision, s.titulaire).is_some() {
            return Err(conflit("ce responsable a déjà été notifié"));
        }
        let piece = self
            .orn_ranger_piece(
                &mut tx,
                etab,
                f.eleve_id,
                "Émargement de la décision d'orientation",
                &octets,
                acteur,
            )
            .await?;
        self.orn_notifier_conn(
            &mut tx,
            etab,
            &f,
            decision,
            qui,
            "main_propre",
            Some(piece),
            Some(acteur),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Réponse d'un responsable reçue sur papier signé (pièce obligatoire).
    pub async fn orientation_reponse_papier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        s: ReponsePapierDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.orn_gerer(etab, acteur, role).await?;
        let motif = optionnel(&s.motif, 2000, "motif : 2000 caractères au plus")?;
        if !s.accepte && motif.is_none() {
            return Err(refus("indiquez le motif du refus : il ouvre l'appel"));
        }
        let octets = octets_pdf(&s.piece)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = charger_fiche(&mut tx, etab, id, true).await?;
        if !matches!(f.campagne_etat.as_str(), "active" | "gelee") || f.retiree_le.is_some() {
            return Err(conflit("la campagne est close"));
        }
        let faits = Faits::lire(&mut tx, etab, std::slice::from_ref(&f)).await?;
        let decision = faits
            .decision(f.id)
            .ok_or_else(|| conflit("aucune décision à laquelle répondre"))?
            .1;
        // « J'accepte » sur papier après un refus, tant que l'appel est ouvert : le responsable retire son appel.
        if s.accepte
            && faits
                .reponse_de(decision, s.titulaire)
                .is_some_and(|r| r.2 == "refuse" && !r.4)
            && faits.appels.iter().any(|a| a.0 == f.id && a.2 == "ouvert")
        {
            self.orn_ranger_piece(
                &mut tx,
                etab,
                f.eleve_id,
                "Retrait d'appel signé",
                &octets,
                acteur,
            )
            .await?;
            sqlx::query("UPDATE orn_reponse_decision SET retire_le = $4 WHERE etablissement_id = $1 AND decision_id = $2 AND sens = 'refuse' AND retire_le IS NULL \
                  AND (repondu_par = $3 OR personne_id = $3 OR personne_id IN (SELECT p.id FROM ent_personne p WHERE p.etablissement_id = $1 AND p.user_id = $3))")
                .bind(etab).bind(decision).bind(s.titulaire).bind(maintenant).execute(&mut *tx).await.map_err(db)?;
            if faits.refus_actifs(decision) <= 1 {
                sqlx::query("UPDATE orn_appel SET etat = 'retire', modifie_le = $3 WHERE etablissement_id = $1 AND fiche_id = $2 AND etat = 'ouvert'")
                    .bind(etab).bind(f.id).bind(maintenant).execute(&mut *tx).await.map_err(db)?;
            }
            // Comme en ligne : les autres responsables apprennent que l'appel de l'un d'eux est retiré.
            let autres: Vec<Uuid> = destinataires(&mut tx, etab, f.eleve_id, f.majeur)
                .await?
                .into_iter()
                .filter(|u| *u != s.titulaire)
                .collect();
            prevenir(
                &mut tx,
                etab,
                "orientation.procedure_appel",
                "Un responsable a retiré son appel sur la décision d'orientation.",
                f.eleve_id,
                f.id,
                format!("orn-retrait:{decision}:{}", s.titulaire),
                &autres,
            )
            .await?;
            evenement(&mut tx, etab, types::ORIENTATION_APPEL_RETIRE, &f, acteur).await?;
            return tx.commit().await.map_err(db);
        }
        if faits.reponse_de(decision, s.titulaire).is_some()
            || faits.issue(&f, decision) == Some("constatee")
            || faits.appels.iter().any(|a| a.0 == f.id && a.2 != "ouvert")
        {
            return Err(conflit(
                "une réponse est déjà enregistrée, ou l'affaire est déjà transmise",
            ));
        }
        let qui = self.orn_titulaire(&mut tx, etab, &f, s.titulaire).await?;
        let piece = self
            .orn_ranger_piece(
                &mut tx,
                etab,
                f.eleve_id,
                "Réponse signée à la décision d'orientation",
                &octets,
                acteur,
            )
            .await?;
        if faits.notification_de(decision, s.titulaire).is_none() {
            self.orn_notifier_conn(
                &mut tx,
                etab,
                &f,
                decision,
                qui,
                "main_propre",
                Some(piece),
                Some(acteur),
                maintenant,
            )
            .await?;
        }
        self.orn_ecrire_reponse(
            &mut tx,
            etab,
            &f,
            &faits,
            qui,
            s.accepte,
            motif,
            "papier",
            Some(piece),
            acteur,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        if !s.accepte {
            self.orn_courrier(etab, f.id, "appel", acteur, Some(s.titulaire), maintenant)
                .await;
        }
        Ok(())
    }

    /// Le délai de chaque responsable notifié est passé sans réponse : la direction le constate, motif à l'appui.
    pub async fn orientation_constater_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        motif: String,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.orn_decideur(etab, acteur, role).await?;
        let motif = texte_borne(&motif, 2000, "motif obligatoire (2000 caractères au plus)")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = charger_fiche(&mut tx, etab, id, true).await?;
        let faits = Faits::lire(&mut tx, etab, std::slice::from_ref(&f)).await?;
        let decision = faits
            .decision(f.id)
            .ok_or_else(|| conflit("aucune décision"))?
            .1;
        if faits.appels.iter().any(|a| a.0 == f.id)
            || faits.issue(&f, decision).is_some()
            || !faits.delais_passes(decision, maintenant)
        {
            return Err(conflit(
                "le constat demande au moins une notification, des délais tous passés et aucun appel",
            ));
        }
        sqlx::query("INSERT INTO orn_reponse_decision (id, etablissement_id, decision_id, repondu_par, sens, motif, le, mode) VALUES ($1,$2,$3,$4,'constatee',$5,$6,'constat')")
            .bind(Uuid::new_v4()).bind(etab).bind(decision).bind(acteur).bind(motif).bind(maintenant).execute(&mut *tx).await.map_err(db)?;
        evenement(
            &mut tx,
            etab,
            types::ORIENTATION_REPONSE_DECISION,
            &f,
            acteur,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    // ───────────────────────── L'appel ─────────────────────────

    /// Chacun ne retire que son propre refus ; l'appel ne tombe que si plus aucun refus ne le porte.
    pub async fn orientation_appel_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        preuve: Option<PreuvePasskeyDto>,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (f, qui) = self.orn_fiche_pour(etab, acteur, role, id).await?;
        Self::orn_demandeur(&f, qui)?;
        if f.passkey_exigee {
            let decision = self.orn_decision_en_cours(etab, &f).await?;
            self.orn_defi_consommer(etab, f.id, decision, "retirer", acteur, preuve)
                .await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = charger_fiche(&mut tx, etab, f.id, true).await?;
        if !matches!(f.campagne_etat.as_str(), "active" | "gelee") || f.retiree_le.is_some() {
            return Err(conflit("la campagne est close"));
        }
        let faits = Faits::lire(&mut tx, etab, std::slice::from_ref(&f)).await?;
        let decision = faits
            .decision(f.id)
            .ok_or_else(|| conflit("aucun appel à retirer"))?
            .1;
        if !faits.appels.iter().any(|a| a.0 == f.id && a.2 == "ouvert") {
            return Err(conflit("aucun appel à retirer"));
        }
        let n = sqlx::query("UPDATE orn_reponse_decision SET retire_le = $4 WHERE etablissement_id = $1 AND decision_id = $2 AND sens = 'refuse' AND retire_le IS NULL \
              AND (repondu_par = $3 OR personne_id IN (SELECT p.id FROM ent_personne p WHERE p.etablissement_id = $1 AND p.user_id = $3))")
            .bind(etab).bind(decision).bind(acteur).bind(maintenant).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(EntDbError::Forbidden);
        }
        if faits.refus_actifs(decision) <= 1 {
            sqlx::query("UPDATE orn_appel SET etat = 'retire', modifie_le = $3 WHERE etablissement_id = $1 AND fiche_id = $2 AND etat = 'ouvert'")
                .bind(etab).bind(f.id).bind(maintenant).execute(&mut *tx).await.map_err(db)?;
        }
        let autres: Vec<Uuid> = destinataires(&mut tx, etab, f.eleve_id, f.majeur)
            .await?
            .into_iter()
            .filter(|u| *u != acteur)
            .collect();
        prevenir(
            &mut tx,
            etab,
            "orientation.procedure_appel",
            "Un responsable a retiré son appel sur la décision d'orientation.",
            f.eleve_id,
            f.id,
            format!("orn-retrait:{decision}:{acteur}"),
            &autres,
        )
        .await?;
        evenement(&mut tx, etab, types::ORIENTATION_APPEL_RETIRE, &f, acteur).await?;
        tx.commit().await.map_err(db)
    }

    /// Complète le dossier d'appel : commission, date, pièce attendue ou reçue.
    pub async fn orientation_appel_completer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        commission: Option<String>,
        commission_le: Option<NaiveDate>,
        piece_attendue: Option<String>,
        piece_recue: Option<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.orn_gerer(etab, acteur, role).await?;
        let commission = optionnel(&commission, 1000, "commission : 1000 caractères au plus")?;
        let piece = optionnel(&piece_attendue, 160, "pièce : 160 caractères au plus")?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let appel = appel_vivant(&mut tx, etab, id).await?.0;
        sqlx::query("UPDATE orn_appel SET commission = coalesce($3, commission), commission_le = coalesce($4, commission_le), modifie_le = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(appel).bind(commission).bind(commission_le).bind(maintenant).execute(&mut *tx).await.map_err(db)?;
        if let Some(p) = piece {
            sqlx::query("INSERT INTO orn_appel_piece (id, etablissement_id, appel_id, libelle) VALUES ($1,$2,$3,$4)")
                .bind(Uuid::new_v4()).bind(etab).bind(appel).bind(p).execute(&mut *tx).await.map_err(db)?;
        }
        if let Some(p) = piece_recue {
            let n = sqlx::query("UPDATE orn_appel_piece SET recue_le = ent_aujourdhui_etab($1) WHERE etablissement_id = $1 AND appel_id = $2 AND id = $3")
                .bind(etab).bind(appel).bind(p).execute(&mut *tx).await.map_err(db)?.rows_affected();
            if n == 0 {
                return Err(introuvable());
            }
        }
        tx.commit().await.map_err(db)
    }

    /// `transmettre` à la commission, ou `clore` un appel jugé (lecture seule ensuite).
    pub async fn orientation_appel_passer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        geste: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (de, vers) = match geste {
            "transmettre" => {
                self.orn_gerer(etab, acteur, role).await?;
                ("ouvert", "transmis")
            }
            "clore" => {
                self.orn_decideur(etab, acteur, role).await?;
                ("decide", "clos")
            }
            _ => return Err(refus("geste inconnu")),
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (appel, etat) = appel_vivant(&mut tx, etab, id).await?;
        if etat != de {
            return Err(conflit("l'appel n'est pas dans le bon état pour ce geste"));
        }
        sqlx::query("UPDATE orn_appel SET etat = $3, transmis_le = CASE WHEN $3 = 'transmis' THEN $4 ELSE transmis_le END, clos_le = CASE WHEN $3 = 'clos' THEN $4 ELSE clos_le END, modifie_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(appel).bind(vers).bind(maintenant).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Enregistre la décision de la commission (définitive).
    pub async fn orientation_appel_decider_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        reformation: Option<Uuid>,
        observations: Option<String>,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.orn_decideur(etab, acteur, role).await?;
        let observations = optionnel(
            &observations,
            2000,
            "observations : 2000 caractères au plus",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = charger_fiche(&mut tx, etab, id, true).await?;
        let (appel, etat) = appel_vivant(&mut tx, etab, id).await?;
        if etat != "ouvert" && etat != "transmis" {
            return Err(conflit("cet appel est déjà jugé"));
        }
        if let Some(d) = reformation {
            destination_de_campagne(&mut tx, etab, f.campagne_id, d).await?;
        }
        sqlx::query("UPDATE orn_appel SET etat = 'decide', issue = $3, destination_id = $4, observations = $5, decide_le = $6, modifie_le = $6 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(appel).bind(if reformation.is_some() { "reformation" } else { "maintien_decision" }).bind(reformation).bind(observations).bind(maintenant)
            .execute(&mut *tx).await.map_err(db)?;
        let famille = destinataires(&mut tx, etab, f.eleve_id, f.majeur).await?;
        prevenir(
            &mut tx,
            etab,
            "orientation.appel_decide",
            "La décision de la commission d'appel est disponible sur la fiche de dialogue.",
            f.eleve_id,
            f.id,
            format!("orn-appel-decide:{appel}"),
            &famille,
        )
        .await?;
        evenement(&mut tx, etab, types::ORIENTATION_APPEL_DECIDE, &f, acteur).await?;
        tx.commit().await.map_err(db)?;
        self.orn_courrier(etab, f.id, "fiche", acteur, None, maintenant)
            .await;
        Ok(())
    }

    // ───────────────────────── Documents ─────────────────────────

    /// Ajoute un membre à la commission d'appel. Aucun membre ne statue sur son enfant ni sur son élève (R-B08).
    pub async fn orientation_commission_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        saisie: MembreSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.orn_gerer(etab, acteur, role).await?;
        let nom = saisie.nom.trim();
        let qualite = saisie.qualite.trim();
        let courriel = optionnel(&saisie.courriel, 254, "courriel : 254 caractères au plus")?;
        if courriel
            .as_deref()
            .is_some_and(|c| !c.contains('@') || c.contains(char::is_whitespace))
        {
            return Err(refus("adresse électronique invalide"));
        }
        if !(2..=160).contains(&nom.chars().count())
            || !(2..=160).contains(&qualite.chars().count())
        {
            return Err(refus("nom et qualité : de 2 à 160 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = charger_fiche(&mut tx, etab, id, true).await?;
        let (appel, etat) = appel_vivant(&mut tx, etab, id).await?;
        if etat != "ouvert" && etat != "transmis" {
            return Err(conflit("cet appel est déjà jugé"));
        }
        let parent: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve_lien_famille l JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
              WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND lower(btrim(concat_ws(' ', p.prenom, p.nom))) = lower($3))",
        )
        .bind(etab)
        .bind(f.eleve_id)
        .bind(nom)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if parent {
            return Err(refus("un membre ne peut pas statuer sur son enfant"));
        }
        let jour = maintenant.date_naive();
        let comptes: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT u.id FROM ent_membership m JOIN ent_user u ON u.id = m.user_id WHERE m.etablissement_id = $1 AND lower(btrim(u.display_name)) = lower($2)",
        )
        .bind(etab)
        .bind(nom)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (compte,) in comptes {
            let enseigne: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_public_cours_jour($1, $4, NULL, $2, $3))",
            )
            .bind(etab)
            .bind(compte)
            .bind(f.eleve_id)
            .bind(jour)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if enseigne
                || profs_principaux(&mut tx, etab, f.eleve_id)
                    .await?
                    .contains(&compte)
            {
                return Err(refus("un membre ne peut pas statuer sur son élève"));
            }
        }
        sqlx::query("INSERT INTO orn_commission_membre (id, etablissement_id, appel_id, nom, qualite, saisi_par, courriel) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(Uuid::new_v4()).bind(etab).bind(appel).bind(nom).bind(qualite).bind(acteur).bind(courriel).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Marque une pièce d'appel « santé, sous pli » : elle reste hors du dossier téléchargé par la commission.
    pub async fn orientation_appel_piece_sous_pli_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        piece: Uuid,
        sous_pli: bool,
    ) -> Result<(), EntDbError> {
        self.orn_gerer(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (appel, etat) = appel_vivant(&mut tx, etab, id).await?;
        if etat != "ouvert" && etat != "transmis" {
            return Err(conflit("cet appel est déjà jugé"));
        }
        let n = sqlx::query("UPDATE orn_appel_piece SET sous_pli = $4 WHERE etablissement_id = $1 AND appel_id = $2 AND id = $3")
            .bind(etab).bind(appel).bind(piece).bind(sous_pli).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }

    pub async fn orientation_commission_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        membre: Uuid,
    ) -> Result<(), EntDbError> {
        self.orn_gerer(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (appel, etat) = appel_vivant(&mut tx, etab, id).await?;
        if etat != "ouvert" && etat != "transmis" {
            return Err(conflit("cet appel est déjà jugé"));
        }
        let n = sqlx::query("DELETE FROM orn_commission_membre WHERE etablissement_id = $1 AND appel_id = $2 AND id = $3")
            .bind(etab).bind(appel).bind(membre).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }

    /// La famille (ou l'élève majeur) demande le maintien dans la classe d'origine après un appel non retenu (D. 331-37).
    pub async fn orientation_maintien_demander_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (f, qui) = self.orn_fiche_pour(etab, acteur, role, id).await?;
        Self::orn_demandeur(&f, qui)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        charger_fiche(&mut tx, etab, id, true).await?;
        let (appel, _) = appel_vivant(&mut tx, etab, id).await?;
        if !matches!(f.campagne_etat.as_str(), "active" | "gelee")
            || f.retiree_le.is_some()
            || !palier_maintien(&mut tx, etab, f.campagne_id).await?
        {
            return Err(conflit("le maintien n'est pas possible sur cette fiche"));
        }
        let n = sqlx::query("UPDATE orn_appel SET maintien_demande_le = $3, maintien_demande_par = $4, modifie_le = $3 WHERE etablissement_id = $1 AND id = $2 AND issue = 'maintien_decision' AND maintien_demande_le IS NULL")
            .bind(etab).bind(appel).bind(maintenant).bind(acteur).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(conflit(
                "le maintien ne peut être demandé qu'une fois, après un appel non retenu",
            ));
        }
        tx.commit().await.map_err(db)
    }

    /// La direction enregistre le maintien demandé ; la montée laisse alors l'élève dans son niveau.
    pub async fn orientation_maintien_accorder_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.orn_decideur(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let f = charger_fiche(&mut tx, etab, id, true).await?;
        let (appel, _) = appel_vivant(&mut tx, etab, id).await?;
        let n = sqlx::query("UPDATE orn_appel SET maintien_accorde_le = $3, maintien_accorde_par = $4, modifie_le = $3 WHERE etablissement_id = $1 AND id = $2 AND maintien_demande_le IS NOT NULL AND maintien_accorde_le IS NULL")
            .bind(etab).bind(appel).bind(maintenant).bind(acteur).execute(&mut *tx).await.map_err(db)?.rows_affected();
        if n == 0 {
            return Err(conflit("aucune demande de maintien à enregistrer"));
        }
        let famille = destinataires(&mut tx, etab, f.eleve_id, f.majeur).await?;
        prevenir(
            &mut tx,
            etab,
            "orientation.appel_decide",
            "Le maintien dans la classe d'origine est enregistré sur la fiche de dialogue.",
            f.eleve_id,
            f.id,
            format!("orn-maintien:{appel}"),
            &famille,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Tableur d'une campagne (une ligne par fiche), avec les mêmes droits que le tableau de suivi. Point-virgule,
    /// BOM UTF-8 et formules neutralisées : le fichier s'ouvre directement dans un tableur.
    pub async fn orientation_export_csv_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        campagne: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<String, EntDbError> {
        use crate::voyages::champ_csv;
        let lignes = self
            .orientation_tableau_for_actor(etab, acteur, role, campagne, maintenant)
            .await?;
        let mut s = String::from("\u{feff}Élève;Classe;Vœu 1;Vœu 2;Vœu 3;Avis provisoire;Proposition du conseil;Décision;Date de la décision;Réponse;Appel;Prochaine étape\r\n");
        for l in lignes {
            let f = self
                .orientation_dialogue_fiche_for_actor(etab, acteur, role, l.id, maintenant)
                .await?;
            let voeu = |rang: i16| {
                f.depots
                    .last()
                    .and_then(|d| d.voeux.iter().find(|v| v.rang == rang))
                    .map(|v| v.destination.clone())
                    .unwrap_or_default()
            };
            let avis = |moment: &str| {
                f.avis
                    .iter()
                    .find(|a| a.moment == moment)
                    .map(|a| {
                        let brouillon = if a.publie { "" } else { " (non communiqué)" };
                        format!("{} : {}{brouillon}", a.destination, a.avis)
                    })
                    .unwrap_or_default()
            };
            let decision = f.decision.as_ref();
            let appel = f.appel.as_ref().map(|a| match (&a.issue, a.etat.as_str()) {
                (Some(i), _) if i == "reformation" => {
                    format!("Réformée : {}", a.destination.clone().unwrap_or_default())
                }
                (Some(_), _) => "Décision maintenue".into(),
                (None, "retire") => "Retiré".into(),
                (None, "transmis") => "Transmis à la commission".into(),
                (None, "clos") => "Clos".into(),
                _ => "Ouvert".into(),
            });
            let champs = [
                l.eleve_nom.clone(),
                l.classe.clone().unwrap_or_default(),
                voeu(1),
                voeu(2),
                voeu(3),
                avis("provisoire"),
                avis("proposition"),
                decision.map(|d| d.destination.clone()).unwrap_or_default(),
                decision
                    .map(|d| d.decide_le.format("%d/%m/%Y").to_string())
                    .unwrap_or_default(),
                decision
                    .and_then(|d| d.reponse.as_deref())
                    .map(|r| match r {
                        "accepte" => "Acceptée",
                        "refuse" => "Refusée",
                        "constatee" => "Silence constaté",
                        autre => autre,
                    })
                    .unwrap_or_default()
                    .to_string(),
                appel.unwrap_or_default(),
                l.prochaine_action.clone(),
            ];
            s.push_str(
                &champs
                    .iter()
                    .map(|c| champ_csv(c))
                    .collect::<Vec<_>>()
                    .join(";"),
            );
            s.push_str("\r\n");
        }
        Ok(s)
    }

    /// PDF de la fiche (`fiche`), de la décision (`decision`) ou de la procédure d'appel (`appel`), selon les droits de lecture.
    pub async fn orientation_pdf_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        sorte: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        let f = self
            .orientation_dialogue_fiche_for_actor(etab, acteur, role, id, maintenant)
            .await?;
        let (_, nom_fichier, octets) = pdf_de_la_vue(&f, sorte)?;
        Ok((nom_fichier, octets))
    }
}

/// Le PDF d'une vue : titre, nom du fichier et octets.
pub(crate) fn pdf_de_la_vue(
    f: &FicheDto,
    sorte: &str,
) -> Result<(&'static str, String, Vec<u8>), EntDbError> {
    let lignes = lignes_pdf(f, sorte)?;
    let titre = match sorte {
        "decision" => "Notification de la décision d'orientation",
        "appel" => "Procédure d'appel",
        _ => "Fiche de dialogue",
    };
    let meta = ent_pdf::Meta {
        titre: format!("{titre} - {}", f.eleve_nom),
        ..Default::default()
    };
    Ok((
        titre,
        format!("{sorte}-orientation.pdf"),
        ent_pdf::rendre_lignes(meta, "Document établi par l'établissement", &lignes),
    ))
}

/// Le dossier que la commission d'appel télécharge : fiche de dialogue, décision et appel, filigrané à son nom.
pub(crate) fn pdf_dossier_commission(f: &FicheDto, filigrane: &str) -> Result<Vec<u8>, EntDbError> {
    let mut l = lignes_pdf(f, "appel")?;
    l[0] = "Dossier de la commission d'appel".into();
    for sorte in ["fiche", "decision"] {
        l.push("---".into());
        // La fiche porte l'information des familles et les vœux ; la décision, sa motivation et sa signature.
        let partie = lignes_pdf(f, sorte)?;
        l.push(partie[0].clone());
        l.extend(partie.into_iter().skip(4));
    }
    let meta = ent_pdf::Meta {
        titre: format!("Dossier d'appel - {}", f.eleve_nom),
        ..Default::default()
    };
    let pdf = ent_pdf::rendre_lignes(meta, "Document établi par l'établissement", &l);
    ent_pdf::filigraner(&pdf, filigrane).map_err(|_| conflit("le dossier n'a pas pu être préparé"))
}

/// Les lignes du document demandé ; la première est son titre.
fn lignes_pdf(f: &FicheDto, sorte: &str) -> Result<Vec<String>, EntDbError> {
    let jour = |d: DateTime<Utc>| {
        domain_eleve::horloge::date_paris(d)
            .format("%d/%m/%Y")
            .to_string()
    };
    let mut l = vec![
        String::new(),
        format!(
            "Élève : {}{}",
            f.eleve_nom,
            f.classe
                .as_ref()
                .map(|c| format!(" ({c})"))
                .unwrap_or_default()
        ),
        format!("Campagne : {}", f.campagne),
        "---".into(),
    ];
    if sorte != "appel" {
        if let Some(a) = &f.accompagnement {
            l.push(format!("Accompagnement prévu en cas de redoublement : {a}"));
        }
    }
    match sorte {
        "fiche" => {
            l[0] = "Fiche de dialogue".into();
            l.push(INFORMATION_ORIENTATION.into());
            for d in &f.depots {
                l.push(if d.etape == "demande_definitive" {
                    "Vœux définitifs".into()
                } else {
                    "Vœux provisoires".into()
                });
                for v in &d.voeux {
                    l.push(format!(
                        "{}. {}{}",
                        v.rang,
                        v.destination,
                        v.etablissement_souhaite
                            .as_ref()
                            .map(|e| format!(", {e}"))
                            .unwrap_or_default()
                    ));
                    l.extend(v.reponses.iter().map(|r| format!("    {r}")));
                }
                if let Some(c) = &d.commentaire {
                    l.push(format!("Commentaire de la famille : {c}"));
                }
                l.push(format!(
                    "Signé par {} le {}{}",
                    d.signataire,
                    jour(d.depose_le),
                    if d.papier {
                        " (saisi d'après le formulaire papier)"
                    } else {
                        ""
                    }
                ));
                l.push(String::new());
            }
            if let Some(a) = &f.avis_eleve {
                l.push(format!("Avis de l'élève : {a}"));
            }
            for a in f.avis.iter().filter(|a| a.publie) {
                l.push(format!(
                    "{} : {} — {}{}",
                    if a.moment == "provisoire" {
                        "Avis provisoire du conseil"
                    } else {
                        "Proposition du conseil"
                    },
                    a.destination,
                    a.avis,
                    a.motif
                        .as_ref()
                        .map(|m| format!(". {m}"))
                        .unwrap_or_default()
                ));
            }
            if let Some(d) = &f.decision {
                l.push(String::new());
                l.push(format!(
                    "Décision du chef d'établissement, le {} : {}",
                    jour(d.decide_le),
                    d.destination
                ));
            }
            if let Some(a) = &f.appel {
                match a.issue.as_deref() {
                    Some("reformation") => l.push(format!(
                        "Après appel, la commission réforme la décision : {}",
                        a.destination.clone().unwrap_or_default()
                    )),
                    Some(_) => l.push("Après appel, la commission maintient la décision.".into()),
                    None => {}
                }
            }
        }
        "decision" => {
            let d = f.decision.as_ref().ok_or_else(introuvable)?;
            l[0] = "Notification de la décision d'orientation".into();
            l.push(format!(
                "Décision du chef d'établissement, le {} : {}",
                jour(d.decide_le),
                d.destination
            ));
            if let Some(m) = &d.motif_avenant {
                l.push(format!(
                    "Cet avenant remplace la décision précédente. Motif : {m}"
                ));
            }
            if let Some(m) = &d.motivation {
                l.push(format!("Motivation : {m}"));
            }
            if let Some(s) = &d.signature {
                l.push(format!("Signé : {s}"));
            }
            l.push(match d.ma_limite {
                Some(l) => format!("Vous pouvez accepter ou faire appel jusqu'au {}.", l.format("%d/%m/%Y")),
                None => "Vous pouvez accepter ou faire appel dans le délai indiqué dans la procédure ci-dessous, compté à partir du jour où vous en prenez connaissance.".into(),
            });
            l.push(String::new());
            l.push(f.procedure_appel.clone());
        }
        "appel" => {
            l[0] = "Procédure d'appel".into();
            l.push(f.procedure_appel.clone());
            if let Some(a) = &f.appel {
                l.push(String::new());
                l.push(format!(
                    "Appel reçu le {}.{}",
                    jour(a.demande_le),
                    if a.motif_famille.is_empty() {
                        String::new()
                    } else {
                        format!(" Motif : {}", a.motif_famille)
                    }
                ));
                if let Some(c) = &a.commission {
                    l.push(format!(
                        "Commission : {c}{}",
                        a.commission_le
                            .map(|d| format!(", le {}", d.format("%d/%m/%Y")))
                            .unwrap_or_default()
                    ));
                }
                for m in &a.membres {
                    l.push(format!(
                        "Membre de la commission : {} ({})",
                        m.nom, m.qualite
                    ));
                }
                for p in &a.pieces {
                    l.push(format!(
                        "Pièce : {} ({}){}",
                        p.libelle,
                        p.recue_le
                            .map(|d| format!("reçue le {}", d.format("%d/%m/%Y")))
                            .unwrap_or_else(|| "attendue".into()),
                        if p.sous_pli { ", transmise sous pli" } else { "" }
                    ));
                }
                if let Some(i) = &a.issue {
                    l.push(if i == "reformation" {
                        format!(
                            "La commission réforme la décision : {}",
                            a.destination.clone().unwrap_or_default()
                        )
                    } else {
                        "La commission maintient la décision.".into()
                    });
                }
            }
        }
        _ => return Err(refus("document inconnu")),
    }
    Ok(l)
}

/// La première étape de saisie ouverte à l'instant donné.
pub(crate) fn etape_de_saisie(
    faits: &Faits,
    campagne: Uuid,
    maintenant: DateTime<Utc>,
) -> Option<String> {
    ["demande_definitive", "demande_provisoire"]
        .into_iter()
        .find(|n| {
            faits
                .etape(campagne, n)
                .is_some_and(|(o, f)| o <= maintenant && maintenant <= f)
        })
        .map(str::to_string)
}

fn controler_reponses(questions: &[QuestionDto], v: &VoeuSaisieDto) -> Result<(), EntDbError> {
    for r in &v.reponses {
        let q = questions
            .iter()
            .find(|q| {
                q.id == r.question_id && q.destination_id.is_none_or(|d| d == v.destination_id)
            })
            .ok_or_else(|| refus("question non posée pour ce vœu"))?;
        if q.nature == "texte" {
            if !r.choix.is_empty() {
                return Err(refus("cette question attend un texte"));
            }
        } else if r.texte.as_deref().is_some_and(|t| !t.trim().is_empty())
            || r.choix.iter().any(|c| !q.choix.iter().any(|x| x.id == *c))
        {
            return Err(refus("choix inconnu pour cette question"));
        }
    }
    for q in questions
        .iter()
        .filter(|q| q.destination_id.is_none_or(|d| d == v.destination_id))
    {
        let mut choix: Vec<Uuid> = v
            .reponses
            .iter()
            .filter(|r| r.question_id == q.id)
            .flat_map(|r| r.choix.iter().copied())
            .collect();
        let total = choix.len();
        choix.sort();
        choix.dedup();
        if choix.len() != total {
            return Err(refus("un même choix ne se coche qu'une fois"));
        }
        let donnes = if q.nature == "texte" {
            usize::from(v.reponses.iter().any(|r| {
                r.question_id == q.id && r.texte.as_deref().is_some_and(|t| !t.trim().is_empty())
            }))
        } else {
            total
        };
        if donnes < usize::try_from(q.min_choix).unwrap_or(0)
            || donnes > usize::try_from(q.max_choix).unwrap_or(1)
        {
            return Err(refus("complétez les questions posées sous vos vœux : une réponse manque ou il y en a trop"));
        }
    }
    Ok(())
}

async fn inserer_reponse(
    conn: &mut PgConnection,
    etab: Uuid,
    voeu: Uuid,
    question: Uuid,
    choix: Option<Uuid>,
    texte: Option<String>,
) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO orn_reponse_question (id, etablissement_id, voeu_id, question_id, choix_id, texte) VALUES ($1,$2,$3,$4,$5,$6)")
        .bind(Uuid::new_v4()).bind(etab).bind(voeu).bind(question).bind(choix).bind(texte).execute(conn).await.map_err(db)?;
    Ok(())
}

async fn informer(
    conn: &mut PgConnection,
    etab: Uuid,
    depot: Uuid,
    user: Uuid,
    le: DateTime<Utc>,
) -> Result<(), EntDbError> {
    sqlx::query("INSERT INTO orn_information (id, etablissement_id, depot_id, user_id, informe_le) VALUES ($1,$2,$3,$4,$5) ON CONFLICT (etablissement_id, depot_id, user_id) DO NOTHING")
        .bind(Uuid::new_v4()).bind(etab).bind(depot).bind(user).bind(le).execute(conn).await.map_err(db)?;
    Ok(())
}

async fn fiches_de(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
) -> Result<Vec<Fiche>, EntDbError> {
    let sql =
        format!("{SQL_FICHE} AND f.campagne_id = $2 ORDER BY classe NULLS LAST, e.nom, e.prenom");
    sqlx::query_as(&sql)
        .bind(etab)
        .bind(campagne)
        .fetch_all(conn)
        .await
        .map_err(db)
}

async fn campagne_en_brouillon(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
) -> Result<(), EntDbError> {
    let etat: String = sqlx::query_scalar(
        "SELECT etat FROM orn_campagne WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(campagne)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    if etat != "brouillon" {
        return Err(conflit(
            "la fiche ne se modifie qu'avant l'activation de la campagne",
        ));
    }
    Ok(())
}

async fn destination_de_campagne(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
    destination: Uuid,
) -> Result<(), EntDbError> {
    let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM orn_campagne_destination WHERE etablissement_id = $1 AND campagne_id = $2 AND destination_id = $3)")
        .bind(etab).bind(campagne).bind(destination).fetch_one(conn).await.map_err(db)?;
    if ok {
        Ok(())
    } else {
        Err(refus("destination non proposée dans cette campagne"))
    }
}

/// Le dernier appel non retiré de la fiche, verrouillé : (identifiant, état).
async fn appel_vivant(
    conn: &mut PgConnection,
    etab: Uuid,
    fiche: Uuid,
) -> Result<(Uuid, String), EntDbError> {
    sqlx::query_as("SELECT id, etat FROM orn_appel WHERE etablissement_id = $1 AND fiche_id = $2 AND etat <> 'retire' ORDER BY demande_le DESC LIMIT 1 FOR UPDATE")
        .bind(etab).bind(fiche).fetch_optional(conn).await.map_err(db)?.ok_or_else(introuvable)
}

/// Le maintien dans la classe d'origine n'existe qu'à la fin de la troisième et de la seconde.
async fn palier_maintien(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT c.gabarit_code IN ('college_3e', 'lycee_2nde')
             OR EXISTS (SELECT 1 FROM ent_niveau n WHERE n.etablissement_id = $1 AND n.id = c.niveau_id
                          AND upper(n.code) IN ('3E', '3EME', '2DE', '2NDE', 'SECONDE'))
           FROM orn_campagne c WHERE c.etablissement_id = $1 AND c.id = $2",
    )
    .bind(etab)
    .bind(campagne)
    .fetch_one(conn)
    .await
    .map_err(db)
}

async fn lire_appel(
    conn: &mut PgConnection,
    etab: Uuid,
    fiche: Uuid,
    // Côté famille : seul l'auteur de l'appel en relit le motif. Celui d'un appel sur papier reste à l'établissement.
    famille: Option<Uuid>,
) -> Result<Option<AppelDto>, EntDbError> {
    let a: Option<(Uuid, String, String, DateTime<Utc>, Option<String>, Option<NaiveDate>, Option<String>, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT a.id, a.etat, a.motif_famille, a.demande_le, a.commission, a.commission_le, a.issue, d.libelle, a.observations FROM orn_appel a \
           LEFT JOIN orn_destination d ON d.etablissement_id = a.etablissement_id AND d.id = a.destination_id \
          WHERE a.etablissement_id = $1 AND a.fiche_id = $2 ORDER BY a.demande_le DESC LIMIT 1")
        .bind(etab).bind(fiche).fetch_optional(&mut *conn).await.map_err(db)?;
    let Some(a) = a else { return Ok(None) };
    let pieces: Vec<(Uuid, String, Option<NaiveDate>, bool)> = sqlx::query_as("SELECT id, libelle, recue_le, sous_pli FROM orn_appel_piece WHERE etablissement_id = $1 AND appel_id = $2 ORDER BY cree_le, id")
        .bind(etab).bind(a.0).fetch_all(&mut *conn).await.map_err(db)?;
    let auteur: Option<Uuid> = sqlx::query_scalar(
        "SELECT demande_par FROM orn_appel WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(a.0)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let motif = if famille.is_none_or(|u| auteur == Some(u)) {
        a.2
    } else {
        String::new()
    };
    let maintien: (Option<DateTime<Utc>>, Option<DateTime<Utc>>) = sqlx::query_as(
        "SELECT maintien_demande_le, maintien_accorde_le FROM orn_appel WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(a.0)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    Ok(Some(AppelDto {
        id: a.0,
        etat: a.1,
        motif_famille: motif,
        demande_le: a.3,
        commission: a.4,
        commission_le: a.5,
        issue: a.6,
        destination: a.7,
        observations: a.8,
        membres: if famille.is_none() {
            sqlx::query_as::<_, (Uuid, String, String, Option<String>, Option<DateTime<Utc>>, i64)>("SELECT m.id, m.nom, m.qualite, m.courriel, m.envoye_le, (SELECT count(*) FROM orn_commission_consultation c WHERE c.etablissement_id = m.etablissement_id AND c.membre_id = m.id) FROM orn_commission_membre m WHERE m.etablissement_id = $1 AND m.appel_id = $2 ORDER BY m.cree_le, m.id")
                .bind(etab).bind(a.0).fetch_all(&mut *conn).await.map_err(db)?
                .into_iter().map(|m| MembreCommissionDto { id: m.0, nom: m.1, qualite: m.2, courriel: m.3, envoye_le: m.4, consultations: m.5 }).collect()
        } else {
            Vec::new()
        },
        maintien_demande_le: maintien.0,
        maintien_accorde_le: maintien.1,
        pieces: pieces
            .into_iter()
            .map(|p| PieceAppelDto {
                id: p.0,
                libelle: p.1,
                recue_le: p.2,
                sous_pli: p.3,
            })
            .collect(),
    }))
}

async fn lire_questions(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
) -> Result<Vec<QuestionDto>, EntDbError> {
    let q: Vec<(Uuid, Option<Uuid>, String, String, i16, i16)> = sqlx::query_as(
        "SELECT id, destination_id, nature, libelle, min_choix, max_choix FROM orn_question WHERE etablissement_id = $1 AND campagne_id = $2 ORDER BY ordre, id")
        .bind(etab).bind(campagne).fetch_all(&mut *conn).await.map_err(db)?;
    let ids: Vec<Uuid> = q.iter().map(|x| x.0).collect();
    let c: Vec<(Uuid, Uuid, String)> = sqlx::query_as("SELECT question_id, id, libelle FROM orn_question_choix WHERE etablissement_id = $1 AND question_id = ANY($2) ORDER BY ordre, id")
        .bind(etab).bind(&ids).fetch_all(conn).await.map_err(db)?;
    Ok(q.into_iter()
        .map(
            |(id, destination_id, nature, libelle, min_choix, max_choix)| QuestionDto {
                id,
                destination_id,
                nature,
                libelle,
                min_choix,
                max_choix,
                choix: c
                    .iter()
                    .filter(|x| x.0 == id)
                    .map(|x| ChoixDto {
                        id: x.1,
                        libelle: x.2.clone(),
                    })
                    .collect(),
            },
        )
        .collect())
}

async fn lire_voeux(
    conn: &mut PgConnection,
    etab: Uuid,
    depot: Uuid,
) -> Result<Vec<VoeuDto>, EntDbError> {
    let v: Vec<(Uuid, i16, Uuid, String, Option<String>)> = sqlx::query_as(
        "SELECT v.id, v.rang, v.destination_id, d.libelle, v.etablissement_souhaite FROM orn_voeu v \
           JOIN orn_destination d ON d.etablissement_id = v.etablissement_id AND d.id = v.destination_id WHERE v.etablissement_id = $1 AND v.depot_id = $2 ORDER BY v.rang")
        .bind(etab).bind(depot).fetch_all(&mut *conn).await.map_err(db)?;
    let ids: Vec<Uuid> = v.iter().map(|x| x.0).collect();
    let r: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT r.voeu_id, q.libelle, string_agg(coalesce(c.libelle, r.texte), ', ' ORDER BY c.ordre) FROM orn_reponse_question r \
           JOIN orn_question q ON q.etablissement_id = r.etablissement_id AND q.id = r.question_id \
           LEFT JOIN orn_question_choix c ON c.etablissement_id = r.etablissement_id AND c.id = r.choix_id \
          WHERE r.etablissement_id = $1 AND r.voeu_id = ANY($2) GROUP BY r.voeu_id, q.id, q.libelle, q.ordre ORDER BY q.ordre")
        .bind(etab).bind(&ids).fetch_all(conn).await.map_err(db)?;
    Ok(v.into_iter()
        .map(
            |(id, rang, destination_id, destination, etablissement_souhaite)| VoeuDto {
                rang,
                destination_id,
                destination,
                etablissement_souhaite,
                reponses: r
                    .iter()
                    .filter(|x| x.0 == id)
                    .map(|x| format!("{} : {}", x.1, x.2))
                    .collect(),
            },
        )
        .collect())
}

/// Le texte dont l'empreinte est gardée : tout ce qui est conservé du dépôt, dans un ordre fixe.
pub(crate) const SQL_SOURCE_EMPREINTE: &str = "concat_ws('|', d.id, d.fiche_id, d.etape, d.depose_par, d.signataire, coalesce(d.commentaire, ''), \
    to_char(d.depose_le AT TIME ZONE 'UTC', 'YYYY-MM-DD HH24:MI:SS.US'), \
    (SELECT string_agg(concat_ws(':', v.rang, v.destination_id, v.etablissement_souhaite), ';' ORDER BY v.rang) FROM orn_voeu v WHERE v.etablissement_id = d.etablissement_id AND v.depot_id = d.id), \
    (SELECT string_agg(concat_ws(':', v.rang, r.question_id, r.choix_id, r.texte), ';' ORDER BY v.rang, r.question_id, r.choix_id, r.texte) FROM orn_reponse_question r \
       JOIN orn_voeu v ON v.etablissement_id = r.etablissement_id AND v.id = r.voeu_id WHERE v.etablissement_id = d.etablissement_id AND v.depot_id = d.id))";

#[derive(Clone, Copy)]
enum Signataire {
    Compte(Uuid),
    Personne(Uuid),
}

/// Un PDF de 10 Mo au plus, reçu en base64.
pub(crate) fn octets_pdf(base64_pdf: &str) -> Result<Vec<u8>, EntDbError> {
    let octets = base64::engine::general_purpose::STANDARD
        .decode(base64_pdf.trim())
        .map_err(|_| refus("fichier illisible"))?;
    if !octets.starts_with(b"%PDF") || octets.len() > 10 * 1024 * 1024 {
        return Err(refus("un PDF de 10 Mo au plus est attendu"));
    }
    Ok(octets)
}
