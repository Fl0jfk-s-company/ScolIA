//! Argent de l'internat (socle 41, lot I9a) : nuits du mois transmises au socle 24 (INT-233, R-IT35).
//!
//! Règles appliquées ici :
//! * **quantités, pas montants** : nuits dues (rythme × calendrier), servies, exceptionnelles ; le tarif, la remise
//!   d'ordre et la prime relèvent du 24 ;
//! * **causes codées et regroupées, jamais le motif** : l'exclusion et la santé ne figurent sur aucun document
//!   financier (elles tombent dans `decision_etablissement`) ;
//! * **une seule source** : l'attendu de chaque nuit est celui de l'appel (`ent_internat_attendu_calcule`), pas un
//!   second calcul ;
//! * **ajout seul, versionné** : un recalcul qui ne change rien n'écrit rien ; une valeur modifiée ajoute la version
//!   suivante, l'historique reste ;
//! * seules les nuits **passées** comptent (le mois en cours se calcule jusqu'à la veille).
//!
//! Aucun test ne dépend de l'heure réelle (règle 33) : chaque commande reçoit son instant.

use crate::finances::publier;
use crate::internat_repo::map_sqlx;
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use ent_auth::Action;
use ent_events::{types, AggregateKind};
use ent_types::internat_argent::*;
use serde_json::json;
use sqlx::PgConnection;
use std::collections::{BTreeMap, HashSet};
use uuid::Uuid;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(map_sqlx(e))
}

fn invalide(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, msg)
}

/// Cause regroupée d'une nuit non servie (R-IT35) à partir du motif de retrait de l'attendu.
pub(crate) fn cause_regroupee(motif: &str) -> &'static str {
    match motif {
        "fermeture" => "fermeture",
        "stage" | "mobilite" => "stage",
        "sejour_scolaire" => "sejour_scolaire",
        "absence_annoncee" | "sortie" => "absence_famille",
        // Décision de l'établissement : exclusion et santé ne sont jamais nommées côté finances.
        "exclusion_internat" | "sante" => "decision_etablissement",
        _ => "autre",
    }
}

#[derive(Default, Debug, PartialEq, Eq)]
struct Compte {
    dues: i16,
    servies: i16,
    exceptionnelles: i16,
    non_servies: BTreeMap<&'static str, i16>,
}

/// Agrège une nuit d'un élève. `exceptionnelle` : nuit exceptionnelle active ; `du_rythme` : le rythme du séjour
/// couvre la nuit (l'attendu donne alors la priorité au rythme).
fn compter(
    c: &mut Compte,
    statut: &str,
    motif: Option<&str>,
    exceptionnelle: bool,
    du_rythme: bool,
) {
    match statut {
        "attendu" => {
            c.dues += 1;
            c.servies += 1;
        }
        "ajoute" => {
            c.servies += 1;
            c.exceptionnelles += 1;
        }
        // Une nuit exceptionnelle sur une nuit déjà due par le rythme reste due ; seule une nuit purement exceptionnelle
        // (hors rythme) retirée n'est ni due ni non servie.
        "retire" if !exceptionnelle || du_rythme => {
            c.dues += 1;
            *c.non_servies
                .entry(cause_regroupee(motif.unwrap_or("")))
                .or_insert(0) += 1;
        }
        _ => {}
    }
}

async fn jour_local_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    instant: DateTime<Utc>,
) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar("SELECT ($1::timestamptz AT TIME ZONE ent_internat_fuseau($2))::date")
        .bind(instant)
        .bind(etab)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)
}

/// Le rythme du séjour de l'élève couvre-t-il cette nuit (même règle que l'attendu de l'appel) ?
async fn du_rythme_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    nuit: NaiveDate,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_internat_sejour s \
          WHERE s.etablissement_id = $1 AND s.eleve_id = $2 AND s.du <= $3 AND (s.au IS NULL OR s.au >= $3) \
            AND COALESCE((SELECT CASE extract(dow FROM $3::date)::int \
                     WHEN 0 THEN r.dimanche WHEN 1 THEN r.lundi WHEN 2 THEN r.mardi WHEN 3 THEN r.mercredi \
                     WHEN 4 THEN r.jeudi WHEN 5 THEN r.vendredi ELSE r.samedi END \
                  FROM ent_internat_rythme r \
                 WHERE r.etablissement_id = $1 AND r.sejour_id = s.id AND r.du <= $3 \
                 ORDER BY r.du DESC LIMIT 1), false))",
    )
    .bind(etab)
    .bind(eleve)
    .bind(nuit)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

