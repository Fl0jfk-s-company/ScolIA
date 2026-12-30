//! Socle 22 (compétences), lot C2, première partie : positionnements d'observation historisés (`22_COMPETENCES.md` §17.2
//! CMP-125, CMP-128, CMP-129 ; §18 R-C1, R-C5, R-C6, R-C7, R-C17). Migration 2444.
//!
//! Un positionnement est un **jugement daté** d'un professeur sur un élément d'une version **publiée** du référentiel :
//!
//! - il ne s'écrase ni ne se supprime : corriger crée une **version** (l'ancienne valeur va à l'historique, par déclencheur),
//!   annuler est un état daté avec un **motif codé** (R-C1) ;
//! - ses niveaux sont ceux de l'échelle de l'année du niveau de l'élève (maîtrise par défaut, atteinte si l'établissement l'a
//!   choisie) ; **aucun statut n'est converti en niveau** : « absent » et « dispensé » ne se saisissent pas ici, ils viennent
//!   du résultat de l'évaluation (21, R-C5) ; « non évalué » et « non évaluable » se saisissent, sans niveau ;
//! - un élément retiré n'est plus proposé (R-C17) mais reste lisible partout où il a été positionné ;
//! - rien n'est lu de la famille ni de l'élève avant la **publication du bulletin de la période** du positionnement (R-C6) ;
//!   la famille lit en mots, avec le libellé famille, et avec le droit `voir_notes` de son lien (R-C7) ;
//! - une période arrêtée ne se modifie plus par cette voie (la demande de correction viendra avec la suite du lot).
//!
//! Droit : `competences.evaluer` (le droit historique de saisie des compétences, sur les élèves que l'acteur enseigne). Les
//! sources « évaluation » (colonnes de la grille du 21), « import », « reprise » et « PFMP » viennent avec leurs lots.

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_events::{AggregateKind, MetierEventDraft};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::evaluations_v1::{verrouiller_etat_classe_tx, PeriodeEleve};
use crate::outbox::Publier;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::sante_s2c::jour_etab;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const POSITIONNEMENTS_SAISIS: &str = "competences.positionnements_saisis";
    pub const POSITIONNEMENT_MODIFIE: &str = "competences.positionnement_modifie";
    pub const POSITIONNEMENT_ANNULE: &str = "competences.positionnement_annule";
}

const LISTE_MAX: i64 = 1000;

#[derive(Debug, Clone, Deserialize)]
pub struct Positionner {
    pub eleve_id: Uuid,
    pub element_id: Uuid,
    /// Défaut : le jour de l'établissement. Jamais dans le futur.
    pub date: Option<NaiveDate>,
    /// `positionne`, `non_evalue` ou `non_evaluable`.
    pub statut: String,
    /// Code du niveau de l'échelle de l'année (ex. `satisfaisante`) ; obligatoire pour `positionne`, interdit sinon.
    pub niveau: Option<String>,
    /// Motif **interne** d'un « non évaluable » (CC-17) : obligatoire pour `non_evaluable`, interdit sinon, jamais montré à la
    /// famille ni à l'élève. Codes : [`MOTIFS_NON_EVALUABLE`].
    #[serde(default)]
    pub motif: Option<String>,
}

/// Motifs codés d'un « non évaluable » (lot C7a, migration 2451).
pub const MOTIFS_NON_EVALUABLE: [&str; 3] = ["allophone_premiere_annee", "adaptation_dispositif", "autre"];

