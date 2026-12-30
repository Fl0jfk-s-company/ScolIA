//! Socle 51, lot PBA2 : **unités post-bac** (section de BTS, CPGE, UFA, CFA), modèle d'apprentissage porté par l'unité (R-PBA1),
//! CFA partenaires, sous-publics (groupes d'apprentis ou de scolaires) et périodisation par année. Conception :
//! `docs/socles/51_POST_BAC_APPRENTISSAGE.md` §6, §20.1 (PBA-100, 101, 106, 107, 108).
//!
//! * Une UFA est en M1 et exige un CFA partenaire ; un CFA est en M2 (numéro de déclaration d'activité de 11 chiffres) ; une
//!   section de BTS ou de CPGE n'a de modèle que si elle accueille des apprentis. Les règles sont aussi des contraintes de base.
//! * Tout changement d'une unité laisse une ligne au journal en ajout seul.
//! * [`PgEnt::postbac_effectifs`] compte, un jour donné, les élèves affectés aux groupes d'une unité par statut daté (PBA1).
//! Droit : `postbac.unites` (aucun rôle par défaut), établissement seulement.

use crate::facturation_comptes::siret_valide;
use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::NaiveDate;
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

pub const NATURES_UNITE: [&str; 4] = ["section_bts", "cpge", "ufa", "cfa"];
pub const MODELES: [&str; 2] = ["m1_ufa", "m2_cfa"];
pub const NATURES_SOUS_PUBLIC: [&str; 3] = ["apprentis", "scolaires", "mixte"];
pub const MODES_PERIODISATION: [&str; 2] = ["semestres", "trimestres"];

