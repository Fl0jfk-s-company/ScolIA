//! Publications, lot AN2a : cycle de vie (§9 de la conception du socle 17).
//!
//! * **Validation à quatre yeux** : l'auteur *soumet* ; une **autre** personne, de portée établissement
//!   (`annonces.publier` sans limite), voit l'aperçu exact et *valide* ou *renvoie* avec un commentaire. Jamais de
//!   validation automatique, jamais l'auteur lui-même (contrainte en base). Obligatoire pour l'établissement entier
//!   ou au-delà de 200 personnes (S17-01) ; la publication directe refuse alors de partir.
//! * **Programmation** : l'auteur confirme l'aperçu et une heure ; à l'heure dite, l'audience est **recalculée** ; si
//!   elle a varié de plus de 5 % ou est devenue vide, la publication attend une reconfirmation (rien ne part).
//! * **Affichage, expiration, épingle** : fin d'affichage facultative ; l'expiration retire du fil, pas de la
//!   liste « reçues » du destinataire ; épingle de 30 jours au plus, deux au plus par destinataire.
//! * **Corrections** : nouvelle version avec motif ; *forme* (rien n'est renvoyé) ou *fond* (avis neutre aux seuls
//!   lecteurs et notifiés, la lecture est à refaire) ; l'ancienne version reste lisible dans l'historique.
//!   Une publication validée ne se corrige pas dans ce lot (elle se retire et se republie : la correction soumise à un
//!   second regard viendra avec AN2b).
//! * L'exécution des échéances (`pub_executer_echeances`) est appelée pour chaque établissement par le planificateur
//!   d'`ent-api`, chaque minute (`pub_echeances_tache`).
use std::collections::BTreeSet;

use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::publication::{
    empreinte_diffusion, empreinte_version, plan_affichage, plan_contenu, plan_epingle, plan_motif, plan_programmation,
    validation_requise, StatutPublication, TypeCorrection, EPINGLES_MAX,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::publications::{
    charger, criteres_de, diffuser, introuvable, journal_pub, refus, vue_de, ApercuPublication, ConfirmationPublication,
    LignePub, PublicationVue, SELECT_PUB,
};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};

pub mod types_pub_an2a {
    pub const PUBLICATION_EXPIREE: &str = "publication.expiree";
    pub const PUBLICATION_CORRIGEE: &str = "publication.corrigee";
}

