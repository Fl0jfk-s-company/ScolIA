#![allow(clippy::too_many_arguments, clippy::type_complexity)]
//! Socle 10 (emploi du temps), lot T6 — **contraintes d'établissement** (`docs/socles/10_EMPLOI_DU_TEMPS.md` §12.4,
//! EDT-122, EDT-123, EDT-125, EDT-197).
//!
//! | Action | Fonction | Droit |
//! |---|---|---|
//! | 122 déclarer une contrainte (plage interdite, pause, amplitude, trous, réunion régulière) | [`PgEnt::edt_contrainte_etab_creer`] | `edt.contraintes_gerer` |
//! | 123 indisponibilité d'un lieu, verrou de lieu (EPS de la commune) | [`PgEnt::edt_contrainte_etab_creer`] | `edt.contraintes_gerer` |
//! | 125 temps de déplacement entre deux sites | [`PgEnt::edt_contrainte_etab_creer`] | `edt.contraintes_gerer` |
//! | liste, retrait | [`PgEnt::edt_contraintes_etab_lister`], [`PgEnt::edt_contrainte_etab_retirer`] | `edt.contraintes_gerer` |
//! | 197 reconduire les contraintes de l'année précédente | [`PgEnt::edt_contraintes_etab_reconduire`] | `edt.contraintes_gerer` |
//! | reprise de `ent_edt_contrainte` (083) | [`PgEnt::edt_contraintes_etab_reprendre_083`] | `edt.contraintes_gerer` |
//!
//! **Pas de poids.** Une contrainte est *dure* ou *souple* ; une souple a un niveau parmi trois (faible, normal, fort) :
//! jamais de poids numérique (S-81). Le temps de déplacement, le verrou de lieu et l'indisponibilité de lieu sont toujours durs.
//!
//! **Aucune personne.** Une contrainte d'établissement ne vise jamais un agent : les indisponibilités et préférences des
//! personnes sont des vœux (campagne, `edt_voeux`). La reprise de 083 ne reprend donc que les indisponibilités de **lieux** ;
//! les indisponibilités de professeurs et les préférences restent dans 083 (lisibles jusqu'à T11) et sont à redéclarer comme
//! vœux ; le rapport de reprise les compte.
//!
//! **Rien ne se supprime.** Une contrainte retirée garde sa ligne (`retiree_le`, `retiree_par`) pour le diagnostic (T7).

