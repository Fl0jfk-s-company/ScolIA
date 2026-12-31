//! Socle 43, PS7 (places avancées) : places réservées par la direction et place libérée proposée avec un délai.
//! PS6 (argent, lecture seule) : état mensuel des sommes à facturer et heures des intervenants.

use chrono::{Duration, NaiveDate};
use ent_auth::Action;
use serde::Serialize;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::dossier_personnes::aujourdhui_tx;
use crate::periscolaire::{activite_tx, journal_tx, placer_tx, LigneActivite};
use crate::personnels::{conflit, db, ecriture, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, Serialize)]
pub struct PlacesReservees {
    pub reservees: i16,
    pub utilisees: i64,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct LigneFacturation {
    pub activite: String,
    pub mois: NaiveDate,
    pub lignes: i64,
    pub total_centimes: i64,
    pub annulees: i64,
}

#[derive(Debug, Clone, Serialize, sqlx::FromRow)]
pub struct HeuresIntervenant {
    pub agent_id: Uuid,
    pub nom: String,
    pub seances: i64,
    pub minutes: i64,
}

/// Places hors réserve déjà prises : les inscrits et les places proposées qui attendent une réponse.
pub(crate) async fn places_prises_tx(conn: &mut PgConnection, etab: Uuid, activite: Uuid) -> Result<i64, EntDbError> {
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_per_inscription WHERE etablissement_id = $1 AND activite_id = $2
            AND NOT sur_reserve AND (etat = 'inscrit' OR (etat = 'attente' AND propose_jusqu_au IS NOT NULL))",
    )
    .bind(etab)
    .bind(activite)
    .fetch_one(conn)
    .await
    .map_err(db)
}

