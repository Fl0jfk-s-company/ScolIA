//! Campagnes de rendez-vous (socle 19, lot AG5) : ajouter d'un geste les professeurs d'une classe, voir les
//! élèves dont la famille n'a pris aucun rendez-vous et leur écrire. Droit d'organisateur de campagne.

use chrono::{Duration, NaiveDate, Utc};
use ent_events::{AggregateKind, MetierEventDraft};
use ent_types::agenda::{AjouterHotesClasse, CampagneVue, EleveSansRdv};
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use super::responsables_a_inviter;
use crate::notifications::{db, notifier_personne, EnvoiAPlanifier};
use crate::outbox::Publier;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Fenêtre d'emploi du temps qui dit qui enseigne à qui autour d'aujourd'hui.
const JOURS_COURS: i64 = 60;

/// Professeurs d'une classe : services, emploi du temps et équipe d'école (premier degré).
async fn profs_de_classe(
    conn: &mut PgConnection,
    etab: Uuid,
    classe: Uuid,
    jour: NaiveDate,
) -> Result<Vec<Uuid>, EntDbError> {
    sqlx::query_scalar(
        "SELECT DISTINCT u FROM (
            SELECT s.prof_user_id AS u FROM ent_edt_seance s
             WHERE s.etablissement_id = $1 AND s.classe_id = $2 AND s.jour BETWEEN $3 AND $4
               AND s.etat IN ('prevue', 'modifiee', 'ajoutee')
            UNION ALL
            SELECT c.prof_user_id FROM ent_edt_creneau c WHERE c.etablissement_id = $1 AND c.classe_id = $2
            UNION ALL
            SELECT v.prof_user_id FROM ent_service_enseignement v WHERE v.etablissement_id = $1 AND v.classe_id = $2 AND v.etat = 'ouvert'
            UNION ALL
            SELECT q.user_id FROM ent_ecole_classe_equipe q
             WHERE q.etablissement_id = $1 AND q.classe_id = $2 AND q.annule_le IS NULL
               AND q.fonction IN ('titulaire', 'remplacant', 'decloisonne', 'decharge')
               AND q.du <= $5 AND (q.au IS NULL OR q.au >= $5)
         ) t WHERE u IS NOT NULL",
    )
    .bind(etab)
    .bind(classe)
    .bind(jour - Duration::days(JOURS_COURS))
    .bind(jour + Duration::days(JOURS_COURS))
    .bind(jour)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)
}

/// Élèves présents des classes des hôtes, sans aucun rendez-vous actif dans la campagne.
async fn sans_rdv(
    conn: &mut PgConnection,
    etab: Uuid,
    campagne: Uuid,
    jour: NaiveDate,
) -> Result<Vec<EleveSansRdv>, EntDbError> {
    let hotes: Vec<Uuid> = sqlx::query_scalar("SELECT user_id FROM ent_agenda_campagne_hote WHERE etablissement_id = $1 AND campagne_id = $2")
        .bind(etab)
        .bind(campagne)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    let classes: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT c.id FROM ent_classe c WHERE c.etablissement_id = $1 AND c.archivee_le IS NULL AND (
            EXISTS (SELECT 1 FROM ent_edt_seance s WHERE s.etablissement_id = c.etablissement_id AND s.classe_id = c.id
                      AND s.prof_user_id = ANY($2) AND s.jour BETWEEN $3 AND $4 AND s.etat IN ('prevue', 'modifiee', 'ajoutee'))
         OR EXISTS (SELECT 1 FROM ent_service_enseignement v WHERE v.etablissement_id = c.etablissement_id AND v.classe_id = c.id AND v.etat = 'ouvert' AND v.prof_user_id = ANY($2))
         OR EXISTS (SELECT 1 FROM ent_edt_creneau k WHERE k.etablissement_id = c.etablissement_id AND k.classe_id = c.id AND k.prof_user_id = ANY($2))
         OR EXISTS (SELECT 1 FROM ent_ecole_classe_equipe q WHERE q.etablissement_id = c.etablissement_id AND q.classe_id = c.id
                      AND q.user_id = ANY($2) AND q.annule_le IS NULL AND q.fonction IN ('titulaire', 'remplacant', 'decloisonne', 'decharge')
                      AND q.du <= $5 AND (q.au IS NULL OR q.au >= $5)))",
    )
    .bind(etab)
    .bind(&hotes)
    .bind(jour - Duration::days(JOURS_COURS))
    .bind(jour + Duration::days(JOURS_COURS))
    .bind(jour)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let classes: Vec<Uuid> = classes.into_iter().map(|c| c.0).collect();
    let lignes: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT DISTINCT ON (c.libelle, e.nom, e.prenom, e.id) e.id, e.prenom || ' ' || e.nom, c.libelle
           FROM ent_eleve e
           JOIN ent_affectation a ON a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id AND a.classe_id = ANY($2)
                AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3)
           JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
          WHERE e.etablissement_id = $1 AND e.status = 'actif' AND e.fusionne_dans IS NULL
            AND (e.date_sortie IS NULL OR e.date_sortie > $3)
            AND NOT EXISTS (SELECT 1 FROM ent_agenda_campagne_creneau k
                              JOIN ent_agenda_rdv r ON r.etablissement_id = k.etablissement_id AND r.id = k.rdv_id
                             WHERE k.etablissement_id = e.etablissement_id AND k.campagne_id = $4 AND r.eleve_id = e.id
                               AND r.statut IN ('confirme', 'honore', 'non_venu'))
          ORDER BY c.libelle, e.nom, e.prenom, e.id LIMIT 2000",
    )
    .bind(etab)
    .bind(&classes)
    .bind(jour)
    .bind(campagne)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(lignes
        .into_iter()
        .map(|(eleve_id, nom, classe)| EleveSansRdv {
            eleve_id,
            nom,
            classe,
        })
        .collect())
}

