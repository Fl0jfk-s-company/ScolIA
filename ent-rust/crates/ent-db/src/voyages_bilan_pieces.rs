//! Socle 42, lot V11 (hors argent, migration 7419) : pièces du bilan pédagogique (conception §12.6, §21.3).
//!
//! - Le **porteur** (ou `voyages.valider`) joint au bilan, la sortie étant `rentree` (donc avant la clôture), des pièces : PDF ou images,
//!   par le dépôt d'objets commun (type contrôlé sur les octets, jamais d'URL publique). Plafonds : [`PIECES_MAX`] pièces actives par
//!   sortie, [`TAILLE_MAX`] octets chacune.
//! - **Droit à l'image** (comme le journal de voyage) : une image est marquée des élèves visibles, ou déclarée « aucun élève
//!   identifiable » ; elle n'est jointe et montrée que si **chaque** élève marqué a un droit à l'image effectif (`photo_montrable`). Le
//!   droit est revérifié à chaque lecture : un consentement retiré masque la pièce. Un PDF ne se vérifie pas : le porteur déclare qu'il ne
//!   contient aucune donnée d'élève (nom, santé, discipline). Les métadonnées des images (GPS, EXIF) sont retirées.
//! - **Lecture** : porteur et direction (`voyages.valider`) seulement. Une pièce retirée voit son fichier détruit, son marquage effacé.
//! - **Destruction** : par la catégorie de conservation `dossier` (voir `voyages_conservation`). Les traces ne portent ni nom de fichier
//!   ni nom d'élève.

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_object::upload::UsageFichier;
use ent_object::ObjectStore;
use serde::Serialize;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::formulaires::{etats_effectifs, OBJET_DROIT_IMAGE};
use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_journal_repo::photo_montrable;
use crate::voyages_prestataires::ligne_propre;
use crate::voyages_repo::{charger_avec_acces, interdit, journaliser, refus, tx, Acces, Fait};

/// Pièces actives au plus par bilan.
pub const PIECES_MAX: i64 = 12;
/// Taille maximale d'une pièce, en octets (8 Mio).
pub const TAILLE_MAX: usize = 8 * 1024 * 1024;
const ELEVES_PAR_PIECE_MAX: usize = 60;
const TYPES_ADMIS: [&str; 4] = ["application/pdf", "image/png", "image/jpeg", "image/webp"];

