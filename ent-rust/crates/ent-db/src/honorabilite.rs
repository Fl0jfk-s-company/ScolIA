//! **Contrôle d'honorabilité** de tout adulte au contact des élèves (migration 7930). La loi adoptée le 17 décembre 2026
//! impose un contrôle avant la prise de fonctions puis au moins une fois par an ; tant qu'elle n'est pas en application,
//! ce module **informe** (qui reste à vérifier, ce qui arrive à échéance) et ne bloque personne. La garde de nuit de
//! l'internat (réglage `garde_honorabilite`) lit ces vérifications en plus des siennes.
//!
//! On n'enregistre que statut, origine, date et échéance : jamais le contenu d'un casier. Tout est réservé à
//! `personnels.confidentiel.gerer` ; chaque lecture est journalisée.

use chrono::{DateTime, Days, Months, NaiveDate, Utc};
use ent_auth::Action;
use ent_types::obligations::*;
use uuid::Uuid;

use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const STATUTS: [&str; 2] = ["valide", "non_valide"];
const ORIGINES: [&str; 2] = ["attestation", "rectorat"];
const CATEGORIES: [&str; 5] = [
    "salarie",
    "benevole",
    "intervenant",
    "accompagnateur",
    "stagiaire",
];

/// État d'un adulte à la date `jour`, d'après sa dernière vérification.
pub fn etat(
    derniere: Option<(&str, NaiveDate)>,
    jour: NaiveDate,
    preavis_jours: i16,
) -> &'static str {
    match derniere {
        None => "a_verifier",
        Some(("non_valide", _)) => "non_valide",
        Some((_, echeance)) if echeance < jour => "echue",
        Some((_, echeance))
            if jour
                .checked_add_days(Days::new(u64::from(preavis_jours.max(0).unsigned_abs())))
                .is_some_and(|limite| echeance <= limite) =>
        {
            "bientot_echue"
        }
        Some(_) => "valide",
    }
}

/// Échéance retenue : au plus la durée réglée après la vérification ; une date plus courte est admise.
pub fn echeance_retenue(
    verifie_le: NaiveDate,
    saisie: Option<NaiveDate>,
    validite_mois: i16,
) -> Option<NaiveDate> {
    let max = verifie_le.checked_add_months(Months::new(u32::from(
        validite_mois.clamp(1, 12).unsigned_abs(),
    )))?;
    match saisie {
        None => Some(max),
        Some(e) if e > verifie_le && e <= max => Some(e),
        Some(_) => None,
    }
}

#[derive(sqlx::FromRow)]
struct Ligne {
    user_id: Option<Uuid>,
    personne_id: Option<Uuid>,
    nom: String,
    categorie: String,
    statut: Option<String>,
    origine: Option<String>,
    verifie_le: Option<NaiveDate>,
    echeance: Option<NaiveDate>,
}

impl PgEnt {
    async fn hono_exiger(&self, etab: Uuid, actor: Uuid, role: &str) -> Result<(), EntDbError> {
        self.fin_exiger(etab, actor, role, Action::PersonnelsConfidentielGerer)
            .await
    }

    async fn hono_reglage_lu(&self, etab: Uuid) -> Result<ReglageHonorabiliteDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(i16, i16)> = sqlx::query_as(
            "SELECT validite_mois, preavis_jours FROM ent_hono_reglage WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (validite_mois, preavis_jours) = r.unwrap_or((12, 45));
        Ok(ReglageHonorabiliteDto {
            validite_mois,
            preavis_jours,
        })
    }

    pub async fn hono_reglage_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<ReglageHonorabiliteDto, EntDbError> {
        self.hono_exiger(etab, actor, role).await?;
        self.hono_reglage_lu(etab).await
    }

