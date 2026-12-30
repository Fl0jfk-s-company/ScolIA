//! **Sortie d'un élève** (socle 27, palier G6b ; `27_RGPD_ARCHIVES.md` §8.6 point 2, RGP-171 à RGP-174, CL27-05).
//!
//! À la sortie d'un élève, le 27 ne coupe rien lui-même : il **demande** aux socles propriétaires, derrière
//! des **ports** ([`PortsSortie`]), de prévenir la famille (socle 8), de couper les diffusions futures
//! (socles 8, 16, 17) et de désactiver le compte à la date prévue (socle 2). Chaque producteur branche son
//! implémentation quand son socle est câblé ; les tests utilisent des doubles.
//!
//! * La sortie est **déclarée** par le socle 2 ([`PgEnt::sortie_declarer_acces`], appelé par les répercussions de sortie)
//!   avec la date de sortie et les dates de fermeture du compte de l'élève et de l'accès de la famille (S-545, S-546,
//!   réglables). Le fait générateur de la catégorie « dossier scolaire » est enregistré dans la foulée (RGP-176) —
//!   seulement si une règle est validée (R-RG1).
//! * **Décès** : le compte se ferme aussitôt, aucun avis ne part, l'accès de la famille n'est jamais fermé
//!   automatiquement.
//! * La passe [`PgEnt::conservation_executer_sorties`] est **idempotente et reprenable** : chaque étape garde
//!   sa date de réalisation ; l'échec d'un port laisse l'étape à refaire à la passe suivante, sans rejouer les
//!   étapes déjà faites. Rien n'est détruit.
//! * La **réintégration** (RGP-174) rend l'élève à l'utilité courante : compte réactivé, conservation
//!   intermédiaire fermée, échéances remises à zéro (un nouveau fait les fera repartir). Elle est décidée par une personne,
//!   ou constatée par le système quand l'élève est de nouveau scolarisé ([`PgEnt::sortie_constater_retours`]).

use crate::conservation_moteur::FaitGenerateur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{Days, Months, NaiveDate};
use domain_eleve::DomainError;
use ent_auth::Action;
use serde::Serialize;
use sqlx::{PgConnection, Row};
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

/// Quand les accès se ferment. `famille` à `None` : jamais automatiquement.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DatesFermeture {
    pub eleve: NaiveDate,
    pub famille: Option<NaiveDate>,
}

/// Délai minimal laissé à la famille pour récupérer ses documents quand la sortie est enregistrée en retard.
pub const PREAVIS_JOURS: u64 = 15;

/// Réglage de l'établissement (S-545, S-546) : mois d'accès après la sortie, 0 = fermé le jour même.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct ReglageSortie {
    pub compte_eleve_mois: i16,
    pub acces_famille_mois: i16,
    pub prevenir_famille: bool,
}

impl Default for ReglageSortie {
    fn default() -> Self {
        Self {
            compte_eleve_mois: 3,
            acces_famille_mois: 3,
            prevenir_famille: true,
        }
    }
}

/// Fermeture d'un accès : `mois` après la sortie, jamais avant le préavis si un délai est prévu.
fn fermeture(sortie: NaiveDate, jour: NaiveDate, mois: i16) -> Result<NaiveDate, EntDbError> {
    let m = u32::try_from(mois).unwrap_or(0);
    if m == 0 {
        return Ok(sortie);
    }
    let prevue = sortie
        .checked_add_months(Months::new(m))
        .ok_or(EntDbError::SaisieInvalide("date de sortie invalide"))?;
    Ok(prevue.max(jour + Days::new(PREAVIS_JOURS)))
}