fn fin_de_mois(mois: NaiveDate) -> NaiveDate {
    let (a, m) = if mois.month() == 12 {
        (mois.year() + 1, 1)
    } else {
        (mois.year(), mois.month() + 1)
    };
    NaiveDate::from_ymd_opt(a, m, 1).unwrap() - Duration::days(1)
}

impl PgEnt {
    /// INT-233 : calcule les nuits du mois de chaque interne (nuits passées seulement) et ajoute une version quand une
    /// valeur change. Publie `internat.nuits_mois` (compteurs seulement) si au moins une version est ajoutée.
    pub async fn calculer_nuits_mois_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        s: &NuitsMoisCalculerDto,
        maintenant: DateTime<Utc>,
    ) -> Result<NuitsMoisResultatDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::InternatGerer)
            .await?;
        if s.mois.day() != 1 {
            return Err(invalide("le mois est désigné par son premier jour"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let aujourdhui = jour_local_tx(&mut tx, etab, maintenant).await?;
        let derniere = fin_de_mois(s.mois).min(aujourdhui - Duration::days(1));
        if derniere < s.mois {
            return Err(invalide("aucune nuit passée dans ce mois"));
        }
        // Verrou de transaction : deux calculs simultanés d'un même mois s'enchaînent.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text || $2::text, 41))")
            .bind(etab)
            .bind(s.mois)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let exceptionnelles: HashSet<(Uuid, NaiveDate)> = sqlx::query_as::<_, (Uuid, NaiveDate)>(
            "SELECT eleve_id, nuit FROM ent_internat_nuit_exceptionnelle \
              WHERE etablissement_id = $1 AND annulee_le IS NULL AND nuit BETWEEN $2 AND $3",
        )
        .bind(etab)
        .bind(s.mois)
        .bind(derniere)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let mut par_eleve: BTreeMap<Uuid, Compte> = BTreeMap::new();
        let mut nuit = s.mois;
        while nuit <= derniere {
            let lignes: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
                "SELECT eleve_id, statut, motif_code FROM ent_internat_attendu_calcule($1, $2)",
            )
            .bind(etab)
            .bind(nuit)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for (eleve, statut, motif) in lignes {
                let c = par_eleve.entry(eleve).or_default();
                let exc = exceptionnelles.contains(&(eleve, nuit));
                let rythme =
                    statut == "retire" && exc && du_rythme_tx(&mut tx, etab, eleve, nuit).await?;
                compter(c, &statut, motif.as_deref(), exc, rythme);
            }
            nuit += Duration::days(1);
        }
        let (mut nouvelles, mut inchangees) = (0_i64, 0_i64);
        let mut eleves = 0_i64;
        // Un élève déjà transmis dont les nuits disparaissent (séjour retiré ou raccourci) reçoit une version à zéro.
        let deja: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT eleve_id FROM ent_internat_nuit_mois WHERE etablissement_id = $1 AND mois = $2",
        )
        .bind(etab)
        .bind(s.mois)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for e in deja {
            par_eleve.entry(e).or_default();
        }
        for (eleve, c) in &par_eleve {
            let vide = c.dues == 0 && c.servies == 0 && c.exceptionnelles == 0;
            if !vide {
                eleves += 1;
            }
            let courante: Option<(Uuid, i32, i16, i16, i16, NaiveDate)> = sqlx::query_as(
                "SELECT id, version, dues, servies, exceptionnelles, jusqu_a FROM ent_internat_nuit_mois \
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND mois = $3 ORDER BY version DESC LIMIT 1",
            )
            .bind(etab)
            .bind(eleve)
            .bind(s.mois)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if vide && courante.is_none() {
                continue;
            }
            if let Some((id, _, d, sv, ex, ju)) = courante {
                let causes: Vec<(String, i16)> = sqlx::query_as(
                    "SELECT cause, nombre FROM ent_internat_nuit_non_servie \
                      WHERE etablissement_id = $1 AND nuit_mois_id = $2 ORDER BY cause",
                )
                .bind(etab)
                .bind(id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                let nouvelles_causes: Vec<(String, i16)> = c
                    .non_servies
                    .iter()
                    .map(|(k, v)| ((*k).to_string(), *v))
                    .collect();
                if (d, sv, ex, ju) == (c.dues, c.servies, c.exceptionnelles, derniere)
                    && causes == nouvelles_causes
                {
                    if !vide {
                        inchangees += 1;
                    }
                    continue;
                }
            }
            let version = courante.map_or(1, |(_, v, ..)| v + 1);
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_internat_nuit_mois \
                   (id, etablissement_id, eleve_id, mois, version, dues, servies, exceptionnelles, jusqu_a, calcule_le, calcule_par) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
            )
            .bind(id)
            .bind(etab)
            .bind(eleve)
            .bind(s.mois)
            .bind(version)
            .bind(c.dues)
            .bind(c.servies)
            .bind(c.exceptionnelles)
            .bind(derniere)
            .bind(maintenant)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            for (cause, n) in &c.non_servies {
                sqlx::query(
                    "INSERT INTO ent_internat_nuit_non_servie (etablissement_id, nuit_mois_id, cause, nombre) VALUES ($1,$2,$3,$4)",
                )
                .bind(etab)
                .bind(id)
                .bind(*cause)
                .bind(*n)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            nouvelles += 1;
        }
        if nouvelles > 0 {
            publier(
                &mut tx,
                etab,
                types::INTERNAT_NUITS_MOIS,
                AggregateKind::Internat,
                Uuid::new_v4(),
                None,
                json!({ "mois": s.mois.to_string(), "jusqu_a": derniere.to_string(), "eleves": eleves, "nouvelles_versions": nouvelles }),
                Some(actor),
                Causalite::default(),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(NuitsMoisResultatDto {
            mois: s.mois,
            jusqu_a: derniere,
            eleves,
            nouvelles_versions: nouvelles,
            inchangees,
        })
    }

    /// Nuits du mois en vigueur (dernière version par élève), pour la facturation ou le responsable de l'internat.
    pub async fn nuits_mois_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        mois: NaiveDate,
    ) -> Result<Vec<NuitsMoisDto>, EntDbError> {
        match self
            .fin_exiger(etab, actor, role, Action::InternatGerer)
            .await
        {
            Err(EntDbError::Forbidden) => {
                self.fin_exiger(etab, actor, role, Action::FacturationLire)
                    .await?
            }
            autre => autre?,
        }
        if mois.day() != 1 {
            return Err(invalide("le mois est désigné par son premier jour"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(Uuid, Uuid, i32, i16, i16, i16, NaiveDate, DateTime<Utc>)> = sqlx::query_as(
            "SELECT DISTINCT ON (eleve_id) id, eleve_id, version, dues, servies, exceptionnelles, jusqu_a, calcule_le \
               FROM ent_internat_nuit_mois WHERE etablissement_id = $1 AND mois = $2 \
              ORDER BY eleve_id, version DESC",
        )
        .bind(etab)
        .bind(mois)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (id, eleve_id, version, dues, servies, exceptionnelles, jusqu_a, calcule_le) in lignes {
            let causes: Vec<(String, i16)> = sqlx::query_as(
                "SELECT cause, nombre FROM ent_internat_nuit_non_servie \
                  WHERE etablissement_id = $1 AND nuit_mois_id = $2 ORDER BY cause",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            out.push(NuitsMoisDto {
                eleve_id,
                mois,
                version,
                dues,
                servies,
                exceptionnelles,
                non_servies: causes
                    .into_iter()
                    .map(|(cause, nombre)| NuitNonServieDto { cause, nombre })
                    .collect(),
                jusqu_a,
                calcule_le,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }
}

#[cfg(test)]
mod tests_purs {
    use super::*;

    #[test]
    fn causes_regroupees_sans_exclusion_ni_sante() {
        assert_eq!(
            cause_regroupee("exclusion_internat"),
            "decision_etablissement"
        );
        assert_eq!(cause_regroupee("sante"), "decision_etablissement");
        assert_eq!(cause_regroupee("absence_annoncee"), "absence_famille");
        assert_eq!(cause_regroupee("mobilite"), "stage");
        assert_eq!(cause_regroupee("inconnu"), "autre");
    }

    #[test]
    fn comptes_par_statut() {
        let mut c = Compte::default();
        compter(&mut c, "attendu", None, false, false);
        compter(&mut c, "retire", Some("fermeture"), false, false);
        compter(&mut c, "retire", Some("sante"), false, false);
        compter(&mut c, "retire", Some("sortie"), true, false);
        compter(&mut c, "retire", Some("fermeture"), true, true);
        compter(&mut c, "ajoute", None, true, false);
        compter(&mut c, "non_attendu", None, false, false);
        assert_eq!((c.dues, c.servies, c.exceptionnelles), (4, 2, 1));
        assert_eq!(c.non_servies.get("fermeture"), Some(&2));
        assert_eq!(c.non_servies.get("decision_etablissement"), Some(&1));
    }

    #[test]
    fn fin_de_mois_calculee() {
        assert_eq!(
            fin_de_mois(NaiveDate::from_ymd_opt(2026, 2, 1).unwrap()),
            NaiveDate::from_ymd_opt(2026, 2, 28).unwrap()
        );
        assert_eq!(
            fin_de_mois(NaiveDate::from_ymd_opt(2026, 12, 1).unwrap()),
            NaiveDate::from_ymd_opt(2026, 12, 31).unwrap()
        );
    }
}