#[derive(Debug, Clone, Serialize)]
pub struct PositionnementVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub element_id: Uuid,
    pub element_code: String,
    /// Libellé famille pour la famille et l'élève, libellé officiel pour le personnel (qui voit aussi le libellé famille).
    pub element_libelle: String,
    pub composante: Option<String>,
    pub date: NaiveDate,
    pub statut: String,
    pub niveau_code: Option<String>,
    pub niveau_libelle: Option<String>,
    /// Échelle sur laquelle le niveau est exprimé (`maitrise`, `atteinte`, `cecrl`, `lsl`, `acquis`…).
    pub echelle_code: Option<String>,
    /// Motif interne d'un « non évaluable » : personnel seulement (CC-17).
    pub motif_non_evaluable: Option<String>,
    pub source: String,
    pub version: i32,
    pub auteur_user_id: Option<Uuid>,
    pub publie: bool,
    pub annule_le: Option<DateTime<Utc>>,
    pub element_retire: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct VersionPositionnement {
    pub version: i32,
    pub statut: String,
    pub niveau_code: Option<String>,
    pub auteur_user_id: Uuid,
    pub saisi_le: DateTime<Utc>,
    pub remplace_le: DateTime<Utc>,
}

pub(crate) const MOTIFS: [&str; 4] = ["erreur_saisie", "mauvais_eleve", "mauvais_element", "autre"];

