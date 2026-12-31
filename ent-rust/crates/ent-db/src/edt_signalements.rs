//! Socle 10, EDT-157 : voir son emploi du temps à venir pendant l'annonce aux personnels et signaler une
//! erreur avant la diffusion aux familles.

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_types::edt_t5::{AnnonceEdtDto, LigneAnnonceDto, SignalementEdtDto};
use uuid::Uuid;

use crate::ref_commun::{conflit, db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const SELECT_SIGNALEMENT: &str =
    "SELECT s.id, s.version_id, coalesce(nullif(btrim(u.display_name), ''), '') AS auteur,
        s.texte, s.cree_le, s.traite_le, s.reponse
   FROM ent_edt_signalement s LEFT JOIN ent_user u ON u.id = s.auteur_id
  WHERE s.etablissement_id = $1";

type LigneSignalement = (
    Uuid,
    Uuid,
    String,
    String,
    DateTime<Utc>,
    Option<DateTime<Utc>>,
    Option<String>,
);

fn signalement(l: LigneSignalement) -> SignalementEdtDto {
    SignalementEdtDto {
        id: l.0,
        version_id: l.1,
        auteur: l.2,
        texte: l.3,
        cree_le: l.4,
        traite_le: l.5,
        reponse: l.6,
    }
}

fn exiger_personnel(a: &Acteur<'_>) -> Result<(), EntDbError> {
    if Role::parse(a.role).is_some_and(|r| r.is_staff()) {
        Ok(())
    } else {
        Err(EntDbError::Forbidden)
    }
}

impl PgEnt {
    /// Versions annoncées et pas encore diffusées, avec ses propres cours et ses propres signalements.
    pub async fn edt_annonces_pour_moi(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<AnnonceEdtDto>, EntDbError> {
        exiger_personnel(a)?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let versions: Vec<(Uuid, String, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT id, libelle, valable_du FROM ent_edt_version
              WHERE etablissement_id = $1 AND etat = 'brouillon' AND annoncee_le IS NOT NULL
              ORDER BY valable_du NULLS LAST, cree_le",
        )
        .bind(e)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut annonces = Vec::with_capacity(versions.len());
        for (version_id, libelle, effet) in versions {
            let lignes: Vec<(i16, Option<String>, Option<i16>, String, String, String, Option<String>)> =
                sqlx::query_as(
                    "SELECT p.jour_semaine, p.creneau_debut_code, p.duree_creneaux, p.semaine_type, c.libelle,
                            coalesce(cl.code, g.code, ''),
                            (SELECT string_agg(sa.libelle, ', ' ORDER BY l.principal DESC, sa.libelle)
                               FROM ent_edt_placement_lieu l
                               JOIN ent_salle sa ON sa.id = l.lieu_id AND sa.etablissement_id = l.etablissement_id
                              WHERE l.etablissement_id = p.etablissement_id AND l.placement_id = p.id)
                       FROM ent_edt_placement p
                       JOIN ent_cours c ON c.id = p.cours_id AND c.etablissement_id = p.etablissement_id
                       LEFT JOIN ent_classe cl ON cl.id = c.classe_id AND cl.etablissement_id = c.etablissement_id
                       LEFT JOIN ent_groupe g ON g.id = c.groupe_id AND g.etablissement_id = c.etablissement_id
                      WHERE p.etablissement_id = $1 AND p.version_id = $2
                        AND EXISTS (SELECT 1 FROM ent_service_enseignement s
                                     WHERE s.etablissement_id = p.etablissement_id AND s.cours_id = p.cours_id
                                       AND s.etat = 'ouvert' AND s.prof_user_id = $3)
                      ORDER BY p.jour_semaine, p.creneau_debut_code NULLS LAST, c.libelle",
                )
                .bind(e)
                .bind(version_id)
                .bind(a.user_id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
            let miens: Vec<LigneSignalement> = sqlx::query_as(&format!(
                "{SELECT_SIGNALEMENT} AND s.version_id = $2 AND s.auteur_id = $3 ORDER BY s.cree_le"
            ))
            .bind(e)
            .bind(version_id)
            .bind(a.user_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            annonces.push(AnnonceEdtDto {
                version_id,
                libelle,
                effet,
                lignes: lignes
                    .into_iter()
                    .map(|l| LigneAnnonceDto {
                        jour_semaine: l.0,
                        creneau_debut_code: l.1,
                        duree_creneaux: l.2,
                        semaine_type: l.3,
                        cours: l.4,
                        public: l.5,
                        salles: l.6,
                    })
                    .collect(),
                signalements: miens.into_iter().map(signalement).collect(),
            });
        }
        Ok(annonces)
    }

    /// Signale une erreur sur une version annoncée.
    pub async fn edt_signaler(
        &self,
        a: &Acteur<'_>,
        version_id: Uuid,
        texte: &str,
    ) -> Result<Uuid, EntDbError> {
        exiger_personnel(a)?;
        let texte = texte.trim();
        if texte.is_empty() || texte.chars().count() > 1000 {
            return Err(invalide());
        }
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let annoncee: bool = sqlx::query_scalar(
            "SELECT etat = 'brouillon' AND annoncee_le IS NOT NULL FROM ent_edt_version
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(version_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        if !annoncee {
            return Err(conflit());
        }
        let ouverts: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_edt_signalement
              WHERE etablissement_id = $1 AND version_id = $2 AND auteur_id = $3 AND traite_le IS NULL",
        )
        .bind(e)
        .bind(version_id)
        .bind(a.user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ouverts >= 20 {
            return Err(conflit());
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_edt_signalement (id, etablissement_id, version_id, auteur_id, texte)
             VALUES ($1,$2,$3,$4,$5)",
        )
        .bind(id)
        .bind(e)
        .bind(version_id)
        .bind(a.user_id)
        .bind(texte)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Tous les signalements d'une version, les non traités d'abord.
    pub async fn edt_signalements(
        &self,
        a: &Acteur<'_>,
        version_id: Uuid,
    ) -> Result<Vec<SignalementEdtDto>, EntDbError> {
        self.exiger_edt(a, Action::EdtPublicationLire).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let l: Vec<LigneSignalement> = sqlx::query_as(&format!(
            "{SELECT_SIGNALEMENT} AND s.version_id = $2 ORDER BY s.traite_le IS NOT NULL, s.cree_le"
        ))
        .bind(e)
        .bind(version_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.into_iter().map(signalement).collect())
    }

    /// Marque un signalement traité, avec une réponse facultative lue par son auteur.
    pub async fn edt_signalement_traiter(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        reponse: Option<&str>,
    ) -> Result<(), EntDbError> {
        self.exiger_edt(a, Action::EdtPublier).await?;
        let reponse = reponse.map(str::trim).filter(|r| !r.is_empty());
        if reponse.is_some_and(|r| r.chars().count() > 1000) {
            return Err(invalide());
        }
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await?;
        let n = sqlx::query(
            "UPDATE ent_edt_signalement SET traite_le = now(), traite_par = $3, reponse = $4
              WHERE etablissement_id = $1 AND id = $2 AND traite_le IS NULL",
        )
        .bind(e)
        .bind(id)
        .bind(a.user_id)
        .bind(reponse)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if n.rows_affected() == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
