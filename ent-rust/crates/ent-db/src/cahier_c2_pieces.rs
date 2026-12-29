//! Socle 20, L31 ET8 : pièces jointes d'un travail du cahier (porteur `travail` de `ent_cdt_piece_jointe`).
//! Le professeur du cours les dépose et les retire ; l'élève du public du travail et ses responsables les ouvrent par un
//! lien court, une fois le travail publié et visible. Aucune clé de stockage ne sort du serveur.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use ent_auth::{Action, Role};
use ent_object::presign::{Disposition, LinkSpec, PresignError};
use ent_types::cahier::PieceCahierDto;
use ent_types::cahier_c2::TravailC2Dto;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::cahier::FichierDepot;
use crate::cahier_c2::conflit;
use crate::cahier_c5::{charger_travail, eleve_dans_public, TravailC5};
use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, LienFichier, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_object::upload::UsageFichier;

/// Pièces au plus par travail.
const MAX_PIECES_TRAVAIL: i64 = 10;

#[derive(FromRow)]
struct LignePiece {
    porteur_id: Uuid,
    id: Uuid,
    nom: String,
    mime: Option<String>,
    taille: i64,
    cree_le: DateTime<Utc>,
}

impl From<LignePiece> for PieceCahierDto {
    fn from(l: LignePiece) -> Self {
        Self {
            id: l.id,
            genre: "ressource".into(),
            nom: l.nom,
            mime_type: l.mime.unwrap_or_else(|| "application/octet-stream".into()),
            taille_octets: l.taille,
            created_at: l.cree_le,
        }
    }
}

