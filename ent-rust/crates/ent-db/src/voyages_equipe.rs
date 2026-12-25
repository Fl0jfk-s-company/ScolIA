//! Sorties, côté équipe : fichiers joints au dossier et export du suivi des signatures.
//!
//! Droits : **ajout et retrait** par l'organisateur (porteur) ou `voyages.modifier` ; **lecture** par qui
//! voit le détail du dossier (porteur, encadrants, direction). Le type et la taille sont contrôlés par la
//! politique de dépôt commune (contenu réel, jamais le type annoncé). Aucune URL publique ; un retrait
//! n'efface rien.

use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_object::upload::UsageFichier;
use ent_object::ObjectStore;
use serde::Serialize;
use serde_json::json;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages::{champ_csv, est_terminal};
use crate::voyages_prestataires::ligne_propre;
use crate::voyages_repo::{charger_avec_acces, journaliser, publier, refus, tx, Acces, Fait};

pub const CATEGORIES_PIECE: [&str; 4] = ["programme", "liste", "document", "chauffeur"];
/// Fichiers actifs au plus par dossier.
pub const PIECES_JOINTES_MAX: i64 = 30;

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct PieceJointeVue {
    pub id: Uuid,
    pub categorie: String,
    pub nom: String,
    pub taille: i32,
    pub ajoute_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PiecesJointes {
    pub pieces: Vec<PieceJointeVue>,
    pub peut_gerer: bool,
}

async fn pieces_de(conn: &mut PgConnection, etab: Uuid, sortie: Uuid) -> Result<Vec<PieceJointeVue>, EntDbError> {
    sqlx::query_as(
        "SELECT id, categorie, nom, taille, ajoute_le FROM ent_sortie_piece_jointe
          WHERE etablissement_id = $1 AND sortie_id = $2 AND retire_le IS NULL ORDER BY categorie, ajoute_le, id",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_all(conn)
    .await
    .map_err(db)
}

fn garde_lecture(acces: &Acces) -> Result<(), EntDbError> {
    if acces.detail() {
        Ok(())
    } else {
        Err(introuvable())
    }
}

fn garde_ecriture(acces: &Acces, etat: &str) -> Result<(), EntDbError> {
    if !acces.gere(Action::VoyagesModifier) {
        return Err(if acces.detail() {
            refus(RefusMetier::Interdit, "Seul l'organisateur ou le secrétariat gère les fichiers du dossier.")
        } else {
            introuvable()
        });
    }
    if est_terminal(etat) {
        return Err(refus(RefusMetier::Conflit, "Ce dossier n'est plus modifiable."));
    }
    Ok(())
}

impl PgEnt {
    pub async fn voyage_pieces_jointes(&self, a: &Acteur<'_>, id: Uuid) -> Result<PiecesJointes, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        garde_lecture(&acces)?;
        let pieces = pieces_de(&mut t, a.etablissement_id, id).await?;
        t.commit().await.map_err(db)?;
        Ok(PiecesJointes { pieces, peut_gerer: acces.gere(Action::VoyagesModifier) && !est_terminal(&s.etat) })
    }

    pub async fn voyage_piece_jointe_ajouter(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        categorie: &str,
        nom: &str,
        mime: Option<&str>,
        contenu: &[u8],
    ) -> Result<PiecesJointes, EntDbError> {
        if !CATEGORIES_PIECE.contains(&categorie) {
            return Err(refus(RefusMetier::Invalide, "Catégorie de fichier inconnue."));
        }
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        garde_ecriture(&acces, &s.etat)?;
        let v = self
            .politique_fichiers()
            .valider(UsageFichier::Document, nom, mime, contenu)
            .map_err(|_| refus(RefusMetier::Invalide, "Fichier refusé : type non autorisé, contenu illisible ou taille dépassée."))?;
        let deja: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_sortie_piece_jointe WHERE etablissement_id = $1 AND sortie_id = $2 AND retire_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if deja >= PIECES_JOINTES_MAX {
            return Err(refus(RefusMetier::Conflit, "Ce dossier porte déjà 30 fichiers : retirez-en avant d'en ajouter."));
        }
        let piece = Uuid::new_v4();
        let cle = ObjectStore::key_for(a.etablissement_id, "voyages_pieces", piece, v.extension);
        let info = self.objet_put(&cle, contenu).await?;
        crate::objets::enregistrer_objet(&mut *t, a.etablissement_id, &info, Some(v.mime)).await?;
        let nom_retenu = ligne_propre(&v.nom, 200);
        sqlx::query(
            "INSERT INTO ent_sortie_piece_jointe
                 (id, etablissement_id, sortie_id, categorie, cle_objet, nom, mime, taille, sha256, ajoute_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        )
        .bind(piece)
        .bind(a.etablissement_id)
        .bind(id)
        .bind(categorie)
        .bind(&cle)
        .bind(&nom_retenu)
        .bind(v.mime)
        .bind(contenu.len() as i32)
        .bind(&info.sha256)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journaliser(&mut t, a, id, Fait { champ: Some(categorie), apres: Some(nom_retenu), ..Fait::simple("piece_ajoutee") })
            .await?;
        let ev = publier(&mut t, a, "voyages.piece_ajoutee", id, json!({ "categorie": categorie })).await?;
        let pieces = pieces_de(&mut t, a.etablissement_id, id).await?;
        t.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(PiecesJointes { pieces, peut_gerer: true })
    }

    pub async fn voyage_piece_jointe_retirer(&self, a: &Acteur<'_>, id: Uuid, piece: Uuid) -> Result<PiecesJointes, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        garde_ecriture(&acces, &s.etat)?;
        let nom: Option<String> = sqlx::query_scalar(
            "UPDATE ent_sortie_piece_jointe SET retire_le = now(), retire_par_user_id = $4
              WHERE etablissement_id = $1 AND sortie_id = $2 AND id = $3 AND retire_le IS NULL RETURNING nom",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(piece)
        .bind(a.user_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        let nom = nom.ok_or_else(introuvable)?;
        journaliser(&mut t, a, id, Fait { apres: Some(nom), ..Fait::simple("piece_retiree") }).await?;
        let ev = publier(&mut t, a, "voyages.piece_retiree", id, json!({})).await?;
        let pieces = pieces_de(&mut t, a.etablissement_id, id).await?;
        t.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(PiecesJointes { pieces, peut_gerer: true })
    }

    /// Nom et contenu d'un fichier joint : droit contrôlé, empreinte vérifiée.
    pub async fn voyage_piece_jointe_lire(&self, a: &Acteur<'_>, id: Uuid, piece: Uuid) -> Result<(String, Vec<u8>), EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        garde_lecture(&acces)?;
        let r: Option<(String, String, String)> = sqlx::query_as(
            "SELECT cle_objet, nom, sha256 FROM ent_sortie_piece_jointe
              WHERE etablissement_id = $1 AND sortie_id = $2 AND id = $3 AND retire_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(piece)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        let (cle, nom, sha) = r.ok_or_else(introuvable)?;
        Ok((nom, self.lire_objet_empreinte(a.etablissement_id, &cle, Some(&sha)).await?))
    }

    /// Export CSV du suivi des signatures (« qui manque quoi ») : mêmes droits et mêmes colonnes que la
    /// matrice (le désaccord reste réservé à la direction), formules neutralisées, **export journalisé**.
    pub async fn voyage_suivi_signatures_csv(&self, a: &Acteur<'_>, id: Uuid) -> Result<String, EntDbError> {
        let m = self.voyage_exigences_matrice(a, id).await?;
        let mut out = String::from("\u{feff}Nom;Prénom;Classe;Élève;Incomplet");
        for c in &m.codes {
            out.push_str(&format!(";{}", champ_csv(libelle_exigence(c))));
        }
        out.push_str("\r\n");
        for l in &m.lignes {
            out.push_str(&format!(
                "{};{};{};{};{}",
                champ_csv(&l.nom),
                champ_csv(&l.prenom),
                champ_csv(l.classe.as_deref().unwrap_or("")),
                champ_csv(&l.etat),
                if l.manque { "oui" } else { "non" }
            ));
            for c in &m.codes {
                let etat = l.cellules.iter().find(|x| &x.code == c).map(|x| libelle_etat_exigence(&x.etat)).unwrap_or("");
                out.push_str(&format!(";{}", champ_csv(etat)));
            }
            out.push_str("\r\n");
        }
        let mut t = tx(self, a).await?;
        journaliser(
            &mut t,
            a,
            id,
            Fait { apres: Some(format!("{} ligne(s), suivi des signatures", m.lignes.len())), ..Fait::simple("liste_exportee") },
        )
        .await?;
        let ev = publier(&mut t, a, "voyages.liste_exportee", id, json!({ "lignes": m.lignes.len() })).await?;
        t.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(out)
    }
}

fn libelle_exigence(code: &str) -> &str {
    match code {
        "autorisation_participation" => "Autorisation de participation",
        "autorisation_soins" => "Autorisation de soins",
        "droit_image" => "Droit à l'image",
        "desaccord_titulaire" => "Désaccord",
        _ => code,
    }
}

fn libelle_etat_exigence(etat: &str) -> &str {
    match etat {
        "attendue" => "attendue",
        "remplie" => "reçue",
        "refusee" => "refusée",
        "a_revoir" => "à revoir",
        "derogee" => "dispensée",
        "levee" => "levé",
        "bloquante" => "bloquant",
        _ => etat,
    }
}
