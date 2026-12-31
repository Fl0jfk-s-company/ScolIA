//! Socle 42, lot V5a (migration 736) : pendant la sortie — points de situation, retard de retour, incidents — et réunion des
//! parents (conception §15, VOY-126, VOY-169, VOY-185 à VOY-187, VOY-208, VOY-209, R-SV3, R-SV31).
//!
//! - **Événement de terrain** (sortie `en_cours`, porteur / encadrant / `voyages.valider`) : point de situation, retard de retour
//!   (nouvelle heure postérieure à la fin prévue), incident de transport, incident grave. Fait daté en **ajout seul**.
//! - **R-SV3** : rien ne part vers les familles. `avis_propose` signale seulement qu'un avis est proposé à la direction ; un incident
//!   grave ne propose **jamais** d'avis (aucun avis aux familles sans décision de la direction).
//! - **Alerte « non remis »** (VOY-208/209) : sortie en cours, heure de retour (la plus tardive entre la fin prévue et les retards
//!   déclarés) + 30 minutes dépassée, et au moins un participant pas encore remis. Des **nombres** seulement, jamais un nom.
//! - **Réunion des parents** (VOY-126) : un rendez-vous par sortie (date, lieu), modifiable, avant le départ ; au journal.
//! - Les traces portent des nombres et des identifiants, jamais le texte libre ni un nom.

