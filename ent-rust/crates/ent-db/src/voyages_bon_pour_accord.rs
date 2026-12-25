//! Socle 42 : images de signature et de cachet de l'établissement, et document « Bon pour accord »
//! produit à la signature d'un devis.
//!
//! * **la signature n'appartient qu'à son titulaire** : une personne qui a le droit de signer
//!   (`voyages.autoriser`) dépose, voit et retire la **sienne**, jamais celle d'un autre ; le cachet est
//!   commun et demande le même droit ;
//! * PNG ou JPEG, plafond propre, contenu relu par le moteur PDF au dépôt (jamais d'échec à la
//!   signature), métadonnées retirées ; magasin privé avec empreinte, aucune URL publique ; journal ;
//! * sans image, le document porte la mention en toutes lettres : **rien ne bloque** ;
//! * le PDF du transporteur n'est pas modifié : le bon pour accord est une pièce **à part**, liée à son
//!   empreinte.

use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_events::MetierEvent;
use ent_object::upload::UsageFichier;
use ent_object::ObjectStore;
use ent_pdf::{Document, Image, Meta};
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_budget_repo::{emettre_document, DocumentVue};
use crate::voyages_prestataires_repo::journal_annuaire;
use crate::voyages_repo::{refus, tx, SortieLigne};

/// Une signature ou un cachet n'a pas besoin de plus.
pub const IMAGE_OCTETS_MAX: usize = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NatureImage {
    Signature,
    Cachet,
}

impl NatureImage {
    pub fn depuis_code(c: &str) -> Option<Self> {
        match c {
            "signature" => Some(Self::Signature),
            "cachet" => Some(Self::Cachet),
            _ => None,
        }
    }