#[derive(Debug, Clone, Deserialize)]
pub struct ProgrammerPublication {
    pub quand: DateTime<Utc>,
    pub empreinte: String,
    pub nb_destinataires: usize,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CorrectionPublication {
    pub titre: String,
    #[serde(default)]
    pub chapeau: Option<String>,
    pub corps: String,
    /// `forme` ou `fond`.
    pub type_correction: String,
    pub motif: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct VersionVue {
    pub numero: i32,
    pub titre: String,
    pub chapeau: Option<String>,
    pub corps: String,
    pub type_correction: Option<String>,
    pub motif: Option<String>,
    pub cree_par_user_id: Uuid,
    pub cree_le: DateTime<Utc>,
    pub courante: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ActeVue {
    pub acte: String,
    pub acteur_user_id: Uuid,
    pub motif: Option<String>,
    pub le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct HistoriquePublication {
    pub versions: Vec<VersionVue>,
    pub actes: Vec<ActeVue>,
}

/// Ce que l'exécution des échéances a fait.
#[derive(Debug, Clone, Default, Serialize, PartialEq, Eq)]
pub struct RapportEcheances {
    pub publiees: usize,
    pub a_reconfirmer: usize,
    pub expirees: usize,
    /// Publications en échec technique : journalisées, reprises au passage suivant, sans bloquer les autres.
    pub echecs: usize,
}

impl PgEnt {
    // ───────────────────────────── Validation à quatre yeux ─────────────────────────────

    /// Soumet un brouillon (ou une publication renvoyée et corrigée) au second regard.
    pub async fn pub_soumettre_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<PublicationVue, EntDbError> {
        let limite = self.limite_publieur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, id, true).await?;
        if b.auteur != user {
            return Err(introuvable());
        }
        let actuel = StatutPublication::parse(&b.statut).ok_or(EntDbError::ConflitDossier("état inconnu"))?;
        if !actuel.peut_passer_a(StatutPublication::Soumise) {
            return Err(EntDbError::ConflitDossier("seul un brouillon ou une publication renvoyée se soumet"));
        }
        let (a, criteres) = self.calculer_audience_pub(etab, &limite, id, b.public, &mut tx).await?;
        if a.destinataires.is_empty() {
            return Err(EntDbError::SaisieInvalide("aucun destinataire : la publication n'atteindrait personne"));
        }
        let empreinte = empreinte_diffusion(&b.empreinte, &criteres, &a.destinataires);
        sqlx::query(
            "UPDATE ent_pub_publication
                SET statut = 'soumise', soumise_le = now(), soumise_empreinte = $3, renvoi_commentaire = NULL,
                    modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&empreinte)
        .execute(&mut *tx)
        .await?;
        journal_pub(&mut tx, etab, id, "soumise", user, None).await?;
        tx.commit().await?;
        self.pub_vue(etab, id).await
    }

    /// Droit de valider : portée établissement (`annonces.publier` sans limite) et personne distincte de l'auteur.
    async fn valideur(&self, etab: Uuid, user: Uuid, role: &str, auteur: Uuid) -> Result<(), EntDbError> {
        if self.limite_publieur(etab, user, role).await?.is_some() {
            return Err(EntDbError::Forbidden);
        }
        if user == auteur {
            return Err(EntDbError::Forbidden);
        }
        Ok(())
    }

    /// Valide ce qu'on a vu : l'empreinte confirmée doit être celle de l'aperçu recalculé maintenant.
    pub async fn pub_valider_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        conf: ConfirmationPublication,
    ) -> Result<PublicationVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, id, true).await?;
        self.valideur(etab, user, role, b.auteur).await.map_err(|e| match e {
            EntDbError::Forbidden if b.auteur == user => EntDbError::Forbidden,
            e => e,
        })?;
        if b.statut != "soumise" {
            return Err(EntDbError::ConflitDossier("cette publication n'est pas en attente de validation"));
        }
        let (a, criteres) = self.calculer_audience_pub(etab, &None, id, b.public, &mut tx).await?;
        if a.destinataires.is_empty() {
            return Err(EntDbError::SaisieInvalide("aucun destinataire"));
        }
        let nb_users: BTreeSet<Uuid> = a.destinataires.iter().map(|(u, _)| *u).collect();
        let empreinte = empreinte_diffusion(&b.empreinte, &criteres, &a.destinataires);
        if conf.empreinte != empreinte || conf.nb_destinataires != nb_users.len() {
            return Err(EntDbError::ConflitDossier(
                "le texte ou les destinataires ont changé depuis l'aperçu : refaire l'aperçu avant de valider",
            ));
        }
        sqlx::query(
            "UPDATE ent_pub_publication
                SET statut = 'validee', valide_par_user_id = $3, validee_le = now(), validee_version = version_courante,
                    renvoi_commentaire = NULL, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(user)
        .execute(&mut *tx)
        .await?;
        journal_pub(&mut tx, etab, id, "validee", user, None).await?;
        tx.commit().await?;
        self.pub_vue(etab, id).await
    }

    /// Renvoie à l'auteur avec un commentaire obligatoire ; il corrige puis soumet de nouveau.
    pub async fn pub_renvoyer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        commentaire: &str,
    ) -> Result<PublicationVue, EntDbError> {
        let commentaire = plan_motif(commentaire).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, id, true).await?;
        self.valideur(etab, user, role, b.auteur).await?;
        if b.statut != "soumise" {
            return Err(EntDbError::ConflitDossier("cette publication n'est pas en attente de validation"));
        }
        sqlx::query(
            "UPDATE ent_pub_publication SET statut = 'renvoyee', renvoi_commentaire = $3, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&commentaire)
        .execute(&mut *tx)
        .await?;
        journal_pub(&mut tx, etab, id, "renvoyee", user, Some(&commentaire)).await?;
        tx.commit().await?;
        self.pub_vue(etab, id).await
    }