use chrono::{DateTime, Duration, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
use uuid::Uuid;

use crate::ref_commun::{conflit, db, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::{charger_avec_acces, interdit, journaliser, tx, Acces, Fait};

/// Délai de grâce après l'heure de retour avant l'alerte « non remis » (VOY-208).
const GRACE_ALERTE_MINUTES: i64 = 30;

#[derive(Debug, Clone, Deserialize)]
pub struct TerrainSaisie {
    /// `point_situation`, `retard_retour`, `incident_transport` ou `incident_grave`.
    #[serde(rename = "type")]
    pub type_: String,
    pub texte: String,
    /// Obligatoire (et seulement) pour `retard_retour` : la nouvelle heure de retour prévue.
    #[serde(default)]
    pub nouvelle_heure_retour: Option<DateTime<Utc>>,
    /// Proposer un avis aux familles à la direction (jamais pour un incident grave). Rien n'est envoyé (R-SV3).
    #[serde(default)]
    pub proposer_avis: bool,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct TerrainVue {
    pub id: Uuid,
    #[serde(rename = "type")]
    #[sqlx(rename = "type")]
    pub type_: String,
    pub texte: String,
    pub nouvelle_heure_retour: Option<DateTime<Utc>>,
    pub avis_propose: bool,
    pub fait_le: DateTime<Utc>,
    /// Heure de l'avis aux familles décidé par la direction.
    pub avis_familles_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AlerteRemise {
    pub en_alerte: bool,
    /// Heure de retour retenue : la plus tardive entre la fin prévue et les retards déclarés.
    pub retour_prevu: DateTime<Utc>,
    /// Instant à partir duquel l'alerte se déclenche (retour prévu + 30 minutes).
    pub alerte_a_partir_de: DateTime<Utc>,
    /// Participants pas encore remis (partis ou rentrés) : à compter dans la liste des présents en cas d'alerte (VOY-209).
    pub restants: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ReunionSaisie {
    pub planifiee_le: DateTime<Utc>,
    pub lieu: String,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct ReunionVue {
    pub planifiee_le: DateTime<Utc>,
    pub lieu: String,
    pub modifie_le: DateTime<Utc>,
    pub version: i32,
}

fn peut_suivre(acces: &Acces) -> bool {
    acces.porteur || acces.encadrant || acces.a(Action::VoyagesValider)
}

impl PgEnt {
    /// VOY-169 / VOY-185 / VOY-186 / VOY-187 : déclarer un événement de terrain.
    pub async fn voyage_terrain_declarer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        saisie: TerrainSaisie,
    ) -> Result<TerrainVue, EntDbError> {
        let texte = saisie.texte.trim().to_string();
        let type_ok = matches!(
            saisie.type_.as_str(),
            "point_situation" | "retard_retour" | "incident_transport" | "incident_grave"
        );
        if !type_ok || texte.is_empty() || texte.chars().count() > 2000 {
            return Err(invalide());
        }
        // Le retard donne la nouvelle heure ; les autres types n'en portent pas. Un incident grave ne propose aucun avis.
        if (saisie.type_ == "retard_retour") != saisie.nouvelle_heure_retour.is_some()
            || (saisie.type_ == "incident_grave" && saisie.proposer_avis)
        {
            return Err(invalide());
        }
        let maintenant = Utc::now();
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !peut_suivre(&acces) {
            return Err(interdit());
        }
        if s.etat != "en_cours" {
            return Err(conflit());
        }
        if let Some(h) = saisie.nouvelle_heure_retour {
            if h <= s.fin {
                return Err(invalide());
            }
        }
        let vue: TerrainVue = sqlx::query_as(
            "INSERT INTO ent_sortie_terrain
                 (id, etablissement_id, sortie_id, type, texte, nouvelle_heure_retour, avis_propose, fait_le, fait_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)
             RETURNING id, type, texte, nouvelle_heure_retour, avis_propose, fait_le, NULL::timestamptz AS avis_familles_le",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&saisie.type_)
        .bind(&texte)
        .bind(saisie.nouvelle_heure_retour)
        .bind(saisie.proposer_avis)
        .bind(maintenant)
        .bind(a.user_id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        if saisie.type_ != "point_situation" {
            crate::finances::publier(
                &mut t,
                a.etablissement_id,
                ent_events::types::VOYAGES_TERRAIN,
                ent_events::AggregateKind::Voyage,
                id,
                None,
                serde_json::json!({ "type": saisie.type_, "avis_propose": saisie.proposer_avis, "terrain_id": vue.id }),
                Some(a.user_id),
                crate::outbox::Causalite::default(),
            )
            .await?;
        }
        let action = format!("terrain_{}", saisie.type_);
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                apres: Some(if saisie.proposer_avis {
                    "avis proposé".into()
                } else {
                    "sans avis".into()
                }),
                ..Fait::simple(&action)
            },
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// VOY-186 / VOY-188 : la direction (`voyages.valider`) envoie l'avis aux titulaires des participants encore en route
    /// (retard ou incident de transport). Texte fixe, sans nom ni détail. Une fois par événement.
    pub async fn voyage_terrain_avis_familles(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        terrain_id: Uuid,
    ) -> Result<i32, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !acces.a(Action::VoyagesValider) {
            return Err(interdit());
        }
        let e: Option<(String, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT type, nouvelle_heure_retour FROM ent_sortie_terrain WHERE etablissement_id = $1 AND sortie_id = $2 AND id = $3",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(terrain_id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        let Some((type_, heure)) = e else {
            return Err(domain_eleve::DomainError::NotFound.into());
        };
        let (titre_sortie, fin_locale): (String, Option<String>) = sqlx::query_as(
            "SELECT $3::text, to_char($2::timestamptz AT TIME ZONE ent_internat_fuseau($1), 'HH24\"h\"MI')",
        )
        .bind(a.etablissement_id)
        .bind(heure)
        .bind(&s.titre)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        let (titre, corps) = match type_.as_str() {
            "retard_retour" => (
                "Retour retardé",
                format!("« {titre_sortie} » : le retour est retardé, nouvelle heure prévue {}.", fin_locale.unwrap_or_default()),
            ),
            "incident_transport" => (
                "Incident pendant le transport",
                format!("« {titre_sortie} » : un incident de transport perturbe le trajet. L'établissement vous tient informé."),
            ),
            _ => return Err(invalide()),
        };
        let eleves: Vec<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2 AND etat IN ('parti', 'rentre')",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let avis_id = Uuid::new_v4();
        let jour: chrono::NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
            .bind(a.etablissement_id)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
        let maintenant = Utc::now();
        let mut nb = 0_i32;
        for eleve in eleves {
            for user in crate::internat_sorties::avis::comptes_famille_tx(
                &mut t,
                a.etablissement_id,
                eleve,
                jour,
            )
            .await?
            {
                crate::notifications::notifier_personne(
                    &mut t,
                    crate::notifications::EnvoiAPlanifier {
                        etablissement_id: a.etablissement_id,
                        user_id: user,
                        kind: "voyages_avis_familles",
                        titre,
                        corps: &corps,
                        eleve_id: Some(eleve),
                        notification_id: None,
                        source_type: "evenement",
                        source_id: avis_id,
                        cle_dedup: format!("voyage_avis:{terrain_id}:{eleve}"),
                        droit_requis: None,
                        regroupable: false,
                        canaux_voulus: &["email", "push"],
                    },
                    avis_id,
                    maintenant,
                )
                .await?;
                nb += 1;
            }
        }
        let n = sqlx::query(
            "INSERT INTO ent_sortie_terrain_avis (id, etablissement_id, terrain_id, envoye_par_user_id, nb_destinataires) \
             VALUES ($1,$2,$3,$4,$5) ON CONFLICT (etablissement_id, terrain_id) DO NOTHING",
        )
        .bind(avis_id)
        .bind(a.etablissement_id)
        .bind(terrain_id)
        .bind(a.user_id)
        .bind(nb)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit());
        }
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                apres: Some(format!("{nb} avis")),
                ..Fait::simple("terrain_avis_familles")
            },
        )
        .await?;
        t.commit().await.map_err(db)?;
        Ok(nb)
    }

    /// Les événements de terrain d'une sortie, du plus ancien au plus récent.
    pub async fn voyage_terrain_lister(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<Vec<TerrainVue>, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !peut_suivre(&acces) {
            return Err(interdit());
        }
        let l = sqlx::query_as(
            "SELECT t.id, t.type, t.texte, t.nouvelle_heure_retour, t.avis_propose, t.fait_le, v.envoye_le AS avis_familles_le
               FROM ent_sortie_terrain t
               LEFT JOIN ent_sortie_terrain_avis v ON v.etablissement_id = t.etablissement_id AND v.terrain_id = t.id
              WHERE t.etablissement_id = $1 AND t.sortie_id = $2 ORDER BY t.fait_le, t.id",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l)
    }

    /// VOY-208 / VOY-209 : l'alerte « non remis à l'heure + 30 minutes », en nombres.
    pub async fn voyage_alerte_remise(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<AlerteRemise, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !peut_suivre(&acces) {
            return Err(interdit());
        }
        let retard: Option<DateTime<Utc>> = sqlx::query_scalar(
            "SELECT max(nouvelle_heure_retour) FROM ent_sortie_terrain WHERE etablissement_id = $1 AND sortie_id = $2 AND type = 'retard_retour'",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        let restants: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2 AND etat IN ('parti', 'rentre')",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        let retour_prevu = retard.map_or(s.fin, |r| r.max(s.fin));
        let seuil = retour_prevu + Duration::minutes(GRACE_ALERTE_MINUTES);
        Ok(AlerteRemise {
            en_alerte: s.etat == "en_cours" && Utc::now() > seuil && restants > 0,
            retour_prevu,
            alerte_a_partir_de: seuil,
            restants,
        })
    }

    /// VOY-126 : planifier (ou déplacer) la réunion d'information des parents, avant le départ.
    pub async fn voyage_reunion_planifier(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        saisie: ReunionSaisie,
    ) -> Result<ReunionVue, EntDbError> {
        let lieu = saisie.lieu.trim().to_string();
        if lieu.is_empty() || lieu.chars().count() > 300 {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !(acces.porteur || acces.a(Action::VoyagesValider)) {
            return Err(interdit());
        }
        if matches!(
            s.etat.as_str(),
            "en_cours" | "rentree" | "close" | "refusee" | "annulee"
        ) || saisie.planifiee_le >= s.debut
        {
            return Err(conflit());
        }
        let vue: ReunionVue = sqlx::query_as(
            "INSERT INTO ent_sortie_reunion (id, etablissement_id, sortie_id, planifiee_le, lieu, modifie_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6)
             ON CONFLICT (etablissement_id, sortie_id) DO UPDATE
                SET planifiee_le = EXCLUDED.planifiee_le, lieu = EXCLUDED.lieu, modifie_le = now(),
                    modifie_par_user_id = EXCLUDED.modifie_par_user_id, version = ent_sortie_reunion.version + 1
             RETURNING planifiee_le, lieu, modifie_le, version",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(saisie.planifiee_le)
        .bind(&lieu)
        .bind(a.user_id)
        .fetch_one(&mut *t)
        .await
        .map_err(db)?;
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                apres: Some(format!("v{}", vue.version)),
                ..Fait::simple("reunion_parents_planifiee")
            },
        )
        .await?;
        convoquer_tx(&mut t, a.etablissement_id, id, &s.titre, &vue).await?;
        t.commit().await.map_err(db)?;
        Ok(vue)
    }

    /// La réunion des parents planifiée, s'il y en a une.
    pub async fn voyage_reunion(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<Option<ReunionVue>, EntDbError> {
        let mut t = tx(self, a).await?;
        let (_, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !(peut_suivre(&acces) || acces.a(Action::VoyagesParticipants)) {
            return Err(interdit());
        }
        let r = sqlx::query_as(
            "SELECT planifiee_le, lieu, modifie_le, version FROM ent_sortie_reunion WHERE etablissement_id = $1 AND sortie_id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .fetch_optional(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(r)
    }
}

/// Convocation à la réunion des parents : les titulaires des participants, une fois par version (date ou lieu changés :
/// nouvel avis).
async fn convoquer_tx(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    sortie: Uuid,
    titre: &str,
    vue: &ReunionVue,
) -> Result<(), EntDbError> {
    let quand: String = sqlx::query_scalar(
        "SELECT to_char($2::timestamptz AT TIME ZONE ent_internat_fuseau($1), 'DD/MM/YYYY \"à\" HH24\"h\"MI')",
    )
    .bind(etab)
    .bind(vue.planifiee_le)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let corps = format!(
        "Réunion des parents pour « {titre} » le {quand}, {}.",
        vue.lieu
    );
    let eleves: Vec<Uuid> = sqlx::query_scalar(
        "SELECT eleve_id FROM ent_sortie_participant
          WHERE etablissement_id = $1 AND sortie_id = $2 AND etat NOT IN ('desiste','retire','liste_attente')",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let jour: chrono::NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    let source = Uuid::new_v4();
    for eleve in eleves {
        for user in
            crate::internat_sorties::avis::comptes_famille_tx(&mut *conn, etab, eleve, jour).await?
        {
            crate::notifications::notifier_personne(
                &mut *conn,
                crate::notifications::EnvoiAPlanifier {
                    etablissement_id: etab,
                    user_id: user,
                    kind: "voyages.reunion_parents",
                    titre: "Réunion des parents",
                    corps: &corps,
                    eleve_id: Some(eleve),
                    notification_id: None,
                    source_type: "evenement",
                    source_id: source,
                    cle_dedup: format!("voyage_reunion:{sortie}:{}:{user}", vue.version),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                source,
                Utc::now(),
            )
            .await?;
        }
    }
    Ok(())
}
