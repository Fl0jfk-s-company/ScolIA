//! **Sortie d'un élève** (socle 27, palier G6b ; `27_RGPD_ARCHIVES.md` §8.6 point 2, RGP-171 à RGP-174, CL27-05).
//!
//! À la sortie d'un élève, le 27 ne coupe rien lui-même : il **demande** aux socles propriétaires, derrière
//! des **ports** ([`PortsSortie`]), de prévenir la famille (socle 8), de couper les diffusions futures
//! (socles 8, 16, 17) et de désactiver le compte à la date prévue (socle 2). Chaque producteur branche son
//! implémentation quand son socle est câblé ; les tests utilisent des doubles.
//!
//! * La sortie est **déclarée** par le socle 2 (événement `eleve.sortie`) avec la date de sortie et la date de
//!   fermeture des accès (S-545). Le fait générateur de la catégorie « dossier scolaire » est enregistré dans
//!   la foulée (RGP-176) — seulement si une règle est validée (R-RG1).
//! * La passe [`PgEnt::conservation_executer_sorties`] est **idempotente et reprenable** : chaque étape garde
//!   sa date de réalisation ; l'échec d'un port laisse l'étape à refaire à la passe suivante, sans rejouer les
//!   étapes déjà faites. Rien n'est détruit.
//! * La **réintégration** (RGP-174) rend l'élève à l'utilité courante : compte réactivé, conservation
//!   intermédiaire fermée, échéances remises à zéro (un nouveau fait les fera repartir).

use crate::conservation_moteur::FaitGenerateur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::NaiveDate;
use domain_eleve::DomainError;
use ent_auth::Action;
use serde::Serialize;
use sqlx::Row;
use std::future::Future;
use std::pin::Pin;
use uuid::Uuid;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Sqlx(e)
}

/// Catégorie dont le fait générateur est la sortie de l'élève (catalogue §8.2 bis).
pub const CATEGORIE_DOSSIER: &str = "scol.dossier";
/// Type d'objet racine de l'élève dans le moteur de conservation.
pub const OBJET_ELEVE: &str = "eleve";

pub type PortFuture<'a> = Pin<Box<dyn Future<Output = Result<(), String>> + Send + 'a>>;

/// Ce que les socles propriétaires font à la demande du 27. Une implémentation renvoie `Err(raison)` pour
/// que l'étape soit retentée à la passe suivante ; la raison n'est jamais écrite dans une donnée de
/// l'élève (le compte rendu ne porte que des nombres).
pub trait PortsSortie: Sync {
    /// Socle 8 : prévenir la famille de la date de fermeture de son accès et de ce qu'elle peut télécharger.
    fn prevenir_famille(
        &self,
        etab: Uuid,
        eleve: Uuid,
        acces_ferme_le: NaiveDate,
    ) -> PortFuture<'_>;
    /// Socles 8, 16, 17 : plus de nouvelle notification, de message ni d'annonce pour cet élève.
    fn couper_diffusions(&self, etab: Uuid, eleve: Uuid) -> PortFuture<'_>;
    /// Socle 2 : désactiver le compte de l'élève.
    fn desactiver_compte(&self, etab: Uuid, eleve: Uuid) -> PortFuture<'_>;
    /// Socle 2 : réactiver le compte et rétablir les diffusions (réintégration).
    fn reactiver_compte(&self, etab: Uuid, eleve: Uuid) -> PortFuture<'_>;
}

#[derive(Clone, Debug, Serialize)]
pub struct SortieVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub sortie_le: NaiveDate,
    pub acces_ferme_le: NaiveDate,
    pub etat: String,
    pub famille_prevenue: bool,
    pub diffusions_coupees: bool,
    pub compte_desactive: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CompteRenduSorties {
    pub etapes_faites: usize,
    pub etapes_en_echec: usize,
    pub sorties_appliquees: usize,
}

const COL: &str =
    "id, eleve_id, sortie_le, acces_ferme_le, etat, famille_prevenue_le IS NOT NULL AS fp, \
                   diffusions_coupees_le IS NOT NULL AS dc, compte_desactive_le IS NOT NULL AS cd";

