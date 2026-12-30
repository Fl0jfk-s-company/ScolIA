//! Socle 38 examens, lot EX6 (allégé) : le jour de l'épreuve (`38_EXAMENS.md` §11.1, §11.2, §11.5 ; EXA-221 à 227, R-EX17, R-EX18).
//! Migration 2765.
//!
//! - **Appel de salle** : la liste de la salle (nom, table, pointage, mesures du candidat par code), pour la gestion et pour les
//!   personnes affectées à la salle (surveillant, responsable). Jamais le motif d'une mesure (R-EX12).
//! - **Émargement** : présent, retard, absent, abandon ; sortie définitive avec copie rendue. Un **absent** émet aussitôt
//!   `examens.absent_epreuve` rattaché à l'élève, pour la vie scolaire (R-EX18, délai de 15 minutes tenu par l'immédiateté).
//! - **Incidents** : signalés par la gestion ou une personne de la salle, clos par la gestion ; faits seulement, aucun diagnostic.
//! - **Mes convocations** : l'élève et ses titulaires voient épreuve, heure, salle, table, matériel et leurs mesures ; une épreuve
//!   modifiée depuis sa création est marquée `modifiee` (R-EX17). Le candidat sans place n'a pas encore de convocation.
//!
//! Choix par défaut (D-069) : l'envoi de la convocation en document (7) et l'avis ciblé (8) arrivent avec ces socles ; la saisie
//! hors ligne sur mobile et les fraudes (EX9) sont des lots à part.

use chrono::{DateTime, Duration, Utc};
use ent_events::{AggregateKind, MetierEventDraft};
use serde::{Deserialize, Serialize};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::examens_ex1::exa_evenement;
use crate::outbox::Publier;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const EMARGEMENT: &str = "examens.emargement";
    pub const ABSENT_EPREUVE: &str = "examens.absent_epreuve";
    pub const INCIDENT: &str = "examens.incident";
}

const STATUTS: [&str; 3] = ["present", "retard", "absent"];
const NATURES: [&str; 6] = [
    "malaise",
    "sortie",
    "materiel",
    "sujet_errone",
    "alerte",
    "autre",
];

