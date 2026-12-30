//! Socle 51, lots PBA13 (indicateurs) et PBA14 (reprise). Conception : `docs/socles/51_POST_BAC_APPRENTISSAGE.md` §16, §20.10, §25.
//!
//! * **PBA13** : effectifs par statut, contrats en cours, ruptures, taux de présence en centre : **calculés en lecture** à partir des
//!   faits de ScolIA ; indicateurs **officiels** (InserJeunes…) : enregistrés tels que publiés, avec source et millésime, en ajout
//!   seul, **affichés et jamais recalculés** (R-PBA34).
//! * **PBA14** : zone de reprise **transitoire** d'un logiciel de CFA (lignes colonne/valeur en texte, détruite à 60 jours),
//!   convertie en **propositions d'import** (PBA8) : la reprise ne crée jamais de contrat seule. Idempotente : un lot déjà déposé
//!   (même empreinte) est refusé. Le retrait de `statut_apprenant` (3039) attend la décision E8 et n'est pas dans ce lot.

use crate::cahier_c3::empreinte;
use crate::internat_nuit::{conflit, db, refus};
use crate::postbac_pba8::LigneImport;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{Datelike, Duration, NaiveDate};
use ent_auth::Action;
use std::collections::BTreeMap;
use uuid::Uuid;

/// Durée de conservation de la zone de reprise.
pub const REPRISE_JOURS: i64 = 60;
/// Colonnes reconnues d'un fichier de reprise de contrats.
pub const COLONNES_REPRISE: [&str; 5] = ["reference", "siret", "diplome", "debut", "fin"];

#[derive(Debug, Clone, PartialEq)]
pub struct IndicateursCalcules {
    pub jour: NaiveDate,
    pub effectifs_par_statut: Vec<(String, i64)>,
    pub contrats_en_cours: i64,
    pub ruptures_sur_la_periode: i64,
    pub jours_centre_attendus: i64,
    pub jours_absents: i64,
}

impl IndicateursCalcules {
    /// Taux de présence en centre (en pourcentage, une décimale) ; `None` sans jour en centre attendu.
    pub fn taux_presence_centre(&self) -> Option<f64> {
        (self.jours_centre_attendus > 0).then(|| {
            (1000.0 * (self.jours_centre_attendus - self.jours_absents) as f64
                / self.jours_centre_attendus as f64)
                .round()
                / 10.0
        })
    }
}