fn vue(r: &sqlx::postgres::PgRow) -> Result<SortieVue, EntDbError> {
    Ok(SortieVue {
        id: r.try_get("id").map_err(db)?,
        eleve_id: r.try_get("eleve_id").map_err(db)?,
        sortie_le: r.try_get("sortie_le").map_err(db)?,
        acces_ferme_le: r.try_get("acces_ferme_le").map_err(db)?,
        etat: r.try_get("etat").map_err(db)?,
        famille_prevenue: r.try_get("fp").map_err(db)?,
        diffusions_coupees: r.try_get("dc").map_err(db)?,
        compte_desactive: r.try_get("cd").map_err(db)?,
    })
}

impl PgEnt {
    /// RGP-176 — déclare la sortie d'un élève (appel système du socle 2, événement `eleve.sortie`).
    /// Idempotent : une sortie déjà ouverte est renvoyée telle quelle. Enregistre le fait générateur du dossier
    /// scolaire (sans effet tant qu'aucune règle n'est validée, R-RG1).
    pub async fn conservation_declarer_sortie(
        &self,
        etab: Uuid,
        eleve_id: Uuid,
        sortie_le: NaiveDate,
        acces_ferme_le: NaiveDate,
    ) -> Result<SortieVue, EntDbError> {
        if acces_ferme_le < sortie_le {
            return Err(EntDbError::SaisieInvalide(
                "la fermeture des accès ne précède pas la sortie",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if let Some(r) = sqlx::query(&format!(
            "SELECT {COL} FROM cons_sortie WHERE etablissement_id = $1 AND eleve_id = $2 AND etat <> 'reintegre'"
        ))
        .bind(etab)
        .bind(eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        {
            let v = vue(&r)?;
            tx.commit().await?;
            return Ok(v);
        }
        let r = sqlx::query(&format!(
            "INSERT INTO cons_sortie (id, etablissement_id, eleve_id, sortie_le, acces_ferme_le)
             VALUES ($1, $2, $3, $4, $5) RETURNING {COL}"
        ))
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve_id)
        .bind(sortie_le)
        .bind(acces_ferme_le)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let v = vue(&r)?;
        tx.commit().await?;
        self.conservation_enregistrer_fait(
            etab,
            FaitGenerateur {
                categorie: CATEGORIE_DOSSIER.into(),
                objet_type: OBJET_ELEVE.into(),
                objet_id: eleve_id,
                le: sortie_le,
            },
        )
        .await?;
        Ok(v)
    }

    /// RGP-171 à RGP-173 — passe des sorties échues au `jour` : prévenir la famille dès la déclaration,
    /// couper les diffusions à la date de sortie, désactiver le compte à la date de fermeture. Appel système.
    pub async fn conservation_executer_sorties(
        &self,
        etab: Uuid,
        jour: NaiveDate,
        ports: &dyn PortsSortie,
    ) -> Result<CompteRenduSorties, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query(
            "SELECT id, eleve_id, sortie_le, acces_ferme_le,
                    famille_prevenue_le IS NOT NULL AS fp, diffusions_coupees_le IS NOT NULL AS dc,
                    compte_desactive_le IS NOT NULL AS cd
               FROM cons_sortie WHERE etablissement_id = $1 AND etat = 'prevue'
              ORDER BY sortie_le, id LIMIT 1000",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let mut cr = CompteRenduSorties::default();
        for r in &rows {
            let id: Uuid = r.try_get("id").map_err(db)?;
            let eleve: Uuid = r.try_get("eleve_id").map_err(db)?;
            let sortie: NaiveDate = r.try_get("sortie_le").map_err(db)?;
            let ferme: NaiveDate = r.try_get("acces_ferme_le").map_err(db)?;
            let (mut fp, mut dc, mut cd): (bool, bool, bool) = (
                r.try_get("fp").map_err(db)?,
                r.try_get("dc").map_err(db)?,
                r.try_get("cd").map_err(db)?,
            );
            if !fp {
                fp = self
                    .etape(
                        etab,
                        id,
                        "famille_prevenue_le",
                        ports.prevenir_famille(etab, eleve, ferme),
                        &mut cr,
                    )
                    .await?;
            }
            if !dc && sortie <= jour {
                dc = self
                    .etape(
                        etab,
                        id,
                        "diffusions_coupees_le",
                        ports.couper_diffusions(etab, eleve),
                        &mut cr,
                    )
                    .await?;
            }
            if !cd && ferme <= jour {
                cd = self
                    .etape(
                        etab,
                        id,
                        "compte_desactive_le",
                        ports.desactiver_compte(etab, eleve),
                        &mut cr,
                    )
                    .await?;
            }
            if fp && dc && cd {
                let mut tx = TenantTx::begin(self.pool(), etab).await?;
                let n = sqlx::query(
                    "UPDATE cons_sortie SET etat = 'appliquee', modifie_le = now()
                      WHERE etablissement_id = $1 AND id = $2 AND etat = 'prevue'",
                )
                .bind(etab)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?
                .rows_affected();
                tx.commit().await?;
                cr.sorties_appliquees += n as usize;
            }
        }
        if cr.etapes_faites + cr.etapes_en_echec > 0 {
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            sqlx::query(
                "INSERT INTO cons_execution (id, etablissement_id, nature, fin_le, objets, erreurs)
                 VALUES ($1, $2, 'sortie', now(), $3, $4)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(i32::try_from(cr.etapes_faites).unwrap_or(i32::MAX))
            .bind(i32::try_from(cr.etapes_en_echec).unwrap_or(i32::MAX))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await?;
        }
        Ok(cr)
    }

    /// Exécute un port puis date l'étape ; un échec laisse l'étape à refaire.
    async fn etape(
        &self,
        etab: Uuid,
        id: Uuid,
        colonne: &'static str,
        appel: PortFuture<'_>,
        cr: &mut CompteRenduSorties,
    ) -> Result<bool, EntDbError> {
        if let Err(raison) = appel.await {
            tracing::warn!(
                colonne,
                raison,
                "étape de sortie en échec : reprise à la passe suivante"
            );
            cr.etapes_en_echec += 1;
            return Ok(false);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // `colonne` est une constante du code (jamais une saisie).
        sqlx::query(&format!(
            "UPDATE cons_sortie SET {colonne} = COALESCE({colonne}, now()), modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        cr.etapes_faites += 1;
        Ok(true)
    }

    /// RGP-174, CL27-05 — réintègre un élève sorti (droit `conservation.intermediaire.rendre`, motif exigé) :
    /// compte réactivé si besoin, conservation intermédiaire fermée, échéances remises à zéro. Si le port
    /// échoue, **rien n'est changé**.
    pub async fn conservation_reintegrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
        motif: &str,
        ports: &dyn PortsSortie,
    ) -> Result<SortieVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationIntermediaireRendre)
            .await?;
        let n = motif.trim().chars().count();
        if !(3..=500).contains(&n) {
            return Err(EntDbError::SaisieInvalide(
                "motif : entre 3 et 500 caractères",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let r = sqlx::query(&format!(
            "SELECT {COL} FROM cons_sortie WHERE etablissement_id = $1 AND eleve_id = $2 AND etat <> 'reintegre'
              FOR UPDATE"
        ))
        .bind(etab)
        .bind(eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let s = vue(&r)?;
        // Le port rétablit le compte ET les diffusions : l'un ou l'autre suffit à l'appeler.
        if s.compte_desactive || s.diffusions_coupees {
            ports.reactiver_compte(etab, eleve_id).await.map_err(|_| {
                EntDbError::ConflitDossier(
                    "le compte n'a pas pu être réactivé : rien n'a été changé",
                )
            })?;
        }
        let r = sqlx::query(&format!(
            "UPDATE cons_sortie SET etat = 'reintegre', reintegre_le = now(), reintegre_par_compte_id = $3,
                    reintegre_motif = $4, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 RETURNING {COL}"
        ))
        .bind(etab)
        .bind(s.id)
        .bind(acteur)
        .bind(motif.trim())
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "UPDATE cons_intermediaire SET rendu_le = now(), rendu_par_compte_id = $3, rendu_motif = $4
              WHERE etablissement_id = $1 AND objet_type = 'eleve' AND objet_id = $2 AND rendu_le IS NULL",
        )
        .bind(etab)
        .bind(eleve_id)
        .bind(acteur)
        .bind(motif.trim())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        crate::conservation_lots::retirer_des_lots_ouverts(
            &mut tx,
            etab,
            None,
            OBJET_ELEVE,
            eleve_id,
            (acteur, role),
            motif,
        )
        .await?;
        sqlx::query(
            "UPDATE cons_echeance SET etat = 'exclu', modifie_le = now()
              WHERE etablissement_id = $1 AND objet_type = 'eleve' AND objet_id = $2
                AND etat IN ('actif', 'intermediaire', 'dans_lot')",
        )
        .bind(etab)
        .bind(eleve_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let v = vue(&r)?;
        tx.commit().await?;
        Ok(v)
    }
}