    fn code(self) -> &'static str {
        match self {
            Self::Signature => "signature",
            Self::Cachet => "cachet",
        }
    }
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct ImageSignatureVue {
    pub taille: i32,
    pub mime: String,
    pub depose_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImagesSignature {
    /// **Ma** signature.
    pub signature: Option<ImageSignatureVue>,
    pub cachet: Option<ImageSignatureVue>,
}

async fn image_active(
    conn: &mut PgConnection,
    etab: Uuid,
    nature: NatureImage,
    user: Uuid,
) -> Result<Option<(Uuid, String, String, String)>, EntDbError> {
    let titulaire = (nature == NatureImage::Signature).then_some(user);
    sqlx::query_as(
        "SELECT id, cle_objet, sha256, mime FROM ent_sortie_image_signature
          WHERE etablissement_id = $1 AND nature = $2 AND user_id IS NOT DISTINCT FROM $3 AND retiree_le IS NULL",
    )
    .bind(etab)
    .bind(nature.code())
    .bind(titulaire)
    .fetch_optional(conn)
    .await
    .map_err(db)
}

async fn retirer(conn: &mut PgConnection, etab: Uuid, id: Uuid) -> Result<(), EntDbError> {
    sqlx::query("UPDATE ent_sortie_image_signature SET retiree_le = now() WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .execute(conn)
        .await
        .map_err(db)?;
    Ok(())
}

impl PgEnt {
    pub async fn sorties_images_signature(
        &self,
        a: &Acteur<'_>,
    ) -> Result<ImagesSignature, EntDbError> {
        self.voyages_exiger(a, Action::VoyagesAutoriser).await?;
        let mut t = tx(self, a).await?;
        let mut lues = Vec::new();
        for n in [NatureImage::Signature, NatureImage::Cachet] {
            let v = match image_active(&mut t, a.etablissement_id, n, a.user_id).await? {
                None => None,
                Some((id, ..)) => sqlx::query_as::<_, ImageSignatureVue>(
                    "SELECT taille, mime, depose_le FROM ent_sortie_image_signature
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(a.etablissement_id)
                .bind(id)
                .fetch_optional(&mut *t)
                .await
                .map_err(db)?,
            };
            lues.push(v);
        }
        t.commit().await.map_err(db)?;
        let cachet = lues.pop().flatten();
        let signature = lues.pop().flatten();
        Ok(ImagesSignature { signature, cachet })
    }

    /// Dépose (ou remplace) ma signature, ou le cachet de l'établissement.
    pub async fn sorties_image_signature_deposer(
        &self,
        a: &Acteur<'_>,
        nature: NatureImage,
        nom: &str,
        octets: &[u8],
    ) -> Result<ImagesSignature, EntDbError> {
        self.voyages_exiger(a, Action::VoyagesAutoriser).await?;
        if octets.len() > IMAGE_OCTETS_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "Image trop lourde : 1 Mo au plus.",
            ));
        }
        let v = self
            .politique_fichiers()
            .valider(UsageFichier::Photo, nom, None, octets)
            .map_err(EntDbError::Fichier)?;
        if !matches!(v.mime, "image/png" | "image/jpeg") {
            return Err(refus(
                RefusMetier::Invalide,
                "Déposez une image PNG ou JPEG.",
            ));
        }
        // Relecture par le moteur PDF (dimensions, format pris en charge) avant d'accepter.
        Image::lire(octets).map_err(|e| {
            refus(
                RefusMetier::Invalide,
                match e {
                    ent_pdf::PdfErreur::Image(m) => m,
                    _ => "Image illisible : PNG ou JPEG attendu.",
                },
            )
        })?;
        let propre = crate::photo_nettoyage::sans_metadonnees(v.mime, octets).map_err(|_| {
            refus(
                RefusMetier::Invalide,
                "Image illisible : PNG ou JPEG attendu.",
            )
        })?;
        let id = Uuid::new_v4();
        let cle = ObjectStore::key_for(a.etablissement_id, "voyages", id, v.extension);
        let mut t = tx(self, a).await?;
        let info = self.objet_put(&cle, &propre).await?;
        crate::objets::enregistrer_objet(&mut *t, a.etablissement_id, &info, Some(v.mime)).await?;
        if let Some((ancienne, ..)) =
            image_active(&mut t, a.etablissement_id, nature, a.user_id).await?
        {
            retirer(&mut t, a.etablissement_id, ancienne).await?;
        }
        sqlx::query(
            "INSERT INTO ent_sortie_image_signature
                 (id, etablissement_id, nature, user_id, cle_objet, mime, taille, sha256, depose_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(nature.code())
        .bind((nature == NatureImage::Signature).then_some(a.user_id))
        .bind(&cle)
        .bind(v.mime)
        .bind(propre.len() as i32)
        .bind(&info.sha256)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journal_annuaire(
            &mut t,
            a,
            "image_signature_deposee",
            &format!(
                "Image déposée pour les bons pour accord : {}",
                nature.code()
            ),
        )
        .await?;
        t.commit().await.map_err(db)?;
        self.sorties_images_signature(a).await
    }

    pub async fn sorties_image_signature_retirer(
        &self,
        a: &Acteur<'_>,
        nature: NatureImage,
    ) -> Result<ImagesSignature, EntDbError> {
        self.voyages_exiger(a, Action::VoyagesAutoriser).await?;
        let mut t = tx(self, a).await?;
        let (id, ..) = image_active(&mut t, a.etablissement_id, nature, a.user_id)
            .await?
            .ok_or_else(introuvable)?;
        retirer(&mut t, a.etablissement_id, id).await?;
        journal_annuaire(
            &mut t,
            a,
            "image_signature_retiree",
            &format!("Image retirée des bons pour accord : {}", nature.code()),
        )
        .await?;
        t.commit().await.map_err(db)?;
        self.sorties_images_signature(a).await
    }

    /// Relit ma signature ou le cachet (aperçu) : (type, octets), empreinte vérifiée.
    pub async fn sorties_image_signature_lire(
        &self,
        a: &Acteur<'_>,
        nature: NatureImage,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        self.voyages_exiger(a, Action::VoyagesAutoriser).await?;
        let mut t = tx(self, a).await?;
        let r = image_active(&mut t, a.etablissement_id, nature, a.user_id).await?;
        t.commit().await.map_err(db)?;
        let (_, cle, sha, mime) = r.ok_or_else(introuvable)?;
        let o = self
            .lire_objet_empreinte(a.etablissement_id, &cle, Some(&sha))
            .await?;
        Ok((mime, o))
    }
}

/// Faits du bon pour accord, tous lus en base par la signature.
pub(crate) struct FaitsAccord {
    pub(crate) etablissement: String,
    pub(crate) reference_courrier: String,
    pub(crate) prestataire: String,
    pub(crate) sortie_titre: String,
    pub(crate) destination: String,
    pub(crate) debut: String,
    pub(crate) fin: String,
    pub(crate) montant_centimes: i64,
    pub(crate) empreinte_devis: String,
    pub(crate) intention: String,
    pub(crate) signataire: String,
    pub(crate) signe_le: String,
}

fn composer(f: &FaitsAccord, signature: Option<&Image>, cachet: Option<&Image>) -> Vec<u8> {
    let mut d = Document::new(Meta {
        titre: "Bon pour accord".into(),
        auteur: "ScolIA".into(),
        creation: None,
    })
    .avec_pied(&format!(
        "ScolIA — bon pour accord — {}",
        f.reference_courrier
    ));
    d.titre("Bon pour accord");
    d.paragraphe(&format!(
        "{} — référence {}",
        f.etablissement, f.reference_courrier
    ));
    d.espace(8.0);
    let euros = format!(
        "{},{:02} € TTC",
        f.montant_centimes / 100,
        f.montant_centimes % 100
    );
    for (libelle, valeur, gras) in [
        ("Prestataire", f.prestataire.as_str(), true),
        ("Sortie", f.sortie_titre.as_str(), false),
        ("Destination", f.destination.as_str(), false),
        ("Du", f.debut.as_str(), false),
        ("Au", f.fin.as_str(), false),
        ("Montant accepté", euros.as_str(), true),
    ] {
        d.ligne_droite(libelle, valeur, gras);
    }
    d.espace(8.0);
    d.paragraphe(&f.intention);
    d.paragraphe(&format!(
        "Empreinte SHA-256 du devis accepté : {}",
        f.empreinte_devis
    ));
    d.espace(8.0);
    d.ligne_droite("Signataire", &f.signataire, true);
    d.ligne_droite("Signé le", &f.signe_le, false);
    d.espace(12.0);
    let mut images: Vec<(&str, &Image)> = Vec::new();
    match signature {
        Some(i) => images.push(("Signature", i)),
        None => d.paragraphe(&format!(
            "Signé électroniquement par {} (aucune image de signature déposée).",
            f.signataire
        )),
    }
    match cachet {
        Some(i) => images.push(("Cachet de l'établissement", i)),
        None => d.paragraphe(&format!(
            "Cachet : {} (aucune image de cachet déposée).",
            f.etablissement
        )),
    }
    if !images.is_empty() {
        d.images_legendees(&images, (200.0, 110.0));
    }
    d.octets()
}

/// Image en cours pour le signataire ; illisible ou absente : mention texte, la signature n'échoue pas.
async fn image_pour_accord(
    e: &PgEnt,
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    nature: NatureImage,
) -> Result<Option<Image>, EntDbError> {
    let Some((_, cle, sha, _)) = image_active(conn, a.etablissement_id, nature, a.user_id).await?
    else {
        return Ok(None);
    };
    let lue = e
        .lire_objet_empreinte(a.etablissement_id, &cle, Some(&sha))
        .await
        .ok()
        .and_then(|o| Image::lire(&o).ok());
    if lue.is_none() {
        tracing::warn!(
            nature = nature.code(),
            "voyages : image de bon pour accord illisible"
        );
    }
    Ok(lue)
}

/// Rend le bon pour accord et le conserve avec la sortie, dans la transaction de la signature.
pub(crate) async fn emettre_bon_pour_accord(
    e: &PgEnt,
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    so: &SortieLigne,
    faits: &FaitsAccord,
) -> Result<(DocumentVue, MetierEvent), EntDbError> {
    let signature = image_pour_accord(e, conn, a, NatureImage::Signature).await?;
    let cachet = image_pour_accord(e, conn, a, NatureImage::Cachet).await?;
    let pdf = composer(faits, signature.as_ref(), cachet.as_ref());
    emettre_document(
        e,
        conn,
        a,
        so,
        "bon_pour_accord",
        None,
        &format!("bon-pour-accord-{}.pdf", so.reference),
        &pdf,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use ent_pdf::releve::{texte, verifier_structure};

    #[test]
    fn sans_image_la_mention_est_ecrite() {
        let f = FaitsAccord {
            etablissement: "Lycée Saint-Exupéry".into(),
            reference_courrier: "SOR-1-AB".into(),
            prestataire: "Cars Dupont".into(),
            sortie_titre: "Musée".into(),
            destination: "Lyon".into(),
            debut: "01/06/2027 à 08:00".into(),
            fin: "01/06/2027 à 18:00".into(),
            montant_centimes: 123_456,
            empreinte_devis: "a".repeat(64),
            intention: "J'accepte le devis.".into(),
            signataire: "Anne Martin".into(),
            signe_le: "02/05/2027".into(),
        };
        let pdf = composer(&f, None, None);
        verifier_structure(&pdf);
        let t = texte(&pdf);
        for attendu in [
            "Bon pour accord",
            "Cars Dupont",
            "1234,56 € TTC",
            "Anne Martin",
            "aucune image de signature",
            "aucune image de cachet",
        ] {
            assert!(t.contains(attendu), "{attendu} : {t}");
        }
        assert_eq!(pdf, composer(&f, None, None), "rendu déterministe");
    }
}