#[derive(Debug, Clone, PartialEq, sqlx::FromRow)]
pub struct IndicateurPublie {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    /// Valeur telle que publiée (texte décimal).
    pub valeur: String,
    pub unite: String,
    pub millesime: String,
    pub source_url: String,
    pub releve_le: NaiveDate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BilanReprise {
    pub import_id: Option<Uuid>,
    pub reprises: usize,
    pub rejetees: Vec<(i32, String)>,
}

fn premier_du_mois(d: NaiveDate) -> NaiveDate {
    NaiveDate::from_ymd_opt(d.year(), d.month(), 1).unwrap_or(d)
}

fn fin_de_mois(d: NaiveDate) -> NaiveDate {
    let p = premier_du_mois(d);
    let s = if p.month() == 12 {
        NaiveDate::from_ymd_opt(p.year() + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(p.year(), p.month() + 1, 1)
    };
    s.map_or(p, |s| s - Duration::days(1))
}

impl PgEnt {
    async fn indicateurs_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::ApprentissageContrats)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    async fn reprise_exiger(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::InteropCfa)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// PBA-255 : indicateurs calculés en lecture au `jour` ; assiduité et ruptures sur le mois de `jour`.
    pub async fn indicateurs_calcules(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<IndicateursCalcules, EntDbError> {
        self.indicateurs_exiger(etab, acteur, role).await?;
        let (du, au) = (premier_du_mois(jour), fin_de_mois(jour));
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let effectifs: Vec<(String, i64)> = sqlx::query_as(
            "SELECT statut, count(*) FROM ent_eleve_statut WHERE etablissement_id = $1 AND du <= $2 AND (au IS NULL OR au > $2) GROUP BY statut ORDER BY statut",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let (en_cours,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_apprentissage_contrat WHERE etablissement_id = $1 AND etat = 'en_cours' AND debut <= $2 AND fin >= $2",
        )
        .bind(etab)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (ruptures,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_apprentissage_contrat_fait WHERE etablissement_id = $1 AND nature = 'rupture' AND date_effet BETWEEN $2 AND $3",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let contrats: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT eleve_id FROM ent_apprentissage_contrat WHERE etablissement_id = $1 AND debut <= $3 AND fin >= $2 AND etat NOT IN ('projet', 'refuse_depot')",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let (mut attendus, mut absents) = (0i64, 0i64);
        for (eleve,) in contrats {
            let (a, b) = Self::assiduite_centre(&mut tx, etab, eleve, du, au).await?;
            attendus += i64::from(a);
            absents += i64::from(b);
        }
        Ok(IndicateursCalcules {
            jour,
            effectifs_par_statut: effectifs,
            contrats_en_cours: en_cours,
            ruptures_sur_la_periode: ruptures,
            jours_centre_attendus: attendus,
            jours_absents: absents,
        })
    }

    /// Enregistre un indicateur OFFICIEL tel que publié (source HTTPS, millésime). Jamais recalculé ni corrigé : une nouvelle
    /// publication s'ajoute.
    #[allow(clippy::too_many_arguments)]
    pub async fn indicateur_publie_enregistrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        code: &str,
        libelle: &str,
        valeur: &str,
        unite: &str,
        millesime: &str,
        source_url: &str,
        releve_le: NaiveDate,
    ) -> Result<Uuid, EntDbError> {
        self.indicateurs_exiger(etab, acteur, role).await?;
        if !["pourcentage", "nombre"].contains(&unite) {
            return Err(refus("unité inconnue (pourcentage ou nombre)"));
        }
        if !source_url.starts_with("https://") {
            return Err(refus(
                "la source d'un indicateur publié est une adresse https",
            ));
        }
        let v = valeur.trim().to_string();
        if v.parse::<f64>().is_err() || v.len() > 12 {
            return Err(refus("valeur numérique invalide"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_indicateur_publie (id, etablissement_id, code, libelle, valeur, unite, millesime, source_url, releve_le, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5::numeric,$6,$7,$8,$9,$10)",
        )
        .bind(id)
        .bind(etab)
        .bind(code.trim())
        .bind(libelle.trim())
        .bind(v)
        .bind(unite)
        .bind(millesime.trim())
        .bind(source_url)
        .bind(releve_le)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23514") => refus("indicateur invalide (champs requis, pourcentage entre 0 et 100)"),
            _ => db(e),
        })?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Dernière publication de chaque indicateur (code, millésime).
    pub async fn indicateurs_publies(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<IndicateurPublie>, EntDbError> {
        self.indicateurs_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query_as(
            "SELECT id, code, libelle, valeur::text AS valeur, unite, millesime, source_url, releve_le FROM \
               (SELECT DISTINCT ON (code, millesime) * FROM ent_indicateur_publie WHERE etablissement_id = $1 ORDER BY code, millesime, releve_le DESC, cree_le DESC) d \
              ORDER BY code, millesime",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }

    // ───────────────────────── PBA14 : reprise ─────────────────────────

    /// Dépose un lot de reprise (lignes `(numéro, colonne, valeur)`). Un lot identique déjà déposé est refusé (rejouable sans doublon).
    pub async fn reprise_deposer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        libelle: &str,
        lignes: &[(i32, String, String)],
    ) -> Result<Uuid, EntDbError> {
        self.reprise_exiger(etab, acteur, role).await?;
        if libelle.trim().is_empty()
            || libelle.chars().count() > 200
            || lignes.is_empty()
            || lignes.len() > 50_000
        {
            return Err(refus("libellé requis et de 1 à 50 000 valeurs"));
        }
        if lignes.iter().any(|(n, c, v)| {
            *n < 1 || !COLONNES_REPRISE.contains(&c.as_str()) || v.chars().count() > 500
        }) {
            return Err(refus(
                "numéro, colonne ou valeur invalide dans le lot de reprise",
            ));
        }
        let contenu: String = lignes
            .iter()
            .map(|(n, c, v)| format!("{n}|{c}|{v}\n"))
            .collect();
        let emp = empreinte(&contenu);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_apprentissage_reprise_lot (id, etablissement_id, libelle, empreinte, depose_par_user_id) VALUES ($1,$2,$3,$4,$5)")
            .bind(id)
            .bind(etab)
            .bind(libelle.trim())
            .bind(emp)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("ce lot a déjà été déposé"),
                _ => db(e),
            })?;
        for (n, c, v) in lignes {
            sqlx::query("INSERT INTO ent_apprentissage_reprise_ligne (id, etablissement_id, lot_id, numero, colonne, valeur) VALUES ($1,$2,$3,$4,$5,$6)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(n)
                .bind(c)
                .bind(v)
                .execute(&mut *tx)
                .await
                .map_err(|e| match &e {
                    sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => refus("valeur en double pour un même numéro et une même colonne"),
                    _ => db(e),
                })?;
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Convertit un lot en **propositions d'import** pour l'échange `echange` : chaque numéro devient une ligne de contrat si ses
    /// colonnes sont complètes et valides, sinon il est rejeté avec son motif. Rien n'est créé : la validation reste humaine.
    pub async fn reprise_vers_import(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        lot: Uuid,
        echange: Uuid,
    ) -> Result<BilanReprise, EntDbError> {
        self.reprise_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(i32, String, String)> = sqlx::query_as(
            "SELECT numero, colonne, valeur FROM ent_apprentissage_reprise_ligne WHERE etablissement_id = $1 AND lot_id = $2 AND statut = 'attente' ORDER BY numero, colonne",
        )
        .bind(etab)
        .bind(lot)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        if l.is_empty() {
            return Err(conflit("lot introuvable ou déjà traité"));
        }
        let mut par_numero: BTreeMap<i32, BTreeMap<String, String>> = BTreeMap::new();
        for (n, c, v) in l {
            par_numero.entry(n).or_default().insert(c, v);
        }
        let (mut acceptees, mut rejetees): (Vec<(i32, LigneImport)>, Vec<(i32, String)>) =
            (vec![], vec![]);
        for (n, cols) in par_numero {
            let get = |c: &str| {
                cols.get(c)
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
            };
            let date =
                |c: &str| get(c).and_then(|s| NaiveDate::parse_from_str(&s, "%Y-%m-%d").ok());
            let motif = if get("reference").is_none() {
                Some("référence manquante")
            } else if !get("siret").is_some_and(|s| domain_eleve::siret_cle_valide(&s)) {
                Some("SIRET absent ou invalide")
            } else if get("diplome").is_none() {
                Some("diplôme manquant")
            } else if date("debut").is_none()
                || date("fin").is_none()
                || date("fin") <= date("debut")
            {
                Some("dates absentes, mal formées (AAAA-MM-JJ) ou incohérentes")
            } else {
                None
            };
            match motif {
                Some(m) => rejetees.push((n, m.to_string())),
                None => acceptees.push((
                    n,
                    LigneImport {
                        reference: get("reference").unwrap_or_default(),
                        siret: get("siret"),
                        diplome_code: get("diplome"),
                        debut: date("debut"),
                        fin: date("fin"),
                        ..Default::default()
                    },
                )),
            }
        }
        let import_id = if acceptees.is_empty() {
            None
        } else {
            let lignes: Vec<LigneImport> = acceptees.iter().map(|(_, l)| l.clone()).collect();
            Some(
                self.import_cfa_recevoir(etab, acteur, role, echange, "contrats", &lignes)
                    .await?,
            )
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        for (n, _) in &acceptees {
            sqlx::query("UPDATE ent_apprentissage_reprise_ligne SET statut = 'repris' WHERE etablissement_id = $1 AND lot_id = $2 AND numero = $3")
                .bind(etab)
                .bind(lot)
                .bind(n)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        for (n, m) in &rejetees {
            sqlx::query("UPDATE ent_apprentissage_reprise_ligne SET statut = 'rejete', motif = $4 WHERE etablissement_id = $1 AND lot_id = $2 AND numero = $3")
                .bind(etab)
                .bind(lot)
                .bind(n)
                .bind(m)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(BilanReprise {
            import_id,
            reprises: acceptees.len(),
            rejetees,
        })
    }

    /// Détruit les lots de reprise déposés depuis plus de 60 jours (`jour` : jour de l'établissement). Retourne le nombre de lots.
    pub async fn reprise_purger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<u64, EntDbError> {
        self.reprise_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query("DELETE FROM ent_apprentissage_reprise_lot WHERE etablissement_id = $1 AND depose_le::date <= $2")
            .bind(etab)
            .bind(jour - Duration::days(REPRISE_JOURS))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(r.rows_affected())
    }
}
