//! **Exécution des lots** (socle 27, lot G8 ; `27_RGPD_ARCHIVES.md` §8.4 points 4, 5, 7 ; RGP-267, RGP-268,
//! RGP-283, RGP-286).
//!
//! Le moteur n'efface rien lui-même : pour chaque objet racine d'un lot **exécutable** (validé par le nombre de
//! personnes requis et, si la règle l'exige, visé : R-RG6, R-RG7), il appelle l'exécuteur du socle propriétaire
//! ([`ExecuteurSortFinal`]), **un objet à la fois**, et note le résultat par objet.
//!
//! * **Reprenable** : seuls les objets sans résultat sont traités ; un lot interrompu reprend où il s'est arrêté.
//! * **Relu jusqu'au dernier instant**, dans la transaction de l'élimination : un objet gelé (`gele`), visé par
//!   une demande ouverte (`demande_ouverte`) ou revenu à l'utilité courante (`rendu`) est refusé sans appeler
//!   l'exécuteur.
//! * **Preuve** : le compte rendu par objet et les nombres du certificat ne contiennent aucun nom ; le PDF signé
//!   du certificat (RGP-268) est produit par le socle 7 à partir de [`CertificatDonnees`].
//! * **Rejeu après restauration** (R-RG22) : les objets traités après l'instant restauré sont rejoués avant la
//!   réouverture ; un échec interdit la réouverture.
//! * **Contrôle** (RGP-286) : le moteur interroge les socles pour savoir si une donnée d'un lot exécuté subsiste.

use crate::conservation_moteur::blocage_sort_final;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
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

pub type PortFuture<'a, T> = Pin<Box<dyn Future<Output = Result<T, String>> + Send + 'a>>;

/// Ce que l'exécuteur du socle propriétaire a fait d'un objet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Resultat {
    Detruit,
    Anonymise,
    Verse,
}

impl Resultat {
    const fn code(self) -> &'static str {
        match self {
            Self::Detruit => "detruit",
            Self::Anonymise => "anonymise",
            Self::Verse => "verse",
        }
    }
}

