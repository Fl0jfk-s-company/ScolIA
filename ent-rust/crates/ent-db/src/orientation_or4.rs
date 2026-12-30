//! Socle 37 orientation, lot OR4 : carnet de parcours de l'élève (`37_ORIENTATION.md` §9 ; ORI-180 à 187, R-OR23, R-OR24).
//! Migration 2745.
//!
//! - **Le carnet appartient à l'élève** : lui seul écrit, modifie, rend privée ou supprime ses entrées, et l'exporte.
//! - **Visibilité par entrée** : privée (l'élève seul), partagée avec l'équipe (direction, secrétariat, professeur principal),
//!   partagée avec la famille. **Aucune lecture d'une entrée privée par un tiers, quel que soit le rôle** (R-OR23) ; l'élève
//!   majeur décide seul du partage avec sa famille, et rien de privé ne devient visible à la majorité.
//! - **Commentaires** : un personnel habilité encourage ou oriente sur une entrée **partagée** ; l'élève les voit ; la famille ne
//!   voit que ceux des entrées partagées avec elle. Jamais sur du privé (garde SQL).
//! - **Pas d'événement sur les entrées** (confidentialité) ; seul le commentaire d'un personnel est publié (identifiant seulement).
//!   Aucune IA sur le carnet (R-OR24) : aucun code d'analyse ici.
//!   Hors lot (D-069) : pièce jointe et export PDF (socle 27), alerte vers le 36 (ORI-185), repérage depuis le catalogue par recherche.

use chrono::{DateTime, Utc};
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::orientation_or1::ori_evenement;
use crate::orientation_or2::{annee_ou_courante, texte_libre};
use crate::orientation_or3::Acces;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const CARNET_COMMENTE: &str = "orientation.carnet_commente";
}

const NATURES: [&str; 5] = [
    "reflexion",
    "interet",
    "retour_activite",
    "document",
    "formation",
];
const VISIBILITES: [&str; 3] = ["privee", "partagee_equipe", "partagee_famille"];

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelleEntree {
    pub nature: String,
    pub titre: String,
    pub contenu: Option<String>,
    pub formation_id: Option<Uuid>,
    pub activite_id: Option<Uuid>,
    /// Préréglage S37-03 : partagée avec l'équipe.
    pub visibilite: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ModifEntree {
    pub titre: String,
    pub contenu: Option<String>,
    pub visibilite: String,
    pub version: i32,
}

#[derive(Debug, Clone, Serialize)]
pub struct CommentaireVue {
    pub id: Uuid,
    pub auteur_user_id: Uuid,
    pub texte: String,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EntreeVue {
    pub id: Uuid,
    pub annee_id: Uuid,
    pub nature: String,
    pub titre: String,
    pub contenu: Option<String>,
    pub formation_id: Option<Uuid>,
    pub activite_id: Option<Uuid>,
    pub visibilite: String,
    pub version: i32,
    pub cree_le: DateTime<Utc>,
    pub modifie_le: DateTime<Utc>,
    pub commentaires: Vec<CommentaireVue>,
}

/// Le carnet complet de l'élève, pour son export (ORI-186).
#[derive(Debug, Clone, Serialize)]
pub struct ExportCarnet {
    pub eleve_id: Uuid,
    pub genere_le: DateTime<Utc>,
    pub entrees: Vec<EntreeVue>,
}

/// Qui lit le carnet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Lecteur {
    Eleve,
    Equipe,
    Famille,
}

type LigneEntree = (
    Uuid,
    Uuid,
    String,
    String,
    Option<String>,
    Option<Uuid>,
    Option<Uuid>,
    String,
    i32,
    DateTime<Utc>,
    DateTime<Utc>,
);

fn erreur_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.code().as_deref() == Some("23514") {
            return refus(
                RefusMetier::Conflit,
                "Cette entrée n'est plus modifiable ou n'est pas partagée.",
            );
        }
        if d.is_foreign_key_violation() {
            return introuvable();
        }
    }
    db(e)
}

