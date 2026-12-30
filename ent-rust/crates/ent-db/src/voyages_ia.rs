//! Socle 42, lot V12a (migration 740) : cadre de l'IA du module voyages (conception §18, R-SV34).
//!
//! Aucun fournisseur n'est branché ici (Mistral à l'étude, CLAUDE.md) : ce lot livre ce qui doit exister **avant** tout appel —
//! la **préparation du contexte minimisé** par capacité, sous les droits de l'utilisateur, le **contrôle des propositions** rendues
//! par un modèle, et le **journal des appels** (ajout seul, sans contenu). L'IA ne fait que proposer : rien n'est écrit sur un
//! dossier ni sur un courrier ici (R-SV3), l'injection dans un e-mail ne produit au plus qu'une proposition refusée si elle sort de
//! la liste donnée. Jamais dans un contexte : santé, aides, coordonnées des familles, identité, noms d'élèves, contenu d'un e-mail
//! d'un expéditeur inconnu.

use ent_auth::Action;
use serde::Serialize;
use serde_json::{json, Value};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::{charger_avec_acces, interdit, tx};

#[derive(Debug, Clone, Serialize)]
pub struct ContexteIa {
    pub capacite: &'static str,
    /// Niveau de confirmation de la sortie (N0 brouillon copié, N1 proposition à confirmer).
    pub niveau: &'static str,
    pub sortie_id: Option<Uuid>,
    pub donnees: Value,
}

async fn journal(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    sortie: Option<Uuid>,
    capacite: &str,
    nb: usize,
    issue: &str,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_sortie_ia_appel (id, etablissement_id, sortie_id, capacite, nb_caracteres, issue, fait_par_user_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7)",
    )
    .bind(Uuid::new_v4())
    .bind(a.etablissement_id)
    .bind(sortie)
    .bind(capacite)
    .bind(nb as i32)
    .bind(issue)
    .bind(a.user_id)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