impl PgEnt {
    /// Saisit ou corrige le positionnement d'observation d'un élève sur un élément (CMP-125, CMP-128). Le même auteur, pour le
    /// même élève, le même élément et la même date, **corrige** son positionnement (nouvelle version) au lieu d'en créer un.
    pub async fn competences_positionner_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, cmd: Positionner) -> Result<PositionnementVue, EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        // Un professeur qui peut évaluer l'élève positionne partout ; le coordonnateur d'un dispositif positionne **seulement**
        // les élèves de son dispositif, **seulement** sur des éléments adaptés (lot C7b, CMP-136).
        let direct = self.autoriser_eleve(etab, acteur, role, Action::CompetencesEvaluer, cmd.eleve_id).await?;
        // R-C5 : « absent » et « dispensé » viennent de l'évaluation du 21 ; on ne les saisit pas ici.
        if !["positionne", "non_evalue", "non_evaluable"].contains(&cmd.statut.as_str()) {
            return Err(refus(RefusMetier::Invalide, "statut de positionnement inconnu (absent et dispensé viennent de l'évaluation)"));
        }
        if (cmd.statut == "positionne") != cmd.niveau.is_some() {
            return Err(refus(RefusMetier::Invalide, "un niveau si et seulement si l'élève est positionné (aucun statut n'est converti en niveau)"));
        }
        match (cmd.statut.as_str(), cmd.motif.as_deref()) {
            ("non_evaluable", Some(m)) if MOTIFS_NON_EVALUABLE.contains(&m) => {}
            ("non_evaluable", _) => return Err(refus(RefusMetier::Invalide, "un « non évaluable » porte un motif interne codé (allophone_premiere_annee, adaptation_dispositif, autre)")),
            (_, Some(_)) => return Err(refus(RefusMetier::Invalide, "le motif ne s'applique qu'à un « non évaluable »")),
            _ => {}
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !direct && !crate::competences_c7b::coordonne_l_eleve(&mut tx, etab, acteur, cmd.eleve_id).await? {
            return Err(EntDbError::Forbidden);
        }
        let jour = jour_etab(&mut tx, etab).await?;
        let date = cmd.date.unwrap_or(jour);
        if date > jour {
            return Err(refus(RefusMetier::Invalide, "un positionnement n'est pas daté dans le futur"));
        }
        let eleve: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(cmd.eleve_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        if eleve.is_none() {
            return Err(introuvable());
        }
        c2_exiger_periode_ouverte(&mut tx, etab, cmd.eleve_id, cmd.eleve_id, date).await?;
        // L'élément : version publiée, non retiré, pas un simple bloc de regroupement.
        let element: Option<(String, bool)> = sqlx::query_as(
            "SELECT e.nature, e.adapte FROM cmp_element e JOIN cmp_referentiel_version v ON v.etablissement_id = e.etablissement_id AND v.id = e.version_id
              WHERE e.etablissement_id = $1 AND e.id = $2 AND e.retire_le IS NULL AND v.etat = 'publiee'",
        )
        .bind(etab)
        .bind(cmd.element_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (nature, adapte) = element.ok_or_else(|| refus(RefusMetier::Conflit, "élément inconnu, retiré ou d'une version non publiée"))?;
        if !direct && !adapte {
            return Err(EntDbError::Forbidden);
        }
        if nature == "bloc" {
            return Err(refus(RefusMetier::Invalide, "un bloc de regroupement ne se positionne pas : positionnez ses éléments"));
        }
        let niveau_id = match cmd.niveau.as_deref() {
            None => None,
            Some(code) => {
                let echelle = c2_echelle_de_l_element(&mut tx, etab, cmd.element_id, cmd.eleve_id, date).await?;
                let n: Option<(Uuid,)> = sqlx::query_as(
                    "SELECT n.id FROM ref_cmp_echelle_niveau n JOIN ref_cmp_echelle e ON e.id = n.echelle_id WHERE e.code = $1 AND n.code = $2",
                )
                .bind(&echelle)
                .bind(code.trim())
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                Some(n.ok_or_else(|| refus(RefusMetier::Invalide, "niveau inconnu pour l'échelle de l'année de cet élève"))?.0)
            }
        };
        let vivant = sqlx::query(
            "SELECT id, version FROM cmp_positionnement
              WHERE etablissement_id = $1 AND eleve_id = $2 AND element_id = $3 AND date_positionnement = $4
                AND auteur_user_id = $5 AND source = 'observation' AND annule_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(cmd.eleve_id)
        .bind(cmd.element_id)
        .bind(date)
        .bind(acteur)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (id, type_evt) = match vivant {
            Some(r) => {
                let (id, v): (Uuid, i32) = (r.get("id"), r.get::<i32, _>("version") + 1);
                sqlx::query("UPDATE cmp_positionnement SET niveau_id = $3, statut = $4, version = $5, motif_non_evaluable_code = $6, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(id)
                    .bind(niveau_id)
                    .bind(&cmd.statut)
                    .bind(v)
                    .bind(cmd.motif.as_deref())
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                (id, types::POSITIONNEMENT_MODIFIE)
            }
            None => {
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO cmp_positionnement (id, etablissement_id, eleve_id, element_id, date_positionnement, niveau_id, statut, source, auteur_user_id, motif_non_evaluable_code)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, 'observation', $8, $9)",
                )
                .bind(id)
                .bind(etab)
                .bind(cmd.eleve_id)
                .bind(cmd.element_id)
                .bind(date)
                .bind(niveau_id)
                .bind(&cmd.statut)
                .bind(acteur)
                .bind(cmd.motif.as_deref())
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                (id, types::POSITIONNEMENTS_SAISIS)
            }
        };
        c2_evenement(&mut tx, etab, type_evt, id, cmd.eleve_id, acteur).await?;
        let v = c2_vue(&mut tx, etab, id, true).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// CMP-131 : la direction corrige un positionnement, même d'une période arrêtée, avec un motif écrit. L'ancienne valeur
    /// reste à l'historique ; le bulletin publié, lui, ne change pas.
    #[allow(clippy::too_many_arguments)]
    pub async fn competences_positionnement_corriger_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        statut: &str,
        niveau: Option<&str>,
        motif: &str,
    ) -> Result<PositionnementVue, EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Admin | Role::Direction)) {
            return Err(EntDbError::Forbidden);
        }
        let motif = motif.trim();
        if !(3..=300).contains(&motif.chars().count()) {
            return Err(refus(RefusMetier::Invalide, "écrivez le motif de la correction (3 à 300 caractères)"));
        }
        if !["positionne", "non_evalue"].contains(&statut) || (statut == "positionne") != niveau.is_some() {
            return Err(refus(RefusMetier::Invalide, "choisissez un niveau, ou « non évalué » sans niveau"));
        }
        let (eleve_id, _) = self.c2_autoriser_sur_positionnement(etab, acteur, role, id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ligne = sqlx::query("SELECT element_id, date_positionnement, annule_le FROM cmp_positionnement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if ligne.get::<Option<DateTime<Utc>>, _>("annule_le").is_some() {
            return Err(refus(RefusMetier::Conflit, "positionnement annulé : saisissez-en un nouveau"));
        }
        let niveau_id = match niveau {
            None => None,
            Some(code) => {
                let echelle = c2_echelle_de_l_element(&mut tx, etab, ligne.get("element_id"), eleve_id, ligne.get("date_positionnement")).await?;
                let n: Option<(Uuid,)> = sqlx::query_as(
                    "SELECT n.id FROM ref_cmp_echelle_niveau n JOIN ref_cmp_echelle e ON e.id = n.echelle_id WHERE e.code = $1 AND n.code = $2",
                )
                .bind(&echelle)
                .bind(code.trim())
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                Some(n.ok_or_else(|| refus(RefusMetier::Invalide, "niveau inconnu pour l'échelle de l'année de cet élève"))?.0)
            }
        };
        sqlx::query(
            "UPDATE cmp_positionnement SET niveau_id = $3, statut = $4, motif_non_evaluable_code = NULL, version = version + 1,
                    correction_motif = $5, correction_par = $6, correction_le = now(), modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(niveau_id)
        .bind(statut)
        .bind(motif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        c2_evenement(&mut tx, etab, types::POSITIONNEMENT_MODIFIE, id, eleve_id, acteur).await?;
        let v = c2_vue(&mut tx, etab, id, true).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Annule un positionnement avec un motif codé (CMP-129) : jamais supprimé. Son auteur, ou la direction.
    pub async fn competences_positionnement_annuler_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid, motif: &str) -> Result<PositionnementVue, EntDbError> {
        if !MOTIFS.contains(&motif) {
            return Err(refus(RefusMetier::Invalide, "motif d'annulation inconnu"));
        }
        let (eleve_id, conservee) = self.c2_autoriser_sur_positionnement(etab, acteur, role, id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ligne = sqlx::query("SELECT auteur_user_id, date_positionnement, annule_le FROM cmp_positionnement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let (auteur, date): (Uuid, NaiveDate) = (ligne.get("auteur_user_id"), ligne.get("date_positionnement"));
        let direction = matches!(Role::parse(role), Some(Role::Admin | Role::Direction));
        if auteur != acteur && !direction {
            return Err(EntDbError::Forbidden);
        }
        if ligne.get::<Option<DateTime<Utc>>, _>("annule_le").is_some() {
            return Err(refus(RefusMetier::Conflit, "positionnement déjà annulé"));
        }
        c2_exiger_periode_ouverte(&mut tx, etab, conservee, eleve_id, date).await?;
        sqlx::query("UPDATE cmp_positionnement SET annule_le = now(), annule_par = $3, motif_annulation_code = $4, version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .bind(motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        c2_evenement(&mut tx, etab, types::POSITIONNEMENT_ANNULE, id, eleve_id, acteur).await?;
        let v = c2_vue(&mut tx, etab, id, true).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Fiche de l'élève d'un positionnement et fiche conservée (après fusion), si l'acteur peut évaluer la conservée.
    /// L'existence d'un positionnement n'est jamais révélée aux autres.
    async fn c2_autoriser_sur_positionnement(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<(Uuid, Uuid), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve: Option<Uuid> = sqlx::query_scalar("SELECT eleve_id FROM cmp_positionnement WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let eleve = eleve.ok_or_else(introuvable)?;
        let conservee = c2_fiche_conservee(&mut tx, etab, eleve).await?;
        tx.commit().await.map_err(db)?;
        if !Role::parse(role).is_some_and(|r| r.is_staff()) || !self.autoriser_eleve(etab, acteur, role, Action::CompetencesEvaluer, conservee).await? {
            return Err(introuvable());
        }
        Ok((eleve, conservee))
    }

    /// Positionnements d'un élève, fiches absorbées comprises. Le détail est réservé (§15.2) à qui peut évaluer l'élève
    /// (professeurs, direction) et au coordonnateur de son dispositif : ni CPE ni secrétariat sans ce droit. Ils voient tout
    /// (annulés compris, marqués) ; le motif interne n'est montré qu'à son auteur et à la direction. La famille et
    /// l'élève lisent **seulement** ce qui est publié (bulletin de la période publié ou publication explicite), non annulé, avec
    /// le libellé famille, et avec le droit `voir_notes` du lien (R-C6, R-C7).
    pub async fn competences_positionnements_eleve_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, eleve_id: Uuid, element_id: Option<Uuid>) -> Result<Vec<PositionnementVue>, EntDbError> {
        self.c2_positionnements_eleve(etab, acteur, role, eleve_id, element_id, false).await
    }

    /// CMP-149 : ce que la famille lira une fois tout publié (libellé famille, ni auteur, ni motif interne, ni annulé).
    /// Réservé au personnel qui peut évaluer l'élève ; rien n'est publié par cette lecture.
    pub async fn competences_apercu_famille_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, eleve_id: Uuid) -> Result<Vec<PositionnementVue>, EntDbError> {
        if !Role::parse(role).ok_or(EntDbError::Forbidden)?.is_staff() {
            return Err(EntDbError::Forbidden);
        }
        self.c2_positionnements_eleve(etab, acteur, role, eleve_id, None, true).await
    }

    async fn c2_positionnements_eleve(&self, etab: Uuid, acteur: Uuid, role: &str, eleve_id: Uuid, element_id: Option<Uuid>, apercu: bool) -> Result<Vec<PositionnementVue>, EntDbError> {
        let parsed = Role::parse(role).ok_or(EntDbError::Forbidden)?;
        let personnel = parsed.is_staff();
        let direction = matches!(parsed, Role::Admin | Role::Direction);
        let permis = if personnel {
            self.autoriser_eleve(etab, acteur, role, Action::CompetencesEvaluer, eleve_id).await?
        } else {
            self.actor_can_read_notes(etab, acteur, role, eleve_id).await?
        };
        let publiees = if personnel { None } else { Some(self.periodes_publiees_famille(etab, eleve_id).await?) };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !permis && !(personnel && crate::competences_c7b::coordonne_l_eleve(&mut tx, etab, acteur, eleve_id).await?) {
            return Err(EntDbError::Forbidden);
        }
        let ids: Vec<(Uuid, Uuid, NaiveDate, Option<DateTime<Utc>>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT id, eleve_id, date_positionnement, publie_le, annule_le FROM cmp_positionnement
              WHERE etablissement_id = $1 AND eleve_id IN (SELECT eva_fiches_de_l_eleve($1, $2)) AND ($3::uuid IS NULL OR element_id = $3)
              ORDER BY date_positionnement DESC, cree_le DESC, id LIMIT $4",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(element_id)
        .bind(LISTE_MAX)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (id, fiche, date, publie_le, annule_le) in ids {
            if let Some(publiees) = &publiees {
                if annule_le.is_some() {
                    continue;
                }
                if publie_le.is_none() && !c2_evaluation_publiee(&mut tx, etab, id).await? && !c2_periode_publiee(&mut tx, etab, eleve_id, fiche, date, publiees).await? {
                    continue;
                }
            }
            if apercu && annule_le.is_some() {
                continue;
            }
            let mut v = c2_vue(&mut tx, etab, id, personnel && !apercu).await?;
            if !direction && v.auteur_user_id != Some(acteur) {
                v.motif_non_evaluable = None;
            }
            out.push(v);
        }
        Ok(out)
    }

    /// Historique des valeurs successives d'un positionnement (R-C1), pour le personnel qui peut évaluer l'élève.
    pub async fn competences_positionnement_historique_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, id: Uuid) -> Result<Vec<VersionPositionnement>, EntDbError> {
        self.c2_autoriser_sur_positionnement(etab, acteur, role, id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT h.version, h.statut, n.code AS niveau_code, h.auteur_user_id, h.saisi_le, h.remplace_le
               FROM cmp_positionnement_historique h LEFT JOIN ref_cmp_echelle_niveau n ON n.id = h.niveau_id
              WHERE h.etablissement_id = $1 AND h.positionnement_id = $2 ORDER BY h.version",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| VersionPositionnement {
                version: r.get("version"),
                statut: r.get("statut"),
                niveau_code: r.get("niveau_code"),
                auteur_user_id: r.get("auteur_user_id"),
                saisi_le: r.get("saisi_le"),
                remplace_le: r.get("remplace_le"),
            })
            .collect())
    }
}

/// Fiche dans laquelle `eleve` a été fusionné (elle-même sinon).
async fn c2_fiche_conservee(conn: &mut PgConnection, etab: Uuid, eleve: Uuid) -> Result<Uuid, EntDbError> {
    sqlx::query_scalar(
        "WITH RECURSIVE f(id, n) AS (
             SELECT $2::uuid, 0
             UNION ALL
             SELECT e.fusionne_dans, f.n + 1 FROM ent_eleve e JOIN f ON e.id = f.id
              WHERE e.etablissement_id = $1 AND e.fusionne_dans IS NOT NULL AND f.n < 10)
         SELECT id FROM f ORDER BY n DESC LIMIT 1",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// Classe et période d'un positionnement, règle unique de l'écriture et de la lecture : la période de la périodisation de la
/// classe de l'élève à cette date (semestres ou trimestres). La classe est celle de la fiche conservée, à défaut celle de la
/// fiche d'origine `fiche`.
async fn c2_classe_et_periode(conn: &mut PgConnection, etab: Uuid, eleve: Uuid, fiche: Uuid, date: NaiveDate) -> Result<Option<(Uuid, Uuid)>, EntDbError> {
    let classe: Option<Uuid> = sqlx::query_scalar("SELECT COALESCE(eva_classe_rattachement($1, $2, $4, $4), eva_classe_rattachement($1, $3, $4, $4))")
        .bind(etab)
        .bind(eleve)
        .bind(fiche)
        .bind(date)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    let Some(classe) = classe else { return Ok(None) };
    let periode: Option<Option<Uuid>> = sqlx::query_scalar(
        "SELECT ent_periode_choisir(c.etablissement_id, ent_periodisation_pour_classe(c.etablissement_id, c.id), $3, $3, c.annee_id)
           FROM ent_classe c WHERE c.etablissement_id = $1 AND c.id = $2",
    )
    .bind(etab)
    .bind(classe)
    .bind(date)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(periode.flatten().map(|p| (classe, p)))
}

/// Positionnement porté par une évaluation publiée (§4.4, R-C6) : publié avec elle ; un retrait la remasque.
async fn c2_evaluation_publiee(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM cmp_positionnement p JOIN eva_evaluation e ON e.etablissement_id = p.etablissement_id AND e.id = p.evaluation_id
          WHERE p.etablissement_id = $1 AND p.id = $2 AND e.publiee_le IS NOT NULL AND e.etat = 'ouverte')",
    )
    .bind(etab)
    .bind(id)
    .fetch_one(conn)
    .await
    .map_err(db)
}

/// La famille peut-elle lire un positionnement de cette date ? Oui si une période de notes publiée contient la date **et**
/// désigne, pour la classe, la période de l'écriture. Sans classe ni périodisation : la première période qui contient la date.
async fn c2_periode_publiee(conn: &mut PgConnection, etab: Uuid, eleve: Uuid, fiche: Uuid, date: NaiveDate, publiees: &std::collections::HashSet<Uuid>) -> Result<bool, EntDbError> {
    let notes: Vec<Uuid> = match c2_classe_et_periode(conn, etab, eleve, fiche, date).await? {
        Some((classe, periode)) => sqlx::query_scalar(
            "SELECT id FROM ent_note_periode WHERE etablissement_id = $1 AND $2 BETWEEN date_debut AND date_fin
                AND ent_periode_de_note_pour_classe($1, id, $3) = $4",
        )
        .bind(etab)
        .bind(date)
        .bind(classe)
        .bind(periode)
        .fetch_all(conn)
        .await
        .map_err(db)?,
        None => sqlx::query_scalar("SELECT id FROM ent_note_periode WHERE etablissement_id = $1 AND $2 BETWEEN date_debut AND date_fin ORDER BY date_debut LIMIT 1")
            .bind(etab)
            .bind(date)
            .fetch_all(conn)
            .await
            .map_err(db)?,
    };
    Ok(notes.iter().any(|p| publiees.contains(p)))
}

/// Une période arrêtée ne se modifie plus par cette voie (la demande de correction viendra avec la suite du lot). La période
/// est celle de [`c2_classe_et_periode`], et son état est lu verrouillé.
pub(crate) async fn c2_exiger_periode_ouverte(tx: &mut TenantTx<'_>, etab: Uuid, eleve: Uuid, fiche: Uuid, date: NaiveDate) -> Result<(), EntDbError> {
    let Some((classe, periode_id)) = c2_classe_et_periode(tx, etab, eleve, fiche, date).await? else { return Ok(()) };
    let p = PeriodeEleve { classe_id: classe, periode_id, etat: "ouverte".into(), date_arret_effective: None };
    if verrouiller_etat_classe_tx(tx, etab, p).await?.etat != "ouverte" {
        return Err(refus(RefusMetier::Conflit, "période arrêtée : le positionnement ne se modifie plus (demande de correction à la direction)"));
    }
    Ok(())
}

/// État de la période de notes `periode_note` pour la classe (machine d'états du socle 21, `eva_periode_etat`) ; `None` = sans
/// période. Pour une écriture : l'état de la classe est verrouillé jusqu'à la fin de la transaction.
pub(crate) async fn c_etat_periode_verrouille(tx: &mut TenantTx<'_>, etab: Uuid, periode_note: Uuid, classe: Uuid) -> Result<Option<String>, EntDbError> {
    let periode: Option<Uuid> = sqlx::query_scalar("SELECT ent_periode_de_note_pour_classe($1, $2, $3)")
        .bind(etab)
        .bind(periode_note)
        .bind(classe)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
    let Some(periode_id) = periode else { return Ok(None) };
    let p = PeriodeEleve { classe_id: classe, periode_id, etat: "ouverte".into(), date_arret_effective: None };
    Ok(Some(verrouiller_etat_classe_tx(tx, etab, p).await?.etat))
}

/// Échelle de positionnement d'un élément : celle que le référentiel lui impose (CECRL, LSL, acquis : lot C7a), à défaut
/// celle de l'année du niveau de l'élève.
pub(crate) async fn c2_echelle_de_l_element(conn: &mut PgConnection, etab: Uuid, element_id: Uuid, eleve_id: Uuid, date: NaiveDate) -> Result<String, EntDbError> {
    let propre: Option<String> = sqlx::query_scalar("SELECT echelle_code FROM cmp_element_echelle WHERE etablissement_id = $1 AND element_id = $2")
        .bind(etab)
        .bind(element_id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
    match propre {
        Some(e) => Ok(e),
        None => c2_echelle_de_l_eleve(conn, etab, eleve_id, date).await,
    }
}

/// Échelle de positionnement de l'année du niveau de l'élève à cette date : celle choisie par l'établissement
/// (`cmp_parametre_annee`), à défaut « maîtrise ».
pub(crate) async fn c2_echelle_de_l_eleve(conn: &mut PgConnection, etab: Uuid, eleve_id: Uuid, date: NaiveDate) -> Result<String, EntDbError> {
    let classe: Option<Uuid> = sqlx::query_scalar("SELECT eva_classe_rattachement($1, $2, $3, $3)")
        .bind(etab)
        .bind(eleve_id)
        .bind(date)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    let Some(classe) = classe else { return Ok("maitrise".into()) };
    let echelle: Option<(String,)> = sqlx::query_as(
        "SELECT p.echelle_code FROM ent_classe c
           JOIN cmp_parametre_annee p ON p.etablissement_id = c.etablissement_id AND p.annee_id = c.annee_id AND p.niveau_id = c.niveau_id
          WHERE c.etablissement_id = $1 AND c.id = $2",
    )
    .bind(etab)
    .bind(classe)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(echelle.map(|(e,)| e).unwrap_or_else(|| "maitrise".into()))
}

pub(crate) async fn c2_evenement(conn: &mut PgConnection, etab: Uuid, type_name: &str, id: Uuid, eleve: Uuid, acteur: Uuid) -> Result<(), EntDbError> {
    conn.publier(MetierEventDraft {
        etablissement_id: etab,
        type_name: type_name.to_string(),
        aggregate: AggregateKind::Competence,
        aggregate_id: id,
        eleve_id: Some(eleve),
        // Enveloppe neutre : l'identifiant seulement, ni le niveau ni le libellé.
        payload: serde_json::json!({ "id": id }),
        actor_user_id: Some(acteur.to_string()),
    })
    .await?;
    Ok(())
}

async fn c2_vue(conn: &mut PgConnection, etab: Uuid, id: Uuid, personnel: bool) -> Result<PositionnementVue, EntDbError> {
    let r = sqlx::query(
        "SELECT p.id, p.eleve_id, p.element_id, p.date_positionnement, p.statut, p.source, p.version, p.auteur_user_id,
                p.publie_le, p.annule_le, p.motif_non_evaluable_code, ech.code AS echelle_code, e.code AS element_code, e.libelle_officiel, e.libelle_famille, e.retire_le,
                c.code AS composante, n.code AS niveau_code, n.libelle AS niveau_libelle
           FROM cmp_positionnement p
           JOIN cmp_element e ON e.etablissement_id = p.etablissement_id AND e.id = p.element_id
           LEFT JOIN ref_cmp_composante c ON c.id = e.composante_id
           LEFT JOIN ref_cmp_echelle_niveau n ON n.id = p.niveau_id
           LEFT JOIN ref_cmp_echelle ech ON ech.id = n.echelle_id
          WHERE p.etablissement_id = $1 AND p.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    let famille: Option<String> = r.get("libelle_famille");
    let officiel: String = r.get("libelle_officiel");
    Ok(PositionnementVue {
        id: r.get("id"),
        eleve_id: r.get("eleve_id"),
        element_id: r.get("element_id"),
        element_code: r.get("element_code"),
        // La famille et l'élève lisent le libellé famille (à défaut l'officiel) ; le personnel, l'officiel.
        element_libelle: if personnel { officiel } else { famille.unwrap_or(officiel) },
        composante: r.get("composante"),
        date: r.get("date_positionnement"),
        statut: r.get("statut"),
        niveau_code: r.get("niveau_code"),
        niveau_libelle: r.get("niveau_libelle"),
        echelle_code: r.get("echelle_code"),
        // Le motif d'un « non évaluable » est interne (CC-17) : jamais montré à la famille ni à l'élève.
        motif_non_evaluable: if personnel { r.get("motif_non_evaluable_code") } else { None },
        source: r.get("source"),
        version: r.get("version"),
        // L'auteur n'est pas montré à la famille ni à l'élève.
        auteur_user_id: personnel.then(|| r.get("auteur_user_id")),
        publie: r.get::<Option<DateTime<Utc>>, _>("publie_le").is_some(),
        annule_le: r.get("annule_le"),
        element_retire: r.get::<Option<DateTime<Utc>>, _>("retire_le").is_some(),
    })
}