impl PgEnt {
    /// Ajoute comme hôtes tous les professeurs d'une classe qui ne le sont pas encore. Rend la campagne à jour.
    pub async fn agenda_campagne_ajouter_hotes_classe(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        h: AjouterHotesClasse,
    ) -> Result<CampagneVue, EntDbError> {
        self.campagne_droit(a).await?;
        let e = a.etablissement_id;
        let jour = self.aujourdhui_etablissement(e).await?;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let profs = profs_de_classe(&mut tx, e, h.classe_id, jour).await?;
        tx.commit().await.map_err(db)?;
        if profs.is_empty() {
            return Err(EntDbError::ConflitDossier(
                "aucun professeur trouvé pour cette classe à l'emploi du temps",
            ));
        }
        for user_id in profs {
            let r = self
                .agenda_campagne_ajouter_hote(
                    a,
                    id,
                    ent_types::agenda::AjouterHoteCampagne {
                        user_id,
                        salle_id: None,
                        modalite: h.modalite.clone(),
                    },
                )
                .await;
            match r {
                // Déjà hôte, ou compte qui n'est plus du personnel : on passe au suivant.
                Ok(_)
                | Err(EntDbError::ConflitDossier("cet hôte fait déjà partie de la campagne"))
                | Err(EntDbError::Domain(domain_eleve::DomainError::NotFound)) => {}
                Err(err) => return Err(err),
            }
        }
        self.agenda_campagne_lire(a, id).await
    }

    /// Élèves des classes des hôtes dont aucun rendez-vous n'est pris. Les fiches protégées restent invisibles.
    pub async fn agenda_campagne_sans_rdv(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<Vec<EleveSansRdv>, EntDbError> {
        self.campagne_droit(a).await?;
        let e = a.etablissement_id;
        let jour = self.aujourdhui_etablissement(e).await?;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        self.agenda_campagne_lire(a, id).await?;
        let mut l = sans_rdv(&mut tx, e, id, jour).await?;
        tx.commit().await.map_err(db)?;
        self.retirer_eleves_caches(e, a.user_id, a.role, &mut l, |x| x.eleve_id)
            .await?;
        Ok(l)
    }

    /// Écrit aux responsables des élèves sans rendez-vous (campagne ouverte ; une fois par jour au plus). Rend le
    /// nombre de personnes prévenues.
    pub async fn agenda_campagne_relancer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<usize, EntDbError> {
        self.campagne_droit(a).await?;
        let e = a.etablissement_id;
        let campagne = self.agenda_campagne_lire(a, id).await?;
        if campagne.statut != "ouverte" {
            return Err(EntDbError::ConflitDossier(
                "la campagne n'est pas ouverte : rien à proposer aux familles",
            ));
        }
        let jour = self.aujourdhui_etablissement(e).await?;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let eleves = sans_rdv(&mut tx, e, id, jour).await?;
        if eleves.is_empty() {
            return Ok(0);
        }
        let evt = tx
            .publier(MetierEventDraft {
                etablissement_id: e,
                type_name: "agenda.campagne_modifiee".to_string(),
                aggregate: AggregateKind::AgendaCampagne,
                aggregate_id: id,
                eleve_id: None,
                payload: json!({ "campagne_id": id }),
                actor_user_id: Some(a.user_id.to_string()),
            })
            .await?;
        let corps = format!(
            "La prise de rendez-vous « {} » est ouverte et vous n'en avez pas encore pris.",
            campagne.nom
        );
        let mut n = 0;
        for x in eleves {
            let inv = responsables_a_inviter(&mut tx, e, x.eleve_id, None).await?;
            for user in inv.participants {
                notifier_personne(
                    &mut tx,
                    EnvoiAPlanifier {
                        etablissement_id: e,
                        user_id: user,
                        kind: "rendezvous_campagne_relance",
                        titre: "Rendez-vous à prendre",
                        corps: &corps,
                        eleve_id: Some(x.eleve_id),
                        notification_id: None,
                        source_type: "evenement",
                        source_id: id,
                        cle_dedup: format!("campagne:{id}:relance:{jour}:{}:{user}", x.eleve_id),
                        droit_requis: Some("lien"),
                        regroupable: false,
                        canaux_voulus: &["push", "email"],
                    },
                    evt.id,
                    Utc::now(),
                )
                .await?;
                n += 1;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(n)
    }
}
