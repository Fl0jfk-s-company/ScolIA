//! Socle 51, lot PBA9 : **suivi de l'apprenti en entreprise** : visites (confirmées par le maître d'apprentissage via son lien),
//! **livret** versionné (maître, formateur, apprenti), **entretiens tripartites** signés par trois, **alertes** de risque de
//! rupture. Conception : `docs/socles/51_POST_BAC_APPRENTISSAGE.md` §14.2, §20.8 ; R-PBA16, R-PBA17, R-PBA18, R-PBA40.
//!
//! * Le maître d'apprentissage n'a pas de compte : il agit par son **lien** (jeton haché, révocable, journalisé, PBA7). Par ce lien
//!   il ne voit **que** le livret, ses visites et ses entretiens (R-PBA17) : jamais les notes, la santé ni les alertes internes.
//! * Le livret est en **ajout seul** : chaque saisie est une version ; la valeur courante est la dernière par élément et par rôle.
//! * Un entretien reste un **brouillon** tant qu'il n'a pas ses trois signatures (apprenti, maître, formateur) ; dès la première
//!   signature son compte rendu est figé (déclencheur de 3031).
//! * L'IA peut **proposer** un compte rendu de visite ; le formateur le valide (R-PBA40) : le drapeau `assiste_ia` en garde la trace.

use crate::cahier_c3::{decouper_jeton, empreinte};
use crate::internat_nuit::{conflit, db, refus};
use crate::postbac_pba7::ETATS_OUVERTS;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Visite {
    pub id: Uuid,
    pub contrat_id: Uuid,
    pub prevue_le: DateTime<Utc>,
    pub lieu: Option<String>,
    pub formateur_user_id: Uuid,
    pub etat: String,
    pub confirmee_le: Option<DateTime<Utc>>,
    pub realisee_le: Option<NaiveDate>,
    pub compte_rendu: Option<String>,
    pub assiste_ia: bool,
}

const COLS_VISITE: &str = "id, contrat_id, prevue_le, lieu, formateur_user_id, etat, confirmee_le, realisee_le, compte_rendu, \
                           compte_rendu_propose_ia AS assiste_ia";

/// Ce que le maître d'apprentissage voit d'une visite : jamais le compte rendu du formateur.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct VisiteVueMaitre {
    pub id: Uuid,
    pub prevue_le: DateTime<Utc>,
    pub lieu: Option<String>,
    pub etat: String,
    pub confirmee_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct LigneLivret {
    pub id: Uuid,
    pub element_code: String,
    pub element_libelle: String,
    pub observe_le: NaiveDate,
    pub role: String,
    pub appreciation: String,
    pub niveau: Option<i16>,
    pub cree_le: DateTime<Utc>,
}

const COLS_LIVRET: &str =
    "id, element_code, element_libelle, observe_le, role, appreciation, niveau, cree_le";

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Entretien {
    pub id: Uuid,
    pub contrat_id: Uuid,
    pub tenu_le: NaiveDate,
    pub compte_rendu: String,
    pub signe_apprenti_le: Option<DateTime<Utc>>,
    pub signe_maitre_le: Option<DateTime<Utc>>,
    pub signe_formateur_le: Option<DateTime<Utc>>,
}

impl Entretien {
    /// « signe » seulement avec les trois signatures ; sinon « brouillon ».
    pub fn etat(&self) -> &'static str {
        if self.signe_apprenti_le.is_some()
            && self.signe_maitre_le.is_some()
            && self.signe_formateur_le.is_some()
        {
            "signe"
        } else {
            "brouillon"
        }
    }
}

const COLS_ENTRETIEN: &str =
    "id, contrat_id, tenu_le, compte_rendu, signe_apprenti_le, signe_maitre_le, signe_formateur_le";

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Alerte {
    pub id: Uuid,
    pub contrat_id: Uuid,
    pub a: DateTime<Utc>,
    pub nature: String,
    pub description: String,
    pub traitee_le: Option<DateTime<Utc>>,
    pub traitement: Option<String>,
}

const COLS_ALERTE: &str = "id, contrat_id, a, nature, description, traitee_le, traitement";

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct ContratSuivi {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub diplome_code: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub etat: String,
}

