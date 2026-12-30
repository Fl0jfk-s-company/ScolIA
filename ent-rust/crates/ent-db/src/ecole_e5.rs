//! Socle 50 (premier degré), lot E50-5 — équipe d'une classe (titulaire, remplaçant, décloisonnement, décharge,
//! ATSEM) et portée « ma classe » : un professeur n'agit sur l'appel, le cahier journal et le livret que pour les
//! classes où il est affecté à la date du jour ; direction, vie scolaire et secrétariat gardent leurs droits
//! d'établissement. Affecter et annuler : `referentiel.gerer`. Lire : `referentiel.lire`.

use chrono::NaiveDate;
use ent_auth::{Action, Role};
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::TenantTx;

fn invalide(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, msg)
}
fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("ecole_e5", e))
}

pub const FONCTIONS_EQUIPE: [&str; 5] = [
    "titulaire",
    "remplacant",
    "decloisonne",
    "decharge",
    "atsem",
];

#[derive(Debug, Clone, Serialize)]
pub struct MembreEquipeClasse {
    pub id: Uuid,
    pub user_id: Uuid,
    pub fonction: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    /// Nom du compte, pour l'équipe lue par un collègue sans droit sur l'annuaire. Absent si l'identité de l'agent
    /// est restreinte.
    pub nom: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct MembreEquipeSaisi {
    pub user_id: Uuid,
    pub fonction: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
}

/// Le profil de base est celui d'un professeur : sa portée est la classe où il est affecté.
pub(crate) fn est_prof(role: &str) -> bool {
    Role::parse(role) == Some(Role::Prof)
}

impl PgEnt {
    /// Porte d'entrée commune : un professeur (portée par classe) ou un détenteur de `tout` sur l'établissement.
    pub(crate) fn porte_classe_ouverte(role: &str, tout: Action) -> bool {
        est_prof(role) || Self::peut_etablissement(role, tout)
    }

