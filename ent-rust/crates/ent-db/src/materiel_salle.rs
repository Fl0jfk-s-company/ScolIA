//! Socle 44, RM4 : signaler depuis le code affiché dans une salle, fermer la salle (RSM-165) puis la rouvrir après
//! vérification (RSM-166).

use chrono::{Duration, Utc};
use ent_types::cdi_campagne::PlancheCdiDto;
use serde::Deserialize;
use uuid::Uuid;

use base64::Engine;

use crate::cdi_pret::invalide;
use crate::materiel_m1::{InterventionSaisie, InterventionVue};
use crate::ref_commun::{conflit, db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::{texte_opt, tx};

/// Préfixe du code affiché dans une salle, lu par les applications (`SALLE:<code>`).
pub const PREFIXE_SALLE: &str = "SALLE:";

#[derive(Debug, Clone, Deserialize)]
pub struct SignalementSalle {
    #[serde(flatten)]
    pub saisie: InterventionSaisie,
    #[serde(default)]
    pub salle_id: Option<Uuid>,
    #[serde(default)]
    pub salle_code: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Verification {
    pub constat: String,
}

/// Ajoute au suivi sans changer l'état de la demande.
async fn noter(c: &mut sqlx::PgConnection, a: &Acteur<'_>, id: Uuid, note: &str) -> Result<(), EntDbError> {
    let etat: String = sqlx::query_scalar("SELECT etat FROM ent_materiel_intervention WHERE etablissement_id = $1 AND id = $2")
        .bind(a.etablissement_id).bind(id).fetch_one(&mut *c).await.map_err(db)?;
    crate::materiel_m1::suivre(c, a, id, &etat, Some(note)).await
}

impl PgEnt {
    /// Ouvre une demande ; avec une salle (choisie ou lue sur son code), elle y est rattachée et sert de lieu.
    pub async fn materiel_signalement_ouvrir(&self, a: &Acteur<'_>, s: SignalementSalle) -> Result<InterventionVue, EntDbError> {
        self.materiel_signaler(a).await?;
        let code = texte_opt(s.salle_code.as_deref(), 60)?;
        if s.salle_id.is_none() && code.is_none() {
            return self.materiel_intervention_ouvrir(a, s.saisie).await;
        }
        let mut t = tx(self, a).await?;
        let salle: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, libelle FROM ent_salle WHERE etablissement_id = $1 AND actif
                AND (id = $2 OR ($2::uuid IS NULL AND lower(code) = lower($3)))")
            .bind(a.etablissement_id).bind(s.salle_id).bind(&code)
            .fetch_optional(&mut *t).await.map_err(db)?;
        t.commit().await.map_err(db)?;
        let Some((salle, libelle)) = salle else { return Err(introuvable()) };
        let mut saisie = s.saisie;
        if saisie.lieu_libelle.as_deref().map_or(true, |l| l.trim().is_empty()) {
            saisie.lieu_libelle = Some(libelle.chars().take(120).collect());
        }
        let v = self.materiel_intervention_ouvrir(a, saisie).await?;
        let mut t = tx(self, a).await?;
        sqlx::query("UPDATE ent_materiel_intervention SET salle_id = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id).bind(v.id).bind(salle).execute(&mut *t).await.map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(InterventionVue { salle_id: Some(salle), ..v })
    }

    /// RSM-165 : ferme la salle de la demande (le gestionnaire du matériel, pas seulement celui du référentiel).
    /// La réouverture demande un constat ; à défaut la fermeture tombe d'elle-même au bout de 90 jours.
    pub async fn materiel_salle_fermer(&self, a: &Acteur<'_>, id: Uuid) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let (salle, deja): (Option<Uuid>, bool) = sqlx::query_as(
            "SELECT i.salle_id, EXISTS (SELECT 1 FROM ent_salle_indisponibilite x
                     WHERE x.etablissement_id = i.etablissement_id AND x.id = i.indisponibilite_id
                       AND x.annulee_le IS NULL AND x.au > now())
               FROM ent_materiel_intervention i WHERE i.etablissement_id = $1 AND i.id = $2")
            .bind(a.etablissement_id).bind(id).fetch_optional(&mut *t).await.map_err(db)?
            .ok_or_else(introuvable)?;
        t.commit().await.map_err(db)?;
        let Some(salle) = salle else {
            return Err(conflit());
        };
        if deja {
            return Err(conflit());
        }
        let maintenant = Utc::now();
        let indisponibilite = self.materiel_salle_indisponible(a, salle, maintenant, maintenant + Duration::days(90)).await?;
        let mut t = tx(self, a).await?;
        sqlx::query("UPDATE ent_materiel_intervention SET indisponibilite_id = $3, modifie_le = now()
                      WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id).bind(id).bind(indisponibilite).execute(&mut *t).await.map_err(db)?;
        noter(&mut t, a, id, "Salle fermée.").await?;
        t.commit().await.map_err(db)
    }

    /// RSM-166 : rouvre la salle après vérification ; le constat est consigné dans le suivi.
    pub async fn materiel_salle_rouvrir(&self, a: &Acteur<'_>, id: Uuid, v: Verification) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        let constat = v.constat.trim();
        if !(3..=500).contains(&constat.chars().count()) {
            return Err(invalide("indiquez ce qui a été vérifié (3 à 500 caractères)"));
        }
        let mut t = tx(self, a).await?;
        let fermeture: Option<Uuid> = sqlx::query_scalar(
            "SELECT i.indisponibilite_id FROM ent_materiel_intervention i
               JOIN ent_salle_indisponibilite x ON x.etablissement_id = i.etablissement_id AND x.id = i.indisponibilite_id
              WHERE i.etablissement_id = $1 AND i.id = $2 AND x.annulee_le IS NULL
              FOR UPDATE OF x")
            .bind(a.etablissement_id).bind(id).fetch_optional(&mut *t).await.map_err(db)?;
        let Some(fermeture) = fermeture else { return Err(conflit()) };
        sqlx::query("UPDATE ent_salle_indisponibilite SET annulee_le = now(), annulee_par = $3
                      WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id).bind(fermeture).bind(a.user_id).execute(&mut *t).await.map_err(db)?;
        noter(&mut t, a, id, &format!("Salle rouverte après vérification : {constat}")).await?;
        t.commit().await.map_err(db)
    }

    /// Planche des codes à afficher dans les salles.
    pub async fn materiel_salles_etiquettes(&self, a: &Acteur<'_>) -> Result<PlancheCdiDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let salles: Vec<(String, String)> = sqlx::query_as(
            "SELECT code, libelle FROM ent_salle WHERE etablissement_id = $1 AND actif ORDER BY libelle LIMIT 1000")
            .bind(a.etablissement_id).fetch_all(&mut *t).await.map_err(db)?;
        t.commit().await.map_err(db)?;
        if salles.is_empty() {
            return Err(conflit());
        }
        let cartes: Vec<ent_pdf::CarteQr> = salles.iter().map(|(code, libelle)| ent_pdf::CarteQr {
            lignes: vec![libelle.clone(), code.clone(), "Signaler un problème".into()],
            contenu: format!("{PREFIXE_SALLE}{code}"),
        }).collect();
        let meta = ent_pdf::Meta { titre: "Codes des salles".into(), auteur: "Matériel".into(), creation: None };
        let pdf = ent_pdf::planche_cartes_qr(meta, &cartes).map_err(|_| conflit())?;
        Ok(PlancheCdiDto { nom: "codes-salles.pdf".into(), pdf_base64: base64::engine::general_purpose::STANDARD.encode(pdf), nombre: cartes.len() as i64 })
    }
}
