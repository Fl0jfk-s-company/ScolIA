//! Socle 34 santé, lot S10 : messagerie de l'infirmerie (`34_SANTE.md` §10.15 ; SAN-271 ; R-S34 ; point ouvert Q-M21).
//!
//! La boîte « infirmerie » (C3) existe déjà dans la messagerie (socle 16, lot M3, migration 485). Ce lot en fait la
//! boîte **du cercle de soins** et la borne à la logistique :
//! - **Membres = cercle** : la direction aligne la boîte sur le cercle (création si besoin, désignations datées des
//!   membres du cercle) ; un membre de la boîte hors cercle est signalé, jamais retiré en silence.
//! - **Avertissement permanent** « pas de détail médical ici » en N-0 et N-1, et **lint doux** : un texte qui contient
//!   un mot de santé reçoit un rappel, **sans refus** (le message part quand même).
//! - Aucune table nouvelle (pas de migration) : le lot ne stocke aucun contenu de santé ; les fils restent ceux de la
//!   messagerie. En N-2 les fils iront au cabinet (lot S5, non livré).

use chrono::NaiveDate;
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::msg_m3::SaisieBoite;
use crate::ref_commun::db;
use crate::sante_s1::refus;
use crate::sante_s2c::lint;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub const CODE_BOITE: &str = "infirmerie";
pub const AVERTISSEMENT: &str =
    "Pas de détail médical ici : cette messagerie sert à s'organiser (rendez-vous, retour à la maison, renouvellement). \
     Pour tout détail de santé, parlez directement à l'infirmière.";
pub const RAPPEL_LINT: &str =
    "Votre message semble contenir un détail de santé. Cette boîte n'est pas faite pour cela : préférez en parler directement \
     à l'infirmière. Vous pouvez envoyer quand même.";
pub const MAX_TEXTE: usize = 10_000;

pub mod regles_boite {
    use super::*;