pub(crate) async fn reservees_tx(conn: &mut PgConnection, etab: Uuid, activite: Uuid) -> Result<i16, EntDbError> {
    sqlx::query_scalar("SELECT places_reservees FROM ent_per_activite WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(activite)
        .fetch_one(conn)
        .await
        .map_err(db)
}

pub(crate) async fn delai_attente_tx(conn: &mut PgConnection, etab: Uuid) -> Result<i16, EntDbError> {
    let d: Option<i16> = sqlx::query_scalar("SELECT delai_jours FROM ent_per_reglage_attente WHERE etablissement_id = $1")
        .bind(etab)
        .fetch_optional(conn)
        .await
        .map_err(db)?;
    Ok(d.unwrap_or(0))
}

/// Propose la place au premier de la liste qui n'a pas déjà une proposition. Rend l'inscription concernée.
pub(crate) async fn proposer_suivante_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    a: &LigneActivite,
    delai: i16,
    actor: Option<Uuid>,
) -> Result<Option<Uuid>, EntDbError> {
    let Some(places) = a.places else { return Ok(None) };
    let libres = i64::from(places) - i64::from(reservees_tx(&mut *conn, etab, a.id).await?) - places_prises_tx(&mut *conn, etab, a.id).await?;
    if a.etat != "ouverte" || libres <= 0 {
        return Ok(None);
    }
    let suivant: Option<(Uuid, Uuid)> = sqlx::query_as(
        "SELECT id, eleve_id FROM ent_per_inscription
          WHERE etablissement_id = $1 AND activite_id = $2 AND etat = 'attente' AND propose_jusqu_au IS NULL
          ORDER BY rang_attente, created_at, id LIMIT 1",
    )
    .bind(etab)
    .bind(a.id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((id, eleve)) = suivant else { return Ok(None) };
    let limite = aujourdhui_tx(&mut *conn, etab).await? + Duration::days(i64::from(delai));
    sqlx::query("UPDATE ent_per_inscription SET propose_jusqu_au = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(id)
        .bind(limite)
        .execute(&mut *conn)
        .await
        .map_err(ecriture)?;
    let payload = serde_json::json!({ "inscription_id": id, "activite_id": a.id, "jusqu_au": limite });
    journal_tx(&mut *conn, etab, Some(eleve), "activite_place_proposee", "Place proposée depuis la liste d'attente", payload, actor).await?;
    crate::periscolaire_suites::prevenir_familles_tx(
        &mut *conn,
        etab,
        &[eleve],
        // Une nouvelle proposition (autre date limite) est un nouvel avis.
        crate::notif_modules::uuid_stable(&format!("per-proposee:{id}:{limite}")),
        "periscolaire.place_proposee",
        "Une place s'est libérée",
        &format!(
            "Une place est proposée à votre enfant pour « {} ». Confirmez-la avant le {} dans l'espace périscolaire.",
            a.libelle,
            limite.format("%d/%m/%Y")
        ),
    )
    .await?;
    Ok(Some(id))
}

impl PgEnt {
    pub async fn places_reservees_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, activite: Uuid, nouveau: Option<i16>) -> Result<PlacesReservees, EntDbError> {
        let action = if nouveau.is_some() { Action::PeriscolaireGerer } else { Action::PeriscolaireLire };
        self.exiger_personnels(etab, actor, role, action).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a = activite_tx(&mut tx, etab, activite, nouveau.is_some()).await?;
        let utilisees: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_per_inscription WHERE etablissement_id = $1 AND activite_id = $2 AND sur_reserve AND etat = 'inscrit'",
        )
        .bind(etab)
        .bind(activite)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(n) = nouveau {
            let max = a.places.map_or(0, i64::from);
            if i64::from(n) < utilisees || i64::from(n) > max {
                return Err(invalide("Entre le nombre de places réservées déjà prises et le nombre de places de l'activité."));
            }
            sqlx::query("UPDATE ent_per_activite SET places_reservees = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(activite)
                .bind(n)
                .execute(&mut *tx)
                .await
                .map_err(ecriture)?;
        }
        let reservees = reservees_tx(&mut tx, etab, activite).await?;
        tx.commit().await.map_err(db)?;
        Ok(PlacesReservees { reservees, utilisees })
    }

    /// La direction donne une place réservée à une demande en attente, sans motif.
    pub async fn attribuer_place_reservee_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, inscription: Uuid) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT activite_id, eleve_id, etat FROM ent_per_inscription WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(inscription)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (activite, eleve, etat) = l.ok_or_else(introuvable)?;
        let a = activite_tx(&mut tx, etab, activite, true).await?;
        if etat != "attente" {
            return Err(conflit("Seule une demande en attente reçoit une place réservée."));
        }
        let prises: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_per_inscription WHERE etablissement_id = $1 AND activite_id = $2 AND sur_reserve AND etat = 'inscrit'",
        )
        .bind(etab)
        .bind(activite)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if prises >= i64::from(reservees_tx(&mut tx, etab, activite).await?) {
            return Err(conflit("Aucune place réservée n'est libre."));
        }
        // L'accord des titulaires et le reste du dossier s'appliquent comme pour toute inscription.
        let regle = crate::periscolaire_regles::regle_placement_tx(self, &mut tx, etab, activite, eleve).await?;
        if regle.accord_manquant {
            return Err(conflit("L'accord des responsables manque encore."));
        }
        sqlx::query("UPDATE ent_per_inscription SET etat = 'inscrit', sur_reserve = true, rang_attente = NULL, propose_jusqu_au = NULL WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(inscription)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        if let Some(m) = a.tarif_centimes.filter(|m| *m > 0 && regle.facturer) {
            sqlx::query(
                "INSERT INTO ent_per_a_facturer (id, etablissement_id, inscription_id, activite_id, eleve_id, montant_centimes)
                 VALUES ($1, $2, $3, $4, $5, $6) ON CONFLICT DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(inscription)
            .bind(activite)
            .bind(eleve)
            .bind(m)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        }
        journal_tx(&mut tx, etab, Some(eleve), "activite_place_reservee", "Place réservée attribuée", serde_json::json!({ "inscription_id": inscription }), actor).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Jours laissés à la famille pour prendre une place libérée (0 : attribution d'office, valeur de départ).
    pub async fn delai_attente_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, nouveau: Option<i16>) -> Result<i16, EntDbError> {
        let action = if nouveau.is_some() { Action::PeriscolaireGerer } else { Action::PeriscolaireLire };
        self.exiger_personnels(etab, actor, role, action).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(d) = nouveau {
            if !(0..=30).contains(&d) {
                return Err(invalide("Entre 0 et 30 jours."));
            }
            sqlx::query(
                "INSERT INTO ent_per_reglage_attente (etablissement_id, delai_jours, maj_par) VALUES ($1, $2, $3)
                 ON CONFLICT (etablissement_id) DO UPDATE SET delai_jours = $2, maj_par = $3, maj_le = now()",
            )
            .bind(etab)
            .bind(d)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        }
        let d = delai_attente_tx(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(d)
    }

    /// La famille (ou le bureau) prend la place proposée.
    pub(crate) async fn accepter_place_interne(&self, etab: Uuid, actor: Uuid, inscription: Uuid) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, Uuid, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT activite_id, eleve_id, propose_jusqu_au FROM ent_per_inscription
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'attente' FOR UPDATE",
        )
        .bind(etab)
        .bind(inscription)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (activite, eleve, limite) = l.ok_or_else(introuvable)?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        if limite.is_none_or(|d| d < jour) {
            return Err(conflit("Aucune place n'est proposée, ou le délai est passé."));
        }
        let a = activite_tx(&mut tx, etab, activite, true).await?;
        // La place retenue pour cette famille est rendue au cœur commun, qui l'attribue.
        sqlx::query("UPDATE ent_per_inscription SET propose_jusqu_au = NULL WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(inscription)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        if placer_tx(self, &mut tx, etab, &a, inscription, eleve).await? != "inscrit" {
            return Err(conflit("La place n'est plus disponible, ou un accord manque."));
        }
        journal_tx(&mut tx, etab, Some(eleve), "activite_promue", "Place proposée acceptée", serde_json::json!({ "inscription_id": inscription }), actor).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn accepter_place_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, inscription: Uuid) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer).await?;
        self.accepter_place_interne(etab, actor, inscription).await
    }

    /// Passage planifié : les propositions échues retournent en fin de liste et la place est proposée au suivant.
    pub async fn periscolaire_propositions_tache(&self) -> Result<usize, EntDbError> {
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(self.pool(), crate::tenant_tx::ContexteSysteme::JobPlanifie("periscolaire_propositions"))
            .await
            .map_err(db)?
        {
            let jour = self.aujourdhui_etablissement(etab).await?;
            match self.periscolaire_relancer_propositions_au(etab, jour).await {
                Ok(n) => total += n,
                Err(e) => tracing::warn!(nature = %crate::internat_sorties::nature_erreur(&e), "propositions de places non relancées pour un établissement"),
            }
        }
        Ok(total)
    }

    pub async fn periscolaire_relancer_propositions_au(&self, etab: Uuid, jour: NaiveDate) -> Result<usize, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let echues: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "UPDATE ent_per_inscription i SET propose_jusqu_au = NULL,
                    rang_attente = (SELECT COALESCE(max(o.rang_attente), 0) + 1 FROM ent_per_inscription o
                                     WHERE o.etablissement_id = i.etablissement_id AND o.activite_id = i.activite_id)
              WHERE i.etablissement_id = $1 AND i.etat = 'attente' AND i.propose_jusqu_au < $2
              RETURNING i.id, i.activite_id",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let delai = delai_attente_tx(&mut tx, etab).await?.max(1);
        let mut activites: Vec<Uuid> = echues.iter().map(|e| e.1).collect();
        activites.sort_unstable();
        activites.dedup();
        for id in activites {
            let a = activite_tx(&mut tx, etab, id, true).await?;
            // Plusieurs propositions échues libèrent autant de places : proposer jusqu'à ce qu'il n'y en ait plus.
            while proposer_suivante_tx(&mut tx, etab, &a, delai, None).await?.is_some() {}
        }
        tx.commit().await.map_err(db)?;
        Ok(echues.len())
    }

    /// PSC-231 : sommes à facturer par activité et par mois, pour comparer avec l'ancien système pendant le doublon.
    pub async fn etat_facturation_periscolaire_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, du: NaiveDate, au: NaiveDate) -> Result<Vec<LigneFacturation>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(
            "SELECT a.libelle AS activite, date_trunc('month', f.cree_le AT TIME ZONE 'Europe/Paris')::date AS mois,
                    count(*) FILTER (WHERE f.annule_le IS NULL) AS lignes,
                    COALESCE(sum(f.montant_centimes) FILTER (WHERE f.annule_le IS NULL), 0)::bigint AS total_centimes,
                    count(*) FILTER (WHERE f.annule_le IS NOT NULL) AS annulees
               FROM ent_per_a_facturer f
               JOIN ent_per_activite a ON a.etablissement_id = f.etablissement_id AND a.id = f.activite_id
              WHERE f.etablissement_id = $1 AND (f.cree_le AT TIME ZONE 'Europe/Paris')::date BETWEEN $2 AND $3
              GROUP BY a.libelle, 2 ORDER BY 2, 1",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// PSC-168 : heures des séances tenues, par responsable d'activité (quantités seulement).
    pub async fn heures_intervenants_for_actor(&self, etab: Uuid, actor: Uuid, role: &str, du: NaiveDate, au: NaiveDate) -> Result<Vec<HeuresIntervenant>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::PeriscolaireGerer).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as(
            "SELECT g.id AS agent_id, btrim(concat_ws(' ', pe.prenom, pe.nom)) AS nom, count(*) AS seances,
                    COALESCE(sum(extract(epoch FROM (a.heure_fin - a.heure_debut)) / 60), 0)::bigint AS minutes
               FROM ent_per_seance s
               JOIN ent_per_activite a ON a.etablissement_id = s.etablissement_id AND a.id = s.activite_id
               JOIN ent_agent g ON g.etablissement_id = a.etablissement_id AND g.id = a.responsable_agent_id
               JOIN ent_personne pe ON pe.etablissement_id = g.etablissement_id AND pe.id = g.personne_id
              WHERE s.etablissement_id = $1 AND s.etat = 'tenue' AND s.jour BETWEEN $2 AND $3
              GROUP BY g.id, pe.prenom, pe.nom ORDER BY 2",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }
}
