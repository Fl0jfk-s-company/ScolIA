//! Socle 50 (premier degré), lot E50-0 — profil d'école et niveaux d'une classe.
//! Conception : `docs/socles/50_PREMIER_DEGRE.md` §4. Lecture : `referentiel.lire` ; écriture : `referentiel.gerer`.

use chrono::NaiveTime;
use domain_eleve::{
    niveau_second_degre, rang_niveau, uai_valide, valider_niveaux, JoursMasque, TypeEcole,
};
use ent_auth::Action;
use serde::{Deserialize, Serialize};
use sqlx::Row;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::TenantTx;

fn invalide(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, msg)
}

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("ecole_e0", e))
}

#[derive(Debug, Clone, Serialize)]
pub struct EcoleProfil {
    pub id: Uuid,
    pub site_id: Uuid,
    pub type_ecole: String,
    pub uai_ecole: Option<String>,
    pub directeur_user_id: Option<Uuid>,
    pub jours: JoursMasque,
    pub seuil_signalement: i16,
    pub mois_signalement: String,
    /// Au-delà, l'appel du matin ou de l'après-midi non clôturé est signalé en retard au tableau de l'école.
    pub heure_limite_matin: NaiveTime,
    pub heure_limite_apres_midi: NaiveTime,
    /// Prévenir dans l'ENT l'enseignant, puis le directeur, d'un appel non clôturé à l'heure limite.
    pub alerte_appel_retard: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct EcoleProfilSaisi {
    pub site_id: Uuid,
    pub type_ecole: String,
    pub uai_ecole: Option<String>,
    pub directeur_user_id: Option<Uuid>,
    pub jours: JoursMasque,
    pub seuil_signalement: Option<i16>,
    pub mois_signalement: Option<String>,
    #[serde(default)]
    pub heure_limite_matin: Option<NaiveTime>,
    #[serde(default)]
    pub heure_limite_apres_midi: Option<NaiveTime>,
    /// Absent : réglage conservé (cochée à la création).
    #[serde(default)]
    pub alerte_appel_retard: Option<bool>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ClasseNiveau {
    pub niveau_id: Uuid,
    pub code: String,
    pub libelle: String,
    pub cycle: Option<i16>,
}

const COLS: &str = "id, site_id, type_ecole, uai_ecole, directeur_user_id, ouvert_lun, ouvert_mar, ouvert_mer, \
                    ouvert_jeu, ouvert_ven, ouvert_sam, ouvert_dim, seuil_signalement, mois_signalement, \
                    heure_limite_matin, heure_limite_apres_midi, alerte_appel_retard";

fn lire_profil(r: &sqlx::postgres::PgRow) -> EcoleProfil {
    EcoleProfil {
        id: r.get("id"),
        site_id: r.get("site_id"),
        type_ecole: r.get("type_ecole"),
        uai_ecole: r.get("uai_ecole"),
        directeur_user_id: r.get("directeur_user_id"),
        jours: JoursMasque {
            lun: r.get("ouvert_lun"),
            mar: r.get("ouvert_mar"),
            mer: r.get("ouvert_mer"),
            jeu: r.get("ouvert_jeu"),
            ven: r.get("ouvert_ven"),
            sam: r.get("ouvert_sam"),
            dim: r.get("ouvert_dim"),
        },
        seuil_signalement: r.get("seuil_signalement"),
        mois_signalement: r.get("mois_signalement"),
        heure_limite_matin: r.get("heure_limite_matin"),
        heure_limite_apres_midi: r.get("heure_limite_apres_midi"),
        alerte_appel_retard: r.get("alerte_appel_retard"),
    }
}

impl PgEnt {
    fn exiger_ecole_lecture(role: &str) -> Result<(), EntDbError> {
        if Self::peut_etablissement(role, Action::ReferentielLire)
            || Self::peut_etablissement(role, Action::ReferentielGerer)
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    fn exiger_ecole_ecriture(role: &str) -> Result<(), EntDbError> {
        if Self::peut_etablissement(role, Action::ReferentielGerer) {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Crée ou met à jour le profil d'école d'un site (une ligne par site).
    pub async fn ecole_profil_poser_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        s: EcoleProfilSaisi,
    ) -> Result<EcoleProfil, EntDbError> {
        Self::exiger_ecole_ecriture(role)?;
        let type_ecole = TypeEcole::parse(&s.type_ecole).ok_or(invalide(
            "type d'école : maternelle, élémentaire ou primaire",
        ))?;
        let uai = s
            .uai_ecole
            .as_deref()
            .map(str::trim)
            .filter(|u| !u.is_empty());
        if let Some(u) = uai {
            if !uai_valide(u) {
                return Err(invalide("UAI : sept chiffres et une lettre majuscule"));
            }
        }
        if s.jours.aucun() {
            return Err(invalide(
                "une école est ouverte au moins un jour par semaine",
            ));
        }
        let seuil = s.seuil_signalement.unwrap_or(4);
        if !(1..=31).contains(&seuil) {
            return Err(invalide("seuil de signalement : de 1 à 31 demi-journées"));
        }
        let mois = s.mois_signalement.as_deref().unwrap_or("civil");
        if mois != "civil" && mois != "glissant" {
            return Err(invalide("mois de signalement : civil ou glissant"));
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        // Le type ne peut pas rendre incompatibles les niveaux déjà posés sur les classes du site.
        let deja: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT n.code FROM public.ent_ecole_classe_niveau cn
               JOIN public.ent_classe c ON c.etablissement_id = cn.etablissement_id AND c.id = cn.classe_id
               JOIN public.ent_niveau n ON n.etablissement_id = cn.etablissement_id AND n.id = cn.niveau_id
              WHERE cn.etablissement_id = $1 AND c.site_id = $2",
        )
        .bind(etablissement_id)
        .bind(s.site_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if deja.iter().any(|c| !type_ecole.accueille(c)) {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "ce type d'école n'accueille pas les niveaux déjà posés sur ses classes",
            ));
        }
        let sql = format!(
            "INSERT INTO public.ent_ecole_profil (id, etablissement_id, site_id, type_ecole, uai_ecole, directeur_user_id,
                 ouvert_lun, ouvert_mar, ouvert_mer, ouvert_jeu, ouvert_ven, ouvert_sam, ouvert_dim,
                 seuil_signalement, mois_signalement, heure_limite_matin, heure_limite_apres_midi,
                 alerte_appel_retard)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15,
                     COALESCE($16, TIME '09:30'), COALESCE($17, TIME '14:30'), COALESCE($18, true))
             ON CONFLICT (etablissement_id, site_id) DO UPDATE SET
                 type_ecole = EXCLUDED.type_ecole, uai_ecole = EXCLUDED.uai_ecole,
                 directeur_user_id = EXCLUDED.directeur_user_id,
                 ouvert_lun = EXCLUDED.ouvert_lun, ouvert_mar = EXCLUDED.ouvert_mar, ouvert_mer = EXCLUDED.ouvert_mer,
                 ouvert_jeu = EXCLUDED.ouvert_jeu, ouvert_ven = EXCLUDED.ouvert_ven, ouvert_sam = EXCLUDED.ouvert_sam,
                 ouvert_dim = EXCLUDED.ouvert_dim, seuil_signalement = EXCLUDED.seuil_signalement,
                 mois_signalement = EXCLUDED.mois_signalement,
                 heure_limite_matin = COALESCE($16, ent_ecole_profil.heure_limite_matin),
                 heure_limite_apres_midi = COALESCE($17, ent_ecole_profil.heure_limite_apres_midi),
                 alerte_appel_retard = COALESCE($18, ent_ecole_profil.alerte_appel_retard),
                 modifie_le = now()
             RETURNING {COLS}"
        );
        let j = s.jours;
        let row = sqlx::query(&sql)
            .bind(Uuid::new_v4())
            .bind(etablissement_id)
            .bind(s.site_id)
            .bind(type_ecole.as_str())
            .bind(uai)
            .bind(s.directeur_user_id)
            .bind(j.lun)
            .bind(j.mar)
            .bind(j.mer)
            .bind(j.jeu)
            .bind(j.ven)
            .bind(j.sam)
            .bind(j.dim)
            .bind(seuil)
            .bind(mois)
            .bind(s.heure_limite_matin)
            .bind(s.heure_limite_apres_midi)
            .bind(s.alerte_appel_retard)
            .fetch_one(&mut *tx)
            .await;
        let row = match row {
            Ok(r) => r,
            Err(sqlx::Error::Database(d)) if d.is_foreign_key_violation() => {
                return Err(invalide("site inconnu de cet établissement"));
            }
            Err(e) => return Err(db(e)),
        };
        tx.commit().await.map_err(db)?;
        Ok(lire_profil(&row))
    }

    pub async fn ecoles_lister(
        &self,
        etablissement_id: Uuid,
        role: &str,
    ) -> Result<Vec<EcoleProfil>, EntDbError> {
        Self::exiger_ecole_lecture(role)?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let rows = sqlx::query(&format!(
            "SELECT {COLS} FROM public.ent_ecole_profil WHERE etablissement_id = $1 ORDER BY cree_le, id"
        ))
        .bind(etablissement_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows.iter().map(lire_profil).collect())
    }

    /// Classes du premier degré : celles qui portent des niveaux d'école, celles dont le niveau est de maternelle ou
    /// d'élémentaire (même sans site renseigné) et, sur un site qui a un profil d'école, toutes sauf
    /// celles d'un niveau de collège ou de lycée. Sert à ne proposer aux écrans de l'école ni le collège ni le lycée.
    pub async fn ecole_classes_ids(
        &self,
        etablissement_id: Uuid,
    ) -> Result<std::collections::HashSet<Uuid>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let lignes: Vec<(Uuid, bool, bool, Option<String>)> = sqlx::query_as(
            "SELECT c.id,
                    EXISTS (SELECT 1 FROM public.ent_ecole_classe_niveau x
                             WHERE x.etablissement_id = c.etablissement_id AND x.classe_id = c.id),
                    EXISTS (SELECT 1 FROM public.ent_ecole_profil p
                             WHERE p.etablissement_id = c.etablissement_id AND p.site_id = c.site_id),
                    n.code
               FROM public.ent_classe c
               LEFT JOIN public.ent_niveau n ON n.etablissement_id = c.etablissement_id AND n.id = c.niveau_id
              WHERE c.etablissement_id = $1",
        )
        .bind(etablissement_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .filter(|(_, regle, site_ecole, niveau)| {
                *regle
                    || niveau.as_deref().is_some_and(|n| rang_niveau(n).is_some())
                    || (*site_ecole && !niveau.as_deref().is_some_and(niveau_second_degre))
            })
            .map(|(id, ..)| id)
            .collect())
    }

