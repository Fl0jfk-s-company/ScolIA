//! Socle 51 (post-bac et apprentissage), lot PBA6, partie « calendrier d'alternance » (`docs/socles/51_POST_BAC_APPRENTISSAGE.md`
//! §13.1, §20.5 ; PBA-170 à PBA-174 ; R-PBA10, R-PBA14) :
//!
//! * un calendrier par **groupe** (le sous-public des apprentis) et par année, **versionné** : une version en préparation à la
//!   fois, **figée à la publication** (base), une nouvelle version la remplace ;
//! * des **exceptions individuelles** datées et motivées (entreprise à un autre rythme) ;
//! * [`PgEnt::alternance_lieu_a`] : où est attendu un élève un jour donné. Seuls les **apprentis** (statut daté PBA1 au jour du
//!   fait, R-PBA3) suivent un calendrier ; exception d'abord, puis le calendrier publié le plus récent des groupes de l'élève ;
//! * [`PgEnt::alternance_taux_centre`] : part des jours en centre (contrôle des 25 %, PBA-173 ; en jours, les heures viennent avec
//!   les emplois du temps et les contrats).
//!
//! Hors lot : heures réalisées, information de l'employeur, attestations, titulaires d'un apprenti mineur (dépendent du contrat,
//! PBA7), fermeture du centre (R-PBA15, après l'emploi du temps), événements, écrans, branchement de l'appel (PBA-174).
//! Droit : `apprentissage.calendrier` (aucun rôle par défaut).

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{Datelike, Duration, NaiveDate, Weekday};
use domain_eleve::DomainError;
use ent_auth::Action;
use uuid::Uuid;

pub const LIEUX: [&str; 3] = ["centre", "entreprise", "conge"];
/// Durée maximale d'un calendrier saisi d'un bloc (une année scolaire et sa marge).
const JOURS_MAX: usize = 400;

/// Où un élève est attendu un jour donné.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LieuAttendu {
    /// L'élève n'est pas apprenti ce jour-là : le calendrier ne s'applique pas, il est attendu comme tout élève.
    NonApprenti,
    /// Apprenti sans calendrier publié ou sans ligne pour ce jour : attendu (défaut prudent), à compléter.
    SansCalendrier,
    Centre,
    Entreprise,
    Conge,
}