#[derive(Debug, Clone)]
pub struct NouveauCfa {
    pub raison_sociale: String,
    pub siret: String,
    pub uai: Option<String>,
    pub contact_nom: Option<String>,
    pub contact_courriel: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct CfaPartenaire {
    pub id: Uuid,
    pub raison_sociale: String,
    pub siret: String,
    pub uai: Option<String>,
    pub contact_nom: Option<String>,
    pub contact_courriel: Option<String>,
    pub archive: bool,
}

#[derive(Debug, Clone)]
pub struct NouvelleUnite {
    pub nature: String,
    pub code: String,
    pub libelle: String,
    pub formation_code: Option<String>,
    /// Modèle d'apprentissage : imposé par la nature pour une UFA (M1) et un CFA (M2), facultatif pour une section.
    pub modele: Option<String>,
    pub cfa_partenaire_id: Option<Uuid>,
    pub numero_declaration_activite: Option<String>,
    pub du: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct UnitePostbac {
    pub id: Uuid,
    pub nature: String,
    pub code: String,
    pub libelle: String,
    pub formation_code: Option<String>,
    pub modele: Option<String>,
    pub cfa_partenaire_id: Option<Uuid>,
    pub convention_objet_id: Option<Uuid>,
    pub numero_declaration_activite: Option<String>,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct SousPublic {
    pub id: Uuid,
    pub unite_id: Uuid,
    pub groupe_id: Uuid,
    pub nature: String,
}

/// Effectif d'une unité un jour donné, par statut daté (un élève sans statut daté est compté « scolaire », R-PBA2).
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct EffectifStatut {
    pub statut: String,
    pub effectif: i64,
}

const COLONNES_UNITE: &str =
    "id, nature, code, libelle, formation_code, modele, cfa_partenaire_id, convention_objet_id, numero_declaration_activite, du, au";

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn erreur_ecriture(e: sqlx::Error) -> EntDbError {
    match &e {
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => {
            conflit("ce code, ce SIRET ou ce rattachement existe déjà")
        }
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23514") => {
            refus("valeur refusée (format, modèle ou dates)")
        }
        _ => db(e),
    }
}

fn vide_en_none(s: &Option<String>) -> Option<String> {
    s.as_ref()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

impl PgEnt {
    /// Lecture des unités et des CFA : la coordination d'un BTS ou d'une CPGE choisit son unité sans pouvoir en créer.
    async fn unites_lire(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        for a in [
            Action::PostbacUnites,
            Action::PostbacBts,
            Action::PostbacCpge,
            Action::PostbacCredits,
        ] {
            if self.a_action_etablissement(etab, acteur, role, a).await? {
                return Ok(());
            }
        }
        Err(EntDbError::Forbidden)
    }

    async fn unites_exiger(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::PostbacUnites)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Déclare un CFA partenaire (SIRET à clé de Luhn valide, unique dans l'établissement).
    pub async fn cfa_declarer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: &NouveauCfa,
    ) -> Result<Uuid, EntDbError> {
        self.unites_exiger(etab, acteur, role).await?;
        if !siret_valide(&n.siret) {
            return Err(refus("SIRET invalide (14 chiffres, clé de Luhn)"));
        }
        let uai = vide_en_none(&n.uai).map(|u| u.to_uppercase());
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_cfa_partenaire (id, etablissement_id, raison_sociale, siret, uai, contact_nom, contact_courriel, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(n.raison_sociale.trim())
        .bind(&n.siret)
        .bind(uai)
        .bind(vide_en_none(&n.contact_nom))
        .bind(vide_en_none(&n.contact_courriel))
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn cfa_lister(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<CfaPartenaire>, EntDbError> {
        self.unites_lire(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, CfaPartenaire>(
            "SELECT id, raison_sociale, siret, uai, contact_nom, contact_courriel, archive_le IS NOT NULL AS archive \
             FROM ent_cfa_partenaire WHERE etablissement_id = $1 ORDER BY raison_sociale, id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// PBA-100 : crée une unité. Une UFA est en M1 et cite son CFA partenaire ; un CFA est en M2 ; une section de BTS ou de CPGE
    /// peut porter un modèle si elle accueille des apprentis.
    pub async fn unite_creer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: &NouvelleUnite,
    ) -> Result<Uuid, EntDbError> {
        self.unites_exiger(etab, acteur, role).await?;
        if !NATURES_UNITE.contains(&n.nature.as_str()) {
            return Err(refus("nature d'unité inconnue"));
        }
        let modele = match (n.nature.as_str(), n.modele.as_deref()) {
            ("ufa", None | Some("m1_ufa")) => Some("m1_ufa"),
            ("cfa", None | Some("m2_cfa")) => Some("m2_cfa"),
            ("ufa", _) => return Err(refus("une UFA est en modèle M1")),
            ("cfa", _) => return Err(refus("un CFA est en modèle M2")),
            (_, None) => None,
            (_, Some(m)) if MODELES.contains(&m) => {
                Some(if m == "m1_ufa" { "m1_ufa" } else { "m2_cfa" })
            }
            _ => return Err(refus("modèle d'apprentissage inconnu")),
        };
        if modele == Some("m1_ufa") && n.cfa_partenaire_id.is_none() {
            return Err(refus("une unité en M1 cite son CFA partenaire"));
        }
        if modele != Some("m1_ufa") && n.cfa_partenaire_id.is_some() {
            return Err(refus("un CFA partenaire n'a de sens qu'en M1"));
        }
        let nda = vide_en_none(&n.numero_declaration_activite);
        if nda.is_some() && modele != Some("m2_cfa") {
            return Err(refus(
                "le numéro de déclaration d'activité est celui d'un établissement CFA (M2)",
            ));
        }
        let code = n.code.trim().to_uppercase();
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_postbac_unite (id, etablissement_id, nature, code, libelle, formation_code, modele, cfa_partenaire_id, \
             numero_declaration_activite, du, cree_par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(id)
        .bind(etab)
        .bind(&n.nature)
        .bind(&code)
        .bind(n.libelle.trim())
        .bind(vide_en_none(&n.formation_code))
        .bind(modele)
        .bind(n.cfa_partenaire_id)
        .bind(nda)
        .bind(n.du)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::unite_journaliser(&mut tx, etab, id, acteur, "creee", Some(&code)).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    async fn unite_journaliser(
        tx: &mut TenantTx<'static>,
        etab: Uuid,
        unite: Uuid,
        acteur: Uuid,
        action: &str,
        detail: Option<&str>,
    ) -> Result<(), EntDbError> {
        sqlx::query(
            "INSERT INTO ent_postbac_unite_journal (id, etablissement_id, unite_id, acteur_user_id, action, detail) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(unite)
        .bind(acteur)
        .bind(action)
        .bind(detail)
        .execute(&mut **tx)
        .await
        .map_err(db)?;
        Ok(())
    }

    pub async fn unite_lister(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<UnitePostbac>, EntDbError> {
        self.unites_lire(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, UnitePostbac>(&format!(
            "SELECT {COLONNES_UNITE} FROM ent_postbac_unite WHERE etablissement_id = $1 ORDER BY au IS NOT NULL, code"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// PBA-101 : change le CFA partenaire d'une unité en M1 et, si elle est donnée, la pièce de la convention (référence de
    /// document, jamais son contenu). Une unité qui n'est pas en M1, ou fermée, refuse.
    pub async fn unite_cfa_partenaire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Uuid,
        cfa: Uuid,
        convention_objet: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        self.unites_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let Some((modele, au)): Option<(Option<String>, Option<NaiveDate>)> =
            sqlx::query_as("SELECT modele, au FROM ent_postbac_unite WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab)
                .bind(unite)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
        else {
            return Err(introuvable());
        };
        if modele.as_deref() != Some("m1_ufa") {
            return Err(refus("seule une unité en M1 a un CFA partenaire"));
        }
        if au.is_some() {
            return Err(conflit("unité fermée"));
        }
        sqlx::query("UPDATE ent_postbac_unite SET cfa_partenaire_id = $3, convention_objet_id = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(unite)
            .bind(cfa)
            .bind(convention_objet)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
        Self::unite_journaliser(&mut tx, etab, unite, acteur, "cfa_partenaire", None).await?;
        if convention_objet.is_some() {
            Self::unite_journaliser(&mut tx, etab, unite, acteur, "convention", None).await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ferme une unité à une date postérieure à son ouverture. Ses groupes et ses contrats restent lisibles.
    pub async fn unite_fermer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Uuid,
        au: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.unites_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_postbac_unite SET au = $3 WHERE etablissement_id = $1 AND id = $2 AND au IS NULL",
        )
        .bind(etab)
        .bind(unite)
        .bind(au)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        Self::unite_journaliser(
            &mut tx,
            etab,
            unite,
            acteur,
            "fermee",
            Some(&au.to_string()),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PBA-106 : rattache un groupe à une unité, avec la nature du sous-public. Un groupe n'appartient qu'à une unité ; le
    /// rattachement se corrige par [`PgEnt::postbac_sous_public_retirer`] puis un nouveau rattachement.
    pub async fn postbac_sous_public_rattacher(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Uuid,
        groupe: Uuid,
        nature: &str,
    ) -> Result<Uuid, EntDbError> {
        self.unites_exiger(etab, acteur, role).await?;
        if !NATURES_SOUS_PUBLIC.contains(&nature) {
            return Err(refus(
                "nature de sous-public inconnue (apprentis, scolaires ou mixte)",
            ));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ferme: Option<(Option<NaiveDate>,)> = sqlx::query_as(
            "SELECT au FROM ent_postbac_unite WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(unite)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match ferme {
            None => return Err(introuvable()),
            Some((Some(_),)) => return Err(conflit("unité fermée")),
            _ => {}
        }
        sqlx::query(
            "INSERT INTO ent_postbac_sous_public (id, etablissement_id, unite_id, groupe_id, nature, cree_par_user_id) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(etab)
        .bind(unite)
        .bind(groupe)
        .bind(nature)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn postbac_sous_public_retirer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.unites_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "DELETE FROM ent_postbac_sous_public WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn postbac_sous_publics(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Uuid,
    ) -> Result<Vec<SousPublic>, EntDbError> {
        self.unites_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, SousPublic>(
            "SELECT id, unite_id, groupe_id, nature FROM ent_postbac_sous_public WHERE etablissement_id = $1 AND unite_id = $2 ORDER BY cree_le, id",
        )
        .bind(etab)
        .bind(unite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// PBA-107 : choisit la périodisation (semestres ou trimestres) d'une unité pour une année ; elle se corrige tant que
    /// l'on veut, chaque décision remplaçant la précédente.
    pub async fn postbac_periodisation_choisir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Uuid,
        annee: Uuid,
        mode: &str,
    ) -> Result<(), EntDbError> {
        self.unites_exiger(etab, acteur, role).await?;
        if !MODES_PERIODISATION.contains(&mode) {
            return Err(refus("périodisation inconnue (semestres ou trimestres)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_postbac_periodisation (etablissement_id, unite_id, annee_id, mode, decide_par_user_id) VALUES ($1,$2,$3,$4,$5) \
             ON CONFLICT (unite_id, annee_id) DO UPDATE SET mode = EXCLUDED.mode, decide_par_user_id = EXCLUDED.decide_par_user_id, decide_le = now()",
        )
        .bind(etab)
        .bind(unite)
        .bind(annee)
        .bind(mode)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn postbac_periodisation(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Uuid,
        annee: Uuid,
    ) -> Result<Option<String>, EntDbError> {
        self.unites_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(String,)> = sqlx::query_as(
            "SELECT mode FROM ent_postbac_periodisation WHERE etablissement_id = $1 AND unite_id = $2 AND annee_id = $3",
        )
        .bind(etab)
        .bind(unite)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(r.map(|(m,)| m))
    }

    /// PBA-108 : effectifs d'une unité au `jour`, par statut daté. Un élève affecté à plusieurs groupes de l'unité compte une fois.
    pub async fn postbac_effectifs(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<EffectifStatut>, EntDbError> {
        self.unites_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, EffectifStatut>(
            "SELECT COALESCE(s.statut, 'scolaire') AS statut, count(*)::bigint AS effectif FROM ( \
                 SELECT DISTINCT a.eleve_id FROM ent_affectation a \
                 JOIN ent_postbac_sous_public sp ON sp.etablissement_id = a.etablissement_id AND sp.groupe_id = a.groupe_id \
                 WHERE a.etablissement_id = $1 AND sp.unite_id = $2 AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3) \
             ) e LEFT JOIN ent_eleve_statut s ON s.etablissement_id = $1 AND s.eleve_id = e.eleve_id AND s.du <= $3 AND (s.au IS NULL OR s.au > $3) \
             GROUP BY 1 ORDER BY 1",
        )
        .bind(etab)
        .bind(unite)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }
}
