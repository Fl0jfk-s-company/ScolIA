//! Socle 43, lot PS10 « vie des lignes » : historique d'une ligne (pour l'autorité organisatrice), incidents, exercices
//! d'évacuation de car (PSC-216, 217) et comptes du covoiturage à regarder. Aucun nom d'élève dans l'historique.

use chrono::NaiveDate;
use ent_auth::Action;
use ent_types::periscolaire_services::*;
use uuid::Uuid;

use crate::dossier_personnes::aujourdhui_tx;
use crate::personnels::{db, ecriture, introuvable, invalide};
use crate::portes_ouvertes::ligne_csv;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Au-delà, sur 30 jours, un compte du covoiturage est montré à la modération.
const ANNONCES_REPETEES: i64 = 3;
const DEMANDES_REPETEES: i64 = 10;
const NATURES: [&str; 5] = ["accident", "comportement", "vehicule", "conducteur", "autre"];

fn perturbation(nature: &str, minutes: Option<i16>) -> String {
    match (nature, minutes) {
        ("annulee", _) => "Car supprimé".into(),
        ("retard", Some(m)) => format!("Retard de {m} minutes"),
        ("greve", _) => "Grève".into(),
        ("intemperies", _) => "Intempéries".into(),
        ("deviation", _) => "Déviation".into(),
        _ => "Perturbation".into(),
    }
}