impl LieuAttendu {
    fn depuis(code: &str) -> Self {
        match code {
            "centre" => Self::Centre,
            "entreprise" => Self::Entreprise,
            _ => Self::Conge,
        }
    }
    /// L'appel attend-il l'élève (R-PBA10) ? Seul « en entreprise » et « congé » le dispensent.
    pub fn attendu_en_centre(self) -> bool {
        matches!(
            self,
            Self::NonApprenti | Self::SansCalendrier | Self::Centre
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct CalendrierAlternance {
    pub id: Uuid,
    pub groupe_id: Uuid,
    pub annee_id: Uuid,
    pub libelle: String,
    pub version: i32,
    pub publie: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TauxCentre {
    pub jours_centre: i64,
    pub jours_total: i64,
    pub pourcent: f64,
    pub sous_le_seuil: bool,
}

/// Rythme régulier : des semaines (lundi à vendredi) alternées en centre et en entreprise, de `du` à `au` inclus. Les
/// week-ends ne sont pas écrits. `semaines_centre` et `semaines_entreprise` valent au moins 1 ; `depart_centre` choisit le
/// début du cycle.
pub fn rythme_en_semaines(
    du: NaiveDate,
    au: NaiveDate,
    semaines_centre: u32,
    semaines_entreprise: u32,
    depart_centre: bool,
) -> Result<Vec<(NaiveDate, &'static str)>, EntDbError> {
    if semaines_centre == 0 || semaines_entreprise == 0 {
        return Err(refus(
            "un rythme compte au moins une semaine en centre et une en entreprise",
        ));
    }
    if au < du || (au - du).num_days() as usize > JOURS_MAX {
        return Err(refus("période du calendrier invalide ou trop longue"));
    }
    let cycle = (semaines_centre + semaines_entreprise) as i64;
    let lundi0 = du - Duration::days(du.weekday().num_days_from_monday() as i64);
    let mut v = Vec::new();
    let mut j = du;
    while j <= au {
        if !matches!(j.weekday(), Weekday::Sat | Weekday::Sun) {
            let semaine = (j - lundi0).num_days() / 7;
            let rang = semaine.rem_euclid(cycle) as u32;
            let en_centre = if depart_centre {
                rang < semaines_centre
            } else {
                rang >= semaines_entreprise
            };
            v.push((j, if en_centre { "centre" } else { "entreprise" }));
        }
        j += Duration::days(1);
    }
    Ok(v)
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn controler_jours(jours: &[(NaiveDate, String)]) -> Result<(), EntDbError> {
    if jours.is_empty() || jours.len() > JOURS_MAX {
        return Err(refus("un calendrier compte de 1 à 400 jours"));
    }
    let mut vus = std::collections::HashSet::new();
    for (j, l) in jours {
        if !LIEUX.contains(&l.as_str()) {
            return Err(refus("lieu inconnu (centre, entreprise ou congé)"));
        }
        if !vus.insert(*j) {
            return Err(refus("un jour n'est listé qu'une fois"));
        }
    }
    Ok(())
}

/// Listes de choix des écrans de calendrier : (id, libellé) des années, (id, année, libellé) des groupes,
/// (id, libellé, année, version, publié) des calendriers.
#[derive(Debug, Clone, Default)]
pub struct OptionsAlternance {
    pub annees: Vec<(Uuid, String)>,
    pub groupes: Vec<(Uuid, Uuid, String)>,
    pub calendriers: Vec<(Uuid, String, Uuid, i32, bool)>,
}

impl PgEnt {
    /// Le calendrier d'alternance **de l'apprenti connecté** (son compte est rattaché à l'élève) sur une période de 93 jours au plus :
    /// lieu de chaque jour publié (exceptions individuelles comprises). Aucun droit de catalogue ; un compte sans élève obtient une liste vide.
    pub async fn mon_calendrier_alternance(
        &self,
        etab: Uuid,
        user: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<(NaiveDate, String)>, EntDbError> {
        if au < du || (au - du).num_days() > 92 {
            return Err(refus("période de 93 jours au plus"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let eleves: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(user)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut v = Vec::new();
        for (e,) in eleves {
            v.extend(crate::postbac_pba7::lieux_sur(&mut tx, etab, e, du, au).await?);
        }
        v.sort();
        v.dedup();
        Ok(v)
    }

    async fn alternance_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::ApprentissageCalendrier)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Années, groupes et calendriers existants, pour les choisir dans une liste (aucun identifiant à coller).
    pub async fn alternance_options(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<OptionsAlternance, EntDbError> {
        self.alternance_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annees: Vec<(Uuid, String)> = sqlx::query_as("SELECT id, libelle FROM ent_annee_scolaire WHERE etablissement_id = $1 ORDER BY date_debut DESC, id")
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let groupes: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT id, annee_id,
                    COALESCE(NULLIF(btrim(libelle), ''), code)
                    || CASE WHEN position('|' in code) > 0 THEN ' (' || split_part(code, '|', 1) || ')' ELSE '' END
               FROM ent_groupe
              WHERE etablissement_id = $1 AND ferme_le IS NULL ORDER BY 3, id LIMIT 2000",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let calendriers: Vec<(Uuid, String, Uuid, i32, bool)> = sqlx::query_as(
            "SELECT id, libelle, annee_id, version::int, publie_le IS NOT NULL FROM ent_alternance_calendrier
              WHERE etablissement_id = $1 ORDER BY annee_id, libelle, version DESC LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(OptionsAlternance {
            annees,
            groupes,
            calendriers,
        })
    }

    /// PBA-170 : crée la première version (en préparation) du calendrier d'un groupe pour une année. Une version en préparation
    /// existe déjà : refus (la compléter ou la publier). Après une publication, la version suivante se crée par
    /// [`PgEnt::alternance_nouvelle_version`].
    pub async fn alternance_creer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        groupe: Uuid,
        annee: Uuid,
        libelle: &str,
        jours: &[(NaiveDate, String)],
    ) -> Result<Uuid, EntDbError> {
        self.alternance_exiger(etab, acteur, role).await?;
        controler_jours(jours)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_alternance_calendrier WHERE etablissement_id = $1 AND groupe_id = $2 AND annee_id = $3",
        )
        .bind(etab)
        .bind(groupe)
        .bind(annee)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if n > 0 {
            return Err(conflit(
                "ce groupe a déjà un calendrier cette année : créer une nouvelle version",
            ));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_alternance_calendrier (id, etablissement_id, groupe_id, annee_id, libelle, version, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,1,$6)",
        )
        .bind(id)
        .bind(etab)
        .bind(groupe)
        .bind(annee)
        .bind(libelle)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23514") => refus("libellé vide ou trop long"),
            _ => db(e),
        })?;
        Self::alternance_ecrire_jours(&mut tx, etab, id, jours).await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    async fn alternance_ecrire_jours(
        tx: &mut TenantTx<'static>,
        etab: Uuid,
        calendrier: Uuid,
        jours: &[(NaiveDate, String)],
    ) -> Result<(), EntDbError> {
        for (j, l) in jours {
            sqlx::query(
                "INSERT INTO ent_alternance_jour (etablissement_id, calendrier_id, jour, lieu) VALUES ($1,$2,$3,$4) \
                 ON CONFLICT (calendrier_id, jour) DO UPDATE SET lieu = EXCLUDED.lieu",
            )
            .bind(etab)
            .bind(calendrier)
            .bind(j)
            .bind(l)
            .execute(&mut **tx)
            .await
            .map_err(|e| match &e {
                sqlx::Error::Database(d) if d.message().contains("figés") => conflit("calendrier publié : figé"),
                _ => db(e),
            })?;
        }
        Ok(())
    }

    /// Complète ou corrige les jours d'une version en préparation.
    pub async fn alternance_ecrire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        calendrier: Uuid,
        jours: &[(NaiveDate, String)],
    ) -> Result<(), EntDbError> {
        self.alternance_exiger(etab, acteur, role).await?;
        controler_jours(jours)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c: Option<(bool,)> = sqlx::query_as(
            "SELECT publie_le IS NOT NULL FROM ent_alternance_calendrier WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(calendrier)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if c.ok_or_else(introuvable)?.0 {
            return Err(conflit("calendrier publié : figé"));
        }
        Self::alternance_ecrire_jours(&mut tx, etab, calendrier, jours).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PBA-172 : publie la version en préparation (non vide). Elle est figée et remplace la précédente.
    pub async fn alternance_publier(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        calendrier: Uuid,
    ) -> Result<(), EntDbError> {
        self.alternance_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_alternance_jour WHERE etablissement_id = $1 AND calendrier_id = $2")
            .bind(etab)
            .bind(calendrier)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if n == 0 {
            return Err(conflit("un calendrier vide ne se publie pas"));
        }
        let r = sqlx::query(
            "UPDATE ent_alternance_calendrier SET publie_le = now() WHERE etablissement_id = $1 AND id = $2 AND publie_le IS NULL",
        )
        .bind(etab)
        .bind(calendrier)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(conflit("calendrier introuvable ou déjà publié"));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ouvre la version suivante (copie des jours) d'un calendrier publié, pour le corriger.
    pub async fn alternance_nouvelle_version(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        calendrier: Uuid,
    ) -> Result<Uuid, EntDbError> {
        self.alternance_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c: Option<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT groupe_id, annee_id, libelle FROM ent_alternance_calendrier WHERE etablissement_id = $1 AND id = $2 AND publie_le IS NOT NULL",
        )
        .bind(etab)
        .bind(calendrier)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (groupe, annee, libelle) =
            c.ok_or_else(|| conflit("calendrier introuvable ou pas encore publié"))?;
        let (max,): (i32,) = sqlx::query_as(
            "SELECT COALESCE(max(version), 0) FROM ent_alternance_calendrier WHERE etablissement_id = $1 AND groupe_id = $2 AND annee_id = $3",
        )
        .bind(etab)
        .bind(groupe)
        .bind(annee)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_alternance_calendrier (id, etablissement_id, groupe_id, annee_id, libelle, version, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(groupe)
        .bind(annee)
        .bind(libelle)
        .bind(max + 1)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("une version est déjà en préparation"),
            _ => db(e),
        })?;
        sqlx::query(
            "INSERT INTO ent_alternance_jour (etablissement_id, calendrier_id, jour, lieu) \
             SELECT etablissement_id, $3, jour, lieu FROM ent_alternance_jour WHERE etablissement_id = $1 AND calendrier_id = $2",
        )
        .bind(etab)
        .bind(calendrier)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// PBA-171 : exception individuelle (un jour, un lieu, un motif obligatoire). Remplace l'exception du même jour **en gardant la trace** (journal en ajout seul, migration 3029) ; l'élève doit être, ce
    /// jour-là, dans un groupe qui a un calendrier publié (sinon l'exception ne vise personne).
    pub async fn alternance_exception(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        jour: NaiveDate,
        lieu: &str,
        motif: &str,
    ) -> Result<(), EntDbError> {
        self.alternance_exiger(etab, acteur, role).await?;
        if !LIEUX.contains(&lieu) {
            return Err(refus("lieu inconnu (centre, entreprise ou congé)"));
        }
        if motif.trim().is_empty() || motif.chars().count() > 300 {
            return Err(refus("un motif est requis (300 caractères au plus)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (dans_un_groupe,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_groupes_eleve_jour($1, $3, $2) g \
               JOIN ent_alternance_calendrier c ON c.etablissement_id = $1 AND c.groupe_id = g.groupe_id AND c.publie_le IS NOT NULL)",
        )
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !dans_un_groupe {
            return Err(refus(
                "l'élève n'est dans aucun groupe doté d'un calendrier publié à cette date",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_alternance_exception (id, etablissement_id, eleve_id, jour, lieu, motif, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7) \
             ON CONFLICT (etablissement_id, eleve_id, jour) DO UPDATE SET lieu = EXCLUDED.lieu, motif = EXCLUDED.motif, \
                cree_par_user_id = EXCLUDED.cree_par_user_id, cree_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .bind(lieu)
        .bind(motif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(|e| match &e {
            sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
            _ => db(e),
        })?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Où l'élève est attendu un jour donné (R-PBA10, R-PBA3).
    pub async fn alternance_lieu_a(
        &self,
        etab: Uuid,
        eleve: Uuid,
        jour: NaiveDate,
    ) -> Result<LieuAttendu, EntDbError> {
        let mut conn = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let statut: Option<(String,)> = sqlx::query_as(
            "SELECT statut FROM ent_eleve_statut WHERE etablissement_id = $1 AND eleve_id = $2 AND du <= $3 AND (au IS NULL OR au > $3)",
        )
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        if statut.as_ref().map(|s| s.0.as_str()) != Some("apprenti") {
            return Ok(LieuAttendu::NonApprenti);
        }
        let ex: Option<(String,)> = sqlx::query_as(
            "SELECT lieu FROM ent_alternance_exception WHERE etablissement_id = $1 AND eleve_id = $2 AND jour = $3",
        )
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        if let Some((l,)) = ex {
            return Ok(LieuAttendu::depuis(&l));
        }
        // Calendrier publié le plus récent (version la plus haute) parmi les groupes de l'élève, pour ce jour.
        let l: Option<(String,)> = sqlx::query_as(
            "SELECT j.lieu FROM ent_groupes_eleve_jour($1, $3, $2) g \
               JOIN ent_alternance_calendrier c ON c.etablissement_id = $1 AND c.groupe_id = g.groupe_id AND c.publie_le IS NOT NULL \
               JOIN ent_alternance_jour j ON j.etablissement_id = c.etablissement_id AND j.calendrier_id = c.id AND j.jour = $3 \
              ORDER BY c.version DESC LIMIT 1",
        )
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        Ok(l.map(|(l,)| LieuAttendu::depuis(&l))
            .unwrap_or(LieuAttendu::SansCalendrier))
    }

    /// PBA-173 : part des jours en centre d'un calendrier (congés exclus), à comparer au seuil (25 % par défaut, R-PBA14 ; le
    /// minimum du diplôme est un autre seuil, passé en pourcentage).
    pub async fn alternance_taux_centre(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        calendrier: Uuid,
        seuil_pourcent: Option<f64>,
    ) -> Result<TauxCentre, EntDbError> {
        self.alternance_exiger(etab, acteur, role).await?;
        let seuil = seuil_pourcent.unwrap_or(25.0);
        if !(0.0..=100.0).contains(&seuil) {
            return Err(refus("seuil en pourcentage, de 0 à 100"));
        }
        let mut conn = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (c, t): (i64, i64) = sqlx::query_as(
            "SELECT count(*) FILTER (WHERE lieu = 'centre'), count(*) FILTER (WHERE lieu IN ('centre', 'entreprise')) \
               FROM ent_alternance_jour WHERE etablissement_id = $1 AND calendrier_id = $2",
        )
        .bind(etab)
        .bind(calendrier)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
        let pourcent = if t == 0 {
            0.0
        } else {
            c as f64 * 100.0 / t as f64
        };
        Ok(TauxCentre {
            jours_centre: c,
            jours_total: t,
            pourcent,
            sous_le_seuil: pourcent < seuil,
        })
    }

    /// Lit un calendrier et ses jours.
    pub async fn alternance_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        calendrier: Uuid,
    ) -> Result<(CalendrierAlternance, Vec<(NaiveDate, String)>), EntDbError> {
        self.alternance_exiger(etab, acteur, role).await?;
        let mut conn = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c: Option<CalendrierAlternance> = sqlx::query_as(
            "SELECT id, groupe_id, annee_id, libelle, version, publie_le IS NOT NULL AS publie FROM ent_alternance_calendrier \
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(calendrier)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        let jours: Vec<(NaiveDate, String)> = sqlx::query_as(
            "SELECT jour, lieu FROM ent_alternance_jour WHERE etablissement_id = $1 AND calendrier_id = $2 ORDER BY jour",
        )
        .bind(etab)
        .bind(calendrier)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        Ok((c.ok_or_else(introuvable)?, jours))
    }
}

#[cfg(test)]
mod tests_rythme {
    use super::*;

    #[test]
    fn rythme_deux_semaines_deux_semaines() {
        let lundi = NaiveDate::from_ymd_opt(2026, 9, 7).unwrap();
        let v = rythme_en_semaines(lundi, lundi + Duration::days(27), 2, 2, true).unwrap();
        assert_eq!(v.len(), 20, "quatre semaines de cinq jours, sans week-end");
        let centre = |i: usize| v[i].1 == "centre";
        assert!(centre(0) && centre(9) && !centre(10) && !centre(19));
        // Départ en entreprise : le cycle s'inverse.
        let w = rythme_en_semaines(lundi, lundi + Duration::days(27), 2, 2, false).unwrap();
        assert_eq!(w[0].1, "entreprise");
        assert_eq!(w[10].1, "centre");
        // Une semaine en centre pour trois en entreprise, départ au milieu de semaine.
        let mercredi = lundi + Duration::days(2);
        let x = rythme_en_semaines(mercredi, mercredi + Duration::days(20), 1, 3, true).unwrap();
        assert_eq!(x[0], (mercredi, "centre"));
        assert!(rythme_en_semaines(lundi, lundi, 0, 2, true).is_err());
        assert!(rythme_en_semaines(lundi, lundi - Duration::days(1), 1, 1, true).is_err());
    }
}
