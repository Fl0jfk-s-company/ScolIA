//! Socle 42, lot VE-A2 : lectures des deux écrans qui manquaient au parcours des autorisations — **la décision de
//! la direction** quand les responsables ne sont pas d'accord, et **le guichet papier** du secrétariat.
//!
//! * aucune règle nouvelle : l'écriture reste dans `voyages_exigences_repo.rs` (`voyage_desaccord_decider`,
//!   `voyage_autorisation_guichet`), qui revérifie tout ; ce module ne fait que **lire** ;
//! * les désaccords en attente (et **qui** les a déclarés) ne sont lisibles que par la direction
//!   (`voyages.autoriser`) : l'organisateur ne voit jamais la cause d'un blocage (R-SV18, §21.4) ;
//! * les signataires possibles d'un élève (titulaires avec autorité parentale, ou l'élève majeur) sont
//!   calculés **par le serveur** : l'écran du guichet ne propose jamais une personne qui n'a pas qualité.

use chrono::{DateTime, Utc};
use ent_auth::Action;
use serde::Serialize;
use sqlx::FromRow;
use uuid::Uuid;

use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_exigences::DESACCORD;
use crate::voyages_exigences_repo::{
    eleve_du_participant, garde_participants, signataires_qualifies,
};
use crate::voyages_repo::{charger_avec_acces, interdit, tx};

/// Désaccord déclaré, en attente de la décision motivée de la direction.
#[derive(Debug, Clone, FromRow, Serialize)]
pub struct DesaccordEnAttente {
    pub participant_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    /// Titulaire qui a déclaré le désaccord (visible de la direction seule).
    pub declare_par: Option<String>,
    pub declare_le: DateTime<Utc>,
}

#[derive(Debug, Clone, FromRow, Serialize)]
pub struct SignataireVue {
    pub personne_id: Uuid,
    pub nom: String,
    pub prenom: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SignatairesParticipant {
    pub participant_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub signataires: Vec<SignataireVue>,
}

impl PgEnt {
    /// Désaccords **en attente** de décision (direction seule). Un désaccord déjà tranché n'y figure plus.
    pub async fn voyage_desaccords_en_attente(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<Vec<DesaccordEnAttente>, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !acces.a(Action::VoyagesAutoriser) {
            return if acces.detail() {
                Err(interdit())
            } else {
                Err(introuvable())
            };
        }
        let lignes =
            crate::voyages_repo::liste_participants(&mut t, a, &s, &["inscrit", "pret", "bloque"])
                .await?;
        let mut out = Vec::new();
        for p in lignes {
            let r: Option<(DateTime<Utc>, Option<String>)> = sqlx::query_as(
                "SELECT f.cree_le, trim(concat_ws(' ', pe.prenom, pe.nom))
                   FROM ent_sortie_exigence x
                   JOIN ent_sortie_exigence_fait f ON f.etablissement_id = x.etablissement_id AND f.exigence_id = x.id
                        AND f.type = 'declaration_desaccord'
                   LEFT JOIN ent_personne pe ON pe.etablissement_id = f.etablissement_id AND pe.id = f.signataire_personne_id
                  WHERE x.etablissement_id = $1 AND x.sortie_id = $2 AND x.participant_id = $3 AND x.code = $4
                    AND x.etat = 'attendue'
                  ORDER BY f.cree_le DESC LIMIT 1",
            )
            .bind(a.etablissement_id)
            .bind(id)
            .bind(p.id)
            .bind(DESACCORD)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?;
            if let Some((declare_le, declare_par)) = r {
                out.push(DesaccordEnAttente {
                    participant_id: p.id,
                    nom: p.nom,
                    prenom: p.prenom,
                    classe: p.classe,
                    declare_par,
                    declare_le,
                });
            }
        }
        t.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Signataires possibles de chaque élève de la sortie, pour le guichet papier (gestion des participants).
    pub async fn voyage_signataires(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<Vec<SignatairesParticipant>, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        garde_participants(&acces)?;
        let lignes =
            crate::voyages_repo::liste_participants(&mut t, a, &s, &["inscrit", "pret", "bloque"])
                .await?;
        let mut out = Vec::new();
        for p in lignes {
            let (eleve, majeur) =
                eleve_du_participant(&mut t, a.etablissement_id, id, p.id).await?;
            let ids: Vec<Uuid> = signataires_qualifies(&mut t, a.etablissement_id, eleve, majeur)
                .await?
                .into_iter()
                .collect();
            let mut signataires: Vec<SignataireVue> = sqlx::query_as(
                "SELECT id AS personne_id, nom, prenom FROM ent_personne
                  WHERE etablissement_id = $1 AND id = ANY($2) ORDER BY nom, prenom",
            )
            .bind(a.etablissement_id)
            .bind(&ids)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
            signataires.dedup_by_key(|x| x.personne_id);
            out.push(SignatairesParticipant {
                participant_id: p.id,
                nom: p.nom,
                prenom: p.prenom,
                classe: p.classe,
                signataires,
            });
        }
        t.commit().await.map_err(db)?;
        Ok(out)
    }
}