impl PgEnt {
    /// `sorties.prochaine_etape` (N0) : état et effectifs agrégés, pour tous ceux qui voient la sortie. Aucun nom, aucun contact.
    pub async fn voyage_ia_contexte_prochaine_etape(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<ContexteIa, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, _) = charger_avec_acces(self, &mut t, a, id, false).await?;
        let etats: Vec<(String, i64)> = sqlx::query_as(
            "SELECT etat, count(*) FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2 GROUP BY etat ORDER BY etat",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let participants: serde_json::Map<String, Value> =
            etats.into_iter().map(|(e, n)| (e, json!(n))).collect();
        let donnees = json!({
            "etat": s.etat, "nature": s.nature, "forme": s.forme,
            "debut": s.debut, "fin": s.fin, "places": s.places,
            "effectif_eleves_declare": s.effectif_eleves_declare, "effectif_adultes_declare": s.effectif_adultes_declare,
            "participants_par_etat": participants,
        });
        let c = ContexteIa {
            capacite: "prochaine_etape",
            niveau: "N0",
            sortie_id: Some(id),
            donnees,
        };
        journal(
            &mut t,
            a,
            Some(id),
            c.capacite,
            c.donnees.to_string().chars().count(),
            "contexte_prepare",
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(c)
    }

    /// `sorties.rediger_circulaire` (N0) : les seuls faits du séjour, sans participants ; organisateur.
    pub async fn voyage_ia_contexte_circulaire(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<ContexteIa, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !(acces.porteur || acces.a(Action::VoyagesModifier)) {
            return Err(interdit());
        }
        let donnees = json!({
            "titre": s.titre, "objectifs": s.objectifs, "nature": s.nature, "destination": s.destination_libelle,
            "pays": s.pays, "programme": s.programme_libelle, "debut": s.debut, "fin": s.fin,
            "point_rendez_vous": s.point_rendez_vous, "consignes_transport": s.consignes_transport,
        });
        let c = ContexteIa {
            capacite: "rediger_circulaire",
            niveau: "N0",
            sortie_id: Some(id),
            donnees,
        };
        journal(
            &mut t,
            a,
            Some(id),
            c.capacite,
            c.donnees.to_string().chars().count(),
            "contexte_prepare",
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(c)
    }

    /// `sorties.proposer_rattachement` (N1) : objet et extrait **seulement si l'expéditeur est connu de l'annuaire** ; liste réduite des
    /// séjours en préparation (titre, destination, dates). L'IA propose, la file de tri décide.
    pub async fn voyage_ia_contexte_rattachement(
        &self,
        a: &Acteur<'_>,
        courrier: Uuid,
    ) -> Result<ContexteIa, EntDbError> {
        if !self
            .voyages_droits(a)
            .await?
            .contains(&Action::VoyagesPrestataires)
        {
            return Err(interdit());
        }
        let mut t = tx(self, a).await?;
        let (objet, extrait, domaine): (String, String, String) = sqlx::query_as(
            "SELECT objet, extrait, expediteur_domaine FROM ent_courrier_entrant WHERE etablissement_id = $1 AND id = $2 AND statut = 'a_trier'",
        )
        .bind(a.etablissement_id)
        .bind(courrier)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let connu: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_prestataire_adresse WHERE etablissement_id = $1 AND domaine = $2 AND desactivee_le IS NULL)",
        )
        .bind(a.etablissement_id)
        .bind(&domaine)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        let donnees = json!({
            "expediteur_connu": connu,
            "objet": connu.then_some(objet),
            "extrait": connu.then(|| extrait.chars().take(2000).collect::<String>()),
            "sejours": liste_sejours(&mut t, a).await?,
        });
        let c = ContexteIa {
            capacite: "proposer_rattachement",
            niveau: "N1",
            sortie_id: None,
            donnees,
        };
        journal(
            &mut t,
            a,
            None,
            c.capacite,
            c.donnees.to_string().chars().count(),
            "contexte_prepare",
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(c)
    }

    /// Contrôle la proposition d'un modèle : retenue **seulement** si le séjour fait partie de la liste donnée (séjours en préparation de
    /// l'établissement). Ne modifie jamais le courrier : c'est un humain, par la file de tri, qui rattache.
    pub async fn voyage_ia_rattachement_controler(
        &self,
        a: &Acteur<'_>,
        courrier: Uuid,
        sortie_proposee: Uuid,
    ) -> Result<bool, EntDbError> {
        if !self
            .voyages_droits(a)
            .await?
            .contains(&Action::VoyagesPrestataires)
        {
            return Err(interdit());
        }
        let mut t = tx(self, a).await?;
        let existe: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_courrier_entrant WHERE etablissement_id = $1 AND id = $2 AND statut = 'a_trier')")
            .bind(a.etablissement_id)
            .bind(courrier)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
        if !existe {
            return Err(introuvable());
        }
        let ok: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_sortie WHERE etablissement_id = $1 AND id = $2 AND etat = 'preparation')")
            .bind(a.etablissement_id)
            .bind(sortie_proposee)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
        journal(
            &mut t,
            a,
            None,
            "proposer_rattachement",
            0,
            if ok {
                "proposition_retenue"
            } else {
                "proposition_rejetee"
            },
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(ok)
    }
}

async fn liste_sejours(conn: &mut PgConnection, a: &Acteur<'_>) -> Result<Vec<Value>, EntDbError> {
    let l: Vec<(Uuid, String, Option<String>, chrono::DateTime<chrono::Utc>, chrono::DateTime<chrono::Utc>)> = sqlx::query_as(
        "SELECT id, titre, destination_libelle, debut, fin FROM ent_sortie WHERE etablissement_id = $1 AND etat = 'preparation' ORDER BY debut, id LIMIT 100",
    )
    .bind(a.etablissement_id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter().map(|(id, titre, dest, debut, fin)| json!({"id": id, "titre": titre, "destination": dest, "debut": debut, "fin": fin})).collect())
}