/// Exécuteur d'un socle propriétaire. `executer` est **idempotent** ; une erreur est une raison courte
/// (`[a-z_]{2,40}`), jamais un texte libre ni une donnée de l'objet.
///
/// Il est appelé pendant qu'une transaction tient les lignes de l'objet dans `cons_intermediaire` et `cons_lot_objet` : il ne
/// touche **jamais** aux tables `cons_*` (attente sans fin, invisible pour Postgres). Au-delà de [`DELAI_EXECUTEUR`], l'appel est
/// abandonné et l'objet refusé.
pub trait ExecuteurSortFinal: Sync {
    fn executer(
        &self,
        etab: Uuid,
        categorie: &str,
        sort_final: &str,
        objet_type: &str,
        objet_id: Uuid,
    ) -> PortFuture<'_, Resultat>;
    /// RGP-286 : une donnée de cet objet subsiste-t-elle ?
    fn subsiste(&self, etab: Uuid, objet_type: &str, objet_id: Uuid) -> PortFuture<'_, bool>;
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct CompteRenduLot {
    pub detruits: usize,
    pub anonymises: usize,
    pub verses: usize,
    pub refuses: usize,
    pub deja_traites: usize,
    pub lot_termine: bool,
}

/// Données du certificat de destruction : des nombres et des références, jamais un nom.
#[derive(Clone, Debug, Serialize)]
pub struct CertificatDonnees {
    pub lot_id: Uuid,
    pub categorie: String,
    pub libelle: String,
    pub sort_final: String,
    pub regle_version: i32,
    pub execute_le: DateTime<Utc>,
    pub detruits: i64,
    pub anonymises: i64,
    pub verses: i64,
    pub refuses: i64,
    pub premier_fait_le: Option<NaiveDate>,
    pub dernier_fait_le: Option<NaiveDate>,
    pub visa_reference: Option<String>,
    pub visa_date: Option<NaiveDate>,
}

/// Temps laissé à un exécuteur pour un objet.
pub const DELAI_EXECUTEUR: std::time::Duration = std::time::Duration::from_secs(120);

fn raison_valide(r: &str) -> bool {
    (2..=40).contains(&r.len()) && r.chars().all(|c| c.is_ascii_lowercase() || c == '_')
}

impl PgEnt {
    /// RGP-267 — exécute un lot. Appel système (tâche, après validation et visa) ; aucune route ne l'expose.
    pub async fn conservation_executer_lot(
        &self,
        etab: Uuid,
        lot: Uuid,
        executeur: &dyn ExecuteurSortFinal,
    ) -> Result<CompteRenduLot, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l = sqlx::query(
            "SELECT categorie_code, sort_final, etat FROM cons_lot WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(lot)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let cat: String = l.try_get("categorie_code").map_err(db)?;
        let sort: String = l.try_get("sort_final").map_err(db)?;
        let etat: String = l.try_get("etat").map_err(db)?;
        match etat.as_str() {
            "en_execution" => {}
            "valide" | "vise" => {
                if !self.lot_executable_dans(&mut tx, etab, lot).await? {
                    return Err(EntDbError::ConflitDossier("ce lot n'est pas exécutable"));
                }
                // La base refuse ce passage sans validations suffisantes ni visa (trigger).
                sqlx::query("UPDATE cons_lot SET etat = 'en_execution', modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(lot)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
            _ => return Err(EntDbError::ConflitDossier("ce lot n'est pas exécutable")),
        }
        let debut = Uuid::new_v4();
        sqlx::query("INSERT INTO cons_execution (id, etablissement_id, nature, reference_id) VALUES ($1, $2, 'lot', $3)")
            .bind(debut)
            .bind(etab)
            .bind(lot)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let objets = sqlx::query(
            "SELECT id, objet_type, objet_id, resultat IS NOT NULL AS traite FROM cons_lot_objet
              WHERE etablissement_id = $1 AND lot_id = $2 AND retire_le IS NULL ORDER BY cree_le, id",
        )
        .bind(etab)
        .bind(lot)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;

        let mut cr = CompteRenduLot::default();
        for o in &objets {
            if o.try_get::<bool, _>("traite").map_err(db)? {
                cr.deja_traites += 1;
                continue;
            }
            let id: Uuid = o.try_get("id").map_err(db)?;
            let ot: String = o.try_get("objet_type").map_err(db)?;
            let oi: Uuid = o.try_get("objet_id").map_err(db)?;
            // Tout se relit et s'écrit dans la MÊME transaction que l'élimination. Verrous : la conservation
            // intermédiaire puis la ligne du lot (même ordre qu'un retour à l'utilité courante).
            // Le verrou de destruction d'abord : un gel posé pendant l'élimination attend sa fin, ou elle attend le gel.
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            crate::conservation_effacement::verrouiller_destruction(&mut tx, etab).await?;
            let ouverte = sqlx::query(
                "SELECT id FROM cons_intermediaire
                  WHERE etablissement_id = $1 AND categorie_code = $2 AND objet_type = $3 AND objet_id = $4
                    AND rendu_le IS NULL FOR UPDATE",
            )
            .bind(etab)
            .bind(&cat)
            .bind(&ot)
            .bind(oi)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .is_some();
            let (traite, retire): (bool, bool) = sqlx::query_as(
                "SELECT resultat IS NOT NULL, retire_le IS NOT NULL FROM cons_lot_objet
                  WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
            )
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if traite || retire {
                cr.deja_traites += usize::from(traite);
                tx.commit().await?;
                continue;
            }
            let blocage = if ouverte {
                blocage_sort_final(&mut tx, etab, &ot, oi).await?
            } else {
                Some("rendu")
            };
            let rendu = !ouverte;
            let (resultat, raison): (Option<Resultat>, Option<String>) = match blocage {
                Some(r) => (None, Some(r.into())),
                None => match tokio::time::timeout(
                    DELAI_EXECUTEUR,
                    executeur.executer(etab, &cat, &sort, &ot, oi),
                )
                .await
                {
                    Ok(Ok(r)) => (Some(r), None),
                    Ok(Err(r)) if raison_valide(&r) => (None, Some(r)),
                    Ok(Err(_)) => (None, Some("executeur".into())),
                    Err(_) => (None, Some("delai_depasse".into())),
                },
            };
            let n = sqlx::query(
                "UPDATE cons_lot_objet SET resultat = $3, resultat_raison = $4, traite_le = now()
                  WHERE etablissement_id = $1 AND id = $2 AND resultat IS NULL",
            )
            .bind(etab)
            .bind(id)
            .bind(resultat.map_or("refuse", Resultat::code))
            .bind(raison.as_deref())
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
            if n == 0 {
                tx.commit().await?;
                continue;
            }
            sqlx::query(
                "UPDATE cons_echeance SET etat = $5, modifie_le = now()
                  WHERE etablissement_id = $1 AND categorie_code = $2 AND objet_type = $3 AND objet_id = $4
                    AND etat = 'dans_lot'",
            )
            .bind(etab)
            .bind(&cat)
            .bind(&ot)
            .bind(oi)
            .bind(match (resultat.is_some(), rendu) {
                (true, _) => "execute",
                // Rendu à l'utilité courante : hors des lots suivants, un nouveau fait la fera repartir.
                (false, true) => "exclu",
                (false, false) => "intermediaire",
            })
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await?;
            match resultat {
                Some(Resultat::Detruit) => cr.detruits += 1,
                Some(Resultat::Anonymise) => cr.anonymises += 1,
                Some(Resultat::Verse) => cr.verses += 1,
                None => cr.refuses += 1,
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query("UPDATE cons_lot SET etat = 'execute', execute_le = now(), modifie_le = now() WHERE etablissement_id = $1 AND id = $2 AND etat = 'en_execution'")
            .bind(etab)
            .bind(lot)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let traites = cr.detruits + cr.anonymises + cr.verses;
        sqlx::query("UPDATE cons_execution SET fin_le = now(), objets = $3, erreurs = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(debut)
            .bind(i32::try_from(traites).unwrap_or(i32::MAX))
            .bind(i32::try_from(cr.refuses).unwrap_or(i32::MAX))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await?;
        cr.lot_termine = true;
        Ok(cr)
    }

    async fn lot_executable_dans(
        &self,
        c: &mut sqlx::PgConnection,
        etab: Uuid,
        lot: Uuid,
    ) -> Result<bool, EntDbError> {
        let r = sqlx::query(
            "SELECT validations_requises,
                    (SELECT count(*) FROM cons_lot_validation v WHERE v.etablissement_id = l.etablissement_id AND v.lot_id = l.id) AS vf,
                    (SELECT count(*) FROM cons_lot_objet o WHERE o.etablissement_id = l.etablissement_id AND o.lot_id = l.id
                        AND o.retire_le IS NULL) AS n
               FROM cons_lot l WHERE l.etablissement_id = $1 AND l.id = $2",
        )
        .bind(etab)
        .bind(lot)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
        let req: i16 = r.try_get("validations_requises").map_err(db)?;
        let vf: i64 = r.try_get("vf").map_err(db)?;
        let n: i64 = r.try_get("n").map_err(db)?;
        Ok(vf >= i64::from(req) && n > 0)
    }

    /// RGP-268 (données) — certificat d'un lot exécuté (droit `conformite.lire`) : nombres, dates, référence du
    /// visa. Le PDF signé est produit par le socle 7.
    pub async fn conservation_certificat(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lot: Uuid,
    ) -> Result<CertificatDonnees, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ConformiteLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l = sqlx::query(
            "SELECT categorie_code, sort_final, regle_version, execute_le FROM cons_lot
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'execute'",
        )
        .bind(etab)
        .bind(lot)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        let cat: String = l.try_get("categorie_code").map_err(db)?;
        let c = sqlx::query(
            "SELECT count(*) FILTER (WHERE resultat = 'detruit') AS d, count(*) FILTER (WHERE resultat = 'anonymise') AS a,
                    count(*) FILTER (WHERE resultat = 'verse') AS v, count(*) FILTER (WHERE resultat = 'refuse') AS r,
                    min(e.fait_generateur_le) AS premier, max(e.fait_generateur_le) AS dernier
               FROM cons_lot_objet o
               LEFT JOIN cons_echeance e ON e.etablissement_id = o.etablissement_id AND e.categorie_code = $3
                                        AND e.objet_type = o.objet_type AND e.objet_id = o.objet_id
              WHERE o.etablissement_id = $1 AND o.lot_id = $2 AND o.retire_le IS NULL",
        )
        .bind(etab)
        .bind(lot)
        .bind(&cat)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let visa = sqlx::query("SELECT reference, date_visa FROM cons_visa WHERE etablissement_id = $1 AND lot_id = $2")
            .bind(etab)
            .bind(lot)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await?;
        let cat_def = crate::conservation::categorie(&cat)
            .ok_or(EntDbError::SaisieInvalide("catégorie inconnue"))?;
        Ok(CertificatDonnees {
            lot_id: lot,
            libelle: cat_def.libelle.to_string(),
            categorie: cat,
            sort_final: l.try_get("sort_final").map_err(db)?,
            regle_version: l.try_get("regle_version").map_err(db)?,
            execute_le: l.try_get("execute_le").map_err(db)?,
            detruits: c.try_get("d").map_err(db)?,
            anonymises: c.try_get("a").map_err(db)?,
            verses: c.try_get("v").map_err(db)?,
            refuses: c.try_get("r").map_err(db)?,
            premier_fait_le: c.try_get("premier").map_err(db)?,
            dernier_fait_le: c.try_get("dernier").map_err(db)?,
            visa_reference: visa
                .as_ref()
                .map(|r| r.try_get("reference"))
                .transpose()
                .map_err(db)?,
            visa_date: visa
                .as_ref()
                .map(|r| r.try_get("date_visa"))
                .transpose()
                .map_err(db)?,
        })
    }

    /// RGP-286 — contrôle d'un lot exécuté : combien d'objets détruits ou anonymisés ont encore une donnée chez
    /// leur socle ? Appel système (J+1). Une réponse d'exécuteur en erreur compte comme « subsiste » : le doute
    /// profite à la vérification manuelle, pas à l'oubli.
    pub async fn conservation_controler_lot(
        &self,
        etab: Uuid,
        lot: Uuid,
        executeur: &dyn ExecuteurSortFinal,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query(
            "SELECT objet_type, objet_id FROM cons_lot_objet
              WHERE etablissement_id = $1 AND lot_id = $2 AND resultat IN ('detruit', 'anonymise', 'verse')",
        )
        .bind(etab)
        .bind(lot)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let mut restants = 0;
        for r in &rows {
            let ot: String = r.try_get("objet_type").map_err(db)?;
            let oi: Uuid = r.try_get("objet_id").map_err(db)?;
            if executeur.subsiste(etab, &ot, oi).await.unwrap_or(true) {
                restants += 1;
            }
        }
        Ok(restants)
    }

    /// R-RG22, RGP-283 — rejoue, **avant la réouverture** d'une base restaurée à l'instant `apres`, les objets
    /// détruits ou anonymisés depuis. Un échec est renvoyé : la base ne doit pas être rouverte.
    pub async fn conservation_rejouer_lots(
        &self,
        etab: Uuid,
        apres: DateTime<Utc>,
        executeur: &dyn ExecuteurSortFinal,
    ) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let rows = sqlx::query(
            "SELECT o.objet_type, o.objet_id, l.categorie_code, l.sort_final
               FROM cons_lot_objet o JOIN cons_lot l ON l.etablissement_id = o.etablissement_id AND l.id = o.lot_id
              WHERE o.etablissement_id = $1 AND o.resultat IN ('detruit', 'anonymise', 'verse') AND o.traite_le > $2
              ORDER BY o.traite_le, o.id",
        )
        .bind(etab)
        .bind(apres)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let mut n = 0;
        for r in &rows {
            let ot: String = r.try_get("objet_type").map_err(db)?;
            let oi: Uuid = r.try_get("objet_id").map_err(db)?;
            let cat: String = r.try_get("categorie_code").map_err(db)?;
            let sort: String = r.try_get("sort_final").map_err(db)?;
            if executeur
                .executer(etab, &cat, &sort, &ot, oi)
                .await
                .is_err()
            {
                return Err(EntDbError::ConflitDossier(
                    "le rejeu d'un sort final a échoué : ne pas rouvrir la base",
                ));
            }
            n += 1;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query("INSERT INTO cons_execution (id, etablissement_id, nature, fin_le, objets) VALUES ($1, $2, 'rejeu', now(), $3)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(i32::try_from(n).unwrap_or(i32::MAX))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await?;
        Ok(n)
    }
}
