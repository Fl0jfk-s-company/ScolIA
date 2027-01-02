//! Socle 45, BIB6 : fréquentation agrégée du CDI (CDI-204, aucun nom) et alerte des non arrivés (CDI-198). La présence
//! au CDI n'entre dans aucun compteur d'assiduité (R-CDI28).

use chrono::{Duration, NaiveDate};
use ent_auth::Action;
use ent_types::cdi_lieu::{CaseFrequentationDto, FrequentationCdiDto, ReglageNonArrivesDto};
use sqlx::Row;
use uuid::Uuid;

use crate::acces_controle::comptes_avec_action;
use crate::cdi_reservation::exiger_module_actif;
use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::db;
use crate::sante_s1::refus;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::{ContexteSysteme, TenantTx};

impl PgEnt {
    /// Passages (venues pointées arrivées) sur la période, par jour de semaine et heure d'arrivée. Le nombre d'élèves
    /// distincts n'est donné qu'à partir de cinq.
    pub async fn cdi_frequentation_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<FrequentationCdiDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiCataloguer).await?;
        if au < du || au - du > Duration::days(400) {
            return Err(refus(RefusMetier::Invalide, "choisissez une période de 400 jours au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (passages, eleves, envoyes, jours): (i64, i64, i64, i64) = sqlx::query_as(
            "SELECT count(*), count(DISTINCT eleve_id), count(*) FILTER (WHERE source = 'envoi_vs'), count(DISTINCT jour)
               FROM ent_cdi_venue WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3 AND statut IN ('present', 'parti')")
            .bind(etab).bind(du).bind(au).fetch_one(&mut *tx).await.map_err(db)?;
        let cases = sqlx::query(
            "SELECT extract(isodow FROM jour)::smallint AS jour_semaine,
                    extract(hour FROM COALESCE(arrivee, debut))::smallint AS heure, count(*) AS passages
               FROM ent_cdi_venue WHERE etablissement_id = $1 AND jour BETWEEN $2 AND $3 AND statut IN ('present', 'parti')
              GROUP BY 1, 2 ORDER BY 1, 2")
            .bind(etab).bind(du).bind(au).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(FrequentationCdiDto {
            passages,
            eleves: (eleves >= 5).then_some(eleves),
            envoyes_par_la_vie_scolaire: envoyes,
            jours_ouverts: jours,
            cases: cases.iter().map(|r| CaseFrequentationDto {
                jour_semaine: r.get("jour_semaine"),
                heure: r.get("heure"),
                passages: r.get("passages"),
            }).collect(),
        })
    }

    pub async fn cdi_reglage_non_arrives_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<ReglageNonArrivesDto, EntDbError> {
        if self.pret_exiger(etab, acteur, role, Action::CdiCataloguer).await.is_err() {
            self.pret_exiger(etab, acteur, role, Action::CdiPreter).await?;
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(bool, i16)> = sqlx::query_as(
            "SELECT alerte_non_arrive, non_arrive_minutes FROM ent_cdi_parametres WHERE etablissement_id = $1")
            .bind(etab).fetch_optional(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (actif, minutes) = r.unwrap_or((true, 10));
        Ok(ReglageNonArrivesDto { actif, minutes })
    }

    pub async fn cdi_reglage_non_arrives_poser_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        r: ReglageNonArrivesDto,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiCataloguer).await?;
        if !(1..=60).contains(&r.minutes) {
            return Err(refus(RefusMetier::Invalide, "le délai va de 1 à 60 minutes"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        exiger_module_actif(&mut tx, etab).await?;
        sqlx::query("UPDATE ent_cdi_parametres SET alerte_non_arrive = $2, non_arrive_minutes = $3, modifie_le = now(), modifie_par = $4
                      WHERE etablissement_id = $1")
            .bind(etab).bind(r.actif).bind(r.minutes).bind(acteur).execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)
    }

    /// Une alerte par venue, pendant le créneau attendu seulement ; aucun nom dans la notification.
    pub async fn cdi_non_arrives_tache(&self) -> Result<usize, EntDbError> {
        let mut n = 0;
        for etab in crate::tenant_tx::etablissements_systeme(self.pool(), ContexteSysteme::JobPlanifie("cdi.non_arrives")).await.map_err(db)? {
            let jour = domain_eleve::horloge::jour_paris();
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let venues: Vec<Uuid> = sqlx::query_scalar(
                "UPDATE ent_cdi_venue v SET alerte_le = now()
                   FROM ent_cdi_parametres p
                  WHERE v.etablissement_id = $1 AND p.etablissement_id = v.etablissement_id AND p.actif AND p.alerte_non_arrive
                    AND v.jour = $2 AND v.statut = 'attendu' AND v.alerte_le IS NULL
                    AND (now() AT TIME ZONE 'Europe/Paris')::time >= v.debut + make_interval(mins => p.non_arrive_minutes::int)
                    AND (now() AT TIME ZONE 'Europe/Paris')::time < v.fin
                  RETURNING v.id")
                .bind(etab).bind(jour).fetch_all(&mut *tx).await.map_err(db)?;
            if !venues.is_empty() {
                let comptes = comptes_avec_action(self, &mut tx, etab, jour, Action::AssiduiteSuivre).await?;
                for venue in &venues {
                    let avis = Avis {
                        etablissement_id: etab,
                        kind: "cdi.non_arrive",
                        titre: "Un élève attendu au CDI n'est pas arrivé",
                        corps: "Ouvrez la journée du CDI pour voir qui manque.",
                        eleve_id: None,
                        objet_id: *venue,
                        cle: format!("cdi:non_arrive:{venue}"),
                    };
                    notifier_comptes(&mut tx, &avis, &comptes).await?;
                    n += 1;
                }
            }
            tx.commit().await.map_err(db)?;
        }
        Ok(n)
    }
}