/// Ce que les socles propriétaires font à la demande du 27. Une implémentation renvoie `Err(raison)` pour
/// que l'étape soit retentée à la passe suivante ; la raison n'est jamais écrite dans une donnée de
/// l'élève (le compte rendu ne porte que des nombres).
pub trait PortsSortie: Sync {
    /// Socle 8 : prévenir la famille et l'élève de la date de fermeture de leur accès et de ce qu'ils peuvent télécharger.
    fn prevenir_famille(&self, etab: Uuid, eleve: Uuid, dates: DatesFermeture) -> PortFuture<'_>;
    /// Socles 8, 16, 17 : plus de nouvelle notification, de message ni d'annonce pour cet élève.
    fn couper_diffusions(&self, etab: Uuid, eleve: Uuid) -> PortFuture<'_>;
    /// Socle 2 : désactiver le compte de l'élève.
    fn desactiver_compte(&self, etab: Uuid, eleve: Uuid) -> PortFuture<'_>;
    /// Socle 4 : fermer l'espace famille de cet enfant (jamais les factures ni les liens).
    fn fermer_famille(&self, etab: Uuid, eleve: Uuid) -> PortFuture<'_>;
    /// Socles 2, 4 et 8 : rouvrir le compte et l'espace famille, rétablir les diffusions (réintégration).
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
    /// `None` : l'accès de la famille ne se ferme pas automatiquement.
    pub famille_ferme_le: Option<NaiveDate>,
    pub famille_fermee: bool,
    pub prevenance_requise: bool,
    pub dates_manuelles: bool,
    /// Le dossier a été détruit ou anonymisé : un élève de retour repart d'un dossier vide.
    pub dossier_elimine: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CompteRenduSorties {
    pub etapes_faites: usize,
    pub etapes_en_echec: usize,
    pub sorties_appliquees: usize,
}

const COL: &str = "id, eleve_id, sortie_le, acces_ferme_le, famille_ferme_le, etat, prevenance_requise, \
    famille_prevenue_le IS NOT NULL AS fp, diffusions_coupees_le IS NOT NULL AS dc, compte_desactive_le IS NOT NULL AS cd, \
    famille_fermee_le IS NOT NULL AS ff, dates_par_compte_id IS NOT NULL AS dm, \
    EXISTS (SELECT 1 FROM cons_echeance x WHERE x.etablissement_id = cons_sortie.etablissement_id \
             AND x.objet_type = 'eleve' AND x.objet_id = cons_sortie.eleve_id AND x.etat = 'execute') AS elimine";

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
        famille_ferme_le: r.try_get("famille_ferme_le").map_err(db)?,
        famille_fermee: r.try_get("ff").map_err(db)?,
        prevenance_requise: r.try_get("prevenance_requise").map_err(db)?,
        dates_manuelles: r.try_get("dm").map_err(db)?,
        dossier_elimine: r.try_get("elimine").map_err(db)?,
    })
}