#[derive(Debug, Clone)]
pub struct BilanPieceSaisie {
    pub nom: String,
    pub mime: Option<String>,
    pub contenu: Vec<u8>,
    /// Élèves visibles sur une image (`eleve_id` de participants de la sortie).
    pub eleves: Vec<Uuid>,
    /// Image : « aucun élève identifiable » ; PDF : « aucune donnée d'élève » (obligatoire).
    pub aucun_eleve_identifiable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct BilanPieceVue {
    pub id: Uuid,
    pub nom: String,
    pub mime: String,
    pub taille: i32,
    pub depose_le: DateTime<Utc>,
    /// Faux : un élève marqué n'a plus de droit à l'image effectif ; la pièce est masquée (jamais servie).
    pub montrable: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct BilanPieces {
    pub pieces: Vec<BilanPieceVue>,
    /// Le dépôt est ouvert : sortie `rentree`, porteur ou direction.
    pub peut_deposer: bool,
}

#[derive(FromRow)]
struct PieceLigne {
    id: Uuid,
    nom: String,
    mime: String,
    taille: i32,
    aucun_eleve_identifiable: bool,
    depose_le: DateTime<Utc>,
}

fn peut_gerer(acces: &Acces) -> bool {
    acces.porteur || acces.a(Action::VoyagesValider)
}

/// Pièces actives, avec leur état de consentement du moment.
async fn pieces_de(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<Vec<(PieceLigne, bool)>, EntDbError> {
    let lignes: Vec<PieceLigne> = sqlx::query_as(
        "SELECT id, nom, mime, taille, aucun_eleve_identifiable, depose_le FROM ent_sortie_bilan_piece
          WHERE etablissement_id = $1 AND sortie_id = $2 AND retire_le IS NULL ORDER BY depose_le, id LIMIT 100",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let ids: Vec<Uuid> = lignes.iter().map(|l| l.id).collect();
    let marques: Vec<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT piece_id, eleve_id FROM ent_sortie_bilan_piece_eleve WHERE etablissement_id = $1 AND piece_id = ANY($2)",
    )
    .bind(etab)
    .bind(&ids)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let mut par_piece: HashMap<Uuid, Vec<Uuid>> = HashMap::new();
    for (p, e) in &marques {
        par_piece.entry(*p).or_default().push(*e);
    }
    let mut eleves: Vec<Uuid> = marques.iter().map(|m| m.1).collect();
    eleves.sort();
    eleves.dedup();
    let consentis: HashSet<Uuid> =
        etats_effectifs(conn, etab, &eleves, Some(OBJET_DROIT_IMAGE), None)
            .await?
            .into_iter()
            .filter(|(_, e)| *e == "accepte")
            .map(|(id, _)| id)
            .collect();
    Ok(lignes
        .into_iter()
        .map(|l| {
            let m = par_piece.get(&l.id).map(Vec::as_slice).unwrap_or(&[]);
            let ok = if l.mime == "application/pdf" {
                true
            } else {
                photo_montrable(m, l.aucun_eleve_identifiable, &consentis)
            };
            (l, ok)
        })
        .collect())
}

impl PgEnt {
    /// Les pièces du bilan pédagogique (porteur, direction).
    pub async fn voyage_bilan_pieces(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<BilanPieces, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !peut_gerer(&acces) {
            return Err(interdit());
        }
        let pieces = pieces_de(&mut t, a.etablissement_id, id)
            .await?
            .into_iter()
            .map(|(l, ok)| BilanPieceVue {
                id: l.id,
                nom: l.nom,
                mime: l.mime,
                taille: l.taille,
                depose_le: l.depose_le,
                montrable: ok,
            })
            .collect();
        t.commit().await.map_err(db)?;
        Ok(BilanPieces {
            pieces,
            peut_deposer: s.etat == "rentree",
        })
    }

    /// Joint une pièce au bilan pédagogique (sortie `rentree`, avant la clôture).
    pub async fn voyage_bilan_piece_deposer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        saisie: BilanPieceSaisie,
    ) -> Result<BilanPieces, EntDbError> {
        if saisie.contenu.is_empty()
            || saisie.contenu.len() > TAILLE_MAX
            || saisie.eleves.len() > ELEVES_PAR_PIECE_MAX
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Pièce refusée : vide ou trop volumineuse (8 Mio au plus).",
            ));
        }
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !peut_gerer(&acces) {
            return Err(interdit());
        }
        if s.etat != "rentree" {
            return Err(refus(
                RefusMetier::Conflit,
                "Les pièces se joignent au bilan une fois la sortie rentrée et avant sa clôture.",
            ));
        }
        let v = self
            .politique_fichiers()
            .valider(
                UsageFichier::Document,
                &saisie.nom,
                saisie.mime.as_deref(),
                &saisie.contenu,
            )
            .map_err(|_| {
                refus(
                    RefusMetier::Invalide,
                    "Pièce refusée : type non autorisé, contenu illisible ou taille dépassée.",
                )
            })?;
        if !TYPES_ADMIS.contains(&v.mime) {
            return Err(refus(
                RefusMetier::Invalide,
                "Seuls les PDF et les images (PNG, JPEG, WebP) se joignent au bilan.",
            ));
        }
        let image = v.mime != "application/pdf";
        let mut marques = saisie.eleves.clone();
        marques.sort();
        marques.dedup();
        if image {
            if marques.is_empty() && !saisie.aucun_eleve_identifiable {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Marquez les élèves visibles sur l'image, ou déclarez qu'aucun élève n'est identifiable.",
                ));
            }
            if !marques.is_empty() && saisie.aucun_eleve_identifiable {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Une image marquée ne peut pas être déclarée sans élève identifiable.",
                ));
            }
        } else if !marques.is_empty() || !saisie.aucun_eleve_identifiable {
            return Err(refus(
                RefusMetier::Invalide,
                "Un PDF se joint avec la déclaration qu'il ne contient aucune donnée d'élève.",
            ));
        }
        if !marques.is_empty() {
            let ok: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM ent_sortie_participant
                  WHERE etablissement_id = $1 AND sortie_id = $2 AND eleve_id = ANY($3)
                    AND etat NOT IN ('propose', 'liste_attente', 'desiste', 'retire')",
            )
            .bind(a.etablissement_id)
            .bind(id)
            .bind(&marques)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
            if ok as usize != marques.len() {
                return Err(refus(
                    RefusMetier::Invalide,
                    "Un élève marqué ne participe pas à la sortie.",
                ));
            }
            // Le droit à l'image doit être effectif pour chacun, dès le dépôt.
            let consentis: HashSet<Uuid> = etats_effectifs(
                &mut t,
                a.etablissement_id,
                &marques,
                Some(OBJET_DROIT_IMAGE),
                None,
            )
            .await?
            .into_iter()
            .filter(|(_, e)| *e == "accepte")
            .map(|(e, _)| e)
            .collect();
            if !photo_montrable(&marques, false, &consentis) {
                return Err(refus(RefusMetier::Conflit, "Un élève marqué n'a pas de droit à l'image effectif : l'image ne peut pas être jointe."));
            }
        }
        let deja: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_sortie_bilan_piece WHERE etablissement_id = $1 AND sortie_id = $2 AND retire_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if deja >= PIECES_MAX {
            return Err(refus(
                RefusMetier::Conflit,
                "Le bilan porte déjà 12 pièces : retirez-en avant d'en ajouter.",
            ));
        }
        let octets = if image {
            crate::photo_nettoyage::sans_metadonnees(v.mime, &saisie.contenu)
                .map_err(|_| refus(RefusMetier::Invalide, "Image refusée (contenu illisible)."))?
        } else {
            saisie.contenu.clone()
        };
        let piece = Uuid::new_v4();
        let cle = ObjectStore::key_for(a.etablissement_id, "voyages_bilan", piece, v.extension);
        let info = self.objet_put(&cle, &octets).await?;
        crate::objets::enregistrer_objet(&mut *t, a.etablissement_id, &info, Some(v.mime)).await?;
        sqlx::query(
            "INSERT INTO ent_sortie_bilan_piece
                 (id, etablissement_id, sortie_id, cle_objet, nom, mime, taille, sha256, aucun_eleve_identifiable, depose_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        )
        .bind(piece)
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&cle)
        .bind(ligne_propre(&v.nom, 200))
        .bind(v.mime)
        .bind(octets.len() as i32)
        .bind(&info.sha256)
        .bind(saisie.aucun_eleve_identifiable)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        for e in &marques {
            sqlx::query("INSERT INTO ent_sortie_bilan_piece_eleve (id, etablissement_id, piece_id, eleve_id) VALUES ($1,$2,$3,$4)")
                .bind(Uuid::new_v4())
                .bind(a.etablissement_id)
                .bind(piece)
                .bind(e)
                .execute(&mut *t)
                .await
                .map_err(db)?;
        }
        journaliser(&mut t, a, id, Fait::simple("bilan_piece_ajoutee")).await?;
        let pieces = pieces_de(&mut t, a.etablissement_id, id)
            .await?
            .into_iter()
            .map(|(l, ok)| BilanPieceVue {
                id: l.id,
                nom: l.nom,
                mime: l.mime,
                taille: l.taille,
                depose_le: l.depose_le,
                montrable: ok,
            })
            .collect();
        t.commit().await.map_err(db)?;
        Ok(BilanPieces {
            pieces,
            peut_deposer: true,
        })
    }

    /// Retire une pièce du bilan (avant la clôture) : fichier détruit, marquage effacé, la ligne garde qui l'a retirée et quand.
    pub async fn voyage_bilan_piece_retirer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        piece: Uuid,
    ) -> Result<BilanPieces, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !peut_gerer(&acces) {
            return Err(interdit());
        }
        if s.etat != "rentree" {
            return Err(refus(
                RefusMetier::Conflit,
                "Les pièces du bilan ne se retirent qu'avant la clôture de la sortie.",
            ));
        }
        let cle: Option<String> = sqlx::query_scalar(
            "UPDATE ent_sortie_bilan_piece SET retire_le = now(), retire_par_user_id = $4
              WHERE etablissement_id = $1 AND sortie_id = $2 AND id = $3 AND retire_le IS NULL RETURNING cle_objet",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(piece)
        .bind(a.user_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        let cle = cle.ok_or_else(introuvable)?;
        sqlx::query("DELETE FROM ent_sortie_bilan_piece_eleve WHERE etablissement_id = $1 AND piece_id = $2")
            .bind(a.etablissement_id)
            .bind(piece)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        journaliser(&mut t, a, id, Fait::simple("bilan_piece_retiree")).await?;
        let pieces = pieces_de(&mut t, a.etablissement_id, id)
            .await?
            .into_iter()
            .map(|(l, ok)| BilanPieceVue {
                id: l.id,
                nom: l.nom,
                mime: l.mime,
                taille: l.taille,
                depose_le: l.depose_le,
                montrable: ok,
            })
            .collect();
        t.commit().await.map_err(db)?;
        // L'objet n'est dit supprimé qu'une fois le fichier détruit : sinon le passage quotidien (`fichiers_voyages`) le reprend.
        match self.objet_supprimer(&cle).await {
            Ok(_) => {
                let mut t = tx(self, a).await?;
                crate::objets::marquer_objet_supprime(&mut *t, a.etablissement_id, &cle).await?;
                t.commit().await.map_err(db)?;
            }
            Err(e) => {
                tracing::warn!(erreur = ?std::mem::discriminant(&e), "bilan : fichier retiré non détruit du stockage, repris par le passage quotidien")
            }
        }
        Ok(BilanPieces {
            pieces,
            peut_deposer: true,
        })
    }

    /// Lit une pièce du bilan (porteur, direction) : une image dont un élève marqué n'a plus de droit à l'image n'est pas servie.
    pub async fn voyage_bilan_piece_lire(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        piece: Uuid,
    ) -> Result<(String, String, Vec<u8>), EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !peut_gerer(&acces) {
            return Err(interdit());
        }
        let cherchee = pieces_de(&mut t, a.etablissement_id, id)
            .await?
            .into_iter()
            .find(|(l, _)| l.id == piece);
        let Some((l, montrable)) = cherchee else {
            return Err(introuvable());
        };
        if !montrable {
            return Err(refus(
                RefusMetier::Conflit,
                "Un élève marqué n'a plus de droit à l'image effectif : la pièce est masquée.",
            ));
        }
        let (cle, sha): (String, String) =
            sqlx::query_as("SELECT cle_objet, sha256 FROM ent_sortie_bilan_piece WHERE etablissement_id = $1 AND id = $2")
                .bind(a.etablissement_id)
                .bind(piece)
                .fetch_one(&mut *t)
                .await
                .map_err(db)?;
        t.commit().await.map_err(db)?;
        let octets = self
            .lire_objet_empreinte(a.etablissement_id, &cle, Some(&sha))
            .await?;
        Ok((l.nom, l.mime, octets))
    }
}
