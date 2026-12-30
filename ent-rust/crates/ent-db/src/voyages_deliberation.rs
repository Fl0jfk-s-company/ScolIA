//! Socle 42, lot V8a (migration 733) : délibération du conseil d'administration (public) et délai de 15 jours
//! (VOY-118, R-SV4, §8.2, R-SV5).
//!
//! - **Enregistrer** la délibération (date, référence, sens) puis sa **transmission** à l'autorité de contrôle : la date exécutoire
//!   est la transmission + 15 jours. Historique en ajout seul, la plus récente fait foi (une correction est une nouvelle ligne).
//! - **Garde** : dans un établissement **public** (profil `secteur = 'public'`), un **voyage** ne s'autorise (donc ne s'ouvre aux
//!   inscriptions payantes) que si sa dernière délibération est **favorable** et **exécutoire** ; sans profil ou dans le privé,
//!   aucune garde (circuit sans `vote`, §8.2).
//! - Aucune donnée d'élève ; rien n'est envoyé.

use chrono::{Duration, NaiveDate, Utc};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::ref_commun::{db, invalide, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::voyages_repo::{
    charger_avec_acces, interdit, journaliser, refus, tx, Fait, SortieLigne,
};

const DELAI_EXECUTOIRE_JOURS: i64 = 15;

#[derive(Debug, Clone, Deserialize)]
pub struct DeliberationSaisie {
    /// `favorable` ou `defavorable`.
    pub decision: String,
    pub deliberation_le: NaiveDate,
    #[serde(default)]
    pub reference: Option<String>,
    /// Date de transmission à l'autorité de contrôle (renseignée à la transmission ; absente tant qu'elle n'est pas faite).
    #[serde(default)]
    pub transmise_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, FromRow)]
