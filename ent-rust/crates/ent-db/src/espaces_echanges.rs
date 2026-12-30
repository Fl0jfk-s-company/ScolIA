//! Travailler ensemble sans messagerie privée (socle 32 ET6, `32_BUREAUTIQUE.md` §9) : commentaires sous un document
//! (nominatifs, un seul niveau de réponse), masquage par l'animateur, élève mis en lecture seule, signalements traités par
//! les animateurs et la vie scolaire, alerte sur liste de mots (elle prévient, elle ne masque jamais). Rien n'est
//! supprimé pendant la vie de l'espace : ce qui est masqué ou retiré reste lisible des animateurs (preuve).

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::espaces::espace_avec_eleves;
use crate::espaces_contenu::{acces_dossier, acces_element, Acces};
use crate::espaces_service::{
    avertir_sur, conflit, exiger_membre, exiger_personnel, interdit, introuvable, invalide, jour_a,
    journaliser, ligne_espace, publier_evenement, role_dans_espace, EspaceLigne, Moi,
};
use crate::notifications::db;
use crate::service::{EntDbError, PgEnt};

/// Motifs d'un signalement ou d'un masquage (codes fermés).
pub const MOTIFS_MODERATION: &[&str] = &["blessant", "donnees_personnelles", "illicite", "autre"];

/// Liste de mots d'alerte tant que l'établissement n'a pas écrit la sienne.
pub const MOTS_ALERTE_DEFAUT: &str = "suicide\nsuicider\nte tuer\nje vais te frapper\nconnard\nconnasse\nsalope\npute\nenculé\nbâtard\nfdp\nntm";

