//! Socle 29, lot P7 : l'accueil pendant une alerte (POR-226 à POR-228), branché sur la mise en sûreté du socle 14
//! (`ent_accueil_alerte`, `accueil_ac4.rs`).
//!
//! * **Personnel** : la page entière devient la consigne, avec les élèves de sa séance en cours et le bouton « Je suis en
//!   sécurité avec mes élèves ». Un exercice est annoncé comme tel.
//! * **Familles et élèves** : la consigne officielle seulement, sans nature ni lieu ; jamais pour un exercice ; et
//!   seulement si l'établissement l'a laissé activé (activé par défaut).
//! * **Une alerte oubliée ne bloque pas l'ENT** : au-delà de [`DUREE_MAX_H`] heures sans être levée, l'accueil redevient
//!   ordinaire et un bandeau demande au personnel habilité de la lever.

use crate::internat_nuit::{conflit, db};
use crate::portail_modes::{AlerteEnCours, Futur, PortAlerte};
use crate::assiduite::heure_paris;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, NaiveDateTime, Utc};
use ent_auth::Role;
use ent_types::portail::EleveEnCharge;
use sqlx::PgConnection;
use uuid::Uuid;

/// Au-delà, une alerte jamais levée est tenue pour oubliée.
pub const DUREE_MAX_H: i32 = 24;

/// Consigne affichée au personnel, par nature d'alerte. Rappel court : les consignes affichées dans les locaux et la
/// voix de la direction priment toujours.
pub fn consigne_personnel(kind: &str, exercice: bool) -> String {
    let texte = match kind {
        "incendie" => "Évacuez immédiatement avec vos élèves vers le point de rassemblement. Fermez portes et fenêtres, n'utilisez pas l'ascenseur, ne revenez pas en arrière. Faites l'appel au point de rassemblement.",
        "evacuation" => "Évacuez calmement avec vos élèves vers le lieu indiqué. Emportez la liste de votre classe et faites l'appel à l'arrivée.",
        "intrusion" => "Échappez-vous si c'est possible sans danger. Sinon, enfermez-vous : verrouillez, éteignez, éloignez-vous des portes et des fenêtres, coupez le son des téléphones. Attendez la levée de l'alerte.",
        "confinement" => "Mettez vos élèves à l'abri dans la salle. Fermez portes et fenêtres, coupez la ventilation, restez à l'écoute. Ne sortez pas avant la levée de l'alerte.",
        _ => "Restez avec vos élèves et suivez les consignes de la direction.",
    };
    if exercice {
        format!("Exercice. {texte}")
    } else {
        texte.to_string()
    }
}

/// Consigne des familles et des élèves : ni nature, ni lieu, ni nombre (§10.1).
pub const CONSIGNE_FAMILLE: &str = "Une alerte est en cours dans l'établissement. Les élèves sont pris en charge par les adultes. Ne venez pas chercher votre enfant et ne téléphonez pas : vous gêneriez les secours. Nous vous préviendrons ici dès que l'alerte sera levée.";
pub const CONSIGNE_ELEVE: &str =
    "Une alerte est en cours dans l'établissement. Suis les consignes des adultes. Si tu n'es pas dans l'établissement, n'y viens pas.";

/// L'alerte réelle du socle 14, lue à chaque ouverture de l'accueil.
pub struct AlerteSocle14<'a> {
    pub ent: &'a PgEnt,
    pub role: &'a str,
    pub maintenant: NaiveDateTime,
}

struct Ouverte {
    id: Uuid,
    kind: String,
    exercice: bool,
    recente: bool,
}

