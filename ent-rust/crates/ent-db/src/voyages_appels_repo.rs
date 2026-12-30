//! Socle 42, voyages : fiche de l'encadrant à emporter sur le téléphone (`docs/socles/42_SORTIES_VOYAGES.md` §19.8, §24 ;
//! VOY-203 ; CV-39, CV-41). Lecture seule, sans migration.
//!
//! * **fiche** (`GET /voyages/{id}/appel/fiche`) : les étapes à appeler, les participants **attendus** (identifiants de
//!   participant, jamais de donnée de santé : elle reste au socle 34), leurs contacts d'urgence validés (trois au plus) et les
//!   adultes de la sortie. Réservée au porteur et aux encadrants de **cette** sortie ; sinon « introuvable » (pas d'oracle
//!   d'existence). Le téléphone la garde (chiffrée) jusqu'à la fin de la sortie et l'efface à la déconnexion.
//! * La **synchronisation** des appels saisis hors ligne (clé d'appareil, heure du geste) est la route
//!   `/voyages/{id}/appels-etape` du lot V6a (`voyages_appel_etape.rs`) : la fiche rend les mêmes identifiants.

use chrono::{DateTime, Utc};
use serde::Serialize;
use sqlx::FromRow;
use uuid::Uuid;

use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_repo::{charger_avec_acces, refus, tx};

/// États de la sortie où l'on fait l'appel.
const ETATS_APPEL: [&str; 2] = ["prete", "en_cours"];
const LIGNES_MAX: usize = 500;

/// Participants attendus à l'appel : miroir du port « en sortie » (`voyages_eleves_en_sortie`).
const ATTENDUS: &str = "((s.etat = 'prete' AND sp.etat IN ('inscrit','pret')) OR (s.etat = 'en_cours' AND sp.etat IN ('parti','parti_seul_autorise')))";

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct EtapeAppel {
    pub id: Uuid,
    pub ordre: i16,
    #[serde(rename = "type")]
    #[sqlx(rename = "type")]
    pub type_etape: String,
    pub debut: DateTime<Utc>,
    pub fin: Option<DateTime<Utc>>,
    pub lieu: Option<String>,
    pub appel_requis: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ContactUrgence {
    pub nom: String,
    pub prenom: Option<String>,
    pub relation: String,
    pub telephone: Option<String>,
    pub telephone_2: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ParticipantAppel {
    pub participant_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub contacts: Vec<ContactUrgence>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct AdulteAppel {
    pub nom: String,
    pub prenom: Option<String>,
    pub role: String,
    pub telephone: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FicheAppel {
    pub sortie_id: Uuid,
    pub titre: String,
    pub etat: String,
    pub debut: DateTime<Utc>,
    pub fin: DateTime<Utc>,
    pub point_rendez_vous: Option<String>,
    pub consignes_transport: Option<String>,
    pub etapes: Vec<EtapeAppel>,
    pub participants: Vec<ParticipantAppel>,
    pub adultes: Vec<AdulteAppel>,
    /// Instant de la fiche : le téléphone la garde jusqu'à la fin de la sortie.
    pub generee_le: DateTime<Utc>,
}

impl PgEnt {
    /// La fiche d'appel d'une sortie, pour le porteur et les encadrants de cette sortie seulement.
    pub async fn voyage_appel_fiche(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<FicheAppel, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !(acces.porteur || acces.encadrant) {
            return Err(introuvable());
        }
        if !ETATS_APPEL.contains(&s.etat.as_str()) {
            return Err(refus(
                RefusMetier::Conflit,
                "La fiche d'appel n'est disponible que pour une sortie prête ou en cours.",
            ));
        }
        let etapes = sqlx::query_as::<_, EtapeAppel>(
            "SELECT id, ordre, type, debut, fin, lieu, appel_requis FROM ent_sortie_etape
              WHERE etablissement_id = $1 AND sortie_id = $2 ORDER BY ordre LIMIT 200",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let attendus: Vec<(Uuid, Uuid, String, String)> = sqlx::query_as(&format!(
            "SELECT sp.id, sp.eleve_id, e.nom, e.prenom
               FROM ent_sortie_participant sp
               JOIN ent_sortie s ON s.etablissement_id = sp.etablissement_id AND s.id = sp.sortie_id
               JOIN ent_eleve e ON e.etablissement_id = sp.etablissement_id AND e.id = sp.eleve_id
              WHERE sp.etablissement_id = $1 AND sp.sortie_id = $2 AND {ATTENDUS}
              ORDER BY e.nom, e.prenom, sp.id LIMIT {LIGNES_MAX}"
        ))
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let eleves: Vec<Uuid> = attendus.iter().map(|x| x.1).collect();
        let contacts: Vec<(Uuid, String, Option<String>, String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT c.eleve_id, p.nom, p.prenom, c.relation, p.telephone, p.telephone_2
               FROM ent_eleve_contact_urgence c
               JOIN ent_personne p ON p.etablissement_id = c.etablissement_id AND p.id = c.personne_id
              WHERE c.etablissement_id = $1 AND c.eleve_id = ANY($2) AND c.statut = 'valide' AND p.fusionnee_dans IS NULL
              ORDER BY c.eleve_id, c.ordre, p.nom",
        )
        .bind(a.etablissement_id)
        .bind(&eleves)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let participants = attendus
            .into_iter()
            .map(|(participant_id, eleve, nom, prenom)| ParticipantAppel {
                participant_id,
                nom,
                prenom,
                contacts: contacts
                    .iter()
                    .filter(|c| c.0 == eleve)
                    .take(3)
                    .map(|c| ContactUrgence {
                        nom: c.1.clone(),
                        prenom: c.2.clone(),
                        relation: c.3.clone(),
                        telephone: c.4.clone(),
                        telephone_2: c.5.clone(),
                    })
                    .collect(),
            })
            .collect();
        let adultes = sqlx::query_as::<_, AdulteAppel>(
            "SELECT p.nom, p.prenom, se.role, p.telephone
               FROM ent_sortie_encadrant se
               JOIN ent_personne p ON p.etablissement_id = se.etablissement_id AND p.id = se.personne_id
              WHERE se.etablissement_id = $1 AND se.sortie_id = $2 AND se.role IN ('responsable','encadrant')
              ORDER BY se.role, p.nom LIMIT 200",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(FicheAppel {
            sortie_id: s.id,
            titre: s.titre,
            etat: s.etat,
            debut: s.debut,
            fin: s.fin,
            point_rendez_vous: s.point_rendez_vous,
            consignes_transport: s.consignes_transport,
            etapes,
            participants,
            adultes,
            generee_le: Utc::now(),
        })
    }
}