/// Commentaires par document : au-delà, la discussion est ailleurs.
const COMMENTAIRES_MAX: i64 = 500;

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauCommentaire {
    pub texte: String,
    #[serde(default)]
    pub parent_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Commentaire {
    pub id: Uuid,
    pub parent_id: Option<Uuid>,
    pub auteur_nom: String,
    /// `None` : masqué ou retiré, et je ne suis ni animateur ni (pour un masquage) son auteur.
    pub texte: Option<String>,
    pub etat: String,
    pub cree_le: DateTime<Utc>,
    pub a_moi: bool,
    /// Vrai seulement pour les animateurs : un mot de la liste d'alerte y figure.
    pub alerte: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct FilCommentaires {
    pub ouverts: bool,
    pub peut_commenter: bool,
    pub peut_moderer: bool,
    pub commentaires: Vec<Commentaire>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouveauSignalement {
    /// `element` ou `commentaire`.
    pub cible_type: String,
    pub cible_id: Uuid,
    pub motif: String,
    #[serde(default)]
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Signalement {
    pub id: Uuid,
    pub espace_libelle: String,
    pub element_id: Uuid,
    pub element_nom: String,
    pub cible_type: String,
    /// Le commentaire signalé, s'il s'agit d'un commentaire.
    pub extrait: Option<String>,
    pub contenu_auteur_nom: String,
    pub signale_par_nom: String,
    pub motif: String,
    pub detail: Option<String>,
    pub etat: String,
    pub cree_le: DateTime<Utc>,
    /// Vrai si une décision m'est encore demandée.
    pub a_traiter: bool,
    /// Je suis l'auteur du contenu signalé : je ne peux pas classer, et le nom de qui a signalé m'est caché.
    pub me_concerne: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ResultatRecherche {
    pub id: Uuid,
    pub dossier: bool,
    pub espace_id: Uuid,
    pub espace_libelle: String,
    /// Le dossier qui le contient (aucun : à la racine de l'espace).
    pub dossier_parent_id: Option<Uuid>,
    pub nom: String,
    pub modifie_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct ReglageModeration {
    pub mots_alerte: String,
    pub par_defaut: bool,
    pub peut_regler: bool,
}

fn minuscules_sans_accents(t: &str) -> String {
    t.to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect()
}

/// Un des mots (ou expressions, une par ligne) figure-t-il dans le texte, en mots entiers ?
pub fn contient_mot_alerte(texte: &str, mots: &str) -> bool {
    let normal = |s: &str| {
        format!(
            " {} ",
            minuscules_sans_accents(s)
                .split_whitespace()
                .collect::<Vec<_>>()
                .join(" ")
        )
    };
    let t = normal(texte);
    mots.lines()
        .map(normal)
        .filter(|m| m.trim().len() > 1)
        .any(|m| t.contains(&m))
}

fn exiger_motif(motif: &str) -> Result<(), EntDbError> {
    if MOTIFS_MODERATION.contains(&motif) {
        Ok(())
    } else {
        Err(invalide("Motif inconnu."))
    }
}

/// La vie scolaire et la direction traitent les signalements de tous les espaces où il y a des élèves, et ceux qu'on leur
/// transmet, sans être membres de l'espace.
fn est_vie_scolaire(role: &str) -> bool {
    matches!(Role::parse(role), Some(Role::Cpe | Role::Direction))
}

/// Un élève mis en lecture seule ne commente pas non plus.
async fn est_gele(
    conn: &mut PgConnection,
    etab: Uuid,
    espace: Uuid,
    personne: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_espace_gel WHERE etablissement_id = $1 AND espace_id = $2 AND personne_id = $3)",
    )
    .bind(etab)
    .bind(espace)
    .bind(personne)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

async fn mots_alerte(conn: &mut PgConnection, etab: Uuid) -> Result<Option<String>, EntDbError> {
    sqlx::query_scalar(
        "SELECT mots_alerte FROM ent_espace_moderation_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)
}

async fn commentaires_ouverts(
    conn: &mut PgConnection,
    etab: Uuid,
    espace: Uuid,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT commentaires_ouverts FROM ent_espace WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(espace)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

/// Commente qui est membre de l'espace (ou a reçu le document en écriture), dans un espace non archivé. Les animateurs
/// écrivent même quand les commentaires sont fermés.
fn peut_commenter(acces: Acces, esp: &EspaceLigne, ouverts: bool, etat_element: &str) -> bool {
    if etat_element != "disponible" || !(esp.etat == "ouvert" || esp.etat == "propose") {
        return false;
    }
    acces.anime() || (ouverts && (acces.role.is_some() || acces.ecrit()))
}

/// Les animateurs d'un espace à la date (identifiants de personne).
async fn animateurs(
    conn: &mut PgConnection,
    etab: Uuid,
    espace: &EspaceLigne,
    jour: NaiveDate,
) -> Result<Vec<Uuid>, EntDbError> {
    if espace.type_espace == "personnel" {
        return sqlx::query_scalar(
            "SELECT personne_id FROM ent_espace_ancrage
              WHERE etablissement_id = $1 AND espace_id = $2 AND type = 'personne' AND personne_id IS NOT NULL",
        )
        .bind(etab)
        .bind(espace.id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db);
    }
    sqlx::query_scalar("SELECT DISTINCT personne_id FROM ent_espace_membres_a($1, $2, $3) WHERE role = 'animateur'")
        .bind(etab)
        .bind(espace.id)
        .bind(jour)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)
}

/// Les CPE ; sans CPE (premier degré, petit établissement), la direction.
async fn personnes_vie_scolaire(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    let cpe = personnes_du_role(conn, etab, "cpe").await?;
    if cpe.is_empty() {
        return personnes_du_role(conn, etab, "direction").await;
    }
    Ok(cpe)
}

async fn personnes_du_role(
    conn: &mut PgConnection,
    etab: Uuid,
    role: &str,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT p.id FROM ent_membership m
           JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.user_id = m.user_id
          WHERE m.etablissement_id = $1 AND m.role = $2 AND p.fusionnee_dans IS NULL",
    )
    .bind(etab)
    .bind(role)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

struct LigneCommentaire {
    element: Uuid,
    auteur: Uuid,
    etat: String,
}

async fn ligne_commentaire(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<LigneCommentaire, EntDbError> {
    let r = sqlx::query(
        "SELECT element_id, auteur_personne_id, etat FROM ent_espace_commentaire
          WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(LigneCommentaire {
        element: r.get(0),
        auteur: r.get(1),
        etat: r.get(2),
    })
}

/// Masque un document : il reste visible de son auteur et des animateurs ; un contenu illicite n'est plus servi à personne.
async fn poser_masquage(
    conn: &mut PgConnection,
    etab: Uuid,
    element: Uuid,
    motif: &str,
    par: Uuid,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let etat: String = sqlx::query_scalar(
        "SELECT etat FROM ent_espace_element WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(element)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    if etat == "efface" {
        return Err(introuvable());
    }
    sqlx::query(
        "INSERT INTO ent_espace_masquage (etablissement_id, element_id, motif_code, etat_avant, masque_par, masque_le)
         VALUES ($1, $2, $3, $4, $5, $6)
         ON CONFLICT (etablissement_id, element_id) DO UPDATE SET motif_code = EXCLUDED.motif_code,
                masque_par = EXCLUDED.masque_par, masque_le = EXCLUDED.masque_le",
    )
    .bind(etab)
    .bind(element)
    .bind(motif)
    .bind(&etat)
    .bind(par)
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    // En corbeille, c'est l'état retrouvé à la restauration qui est masqué.
    sqlx::query(
        "UPDATE ent_espace_element
            SET etat = CASE WHEN etat = 'corbeille' THEN etat ELSE 'masque' END,
                etat_avant_corbeille = CASE WHEN etat = 'corbeille' THEN 'masque' ELSE etat_avant_corbeille END,
                modifie_le = $3
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(element)
    .bind(maintenant)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    Ok(())
}

impl PgEnt {
    /// Les commentaires d'un document que je peux lire.
    pub async fn espaces_commentaires(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        element_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<FilCommentaires, EntDbError> {
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (el, esp, acces) =
            acces_element(&mut tx, etab, element_id, moi, jour, false, false).await?;
        let ouverts = commentaires_ouverts(&mut tx, etab, esp.id).await?;
        let anime = acces.anime();
        let peut = peut_commenter(acces, &esp, ouverts, &el.etat)
            && !est_gele(&mut tx, etab, esp.id, moi.personne).await?;
        let lignes = sqlx::query(
            "SELECT c.id, c.parent_id, btrim(COALESCE(p.prenom || ' ', '') || p.nom), c.texte, c.etat, c.cree_le,
                    c.auteur_personne_id, c.alerte
               FROM ent_espace_commentaire c
               JOIN ent_personne p ON p.etablissement_id = c.etablissement_id AND p.id = c.auteur_personne_id
              WHERE c.etablissement_id = $1 AND c.element_id = $2
              ORDER BY c.cree_le, c.id",
        )
        .bind(etab)
        .bind(element_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let commentaires = lignes
            .iter()
            .map(|r| {
                let etat: String = r.get(4);
                let a_moi = r.get::<Uuid, _>(6) == moi.personne;
                let lisible = etat == "visible" || anime || (a_moi && etat == "masque");
                Commentaire {
                    id: r.get(0),
                    parent_id: r.get(1),
                    auteur_nom: r.get(2),
                    texte: lisible.then(|| r.get(3)),
                    etat,
                    cree_le: r.get(5),
                    a_moi,
                    alerte: anime && r.get::<bool, _>(7),
                }
            })
            .collect();
        Ok(FilCommentaires {
            ouverts,
            peut_commenter: peut,
            peut_moderer: anime,
            commentaires,
        })
    }

    /// ETR-165, ETR-166 : commenter un document, ou répondre à un commentaire (un seul niveau).
    pub async fn espaces_commenter(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        element_id: Uuid,
        n: NouveauCommentaire,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        let texte = n.texte.trim();
        if texte.is_empty() || texte.chars().count() > 1000 {
            return Err(invalide("Un commentaire compte de 1 à 1 000 caractères."));
        }
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (el, esp, acces) =
            acces_element(&mut tx, etab, element_id, moi, jour, true, false).await?;
        let ouverts = commentaires_ouverts(&mut tx, etab, esp.id).await?;
        if !peut_commenter(acces, &esp, ouverts, &el.etat)
            || est_gele(&mut tx, etab, esp.id, moi.personne).await?
        {
            return Err(interdit(
                "Les commentaires ne vous sont pas ouverts sur ce document.",
            ));
        }
        let deja: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_espace_commentaire WHERE etablissement_id = $1 AND element_id = $2")
            .bind(etab)
            .bind(element_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if deja >= COMMENTAIRES_MAX {
            return Err(conflit(
                "Ce document a atteint le nombre maximal de commentaires.",
            ));
        }
        // Une réponse à une réponse se range sous le commentaire d'origine.
        let (parent, auteur_parent) = match n.parent_id {
            None => (None, None),
            Some(p) => {
                let r = sqlx::query(
                    "SELECT COALESCE(parent_id, id), auteur_personne_id FROM ent_espace_commentaire
                      WHERE etablissement_id = $1 AND id = $2 AND element_id = $3",
                )
                .bind(etab)
                .bind(p)
                .bind(element_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?;
                (Some(r.get::<Uuid, _>(0)), Some(r.get::<Uuid, _>(1)))
            }
        };
        let mots = mots_alerte(&mut tx, etab).await?;
        let alerte = contient_mot_alerte(texte, mots.as_deref().unwrap_or(MOTS_ALERTE_DEFAUT));
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_espace_commentaire (id, etablissement_id, element_id, parent_id, auteur_personne_id, texte, alerte, cree_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etab)
        .bind(element_id)
        .bind(parent)
        .bind(moi.personne)
        .bind(texte)
        .bind(alerte)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let ev = publier_evenement(
            &mut tx,
            etab,
            "espaces.commentaire_cree",
            id,
            Some(user),
            json!({ "espace_id": esp.id, "element_id": element_id, "commentaire_id": id }),
        )
        .await?;
        // Dans l'ENT seulement (ni e-mail ni push) : aucun avis ne réveille un élève le soir.
        let mut prevenus = vec![el.auteur];
        prevenus.extend(auteur_parent);
        prevenus.sort_unstable();
        prevenus.dedup();
        for p in prevenus.into_iter().filter(|p| *p != moi.personne) {
            avertir_sur(
                &mut tx,
                etab,
                p,
                "espaces.commentaire",
                "Nouveau commentaire sur un document",
                "Ouvrez vos espaces dans ENT.",
                id,
                ev,
                maintenant,
                &[],
            )
            .await?;
        }
        if alerte {
            for p in animateurs(&mut tx, etab, &esp, jour)
                .await?
                .into_iter()
                .filter(|p| *p != moi.personne)
            {
                avertir_sur(
                    &mut tx,
                    etab,
                    p,
                    "espaces.alerte_mots",
                    "Un commentaire mérite votre attention",
                    "Ouvrez vos espaces dans ENT.",
                    id,
                    ev,
                    maintenant,
                    &["push"],
                )
                .await?;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// ETR-171 : retirer mon propre commentaire. Les autres ne le lisent plus ; les animateurs le gardent.
    pub async fn espaces_commentaire_retirer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        commentaire_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let c = ligne_commentaire(&mut tx, etab, commentaire_id).await?;
        acces_element(&mut tx, etab, c.element, moi, jour, false, false).await?;
        if c.auteur != moi.personne {
            return Err(interdit("Seul l'auteur retire son commentaire."));
        }
        // Un commentaire masqué par l'animateur ne change plus d'état : le masquage reste la trace.
        if c.etat == "visible" {
            sqlx::query("UPDATE ent_espace_commentaire SET etat = 'retire_auteur' WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(commentaire_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            tx.commit().await.map_err(db)?;
        }
        Ok(())
    }

    /// ETR-167 : masquer un commentaire avec un motif, ou le rétablir (`motif` absent).
    pub async fn espaces_commentaire_masquer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        commentaire_id: Uuid,
        motif: Option<String>,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        if let Some(m) = motif.as_deref() {
            exiger_motif(m)?;
        }
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let c = ligne_commentaire(&mut tx, etab, commentaire_id).await?;
        let (_, esp, acces) =
            acces_element(&mut tx, etab, c.element, moi, jour, false, false).await?;
        if !acces.anime() {
            return Err(interdit(
                "Seul un animateur de l'espace masque un commentaire.",
            ));
        }
        // Ce que son auteur a retiré ne revient pas à l'écran, même par un masquage suivi d'un rétablissement.
        if c.etat == "retire_auteur" {
            return Err(conflit("Ce commentaire a déjà été retiré par son auteur."));
        }
        let etat = if motif.is_some() { "masque" } else { "visible" };
        sqlx::query(
            "UPDATE ent_espace_commentaire SET etat = $3, masque_motif_code = $4, masque_par = $5
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(commentaire_id)
        .bind(etat)
        .bind(motif.as_deref())
        .bind(motif.as_ref().map(|_| moi.personne))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            Some(esp.id),
            Some(c.element),
            Some(moi.personne),
            "commentaire.modere",
            motif.as_deref(),
            maintenant,
        )
        .await?;
        publier_evenement(
            &mut tx,
            etab,
            "espaces.contribution_masquee",
            commentaire_id,
            Some(user),
            json!({ "espace_id": esp.id, "commentaire_id": commentaire_id }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// ETR-167 : masquer un document avec un motif, ou le rétablir (`motif` absent).
    pub async fn espaces_element_masquer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        element_id: Uuid,
        motif: Option<String>,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        if let Some(m) = motif.as_deref() {
            exiger_motif(m)?;
        }
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (el, esp, acces) =
            acces_element(&mut tx, etab, element_id, moi, jour, true, false).await?;
        if !acces.anime() {
            return Err(interdit(
                "Seul un animateur de l'espace masque un document.",
            ));
        }
        match motif.as_deref() {
            Some(m) => poser_masquage(&mut tx, etab, el.id, m, moi.personne, maintenant).await?,
            None => {
                let avant: Option<String> = sqlx::query_scalar(
                    "DELETE FROM ent_espace_masquage WHERE etablissement_id = $1 AND element_id = $2 RETURNING etat_avant",
                )
                .bind(etab)
                .bind(el.id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                if let Some(avant) = avant {
                    sqlx::query(
                        // L'analyse a pu aboutir pendant le masquage : une version saine existe, le document est disponible.
                        "UPDATE ent_espace_element SET etat = CASE WHEN version_courante_id IS NULL THEN $3 ELSE 'disponible' END, modifie_le = $4
                          WHERE etablissement_id = $1 AND id = $2 AND etat = 'masque'",
                    )
                        .bind(etab)
                        .bind(el.id)
                        .bind(if avant == "masque" { "disponible" } else { avant.as_str() })
                        .bind(maintenant)
                        .execute(&mut *tx)
                        .await
                        .map_err(db)?;
                }
            }
        }
        journaliser(
            &mut tx,
            etab,
            Some(esp.id),
            Some(el.id),
            Some(moi.personne),
            "element.modere",
            motif.as_deref(),
            maintenant,
        )
        .await?;
        publier_evenement(
            &mut tx,
            etab,
            "espaces.contribution_masquee",
            el.id,
            Some(user),
            json!({ "espace_id": esp.id, "element_id": el.id }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ouvrir ou fermer les commentaires d'un espace (animateurs).
    pub async fn espaces_commentaires_regler(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        espace_id: Uuid,
        ouverts: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        exiger_personnel(role)?;
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (_, r) = exiger_membre(&mut tx, etab, espace_id, moi.personne, jour, true).await?;
        if !r.est_animateur() {
            return Err(interdit("Seul un animateur règle les commentaires."));
        }
        sqlx::query("UPDATE ent_espace SET commentaires_ouverts = $3, modifie_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(espace_id)
            .bind(ouverts)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            Some(espace_id),
            None,
            Some(moi.personne),
            "commentaires.regle",
            Some(if ouverts { "ouverts" } else { "fermes" }),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Mettre un élève en lecture seule dans un espace, ou lui rendre la main.
    pub async fn espaces_membre_geler(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        espace_id: Uuid,
        personne_id: Uuid,
        gele: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        exiger_personnel(role)?;
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (_, r) = exiger_membre(&mut tx, etab, espace_id, moi.personne, jour, true).await?;
        if !r.est_animateur() {
            return Err(interdit("Seul un animateur met un élève en lecture seule."));
        }
        if !crate::espaces_contenu::est_eleve(&mut tx, etab, personne_id).await? {
            return Err(invalide("La lecture seule ne s'applique qu'à un élève."));
        }
        exiger_membre(&mut tx, etab, espace_id, personne_id, jour, false).await?;
        let requete = if gele {
            "INSERT INTO ent_espace_gel (etablissement_id, espace_id, personne_id, gele_par, gele_le)
             VALUES ($1, $2, $3, $4, $5) ON CONFLICT (etablissement_id, espace_id, personne_id) DO NOTHING"
        } else {
            "DELETE FROM ent_espace_gel WHERE etablissement_id = $1 AND espace_id = $2 AND personne_id = $3
                AND $4::uuid IS NOT NULL AND $5::timestamptz IS NOT NULL"
        };
        sqlx::query(requete)
            .bind(etab)
            .bind(espace_id)
            .bind(personne_id)
            .bind(moi.personne)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            Some(espace_id),
            None,
            Some(moi.personne),
            if gele { "eleve.gele" } else { "eleve.degele" },
            None,
            maintenant,
        )
        .await?;
        publier_evenement(
            &mut tx,
            etab,
            "espaces.eleve_gele",
            espace_id,
            Some(user),
            json!({ "espace_id": espace_id, "personne_id": personne_id, "gele": gele }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Les élèves mis en lecture seule dans un espace que j'anime (identifiants de personne).
    pub async fn espaces_geles(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        espace_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (_, r) = exiger_membre(&mut tx, etab, espace_id, moi.personne, jour, false).await?;
        if !r.est_animateur() {
            return Err(interdit("Réservé aux animateurs."));
        }
        sqlx::query_scalar("SELECT personne_id FROM ent_espace_gel WHERE etablissement_id = $1 AND espace_id = $2 ORDER BY 1")
            .bind(etab)
            .bind(espace_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)
    }

    /// ETR-168 : signaler un document ou un commentaire que je peux lire. Un second signalement ouvert du même contenu
    /// par la même personne ne crée rien de plus.
    pub async fn espaces_signaler(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        n: NouveauSignalement,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        exiger_motif(&n.motif)?;
        let detail = n.detail.as_deref().map(str::trim).filter(|d| !d.is_empty());
        if detail.is_some_and(|d| d.chars().count() > 500) {
            return Err(invalide("La précision dépasse 500 caractères."));
        }
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let mut auteur_contenu = None;
        let element_id = match n.cible_type.as_str() {
            "element" => n.cible_id,
            "commentaire" => {
                let c = ligne_commentaire(&mut tx, etab, n.cible_id).await?;
                // Un commentaire masqué ou retiré n'est plus lisible : on ne le signale pas à l'aveugle.
                if c.etat != "visible" {
                    return Err(introuvable());
                }
                auteur_contenu = Some(c.auteur);
                c.element
            }
            _ => return Err(invalide("Contenu à signaler inconnu.")),
        };
        let (el, esp, _) =
            acces_element(&mut tx, etab, element_id, moi, jour, false, false).await?;
        let animateurs = animateurs(&mut tx, etab, &esp, jour).await?;
        // Hors des espaces avec élèves, la vie scolaire ne voit que ce qu'on lui transmet : si le contenu vient d'un
        // animateur, il ne peut pas être le seul prévenu de son propre signalement.
        let transmis = !espace_avec_eleves(&esp.type_espace)
            && animateurs.contains(&auteur_contenu.unwrap_or(el.auteur));
        if transmis {
            let deja: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_espace_signalement WHERE etablissement_id = $1 AND cible_id = $2
                                   AND auteur_personne_id = $3 AND etat = 'transmis')",
            )
            .bind(etab)
            .bind(n.cible_id)
            .bind(moi.personne)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if deja {
                return Ok(());
            }
        }
        let id = Uuid::new_v4();
        let cree = sqlx::query(
            "INSERT INTO ent_espace_signalement
                (id, etablissement_id, espace_id, element_id, cible_type, cible_id, auteur_personne_id, motif_code, detail, cree_le, etat)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
             ON CONFLICT (etablissement_id, cible_id, auteur_personne_id) WHERE etat = 'ouvert' DO NOTHING",
        )
        .bind(id)
        .bind(etab)
        .bind(esp.id)
        .bind(el.id)
        .bind(&n.cible_type)
        .bind(n.cible_id)
        .bind(moi.personne)
        .bind(&n.motif)
        .bind(detail)
        .bind(maintenant)
        .bind(if transmis { "transmis" } else { "ouvert" })
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if cree == 0 {
            return Ok(());
        }
        let ev = publier_evenement(
            &mut tx,
            etab,
            "espaces.signalement",
            id,
            Some(user),
            json!({ "espace_id": esp.id, "signalement_id": id }),
        )
        .await?;
        let mut file = animateurs;
        if transmis || espace_avec_eleves(&esp.type_espace) {
            file.extend(personnes_vie_scolaire(&mut tx, etab).await?);
        }
        file.sort_unstable();
        file.dedup();
        for p in file.into_iter().filter(|p| *p != moi.personne) {
            avertir_sur(
                &mut tx,
                etab,
                p,
                "espaces.signalement",
                "Un contenu a été signalé",
                "Ouvrez vos espaces dans ENT.",
                id,
                ev,
                maintenant,
                &["email", "push"],
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// La file des signalements que je dois traiter : mes espaces animés ; tous les espaces avec élèves pour la vie scolaire.
    pub async fn espaces_signalements(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<Signalement>, EntDbError> {
        exiger_personnel(role)?;
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let vie_scolaire = est_vie_scolaire(role);
        // Les espaces d'abord : le plafond de la liste ne doit pas faire disparaître mes signalements derrière ceux des autres.
        let espaces: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT espace_id FROM ent_espace_signalement WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut miens = Vec::new();
        for espace in espaces {
            if self
                .signalements_de_l_espace(&mut tx, etab, espace, moi, jour, vie_scolaire)
                .await?
            {
                miens.push(espace);
            }
        }
        let lignes = sqlx::query(
            "SELECT s.id, e.libelle, s.element_id, x.nom, s.cible_type, c.texte,
                    btrim(COALESCE(ac.prenom || ' ', '') || ac.nom), btrim(COALESCE(ps.prenom || ' ', '') || ps.nom),
                    s.motif_code, s.detail, s.etat, s.cree_le, ac.id = $3,
                    s.etat = 'ouvert' OR ($4 AND s.etat = 'transmis')
               FROM ent_espace_signalement s
               JOIN ent_espace e ON e.etablissement_id = s.etablissement_id AND e.id = s.espace_id
               JOIN ent_espace_element x ON x.etablissement_id = s.etablissement_id AND x.id = s.element_id
               LEFT JOIN ent_espace_commentaire c
                 ON c.etablissement_id = s.etablissement_id AND s.cible_type = 'commentaire' AND c.id = s.cible_id
               JOIN ent_personne ac ON ac.etablissement_id = s.etablissement_id
                 AND ac.id = COALESCE(c.auteur_personne_id, x.auteur_personne_id)
               JOIN ent_personne ps ON ps.etablissement_id = s.etablissement_id AND ps.id = s.auteur_personne_id
              WHERE s.etablissement_id = $1 AND (s.espace_id = ANY($2) OR ($4 AND s.etat = 'transmis'))
              ORDER BY (s.etat = 'ouvert' OR ($4 AND s.etat = 'transmis')) DESC, s.cree_le DESC, s.id
              LIMIT 300",
        )
        .bind(etab)
        .bind(&miens)
        .bind(moi.personne)
        .bind(vie_scolaire)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(lignes
            .iter()
            .map(|r| {
                let me_concerne: bool = r.get(12);
                Signalement {
                    id: r.get(0),
                    espace_libelle: r.get(1),
                    element_id: r.get(2),
                    element_nom: r.get(3),
                    cible_type: r.get(4),
                    extrait: r.get(5),
                    contenu_auteur_nom: r.get(6),
                    signale_par_nom: if me_concerne {
                        "un membre de l'espace".to_string()
                    } else {
                        r.get(7)
                    },
                    motif: r.get(8),
                    detail: if me_concerne { None } else { r.get(9) },
                    etat: r.get(10),
                    cree_le: r.get(11),
                    a_traiter: r.get(13),
                    me_concerne,
                }
            })
            .collect())
    }

    /// Mes espaces animés ; ceux où il y a des élèves pour la vie scolaire. Un espace disparu n'est à personne.
    async fn signalements_de_l_espace(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        espace: Uuid,
        moi: Moi,
        jour: NaiveDate,
        vie_scolaire: bool,
    ) -> Result<bool, EntDbError> {
        let Some(esp) = ligne_espace(conn, etab, espace, false).await? else {
            return Ok(false);
        };
        if vie_scolaire && espace_avec_eleves(&esp.type_espace) {
            return Ok(true);
        }
        Ok(role_dans_espace(conn, etab, &esp, moi.personne, jour)
            .await?
            .is_some_and(|r| r.est_animateur()))
    }

    /// ETR-169 : classer, masquer le contenu, ou transmettre à la vie scolaire.
    pub async fn espaces_signalement_traiter(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        signalement_id: Uuid,
        decision: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        exiger_personnel(role)?;
        let etat = match decision {
            "classer" => "classe",
            "masquer" => "masque",
            "transmettre" => "transmis",
            _ => return Err(invalide("Décision inconnue.")),
        };
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let r = sqlx::query(
            "SELECT s.espace_id, s.element_id, s.cible_type, s.cible_id, s.motif_code, s.etat,
                    COALESCE(c.auteur_personne_id, x.auteur_personne_id) = $3
               FROM ent_espace_signalement s
               JOIN ent_espace_element x ON x.etablissement_id = s.etablissement_id AND x.id = s.element_id
               LEFT JOIN ent_espace_commentaire c
                 ON c.etablissement_id = s.etablissement_id AND s.cible_type = 'commentaire' AND c.id = s.cible_id
              WHERE s.etablissement_id = $1 AND s.id = $2 FOR UPDATE OF s",
        )
        .bind(etab)
        .bind(signalement_id)
        .bind(moi.personne)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let (espace, element): (Uuid, Uuid) = (r.get(0), r.get(1));
        let (cible_type, cible, motif, avant): (String, Uuid, String, String) =
            (r.get(2), r.get(3), r.get(4), r.get(5));
        let vie_scolaire = est_vie_scolaire(role);
        if !(vie_scolaire && avant == "transmis")
            && !self
                .signalements_de_l_espace(&mut tx, etab, espace, moi, jour, vie_scolaire)
                .await?
        {
            return Err(introuvable());
        }
        // Personne ne classe un signalement qui vise son propre contenu.
        if etat == "classe" && r.get::<bool, _>(6) {
            return Err(interdit("Ce signalement vise un de vos contenus : masquez-le ou transmettez-le à la vie scolaire."));
        }
        if avant != "ouvert" && !(avant == "transmis" && vie_scolaire) {
            return Err(conflit("Ce signalement est déjà traité."));
        }
        if etat == "masque" {
            if cible_type == "element" {
                poser_masquage(&mut tx, etab, element, &motif, moi.personne, maintenant).await?;
            } else {
                sqlx::query(
                    "UPDATE ent_espace_commentaire SET etat = 'masque', masque_motif_code = $3, masque_par = $4
                      WHERE etablissement_id = $1 AND id = $2 AND etat = 'visible'",
                )
                .bind(etab)
                .bind(cible)
                .bind(&motif)
                .bind(moi.personne)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
        }
        sqlx::query("UPDATE ent_espace_signalement SET etat = $3, traite_par = $4, traite_le = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(signalement_id)
            .bind(etat)
            .bind(moi.personne)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let ev = publier_evenement(
            &mut tx,
            etab,
            "espaces.signalement_traite",
            signalement_id,
            Some(user),
            json!({ "espace_id": espace, "signalement_id": signalement_id }),
        )
        .await?;
        if etat == "transmis" {
            for p in personnes_vie_scolaire(&mut tx, etab)
                .await?
                .into_iter()
                .filter(|p| *p != moi.personne)
            {
                avertir_sur(
                    &mut tx,
                    etab,
                    p,
                    "espaces.signalement_transmis",
                    "Un signalement vous est transmis",
                    "Ouvrez vos espaces dans ENT.",
                    signalement_id,
                    ev,
                    maintenant,
                    &["email", "push"],
                )
                .await?;
            }
        }
        journaliser(
            &mut tx,
            etab,
            Some(espace),
            Some(element),
            Some(moi.personne),
            "signalement.traite",
            Some(etat),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// ETR-117 : chercher un document ou un dossier par son nom. Les droits sont vérifiés **à la requête**, résultat par
    /// résultat, par les mêmes contrôles que l'ouverture (R-ET19) : rien n'apparaît que je ne puisse ouvrir.
    pub async fn espaces_rechercher(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        q: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<ResultatRecherche>, EntDbError> {
        let q = q.trim();
        if q.chars().count() < 2 || q.chars().count() > 100 {
            return Err(invalide("Tapez au moins 2 caractères."));
        }
        // Mes espaces d'abord (commande à part, sa propre transaction) : la recherche part de là et de mes partages.
        let mes_espaces = self.espaces_lister(etab, user, role, maintenant).await?;
        let ids: Vec<Uuid> = mes_espaces.iter().map(|e| e.id).collect();
        let motif = motif_de_recherche(q);
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let candidats = sqlx::query(
            "WITH RECURSIVE partages AS (
                 SELECT s.element_id, s.dossier_id FROM ent_espace_partage s
                  WHERE s.etablissement_id = $1 AND s.destinataire_personne_id = $3 AND s.retire_le IS NULL
                    AND s.debut <= $4 AND (s.fin IS NULL OR s.fin >= $4)),
             sous AS (
                 SELECT dossier_id AS id, 1 AS n FROM partages WHERE dossier_id IS NOT NULL
                 UNION ALL
                 SELECT d.id, sous.n + 1 FROM ent_espace_dossier d JOIN sous ON d.parent_id = sous.id
                  WHERE d.etablissement_id = $1 AND sous.n < 16)
             SELECT x.genre, x.id, x.espace_id, x.dossier_id, x.nom, x.modifie_le, e.libelle
               FROM (SELECT 'dossier' AS genre, d.id, d.espace_id, d.parent_id AS dossier_id, d.nom, d.cree_le AS modifie_le
                       FROM ent_espace_dossier d
                      WHERE d.etablissement_id = $1 AND d.supprime_le IS NULL
                        AND (d.espace_id = ANY($2) OR d.id IN (SELECT id FROM sous))
                        AND translate(d.nom_normalise, $6, $7) LIKE $5
                     UNION ALL
                     SELECT 'element', el.id, el.espace_id, el.dossier_id, el.nom, el.modifie_le
                       FROM ent_espace_element el
                      WHERE el.etablissement_id = $1 AND el.etat IN ('analyse', 'disponible', 'masque')
                        AND (el.espace_id = ANY($2) OR el.id IN (SELECT element_id FROM partages)
                             OR el.dossier_id IN (SELECT id FROM sous))
                        AND translate(el.nom_normalise, $6, $7) LIKE $5) x
               JOIN ent_espace e ON e.etablissement_id = $1 AND e.id = x.espace_id
              ORDER BY x.modifie_le DESC, x.id
              LIMIT $8",
        )
        .bind(etab)
        .bind(&ids)
        .bind(moi.personne)
        .bind(jour)
        .bind(&motif)
        .bind(ACCENTS)
        .bind(SANS)
        .bind(CANDIDATS_MAX)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut trouves = Vec::new();
        for r in &candidats {
            if trouves.len() >= RESULTATS_MAX {
                break;
            }
            let dossier: bool = r.get::<String, _>(0) == "dossier";
            let id: Uuid = r.get(1);
            let verdict = if dossier {
                acces_dossier(&mut tx, etab, id, moi, jour, false)
                    .await
                    .map(|_| ())
            } else {
                acces_element(&mut tx, etab, id, moi, jour, false, false)
                    .await
                    .map(|_| ())
            };
            match verdict {
                Ok(()) => trouves.push(ResultatRecherche {
                    id,
                    dossier,
                    espace_id: r.get(2),
                    dossier_parent_id: r.get(3),
                    nom: r.get(4),
                    modifie_le: r.get(5),
                    espace_libelle: r.get(6),
                }),
                Err(EntDbError::Domain(domain_eleve::DomainError::NotFound)) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(trouves)
    }

    /// La liste de mots qui prévient les animateurs.
    pub async fn espaces_moderation_reglage(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
    ) -> Result<ReglageModeration, EntDbError> {
        exiger_personnel(role)?;
        let (mut tx, _) = self.espaces_debut(etab, user, role).await?;
        let propre = mots_alerte(&mut tx, etab).await?;
        Ok(ReglageModeration {
            par_defaut: propre.is_none(),
            mots_alerte: propre.unwrap_or_else(|| MOTS_ALERTE_DEFAUT.to_string()),
            peut_regler: peut_regler_moderation(role),
        })
    }

    /// Écrire la liste de l'établissement (direction, administration, vie scolaire). Vide : aucune alerte.
    pub async fn espaces_moderation_regler(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        mots: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        if !peut_regler_moderation(role) {
            return Err(interdit(
                "Seules la direction, l'administration et la vie scolaire règlent les alertes.",
            ));
        }
        let propre: Vec<&str> = mots
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        let propre = propre.join("\n");
        if propre.chars().count() > 4000 {
            return Err(invalide("La liste est trop longue."));
        }
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        sqlx::query(
            "INSERT INTO ent_espace_moderation_reglage (etablissement_id, mots_alerte, regle_par, regle_le)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (etablissement_id) DO UPDATE SET mots_alerte = EXCLUDED.mots_alerte,
                    regle_par = EXCLUDED.regle_par, regle_le = EXCLUDED.regle_le",
        )
        .bind(etab)
        .bind(&propre)
        .bind(moi.personne)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            None,
            None,
            Some(moi.personne),
            "moderation.reglee",
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}

const RESULTATS_MAX: usize = 60;
const CANDIDATS_MAX: i64 = 600;

/// Le motif `LIKE` d'une recherche : minuscules, sans accents, jokers neutralisés.
fn motif_de_recherche(q: &str) -> String {
    let q = sans_accents(&crate::espaces::nom_normalise(q));
    format!(
        "%{}%",
        q.replace('\\', "\\\\")
            .replace('%', "\\%")
            .replace('_', "\\_")
    )
}

fn sans_accents(t: &str) -> String {
    t.chars()
        .map(|c| {
            ACCENTS
                .chars()
                .position(|a| a == c)
                .and_then(|i| SANS.chars().nth(i))
                .unwrap_or(c)
        })
        .collect()
}

const ACCENTS: &str = "àâäéèêëîïôöùûüç";
const SANS: &str = "aaaeeeeiioouuuc";

fn peut_regler_moderation(role: &str) -> bool {
    matches!(
        Role::parse(role),
        Some(Role::Cpe | Role::Direction | Role::Admin)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_alerte_porte_sur_des_mots_entiers_sans_accents_ni_casse() {
        assert!(contient_mot_alerte(
            "Espèce de CONNARD !",
            MOTS_ALERTE_DEFAUT
        ));
        assert!(contient_mot_alerte("je vais te, tuer", MOTS_ALERTE_DEFAUT));
        assert!(contient_mot_alerte("Encule", MOTS_ALERTE_DEFAUT));
        assert!(!contient_mot_alerte(
            "la dispute est réglée",
            MOTS_ALERTE_DEFAUT
        ));
        assert!(!contient_mot_alerte("un texte calme", ""));
    }
}