/// Un contrat vu par l'apprenti : ses visites (sans compte rendu du formateur) et ses entretiens.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MonContrat {
    pub id: Uuid,
    pub diplome_code: String,
    pub debut: NaiveDate,
    pub fin: NaiveDate,
    pub etat: String,
    pub visites: Vec<VisiteVueMaitre>,
    /// L'entretien et « signé par moi ».
    pub entretiens: Vec<(Entretien, bool)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoleLivret {
    Formateur,
    Apprenti,
}

impl RoleLivret {
    fn code(self) -> &'static str {
        match self {
            RoleLivret::Formateur => "formateur",
            RoleLivret::Apprenti => "apprenti",
        }
    }
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn texte(v: &str, max: usize, msg: &'static str) -> Result<String, EntDbError> {
    let t = v.trim();
    if t.is_empty() || t.chars().count() > max {
        return Err(refus(msg));
    }
    Ok(t.to_string())
}

fn controler_niveau(niveau: Option<i16>) -> Result<(), EntDbError> {
    match niveau {
        Some(n) if !(1..=4).contains(&n) => Err(refus("niveau d'acquisition de 1 à 4")),
        _ => Ok(()),
    }
}

/// Résultat de la résolution d'un lien employeur.
pub(crate) struct LienResolu {
    pub(crate) etab: Uuid,
    pub(crate) lien: Uuid,
    pub(crate) contrat: Uuid,
}