async fn alerte_ouverte(
    conn: &mut PgConnection,
    etab: Uuid,
    maintenant: NaiveDateTime,
) -> Result<Option<Ouverte>, EntDbError> {
    let l: Option<(Uuid, String, bool, bool)> = sqlx::query_as(
        "SELECT id, kind, exercice,
                declenchee_le AT TIME ZONE 'Europe/Paris' <= $2 + interval '10 minutes'
                AND declenchee_le AT TIME ZONE 'Europe/Paris' > $2 - make_interval(hours => $3)
           FROM ent_accueil_alerte WHERE etablissement_id = $1 AND levee_le IS NULL",
    )
    .bind(etab)
    .bind(maintenant)
    .bind(DUREE_MAX_H)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.map(|(id, kind, exercice, recente)| Ouverte {
        id,
        kind,
        exercice,
        recente,
    }))
}

/// Séance en cours et ses élèves, tels que l'appel les compte (classe ou groupe, dates d'effet).
type Seance = (Uuid, Vec<Uuid>);

/// Élèves des séances que la personne assure en ce moment, avec ce que dit l'appel du jour. Un élève noté absent reste
/// listé, sans être à pointer.
async fn eleves_des_seances(
    conn: &mut PgConnection,
    etab: Uuid,
    seances: &[Seance],
    jour: NaiveDate,
    alerte: Uuid,
) -> Result<Vec<EleveEnCharge>, EntDbError> {
    let creneaux: Vec<Uuid> = seances.iter().map(|(c, _)| *c).collect();
    let eleves: Vec<Uuid> = seances.iter().flat_map(|(_, e)| e).copied().collect();
    if eleves.is_empty() {
        return Ok(vec![]);
    }
    let l: Vec<(Uuid, String, String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT e.id, e.nom, e.prenom,
                (SELECT li.etat FROM ent_appel_ligne li
                   JOIN ent_appel a ON a.etablissement_id = li.etablissement_id AND a.id = li.appel_id
                  WHERE li.etablissement_id = $1 AND li.eleve_id = e.id
                    AND a.creneau_id = ANY($2) AND a.jour = $4 LIMIT 1),
                (SELECT t.statut FROM ent_accueil_alerte_pointage t
                  WHERE t.etablissement_id = $1 AND t.alerte_id = $5 AND t.eleve_id = e.id
                  ORDER BY t.a DESC, t.cree_le DESC LIMIT 1)
           FROM ent_eleve e
          WHERE e.etablissement_id = $1 AND e.id = ANY($3)
          ORDER BY e.nom, e.prenom, e.id",
    )
    .bind(etab)
    .bind(&creneaux)
    .bind(&eleves)
    .bind(jour)
    .bind(alerte)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(id, nom, prenom, etat, pointage)| EleveEnCharge {
            eleve_id: (etat.as_deref() != Some("absent")).then_some(id),
            libelle: format!("{} {prenom}", nom.to_uppercase()),
            presence: match (pointage.as_deref(), etat.as_deref()) {
                (Some("en_securite"), _) => "en sécurité",
                (Some("manquant"), _) => "signalé manquant",
                (_, Some("absent")) => "absent à l'appel",
                (_, Some("present" | "retard")) => "présent à l'appel",
                _ => "appel non fait",
            }
            .into(),
        })
        .collect())
}

impl PortAlerte for AlerteSocle14<'_> {
    fn alerte_en_cours(&self, etab: Uuid) -> Futur<'_, Result<Option<AlerteEnCours>, EntDbError>> {
        Box::pin(async move {
            let mut tx = TenantTx::begin(self.ent.pool(), etab).await.map_err(db)?;
            let Some(a) = alerte_ouverte(&mut tx, etab, self.maintenant).await? else {
                return Ok(None);
            };
            let familles: Option<bool> = sqlx::query_scalar(
                "SELECT alerte_familles FROM ent_portail_reglage_etab WHERE etablissement_id = $1",
            )
            .bind(etab)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            Ok(Some(AlerteEnCours {
                consigne: consigne_personnel(&a.kind, a.exercice),
                pour_familles: !a.exercice && familles.unwrap_or(true),
                oubliee: !a.recente,
            }))
        })
    }

    fn eleves_en_charge(
        &self,
        etab: Uuid,
        acteur: Uuid,
    ) -> Futur<'_, Result<Vec<EleveEnCharge>, EntDbError>> {
        Box::pin(async move {
            let mut tx = TenantTx::begin(self.ent.pool(), etab).await.map_err(db)?;
            let Some(a) = alerte_ouverte(&mut tx, etab, self.maintenant).await? else {
                return Ok(vec![]);
            };
            drop(tx);
            let seances = self
                .ent
                .mes_seances_en_cours(etab, acteur, self.role, self.maintenant)
                .await?;
            let mut tx = TenantTx::begin(self.ent.pool(), etab).await.map_err(db)?;
            eleves_des_seances(&mut tx, etab, &seances, self.maintenant.date(), a.id).await
        })
    }
}