pub struct DeliberationVue {
    pub id: Uuid,
    pub decision: String,
    pub deliberation_le: NaiveDate,
    pub reference: Option<String>,
    pub transmise_le: Option<NaiveDate>,
    pub executoire_le: Option<NaiveDate>,
    pub cree_le: chrono::DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DeliberationEtat {
    pub historique: Vec<DeliberationVue>,
    /// La dernière délibération est favorable et exécutoire aujourd'hui.
    pub executoire: bool,
    /// Un circuit public s'applique à cette sortie (public + voyage) : la garde d'autorisation joue.
    pub circuit_public: bool,
}

/// La garde joue seulement dans un établissement public (profil présent) pour un voyage avec nuitées.
async fn circuit_public(
    conn: &mut PgConnection,
    etab: Uuid,
    s: &SortieLigne,
) -> Result<bool, EntDbError> {
    if s.forme != "voyage" {
        return Ok(false);
    }
    let secteur: Option<String> = sqlx::query_scalar(
        "SELECT secteur FROM ent_etablissement_profil WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(secteur.as_deref() == Some("public"))
}

async fn historique(
    conn: &mut PgConnection,
    etab: Uuid,
    sortie: Uuid,
) -> Result<Vec<DeliberationVue>, EntDbError> {
    sqlx::query_as::<_, DeliberationVue>(
        "SELECT id, decision, deliberation_le, reference, transmise_le, executoire_le, cree_le
           FROM ent_sortie_deliberation WHERE etablissement_id = $1 AND sortie_id = $2
          ORDER BY cree_le DESC, id LIMIT 100",
    )
    .bind(etab)
    .bind(sortie)
    .fetch_all(conn)
    .await
    .map_err(db)
}

fn executoire(h: &[DeliberationVue], jour: NaiveDate) -> bool {
    h.first()
        .is_some_and(|d| d.decision == "favorable" && d.executoire_le.is_some_and(|e| e <= jour))
}

/// Appelée à l'autorisation (Commande::Autoriser) : refuse l'ouverture tant que la délibération n'est pas exécutoire.
pub(crate) async fn exiger_executoire(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    s: &SortieLigne,
) -> Result<(), EntDbError> {
    if !circuit_public(conn, a.etablissement_id, s).await? {
        return Ok(());
    }
    let h = historique(conn, a.etablissement_id, s.id).await?;
    if executoire(&h, domain_eleve::horloge::jour_paris()) {
        Ok(())
    } else {
        Err(refus(
            RefusMetier::Conflit,
            "Public : la délibération favorable du conseil d'administration doit être exécutoire (15 jours après sa transmission).",
        ))
    }
}

impl PgEnt {
    /// VOY-118 : enregistre (ou corrige par une nouvelle ligne) la délibération du CA et sa transmission.
    pub async fn voyage_deliberation_enregistrer(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        saisie: DeliberationSaisie,
    ) -> Result<DeliberationEtat, EntDbError> {
        if !matches!(saisie.decision.as_str(), "favorable" | "defavorable") {
            return Err(invalide());
        }
        let reference = match saisie
            .reference
            .as_deref()
            .map(str::trim)
            .filter(|r| !r.is_empty())
        {
            None => None,
            Some(r) if r.chars().count() <= 60 => Some(r.to_string()),
            Some(_) => return Err(invalide()),
        };
        let aujourdhui = domain_eleve::horloge::jour_paris();
        if saisie.deliberation_le > aujourdhui
            || saisie.transmise_le.is_some_and(|t| t > aujourdhui)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "La délibération et sa transmission ne sont pas dans le futur.",
            ));
        }
        if saisie
            .transmise_le
            .is_some_and(|t| t < saisie.deliberation_le)
        {
            return Err(refus(
                RefusMetier::Invalide,
                "La transmission ne précède pas la délibération.",
            ));
        }
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, true).await?;
        if !acces.a(Action::VoyagesValider) {
            return Err(interdit());
        }
        if matches!(
            s.etat.as_str(),
            "en_cours" | "rentree" | "close" | "refusee" | "annulee"
        ) {
            return Err(refus(
                RefusMetier::Conflit,
                "La délibération s'enregistre avant le départ.",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_sortie_deliberation
                 (id, etablissement_id, sortie_id, decision, deliberation_le, reference, transmise_le, cree_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(id)
        .bind(&saisie.decision)
        .bind(saisie.deliberation_le)
        .bind(&reference)
        .bind(saisie.transmise_le)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        journaliser(
            &mut t,
            a,
            id,
            Fait {
                action: "deliberation_enregistree",
                etat_avant: None,
                etat_apres: None,
                champ: None,
                avant: None,
                apres: Some(match saisie.transmise_le {
                    Some(tr) => format!(
                        "{} ; transmise, exécutoire le {}",
                        saisie.decision,
                        tr + Duration::days(DELAI_EXECUTOIRE_JOURS)
                    ),
                    None => format!("{} ; non transmise", saisie.decision),
                }),
                motif: None,
            },
        )
        .await?;
        let h = historique(&mut t, a.etablissement_id, id).await?;
        let circuit = circuit_public(&mut t, a.etablissement_id, &s).await?;
        t.commit().await.map_err(db)?;
        Ok(DeliberationEtat {
            executoire: executoire(&h, aujourdhui),
            historique: h,
            circuit_public: circuit,
        })
    }

    /// Historique des délibérations d'une sortie et état courant (porteur, direction).
    pub async fn voyage_deliberation(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<DeliberationEtat, EntDbError> {
        let mut t = tx(self, a).await?;
        let (s, acces) = charger_avec_acces(self, &mut t, a, id, false).await?;
        if !(acces.porteur || acces.a(Action::VoyagesValider) || acces.a(Action::VoyagesAutoriser))
        {
            return Err(interdit());
        }
        let h = historique(&mut t, a.etablissement_id, id).await?;
        let circuit = circuit_public(&mut t, a.etablissement_id, &s).await?;
        t.commit().await.map_err(db)?;
        Ok(DeliberationEtat {
            executoire: executoire(&h, domain_eleve::horloge::jour_paris()),
            historique: h,
            circuit_public: circuit,
        })
    }
}