    /// File des publications à valider : visible des valideurs, jamais ses propres soumissions.
    pub async fn pub_a_valider_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<Vec<PublicationVue>, EntDbError> {
        if self.limite_publieur(etab, user, role).await?.is_some() {
            return Err(EntDbError::Forbidden);
        }
        let mut conn = TenantTx::begin(self.pool(), etab).await?;
        let lignes: Vec<LignePub> = sqlx::query_as(&format!(
            "{SELECT_PUB} WHERE p.etablissement_id = $1 AND p.statut = 'soumise' AND p.auteur_user_id <> $2
              ORDER BY p.soumise_le, p.id LIMIT 200"
        ))
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *conn)
        .await?;
        let mut out = Vec::with_capacity(lignes.len());
        for l in lignes {
            let c = criteres_de(&mut conn, etab, l.id).await?;
            out.push(vue_de(l, c));
        }
        Ok(out)
    }

    // ───────────────────────────── Programmation ─────────────────────────────

    /// Programme à une heure : l'auteur confirme l'aperçu (rien n'est écrit chez les destinataires avant l'heure).
    pub async fn pub_programmer_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        p: ProgrammerPublication,
    ) -> Result<PublicationVue, EntDbError> {
        let limite = self.limite_publieur(etab, user, role).await?;
        let quand = plan_programmation(Utc::now(), p.quand).map_err(refus)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, id, true).await?;
        if b.auteur != user {
            return Err(introuvable());
        }
        let reprogrammation = b.statut == "programmee" && b.reconfirmation;
        if !(matches!(b.statut.as_str(), "brouillon" | "validee") || reprogrammation) {
            return Err(EntDbError::ConflitDossier("cette publication ne se programme pas dans son état"));
        }
        let (a, criteres) = self.calculer_audience_pub(etab, &limite, id, b.public, &mut tx).await?;
        let nb_users: BTreeSet<Uuid> = a.destinataires.iter().map(|(u, _)| *u).collect();
        if a.destinataires.is_empty() {
            return Err(EntDbError::SaisieInvalide("aucun destinataire"));
        }
        let empreinte = empreinte_diffusion(&b.empreinte, &criteres, &a.destinataires);
        if p.empreinte != empreinte || p.nb_destinataires != nb_users.len() {
            return Err(EntDbError::ConflitDossier(
                "les destinataires ou le texte ont changé depuis l'aperçu : refaire l'aperçu",
            ));
        }
        if b.valide_par.is_none() && validation_requise(&criteres, nb_users.len()) {
            return Err(EntDbError::ConflitDossier(
                "cette publication touche l'établissement entier ou plus de 200 personnes : la soumettre à validation",
            ));
        }
        sqlx::query(
            "UPDATE ent_pub_publication
                SET statut = 'programmee', programmee_le = $3, programmee_nb_destinataires = $4,
                    reconfirmation_requise = false, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(quand)
        .bind(nb_users.len() as i32)
        .execute(&mut *tx)
        .await?;
        journal_pub(&mut tx, etab, id, "programmee", user, None).await?;
        tx.commit().await?;
        self.pub_vue(etab, id).await
    }

    /// Annule la programmation : retour à « validée » si la publication l'a été, sinon à « brouillon ».
    /// L'auteur le fait ; un valideur de portée établissement aussi.
    pub async fn pub_annuler_programmation_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<PublicationVue, EntDbError> {
        let limite = self.limite_publieur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, id, true).await?;
        if b.auteur != user && limite.is_some() {
            return Err(introuvable());
        }
        if b.statut != "programmee" {
            return Err(EntDbError::ConflitDossier("cette publication n'est pas programmée"));
        }
        let retour = if b.valide_par.is_some() { "validee" } else { "brouillon" };
        sqlx::query(
            "UPDATE ent_pub_publication
                SET statut = $3, programmee_le = NULL, programmee_nb_destinataires = NULL,
                    reconfirmation_requise = false, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(retour)
        .execute(&mut *tx)
        .await?;
        journal_pub(&mut tx, etab, id, "programmation_annulee", user, None).await?;
        tx.commit().await?;
        self.pub_vue(etab, id).await
    }

    // ───────────────────────────── Échéances (ordonnanceur) ─────────────────────────────

    /// Publie les programmées échues (aperçu recalculé : variation de plus de 5 % ou audience vide → reconfirmation,
    /// rien ne part) et fait expirer les publications dont l'affichage est fini. Sans contexte de requête : l'acteur est
    /// l'auteur de la publication.
    pub async fn pub_executer_echeances(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
        jour: NaiveDate,
    ) -> Result<RapportEcheances, EntDbError> {
        let mut rapport = RapportEcheances::default();
        let dues: Vec<(Uuid,)> = {
            let mut conn = TenantTx::begin(self.pool(), etab).await?;
            sqlx::query_as(
                "SELECT id FROM ent_pub_publication
                  WHERE etablissement_id = $1 AND statut = 'programmee' AND NOT reconfirmation_requise
                    AND programmee_le <= $2
                  ORDER BY programmee_le, id LIMIT 200",
            )
            .bind(etab)
            .bind(maintenant)
            .fetch_all(&mut *conn)
            .await?
        };
        for (id,) in dues {
            match self.executer_une_programmee(etab, id, maintenant).await {
                Ok(true) => rapport.publiees += 1,
                Ok(false) => rapport.a_reconfirmer += 1,
                Err(e) => {
                    rapport.echecs += 1;
                    tracing::warn!(%etab, publication = %id, error = %e, "publication programmée non partie : reprise au prochain passage");
                }
            }
        }
        let expirees: Vec<(Uuid, Uuid)> = {
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            let rows: Vec<(Uuid, Uuid)> = sqlx::query_as(
                "UPDATE ent_pub_publication
                    SET statut = 'expiree', expiree_le = $2, epinglee_jusqu_au = NULL, modifie_le = now()
                  WHERE etablissement_id = $1 AND statut = 'publiee'
                    AND affichage_jusqu_au IS NOT NULL AND affichage_jusqu_au < $3
              RETURNING id, auteur_user_id",
            )
            .bind(etab)
            .bind(maintenant)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await?;
            for (id, auteur) in &rows {
                journal_pub(&mut tx, etab, *id, "expiree", *auteur, None).await?;
                crate::accords_service::publier_evt(
                    &mut tx,
                    etab,
                    types_pub_an2a::PUBLICATION_EXPIREE,
                    *id,
                    None,
                    *auteur,
                    serde_json::json!({ "publication_id": id }),
                )
                .await?;
            }
            tx.commit().await?;
            rows
        };
        rapport.expirees = expirees.len();
        Ok(rapport)
    }

    /// Tâche de fond : échéances des publications de **tous** les établissements à l'instant fourni, au jour de chacun.
    /// Un établissement en échec n'empêche pas les suivants. Idempotente.
    pub async fn pub_echeances_tache(&self, maintenant: DateTime<Utc>) -> Result<RapportEcheances, EntDbError> {
        let etabs = etablissements_systeme(self.pool(), ContexteSysteme::JobPlanifie("publications_echeances")).await?;
        let mut total = RapportEcheances::default();
        for etab in etabs {
            let r = match self.aujourdhui_etablissement(etab).await {
                Ok(jour) => self.pub_executer_echeances(etab, maintenant, jour).await,
                Err(e) => Err(e),
            };
            match r {
                Ok(r) => {
                    total.publiees += r.publiees;
                    total.a_reconfirmer += r.a_reconfirmer;
                    total.expirees += r.expirees;
                    total.echecs += r.echecs;
                }
                Err(e) => {
                    total.echecs += 1;
                    tracing::warn!(%etab, error = %e, "échéances des publications non exécutées pour un établissement");
                }
            }
        }
        Ok(total)
    }

    /// `true` si la publication est partie, `false` si elle attend une reconfirmation.
    async fn executer_une_programmee(&self, etab: Uuid, id: Uuid, maintenant: DateTime<Utc>) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, id, true).await?;
        if b.statut != "programmee" || b.reconfirmation {
            return Ok(false);
        }
        let (prevu, due): (Option<i32>, Option<DateTime<Utc>>) = sqlx::query_as(
            "SELECT programmee_nb_destinataires, programmee_le FROM ent_pub_publication
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        if due.is_none_or(|d| d > maintenant) {
            return Ok(false);
        }
        // Droit et portée de l'auteur AU MOMENT de l'envoi (un auteur sorti ou limité ne publie plus au-delà).
        let role: Option<(String,)> =
            sqlx::query_as("SELECT role FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2")
                .bind(etab)
                .bind(b.auteur)
                .fetch_optional(&mut *tx)
                .await?;
        let resolu = match role {
            None => None,
            Some((role,)) => match self.limite_publieur(etab, b.auteur, &role).await {
                Ok(limite) => Some(limite),
                Err(EntDbError::Forbidden) => None,
                Err(e) => return Err(e),
            },
        };
        let calcul = match resolu {
            None => None,
            Some(limite) => match self.calculer_audience_pub(etab, &limite, id, b.public, &mut tx).await {
                Ok(c) => Some(c),
                Err(EntDbError::Forbidden | EntDbError::SaisieInvalide(_)) => None,
                Err(e) => return Err(e),
            },
        };
        let tenir = calcul.as_ref().is_some_and(|(a, criteres)| {
            let nb: BTreeSet<Uuid> = a.destinataires.iter().map(|(u, _)| *u).collect();
            !a.destinataires.is_empty()
                && !domain_eleve::publication::variation_depasse(prevu.unwrap_or(0).max(0) as usize, nb.len())
                && (b.valide_par.is_some() || !validation_requise(criteres, nb.len()))
        });
        if !tenir {
            sqlx::query(
                "UPDATE ent_pub_publication SET reconfirmation_requise = true, modifie_le = now()
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await?;
            journal_pub(&mut tx, etab, id, "reconfirmation_requise", b.auteur, Some("audience ou droits changés")).await?;
            tx.commit().await?;
            return Ok(false);
        }
        let (a, _) = calcul.expect("audience calculée");
        diffuser(&mut tx, etab, id, b.version, b.auteur, &a).await?;
        tx.commit().await?;
        Ok(true)
    }

    // ───────────────────────────── Affichage, épingle ─────────────────────────────

    /// Fin d'affichage (ou aucune, avec `None`) : l'auteur, ou une personne de portée établissement.
    pub async fn pub_regler_affichage_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        jusqu_au: Option<NaiveDate>,
    ) -> Result<PublicationVue, EntDbError> {
        let limite = self.limite_publieur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, id, true).await?;
        if b.auteur != user && (limite.is_some() || matches!(b.statut.as_str(), "brouillon" | "renvoyee")) {
            return Err(introuvable());
        }
        if matches!(b.statut.as_str(), "retiree" | "expiree" | "archivee") {
            return Err(EntDbError::ConflitDossier("cette publication n'est plus affichée"));
        }
        let jusqu_au = match jusqu_au {
            None => None,
            Some(j) => {
                let (aujourdhui,): (NaiveDate,) =
                    sqlx::query_as("SELECT ent_aujourdhui_etab($1)").bind(etab).fetch_one(&mut *tx).await?;
                Some(plan_affichage(aujourdhui, j).map_err(refus)?)
            }
        };
        sqlx::query(
            "UPDATE ent_pub_publication SET affichage_jusqu_au = $3, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(jusqu_au)
        .execute(&mut *tx)
        .await?;
        journal_pub(&mut tx, etab, id, "affichage_regle", user, None).await?;
        tx.commit().await?;
        self.pub_vue(etab, id).await
    }

    /// Épingle (jusqu'à une date, 30 jours au plus) ou désépingle (`None`). Deux épingles au plus par destinataire.
    pub async fn pub_epingler_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        jusqu_au: Option<NaiveDate>,
    ) -> Result<PublicationVue, EntDbError> {
        let limite = self.limite_publieur(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, id, true).await?;
        if b.auteur != user && limite.is_some() {
            return Err(introuvable());
        }
        if b.statut != "publiee" {
            return Err(EntDbError::ConflitDossier("seule une publication en ligne s'épingle"));
        }
        let (aujourdhui,): (NaiveDate,) =
            sqlx::query_as("SELECT ent_aujourdhui_etab($1)").bind(etab).fetch_one(&mut *tx).await?;
        let fin = match jusqu_au {
            None => None,
            Some(j) => Some(plan_epingle(aujourdhui, j).map_err(refus)?),
        };
        if fin.is_some() {
            // Le destinataire qui en verrait déjà deux autres n'en verrait pas une troisième en tête.
            let (pire,): (Option<i64>,) = sqlx::query_as(
                "SELECT max(n) FROM (
                    SELECT d.user_id, count(DISTINCT p2.id) AS n
                      FROM ent_pub_destinataire d
                      JOIN ent_pub_destinataire d2 ON d2.etablissement_id = d.etablissement_id AND d2.user_id = d.user_id
                                                  AND d2.publication_id <> d.publication_id AND d2.retire_le IS NULL
                      JOIN ent_pub_publication p2 ON p2.etablissement_id = d2.etablissement_id AND p2.id = d2.publication_id
                                                 AND p2.statut = 'publiee' AND p2.epinglee_jusqu_au >= $3
                     WHERE d.etablissement_id = $1 AND d.publication_id = $2 AND d.retire_le IS NULL
                     GROUP BY d.user_id) t",
            )
            .bind(etab)
            .bind(id)
            .bind(aujourdhui)
            .fetch_one(&mut *tx)
            .await?;
            if pire.unwrap_or(0) >= EPINGLES_MAX {
                return Err(EntDbError::ConflitDossier(
                    "deux publications sont déjà épinglées pour une partie de ce public : en désépingler une",
                ));
            }
        }
        sqlx::query(
            "UPDATE ent_pub_publication SET epinglee_jusqu_au = $3, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(fin)
        .execute(&mut *tx)
        .await?;
        journal_pub(&mut tx, etab, id, if fin.is_some() { "epinglee" } else { "desepinglee" }, user, None).await?;
        tx.commit().await?;
        self.pub_vue(etab, id).await
    }

    // ───────────────────────────── Corrections et historique ─────────────────────────────

    /// Correction après publication : nouvelle version, motif obligatoire. *Fond* : avis neutre aux seuls lecteurs et
    /// notifiés ; *forme* : rien n'est renvoyé. Critères et public ne changent pas (le retrait puis une nouvelle
    /// publication servent à cela).
    pub async fn pub_corriger_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
        c: CorrectionPublication,
    ) -> Result<PublicationVue, EntDbError> {
        self.limite_publieur(etab, user, role).await?;
        let type_ = TypeCorrection::parse(&c.type_correction)
            .ok_or(EntDbError::SaisieInvalide("type de correction : forme ou fond"))?;
        let motif = plan_motif(&c.motif).map_err(refus)?;
        let (titre, chapeau, corps) = plan_contenu(&c.titre, c.chapeau.as_deref(), &c.corps).map_err(refus)?;
        let empreinte = empreinte_version(&titre, chapeau.as_deref(), &corps);
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let b = charger(&mut tx, etab, id, true).await?;
        if b.auteur != user {
            return Err(introuvable());
        }
        if b.statut != "publiee" {
            return Err(EntDbError::ConflitDossier("seule une publication en ligne se corrige"));
        }
        if b.valide_par.is_some() {
            return Err(EntDbError::ConflitDossier(
                "une publication validée ne se corrige pas seule : la retirer et en publier une nouvelle",
            ));
        }
        if empreinte == b.empreinte {
            return Err(EntDbError::SaisieInvalide("la correction ne change rien au texte"));
        }
        let numero = b.version + 1;
        sqlx::query(
            "INSERT INTO ent_pub_version
                (id, etablissement_id, publication_id, numero, titre, chapeau, corps, empreinte, type_correction, motif,
                 cree_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(numero)
        .bind(&titre)
        .bind(&chapeau)
        .bind(&corps)
        .bind(&empreinte)
        .bind(type_.as_str())
        .bind(&motif)
        .bind(user)
        .execute(&mut *tx)
        .await?;
        sqlx::query(
            "UPDATE ent_pub_publication SET version_courante = $3, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(numero)
        .execute(&mut *tx)
        .await?;
        journal_pub(&mut tx, etab, id, "corrigee", user, Some(&motif)).await?;
        let evt = crate::accords_service::publier_evt(
            &mut tx,
            etab,
            types_pub_an2a::PUBLICATION_CORRIGEE,
            id,
            None,
            user,
            serde_json::json!({ "publication_id": id, "version": numero, "type": type_.as_str() }),
        )
        .await?;
        if type_ == TypeCorrection::Fond {
            // Les seuls lecteurs et notifiés : ceux qui n'ont rien vu n'ont rien à rectifier.
            let cibles: Vec<(Uuid, Option<Uuid>, bool)> = sqlx::query_as(
                "SELECT DISTINCT d.user_id, d.eleve_id,
                        EXISTS (SELECT 1 FROM ent_eleve_compte ec
                                 WHERE ec.etablissement_id = d.etablissement_id AND ec.user_id = d.user_id) AS compte_eleve
                   FROM ent_pub_destinataire d
                  WHERE d.etablissement_id = $1 AND d.publication_id = $2 AND d.retire_le IS NULL
                    AND (EXISTS (SELECT 1 FROM ent_pub_lecture l
                                  WHERE l.etablissement_id = d.etablissement_id AND l.publication_id = d.publication_id
                                    AND l.user_id = d.user_id)
                         OR EXISTS (SELECT 1 FROM ent_notification_envoi n
                                     WHERE n.etablissement_id = d.etablissement_id AND n.source_type = 'systeme'
                                       AND n.source_id = d.publication_id AND n.destinataire_user_id = d.user_id
                                       AND n.statut <> 'annule'))",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await?;
            let maintenant = Utc::now();
            let mut vus: BTreeSet<Uuid> = BTreeSet::new();
            for (u, e, compte_eleve) in cibles {
                if !vus.insert(u) {
                    continue;
                }
                notifier_personne(
                    &mut tx,
                    EnvoiAPlanifier {
                        etablissement_id: etab,
                        user_id: u,
                        kind: "annonce",
                        titre: "Information corrigée",
                        corps: "Une information que vous avez reçue a été corrigée, à relire dans l'ENT.",
                        eleve_id: e,
                        notification_id: None,
                        source_type: "systeme",
                        source_id: id,
                        cle_dedup: format!("pubcorr:{id}:{numero}"),
                        droit_requis: if compte_eleve { None } else { Some("lien") },
                        regroupable: false,
                        canaux_voulus: &["email", "push"],
                    },
                    evt,
                    maintenant,
                )
                .await?;
            }
        }
        tx.commit().await?;
        self.pub_vue(etab, id).await
    }

    /// Historique : toutes les versions (l'ancienne reste lisible) et le journal des actes. Mêmes règles de
    /// visibilité que la publication elle-même (brouillon et renvoi : l'auteur seul).
    pub async fn pub_historique_for_actor(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<HistoriquePublication, EntDbError> {
        let (vue, _) = self.pub_visible_historique(etab, user, role, id).await?;
        let mut conn = TenantTx::begin(self.pool(), etab).await?;
        let versions: Vec<(i32, String, Option<String>, String, Option<String>, Option<String>, Uuid, DateTime<Utc>)> =
            sqlx::query_as(
                "SELECT numero, titre, chapeau, corps, type_correction, motif, cree_par_user_id, cree_le
                   FROM ent_pub_version WHERE etablissement_id = $1 AND publication_id = $2 ORDER BY numero",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *conn)
            .await?;
        let actes: Vec<(String, Uuid, Option<String>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT acte, acteur_user_id, motif, le FROM ent_pub_journal
              WHERE etablissement_id = $1 AND publication_id = $2 AND acte <> 'lue' ORDER BY le, id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *conn)
        .await?;
        Ok(HistoriquePublication {
            versions: versions
                .into_iter()
                .map(|(numero, titre, chapeau, corps, type_correction, motif, cree_par_user_id, cree_le)| VersionVue {
                    courante: numero == vue.version,
                    numero,
                    titre,
                    chapeau,
                    corps,
                    type_correction,
                    motif,
                    cree_par_user_id,
                    cree_le,
                })
                .collect(),
            actes: actes
                .into_iter()
                .map(|(acte, acteur_user_id, motif, le)| ActeVue { acte, acteur_user_id, motif, le })
                .collect(),
        })
    }
}

impl PgEnt {
    async fn pub_visible_historique(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(PublicationVue, ()), EntDbError> {
        let v = self.pub_lire_une_for_actor(etab, user, role, id).await?;
        Ok((v, ()))
    }
}

/// Aperçu exposé aux valideurs : même type que celui de l'auteur.
pub type ApercuAValider = ApercuPublication;