use chrono::{DateTime, Datelike, NaiveDate, NaiveTime, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::ref_commun::{conflit, db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

pub const NATURES_CONTRAINTE: [&str; 8] = [
    "plage_interdite",
    "pause_minimale",
    "amplitude_max",
    "trous_max",
    "reunion_reguliere",
    "deplacement_sites",
    "verrou_lieu",
    "lieu_indisponible",
];

/// Natures toujours dures (EDT-123, EDT-125, EDT-124 côté lieu).
const NATURES_DURES: [&str; 3] = ["deplacement_sites", "verrou_lieu", "lieu_indisponible"];

#[derive(Debug, Clone, Serialize, Deserialize, FromRow, PartialEq, Eq)]
pub struct ContrainteEtab {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub nature: String,
    pub site_id: Option<Uuid>,
    pub site2_id: Option<Uuid>,
    pub niveau_id: Option<Uuid>,
    pub classe_id: Option<Uuid>,
    pub groupe_id: Option<Uuid>,
    pub lieu_id: Option<Uuid>,
    pub jour_semaine: Option<i16>,
    pub heure_debut: Option<NaiveTime>,
    pub heure_fin: Option<NaiveTime>,
    pub valeur: Option<i16>,
    pub valable_du: Option<NaiveDate>,
    pub valable_au: Option<NaiveDate>,
    pub libelle: String,
    pub force: String,
    pub niveau: Option<String>,
    pub origine: String,
    pub cree_le: DateTime<Utc>,
    pub retiree_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CmdContrainteEtab {
    pub annee_id: Uuid,
    pub nature: String,
    #[serde(default)]
    pub site_id: Option<Uuid>,
    #[serde(default)]
    pub site2_id: Option<Uuid>,
    #[serde(default)]
    pub niveau_id: Option<Uuid>,
    #[serde(default)]
    pub classe_id: Option<Uuid>,
    #[serde(default)]
    pub groupe_id: Option<Uuid>,
    #[serde(default)]
    pub lieu_id: Option<Uuid>,
    #[serde(default)]
    pub jour_semaine: Option<i16>,
    #[serde(default)]
    pub heure_debut: Option<NaiveTime>,
    #[serde(default)]
    pub heure_fin: Option<NaiveTime>,
    #[serde(default)]
    pub valeur: Option<i16>,
    #[serde(default)]
    pub valable_du: Option<NaiveDate>,
    #[serde(default)]
    pub valable_au: Option<NaiveDate>,
    pub libelle: String,
    /// `dure` (défaut) ou `souple`.
    #[serde(default)]
    pub force: Option<String>,
    /// Pour une souple : `faible`, `normal` (défaut) ou `fort`.
    #[serde(default)]
    pub niveau: Option<String>,
}

/// Bilan d'une reconduction N → N+1 (EDT-197).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RapportReconduction {
    pub reconduites: i64,
    /// Déjà présentes dans l'année cible (même nature, cible, plage et valeur) : rien n'est dupliqué.
    pub deja_presentes: i64,
    /// Non reconduites : la cible est une classe ou un groupe, propres à l'année précédente.
    pub ignorees_classe_ou_groupe: i64,
}

/// Bilan de la reprise de 083.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct RapportReprise083 {
    pub reprises: i64,
    pub deja_reprises: i64,
    /// Indisponibilités de salles dont le code ne correspond à aucun lieu : à saisir à la main.
    pub salle_inconnue: i64,
    /// Indisponibilités de professeurs et préférences : des personnes, donc des vœux ; non reprises ici.
    pub personnes_non_reprises: i64,
}

const COLONNES: &str = "id, annee_id, nature, site_id, site2_id, niveau_id, classe_id, groupe_id, lieu_id, jour_semaine,
    heure_debut, heure_fin, valeur, valable_du, valable_au, libelle, force, niveau, origine, cree_le, retiree_le";

fn nb_cibles(c: &CmdContrainteEtab) -> usize {
    [c.site_id, c.niveau_id, c.classe_id, c.groupe_id, c.lieu_id]
        .iter()
        .filter(|x| x.is_some())
        .count()
}

/// Contrôle de forme d'une commande, sans base (les contraintes de la table le redisent).
pub fn verifier_commande(c: &CmdContrainteEtab) -> Result<(String, Option<String>), EntDbError> {
    if !NATURES_CONTRAINTE.contains(&c.nature.as_str()) {
        return Err(invalide());
    }
    let libelle = c.libelle.trim();
    if libelle.is_empty() || libelle.chars().count() > 160 {
        return Err(invalide());
    }
    if nb_cibles(c) > 1 {
        return Err(invalide());
    }
    if c.site2_id.is_some() && c.nature != "deplacement_sites" {
        return Err(invalide());
    }
    if let Some(j) = c.jour_semaine {
        if !(1..=7).contains(&j) {
            return Err(invalide());
        }
    }
    if let (Some(d), Some(f)) = (c.heure_debut, c.heure_fin) {
        if f <= d {
            return Err(invalide());
        }
    }
    if let (Some(d), Some(f)) = (c.valable_du, c.valable_au) {
        if f < d {
            return Err(invalide());
        }
    }
    let plage = c.heure_debut.is_some() && c.heure_fin.is_some();
    let valeur = c.valeur;
    let ok = match c.nature.as_str() {
        "plage_interdite" => plage,
        "reunion_reguliere" => c.jour_semaine.is_some() && plage,
        "pause_minimale" => valeur.is_some_and(|v| (1..=480).contains(&v)),
        "amplitude_max" => valeur.is_some_and(|v| (60..=1440).contains(&v)),
        "trous_max" => valeur.is_some_and(|v| (0..=12).contains(&v)),
        "deplacement_sites" => {
            valeur.is_some_and(|v| (1..=240).contains(&v))
                && c.site_id.is_some()
                && c.site2_id.is_some()
                && c.site_id != c.site2_id
        }
        "verrou_lieu" => c.lieu_id.is_some() && c.jour_semaine.is_some() && plage,
        "lieu_indisponible" => c.lieu_id.is_some(),
        _ => false,
    };
    if !ok {
        return Err(invalide());
    }
    let force = match c.force.as_deref().map(str::trim) {
        None | Some("") | Some("dure") => "dure",
        Some("souple") => "souple",
        _ => return Err(invalide()),
    };
    if NATURES_DURES.contains(&c.nature.as_str()) && force != "dure" {
        return Err(invalide());
    }
    let niveau = match (force, c.niveau.as_deref().map(str::trim)) {
        ("dure", None | Some("")) => None,
        ("dure", Some(_)) => return Err(invalide()),
        ("souple", None | Some("")) => Some("normal".to_string()),
        ("souple", Some(n @ ("faible" | "normal" | "fort"))) => Some(n.to_string()),
        _ => return Err(invalide()),
    };
    Ok((force.to_string(), niveau))
}

/// Nombre de lignes de `table` (clé `id`) de l'établissement parmi les `ids` : toute cible doit exister dans l'établissement.
async fn existe(
    tx: &mut TenantTx<'_>,
    table: &'static str,
    etab: Uuid,
    id: Option<Uuid>,
) -> Result<(), EntDbError> {
    let Some(id) = id else { return Ok(()) };
    let sql = format!("SELECT count(*) FROM {table} WHERE id = $1 AND etablissement_id = $2");
    let n: i64 = sqlx::query_scalar(&sql)
        .bind(id)
        .bind(etab)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
    if n == 0 {
        return Err(invalide());
    }
    Ok(())
}

async fn annee_de_l_etab(tx: &mut TenantTx<'_>, etab: Uuid, annee: Uuid) -> Result<(), EntDbError> {
    existe(tx, "ent_annee_scolaire", etab, Some(annee))
        .await
        .map_err(|e| match e {
            EntDbError::Domain(_) => introuvable(),
            autre => autre,
        })
}

impl PgEnt {
    /// EDT-122, 123, 125. 201 côté API ; 409 si la même contrainte est déjà active.
    pub async fn edt_contrainte_etab_creer(
        &self,
        a: &Acteur<'_>,
        cmd: &CmdContrainteEtab,
    ) -> Result<ContrainteEtab, EntDbError> {
        self.exiger_edt(a, Action::EdtContraintesGerer).await?;
        let (force, niveau) = verifier_commande(cmd)?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        annee_de_l_etab(&mut tx, e, cmd.annee_id).await?;
        existe(&mut tx, "ent_site", e, cmd.site_id).await?;
        existe(&mut tx, "ent_site", e, cmd.site2_id).await?;
        existe(&mut tx, "ent_niveau", e, cmd.niveau_id).await?;
        existe(&mut tx, "ent_classe", e, cmd.classe_id).await?;
        existe(&mut tx, "ent_groupe", e, cmd.groupe_id).await?;
        existe(&mut tx, "ent_salle", e, cmd.lieu_id).await?;
        let doublons: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_edt_contrainte_etab
              WHERE etablissement_id = $1 AND annee_id = $2 AND nature = $3 AND retiree_le IS NULL
                AND site_id IS NOT DISTINCT FROM $4 AND site2_id IS NOT DISTINCT FROM $5
                AND niveau_id IS NOT DISTINCT FROM $6 AND classe_id IS NOT DISTINCT FROM $7
                AND groupe_id IS NOT DISTINCT FROM $8 AND lieu_id IS NOT DISTINCT FROM $9
                AND jour_semaine IS NOT DISTINCT FROM $10 AND heure_debut IS NOT DISTINCT FROM $11
                AND heure_fin IS NOT DISTINCT FROM $12 AND valeur IS NOT DISTINCT FROM $13
                AND valable_du IS NOT DISTINCT FROM $14 AND valable_au IS NOT DISTINCT FROM $15",
        )
        .bind(e)
        .bind(cmd.annee_id)
        .bind(&cmd.nature)
        .bind(cmd.site_id)
        .bind(cmd.site2_id)
        .bind(cmd.niveau_id)
        .bind(cmd.classe_id)
        .bind(cmd.groupe_id)
        .bind(cmd.lieu_id)
        .bind(cmd.jour_semaine)
        .bind(cmd.heure_debut)
        .bind(cmd.heure_fin)
        .bind(cmd.valeur)
        .bind(cmd.valable_du)
        .bind(cmd.valable_au)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if doublons > 0 {
            return Err(conflit());
        }
        let id = Uuid::new_v4();
        let sql = format!(
            "INSERT INTO ent_edt_contrainte_etab
               (id, etablissement_id, annee_id, nature, site_id, site2_id, niveau_id, classe_id, groupe_id, lieu_id,
                jour_semaine, heure_debut, heure_fin, valeur, valable_du, valable_au, libelle, force, niveau, origine, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,'saisie',$20)
             RETURNING {COLONNES}"
        );
        let c: ContrainteEtab = sqlx::query_as(&sql)
            .bind(id)
            .bind(e)
            .bind(cmd.annee_id)
            .bind(&cmd.nature)
            .bind(cmd.site_id)
            .bind(cmd.site2_id)
            .bind(cmd.niveau_id)
            .bind(cmd.classe_id)
            .bind(cmd.groupe_id)
            .bind(cmd.lieu_id)
            .bind(cmd.jour_semaine)
            .bind(cmd.heure_debut)
            .bind(cmd.heure_fin)
            .bind(cmd.valeur)
            .bind(cmd.valable_du)
            .bind(cmd.valable_au)
            .bind(cmd.libelle.trim())
            .bind(&force)
            .bind(niveau)
            .bind(a.user_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(c)
    }

    /// Contraintes d'une année (actives ; `avec_retirees` ajoute les retirées, pour le diagnostic).
    pub async fn edt_contraintes_etab_lister(
        &self,
        a: &Acteur<'_>,
        annee_id: Uuid,
        avec_retirees: bool,
    ) -> Result<Vec<ContrainteEtab>, EntDbError> {
        self.exiger_edt(a, Action::EdtContraintesGerer).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let sql = format!(
            "SELECT {COLONNES} FROM ent_edt_contrainte_etab
              WHERE etablissement_id = $1 AND annee_id = $2 AND ($3 OR retiree_le IS NULL)
              ORDER BY nature, jour_semaine NULLS FIRST, heure_debut NULLS FIRST, cree_le, id"
        );
        let rows = sqlx::query_as(&sql)
            .bind(e)
            .bind(annee_id)
            .bind(avec_retirees)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        Ok(rows)
    }

    /// Retire une contrainte (la ligne reste). 404 si inconnue ou d'un autre établissement ; 409 si déjà retirée.
    pub async fn edt_contrainte_etab_retirer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_edt(a, Action::EdtContraintesGerer).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let etat: Option<Option<DateTime<Utc>>> = sqlx::query_scalar(
            "SELECT retiree_le FROM ent_edt_contrainte_etab WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(e)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match etat {
            None => return Err(introuvable()),
            Some(Some(_)) => return Err(conflit()),
            Some(None) => {}
        }
        sqlx::query(
            "UPDATE ent_edt_contrainte_etab SET retiree_le = now(), retiree_par = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(id)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// EDT-197 : reconduit les contraintes actives de `source` vers `cible` (proposition : l'ADJ relit ensuite). Les dates de
    /// validité avancent du nombre d'années qui sépare les deux années ; les cibles « classe » et « groupe » ne sont pas
    /// reconduites (propres à l'année précédente). Rejouable : une contrainte identique déjà présente n'est pas dupliquée.
    pub async fn edt_contraintes_etab_reconduire(
        &self,
        a: &Acteur<'_>,
        source: Uuid,
        cible: Uuid,
    ) -> Result<RapportReconduction, EntDbError> {
        self.exiger_edt(a, Action::EdtContraintesGerer).await?;
        if source == cible {
            return Err(invalide());
        }
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        annee_de_l_etab(&mut tx, e, source).await?;
        annee_de_l_etab(&mut tx, e, cible).await?;
        let debuts: Vec<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT id, date_debut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id IN ($2, $3)",
        )
        .bind(e)
        .bind(source)
        .bind(cible)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let debut = |id: Uuid| {
            debuts
                .iter()
                .find(|(i, _)| *i == id)
                .map(|(_, d)| *d)
                .ok_or_else(introuvable)
        };
        let ecart = i64::from(debut(cible)?.year() - debut(source)?.year());
        let sql = format!(
            "SELECT {COLONNES} FROM ent_edt_contrainte_etab
              WHERE etablissement_id = $1 AND annee_id = $2 AND retiree_le IS NULL ORDER BY cree_le, id"
        );
        let anciennes: Vec<ContrainteEtab> = sqlx::query_as(&sql)
            .bind(e)
            .bind(source)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut rapport = RapportReconduction::default();
        for c in anciennes {
            if c.classe_id.is_some() || c.groupe_id.is_some() {
                rapport.ignorees_classe_ou_groupe += 1;
                continue;
            }
            let decale = |d: Option<NaiveDate>| {
                d.map(|d| {
                    d.with_year(d.year() + ecart as i32)
                        .unwrap_or_else(|| d + chrono::Duration::days(365 * ecart))
                })
            };
            let (du, au) = (decale(c.valable_du), decale(c.valable_au));
            let deja: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM ent_edt_contrainte_etab
                  WHERE etablissement_id = $1 AND annee_id = $2 AND nature = $3 AND retiree_le IS NULL
                    AND site_id IS NOT DISTINCT FROM $4 AND site2_id IS NOT DISTINCT FROM $5
                    AND niveau_id IS NOT DISTINCT FROM $6 AND lieu_id IS NOT DISTINCT FROM $7
                    AND jour_semaine IS NOT DISTINCT FROM $8 AND heure_debut IS NOT DISTINCT FROM $9
                    AND heure_fin IS NOT DISTINCT FROM $10 AND valeur IS NOT DISTINCT FROM $11
                    AND valable_du IS NOT DISTINCT FROM $12 AND valable_au IS NOT DISTINCT FROM $13",
            )
            .bind(e)
            .bind(cible)
            .bind(&c.nature)
            .bind(c.site_id)
            .bind(c.site2_id)
            .bind(c.niveau_id)
            .bind(c.lieu_id)
            .bind(c.jour_semaine)
            .bind(c.heure_debut)
            .bind(c.heure_fin)
            .bind(c.valeur)
            .bind(du)
            .bind(au)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if deja > 0 {
                rapport.deja_presentes += 1;
                continue;
            }
            sqlx::query(
                "INSERT INTO ent_edt_contrainte_etab
                   (id, etablissement_id, annee_id, nature, site_id, site2_id, niveau_id, lieu_id, jour_semaine, heure_debut,
                    heure_fin, valeur, valable_du, valable_au, libelle, force, niveau, origine, cree_par)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,'reconduction',$18)",
            )
            .bind(Uuid::new_v4())
            .bind(e)
            .bind(cible)
            .bind(&c.nature)
            .bind(c.site_id)
            .bind(c.site2_id)
            .bind(c.niveau_id)
            .bind(c.lieu_id)
            .bind(c.jour_semaine)
            .bind(c.heure_debut)
            .bind(c.heure_fin)
            .bind(c.valeur)
            .bind(du)
            .bind(au)
            .bind(&c.libelle)
            .bind(&c.force)
            .bind(&c.niveau)
            .bind(a.user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            rapport.reconduites += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(rapport)
    }

    /// Reprise de 083 vers l'année `annee_id` : les indisponibilités de **lieux** deviennent des contraintes
    /// `lieu_indisponible` (jour et heures conservés) ; rejouable (une ligne de 083 ne se reprend qu'une fois).
    pub async fn edt_contraintes_etab_reprendre_083(
        &self,
        a: &Acteur<'_>,
        annee_id: Uuid,
    ) -> Result<RapportReprise083, EntDbError> {
        self.exiger_edt(a, Action::EdtContraintesGerer).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        annee_de_l_etab(&mut tx, e, annee_id).await?;
        let lignes: Vec<(
            Uuid,
            String,
            Option<String>,
            Option<i16>,
            Option<NaiveTime>,
            Option<NaiveTime>,
            String,
        )> = sqlx::query_as(
            "SELECT id, kind, salle_code, jour_semaine, heure_debut, heure_fin, detail
                   FROM ent_edt_contrainte WHERE etablissement_id = $1 ORDER BY created_at, id",
        )
        .bind(e)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut r = RapportReprise083::default();
        for (id, kind, salle, jour, debut, fin, detail) in lignes {
            if kind != "salle_indispo" {
                r.personnes_non_reprises += 1;
                continue;
            }
            let dejas: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM ent_edt_contrainte_etab WHERE etablissement_id = $1 AND reprise_de_id = $2",
            )
            .bind(e)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if dejas > 0 {
                r.deja_reprises += 1;
                continue;
            }
            let lieu: Option<(Uuid, String)> = match salle.as_deref() {
                Some(code) => sqlx::query_as(
                    "SELECT id, libelle FROM ent_salle WHERE etablissement_id = $1 AND code = $2",
                )
                .bind(e)
                .bind(code)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?,
                None => None,
            };
            let Some((lieu_id, libelle_lieu)) = lieu else {
                r.salle_inconnue += 1;
                continue;
            };
            let heures_ok = matches!((debut, fin), (Some(d), Some(f)) if f > d)
                || (debut.is_none() && fin.is_none());
            let (debut, fin) = if heures_ok {
                (debut, fin)
            } else {
                (None, None)
            };
            let libelle: String = if detail.trim().is_empty() {
                format!("Reprise : {libelle_lieu} indisponible")
            } else {
                detail.trim().chars().take(160).collect()
            };
            sqlx::query(
                "INSERT INTO ent_edt_contrainte_etab
                   (id, etablissement_id, annee_id, nature, lieu_id, jour_semaine, heure_debut, heure_fin, libelle, force,
                    origine, reprise_de_id, cree_par)
                 VALUES ($1,$2,$3,'lieu_indisponible',$4,$5,$6,$7,$8,'dure','reprise',$9,$10)",
            )
            .bind(Uuid::new_v4())
            .bind(e)
            .bind(annee_id)
            .bind(lieu_id)
            .bind(jour)
            .bind(debut)
            .bind(fin)
            .bind(libelle)
            .bind(id)
            .bind(a.user_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            r.reprises += 1;
        }
        tx.commit().await.map_err(db)?;
        Ok(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(s: &str) -> NaiveTime {
        NaiveTime::parse_from_str(s, "%H:%M").unwrap()
    }

    fn base(nature: &str) -> CmdContrainteEtab {
        CmdContrainteEtab {
            annee_id: Uuid::new_v4(),
            nature: nature.into(),
            libelle: "x".into(),
            ..Default::default()
        }
    }

    #[test]
    fn plage_interdite_demande_une_plage() {
        let mut c = base("plage_interdite");
        assert!(verifier_commande(&c).is_err());
        c.heure_debut = Some(h("13:00"));
        c.heure_fin = Some(h("12:00"));
        assert!(verifier_commande(&c).is_err());
        c.heure_fin = Some(h("17:30"));
        assert_eq!(verifier_commande(&c).unwrap(), ("dure".to_string(), None));
    }

    #[test]
    fn souple_a_un_niveau_dure_n_en_a_pas() {
        let mut c = base("pause_minimale");
        c.valeur = Some(60);
        c.force = Some("souple".into());
        assert_eq!(
            verifier_commande(&c).unwrap(),
            ("souple".to_string(), Some("normal".to_string()))
        );
        c.niveau = Some("fort".into());
        assert_eq!(verifier_commande(&c).unwrap().1.as_deref(), Some("fort"));
        c.niveau = Some("10".into());
        assert!(verifier_commande(&c).is_err());
        c.force = Some("dure".into());
        c.niveau = Some("fort".into());
        assert!(verifier_commande(&c).is_err());
    }

    #[test]
    fn deplacement_verrou_et_lieu_sont_toujours_durs() {
        let (s1, s2) = (Uuid::new_v4(), Uuid::new_v4());
        let mut c = base("deplacement_sites");
        c.valeur = Some(15);
        c.site_id = Some(s1);
        c.site2_id = Some(s2);
        assert!(verifier_commande(&c).is_ok());
        c.force = Some("souple".into());
        assert!(verifier_commande(&c).is_err());
        c.force = None;
        c.site2_id = Some(s1);
        assert!(verifier_commande(&c).is_err(), "deux sites identiques");
        let mut l = base("lieu_indisponible");
        l.lieu_id = Some(Uuid::new_v4());
        assert!(verifier_commande(&l).is_ok());
        l.force = Some("souple".into());
        assert!(verifier_commande(&l).is_err());
    }

    #[test]
    fn une_seule_cible_et_nature_connue() {
        let mut c = base("trous_max");
        c.valeur = Some(2);
        c.classe_id = Some(Uuid::new_v4());
        assert!(verifier_commande(&c).is_ok());
        c.niveau_id = Some(Uuid::new_v4());
        assert!(verifier_commande(&c).is_err(), "deux cibles");
        assert!(verifier_commande(&base("inconnue")).is_err());
        let mut v = base("verrou_lieu");
        v.lieu_id = Some(Uuid::new_v4());
        assert!(verifier_commande(&v).is_err(), "jour et plage requis");
        v.jour_semaine = Some(2);
        v.heure_debut = Some(h("08:00"));
        v.heure_fin = Some(h("10:00"));
        assert!(verifier_commande(&v).is_ok());
    }

    #[test]
    fn bornes_des_valeurs() {
        let mut c = base("amplitude_max");
        c.valeur = Some(30);
        assert!(verifier_commande(&c).is_err());
        c.valeur = Some(480);
        assert!(verifier_commande(&c).is_ok());
        let mut t = base("trous_max");
        t.valeur = Some(0);
        assert!(verifier_commande(&t).is_ok(), "zéro trou autorisé");
        t.valeur = Some(13);
        assert!(verifier_commande(&t).is_err());
    }
}
