//! Socle 43, PS9 : convention avec le partenaire d'une offre et accès de suivi du partenaire (migration 7311).
//! La vitrine publique existe déjà (`part_publiques`). L'accès du partenaire ne rend que des nombres : aucun nom
//! d'élève ni de famille. Il exige une convention signée en cours, à la création comme à chaque lecture.

use chrono::{Duration, NaiveDate};
use ent_auth::Action;
use ent_types::periscolaire_services::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::cahier_c3::{decouper_jeton, empreinte};
use crate::dossier_personnes::aujourdhui_tx;
use crate::periscolaire::journal_tx;
use crate::personnels::{conflit, db, ecriture, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Une convention couvre `jour` : signée et dans ses dates.
const EN_COURS: &str = "c.close_le IS NULL AND c.signee_le IS NOT NULL";

pub(crate) fn etat_convention(
    du: Option<NaiveDate>,
    au: Option<NaiveDate>,
    signee: Option<NaiveDate>,
    assurance: Option<NaiveDate>,
    jour: NaiveDate,
) -> &'static str {
    let (Some(_), Some(au)) = (du, au) else {
        return "absente";
    };
    if au < jour {
        "expiree"
    } else if signee.is_none() {
        "a_signer"
    } else if assurance.is_some_and(|a| a < jour) {
        "assurance_expiree"
    } else if au <= jour + Duration::days(60) {
        "expire_bientot"
    } else {
        "a_jour"
    }
}

async fn convention_valide_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    offre: Uuid,
    jour: NaiveDate,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(&format!(
        "SELECT EXISTS (SELECT 1 FROM ent_part_convention c WHERE c.etablissement_id = $1 AND c.offre_id = $2 AND {EN_COURS} AND c.du <= $3 AND c.au >= $3)"
    ))
    .bind(etab).bind(offre).bind(jour).fetch_one(conn).await.map_err(db)
}

impl PgEnt {
    /// Toutes les offres non archivées avec l'état de leur convention (les alertes sont en tête).
    pub async fn part_conventions(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ConventionDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        type L = (
            Uuid,
            String,
            String,
            Option<String>,
            Option<String>,
            Option<NaiveDate>,
            Option<NaiveDate>,
            Option<NaiveDate>,
            Option<NaiveDate>,
        );
        let l: Vec<L> = sqlx::query_as(
            "SELECT o.id, o.titre, o.partenaire, c.reference, c.signataire, c.du, c.au, c.signee_le, c.assurance_au
               FROM ent_part_offre o
          LEFT JOIN ent_part_convention c ON c.etablissement_id = o.etablissement_id AND c.offre_id = o.id AND c.close_le IS NULL
              WHERE o.etablissement_id = $1 AND o.statut <> 'archive' ORDER BY o.titre",
        )
        .bind(etab).fetch_all(&mut *tx).await.map_err(db)?;
        let mut v: Vec<ConventionDto> = l
            .into_iter()
            .map(
                |(
                    offre_id,
                    offre_titre,
                    partenaire,
                    reference,
                    signataire,
                    du,
                    au,
                    signee_le,
                    assurance_au,
                )| ConventionDto {
                    etat: etat_convention(du, au, signee_le, assurance_au, jour).to_string(),
                    offre_id,
                    offre_titre,
                    partenaire,
                    reference: reference.unwrap_or_default(),
                    signataire: signataire.unwrap_or_default(),
                    du,
                    au,
                    signee_le,
                    assurance_au,
                },
            )
            .collect();
        v.sort_by_key(|c| c.etat == "a_jour");
        Ok(v)
    }