    /// Remplace l'ensemble des niveaux d'une classe (de un à trois), contrôlé contre le type de l'école.
    pub async fn classe_niveaux_poser_for_actor(
        &self,
        etablissement_id: Uuid,
        role: &str,
        classe_id: Uuid,
        niveau_ids: &[Uuid],
    ) -> Result<Vec<ClasseNiveau>, EntDbError> {
        Self::exiger_ecole_ecriture(role)?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let type_ecole: Option<String> = sqlx::query_scalar(
            "SELECT p.type_ecole FROM public.ent_classe c
               JOIN public.ent_ecole_profil p ON p.etablissement_id = c.etablissement_id AND p.site_id = c.site_id
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etablissement_id)
        .bind(classe_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(type_ecole) = type_ecole.as_deref().and_then(TypeEcole::parse) else {
            return Err(invalide("classe inconnue ou site sans profil d'école"));
        };
        let mut fiches: Vec<(Uuid, String)> = Vec::new();
        for id in niveau_ids {
            let code: Option<String> = sqlx::query_scalar(
                "SELECT code FROM public.ent_niveau WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etablissement_id)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let Some(code) = code else {
                return Err(invalide("niveau inconnu de cet établissement"));
            };
            if rang_niveau(&code).is_none() {
                return Err(invalide("niveau inconnu du premier degré"));
            }
            fiches.push((*id, code));
        }
        let codes: Vec<&str> = fiches.iter().map(|(_, c)| c.as_str()).collect();
        if let Err(e) = valider_niveaux(type_ecole, &codes) {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                match e {
                    domain_eleve::RefusNiveaux::Vide => "une classe a au moins un niveau",
                    domain_eleve::RefusNiveaux::Trop(_) => "une classe a trois niveaux au plus",
                    domain_eleve::RefusNiveaux::Inconnu(_) => "niveau inconnu du premier degré",
                    domain_eleve::RefusNiveaux::Doublon(_) => "niveau répété",
                    domain_eleve::RefusNiveaux::Incompatible(_) => {
                        "niveau non accueilli par ce type d'école"
                    }
                },
            ));
        }
        sqlx::query("DELETE FROM public.ent_ecole_classe_niveau WHERE etablissement_id = $1 AND classe_id = $2")
            .bind(etablissement_id)
            .bind(classe_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for (id, _) in &fiches {
            sqlx::query("INSERT INTO public.ent_ecole_classe_niveau (etablissement_id, classe_id, niveau_id) VALUES ($1, $2, $3)")
                .bind(etablissement_id)
                .bind(classe_id)
                .bind(id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.classe_niveaux_lister(etablissement_id, role, classe_id)
            .await
    }

    pub async fn classe_niveaux_lister(
        &self,
        etablissement_id: Uuid,
        role: &str,
        classe_id: Uuid,
    ) -> Result<Vec<ClasseNiveau>, EntDbError> {
        Self::exiger_ecole_lecture(role)?;
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let rows = sqlx::query(
            "SELECT n.id, n.code, n.libelle, n.cycle FROM public.ent_ecole_classe_niveau cn
               JOIN public.ent_niveau n ON n.etablissement_id = cn.etablissement_id AND n.id = cn.niveau_id
              WHERE cn.etablissement_id = $1 AND cn.classe_id = $2 ORDER BY n.ordre, n.code",
        )
        .bind(etablissement_id)
        .bind(classe_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| ClasseNiveau {
                niveau_id: r.get("id"),
                code: r.get("code"),
                libelle: r.get("libelle"),
                cycle: r.get("cycle"),
            })
            .collect())
    }
}