    /// La personne tient-elle la classe ce jour-là (équipe de classe, ATSEM exclu) ?
    pub(crate) async fn tient_la_classe(
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        user_id: Uuid,
        classe_id: Uuid,
        jour: NaiveDate,
    ) -> Result<bool, EntDbError> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM public.ent_ecole_classe_equipe
                             WHERE etablissement_id = $1 AND classe_id = $2 AND user_id = $3
                               AND fonction IN ('titulaire', 'remplacant', 'decloisonne', 'decharge')
                               AND du <= $4 AND (au IS NULL OR au >= $4) AND annule_le IS NULL)",
        )
        .bind(etab)
        .bind(classe_id)
        .bind(user_id)
        .bind(jour)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)
    }

    /// Le professeur tient la classe : il voit le nom de ses élèves même sans service d'enseignement.
    pub async fn ecole_prof_tient_la_classe(
        &self,
        etablissement_id: Uuid,
        role: &str,
        user_id: Uuid,
        classe_id: Uuid,
        jour: NaiveDate,
    ) -> Result<bool, EntDbError> {
        if !est_prof(role) {
            return Ok(false);
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        Ok(
            Self::tient_la_classe(&mut tx, etablissement_id, user_id, classe_id, jour).await?
                || Self::dirige_la_classe(&mut tx, etablissement_id, user_id, classe_id).await?,
        )
    }

    /// Contrôle de portée : détenteur de `tout` d'établissement, ou professeur affecté à la classe ce jour-là
    /// comme titulaire, remplaçant, décloisonné ou en décharge.
    pub(crate) async fn acces_classe(
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        role: &str,
        user_id: Uuid,
        classe_id: Uuid,
        jour: NaiveDate,
        tout: Action,
    ) -> Result<(), EntDbError> {
        if !est_prof(role) {
            return if Self::peut_etablissement(role, tout) {
                Ok(())
            } else {
                Err(EntDbError::Forbidden)
            };
        }
        // Le directeur d'école (souvent professeur) voit et supplée toutes les classes de son école (E50-0).
        if Self::tient_la_classe(tx, etab, user_id, classe_id, jour).await?
            || Self::dirige_la_classe(tx, etab, user_id, classe_id).await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// La personne est-elle le directeur déclaré (`ent_ecole_profil.directeur_user_id`) de l'école de cette classe ?
    pub(crate) async fn dirige_la_classe(
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        user_id: Uuid,
        classe_id: Uuid,
    ) -> Result<bool, EntDbError> {
        sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM public.ent_classe c
                              JOIN public.ent_ecole_profil p
                                ON p.etablissement_id = c.etablissement_id AND p.site_id = c.site_id
                             WHERE c.etablissement_id = $1 AND c.id = $2 AND p.directeur_user_id = $3)",
        )
        .bind(etab)
        .bind(classe_id)
        .bind(user_id)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)
    }

    /// Droit `ecole.diriger` rattaché au directeur déclaré : viser et rouvrir le cahier journal et le livret d'une
    /// classe de son école, comme un détenteur de `tout` sur l'établissement.
    pub(crate) async fn exiger_visa_ecole(
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        role: &str,
        user_id: Uuid,
        classe_id: Uuid,
        tout: Action,
    ) -> Result<(), EntDbError> {
        if Self::peut_etablissement(role, tout)
            || (est_prof(role) && Self::dirige_la_classe(tx, etab, user_id, classe_id).await?)
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Classe actuelle d'un élève pour l'année (affectation la plus récente en classe).
    pub(crate) async fn classe_de_eleve(
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        annee: Uuid,
        eleve: Uuid,
    ) -> Result<Uuid, EntDbError> {
        sqlx::query_scalar(
            "SELECT classe_id FROM public.ent_affectation
              WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 AND classe_id IS NOT NULL
              ORDER BY date_debut DESC LIMIT 1",
        )
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .fetch_optional(&mut **tx)
        .await
        .map_err(db)?
        .ok_or(invalide("élève sans classe cette année-là"))
    }

    pub async fn ecole_equipe_affecter_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        acteur: Uuid,
        classe_id: Uuid,
        s: MembreEquipeSaisi,
    ) -> Result<MembreEquipeClasse, EntDbError> {
        if !Self::peut_etablissement(role, Action::ReferentielGerer) {
            return Err(EntDbError::Forbidden);
        }
        if !FONCTIONS_EQUIPE.contains(&s.fonction.as_str()) {
            return Err(invalide(
                "fonction : titulaire, remplaçant, décloisonné, décharge ou ATSEM",
            ));
        }
        if s.au.is_some_and(|a| a < s.du) {
            return Err(invalide("la fin précède le début"));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let ecole: Option<Uuid> = sqlx::query_scalar(
            "SELECT p.id FROM public.ent_classe c
               JOIN public.ent_ecole_profil p ON p.etablissement_id = c.etablissement_id AND p.site_id = c.site_id
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etablissement_id)
        .bind(classe_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ecole.is_none() {
            return Err(invalide("classe inconnue ou site sans profil d'école"));
        }
        // Un seul titulaire à la fois par classe : le recouvrement de deux titulaires actifs est refusé.
        if s.fonction == "titulaire" {
            let recouvre: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM public.ent_ecole_classe_equipe
                                 WHERE etablissement_id = $1 AND classe_id = $2 AND fonction = 'titulaire'
                                   AND annule_le IS NULL AND du <= COALESCE($4, 'infinity'::date)
                                   AND COALESCE(au, 'infinity'::date) >= $3)",
            )
            .bind(etablissement_id)
            .bind(classe_id)
            .bind(s.du)
            .bind(s.au)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if recouvre {
                return Err(EntDbError::Refus(
                    RefusMetier::Conflit,
                    "la classe a déjà un titulaire sur cette période",
                ));
            }
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO public.ent_ecole_classe_equipe (id, etablissement_id, classe_id, user_id, fonction, du, au, pose_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(etablissement_id)
        .bind(classe_id)
        .bind(s.user_id)
        .bind(&s.fonction)
        .bind(s.du)
        .bind(s.au)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(MembreEquipeClasse {
            id,
            user_id: s.user_id,
            fonction: s.fonction,
            du: s.du,
            au: s.au,
            nom: None,
        })
    }

    pub async fn ecole_equipe_annuler_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        acteur: Uuid,
        membre_id: Uuid,
    ) -> Result<(), EntDbError> {
        if !Self::peut_etablissement(role, Action::ReferentielGerer) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let n = sqlx::query(
            "UPDATE public.ent_ecole_classe_equipe SET annule_le = now(), annule_par = $3
              WHERE etablissement_id = $1 AND id = $2 AND annule_le IS NULL",
        )
        .bind(etablissement_id)
        .bind(membre_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "affectation inconnue ou déjà annulée",
            ));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn ecole_equipe_lister(
        &self,
        etablissement_id: Uuid,
        role: &str,
        classe_id: Uuid,
    ) -> Result<Vec<MembreEquipeClasse>, EntDbError> {
        if !(Self::peut_etablissement(role, Action::ReferentielLire)
            || Self::peut_etablissement(role, Action::ReferentielGerer))
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let rows = sqlx::query(
            "SELECT e.id, e.user_id, e.fonction, e.du, e.au,
                    CASE WHEN EXISTS (
                        SELECT 1 FROM public.ent_personne p
                          JOIN public.ent_agent a ON a.etablissement_id = p.etablissement_id AND a.personne_id = p.id
                         WHERE p.etablissement_id = $1 AND p.user_id = e.user_id AND a.identite_restreinte
                    ) THEN NULL ELSE u.display_name END AS nom
               FROM public.ent_ecole_classe_equipe e
               LEFT JOIN public.ent_user u ON u.id = e.user_id
              WHERE e.etablissement_id = $1 AND e.classe_id = $2 AND e.annule_le IS NULL
              ORDER BY e.du, e.fonction, e.id",
        )
        .bind(etablissement_id)
        .bind(classe_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| MembreEquipeClasse {
                id: r.get("id"),
                user_id: r.get("user_id"),
                fonction: r.get("fonction"),
                du: r.get("du"),
                au: r.get("au"),
                nom: r.get("nom"),
            })
            .collect())
    }
}