#[derive(Debug, Clone, Deserialize)]
pub struct Emargement {
    /// `present`, `retard` ou `absent`.
    pub statut: String,
    /// Heure d'arrivée ; absente : maintenant. Obligatoire de fait pour un retard.
    pub heure: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Sortie {
    /// Absente : maintenant.
    pub heure: Option<DateTime<Utc>>,
    pub copie_rendue: bool,
    /// Abandon : le candidat quitte l'épreuve sans la terminer.
    #[serde(default)]
    pub abandon: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct NouvelIncident {
    pub salle_epreuve_id: Option<Uuid>,
    pub nature: String,
    pub description: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneAppel {
    pub candidat_id: Uuid,
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub numero_table: i16,
    pub statut: Option<String>,
    pub arrive_le: Option<DateTime<Utc>>,
    pub sortie_le: Option<DateTime<Utc>>,
    pub copie_rendue: bool,
    /// Codes des mesures appliquées (« tiers_temps »…), jamais leur motif.
    pub mesures: Vec<String>,
    /// Arrivé après le retard admis par l'établissement : le surveillant et la gestion décident de la suite.
    pub retard_hors_delai: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct IncidentVue {
    pub id: Uuid,
    pub epreuve_id: Uuid,
    pub salle_epreuve_id: Option<Uuid>,
    pub nature: String,
    pub description: String,
    pub signale_par: Uuid,
    pub signale_le: DateTime<Utc>,
    pub clos_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Convocation {
    pub candidat_id: Uuid,
    pub eleve_id: Uuid,
    pub epreuve_id: Uuid,
    pub libelle: String,
    pub debut: DateTime<Utc>,
    pub duree_minutes: i16,
    pub salle: String,
    pub numero_table: i16,
    pub materiel: Option<String>,
    /// R-EX17 : l'épreuve a été modifiée depuis sa première publication.
    pub modifiee: bool,
    pub mesures: Vec<String>,
}

fn erreur_garde(e: sqlx::Error) -> EntDbError {
    if let sqlx::Error::Database(d) = &e {
        if d.code().as_deref() == Some("23514") {
            return refus(RefusMetier::Conflit, "L'épreuve est annulée, le candidat est retiré ou exempté, ou le pointage est incohérent.");
        }
        if d.is_foreign_key_violation() {
            return introuvable();
        }
    }
    db(e)
}

impl PgEnt {
    /// La gestion, ou une personne affectée à la salle (surveillance ou responsable) : sinon `Forbidden`.
    pub(crate) async fn exa_salle_ou_gestion(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        salle: Uuid,
    ) -> Result<(), EntDbError> {
        match self.exa_gestion(etab, acteur, role).await {
            Ok(()) => return Ok(()),
            Err(EntDbError::Forbidden) => {}
            Err(e) => return Err(e),
        }
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_exa_salle s WHERE s.etablissement_id = $1 AND s.id = $3 AND (s.responsable_user_id = $2
                 OR EXISTS (SELECT 1 FROM ent_exa_surveillance x WHERE x.etablissement_id = s.etablissement_id AND x.salle_epreuve_id = s.id AND x.user_id = $2)))")
            .bind(etab).bind(acteur).bind(salle).fetch_one(conn).await.map_err(db)?;
        if ok {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Appel de la salle : candidats placés, pointage, mesures par code.
    pub async fn examens_appel_salle_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        salle: Uuid,
    ) -> Result<Vec<LigneAppel>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        self.exa_salle_ou_gestion(&mut tx, etab, acteur, role, salle)
            .await?;
        let l: Vec<(Uuid, Uuid, String, String, i16, Option<String>, Option<DateTime<Utc>>, Option<DateTime<Utc>>, Option<bool>)> = sqlx::query_as(
            "SELECT c.id, c.eleve_id, e.nom, e.prenom, p.numero_table, g.statut, g.arrive_le, g.sortie_le, g.copie_rendue
               FROM ent_exa_place p
               JOIN ent_exa_candidat c ON c.etablissement_id = p.etablissement_id AND c.id = p.candidat_id AND c.retire_le IS NULL AND c.statut = 'inscrit'
               JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
               LEFT JOIN ent_exa_emargement g ON g.etablissement_id = c.etablissement_id AND g.candidat_id = c.id
              WHERE p.etablissement_id = $1 AND p.salle_epreuve_id = $2 ORDER BY p.numero_table LIMIT 600")
            .bind(etab).bind(salle).fetch_all(&mut *tx).await.map_err(db)?;
        let ids: Vec<Uuid> = l.iter().map(|x| x.0).collect();
        let mesures = mesures_par_candidat(&mut tx, etab, &ids).await?;
        let limite: Option<DateTime<Utc>> = sqlx::query_scalar(
            "SELECT e.debut + make_interval(mins => COALESCE((SELECT retard_admission_minutes FROM ent_exa_regle WHERE etablissement_id = $1), 60)::int)
               FROM ent_exa_salle s JOIN ent_exa_epreuve e ON e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id
              WHERE s.etablissement_id = $1 AND s.id = $2")
            .bind(etab).bind(salle).fetch_optional(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    candidat_id,
                    eleve_id,
                    nom,
                    prenom,
                    numero_table,
                    statut,
                    arrive_le,
                    sortie_le,
                    copie,
                )| LigneAppel {
                    mesures: mesures
                        .iter()
                        .filter(|m| m.0 == candidat_id)
                        .map(|m| m.1.clone())
                        .collect(),
                    retard_hors_delai: arrive_le.zip(limite).is_some_and(|(a, l)| a > l),
                    candidat_id,
                    eleve_id,
                    nom,
                    prenom,
                    numero_table,
                    statut,
                    arrive_le,
                    sortie_le,
                    copie_rendue: copie.unwrap_or(false),
                },
            )
            .collect())
    }

    /// Pointe un candidat (EXA-223). Rejouable ; un absent devient présent par correction. Un absent est signalé à la vie scolaire.
    pub async fn examens_emarger_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        candidat: Uuid,
        e: Emargement,
    ) -> Result<(), EntDbError> {
        if !STATUTS.contains(&e.statut.as_str()) {
            return Err(refus(
                RefusMetier::Invalide,
                "Pointage inconnu : présent, retard ou absent.",
            ));
        }
        if e.statut == "retard" && e.heure.is_none() {
            return Err(refus(
                RefusMetier::Invalide,
                "Indiquez l'heure d'arrivée du retardataire.",
            ));
        }
        let now = Utc::now();
        if e.heure.is_some_and(|h| h > now + Duration::minutes(5)) {
            return Err(refus(
                RefusMetier::Invalide,
                "L'heure ne peut pas être dans le futur.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (epreuve, eleve, salle) = place_du_candidat(&mut tx, etab, candidat).await?;
        self.exa_salle_ou_gestion(&mut tx, etab, acteur, role, salle)
            .await?;
        let arrive = if e.statut == "absent" {
            None
        } else {
            Some(e.heure.unwrap_or(now))
        };
        let deja_absent: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_exa_emargement WHERE etablissement_id = $1 AND candidat_id = $2 AND statut = 'absent')")
            .bind(etab).bind(candidat).fetch_one(&mut *tx).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_exa_emargement (id, etablissement_id, candidat_id, statut, arrive_le, saisi_par) VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (etablissement_id, candidat_id) DO UPDATE SET statut = EXCLUDED.statut, arrive_le = EXCLUDED.arrive_le,
                 sortie_le = CASE WHEN EXCLUDED.statut = 'absent' THEN NULL ELSE ent_exa_emargement.sortie_le END,
                 copie_rendue = CASE WHEN EXCLUDED.statut = 'absent' THEN false ELSE ent_exa_emargement.copie_rendue END,
                 saisi_par = EXCLUDED.saisi_par, saisi_le = now()")
            .bind(Uuid::new_v4()).bind(etab).bind(candidat).bind(&e.statut).bind(arrive).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::EMARGEMENT, epreuve, acteur).await?;
        // Repointer « absent » un candidat déjà absent ne prévient pas la vie scolaire une seconde fois.
        if e.statut == "absent" && !deja_absent {
            (*tx)
                .publier(MetierEventDraft {
                    etablissement_id: etab,
                    type_name: types::ABSENT_EPREUVE.to_string(),
                    aggregate: AggregateKind::Examen,
                    aggregate_id: epreuve,
                    eleve_id: Some(eleve),
                    payload: serde_json::json!({ "id": epreuve, "candidat_id": candidat }),
                    actor_user_id: Some(acteur.to_string()),
                })
                .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Sortie définitive d'un candidat présent ou en retard : heure, copie rendue, abandon éventuel (EXA-224).
    pub async fn examens_sortie_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        candidat: Uuid,
        s: Sortie,
    ) -> Result<(), EntDbError> {
        let now = Utc::now();
        if s.heure.is_some_and(|h| h > now + Duration::minutes(5)) {
            return Err(refus(
                RefusMetier::Invalide,
                "L'heure ne peut pas être dans le futur.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (epreuve, _, salle) = place_du_candidat(&mut tx, etab, candidat).await?;
        self.exa_salle_ou_gestion(&mut tx, etab, acteur, role, salle)
            .await?;
        let n = sqlx::query(
            "UPDATE ent_exa_emargement SET sortie_le = $3, copie_rendue = $4, statut = CASE WHEN $5 THEN 'abandon' ELSE statut END, saisi_par = $6, saisi_le = now()
              WHERE etablissement_id = $1 AND candidat_id = $2 AND statut <> 'absent'")
            .bind(etab).bind(candidat).bind(s.heure.unwrap_or(now)).bind(s.copie_rendue).bind(s.abandon).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            return Err(refus(
                RefusMetier::Conflit,
                "Ce candidat n'est pas pointé présent.",
            ));
        }
        exa_evenement(&mut tx, etab, types::EMARGEMENT, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Signale un incident (EXA-226) : la gestion, ou une personne affectée à la salle visée.
    pub async fn examens_incident_signaler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
        n: NouvelIncident,
    ) -> Result<Uuid, EntDbError> {
        if !NATURES.contains(&n.nature.as_str()) {
            return Err(refus(RefusMetier::Invalide, "Nature d'incident inconnue."));
        }
        let desc = n.description.trim();
        if desc.is_empty() || desc.chars().count() > 600 {
            return Err(refus(
                RefusMetier::Invalide,
                "Décrivez les faits en 600 caractères au plus.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_exa_epreuve WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(epreuve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !ok {
            return Err(introuvable());
        }
        match n.salle_epreuve_id {
            Some(s) => {
                let de_l_epreuve: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exa_salle WHERE etablissement_id = $1 AND id = $2 AND epreuve_id = $3)")
                    .bind(etab).bind(s).bind(epreuve).fetch_one(&mut *tx).await.map_err(db)?;
                if !de_l_epreuve {
                    return Err(introuvable());
                }
                self.exa_salle_ou_gestion(&mut tx, etab, acteur, role, s)
                    .await?;
            }
            None => self.exa_gestion(etab, acteur, role).await?,
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_exa_incident (id, etablissement_id, epreuve_id, salle_epreuve_id, nature, description, signale_par) VALUES ($1, $2, $3, $4, $5, $6, $7)")
            .bind(id).bind(etab).bind(epreuve).bind(n.salle_epreuve_id).bind(&n.nature).bind(desc).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::INCIDENT, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// EXA-229 : épreuve interrompue dans une salle, le temps perdu est rendu : la fin prévue de la salle recule et l'incident
    /// en garde la trace. La gestion ou une personne affectée à la salle, de 1 à 120 minutes à la fois.
    pub async fn examens_temps_compenser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        salle: Uuid,
        minutes: i32,
        motif: &str,
    ) -> Result<(), EntDbError> {
        let motif = motif.trim();
        if !(1..=120).contains(&minutes) || motif.is_empty() || motif.chars().count() > 400 {
            return Err(refus(
                RefusMetier::Invalide,
                "Indiquez de 1 à 120 minutes et le motif de l'interruption.",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let epreuve: Uuid = sqlx::query_scalar(
            "SELECT s.epreuve_id FROM ent_exa_salle s JOIN ent_exa_epreuve e ON e.etablissement_id = s.etablissement_id AND e.id = s.epreuve_id AND e.etat = 'prevue'
              WHERE s.etablissement_id = $1 AND s.id = $2 FOR NO KEY UPDATE OF s")
            .bind(etab).bind(salle).fetch_optional(&mut *tx).await.map_err(db)?.ok_or_else(introuvable)?;
        self.exa_salle_ou_gestion(&mut tx, etab, acteur, role, salle)
            .await?;
        sqlx::query("UPDATE ent_exa_salle SET fin_prevue = fin_prevue + make_interval(mins => $3) WHERE etablissement_id = $1 AND id = $2")
            .bind(etab).bind(salle).bind(minutes).execute(&mut *tx).await.map_err(erreur_garde)?;
        sqlx::query("INSERT INTO ent_exa_incident (id, etablissement_id, epreuve_id, salle_epreuve_id, nature, description, signale_par) VALUES ($1, $2, $3, $4, 'alerte', $5, $6)")
            .bind(Uuid::new_v4()).bind(etab).bind(epreuve).bind(salle).bind(format!("Interruption : {minutes} min rendues. {motif}")).bind(acteur)
            .execute(&mut *tx).await.map_err(erreur_garde)?;
        exa_evenement(&mut tx, etab, types::INCIDENT, epreuve, acteur).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Clôt un incident (gestion) ; une seule fois.
    pub async fn examens_incident_clore_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let epreuve: Option<Uuid> = sqlx::query_scalar("SELECT epreuve_id FROM ent_exa_incident WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE")
            .bind(etab).bind(id).fetch_optional(&mut *tx).await.map_err(db)?;
        epreuve.ok_or_else(introuvable)?;
        let n = sqlx::query("UPDATE ent_exa_incident SET clos_par = $3, clos_le = now() WHERE etablissement_id = $1 AND id = $2 AND clos_le IS NULL")
            .bind(etab).bind(id).bind(acteur).execute(&mut *tx).await.map_err(erreur_garde)?.rows_affected();
        if n == 0 {
            return Err(refus(RefusMetier::Conflit, "Cet incident est déjà clos."));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Incidents d'une épreuve (gestion), les plus récents d'abord.
    pub async fn examens_incidents_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        epreuve: Uuid,
    ) -> Result<Vec<IncidentVue>, EntDbError> {
        self.exa_gestion(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, Option<Uuid>, String, String, Uuid, DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT id, epreuve_id, salle_epreuve_id, nature, description, signale_par, signale_le, clos_le FROM ent_exa_incident
              WHERE etablissement_id = $1 AND epreuve_id = $2 ORDER BY signale_le DESC, id LIMIT 500")
            .bind(etab).bind(epreuve).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    id,
                    epreuve_id,
                    salle_epreuve_id,
                    nature,
                    description,
                    signale_par,
                    signale_le,
                    clos_le,
                )| IncidentVue {
                    id,
                    epreuve_id,
                    salle_epreuve_id,
                    nature,
                    description,
                    signale_par,
                    signale_le,
                    clos_le,
                },
            )
            .collect())
    }

    /// Convocations de l'élève connecté ou des enfants du titulaire connecté (EXA-220) : épreuves prévues à venir (depuis la veille),
    /// avec place. Les mesures sont celles du candidat lui-même (R-EX12) ; aucun motif, aucune autre personne.
    pub async fn examens_mes_convocations_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<Convocation>, EntDbError> {
        let eleves: Vec<Uuid> = match ent_auth::Role::parse(role) {
            Some(ent_auth::Role::Parent) => {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let v = eleves_convoques_du_titulaire(&mut tx, etab, acteur).await?;
                tx.commit().await.map_err(db)?;
                v
            }
            Some(ent_auth::Role::Eleve) => {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let v: Vec<Uuid> = sqlx::query_scalar("SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2").bind(etab).bind(acteur).fetch_all(&mut *tx).await.map_err(db)?;
                tx.commit().await.map_err(db)?;
                v
            }
            _ => return Err(EntDbError::Forbidden),
        };
        if eleves.is_empty() {
            return Ok(vec![]);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(Uuid, Uuid, Uuid, String, DateTime<Utc>, i16, String, i16, Option<String>, i32)> = sqlx::query_as(
            "SELECT c.id, c.eleve_id, ep.id, ep.libelle, ep.debut, ep.duree_minutes, r.libelle, p.numero_table, ep.materiel, ep.version
               FROM ent_exa_candidat c
               JOIN ent_exa_epreuve ep ON ep.etablissement_id = c.etablissement_id AND ep.id = c.epreuve_id AND ep.etat = 'prevue'
               JOIN ent_exa_place p ON p.etablissement_id = c.etablissement_id AND p.candidat_id = c.id
               JOIN ent_exa_salle s ON s.etablissement_id = p.etablissement_id AND s.id = p.salle_epreuve_id
               JOIN ent_salle r ON r.etablissement_id = s.etablissement_id AND r.id = s.salle_id
              WHERE c.etablissement_id = $1 AND c.eleve_id = ANY($2) AND c.retire_le IS NULL AND c.statut = 'inscrit' AND s.fin_prevue >= now() - interval '1 day'
              ORDER BY ep.debut, c.id LIMIT 200")
            .bind(etab).bind(&eleves).fetch_all(&mut *tx).await.map_err(db)?;
        let ids: Vec<Uuid> = l.iter().map(|x| x.0).collect();
        let mesures = mesures_par_candidat(&mut tx, etab, &ids).await?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    candidat_id,
                    eleve_id,
                    epreuve_id,
                    libelle,
                    debut,
                    duree_minutes,
                    salle,
                    numero_table,
                    materiel,
                    version,
                )| Convocation {
                    mesures: mesures
                        .iter()
                        .filter(|m| m.0 == candidat_id)
                        .map(|m| m.1.clone())
                        .collect(),
                    candidat_id,
                    eleve_id,
                    epreuve_id,
                    libelle,
                    debut,
                    duree_minutes,
                    salle,
                    numero_table,
                    materiel,
                    modifiee: version > 1,
                },
            )
            .collect())
    }
}

/// Enfants dont le titulaire lit convocations et passages : mêmes critères que l'envoi (`notif_modules::comptes_convoques`),
/// sauf « sollicitable », car un parent « ne pas solliciter » garde le droit de lire.
pub(crate) async fn eleves_convoques_du_titulaire(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT l.eleve_id FROM ent_eleve_lien_famille l
           JOIN ent_eleve m ON m.etablissement_id = l.etablissement_id AND m.id = l.eleve_id
          WHERE l.etablissement_id = $1 AND l.user_id = $2 AND l.autorite_parentale
            AND (NOT coalesce(ent_eleve_est_majeur(m.date_naissance, m.date_naissance_precision, m.date_naissance_statut,
                                                   ent_aujourdhui_etab($1)), false)
                 OR coalesce((SELECT r.copie_convocation_majeur FROM ent_exa_regle r WHERE r.etablissement_id = $1), true))")
        .bind(etab).bind(acteur).fetch_all(conn).await.map_err(db)
}

/// (épreuve, élève, salle d'épreuve) d'un candidat inscrit **placé** ; sinon introuvable ou refus.
async fn place_du_candidat(
    conn: &mut PgConnection,
    etab: Uuid,
    candidat: Uuid,
) -> Result<(Uuid, Uuid, Uuid), EntDbError> {
    let r: Option<(Uuid, Uuid, Option<Uuid>)> = sqlx::query_as(
        "SELECT c.epreuve_id, c.eleve_id, p.salle_epreuve_id FROM ent_exa_candidat c
           LEFT JOIN ent_exa_place p ON p.etablissement_id = c.etablissement_id AND p.candidat_id = c.id
          WHERE c.etablissement_id = $1 AND c.id = $2")
        .bind(etab).bind(candidat).fetch_optional(conn).await.map_err(db)?;
    let (epreuve, eleve, salle) = r.ok_or_else(introuvable)?;
    let salle =
        salle.ok_or_else(|| refus(RefusMetier::Conflit, "Ce candidat n'a pas encore de place."))?;
    Ok((epreuve, eleve, salle))
}

/// (candidat, code de mesure) pour une liste de candidats.
async fn mesures_par_candidat(
    conn: &mut PgConnection,
    etab: Uuid,
    candidats: &[Uuid],
) -> Result<Vec<(Uuid, String)>, EntDbError> {
    if candidats.is_empty() {
        return Ok(vec![]);
    }
    sqlx::query_as("SELECT m.candidat_id, r.code FROM ent_exa_mesure_application m JOIN ent_exa_mesure_ref r ON r.etablissement_id = m.etablissement_id AND r.id = m.mesure_ref_id
                     WHERE m.etablissement_id = $1 AND m.candidat_id = ANY($2) ORDER BY m.candidat_id, r.code")
        .bind(etab).bind(candidats).fetch_all(conn).await.map_err(db)
}
