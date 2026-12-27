//! Socle 32, lot ET8 — branchements : joindre un document d'un espace au cahier de textes (ETR-193), à la remise d'un travail
//! (ETR-192) ou à un message (ETR-191). La pièce est une **copie figée** de la version courante : modifier ensuite le document
//! ne change pas ce qui a été joint, et le destinataire n'a pas besoin d'être membre de l'espace.
//!
//! Deux contrôles se cumulent : le droit de lire le document (`acces_element`), puis celui du module qui reçoit la pièce (mêmes
//! règles que pour un envoi depuis l'appareil : formats, taille, antivirus, plafonds).

use chrono::{DateTime, Utc};
use domain_eleve::{AttacherPiece, MsgPieceMeta};
use ent_types::cahier::PieceCahierDto;
use ent_types::cahier_c5::RemiseLueDto;
use uuid::Uuid;

use crate::cahier::{FichierDepot, ParentPiece};
use crate::ref_commun::Acteur;
use crate::cahier_c5::DepotEntree;
use crate::{EntDbError, PgEnt};

/// Ce qu'on peut recopier d'un espace : au-delà, on passe par un lien (les modules qui reçoivent ont des plafonds plus bas).
const TAILLE_MAX_JOINTE: i64 = 25 * 1024 * 1024;

impl PgEnt {
    /// ETR-193 : joint le document au contenu d'une séance ou à un travail (le professeur qui peut les modifier).
    pub async fn espaces_joindre_au_cahier(
        &self,
        a: &Acteur<'_>,
        element_id: Uuid,
        parent: ParentPiece,
        maintenant: DateTime<Utc>,
    ) -> Result<PieceCahierDto, EntDbError> {
        let fichier = self.espaces_fichier_a_joindre(a.etablissement_id, a.user_id, a.role, element_id, TAILLE_MAX_JOINTE, maintenant).await?;
        self.cahier_joindre_piece(a, parent, fichier).await
    }

    /// ETR-192 : ajoute le document au brouillon de remise de l'élève (rien n'est rendu tant qu'il n'a pas déposé).
    pub async fn espaces_joindre_a_la_remise(
        &self,
        a: &Acteur<'_>,
        element_id: Uuid,
        travail_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<RemiseLueDto, EntDbError> {
        let fichier = self.espaces_fichier_a_joindre(a.etablissement_id, a.user_id, a.role, element_id, TAILLE_MAX_JOINTE, maintenant).await?;
        // Le texte et le commentaire déjà saisis sont repris : l'enregistrement du brouillon les remplace.
        let lue = self.cdt_remise_lire(a, travail_id, None).await?;
        let (texte, commentaire) = lue.brouillon.map(|b| (b.texte, b.commentaire)).unwrap_or((None, None));
        self.cdt_brouillon_enregistrer(a, travail_id, DepotEntree { texte, commentaire, fichiers: vec![fichier] }).await
    }

    /// ETR-191 : joint le document à un message déjà écrit (mêmes droits que pour joindre un fichier de l'appareil).
    pub async fn espaces_joindre_au_message(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        element_id: Uuid,
        message_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<MsgPieceMeta, EntDbError> {
        let FichierDepot { nom, mime_type, contenu } =
            self.espaces_fichier_a_joindre(etab, user, role, element_id, TAILLE_MAX_JOINTE, maintenant).await?;
        self.attacher_piece_for_actor(role, AttacherPiece { etablissement_id: etab, message_id, nom, mime_type, contenu, actor_user_id: user }).await
    }
}