/// Pièces actives de travaux du cahier, désignés par leur identifiant C2 **ou** celui de leur projection
/// (`ancien_id`) : la clé rendue est celle demandée.
pub(crate) async fn pieces_des_travaux(
    tx: &mut PgConnection,
    etab: Uuid,
    ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<PieceCahierDto>>, EntDbError> {
    let lignes: Vec<LignePiece> = sqlx::query_as(
        "SELECT CASE WHEN t.ancien_id = ANY($2) THEN t.ancien_id ELSE t.id END AS porteur_id,
                p.id, p.nom, o.mime, o.taille, p.cree_le
           FROM ent_cdt_piece_jointe p
           JOIN ent_cdt_travail t ON t.etablissement_id = p.etablissement_id AND t.id = p.porteur_id
           JOIN ent_objet o ON o.etablissement_id = p.etablissement_id AND o.id = p.objet_id
          WHERE p.etablissement_id = $1 AND p.porteur = 'travail' AND p.retiree_le IS NULL
            AND (t.id = ANY($2) OR t.ancien_id = ANY($2))
          ORDER BY p.ordre, p.cree_le, p.id",
    )
    .bind(etab)
    .bind(ids)
    .fetch_all(&mut *tx)
    .await
    .map_err(db)?;
    let mut sortie: HashMap<Uuid, Vec<PieceCahierDto>> = HashMap::new();
    for l in lignes {
        sortie.entry(l.porteur_id).or_default().push(l.into());
    }
    Ok(sortie)
}

impl PgEnt {
    /// Joint un fichier à un travail du cahier.
    pub async fn cdt_travail_piece_ajouter(
        &self,
        a: &Acteur<'_>,
        travail_id: Uuid,
        fichier: FichierDepot,
    ) -> Result<TravailC2Dto, EntDbError> {
        let etab = a.etablissement_id;
        let t = charger_travail(
            &mut *TenantTx::begin(self.pool(), etab).await?,
            etab,
            travail_id,
        )
        .await?;
        self.cdt_exiger_saisie(a, t.cours_id, None).await?;
        if t.etat == "retire" {
            return Err(conflit("ce travail est retiré : on n'y joint plus rien"));
        }
        let valide = self
            .politique_fichiers()
            .valider(
                UsageFichier::PieceCahier,
                &fichier.nom,
                Some(&fichier.mime_type),
                &fichier.contenu,
            )
            .map_err(EntDbError::Fichier)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        self.cdt_exiger_cours_ouvert_tx(&mut tx, etab, t.cours_id)
            .await?;
        // Le travail est verrouillé : le plafond tient même à deux dépôts simultanés.
        sqlx::query(
            "SELECT id FROM ent_cdt_travail WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(travail_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_cdt_piece_jointe
              WHERE etablissement_id = $1 AND porteur = 'travail' AND porteur_id = $2 AND retiree_le IS NULL",
        )
        .bind(etab)
        .bind(travail_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n >= MAX_PIECES_TRAVAIL {
            return Err(conflit("dix pièces jointes au plus par travail"));
        }
        let cle =
            ent_object::ObjectStore::key_for(etab, "cahier", Uuid::new_v4(), valide.extension);
        let info = self.objet_put(&cle, &fichier.contenu).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some(valide.mime)).await?;
        sqlx::query(
            "INSERT INTO ent_cdt_piece_jointe (id, etablissement_id, objet_id, porteur, porteur_id, nom, ordre)
             SELECT $1, $2, o.id, 'travail', $3, $4, $5 FROM ent_objet o
              WHERE o.etablissement_id = $2 AND o.cle_objet = $6",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(travail_id)
        .bind(&valide.nom)
        .bind(i16::try_from(n).unwrap_or(i16::MAX))
        .bind(&cle)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.cdt_travail_lire(a, travail_id).await
    }

    /// Retire une pièce (retrait logique : elle n'est plus servie).
    pub async fn cdt_travail_piece_retirer(
        &self,
        a: &Acteur<'_>,
        travail_id: Uuid,
        piece_id: Uuid,
    ) -> Result<TravailC2Dto, EntDbError> {
        let etab = a.etablissement_id;
        let t = charger_travail(
            &mut *TenantTx::begin(self.pool(), etab).await?,
            etab,
            travail_id,
        )
        .await?;
        self.cdt_exiger_saisie(a, t.cours_id, None).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        self.cdt_exiger_cours_ouvert_tx(&mut tx, etab, t.cours_id)
            .await?;
        let n = sqlx::query(
            "UPDATE ent_cdt_piece_jointe SET retiree_le = now(), retiree_par_user_id = $4
              WHERE etablissement_id = $1 AND id = $2 AND porteur = 'travail' AND porteur_id = $3 AND retiree_le IS NULL",
        )
        .bind(etab)
        .bind(piece_id)
        .bind(travail_id)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        self.cdt_travail_lire(a, travail_id).await
    }

    /// Lien court vers une pièce de travail du cahier.
    pub(crate) async fn cdt_travail_piece_lien(
        &self,
        a: &Acteur<'_>,
        piece_id: Uuid,
    ) -> Result<LienFichier, EntDbError> {
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (travail_id, cle, mime, nom): (Uuid, String, Option<String>, String) = sqlx::query_as(
            "SELECT p.porteur_id, o.cle_objet, o.mime, p.nom FROM ent_cdt_piece_jointe p
               JOIN ent_objet o ON o.etablissement_id = p.etablissement_id AND o.id = p.objet_id
              WHERE p.etablissement_id = $1 AND p.id = $2 AND p.porteur = 'travail' AND p.retiree_le IS NULL",
        )
        .bind(etab)
        .bind(piece_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let t = charger_travail(&mut tx, etab, travail_id).await?;
        drop(tx);
        self.cdt_piece_travail_autorisee(a, &t).await?;
        let lien = self
            .presigner()
            .issue(
                &LinkSpec {
                    key: cle.clone(),
                    user_id: a.user_id,
                    etablissement_id: etab,
                    disposition: Disposition::Attachment,
                    filename: nom,
                    mime: mime.unwrap_or_else(|| "application/octet-stream".into()),
                },
                ent_object::presign::now_unix(),
            )
            .map_err(|e| match e {
                PresignError::Disabled => EntDbError::LiensIndisponibles,
                _ => EntDbError::FichierAbsent,
            })?;
        if !self.objet_existe(&cle).await? {
            return Err(EntDbError::FichierAbsent);
        }
        Ok(LienFichier {
            url: lien.url,
            expires_at: lien.expires_at,
        })
    }

    /// Élève ou responsable : travail publié, visible, et l'un de ses élèves est dans le public. Personnel : écriture
    /// dans le cours ou lecture du cahier de la classe.
    async fn cdt_piece_travail_autorisee(
        &self,
        a: &Acteur<'_>,
        t: &TravailC5,
    ) -> Result<(), EntDbError> {
        let etab = a.etablissement_id;
        let eleves: Option<Vec<Uuid>> = match self.eleve_du_compte(a).await? {
            Some(e) => Some(vec![e]),
            None if Role::parse(a.role) == Some(Role::Parent) => {
                let lies: Vec<Uuid> = sqlx::query_scalar(
                    "SELECT eleve_id FROM ent_eleve_lien_rubrique
                      WHERE rubrique = 'cahier' AND etablissement_id = $1 AND user_id = $2",
                )
                .bind(etab)
                .bind(a.user_id)
                .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
                .await
                .map_err(db)?;
                let mut autorises = Vec::new();
                for e in lies {
                    if self.parent_lie(a, e).await? {
                        autorises.push(e);
                    }
                }
                Some(autorises)
            }
            None => None,
        };
        let Some(eleves) = eleves else {
            if self.cdt_exiger_saisie(a, t.cours_id, None).await.is_ok() {
                return Ok(());
            }
            let cours = self.cdt_cours(etab, t.cours_id).await?;
            let cible = crate::cahier::Cible {
                classe_id: cours.classe_id,
                groupe_id: cours.groupe_id,
            };
            return if self.cahier_peut(a, Action::CahierLire, cible).await? {
                Ok(())
            } else {
                Err(EntDbError::Forbidden)
            };
        };
        if t.etat != "publie" || !t.visible_a.is_some_and(|v| v <= Utc::now()) {
            return Err(introuvable());
        }
        let jour = self.jour_etab(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        for e in eleves {
            if eleve_dans_public(&mut tx, etab, t, e, jour).await? {
                return Ok(());
            }
        }
        Err(EntDbError::Forbidden)
    }
}