impl PgEnt {
    /// Séances que le professeur assure en ce moment (remplacements et semaines alternées compris), avec leurs élèves.
    /// Rien pour les autres personnels : ils pointent depuis « Mise en sûreté », selon leur droit.
    async fn mes_seances_en_cours(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        maintenant: NaiveDateTime,
    ) -> Result<Vec<Seance>, EntDbError> {
        if Role::parse(role) != Some(Role::Prof) {
            return Ok(vec![]);
        }
        let (jour, heure) = (maintenant.date(), maintenant.time());
        let mut v = Vec::new();
        for c in self.list_mes_creneaux(etab, acteur, role, jour).await? {
            if c.heure_debut <= heure && heure < c.heure_fin {
                let eleves = self.effectif_appel(&c, jour, acteur, false).await?;
                v.push((c.id, eleves.iter().map(|e| e.id).collect()));
            }
        }
        Ok(v)
    }

    /// « Je suis en sécurité avec mes élèves » (POR-227) : pointe d'un coup les élèves de sa séance en cours, sauf ceux
    /// déclarés manquants. Aucun droit d'alerte nécessaire : la personne ne peut pointer que **ses** élèves du moment.
    pub async fn portail_en_securite(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        manquants: &[Uuid],
        maintenant: DateTime<Utc>,
    ) -> Result<(i64, i64), EntDbError> {
        if !Role::parse(role).is_some_and(Role::is_staff) {
            return Err(EntDbError::Forbidden);
        }
        let local = heure_paris(maintenant);
        let seances = self
            .mes_seances_en_cours(etab, acteur, role, local)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let Some(a) = alerte_ouverte(&mut tx, etab, local).await? else {
            return Err(conflit("aucune alerte ouverte"));
        };
        let miens: Vec<Uuid> = eleves_des_seances(&mut tx, etab, &seances, local.date(), a.id)
            .await?
            .into_iter()
            .filter_map(|e| e.eleve_id)
            .collect();
        if miens.is_empty() {
            return Err(conflit("vous n'avez pas d'élèves en charge en ce moment"));
        }
        if manquants.iter().any(|m| !miens.contains(m)) {
            return Err(EntDbError::Forbidden);
        }
        let (mut surs, mut absents) = (0, 0);
        for e in &miens {
            let manquant = manquants.contains(e);
            sqlx::query(
                "INSERT INTO ent_accueil_alerte_pointage (id, etablissement_id, alerte_id, eleve_id, statut, par, a) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(a.id)
            .bind(e)
            .bind(if manquant { "manquant" } else { "en_securite" })
            .bind(acteur)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            if manquant {
                absents += 1;
            } else {
                surs += 1;
            }
        }
        tx.commit().await.map_err(db)?;
        Ok((surs, absents))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_exercice_est_dit_et_la_famille_n_apprend_rien_de_la_nature() {
        assert!(consigne_personnel("incendie", true).starts_with("Exercice."));
        assert!(!consigne_personnel("incendie", false).contains("Exercice"));
        for k in crate::accueil_ac4::KINDS_ALERTE {
            assert!(consigne_personnel(k, false).len() > 40);
            assert!(!CONSIGNE_FAMILLE.contains(k));
        }
    }
}
