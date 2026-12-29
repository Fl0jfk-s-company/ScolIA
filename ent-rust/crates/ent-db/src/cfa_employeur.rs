//! Socle 51, lot PBA6 : le centre et l'employeur (PBA-176, 179, 180, 181, 182). Rien n'est envoyé à l'employeur par ScolIA :
//! il lit et dépose par son lien nominatif (objet « assiduite »). Exclusion : l'absence seulement, le motif seulement si
//! l'établissement l'a réglé (S-5104). Fermeture du centre : les minutes manquées de ces jours ne sont pas imputées (CPB-62).
//! Heures à distance : fermées tant que l'établissement ne les a pas ouvertes (S-5108).

use crate::cahier_c3::decouper_jeton;
use crate::cfa_financement::contrat_lu;
use crate::internat_nuit::{conflit, db, refus};
use crate::notif_modules::{notifier_comptes, Avis};
use crate::postbac_pba7::ETATS_OUVERTS;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use sqlx::PgConnection;
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::FromRow)]
pub struct ReglageEmployeur {
    /// S-5115 : les titulaires d'un apprenti mineur reçoivent le même récapitulatif que l'employeur.
    pub informer_titulaires: bool,
    /// S-5104 : le motif d'une exclusion est communiqué à l'employeur.
    pub motif_exclusion: bool,
    /// S-5108 : des heures de formation à distance peuvent être déclarées.
    pub heures_distance: bool,
}