impl PgEnt {
    /// L'élève du compte de l'acteur (profil `eleve` seulement).
    async fn carnet_eleve_du_compte(
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Uuid, EntDbError> {
        if Role::parse(role) != Some(Role::Eleve) {
            return Err(EntDbError::Forbidden);
        }
        sqlx::query_scalar(
            "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(acteur)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Forbidden)
    }

    /// Entrée de l'élève (verrouillée, non supprimée) : (visibilité, version).
    async fn carnet_entree_de(
        conn: &mut PgConnection,
        etab: Uuid,
        eleve: Uuid,
        id: Uuid,
    ) -> Result<(String, i32), EntDbError> {
        sqlx::query_as("SELECT visibilite, version FROM ent_ori_carnet_entree WHERE etablissement_id = $1 AND eleve_id = $2 AND id = $3 AND supprime_le IS NULL FOR NO KEY UPDATE")
            .bind(etab).bind(eleve).bind(id).fetch_optional(conn).await.map_err(db)?.ok_or_else(introuvable)
    }

    // ── L'élève écrit son carnet (ORI-180, 181, 182, 187) ──

    pub async fn orientation_carnet_ecrire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouvelleEntree,
    ) -> Result<Uuid, EntDbError> {
        let visibilite = n.visibilite.as_deref().unwrap_or("partagee_equipe");
        if !texte_ligne(&n.titre, 1, 200)
            || !NATURES.contains(&n.nature.as_str())
            || !VISIBILITES.contains(&visibilite)
            || n.contenu.as_deref().is_some_and(|c| !texte_libre(c, 4000))
        {
            return Err(refus(RefusMetier::Invalide, "Titre (200 caractères), nature, visibilité ou contenu (4000 caractères) invalides."));
        }
        if n.nature == "formation" && n.formation_id.is_none() {
            return Err(refus(
                RefusMetier::Invalide,
                "Une entrée « formation » désigne une formation du catalogue.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve = Self::carnet_eleve_du_compte(&mut tx, etab, acteur, role).await?;
        if let Some(f) = n.formation_id {
            let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_ori_formation_cible WHERE etablissement_id = $1 AND id = $2 AND archive_le IS NULL)").bind(etab).bind(f).fetch_one(&mut *tx).await.map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
        }
        if let Some(a) = n.activite_id {
            // Un retour d'activité ne porte que sur une activité où l'élève est inscrit.
            let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_ori_participation WHERE etablissement_id = $1 AND activite_id = $2 AND eleve_id = $3 AND retire_le IS NULL AND inscription <> 'attente')")
                .bind(etab).bind(a).bind(eleve).fetch_one(&mut *tx).await.map_err(db)?;
            if !ok {
                return Err(introuvable());
            }
        }
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_ori_carnet_entree (id, etablissement_id, eleve_id, annee_id, nature, titre, contenu, formation_id, activite_id, visibilite) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)")
            .bind(id).bind(etab).bind(eleve).bind(annee).bind(&n.nature).bind(n.titre.trim()).bind(n.contenu.as_deref().map(str::trim)).bind(n.formation_id).bind(n.activite_id).bind(visibilite)
            .execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn orientation_carnet_modifier_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        m: ModifEntree,
    ) -> Result<(), EntDbError> {
        if !texte_ligne(&m.titre, 1, 200)
            || !VISIBILITES.contains(&m.visibilite.as_str())
            || m.contenu.as_deref().is_some_and(|c| !texte_libre(c, 4000))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "Titre, visibilité ou contenu invalides.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve = Self::carnet_eleve_du_compte(&mut tx, etab, acteur, role).await?;
        let (_, version) = Self::carnet_entree_de(&mut tx, etab, eleve, id).await?;
        if version != m.version {
            return Err(refus(
                RefusMetier::Conflit,
                "L'entrée a changé depuis votre lecture : rechargez.",
            ));
        }
        sqlx::query("UPDATE ent_ori_carnet_entree SET titre = $3, contenu = $4, visibilite = $5, version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(id).bind(m.titre.trim()).bind(m.contenu.as_deref().map(str::trim)).bind(&m.visibilite).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Supprime l'entrée (logiquement) : plus aucun tiers ne la voit, ni ses commentaires.
    pub async fn orientation_carnet_supprimer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve = Self::carnet_eleve_du_compte(&mut tx, etab, acteur, role).await?;
        Self::carnet_entree_de(&mut tx, etab, eleve, id).await?;
        sqlx::query("UPDATE ent_ori_carnet_entree SET supprime_le = now() WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(id).execute(&mut *tx).await.map_err(erreur_garde)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ── Lecture selon le lecteur (ORI-183) ──

    async fn carnet_lire(
        conn: &mut PgConnection,
        etab: Uuid,
        eleve: Uuid,
        lecteur: Lecteur,
    ) -> Result<Vec<EntreeVue>, EntDbError> {
        let visibles: &[&str] = match lecteur {
            Lecteur::Eleve => &VISIBILITES,
            Lecteur::Equipe => &["partagee_equipe", "partagee_famille"],
            Lecteur::Famille => &["partagee_famille"],
        };
        let visibles: Vec<String> = visibles.iter().map(|v| (*v).to_string()).collect();
        let l: Vec<LigneEntree> = sqlx::query_as(
            "SELECT id, annee_id, nature, titre, contenu, formation_id, activite_id, visibilite, version, cree_le, modifie_le FROM ent_ori_carnet_entree
              WHERE etablissement_id = $1 AND eleve_id = $2 AND supprime_le IS NULL AND visibilite = ANY($3) ORDER BY cree_le DESC, id LIMIT 500")
            .bind(etab).bind(eleve).bind(&visibles).fetch_all(&mut *conn).await.map_err(db)?;
        let ids: Vec<Uuid> = l.iter().map(|x| x.0).collect();
        let c: Vec<(Uuid, Uuid, Uuid, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT entree_id, id, auteur_user_id, texte, cree_le FROM ent_ori_carnet_commentaire WHERE etablissement_id = $1 AND entree_id = ANY($2) ORDER BY cree_le, id")
            .bind(etab).bind(&ids).fetch_all(&mut *conn).await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    annee_id,
                    nature,
                    titre,
                    contenu,
                    formation_id,
                    activite_id,
                    visibilite,
                    version,
                    cree_le,
                    modifie_le,
                )| EntreeVue {
                    id,
                    annee_id,
                    nature,
                    titre,
                    contenu,
                    formation_id,
                    activite_id,
                    visibilite,
                    version,
                    cree_le,
                    modifie_le,
                    commentaires: c
                        .iter()
                        .filter(|x| x.0 == id)
                        .map(|x| CommentaireVue {
                            id: x.1,
                            auteur_user_id: x.2,
                            texte: x.3.clone(),
                            cree_le: x.4,
                        })
                        .collect(),
                },
            )
            .collect())
    }

    /// Lit le carnet. L'élève lit le sien (`eleve` ignoré) ; l'équipe et la famille lisent un élève, **sans jamais voir le privé**.
    pub async fn orientation_carnet_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
    ) -> Result<Vec<EntreeVue>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (cible, lecteur) = if Role::parse(role) == Some(Role::Eleve) {
            (
                Self::carnet_eleve_du_compte(&mut tx, etab, acteur, role).await?,
                Lecteur::Eleve,
            )
        } else {
            let e = eleve.ok_or_else(introuvable)?;
            let acces = self.ori_acces_eleve(&mut tx, etab, acteur, role, e).await?;
            (
                e,
                if acces == Acces::Famille {
                    Lecteur::Famille
                } else {
                    Lecteur::Equipe
                },
            )
        };
        let r = Self::carnet_lire(&mut tx, etab, cible, lecteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Commente une entrée partagée (ORI-184) : direction, secrétariat ou professeur principal de l'élève.
    pub async fn orientation_carnet_commenter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        entree: Uuid,
        texte: String,
    ) -> Result<Uuid, EntDbError> {
        if !texte_libre(&texte, 1000) {
            return Err(refus(
                RefusMetier::Invalide,
                "Commentaire de 1000 caractères au plus, non vide.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (eleve, vis): (Uuid, String) = sqlx::query_as("SELECT eleve_id, visibilite FROM ent_ori_carnet_entree WHERE etablissement_id = $1 AND id = $2 AND supprime_le IS NULL")
            .bind(etab).bind(entree).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        // Une entrée privée n'existe pas pour un tiers.
        let acces = self
            .ori_acces_eleve(&mut tx, etab, acteur, role, eleve)
            .await
            .map_err(|e| {
                if matches!(e, EntDbError::Forbidden) {
                    e
                } else {
                    introuvable()
                }
            })?;
        if acces == Acces::Famille {
            return Err(EntDbError::Forbidden);
        }
        if vis == "privee" {
            return Err(introuvable());
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_ori_carnet_commentaire (id, etablissement_id, entree_id, auteur_user_id, texte) VALUES ($1, $2, $3, $4, $5)")
            .bind(id).bind(etab).bind(entree).bind(acteur).bind(texte.trim()).execute(&mut *tx).await.map_err(erreur_garde)?;
        ori_evenement(&mut tx, etab, types::CARNET_COMMENTE, id, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Exporte tout le carnet de l'élève, y compris le privé, pour lui seul (ORI-186).
    pub async fn orientation_carnet_exporter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ExportCarnet, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleve = Self::carnet_eleve_du_compte(&mut tx, etab, acteur, role).await?;
        let entrees = Self::carnet_lire(&mut tx, etab, eleve, Lecteur::Eleve).await?;
        tx.commit().await.map_err(db)?;
        Ok(ExportCarnet {
            eleve_id: eleve,
            genere_le: Utc::now(),
            entrees,
        })
    }
}