impl PgEnt {
    async fn livret_exiger(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::ApprentissageLivret)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Le contrat existe dans l'établissement et n'est pas clos (on ne suit pas un contrat rompu ou terminé).
    async fn contrat_ouvert(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        contrat: Uuid,
    ) -> Result<(), EntDbError> {
        let r: Option<(String,)> = sqlx::query_as(
            "SELECT etat FROM ent_apprentissage_contrat WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let (etat,) = r.ok_or_else(introuvable)?;
        if !ETATS_OUVERTS.contains(&etat.as_str()) {
            return Err(conflit("le contrat est clos : plus de suivi possible"));
        }
        Ok(())
    }

    /// Contrats suivis (non clos), avec le nom de l'apprenti, pour choisir celui sur lequel on agit.
    pub async fn contrats_suivis(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<ContratSuivi>, EntDbError> {
        self.livret_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut v: Vec<ContratSuivi> = sqlx::query_as(
            "SELECT c.id, c.eleve_id, e.nom, e.prenom, c.diplome_code, c.debut, c.fin, c.etat FROM ent_apprentissage_contrat c \
               JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id \
              WHERE c.etablissement_id = $1 AND c.etat = ANY($2) ORDER BY e.nom, e.prenom, c.debut",
        )
        .bind(etab)
        .bind(ETATS_OUVERTS.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        self.retirer_eleves_caches(etab, acteur, role, &mut v, |c| c.eleve_id)
            .await?;
        Ok(v)
    }

    // ───────────────────────── Visites (PBA-220, 222) ─────────────────────────

    /// PBA-220 : planifie une visite en entreprise (le formateur référent la tient).
    pub async fn visite_planifier(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        prevue_le: DateTime<Utc>,
        lieu: Option<&str>,
        formateur: Uuid,
    ) -> Result<Uuid, EntDbError> {
        self.livret_exiger(etab, acteur, role).await?;
        let lieu = lieu
            .map(|l| texte(l, 200, "lieu de la visite : 200 caractères au plus"))
            .transpose()?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
        Self::contrat_ouvert(&mut tx, etab, contrat).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_apprentissage_visite (id, etablissement_id, contrat_id, prevue_le, lieu, formateur_user_id, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(contrat)
        .bind(prevue_le)
        .bind(lieu)
        .bind(formateur)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// PBA-222 : consigne la visite réalisée et son compte rendu. `assiste_ia` : le texte vient d'une proposition de l'IA que le
    /// formateur a relue et validée (R-PBA40) ; l'IA n'enregistre jamais seule.
    pub async fn visite_realiser(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        visite: Uuid,
        realisee_le: NaiveDate,
        compte_rendu: &str,
        assiste_ia: bool,
    ) -> Result<(), EntDbError> {
        self.livret_exiger(etab, acteur, role).await?;
        let cr = texte(
            compte_rendu,
            4000,
            "compte rendu requis (4000 caractères au plus)",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_piece_visible(
            &mut tx,
            etab,
            acteur,
            role,
            "ent_apprentissage_visite",
            visite,
        )
        .await?;
        let r = sqlx::query(
            "UPDATE ent_apprentissage_visite SET etat = 'realisee', realisee_le = $3, compte_rendu = $4, compte_rendu_propose_ia = $5 \
              WHERE etablissement_id = $1 AND id = $2 AND etat IN ('planifiee', 'confirmee')",
        )
        .bind(etab)
        .bind(visite)
        .bind(realisee_le)
        .bind(cr)
        .bind(assiste_ia)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(conflit("visite introuvable ou déjà close"));
        }
        crate::postbac_pba8::evenement_apprentissage(
            &mut tx,
            etab,
            "apprentissage.visite_realisee",
            visite,
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn visite_annuler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        visite: Uuid,
    ) -> Result<(), EntDbError> {
        self.livret_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_piece_visible(
            &mut tx,
            etab,
            acteur,
            role,
            "ent_apprentissage_visite",
            visite,
        )
        .await?;
        let r = sqlx::query(
            "UPDATE ent_apprentissage_visite SET etat = 'annulee' WHERE etablissement_id = $1 AND id = $2 AND etat IN ('planifiee', 'confirmee')",
        )
        .bind(etab)
        .bind(visite)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(conflit("visite introuvable ou déjà close"));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn visites_du_contrat(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
    ) -> Result<Vec<Visite>, EntDbError> {
        self.livret_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
        sqlx::query_as(&format!(
            "SELECT {COLS_VISITE} FROM ent_apprentissage_visite WHERE etablissement_id = $1 AND contrat_id = $2 ORDER BY prevue_le, id"
        ))
        .bind(etab)
        .bind(contrat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    // ───────────────────────── Livret (PBA-223, 224) ─────────────────────────

    #[allow(clippy::too_many_arguments)]
    async fn livret_ecrire(
        &self,
        etab: Uuid,
        contrat: Uuid,
        role: &str,
        auteur: Option<Uuid>,
        lien: Option<Uuid>,
        element_code: &str,
        element_libelle: &str,
        observe_le: NaiveDate,
        appreciation: &str,
        niveau: Option<i16>,
    ) -> Result<Uuid, EntDbError> {
        let code = texte(
            element_code,
            40,
            "code de l'élément de compétence requis (40 caractères au plus)",
        )?;
        let libelle = texte(
            element_libelle,
            200,
            "libellé de l'élément requis (200 caractères au plus)",
        )?;
        let app = texte(
            appreciation,
            2000,
            "appréciation requise (2000 caractères au plus)",
        )?;
        controler_niveau(niveau)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Self::contrat_ouvert(&mut tx, etab, contrat).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_apprentissage_livret_ligne (id, etablissement_id, contrat_id, element_code, element_libelle, observe_le, role, \
                auteur_user_id, lien_id, appreciation, niveau) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(id)
        .bind(etab)
        .bind(contrat)
        .bind(code)
        .bind(libelle)
        .bind(observe_le)
        .bind(role)
        .bind(auteur)
        .bind(lien)
        .bind(app)
        .bind(niveau)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// PBA-224 (formateur) : une version de plus au livret.
    #[allow(clippy::too_many_arguments)]
    pub async fn livret_saisir_formateur(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        element_code: &str,
        element_libelle: &str,
        observe_le: NaiveDate,
        appreciation: &str,
        niveau: Option<i16>,
    ) -> Result<Uuid, EntDbError> {
        self.livret_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
        drop(tx);
        self.livret_ecrire(
            etab,
            contrat,
            RoleLivret::Formateur.code(),
            Some(acteur),
            None,
            element_code,
            element_libelle,
            observe_le,
            appreciation,
            niveau,
        )
        .await
    }

    /// PBA-224 (apprenti) : l'apprenti n'écrit que dans **son** livret (son compte est celui de l'élève du contrat).
    #[allow(clippy::too_many_arguments)]
    pub async fn livret_saisir_apprenti(
        &self,
        etab: Uuid,
        user: Uuid,
        contrat: Uuid,
        element_code: &str,
        element_libelle: &str,
        observe_le: NaiveDate,
        appreciation: &str,
        niveau: Option<i16>,
    ) -> Result<Uuid, EntDbError> {
        self.contrat_de_l_apprenti(etab, user, contrat).await?;
        self.livret_ecrire(
            etab,
            contrat,
            RoleLivret::Apprenti.code(),
            Some(user),
            None,
            element_code,
            element_libelle,
            observe_le,
            appreciation,
            niveau,
        )
        .await
    }

    /// Le compte `user` est celui de l'élève du contrat. Tout autre cas est un « introuvable » (pas de fuite d'existence).
    async fn contrat_de_l_apprenti(
        &self,
        etab: Uuid,
        user: Uuid,
        contrat: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (ok,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_apprentissage_contrat c JOIN ent_eleve_compte ec \
                 ON ec.etablissement_id = c.etablissement_id AND ec.eleve_id = c.eleve_id \
              WHERE c.etablissement_id = $1 AND c.id = $2 AND ec.user_id = $3)",
        )
        .bind(etab)
        .bind(contrat)
        .bind(user)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ok {
            Ok(())
        } else {
            Err(introuvable())
        }
    }

    /// Les contrats de l'apprenti connecté (compte rattaché à l'élève), avec visites et entretiens. Un compte sans contrat obtient
    /// une liste vide. Aucun droit de catalogue : seul le lien compte-élève ouvre la lecture.
    pub async fn mes_contrats_apprenti(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Vec<MonContrat>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let contrats: Vec<(Uuid, String, NaiveDate, NaiveDate, String)> = sqlx::query_as(
            "SELECT c.id, c.diplome_code, c.debut, c.fin, c.etat FROM ent_apprentissage_contrat c JOIN ent_eleve_compte ec \
                 ON ec.etablissement_id = c.etablissement_id AND ec.eleve_id = c.eleve_id \
              WHERE c.etablissement_id = $1 AND ec.user_id = $2 ORDER BY c.debut DESC, c.id",
        )
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut v = Vec::with_capacity(contrats.len());
        for (id, diplome_code, debut, fin, etat) in contrats {
            let visites = sqlx::query_as(
                "SELECT id, prevue_le, lieu, etat, confirmee_le FROM ent_apprentissage_visite WHERE etablissement_id = $1 AND contrat_id = $2 \
                  ORDER BY prevue_le DESC LIMIT 50",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let entretiens: Vec<Entretien> = sqlx::query_as(&format!(
                "SELECT {COLS_ENTRETIEN} FROM ent_apprentissage_entretien WHERE etablissement_id = $1 AND contrat_id = $2 ORDER BY tenu_le DESC LIMIT 50"
            ))
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let entretiens = entretiens
                .into_iter()
                .map(|e| {
                    let moi = e.signe_apprenti_le.is_some();
                    (e, moi)
                })
                .collect();
            v.push(MonContrat {
                id,
                diplome_code,
                debut,
                fin,
                etat,
                visites,
                entretiens,
            });
        }
        Ok(v)
    }

    async fn livret_lire(
        &self,
        etab: Uuid,
        contrat: Uuid,
        historique: bool,
    ) -> Result<Vec<LigneLivret>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = if historique {
            format!("SELECT {COLS_LIVRET} FROM ent_apprentissage_livret_ligne WHERE etablissement_id = $1 AND contrat_id = $2 ORDER BY element_code, role, cree_le, id")
        } else {
            format!(
                "SELECT {COLS_LIVRET} FROM (SELECT DISTINCT ON (element_code, role) * FROM ent_apprentissage_livret_ligne \
                   WHERE etablissement_id = $1 AND contrat_id = $2 ORDER BY element_code, role, cree_le DESC, id DESC) d ORDER BY element_code, role"
            )
        };
        sqlx::query_as(&sql)
            .bind(etab)
            .bind(contrat)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }

    /// Livret courant (dernière version par élément et par rôle) ou historique complet, pour le coordinateur et le formateur.
    pub async fn livret_du_contrat(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        historique: bool,
    ) -> Result<Vec<LigneLivret>, EntDbError> {
        self.livret_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
        drop(tx);
        self.livret_lire(etab, contrat, historique).await
    }

    /// L'apprenti lit son propre livret.
    pub async fn livret_de_l_apprenti(
        &self,
        etab: Uuid,
        user: Uuid,
        contrat: Uuid,
    ) -> Result<Vec<LigneLivret>, EntDbError> {
        self.contrat_de_l_apprenti(etab, user, contrat).await?;
        self.livret_lire(etab, contrat, false).await
    }

    // ───────────────────────── Entretiens tripartites (PBA-225) ─────────────────────────

    pub async fn entretien_creer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        tenu_le: NaiveDate,
        compte_rendu: &str,
    ) -> Result<Uuid, EntDbError> {
        self.livret_exiger(etab, acteur, role).await?;
        let cr = texte(
            compte_rendu,
            4000,
            "compte rendu requis (4000 caractères au plus)",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
        Self::contrat_ouvert(&mut tx, etab, contrat).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_apprentissage_entretien (id, etablissement_id, contrat_id, tenu_le, compte_rendu, cree_par_user_id) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(etab)
        .bind(contrat)
        .bind(tenu_le)
        .bind(cr)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Corrige le compte rendu d'un brouillon (refusé dès la première signature).
    pub async fn entretien_corriger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        entretien: Uuid,
        compte_rendu: &str,
    ) -> Result<(), EntDbError> {
        self.livret_exiger(etab, acteur, role).await?;
        let cr = texte(
            compte_rendu,
            4000,
            "compte rendu requis (4000 caractères au plus)",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_piece_visible(
            &mut tx,
            etab,
            acteur,
            role,
            "ent_apprentissage_entretien",
            entretien,
        )
        .await?;
        let r = sqlx::query(
            "UPDATE ent_apprentissage_entretien SET compte_rendu = $3 WHERE etablissement_id = $1 AND id = $2 \
                AND signe_apprenti_le IS NULL AND signe_maitre_le IS NULL AND signe_formateur_le IS NULL",
        )
        .bind(etab)
        .bind(entretien)
        .bind(cr)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(conflit(
                "entretien introuvable ou déjà signé : le compte rendu est figé",
            ));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn entretien_signer_formateur(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        entretien: Uuid,
    ) -> Result<(), EntDbError> {
        self.livret_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_piece_visible(
            &mut tx,
            etab,
            acteur,
            role,
            "ent_apprentissage_entretien",
            entretien,
        )
        .await?;
        let r = sqlx::query(
            "UPDATE ent_apprentissage_entretien SET signe_formateur_le = now(), signe_formateur_user_id = $3 \
              WHERE etablissement_id = $1 AND id = $2 AND signe_formateur_le IS NULL",
        )
        .bind(etab)
        .bind(entretien)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(conflit(
                "entretien introuvable ou déjà signé par le formateur",
            ));
        }
        crate::postbac_pba8::evenement_apprentissage(
            &mut tx,
            etab,
            "apprentissage.entretien_signe",
            entretien,
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// L'apprenti signe l'entretien de **son** contrat.
    pub async fn entretien_signer_apprenti(
        &self,
        etab: Uuid,
        user: Uuid,
        entretien: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "UPDATE ent_apprentissage_entretien e SET signe_apprenti_le = now(), signe_apprenti_user_id = $3 \
              WHERE e.etablissement_id = $1 AND e.id = $2 AND e.signe_apprenti_le IS NULL \
                AND EXISTS (SELECT 1 FROM ent_apprentissage_contrat c JOIN ent_eleve_compte ec \
                       ON ec.etablissement_id = c.etablissement_id AND ec.eleve_id = c.eleve_id \
                    WHERE c.etablissement_id = e.etablissement_id AND c.id = e.contrat_id AND ec.user_id = $3)",
        )
        .bind(etab)
        .bind(entretien)
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        crate::postbac_pba8::evenement_apprentissage(
            &mut tx,
            etab,
            "apprentissage.entretien_signe",
            entretien,
            Some(user),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn entretiens_du_contrat(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
    ) -> Result<Vec<Entretien>, EntDbError> {
        self.livret_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
        sqlx::query_as(&format!(
            "SELECT {COLS_ENTRETIEN} FROM ent_apprentissage_entretien WHERE etablissement_id = $1 AND contrat_id = $2 ORDER BY tenu_le, id"
        ))
        .bind(etab)
        .bind(contrat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    // ───────────────────────── Alertes (PBA-226) ─────────────────────────

    /// Signale un risque de rupture ou une difficulté (tâche du coordinateur ; jamais visible de l'employeur).
    pub async fn alerte_signaler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        nature: &str,
        description: &str,
    ) -> Result<Uuid, EntDbError> {
        self.livret_exiger(etab, acteur, role).await?;
        if !["risque_rupture", "difficulte", "autre"].contains(&nature) {
            return Err(refus("nature d'alerte inconnue"));
        }
        let d = texte(
            description,
            1000,
            "description requise (1000 caractères au plus)",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_contrat_visible(&mut tx, etab, acteur, role, contrat)
            .await?;
        Self::contrat_ouvert(&mut tx, etab, contrat).await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_apprentissage_alerte (id, etablissement_id, contrat_id, nature, description, signale_par_user_id) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(etab)
        .bind(contrat)
        .bind(nature)
        .bind(d)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        crate::postbac_pba8::evenement_apprentissage(
            &mut tx,
            etab,
            "apprentissage.alerte_signalee",
            id,
            Some(acteur),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn alerte_traiter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        alerte: Uuid,
        traitement: &str,
    ) -> Result<(), EntDbError> {
        self.livret_exiger(etab, acteur, role).await?;
        let t = texte(
            traitement,
            1000,
            "traitement requis (1000 caractères au plus)",
        )?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.cfa_piece_visible(
            &mut tx,
            etab,
            acteur,
            role,
            "ent_apprentissage_alerte",
            alerte,
        )
        .await?;
        let r = sqlx::query(
            "UPDATE ent_apprentissage_alerte SET traitee_le = now(), traitee_par_user_id = $3, traitement = $4 \
              WHERE etablissement_id = $1 AND id = $2 AND traitee_le IS NULL",
        )
        .bind(etab)
        .bind(alerte)
        .bind(acteur)
        .bind(t)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(conflit("alerte introuvable ou déjà traitée"));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Alertes non traitées de l'établissement (les plus anciennes d'abord).
    pub async fn alertes_ouvertes(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<Alerte>, EntDbError> {
        self.livret_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut v: Vec<Alerte> = sqlx::query_as(&format!("SELECT {COLS_ALERTE} FROM ent_apprentissage_alerte WHERE etablissement_id = $1 AND traitee_le IS NULL ORDER BY a, id"))
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let contrats: Vec<Uuid> = v.iter().map(|a| a.contrat_id).collect();
        let eleves: Vec<(Uuid, Uuid)> =
            sqlx::query_as("SELECT id, eleve_id FROM ent_apprentissage_contrat WHERE etablissement_id = $1 AND id = ANY($2)")
                .bind(etab)
                .bind(&contrats)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        let ids: Vec<Uuid> = eleves.iter().map(|e| e.1).collect();
        let caches = self
            .eleves_caches_au_tiers_conn(&mut tx, etab, acteur, role, &ids)
            .await?;
        v.retain(|a| {
            !eleves
                .iter()
                .any(|(c, e)| *c == a.contrat_id && caches.contains(e))
        });
        Ok(v)
    }

    // ───────────────────────── Le maître d'apprentissage, par son lien (PBA-221, 223, 225) ─────────────────────────

    /// Résout le jeton : lien non révoqué, non expiré, maître en fonction, contrat non clos. Tout échec est le même « introuvable »
    /// (R-PBA16) ; chaque consultation réussie est journalisée par `objet`.
    pub(crate) async fn lien_resoudre(
        &self,
        tx: &mut sqlx::PgConnection,
        etab: Uuid,
        secret: &str,
        objet: &str,
    ) -> Result<LienResolu, EntDbError> {
        let ligne: Option<(Uuid, Uuid, Uuid)> = sqlx::query_as(
            "SELECT l.id, l.contrat_id, l.personne_id FROM ent_apprentissage_lien l \
              WHERE l.etablissement_id = $1 AND l.empreinte_jeton = $2 AND l.revoque_le IS NULL AND l.expire_le > now()",
        )
        .bind(etab)
        .bind(empreinte(secret))
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (lien, contrat, personne) = ligne.ok_or_else(introuvable)?;
        let (ok,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_apprentissage_maitre m JOIN ent_apprentissage_contrat c \
                 ON c.etablissement_id = m.etablissement_id AND c.id = m.contrat_id \
              WHERE m.etablissement_id = $1 AND m.contrat_id = $2 AND m.personne_id = $3 \
                AND m.du <= ent_aujourdhui_etab($1, now()) AND (m.au IS NULL OR m.au >= ent_aujourdhui_etab($1, now())) \
                AND c.etat = ANY($4))",
        )
        .bind(etab)
        .bind(contrat)
        .bind(personne)
        .bind(ETATS_OUVERTS.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !ok {
            return Err(introuvable());
        }
        sqlx::query("INSERT INTO ent_apprentissage_lien_acces (id, etablissement_id, lien_id, objet_consulte) VALUES ($1,$2,$3,$4)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(lien)
            .bind(objet)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        Ok(LienResolu {
            etab,
            lien,
            contrat,
        })
    }

    /// Livret courant de son apprenti (R-PBA17 : la seule évaluation visible de l'employeur).
    pub async fn lien_livret(&self, jeton: &str) -> Result<Vec<LigneLivret>, EntDbError> {
        let (etab, secret) = decouper_jeton(jeton).ok_or_else(introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = self.lien_resoudre(&mut tx, etab, secret, "livret").await?;
        let lignes = sqlx::query_as(&format!(
            "SELECT {COLS_LIVRET} FROM (SELECT DISTINCT ON (element_code, role) * FROM ent_apprentissage_livret_ligne \
               WHERE etablissement_id = $1 AND contrat_id = $2 ORDER BY element_code, role, cree_le DESC, id DESC) d ORDER BY element_code, role"
        ))
        .bind(l.etab)
        .bind(l.contrat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(lignes)
    }

    /// PBA-223 : le maître d'apprentissage ajoute une observation au livret.
    pub async fn lien_livret_saisir(
        &self,
        jeton: &str,
        element_code: &str,
        element_libelle: &str,
        observe_le: NaiveDate,
        appreciation: &str,
        niveau: Option<i16>,
    ) -> Result<Uuid, EntDbError> {
        let (etab, secret) = decouper_jeton(jeton).ok_or_else(introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = self.lien_resoudre(&mut tx, etab, secret, "livret").await?;
        tx.commit().await.map_err(db)?;
        self.livret_ecrire(
            l.etab,
            l.contrat,
            "maitre",
            None,
            Some(l.lien),
            element_code,
            element_libelle,
            observe_le,
            appreciation,
            niveau,
        )
        .await
    }

    /// Ses visites (sans compte rendu du formateur).
    pub async fn lien_visites(&self, jeton: &str) -> Result<Vec<VisiteVueMaitre>, EntDbError> {
        let (etab, secret) = decouper_jeton(jeton).ok_or_else(introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = self.lien_resoudre(&mut tx, etab, secret, "visites").await?;
        let v = sqlx::query_as(
            "SELECT id, prevue_le, lieu, etat, confirmee_le FROM ent_apprentissage_visite \
              WHERE etablissement_id = $1 AND contrat_id = $2 AND etat <> 'annulee' ORDER BY prevue_le, id",
        )
        .bind(l.etab)
        .bind(l.contrat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// PBA-221 : le maître d'apprentissage confirme une visite planifiée de **son** contrat.
    pub async fn lien_visite_confirmer(&self, jeton: &str, visite: Uuid) -> Result<(), EntDbError> {
        let (etab, secret) = decouper_jeton(jeton).ok_or_else(introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = self.lien_resoudre(&mut tx, etab, secret, "visites").await?;
        let r = sqlx::query(
            "UPDATE ent_apprentissage_visite SET etat = 'confirmee', confirmee_le = now(), confirmee_par_lien_id = $4 \
              WHERE etablissement_id = $1 AND contrat_id = $2 AND id = $3 AND etat = 'planifiee'",
        )
        .bind(l.etab)
        .bind(l.contrat)
        .bind(visite)
        .bind(l.lien)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ses entretiens (compte rendu et état de signature).
    pub async fn lien_entretiens(&self, jeton: &str) -> Result<Vec<Entretien>, EntDbError> {
        let (etab, secret) = decouper_jeton(jeton).ok_or_else(introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = self
            .lien_resoudre(&mut tx, etab, secret, "entretiens")
            .await?;
        let v = sqlx::query_as(&format!(
            "SELECT {COLS_ENTRETIEN} FROM ent_apprentissage_entretien WHERE etablissement_id = $1 AND contrat_id = $2 ORDER BY tenu_le, id"
        ))
        .bind(l.etab)
        .bind(l.contrat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Le maître d'apprentissage signe un entretien de son contrat.
    pub async fn lien_entretien_signer(
        &self,
        jeton: &str,
        entretien: Uuid,
    ) -> Result<(), EntDbError> {
        let (etab, secret) = decouper_jeton(jeton).ok_or_else(introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = self
            .lien_resoudre(&mut tx, etab, secret, "entretiens")
            .await?;
        let r = sqlx::query(
            "UPDATE ent_apprentissage_entretien SET signe_maitre_le = now(), signe_maitre_lien_id = $4 \
              WHERE etablissement_id = $1 AND contrat_id = $2 AND id = $3 AND signe_maitre_le IS NULL",
        )
        .bind(l.etab)
        .bind(l.contrat)
        .bind(entretien)
        .bind(l.lien)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