pub(crate) async fn reglage_tx(
    c: &mut PgConnection,
    etab: Uuid,
) -> Result<ReglageSortie, EntDbError> {
    let r: Option<(i16, i16, bool)> = sqlx::query_as(
        "SELECT compte_eleve_mois, acces_famille_mois, prevenir_famille FROM cons_reglage_sortie WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?;
    Ok(r.map_or_else(
        ReglageSortie::default,
        |(compte_eleve_mois, acces_famille_mois, prevenir_famille)| ReglageSortie {
            compte_eleve_mois,
            acces_famille_mois,
            prevenir_famille,
        },
    ))
}

/// Sortie ouverte (non réintégrée) de l'élève, verrouillée.
async fn ouverte_tx(
    c: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<Option<SortieVue>, EntDbError> {
    sqlx::query(&format!(
        "SELECT {COL} FROM cons_sortie WHERE etablissement_id = $1 AND eleve_id = $2 AND etat <> 'reintegre' FOR UPDATE"
    ))
    .bind(etab)
    .bind(eleve)
    .fetch_optional(&mut *c)
    .await
    .map_err(db)?
    .map(|r| vue(&r))
    .transpose()
}

async fn inserer_tx(
    c: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    sortie_le: NaiveDate,
    dates: DatesFermeture,
    prevenance_requise: bool,
) -> Result<SortieVue, EntDbError> {
    let r = sqlx::query(&format!(
        "INSERT INTO cons_sortie (id, etablissement_id, eleve_id, sortie_le, acces_ferme_le, famille_ferme_le, prevenance_requise)
         VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING {COL}"
    ))
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(sortie_le)
    .bind(dates.eleve)
    .bind(dates.famille)
    .bind(prevenance_requise)
    .fetch_one(&mut *c)
    .await
    .map_err(db)?;
    vue(&r)
}

fn motif_valide(motif: &str) -> Result<&str, EntDbError> {
    let m = motif.trim();
    if (3..=500).contains(&m.chars().count()) {
        Ok(m)
    } else {
        Err(EntDbError::SaisieInvalide(
            "motif : entre 3 et 500 caractères",
        ))
    }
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
        if let Some(v) = ouverte_tx(&mut tx, etab, eleve_id).await? {
            tx.commit().await?;
            return Ok(v);
        }
        let dates = DatesFermeture {
            eleve: acces_ferme_le,
            famille: None,
        };
        let v = inserer_tx(&mut tx, etab, eleve_id, sortie_le, dates, true).await?;
        tx.commit().await?;
        self.fait_dossier(etab, eleve_id, sortie_le).await?;
        Ok(v)
    }

    async fn fait_dossier(
        &self,
        etab: Uuid,
        eleve_id: Uuid,
        sortie_le: NaiveDate,
    ) -> Result<(), EntDbError> {
        self.conservation_enregistrer_fait(
            etab,
            FaitGenerateur {
                categorie: CATEGORIE_DOSSIER.into(),
                objet_type: OBJET_ELEVE.into(),
                objet_id: eleve_id,
                le: sortie_le,
                eleve_id: Some(eleve_id),
            },
        )
        .await?;
        Ok(())
    }

    /// Sortie enregistrée par le socle 2 : calcule les dates de fermeture selon le réglage, puis fait aussitôt ce qui est
    /// échu. Idempotent : une sortie déjà déclarée n'est recalculée que si sa date a changé et que personne n'a choisi les
    /// dates à la main ; l'avis repart alors avec les nouvelles dates.
    pub(crate) async fn sortie_declarer_acces(
        &self,
        etab: Uuid,
        eleve: Uuid,
        sortie_le: NaiveDate,
    ) -> Result<(), EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let reglage = reglage_tx(&mut tx, etab).await?;
        let deces: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_eleve_scolarisation
                             WHERE etablissement_id = $1 AND eleve_id = $2 AND motif_sortie = 'deces')",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (dates, prevenir) = if deces {
            (
                DatesFermeture {
                    eleve: sortie_le,
                    famille: None,
                },
                false,
            )
        } else {
            let dates = DatesFermeture {
                eleve: fermeture(sortie_le, jour, reglage.compte_eleve_mois)?,
                famille: Some(fermeture(sortie_le, jour, reglage.acces_famille_mois)?),
            };
            (dates, reglage.prevenir_famille)
        };
        let (id, nouveau) = match ouverte_tx(&mut tx, etab, eleve).await? {
            None => (
                inserer_tx(&mut tx, etab, eleve, sortie_le, dates, prevenir)
                    .await?
                    .id,
                true,
            ),
            Some(s) if s.sortie_le == sortie_le || s.dates_manuelles || s.etat != "prevue" => {
                (s.id, false)
            }
            Some(s) => {
                sqlx::query(
                    "UPDATE cons_sortie SET sortie_le = $3, acces_ferme_le = $4, famille_ferme_le = $5, prevenance_requise = $6,
                            famille_prevenue_le = NULL, modifie_le = now()
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(s.id)
                .bind(sortie_le)
                .bind(dates.eleve)
                .bind(dates.famille)
                .bind(prevenir)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                (s.id, true)
            }
        };
        tx.commit().await?;
        if nouveau {
            self.fait_dossier(etab, eleve, sortie_le).await?;
        }
        let ports = crate::conservation_ports_ent::PortsSortieEnt::new(self.pool().clone());
        self.executer_sorties(etab, jour, &ports, Some(id)).await?;
        Ok(())
    }

    /// RGP-171 à RGP-173 — passe des sorties échues au `jour` : prévenir la famille dès la déclaration,
    /// couper les diffusions à la date de sortie, désactiver le compte à la date de fermeture. Appel système.
    pub async fn conservation_executer_sorties(
        &self,
        etab: Uuid,
        jour: NaiveDate,
        ports: &dyn PortsSortie,
    ) -> Result<CompteRenduSorties, EntDbError> {
        self.executer_sorties(etab, jour, ports, None).await
    }

    async fn executer_sorties(
        &self,
        etab: Uuid,
        jour: NaiveDate,
        ports: &dyn PortsSortie,
        seule: Option<Uuid>,
    ) -> Result<CompteRenduSorties, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Seulement les sorties qui ont une étape échue : une longue attente avant fermeture ne retient pas les suivantes.
        let rows = sqlx::query(&format!(
            "SELECT {COL} FROM cons_sortie
              WHERE etablissement_id = $1 AND etat = 'prevue' AND ($2::uuid IS NULL OR id = $2)
                AND ((famille_prevenue_le IS NULL AND prevenance_requise)
                     OR (diffusions_coupees_le IS NULL AND sortie_le <= $3)
                     OR (compte_desactive_le IS NULL AND acces_ferme_le <= $3)
                     OR (famille_fermee_le IS NULL AND famille_ferme_le <= $3))
              ORDER BY sortie_le, id LIMIT 1000"
        ))
        .bind(etab)
        .bind(seule)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let mut cr = CompteRenduSorties::default();
        for r in &rows {
            let s = vue(r)?;
            let (id, eleve) = (s.id, s.eleve_id);
            let (mut fp, mut dc, mut cd) = (
                s.famille_prevenue || !s.prevenance_requise,
                s.diffusions_coupees,
                s.compte_desactive,
            );
            let mut ff = s.famille_fermee || s.famille_ferme_le.is_none();
            if !fp {
                fp = self
                    .etape(
                        etab,
                        id,
                        "famille_prevenue_le",
                        ports.prevenir_famille(
                            etab,
                            eleve,
                            DatesFermeture {
                                eleve: s.acces_ferme_le,
                                famille: s.famille_ferme_le,
                            },
                        ),
                        &mut cr,
                    )
                    .await?;
            }
            if !dc && s.sortie_le <= jour {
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
            if !cd && s.acces_ferme_le <= jour {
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
            if !ff && s.famille_ferme_le.is_some_and(|f| f <= jour) {
                ff = self
                    .etape(
                        etab,
                        id,
                        "famille_fermee_le",
                        ports.fermer_famille(etab, eleve),
                        &mut cr,
                    )
                    .await?;
            }
            if fp && dc && cd && ff {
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
        self.reintegrer(
            etab,
            Some((acteur, role)),
            eleve_id,
            motif_valide(motif)?,
            ports,
        )
        .await
    }

    async fn reintegrer(
        &self,
        etab: Uuid,
        par: Option<(Uuid, &str)>,
        eleve_id: Uuid,
        motif: &str,
        ports: &dyn PortsSortie,
    ) -> Result<SortieVue, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let s = ouverte_tx(&mut tx, etab, eleve_id)
            .await?
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        // Le port rétablit le compte, l'espace famille ET les diffusions : un seul suffit à l'appeler.
        if s.compte_desactive || s.diffusions_coupees || s.famille_fermee {
            ports.reactiver_compte(etab, eleve_id).await.map_err(|_| {
                EntDbError::ConflitDossier(
                    "le compte n'a pas pu être réactivé : rien n'a été changé",
                )
            })?;
        }
        if s.famille_prevenue && s.prevenance_requise {
            crate::conservation_ports_ent::aviser_maintien(&mut tx, etab, eleve_id, s.id).await?;
        }
        let r = sqlx::query(&format!(
            "UPDATE cons_sortie SET etat = 'reintegre', reintegre_le = now(), reintegre_par_compte_id = $3,
                    reintegre_origine = CASE WHEN $3::uuid IS NULL THEN 'systeme' END, reintegre_motif = $4, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 RETURNING {COL}"
        ))
        .bind(etab)
        .bind(s.id)
        .bind(par.map(|p| p.0))
        .bind(motif)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let v = vue(&r)?;
        // L'élève et tout ce qui se rattache à lui (dossier, facture…) quittent la conservation intermédiaire et les lots.
        let objets: Vec<(String, Uuid)> = sqlx::query_as(
            "SELECT 'eleve', $2::uuid UNION SELECT objet_type, objet_id FROM cons_echeance WHERE etablissement_id = $1 AND eleve_id = $2",
        )
        .bind(etab)
        .bind(eleve_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (objet_type, objet_id) in &objets {
            sqlx::query(
                "UPDATE cons_intermediaire SET rendu_le = now(), rendu_par_compte_id = $4, rendu_motif = $5
                  WHERE etablissement_id = $1 AND objet_type = $2 AND objet_id = $3 AND rendu_le IS NULL",
            )
            .bind(etab)
            .bind(objet_type)
            .bind(objet_id)
            .bind(par.map(|p| p.0))
            .bind(motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            crate::conservation_lots::retirer_des_lots_ouverts(
                &mut tx, etab, None, objet_type, *objet_id, par, motif,
            )
            .await?;
            sqlx::query(
                "UPDATE cons_echeance SET etat = 'exclu', modifie_le = now()
                  WHERE etablissement_id = $1 AND objet_type = $2 AND objet_id = $3
                    AND etat IN ('actif', 'intermediaire', 'dans_lot')",
            )
            .bind(etab)
            .bind(objet_type)
            .bind(objet_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await?;
        Ok(v)
    }

    /// Retours constatés : un élève de nouveau scolarisé, ou une sortie future annulée. Rouvre exactement ce que la sortie
    /// avait fermé. `eleve` à `None` : tout l'établissement (tâche). Un échec est repris à la passe suivante.
    pub(crate) async fn sortie_constater_retours(
        &self,
        etab: Uuid,
        eleve: Option<Uuid>,
    ) -> Result<usize, EntDbError> {
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let revenus: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT s.eleve_id FROM cons_sortie s
               JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
              WHERE s.etablissement_id = $1 AND s.etat <> 'reintegre' AND ($3::uuid IS NULL OR s.eleve_id = $3)
                AND EXISTS (SELECT 1 FROM ent_eleve_scolarisation o
                             WHERE o.etablissement_id = s.etablissement_id AND o.eleve_id = s.eleve_id AND o.date_sortie IS NULL
                               AND o.date_entree <= $2)
                AND (s.sortie_le > $2 OR e.statut IS DISTINCT FROM 'sorti')",
        )
        .bind(etab)
        .bind(jour)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let ports = crate::conservation_ports_ent::PortsSortieEnt::new(self.pool().clone());
        let mut n = 0;
        for (e,) in revenus {
            match self
                .reintegrer(
                    etab,
                    None,
                    e,
                    "Retour de l'élève dans l'établissement",
                    &ports,
                )
                .await
            {
                Ok(_) => n += 1,
                Err(err) => {
                    tracing::warn!(error = %err, "retour d'un élève : réouverture reprise à la passe suivante")
                }
            }
        }
        Ok(n)
    }

    /// Réglage de la sortie (lecture : `conformite.lire` ou `eleves.sortie`).
    pub async fn sortie_reglage(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ReglageSortie, EntDbError> {
        self.exiger_lecture_sorties(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let r = reglage_tx(&mut tx, etab).await?;
        tx.commit().await?;
        Ok(r)
    }

    /// Modifie le réglage (droit `conservation.regles.proposer`). Il vaut pour les sorties enregistrées ensuite : une date
    /// déjà annoncée à une famille ne bouge pas en silence.
    pub async fn sortie_regler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        r: ReglageSortie,
    ) -> Result<ReglageSortie, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConservationReglesProposer)
            .await?;
        if !(0..=24).contains(&r.compte_eleve_mois) || !(0..=24).contains(&r.acces_famille_mois) {
            return Err(EntDbError::SaisieInvalide("délai : entre 0 et 24 mois"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO cons_reglage_sortie (etablissement_id, compte_eleve_mois, acces_famille_mois, prevenir_famille, modifie_par)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (etablissement_id) DO UPDATE SET compte_eleve_mois = EXCLUDED.compte_eleve_mois,
                 acces_famille_mois = EXCLUDED.acces_famille_mois, prevenir_famille = EXCLUDED.prevenir_famille,
                 modifie_par = EXCLUDED.modifie_par, modifie_le = now()",
        )
        .bind(etab)
        .bind(r.compte_eleve_mois)
        .bind(r.acces_famille_mois)
        .bind(r.prevenir_famille)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(r)
    }

    async fn exiger_lecture_sorties(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::ElevesSortie)
            .await?
        {
            return Ok(());
        }
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteLire)
            .await
    }

    /// Accès des élèves sortis, les plus proches de la fermeture d'abord (droit `eleves.sortie` ou `conformite.lire`).
    pub async fn sorties_acces(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<SortieAcces>, EntDbError> {
        self.exiger_lecture_sorties(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Deux ans d'historique : au-delà, tout est fermé depuis longtemps.
        let rows = sqlx::query(&format!(
            "SELECT {COL}, (SELECT el.prenom || ' ' || el.nom FROM ent_eleve el
                             WHERE el.etablissement_id = cons_sortie.etablissement_id AND el.id = cons_sortie.eleve_id) AS nom_eleve
               FROM cons_sortie
              WHERE etablissement_id = $1 AND etat <> 'reintegre' AND sortie_le >= ent_aujourdhui_etab($1) - 731
              ORDER BY (etat = 'appliquee'), LEAST(acces_ferme_le, famille_ferme_le), id LIMIT 2000"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let mut liste = rows
            .iter()
            .filter_map(|r| match r.try_get::<Option<String>, _>("nom_eleve") {
                Ok(Some(eleve)) => Some(vue(r).map(|sortie| SortieAcces { eleve, sortie })),
                Ok(None) => None,
                Err(e) => Some(Err(db(e))),
            })
            .collect::<Result<Vec<_>, EntDbError>>()?;
        self.retirer_eleves_caches(etab, acteur, role, &mut liste, |x| x.sortie.eleve_id)
            .await?;
        Ok(liste)
    }

    /// Choisit à la main les dates de fermeture d'un élève sorti (droit `eleves.sortie`, motif exigé) : fermer maintenant,
    /// prolonger, ou rouvrir un accès déjà fermé. `famille` à `None` : pas de fermeture automatique.
    pub async fn sortie_choisir_dates(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        dates: DatesFermeture,
        motif: &str,
    ) -> Result<SortieVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ElevesSortie)
            .await?;
        self.exiger_eleve_visible(etab, acteur, role, eleve).await?;
        self.exiger_pas_de_conflit(etab, acteur, role, eleve)
            .await?;
        let motif = motif_valide(motif)?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let s = ouverte_tx(&mut tx, etab, eleve)
            .await?
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let limite = jour.checked_add_months(Months::new(24)).unwrap_or(jour);
        if dates.eleve < s.sortie_le || dates.famille.is_some_and(|f| f < s.sortie_le) {
            return Err(EntDbError::SaisieInvalide(
                "la fermeture des accès ne précède pas la sortie",
            ));
        }
        if dates.eleve > limite || dates.famille.is_some_and(|f| f > limite) {
            return Err(EntDbError::SaisieInvalide(
                "au plus deux ans à partir d'aujourd'hui",
            ));
        }
        let rouvrir_compte = s.compte_desactive && dates.eleve > jour;
        let rouvrir_famille = s.famille_fermee && dates.famille.is_none_or(|f| f > jour);
        if rouvrir_compte {
            crate::conservation_ports_ent::rouvrir_compte_tx(&mut tx, etab, eleve).await?;
        }
        if rouvrir_famille {
            crate::conservation_ports_ent::rouvrir_famille_tx(&mut tx, etab, eleve).await?;
        }
        // L'avis repart si la date annoncée à la famille change.
        let reprevenir = s.prevenance_requise
            && dates
                != (DatesFermeture {
                    eleve: s.acces_ferme_le,
                    famille: s.famille_ferme_le,
                });
        let r = sqlx::query(&format!(
            "UPDATE cons_sortie SET acces_ferme_le = $3, famille_ferme_le = $4, dates_par_compte_id = $5, dates_motif = $6,
                    compte_desactive_le = CASE WHEN $7 THEN NULL ELSE compte_desactive_le END,
                    famille_fermee_le = CASE WHEN $8 THEN NULL ELSE famille_fermee_le END,
                    famille_prevenue_le = CASE WHEN $9 THEN NULL ELSE famille_prevenue_le END,
                    etat = 'prevue', modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 RETURNING {COL}"
        ))
        .bind(etab)
        .bind(s.id)
        .bind(dates.eleve)
        .bind(dates.famille)
        .bind(acteur)
        .bind(motif)
        .bind(rouvrir_compte)
        .bind(rouvrir_famille)
        .bind(reprevenir)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let avant = vue(&r)?;
        tx.commit().await?;
        let ports = crate::conservation_ports_ent::PortsSortieEnt::new(self.pool().clone());
        self.executer_sorties(etab, jour, &ports, Some(avant.id))
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let v = ouverte_tx(&mut tx, etab, eleve)
            .await?
            .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        tx.commit().await?;
        Ok(v)
    }
}

/// Une ligne de l'écran « Accès après la sortie ».
#[derive(Clone, Debug, Serialize)]
pub struct SortieAcces {
    pub eleve: String,
    pub sortie: SortieVue,
}

#[cfg(test)]
mod tests_dates {
    use super::*;

    #[test]
    fn delai_apres_la_sortie_et_preavis() {
        let j = |a, m, d| NaiveDate::from_ymd_opt(a, m, d).unwrap();
        assert_eq!(
            fermeture(j(2027, 1, 31), j(2027, 1, 31), 1).unwrap(),
            j(2027, 2, 28)
        );
        assert_eq!(
            fermeture(j(2027, 1, 10), j(2027, 1, 10), 0).unwrap(),
            j(2027, 1, 10)
        );
        // Sortie enregistrée six mois plus tard : quinze jours pour récupérer les documents.
        assert_eq!(
            fermeture(j(2027, 1, 10), j(2027, 7, 1), 3).unwrap(),
            j(2027, 7, 16)
        );
        assert_eq!(
            fermeture(j(2027, 1, 10), j(2027, 7, 1), 0).unwrap(),
            j(2027, 1, 10)
        );
    }
}