impl Default for ReglageEmployeur {
    fn default() -> Self {
        Self {
            informer_titulaires: true,
            motif_exclusion: false,
            heures_distance: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct InfoEmployeur {
    /// `exclusion` | `fermeture`.
    pub nature: String,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub motif: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct AttestationEmployeur {
    pub id: Uuid,
    pub du: NaiveDate,
    pub au: NaiveDate,
    pub texte: String,
    pub recue_le: DateTime<Utc>,
    pub vue: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct HeuresDistance {
    pub jour: NaiveDate,
    pub minutes: i32,
    pub preuve: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuiviEmployeur {
    pub infos: Vec<InfoEmployeur>,
    pub attestations: Vec<AttestationEmployeur>,
    pub heures: Vec<HeuresDistance>,
}

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

pub(crate) async fn reglage_employeur_conn(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<ReglageEmployeur, EntDbError> {
    let r: Option<ReglageEmployeur> = sqlx::query_as(
        "SELECT informer_titulaires, motif_exclusion, heures_distance FROM ent_opco_reglage WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(r.unwrap_or_default())
}

fn periode(du: NaiveDate, au: NaiveDate) -> Result<(), EntDbError> {
    if au < du || (au - du).num_days() > 92 {
        return Err(refus("période invalide (trois mois au plus)"));
    }
    Ok(())
}

async fn lire_infos(
    conn: &mut PgConnection,
    etab: Uuid,
    contrat: Uuid,
) -> Result<Vec<InfoEmployeur>, EntDbError> {
    sqlx::query_as(
        "SELECT nature, du, au, motif FROM ent_apprentissage_info_employeur
          WHERE etablissement_id = $1 AND contrat_id = $2 ORDER BY du DESC, nature LIMIT 100",
    )
    .bind(etab)
    .bind(contrat)
    .fetch_all(conn)
    .await
    .map_err(db)
}

async fn lire_attestations(
    conn: &mut PgConnection,
    etab: Uuid,
    contrat: Uuid,
) -> Result<Vec<AttestationEmployeur>, EntDbError> {
    sqlx::query_as(
        "SELECT id, du, au, texte, recue_le, vue_le IS NOT NULL AS vue FROM ent_apprentissage_attestation_employeur
          WHERE etablissement_id = $1 AND contrat_id = $2 ORDER BY recue_le DESC LIMIT 100",
    )
    .bind(etab)
    .bind(contrat)
    .fetch_all(conn)
    .await
    .map_err(db)
}

/// S-5115 : après validation d'un récapitulatif, les titulaires d'un apprenti mineur en reçoivent le même contenu.
pub(crate) async fn informer_titulaires_recap(
    conn: &mut PgConnection,
    etab: Uuid,
    recap: Uuid,
) -> Result<(), EntDbError> {
    if !reglage_employeur_conn(conn, etab)
        .await?
        .informer_titulaires
    {
        return Ok(());
    }
    let cible: Option<(Uuid, NaiveDate, NaiveDate, bool)> = sqlx::query_as(
        "SELECT c.eleve_id, r.du, r.au,
                COALESCE(ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut,
                                              ent_aujourdhui_etab($1, now())), false)
           FROM ent_apprentissage_recap r
           JOIN ent_apprentissage_contrat c ON c.etablissement_id = r.etablissement_id AND c.id = r.contrat_id
           JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
          WHERE r.etablissement_id = $1 AND r.id = $2",
    )
    .bind(etab)
    .bind(recap)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((eleve, du, au, majeur)) = cible else {
        return Ok(());
    };
    if majeur {
        return Ok(());
    }
    let (absences, minutes): (i64, i64) = sqlx::query_as(
        "SELECT count(*), COALESCE(SUM(minutes_manquees), 0)::bigint FROM ent_apprentissage_recap_ligne
          WHERE etablissement_id = $1 AND recap_id = $2",
    )
    .bind(etab)
    .bind(recap)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let comptes: Vec<Uuid> = sqlx::query_scalar(
        "SELECT DISTINCT user_id FROM ent_eleve_lien_sollicitable
          WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id IS NOT NULL AND autorite_parentale",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let corps = if absences == 0 {
        format!(
            "Semaine du {} au {} : aucune absence au centre de formation.",
            du.format("%d/%m/%Y"),
            au.format("%d/%m/%Y")
        )
    } else {
        format!(
            "Semaine du {} au {} : {absences} demi-journée(s) avec absence au centre de formation, {minutes} minutes manquées. \
             Le même récapitulatif est transmis à l'employeur.",
            du.format("%d/%m/%Y"),
            au.format("%d/%m/%Y")
        )
    };
    let avis = Avis {
        etablissement_id: etab,
        kind: "apprentissage.recap_titulaires",
        titre: "Assiduité de votre apprenti au centre",
        corps: &corps,
        eleve_id: Some(eleve),
        objet_id: recap,
        cle: format!("cfa-recap:{recap}"),
    };
    notifier_comptes(conn, &avis, &comptes).await?;
    Ok(())
}

impl PgEnt {
    async fn cfa_employeur_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::ApprentissageContrats)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    pub async fn cfa_reglage_employeur(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ReglageEmployeur, EntDbError> {
        self.cfa_employeur_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        reglage_employeur_conn(&mut tx, etab).await
    }

    pub async fn cfa_reglage_employeur_ecrire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        r: ReglageEmployeur,
    ) -> Result<(), EntDbError> {
        self.cfa_employeur_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_opco_reglage (etablissement_id, informer_titulaires, motif_exclusion, heures_distance)
             VALUES ($1,$2,$3,$4) ON CONFLICT (etablissement_id) DO UPDATE SET informer_titulaires = EXCLUDED.informer_titulaires,
                motif_exclusion = EXCLUDED.motif_exclusion, heures_distance = EXCLUDED.heures_distance, modifie_le = now()",
        )
        .bind(etab)
        .bind(r.informer_titulaires)
        .bind(r.motif_exclusion)
        .bind(r.heures_distance)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PBA-181 : la direction signale à l'employeur une absence pour exclusion temporaire (motif gardé si réglé).
    pub async fn cfa_exclusion_signaler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        du: NaiveDate,
        au: NaiveDate,
        motif: Option<&str>,
    ) -> Result<(), EntDbError> {
        self.cfa_employeur_exiger(etab, acteur, role).await?;
        periode(du, au)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        contrat_lu(&mut tx, etab, contrat).await?;
        let motif = match motif.map(str::trim).filter(|m| !m.is_empty()) {
            Some(m) if reglage_employeur_conn(&mut tx, etab).await?.motif_exclusion => {
                if m.chars().count() > 200 {
                    return Err(refus("motif : 200 caractères au plus"));
                }
                Some(m.to_string())
            }
            _ => None,
        };
        let n = sqlx::query(
            "INSERT INTO ent_apprentissage_info_employeur (id, etablissement_id, contrat_id, nature, du, au, motif, cree_par_user_id)
             VALUES ($1,$2,$3,'exclusion',$4,$5,$6,$7) ON CONFLICT (etablissement_id, contrat_id, nature, du) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(contrat)
        .bind(du)
        .bind(au)
        .bind(motif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("cette exclusion est déjà signalée"));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// PBA-182 : fermeture du centre ; chaque contrat ouvert sur la période reçoit l'information. Rend leur nombre.
    pub async fn cfa_fermeture_signaler(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<u64, EntDbError> {
        self.cfa_employeur_exiger(etab, acteur, role).await?;
        periode(du, au)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "INSERT INTO ent_apprentissage_info_employeur (id, etablissement_id, contrat_id, nature, du, au, cree_par_user_id)
             SELECT gen_random_uuid(), $1, c.id, 'fermeture', $2, $3, $4 FROM ent_apprentissage_contrat c
              WHERE c.etablissement_id = $1 AND c.etat = ANY($5) AND c.debut <= $3 AND c.fin >= $2
             ON CONFLICT (etablissement_id, contrat_id, nature, du) DO NOTHING",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .bind(acteur)
        .bind(ETATS_OUVERTS.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        Ok(n)
    }

    /// PBA-179 : un formateur de l'apprenti (ou le coordinateur) déclare des heures à distance avec leur preuve.
    pub async fn cfa_heures_distance_declarer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
        jour: NaiveDate,
        minutes: i32,
        preuve: &str,
    ) -> Result<(), EntDbError> {
        let preuve = preuve.trim();
        if !(1..=720).contains(&minutes) || preuve.is_empty() || preuve.chars().count() > 500 {
            return Err(refus(
                "indiquez de 1 à 720 minutes et la preuve de réalisation (500 caractères au plus)",
            ));
        }
        let coordinateur = self
            .a_action_etablissement(etab, acteur, role, Action::ApprentissageContrats)
            .await?;
        let aujourdhui = self.aujourdhui_etablissement(etab).await?;
        let classes: Vec<Uuid> = if coordinateur {
            Vec::new()
        } else {
            self.classes_du_prof(etab, acteur, aujourdhui)
                .await?
                .into_iter()
                .map(|c| c.id)
                .collect()
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = contrat_lu(&mut tx, etab, contrat).await?;
        if !coordinateur {
            let sien: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_affectation WHERE etablissement_id = $1 AND eleve_id = $2 AND classe_id = ANY($3))",
            )
            .bind(etab)
            .bind(c.eleve_id)
            .bind(&classes)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !sien {
                return Err(EntDbError::Forbidden);
            }
        }
        if !reglage_employeur_conn(&mut tx, etab).await?.heures_distance {
            return Err(refus(
                "la déclaration d'heures à distance n'est pas ouverte par l'établissement",
            ));
        }
        if jour > aujourdhui || jour < c.debut || jour > c.fin {
            return Err(refus("le jour doit être passé et dans la durée du contrat"));
        }
        sqlx::query(
            "INSERT INTO ent_apprentissage_heures_distance (id, etablissement_id, contrat_id, jour, minutes, preuve, declare_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT (etablissement_id, contrat_id, jour, declare_par_user_id)
             DO UPDATE SET minutes = EXCLUDED.minutes, preuve = EXCLUDED.preuve, declare_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(contrat)
        .bind(jour)
        .bind(minutes)
        .bind(preuve)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn cfa_suivi_employeur(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        contrat: Uuid,
    ) -> Result<SuiviEmployeur, EntDbError> {
        self.cfa_employeur_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        contrat_lu(&mut tx, etab, contrat).await?;
        let infos = lire_infos(&mut tx, etab, contrat).await?;
        let attestations = lire_attestations(&mut tx, etab, contrat).await?;
        let heures = sqlx::query_as(
            "SELECT jour, minutes, preuve FROM ent_apprentissage_heures_distance
              WHERE etablissement_id = $1 AND contrat_id = $2 ORDER BY jour DESC LIMIT 200",
        )
        .bind(etab)
        .bind(contrat)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(SuiviEmployeur {
            infos,
            attestations,
            heures,
        })
    }

    pub async fn cfa_attestation_vue(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        attestation: Uuid,
    ) -> Result<(), EntDbError> {
        self.cfa_employeur_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_apprentissage_attestation_employeur SET vue_le = COALESCE(vue_le, now()),
                    vue_par_user_id = COALESCE(vue_par_user_id, $3) WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(attestation)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ce que le maître d'apprentissage lit par son lien : exclusions et fermetures.
    pub async fn lien_infos_employeur(
        &self,
        jeton: &str,
    ) -> Result<Vec<InfoEmployeur>, EntDbError> {
        let (etab, secret) = decouper_jeton(jeton).ok_or_else(introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = self
            .lien_resoudre(&mut tx, etab, secret, "assiduite")
            .await?;
        let v = lire_infos(&mut tx, l.etab, l.contrat).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// PBA-176 : le maître d'apprentissage atteste une absence du centre à sa demande (dix par jour au plus).
    pub async fn lien_attestation_deposer(
        &self,
        jeton: &str,
        du: NaiveDate,
        au: NaiveDate,
        texte: &str,
    ) -> Result<(), EntDbError> {
        let (etab, secret) = decouper_jeton(jeton).ok_or_else(introuvable)?;
        let texte = texte.trim();
        if texte.is_empty() || texte.chars().count() > 500 {
            return Err(refus(
                "indiquez l'objet de l'absence en 500 caractères au plus",
            ));
        }
        periode(du, au)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = self
            .lien_resoudre(&mut tx, etab, secret, "assiduite")
            .await?;
        let personne: Uuid = sqlx::query_scalar(
            "SELECT personne_id FROM ent_apprentissage_lien WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(l.etab)
        .bind(l.lien)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let (recentes,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_apprentissage_attestation_employeur
              WHERE etablissement_id = $1 AND contrat_id = $2 AND recue_le > now() - interval '1 day'",
        )
        .bind(l.etab)
        .bind(l.contrat)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if recentes >= 10 {
            return Err(conflit(
                "trop d'attestations aujourd'hui : contactez le centre",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_apprentissage_attestation_employeur (id, etablissement_id, contrat_id, personne_id, du, au, texte)
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(l.etab)
        .bind(l.contrat)
        .bind(personne)
        .bind(du)
        .bind(au)
        .bind(texte)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }
}