    /// Rappel doux pour un texte de message ; `None` si rien à signaler.
    pub fn rappel(texte: &str) -> Option<&'static str> {
        lint::mot_medical(texte).map(|_| RAPPEL_LINT)
    }

    /// Fonction du cercle admise dans la boîte : infirmier, remplaçante, médecin (pas le référent PAI).
    pub fn fonction_dans_la_boite(f: &str) -> bool {
        matches!(f, "infirmier" | "remplacant" | "medecin")
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Avertissement {
    pub avertissement: &'static str,
    pub niveau_cabinet: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct TexteAVerifier {
    pub texte: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Verification {
    pub avertissement: &'static str,
    /// Rappel doux : n'empêche jamais l'envoi.
    pub rappel: Option<&'static str>,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct PersonneBoite {
    pub personne_id: Uuid,
    pub nom_affiche: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EtatBoite {
    pub boite_id: Option<Uuid>,
    pub boite_active: bool,
    pub cercle: Vec<PersonneBoite>,
    /// Membres du cercle absents de la boîte.
    pub manquants: Vec<PersonneBoite>,
    /// Membres de la boîte hors cercle (mission rattachée ou désignation) : à examiner, jamais retirés en silence.
    pub hors_cercle: Vec<PersonneBoite>,
    pub avertissement: &'static str,
}

#[derive(sqlx::FromRow)]
struct MembreCercle {
    personne_id: Uuid,
    nom_affiche: String,
    fonction: String,
    du: NaiveDate,
    au: Option<NaiveDate>,
}

impl PgEnt {
    /// Avertissement permanent (aucune donnée) : N-0 et N-1 ; tout compte connecté.
    pub fn sante_messagerie_avertissement(&self) -> Avertissement {
        Avertissement {
            avertissement: AVERTISSEMENT,
            niveau_cabinet: false,
        }
    }

    /// Lint doux d'un texte avant l'envoi (SAN-271 : l'élève, le parent et le personnel écrivent à la boîte). Le texte
    /// n'est ni stocké ni tracé.
    pub fn sante_messagerie_verifier(
        &self,
        t: &TexteAVerifier,
    ) -> Result<Verification, EntDbError> {
        if t.texte.chars().count() > MAX_TEXTE {
            return Err(refus(RefusMetier::Invalide, "Texte trop long."));
        }
        Ok(Verification {
            avertissement: AVERTISSEMENT,
            rappel: regles_boite::rappel(&t.texte),
        })
    }

    async fn s10_boite(
        &self,
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
    ) -> Result<Option<(Uuid, bool)>, EntDbError> {
        sqlx::query_as(
            "SELECT id, actif FROM ent_msg_boite WHERE etablissement_id = $1 AND code = $2",
        )
        .bind(etab)
        .bind(CODE_BOITE)
        .fetch_optional(conn)
        .await
        .map_err(db)
    }

    async fn s10_cercle(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
    ) -> Result<Vec<MembreCercle>, EntDbError> {
        sqlx::query_as(
            "SELECT DISTINCT ON (pe.id) pe.id AS personne_id, btrim(COALESCE(pe.prenom, '') || ' ' || pe.nom) AS nom_affiche,
                    c.fonction, c.du, c.au
               FROM ent_san_cercle_membre c
               JOIN ent_personne pe ON pe.etablissement_id = c.etablissement_id AND pe.user_id = c.user_id
                                   AND pe.fusionnee_dans IS NULL
              WHERE c.etablissement_id = $1 AND c.retire_le IS NULL AND c.fonction IN ('infirmier', 'remplacant', 'medecin')
                AND c.du <= ent_aujourdhui_etab($1) AND (c.au IS NULL OR c.au >= ent_aujourdhui_etab($1))
              ORDER BY pe.id, c.du")
            .bind(etab)
            .fetch_all(conn)
            .await
            .map_err(db)
    }

    /// État de la boîte au regard du cercle : direction (gestion du cercle) ou membre du cercle de soins.
    pub async fn sante_messagerie_etat_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<EtatBoite, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let gere = self
            .a_action_etablissement_conn(&mut tx, etab, acteur, role, Action::SanteCercleGerer)
            .await?;
        let soignant = crate::sante_s2c::soignant_du_cercle(
            &mut tx,
            etab,
            acteur,
            &crate::sante_s2c::SOIGNANTS,
        )
        .await?;
        if !(gere || soignant) {
            return Err(EntDbError::Forbidden);
        }
        let boite = self.s10_boite(&mut tx, etab).await?;
        let cercle = Self::s10_cercle(&mut tx, etab).await?;
        let membres: Vec<PersonneBoite> = match boite {
            Some((id, _)) => sqlx::query_as(
                "SELECT m.personne_id, btrim(COALESCE(pe.prenom, '') || ' ' || pe.nom) AS nom_affiche
                   FROM ent_msg_boite_membres($1, $2) m
                   JOIN ent_personne pe ON pe.etablissement_id = $1 AND pe.id = m.personne_id
                  ORDER BY pe.nom, pe.prenom")
                .bind(etab)
                .bind(id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?,
            None => vec![],
        };
        tx.commit().await.map_err(db)?;
        let manquants = cercle
            .iter()
            .filter(|c| !membres.iter().any(|m| m.personne_id == c.personne_id))
            .map(|c| PersonneBoite {
                personne_id: c.personne_id,
                nom_affiche: c.nom_affiche.clone(),
            })
            .collect();
        let hors_cercle = membres
            .iter()
            .filter(|m| !cercle.iter().any(|c| c.personne_id == m.personne_id))
            .cloned()
            .collect();
        Ok(EtatBoite {
            boite_id: boite.map(|b| b.0),
            boite_active: boite.is_some_and(|b| b.1),
            cercle: cercle
                .into_iter()
                .map(|c| PersonneBoite {
                    personne_id: c.personne_id,
                    nom_affiche: c.nom_affiche,
                })
                .collect(),
            manquants,
            hors_cercle,
            avertissement: AVERTISSEMENT,
        })
    }

    /// Aligner la boîte sur le cercle (SAN-271 : membres = cercle) : crée la boîte si besoin et désigne, aux dates du
    /// cercle, les membres qui manquent. Direction (gestion du cercle), qui doit aussi gérer les boîtes. Rejouable.
    pub async fn sante_messagerie_aligner_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<EtatBoite, EntDbError> {
        {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            if !self
                .a_action_etablissement_conn(&mut tx, etab, acteur, role, Action::SanteCercleGerer)
                .await?
            {
                return Err(EntDbError::Forbidden);
            }
            tx.commit().await.map_err(db)?;
        }
        let etat = self
            .sante_messagerie_etat_for_actor(etab, acteur, role)
            .await?;
        let boite = match etat.boite_id {
            Some(b) => b,
            None => {
                let b = self
                    .creer_boite_for_actor(
                        etab,
                        acteur,
                        role,
                        SaisieBoite {
                            code: CODE_BOITE.into(),
                            catalogue: true,
                            libelle: None,
                            c3: true,
                            message_accueil: Some(AVERTISSEMENT.into()),
                            reponse_auto: None,
                            delai_vise_jours: None,
                        },
                    )
                    .await?;
                b.id
            }
        };
        let cercle = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let c = Self::s10_cercle(&mut tx, etab).await?;
            tx.commit().await.map_err(db)?;
            c
        };
        let deja = self
            .sante_messagerie_etat_for_actor(etab, acteur, role)
            .await?;
        for m in cercle
            .iter()
            .filter(|m| regles_boite::fonction_dans_la_boite(&m.fonction))
        {
            if deja
                .manquants
                .iter()
                .any(|x| x.personne_id == m.personne_id)
            {
                self.designer_membre_boite_for_actor(
                    etab,
                    acteur,
                    role,
                    boite,
                    m.personne_id,
                    m.fonction == "remplacant",
                    m.du,
                    m.au,
                )
                .await?;
            }
        }
        self.sante_messagerie_etat_for_actor(etab, acteur, role)
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::regles_boite::*;

    #[test]
    fn lint_doux_et_fonctions() {
        assert!(rappel("Pouvez-vous me donner un rendez-vous mardi ?").is_none());
        assert!(rappel("Il a de la fièvre et un asthme").is_some());
        assert!(
            fonction_dans_la_boite("infirmier")
                && fonction_dans_la_boite("remplacant")
                && fonction_dans_la_boite("medecin")
        );
        assert!(!fonction_dans_la_boite("referent_pai"));
    }
}