    /// Enregistre (ou corrige) la convention courante d'une offre. Une nouvelle période clôt l'ancienne.
    pub async fn part_convention_enregistrer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        offre: Uuid,
        b: &ConventionBody,
    ) -> Result<(), EntDbError> {
        self.ins_exiger(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        if b.au < b.du || b.reference.chars().count() > 80 || b.signataire.chars().count() > 120 {
            return Err(invalide(
                "Convention invalide (dates, référence, signataire).",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_part_offre WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(offre)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        existe.ok_or_else(introuvable)?;
        sqlx::query("UPDATE ent_part_convention SET close_le = now() WHERE etablissement_id = $1 AND offre_id = $2 AND close_le IS NULL")
            .bind(etab).bind(offre).execute(&mut *tx).await.map_err(ecriture)?;
        sqlx::query(
            "INSERT INTO ent_part_convention (id, etablissement_id, offre_id, reference, signataire, du, au, signee_le, assurance_au, cree_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
        )
        .bind(Uuid::new_v4()).bind(etab).bind(offre).bind(b.reference.trim()).bind(b.signataire.trim())
        .bind(b.du).bind(b.au).bind(b.signee_le).bind(b.assurance_au).bind(actor)
        .execute(&mut *tx).await.map_err(ecriture)?;
        journal_tx(
            &mut tx,
            etab,
            None,
            "partenaire_convention",
            "Convention partenaire enregistrée",
            serde_json::json!({ "offre_id": offre }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Crée le code de suivi du partenaire (90 jours au plus, jamais au-delà de la convention) et révoque les anciens.
    pub async fn part_acces_creer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        offre: Uuid,
    ) -> Result<AccesPartenaireDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        if !convention_valide_tx(&mut tx, etab, offre, jour).await? {
            return Err(conflit("Une convention signée et en cours est nécessaire."));
        }
        let fin: NaiveDate = sqlx::query_scalar("SELECT au FROM ent_part_convention WHERE etablissement_id = $1 AND offre_id = $2 AND close_le IS NULL")
            .bind(etab).bind(offre).fetch_one(&mut *tx).await.map_err(db)?;
        let expire_le = fin.min(jour + Duration::days(90));
        sqlx::query("UPDATE ent_part_acces SET revoque_le = now() WHERE etablissement_id = $1 AND offre_id = $2 AND revoque_le IS NULL")
            .bind(etab).bind(offre).execute(&mut *tx).await.map_err(ecriture)?;
        let secret = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        sqlx::query("INSERT INTO ent_part_acces (id, etablissement_id, offre_id, empreinte, expire_le, cree_par) VALUES ($1, $2, $3, $4, $5, $6)")
            .bind(Uuid::new_v4()).bind(etab).bind(offre).bind(empreinte(&secret)).bind(expire_le).bind(actor)
            .execute(&mut *tx).await.map_err(ecriture)?;
        journal_tx(
            &mut tx,
            etab,
            None,
            "partenaire_acces",
            "Accès partenaire créé",
            serde_json::json!({ "offre_id": offre }),
            actor,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(AccesPartenaireDto {
            code: format!("{}-{secret}", etab.simple()),
            expire_le,
        })
    }

    pub async fn part_acces_revoquer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        offre: Uuid,
    ) -> Result<(), EntDbError> {
        self.ins_exiger(etab, actor, role, Action::PeriscolaireGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let offre_ici: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_part_offre WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(offre)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !offre_ici {
            return Err(introuvable());
        }
        sqlx::query("UPDATE ent_part_acces SET revoque_le = now() WHERE etablissement_id = $1 AND offre_id = $2 AND revoque_le IS NULL")
            .bind(etab).bind(offre).execute(&mut *tx).await.map_err(ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Lecture sans compte : réponse 404 uniforme pour un code inconnu, expiré, révoqué ou sans convention.
    pub async fn part_suivi_partenaire(
        &self,
        etab: Uuid,
        jeton: &str,
    ) -> Result<SuiviPartenaireDto, EntDbError> {
        let (etab_jeton, secret) = decouper_jeton(jeton.trim()).ok_or_else(introuvable)?;
        if etab_jeton != etab {
            return Err(introuvable());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let acces: Option<(Uuid, NaiveDate)> = sqlx::query_as(
            "SELECT offre_id, expire_le FROM ent_part_acces WHERE etablissement_id = $1 AND empreinte = $2 AND revoque_le IS NULL AND expire_le >= $3",
        )
        .bind(etab).bind(empreinte(secret)).bind(jour).fetch_optional(&mut *tx).await.map_err(db)?;
        let (offre, expire_le) = acces.ok_or_else(introuvable)?;
        if !convention_valide_tx(&mut tx, etab, offre, jour).await? {
            return Err(introuvable());
        }
        let (titre, partenaire, places_max, a_valider, validees): (String, String, Option<i32>, i64, i64) = sqlx::query_as(
            "SELECT o.titre, o.partenaire, o.places_max,
                    (SELECT count(*) FROM ent_part_inscription i WHERE i.etablissement_id = o.etablissement_id AND i.offre_id = o.id AND i.statut = 'soumise'),
                    (SELECT count(*) FROM ent_part_inscription i WHERE i.etablissement_id = o.etablissement_id AND i.offre_id = o.id AND i.statut = 'validee')
               FROM ent_part_offre o WHERE o.etablissement_id = $1 AND o.id = $2",
        )
        .bind(etab).bind(offre).fetch_one(&mut *tx).await.map_err(db)?;
        let dates: Vec<(String, chrono::DateTime<chrono::Utc>, bool, Option<i32>, i64)> = sqlx::query_as(
            "SELECT d.titre, d.debut, d.annule, d.places,
                    (SELECT count(*) FROM ent_part_inscription i WHERE i.etablissement_id = d.etablissement_id AND i.creneau_id = d.id AND i.statut IN ('soumise', 'validee'))
               FROM ent_part_date d WHERE d.etablissement_id = $1 AND d.offre_id = $2 ORDER BY d.debut",
        )
        .bind(etab).bind(offre).fetch_all(&mut *tx).await.map_err(db)?;
        Ok(SuiviPartenaireDto {
            titre,
            partenaire,
            places_max,
            a_valider,
            validees,
            expire_le,
            dates: dates
                .into_iter()
                .map(|(titre, debut, annulee, places, inscrits)| SuiviDateDto {
                    titre,
                    debut,
                    annulee,
                    places,
                    inscrits,
                })
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_etat_d_une_convention() {
        let j = NaiveDate::from_ymd_opt(2026, 3, 1).unwrap();
        let p = |n: i64| Some(j + Duration::days(n));
        assert_eq!(etat_convention(None, None, None, None, j), "absente");
        assert_eq!(etat_convention(p(-400), p(-1), p(-400), None, j), "expiree");
        assert_eq!(etat_convention(p(-1), p(200), None, None, j), "a_signer");
        assert_eq!(
            etat_convention(p(-1), p(200), p(-1), p(-1), j),
            "assurance_expiree"
        );
        assert_eq!(
            etat_convention(p(-1), p(60), p(-1), None, j),
            "expire_bientot"
        );
        assert_eq!(etat_convention(p(-1), p(61), p(-1), p(61), j), "a_jour");
    }
}
