//! Socle 48 (comptabilité), lot CG6b : **dépôt du justificatif d'une ligne de note de frais** (photo du ticket ou PDF).
//!
//! Jusqu'ici une ligne ne pouvait citer qu'un identifiant d'objet déjà existant, sans route pour le créer. Ici : contrôle de forme et
//! antivirus (échec fermé, comme les pièces entrantes), PDF désarmé, JPEG nettoyé (métadonnées, dont la position GPS), stockage dans
//! `ent_objet`, puis l'identifiant est rendu pour la ligne. Un fichier infecté est **refusé** (aucune copie conservée). Droit :
//! `achats.demander` (celui de la note). Les objets non rattachés restent dans le stockage de l'établissement ; la purge est celle du
//! socle 7.

use crate::comptabilite::{entite_id, geste};
use crate::comptabilite_pieces::nom_affiche;
use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_object::upload::{ErreurFichier, TypeFichier, UsageFichier};
use ent_object::ObjectStore;
use ent_types::comptabilite_notes_frais::JustificatifDeposeDto;
use uuid::Uuid;

impl PgEnt {
    /// Dépose un justificatif de note de frais (`achats.demander`).
    pub async fn cg_deposer_justificatif_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        nom: &str,
        octets: Vec<u8>,
        maintenant: DateTime<Utc>,
    ) -> Result<JustificatifDeposeDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::AchatsDemander)
            .await?;
        let v = match self
            .politique_fichiers()
            .valider(UsageFichier::Document, nom, None, &octets)
        {
            Ok(v) => v,
            Err(ErreurFichier::Infecte(_)) => {
                return Err(refus("fichier refusé par le contrôle antivirus"))
            }
            Err(e) => return Err(EntDbError::Fichier(e)),
        };
        let type_fichier = v.type_fichier;
        if !matches!(
            type_fichier,
            TypeFichier::Pdf | TypeFichier::Png | TypeFichier::Jpeg | TypeFichier::Webp
        ) {
            return Err(refus("justificatif : PDF, PNG, JPEG ou WebP seulement"));
        }
        let mime = v.mime;
        let contenu: Vec<u8> = match type_fichier {
            TypeFichier::Pdf => {
                ent_pdf::piece::desarmer_pdf(&octets)
                    .map_err(|e| EntDbError::ConflitDossierDetail(e.to_string()))?
                    .octets
            }
            TypeFichier::Jpeg => {
                ent_pdf::piece::jpeg_nettoye(&octets)
                    .map_err(|e| EntDbError::ConflitDossierDetail(e.to_string()))?
                    .octets
            }
            _ => octets,
        };
        let id = Uuid::new_v4();
        let cle = ObjectStore::key_for(etab, "cg_justificatif", id, type_fichier.extension());
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Le dépôt suppose une entité comptable : sans elle, la note elle-même est impossible.
        entite_id(&mut tx, etab).await?;
        // Objet d'abord, ligne ensuite, dans la même transaction : un échec du stockage ou de l'enregistrement annule tout.
        let info = self.objet_put(&cle, &contenu).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some(mime)).await?;
        let objet_id: Uuid = sqlx::query_scalar(
            "SELECT id FROM ent_objet WHERE etablissement_id = $1 AND cle_objet = $2",
        )
        .bind(etab)
        .bind(&cle)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        geste(
            &mut tx,
            etab,
            actor,
            "note_frais_modifiee",
            Some(objet_id),
            Some("justificatif déposé"),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(JustificatifDeposeDto {
            objet_id,
            nom: nom_affiche(nom),
            mime: mime.to_string(),
            taille_octets: contenu.len() as i64,
        })
    }
}