impl PgEnt {
    /// Faits d'une ligne depuis `du` (un an par défaut), du plus récent au plus ancien.
    pub async fn historique_car_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        ligne: Uuid,
        du: Option<NaiveDate>,
    ) -> Result<Vec<FaitLigneDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_transport_ligne WHERE etablissement_id = $1 AND id = $2)",
        )
        .bind(etab)
        .bind(ligne)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        let depuis = match du {
            Some(d) => d,
            None => aujourdhui_tx(&mut tx, etab).await? - chrono::Duration::days(365),
        };
        let avis: Vec<(NaiveDate, String, Option<i16>)> = sqlx::query_as(
            "SELECT jour, nature, retard_minutes FROM ent_transport_avis \
              WHERE etablissement_id = $1 AND ligne_id = $2 AND jour >= $3 ORDER BY jour DESC LIMIT 500",
        )
        .bind(etab)
        .bind(ligne)
        .bind(depuis)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let non_montes: Vec<(NaiveDate, String, i64)> = sqlx::query_as(
            "SELECT n.jour, n.sens, count(*) FROM ent_transport_non_monte n \
               JOIN ent_transport_abonnement a ON a.etablissement_id = n.etablissement_id AND a.id = n.abonnement_id \
              WHERE n.etablissement_id = $1 AND a.ligne_id = $2 AND n.jour >= $3 \
              GROUP BY n.jour, n.sens ORDER BY n.jour DESC LIMIT 500",
        )
        .bind(etab)
        .bind(ligne)
        .bind(depuis)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let incidents: Vec<(NaiveDate, String, String)> = sqlx::query_as(
            "SELECT jour, nature, description FROM ent_transport_incident \
              WHERE etablissement_id = $1 AND ligne_id = $2 AND jour >= $3 ORDER BY jour DESC LIMIT 500",
        )
        .bind(etab)
        .bind(ligne)
        .bind(depuis)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let exercices: Vec<(NaiveDate, i32, Option<i32>, String)> = sqlx::query_as(
            "SELECT jour, eleves, duree_secondes, observations FROM ent_transport_exercice \
              WHERE etablissement_id = $1 AND ligne_id = $2 AND jour >= $3 ORDER BY jour DESC LIMIT 500",
        )
        .bind(etab)
        .bind(ligne)
        .bind(depuis)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;

        let fait = |jour, genre: &str, texte| FaitLigneDto { jour, genre: genre.into(), texte };
        let mut l: Vec<FaitLigneDto> = avis
            .into_iter()
            .map(|(j, n, m)| fait(j, "perturbation", perturbation(&n, m)))
            .collect();
        l.extend(non_montes.into_iter().map(|(j, sens, n)| {
            fait(j, "non_monte", format!("{n} élève(s) non monté(s) ({sens})"))
        }));
        l.extend(incidents.into_iter().map(|(j, n, d)| fait(j, "incident", format!("{n} : {d}"))));
        l.extend(exercices.into_iter().map(|(j, n, s, o)| {
            let duree = s.map(|s| format!(", évacuation en {s} s")).unwrap_or_default();
            let obs = if o.is_empty() { o } else { format!(". {o}") };
            fait(j, "exercice", format!("Exercice d'évacuation, {n} élève(s){duree}{obs}"))
        }));
        l.sort_by_key(|a| std::cmp::Reverse(a.jour));
        Ok(l)
    }

    /// Le même historique, à transmettre à l'autorité organisatrice.
    pub async fn historique_car_csv_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        ligne: Uuid,
        du: Option<NaiveDate>,
    ) -> Result<String, EntDbError> {
        let faits = self.historique_car_for_actor(etab, actor, role, ligne, du).await?;
        let mut csv = ligne_csv(&["Date", "Nature", "Détail"]);
        for f in faits {
            csv.push_str(&ligne_csv(&[&f.jour.format("%d/%m/%Y").to_string(), &f.genre, &f.texte]));
        }
        Ok(csv)
    }

    pub async fn noter_incident_ligne_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        ligne: Uuid,
        b: &IncidentLigneBody,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportGerer)
            .await?;
        let description = b.description.trim();
        if !NATURES.contains(&b.nature.as_str()) || !(1..=1000).contains(&description.chars().count()) {
            return Err(invalide("Indiquez la nature et décrivez l'incident (1000 caractères au plus)."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if b.jour > aujourdhui_tx(&mut tx, etab).await? {
            return Err(invalide("Un incident ne se note pas à l'avance."));
        }
        let n = sqlx::query(
            "INSERT INTO ent_transport_incident (id, etablissement_id, ligne_id, jour, nature, description, cree_par) \
             SELECT $1, $2, id, $4, $5, $6, $7 FROM ent_transport_ligne WHERE etablissement_id = $2 AND id = $3",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(ligne)
        .bind(b.jour)
        .bind(&b.nature)
        .bind(description)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }

    pub async fn tracer_exercice_car_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        ligne: Uuid,
        b: &ExerciceCarBody,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportGerer)
            .await?;
        let observations = b.observations.trim();
        if !(0..=500).contains(&b.eleves)
            || b.duree_secondes.is_some_and(|d| !(1..=3600).contains(&d))
            || observations.chars().count() > 2000
        {
            return Err(invalide("Vérifiez le nombre d'élèves, la durée (1 à 3600 secondes) et les observations."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if b.jour > aujourdhui_tx(&mut tx, etab).await? {
            return Err(invalide("L'exercice se note une fois fait."));
        }
        let n = sqlx::query(
            "INSERT INTO ent_transport_exercice (id, etablissement_id, ligne_id, jour, eleves, duree_secondes, observations, cree_par) \
             SELECT $1, $2, id, $4, $5, $6, $7, $8 FROM ent_transport_ligne WHERE etablissement_id = $2 AND id = $3",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(ligne)
        .bind(b.jour)
        .bind(b.eleves)
        .bind(b.duree_secondes)
        .bind(observations)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)
    }

    /// Comptes qui republient des annonces ou sollicitent beaucoup de familles (droit `transport.gerer`).
    pub async fn covoiturage_a_regarder_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CompteCovoitARegarderDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::TransportGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(String, i64, i64)> = sqlx::query_as(
            "SELECT u.display_name, a.n, d.n FROM ent_user u \
               CROSS JOIN LATERAL (SELECT count(*) AS n FROM ent_covoit_annonce \
                    WHERE etablissement_id = $1 AND user_id = u.id AND consenti_le > now() - interval '30 days') a \
               CROSS JOIN LATERAL (SELECT count(*) AS n FROM ent_covoit_contact \
                    WHERE etablissement_id = $1 AND demandeur_user_id = u.id AND cree_le > now() - interval '30 days') d \
              WHERE u.id IN (SELECT user_id FROM ent_covoit_annonce WHERE etablissement_id = $1 \
                    UNION SELECT demandeur_user_id FROM ent_covoit_contact WHERE etablissement_id = $1) \
                AND (a.n >= $2 OR d.n >= $3) ORDER BY a.n + d.n DESC LIMIT 50",
        )
        .bind(etab)
        .bind(ANNONCES_REPETEES)
        .bind(DEMANDES_REPETEES)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(nom, annonces, demandes)| CompteCovoitARegarderDto { nom, annonces, demandes })
            .collect())
    }
}