    pub async fn hono_regler_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        r: &ReglageHonorabiliteDto,
    ) -> Result<ReglageHonorabiliteDto, EntDbError> {
        self.hono_exiger(etab, actor, role).await?;
        if !(1..=12).contains(&r.validite_mois) || !(0..=180).contains(&r.preavis_jours) {
            return Err(refus("validité : 1 à 12 mois ; alerte : 0 à 180 jours"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_hono_reglage (etablissement_id, validite_mois, preavis_jours, modifie_par) VALUES ($1,$2,$3,$4) \
             ON CONFLICT (etablissement_id) DO UPDATE SET validite_mois = $2, preavis_jours = $3, modifie_par = $4, modifie_le = now()",
        )
        .bind(etab)
        .bind(r.validite_mois)
        .bind(r.preavis_jours)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(*r)
    }

    pub async fn hono_ajouter_adulte_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &NouvelAdulteBody,
    ) -> Result<Uuid, EntDbError> {
        self.hono_exiger(etab, actor, role).await?;
        let (nom, prenom) = (b.nom.trim(), b.prenom.trim());
        if nom.is_empty()
            || prenom.is_empty()
            || nom.chars().count() > 120
            || prenom.chars().count() > 120
        {
            return Err(refus(
                "indiquez le nom et le prénom (120 caractères au plus)",
            ));
        }
        if !CATEGORIES.contains(&b.categorie.as_str()) {
            return Err(refus("catégorie inconnue"));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_hono_personne (id, etablissement_id, nom, prenom, categorie, cree_par) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id).bind(etab).bind(nom).bind(prenom).bind(&b.categorie).bind(actor)
            .execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// L'adulte saisi ne vient plus : il sort du suivi, ses vérifications passées restent.
    pub async fn hono_retirer_adulte_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        personne: Uuid,
    ) -> Result<(), EntDbError> {
        self.hono_exiger(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_hono_personne SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL")
            .bind(etab).bind(personne).execute(&mut *tx).await.map_err(db)?.rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(crate::vie_scolaire::introuvable());
        }
        Ok(())
    }

    pub async fn hono_verifier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &VerificationHonorabiliteBody,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        self.hono_exiger(etab, actor, role).await?;
        if !STATUTS.contains(&b.statut.as_str()) || !ORIGINES.contains(&b.origine.as_str()) {
            return Err(refus("statut ou origine inconnus"));
        }
        if b.user_id.is_some() == b.personne_id.is_some() {
            return Err(refus("désignez un compte ou un adulte saisi"));
        }
        if b.user_id == Some(actor) {
            return Err(refus("nul n'enregistre sa propre vérification"));
        }
        if b.verifie_le > domain_eleve::horloge::date_paris(maintenant) {
            return Err(refus("la vérification est passée ou du jour"));
        }
        let regl = self.hono_reglage_lu(etab).await?;
        let echeance =
            echeance_retenue(b.verifie_le, b.echeance, regl.validite_mois).ok_or_else(|| {
                refus("l'échéance suit la vérification et ne dépasse pas la durée réglée")
            })?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let connu: bool = match b.user_id {
            Some(u) => sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve') AND etat <> 'ferme')")
                .bind(etab).bind(u).fetch_one(&mut *tx).await,
            None => sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_hono_personne WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL)")
                .bind(etab).bind(b.personne_id).fetch_one(&mut *tx).await,
        }
        .map_err(db)?;
        if !connu {
            return Err(crate::vie_scolaire::introuvable());
        }
        sqlx::query("INSERT INTO ent_hono_verification (id, etablissement_id, user_id, personne_id, statut, origine, verifie_le, echeance, saisi_par) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)")
            .bind(Uuid::new_v4()).bind(etab).bind(b.user_id).bind(b.personne_id).bind(&b.statut).bind(&b.origine)
            .bind(b.verifie_le).bind(echeance).bind(actor)
            .execute(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Tous les adultes : comptes du personnel (automatiques) et adultes saisis, les urgences d'abord.
    pub async fn hono_lister_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<AdulteHonorabiliteDto>, EntDbError> {
        self.hono_exiger(etab, actor, role).await?;
        let regl = self.hono_reglage_lu(etab).await?;
        let jour = domain_eleve::horloge::date_paris(maintenant);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_hono_lecture (id, etablissement_id, lu_par) VALUES ($1,$2,$3)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // La dernière saisie fait foi, qu'elle vienne d'ici ou de l'internat (migration 7257) ; l'internat admet des
        // échéances plus longues, ramenées ici à la durée réglée. Un accès fermé (départ) sort du suivi.
        let lignes: Vec<Ligne> = sqlx::query_as(
            "WITH v AS (
                SELECT user_id, personne_id, statut, origine, verifie_le, echeance, saisi_le
                  FROM ent_hono_verification WHERE etablissement_id = $1
                UNION ALL
                SELECT user_id, NULL::uuid, statut, 'attestation', verifie_le,
                       LEAST(echeance, (verifie_le + make_interval(months => $2))::date), saisi_le
                  FROM ent_internat_honorabilite WHERE etablissement_id = $1),
             d AS (SELECT DISTINCT ON (user_id, personne_id) * FROM v ORDER BY user_id, personne_id, saisi_le DESC)
             SELECT m.user_id, NULL::uuid AS personne_id, COALESCE(u.display_name, u.email) AS nom, m.role AS categorie,
                    d.statut, d.origine, d.verifie_le, d.echeance
               FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
               LEFT JOIN d ON d.user_id = m.user_id
              WHERE m.etablissement_id = $1 AND m.role NOT IN ('parent', 'eleve') AND m.etat <> 'ferme'
                AND (m.date_fin IS NULL OR m.date_fin >= $3)
             UNION ALL
             SELECT NULL::uuid, p.id, p.nom || ' ' || p.prenom, p.categorie, d.statut, d.origine, d.verifie_le, d.echeance
               FROM ent_hono_personne p LEFT JOIN d ON d.personne_id = p.id
              WHERE p.etablissement_id = $1 AND p.retire_le IS NULL",
        )
        .bind(etab)
        .bind(i32::from(regl.validite_mois))
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut sortie: Vec<AdulteHonorabiliteDto> = lignes
            .into_iter()
            .map(|l| {
                let e = etat(
                    l.statut.as_deref().zip(l.echeance),
                    jour,
                    regl.preavis_jours,
                );
                AdulteHonorabiliteDto {
                    user_id: l.user_id,
                    personne_id: l.personne_id,
                    nom: l.nom,
                    categorie: l.categorie,
                    etat: e.to_string(),
                    verifie_le: l.verifie_le,
                    echeance: l.echeance,
                    origine: l.origine,
                }
            })
            .collect();
        let rang = |e: &str| match e {
            "non_valide" => 0,
            "echue" => 1,
            "a_verifier" => 2,
            "bientot_echue" => 3,
            _ => 4,
        };
        sortie.sort_by(|a, b| {
            (rang(&a.etat), a.nom.to_lowercase()).cmp(&(rang(&b.etat), b.nom.to_lowercase()))
        });
        Ok(sortie)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(a: i32, m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(a, m, j).expect("date")
    }

    #[test]
    fn l_etat_suit_l_echeance_et_le_preavis() {
        let jour = d(2026, 10, 1);
        assert_eq!(etat(None, jour, 45), "a_verifier");
        assert_eq!(
            etat(Some(("non_valide", d(2027, 1, 1))), jour, 45),
            "non_valide"
        );
        assert_eq!(etat(Some(("valide", d(2026, 9, 30))), jour, 45), "echue");
        assert_eq!(
            etat(Some(("valide", d(2026, 10, 1))), jour, 45),
            "bientot_echue"
        );
        assert_eq!(
            etat(Some(("valide", d(2026, 11, 15))), jour, 45),
            "bientot_echue"
        );
        assert_eq!(etat(Some(("valide", d(2026, 11, 16))), jour, 45), "valide");
    }

    #[test]
    fn l_echeance_ne_depasse_jamais_la_duree_reglee() {
        let v = d(2026, 9, 1);
        assert_eq!(echeance_retenue(v, None, 12), Some(d(2027, 9, 1)));
        assert_eq!(
            echeance_retenue(v, Some(d(2027, 3, 1)), 12),
            Some(d(2027, 3, 1))
        );
        assert_eq!(echeance_retenue(v, Some(d(2027, 9, 2)), 12), None);
        assert_eq!(echeance_retenue(v, Some(v), 12), None);
        assert_eq!(
            echeance_retenue(v, None, 60),
            Some(d(2027, 9, 1)),
            "un an au plus, quoi qu'il arrive"
        );
    }
}
