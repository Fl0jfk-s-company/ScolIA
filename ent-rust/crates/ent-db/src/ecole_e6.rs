//! Socle 50 (premier degré), lot E50-6 — relation avec la commune : convention de l'école et liste remise.
//! Convention : `referentiel.gerer` ; liste : `exports.officiels`. La liste ne contient que ce que la convention
//! autorise (date de naissance, régime de restauration en option) ; le fichier n'est jamais conservé, le journal
//! ne garde que qui, quand et combien.

use chrono::NaiveDate;
use domain_eleve::{rendre_csv_commune, LigneCommune, VERSION_FORMAT_COMMUNE};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::ecole_e4::SELECT_EFFECTIFS;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::TenantTx;

fn invalide(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, msg)
}
fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("ecole_e6", e))
}

#[derive(Debug, Clone, Serialize)]
pub struct ConventionCommune {
    pub id: Uuid,
    pub site_id: Uuid,
    pub libelle: String,
    pub avec_naissance: bool,
    pub avec_regime: bool,
    pub actif: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ConventionCommuneSaisie {
    pub site_id: Uuid,
    pub libelle: String,
    pub avec_naissance: bool,
    pub avec_regime: bool,
    pub actif: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ListeCommune {
    pub version: &'static str,
    pub au: NaiveDate,
    pub nb_lignes: usize,
    pub csv: String,
}

impl PgEnt {
    pub async fn ecole_convention_poser_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        s: ConventionCommuneSaisie,
    ) -> Result<ConventionCommune, EntDbError> {
        if !Self::peut_etablissement(role, Action::ReferentielGerer) {
            return Err(EntDbError::Forbidden);
        }
        let libelle = s.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 120 {
            return Err(invalide("libellé de la convention : 1 à 120 caractères"));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?;
        let ecole: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM public.ent_ecole_profil WHERE etablissement_id = $1 AND site_id = $2",
        )
        .bind(etablissement_id)
        .bind(s.site_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ecole.is_none() {
            return Err(invalide("ce site n'est pas une école"));
        }
        let r = sqlx::query(
            "INSERT INTO public.ent_ecole_commune_convention
                 (id, etablissement_id, site_id, libelle, avec_naissance, avec_regime, actif)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (etablissement_id, site_id) DO UPDATE SET
                 libelle = EXCLUDED.libelle, avec_naissance = EXCLUDED.avec_naissance,
                 avec_regime = EXCLUDED.avec_regime, actif = EXCLUDED.actif, modifie_le = now()
             RETURNING id, site_id, libelle, avec_naissance, avec_regime, actif",
        )
        .bind(Uuid::new_v4())
        .bind(etablissement_id)
        .bind(s.site_id)
        .bind(libelle)
        .bind(s.avec_naissance)
        .bind(s.avec_regime)
        .bind(s.actif)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ConventionCommune {
            id: r.get("id"),
            site_id: r.get("site_id"),
            libelle: r.get("libelle"),
            avec_naissance: r.get("avec_naissance"),
            avec_regime: r.get("avec_regime"),
            actif: r.get("actif"),
        })
    }

    pub async fn ecole_convention_lire(
        &self,
        etablissement_id: Uuid,
        role: &str,
        site_id: Uuid,
    ) -> Result<Option<ConventionCommune>, EntDbError> {
        if !(Self::peut_etablissement(role, Action::ReferentielLire) || Self::peut_etablissement(role, Action::ReferentielGerer)) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?;
        let r = sqlx::query(
            "SELECT id, site_id, libelle, avec_naissance, avec_regime, actif FROM public.ent_ecole_commune_convention
              WHERE etablissement_id = $1 AND site_id = $2",
        )
        .bind(etablissement_id)
        .bind(site_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok(r.map(|r| ConventionCommune {
            id: r.get("id"),
            site_id: r.get("site_id"),
            libelle: r.get("libelle"),
            avec_naissance: r.get("avec_naissance"),
            avec_regime: r.get("avec_regime"),
            actif: r.get("actif"),
        }))
    }

    /// Liste des élèves de l'école à une date, limitée par la convention active ; consignée au journal.
    pub async fn ecole_liste_commune_exporter_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        site_id: Uuid,
        au: NaiveDate,
    ) -> Result<ListeCommune, EntDbError> {
        if !Self::peut_etablissement(role, Action::ExportsOfficiels) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id).await.map_err(db)?;
        let conv = sqlx::query(
            "SELECT id, avec_naissance, avec_regime, actif FROM public.ent_ecole_commune_convention
              WHERE etablissement_id = $1 AND site_id = $2",
        )
        .bind(etablissement_id)
        .bind(site_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(invalide("aucune convention avec la commune pour cette école"))?;
        if !conv.get::<bool, _>("actif") {
            return Err(EntDbError::Refus(RefusMetier::Conflit, "la convention avec la commune est inactive"));
        }
        let (convention_id, avec_naissance, avec_regime): (Uuid, bool, bool) =
            (conv.get("id"), conv.get("avec_naissance"), conv.get("avec_regime"));
        let sql = format!(
            "WITH sel AS ({SELECT_EFFECTIFS})
             SELECT e.nom, e.prenom, e.regime, c.libelle AS classe,
                    (SELECT array_agg(n.code ORDER BY n.ordre, n.code)
                       FROM public.ent_ecole_classe_niveau cn
                       JOIN public.ent_niveau n ON n.etablissement_id = cn.etablissement_id AND n.id = cn.niveau_id
                      WHERE cn.etablissement_id = c.etablissement_id AND cn.classe_id = c.id) AS niveaux,
                    i.date_naissance
               FROM sel
               JOIN public.ent_eleve e ON e.etablissement_id = $1 AND e.id = sel.eleve_id
               JOIN public.ent_classe c ON c.etablissement_id = $1 AND c.id = sel.classe_id
               LEFT JOIN LATERAL (SELECT date_naissance FROM public.ent_eleve_identite x
                                   WHERE x.etablissement_id = e.etablissement_id AND x.eleve_id = e.id
                                     AND x.remplacee_par IS NULL AND x.effet_du <= $4
                                   ORDER BY x.effet_du DESC, x.enregistre_le DESC LIMIT 1) i ON true
              ORDER BY c.libelle, e.nom, e.prenom, e.id"
        );
        let rows = sqlx::query(&sql)
            .bind(etablissement_id)
            .bind(site_id)
            .bind(au)
            .bind(au)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let lignes: Vec<LigneCommune> = rows
            .iter()
            .map(|r| LigneCommune {
                nom: r.get("nom"),
                prenom: r.get("prenom"),
                classe: r.get("classe"),
                niveaux: r.get::<Option<Vec<String>>, _>("niveaux").unwrap_or_default(),
                date_naissance: r.get::<Option<NaiveDate>, _>("date_naissance").map(|d| d.to_string()),
                regime: r.get("regime"),
            })
            .collect();
        sqlx::query(
            "INSERT INTO public.ent_ecole_commune_liste
                 (id, etablissement_id, convention_id, au, nb_lignes, avec_naissance, avec_regime, par_user_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(Uuid::new_v4())
        .bind(etablissement_id)
        .bind(convention_id)
        .bind(au)
        .bind(lignes.len() as i32)
        .bind(avec_naissance)
        .bind(avec_regime)
        .bind(user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(ListeCommune {
            version: VERSION_FORMAT_COMMUNE,
            au,
            nb_lignes: lignes.len(),
            csv: rendre_csv_commune(&lignes, avec_naissance, avec_regime),
        })
    }
}
