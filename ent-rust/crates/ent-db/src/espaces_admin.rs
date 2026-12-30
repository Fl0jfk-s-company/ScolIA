//! Administrer les espaces (socle 32 ET9 et ET11) : volumes sans contenu, quotas par profil ou à la main, espaces
//! dormants, gel pour contentieux, effacement des espaces anciens **proposé par une personne et validé par une autre**,
//! et les élèves qui n'ont rien ouvert. Rien ne s'efface seul : un lot validé met les documents à la corbeille (30 jours).

use chrono::{DateTime, Duration, Utc};
use ent_auth::Role;
use serde::Serialize;
use serde_json::json;
use sqlx::Row;
use uuid::Uuid;

use crate::espaces::{profil_quota, quota_defaut};
use crate::espaces_service::{
    conflit, exiger_membre, interdit, introuvable, invalide, jour_a, journaliser, publier_evenement,
};
use crate::notifications::db;
use crate::service::{EntDbError, PgEnt};

const GIO: i64 = 1024 * 1024 * 1024;
/// Profils réglables et le type d'espace qui sert à retrouver leur valeur par défaut.
const PROFILS: &[(&str, &str)] = &[
    ("personnel", "personnel"),
    ("espace_cours", "cours"),
    ("espace_equipe", "equipe"),
    ("espace_service", "service"),
    ("espace_libre", "libre_personnels"),
];
/// Types d'espace qui ont une fin : eux seuls sont proposés à l'effacement (§20.3).
const TYPES_A_FIN: &str = "('cours', 'groupe', 'classe', 'delegues', 'instance', 'projet')";
const CONSERVATION_DEFAUT_MOIS: i32 = 12;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct VolumeType {
    pub type_espace: String,
    pub espaces: i64,
    pub octets: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct EspaceAdministre {
    pub id: Uuid,
    pub libelle: String,
    pub type_espace: String,
    pub etat: String,
    pub octets: i64,
    pub quota_octets: i64,
    pub derniere_activite_le: DateTime<Utc>,
    /// Identifiant du gel pour contentieux en cours.
    pub contentieux: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct QuotaProfil {
    pub profil: String,
    pub gio: i64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LotEffacement {
    pub id: Uuid,
    pub propose_le: DateTime<Utc>,
    pub propose_par_moi: bool,
    pub etat: String,
    pub espaces: Vec<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct TableauEspaces {
    pub volumes: Vec<VolumeType>,
    /// Les plus volumineux (cinquante au plus).
    pub gros: Vec<EspaceAdministre>,
    /// Sans activité depuis douze mois.
    pub dormants: Vec<EspaceAdministre>,
    /// Archivés depuis plus longtemps que la durée de conservation réglée.
    pub a_effacer: Vec<EspaceAdministre>,
    pub quotas: Vec<QuotaProfil>,
    pub mois_conservation: i32,
    pub lots: Vec<LotEffacement>,
}

fn exiger_administrateur(role: &str) -> Result<(), EntDbError> {
    if matches!(Role::parse(role), Some(Role::Direction | Role::Admin)) {
        Ok(())
    } else {
        Err(interdit("Réservé à la direction et à l'administration."))
    }
}

fn exiger_direction(role: &str) -> Result<(), EntDbError> {
    if Role::parse(role) == Some(Role::Direction) {
        Ok(())
    } else {
        Err(interdit("Réservé à la direction."))
    }
}

const SELECT_ADMINISTRE: &str = "SELECT e.id, CASE WHEN e.type = 'personnel' THEN 'Espace personnel · ' || COALESCE((
        SELECT btrim(COALESCE(p.prenom || ' ', '') || p.nom) FROM ent_espace_ancrage a
          JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
         WHERE a.etablissement_id = e.etablissement_id AND a.espace_id = e.id AND a.type = 'personne' LIMIT 1), '') ELSE e.libelle END,
        e.type, e.etat, COALESCE(o.octets_confirmes, 0), e.quota_octets, e.derniere_activite_le, g.id
   FROM ent_espace e
   LEFT JOIN ent_espace_occupation o ON o.etablissement_id = e.etablissement_id AND o.espace_id = e.id
   LEFT JOIN ent_espace_contentieux g ON g.etablissement_id = e.etablissement_id AND g.espace_id = e.id AND g.leve_le IS NULL
  WHERE e.etablissement_id = $1";

fn administre(r: &sqlx::postgres::PgRow) -> EspaceAdministre {
    EspaceAdministre {
        id: r.get(0),
        libelle: r.get(1),
        type_espace: r.get(2),
        etat: r.get(3),
        octets: r.get(4),
        quota_octets: r.get(5),
        derniere_activite_le: r.get(6),
        contentieux: r.get(7),
    }
}

/// Condition d'effacement : un espace à fin, archivé, resté intact plus longtemps que la durée réglée, non gelé.
fn condition_a_effacer() -> String {
    format!(
        " AND e.type IN {TYPES_A_FIN} AND e.etat = 'archive' AND GREATEST(e.derniere_activite_le, e.modifie_le) < $2
          AND g.id IS NULL
          AND EXISTS (SELECT 1 FROM ent_espace_element x WHERE x.etablissement_id = e.etablissement_id AND x.espace_id = e.id
                        AND x.etat IN ('analyse', 'disponible', 'quarantaine', 'masque'))"
    )
}

impl PgEnt {
    /// ETR-261, ETR-282 : volumes et espaces à surveiller. Des noms et des tailles, jamais de contenu.
    pub async fn espaces_tableau(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<TableauEspaces, EntDbError> {
        exiger_administrateur(role)?;
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let volumes = sqlx::query(
            "SELECT e.type, count(*), COALESCE(sum(o.octets_confirmes), 0)::bigint FROM ent_espace e
               LEFT JOIN ent_espace_occupation o ON o.etablissement_id = e.etablissement_id AND o.espace_id = e.id
              WHERE e.etablissement_id = $1 GROUP BY e.type ORDER BY 3 DESC, 1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| VolumeType { type_espace: r.get(0), espaces: r.get(1), octets: r.get(2) })
        .collect();
        let gros = sqlx::query(&format!(
            "{SELECT_ADMINISTRE} ORDER BY COALESCE(o.octets_confirmes, 0) DESC, e.id LIMIT 50"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(administre)
        .collect();
        let dormants = sqlx::query(&format!(
            "{SELECT_ADMINISTRE} AND e.type <> 'personnel' AND e.etat <> 'archive' AND e.derniere_activite_le < $2
             ORDER BY e.derniere_activite_le LIMIT 100"
        ))
        .bind(etab)
        .bind(maintenant - Duration::days(365))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(administre)
        .collect();
        let mois: Option<i32> = sqlx::query_scalar(
            "SELECT mois_apres_archivage FROM ent_espace_conservation_reglage WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let mois = mois.unwrap_or(CONSERVATION_DEFAUT_MOIS);
        let a_effacer = sqlx::query(&format!(
            "{SELECT_ADMINISTRE}{} ORDER BY e.derniere_activite_le LIMIT 200",
            condition_a_effacer()
        ))
        .bind(etab)
        .bind(maintenant - Duration::days(i64::from(mois) * 30))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(administre)
        .collect();
        let regles = sqlx::query(
            "SELECT profil, octets FROM ent_espace_quota_profil WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let quotas = PROFILS
            .iter()
            .map(|(profil, type_espace)| {
                let octets = regles
                    .iter()
                    .find(|r| r.get::<String, _>(0) == *profil)
                    .map(|r| r.get::<i64, _>(1))
                    .unwrap_or_else(|| quota_defaut(type_espace));
                QuotaProfil {
                    profil: (*profil).to_string(),
                    gio: octets / GIO,
                }
            })
            .collect();
        let lots = sqlx::query(
            "SELECT l.id, l.propose_le, l.propose_par = $2, l.etat,
                    COALESCE(string_agg(e.libelle, E'\\n' ORDER BY e.libelle), '')
               FROM ent_espace_lot l
               LEFT JOIN ent_espace_lot_cible c ON c.etablissement_id = l.etablissement_id AND c.lot_id = l.id
               LEFT JOIN ent_espace e ON e.etablissement_id = c.etablissement_id AND e.id = c.espace_id
              WHERE l.etablissement_id = $1
              GROUP BY l.id, l.propose_le, l.propose_par, l.etat
              ORDER BY l.propose_le DESC LIMIT 20",
        )
        .bind(etab)
        .bind(moi.personne)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| LotEffacement {
            id: r.get(0),
            propose_le: r.get(1),
            propose_par_moi: r.get(2),
            etat: r.get(3),
            espaces: r.get::<String, _>(4).lines().map(str::to_string).collect(),
        })
        .collect();
        Ok(TableauEspaces {
            volumes,
            gros,
            dormants,
            a_effacer,
            quotas,
            mois_conservation: mois,
            lots,
        })
    }

    /// ETR-262 : quota d'un profil. S'applique aussi aux espaces existants qui n'ont pas été ajustés à la main.
    pub async fn espaces_quota_profil_regler(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        profil: &str,
        gio: i64,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        exiger_administrateur(role)?;
        if !PROFILS.iter().any(|(p, _)| *p == profil) {
            return Err(invalide("Profil inconnu."));
        }
        if !(1..=500).contains(&gio) {
            return Err(invalide("Le quota va de 1 à 500 Go."));
        }
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        sqlx::query(
            "INSERT INTO ent_espace_quota_profil (etablissement_id, profil, octets, modifie_le) VALUES ($1, $2, $3, $4)
             ON CONFLICT (etablissement_id, profil) DO UPDATE SET octets = EXCLUDED.octets, modifie_le = EXCLUDED.modifie_le",
        )
        .bind(etab)
        .bind(profil)
        .bind(gio * GIO)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let espaces = sqlx::query(
            "SELECT id, type FROM ent_espace WHERE etablissement_id = $1 AND NOT quota_manuel",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let vises: Vec<Uuid> = espaces
            .iter()
            .filter(|r| profil_quota(&r.get::<String, _>(1)) == profil)
            .map(|r| r.get(0))
            .collect();
        sqlx::query(
            "UPDATE ent_espace SET quota_octets = $3 WHERE etablissement_id = $1 AND id = ANY($2)",
        )
        .bind(etab)
        .bind(&vises)
        .bind(gio * GIO)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            None,
            None,
            Some(moi.personne),
            "quota.profil",
            Some(profil),
            maintenant,
        )
        .await?;
        publier_evenement(
            &mut tx,
            etab,
            "espaces.quota_regle",
            etab,
            Some(user),
            json!({ "profil": profil }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// ETR-263 : ajuster le quota d'un espace précis.
    pub async fn espaces_quota_ajuster(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        espace_id: Uuid,
        gio: i64,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        exiger_administrateur(role)?;
        if !(1..=500).contains(&gio) {
            return Err(invalide("Le quota va de 1 à 500 Go."));
        }
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let n = sqlx::query("UPDATE ent_espace SET quota_octets = $3, quota_manuel = true WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(espace_id)
            .bind(gio * GIO)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        journaliser(
            &mut tx,
            etab,
            Some(espace_id),
            None,
            Some(moi.personne),
            "quota.ajuste",
            None,
            maintenant,
        )
        .await?;
        publier_evenement(
            &mut tx,
            etab,
            "espaces.quota_regle",
            espace_id,
            Some(user),
            json!({ "espace_id": espace_id }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn espaces_conservation_regler(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        mois: i32,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        exiger_administrateur(role)?;
        if !(1..=120).contains(&mois) {
            return Err(invalide("La durée va de 1 à 120 mois."));
        }
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        sqlx::query(
            "INSERT INTO ent_espace_conservation_reglage (etablissement_id, mois_apres_archivage, regle_par, regle_le)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (etablissement_id) DO UPDATE SET mois_apres_archivage = EXCLUDED.mois_apres_archivage,
                    regle_par = EXCLUDED.regle_par, regle_le = EXCLUDED.regle_le",
        )
        .bind(etab)
        .bind(mois)
        .bind(moi.personne)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            None,
            None,
            Some(moi.personne),
            "conservation.reglee",
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// ETR-281 : geler un espace pour un contentieux. Plus rien n'y est effacé ni élagué tant que le gel court.
    pub async fn espaces_contentieux_poser(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        espace_id: Uuid,
        motif: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        exiger_direction(role)?;
        let motif = motif.trim();
        if motif.is_empty() || motif.chars().count() > 300 {
            return Err(invalide(
                "Indiquez le motif du gel (300 caractères au plus).",
            ));
        }
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let existe: Option<i32> = sqlx::query_scalar(
            "SELECT 1 FROM ent_espace WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(espace_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        existe.ok_or_else(introuvable)?;
        sqlx::query(
            "INSERT INTO ent_espace_contentieux (id, etablissement_id, espace_id, motif, pose_par, pose_le)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (etablissement_id, espace_id) WHERE leve_le IS NULL DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(espace_id)
        .bind(motif)
        .bind(moi.personne)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            Some(espace_id),
            None,
            Some(moi.personne),
            "contentieux.pose",
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn espaces_contentieux_lever(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        contentieux_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        exiger_direction(role)?;
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let espace: Uuid = sqlx::query_scalar(
            "UPDATE ent_espace_contentieux SET leve_par = $3, leve_le = $4
              WHERE etablissement_id = $1 AND id = $2 AND leve_le IS NULL RETURNING espace_id",
        )
        .bind(etab)
        .bind(contentieux_id)
        .bind(moi.personne)
        .bind(maintenant)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        journaliser(
            &mut tx,
            etab,
            Some(espace),
            None,
            Some(moi.personne),
            "contentieux.leve",
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// ETR-267, première signature : proposer l'effacement d'espaces archivés anciens.
    pub async fn espaces_lot_proposer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        espaces: Vec<Uuid>,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        exiger_administrateur(role)?;
        if espaces.is_empty() || espaces.len() > 200 {
            return Err(invalide("Choisissez entre 1 et 200 espaces."));
        }
        let tableau = self.espaces_tableau(etab, user, role, maintenant).await?;
        if espaces
            .iter()
            .any(|e| !tableau.a_effacer.iter().any(|a| a.id == *e))
        {
            return Err(invalide(
                "Un des espaces choisis n'est pas (ou plus) proposable à l'effacement.",
            ));
        }
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_espace_lot (id, etablissement_id, propose_par, propose_le) VALUES ($1, $2, $3, $4)")
            .bind(id)
            .bind(etab)
            .bind(moi.personne)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for e in &espaces {
            sqlx::query(
                "INSERT INTO ent_espace_lot_cible (etablissement_id, lot_id, espace_id) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
            )
            .bind(etab)
            .bind(id)
            .bind(e)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        journaliser(
            &mut tx,
            etab,
            None,
            None,
            Some(moi.personne),
            "lot.propose",
            None,
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Seconde signature (ou abandon). Valider : les documents des espaces encore archivés et non gelés vont à la
    /// corbeille, restaurables trente jours.
    pub async fn espaces_lot_traiter(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        lot_id: Uuid,
        valider: bool,
        maintenant: DateTime<Utc>,
    ) -> Result<u64, EntDbError> {
        exiger_administrateur(role)?;
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let lot = sqlx::query("SELECT propose_par, etat FROM ent_espace_lot WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(etab)
            .bind(lot_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        if lot.get::<String, _>(1) != "propose" {
            return Err(conflit("Ce lot est déjà traité."));
        }
        if valider && lot.get::<Uuid, _>(0) == moi.personne {
            return Err(interdit(
                "Une autre personne que celle qui a proposé le lot doit le valider.",
            ));
        }
        let mut documents = 0u64;
        if valider {
            // Entre les deux signatures, un espace a pu être rouvert, gelé, ou la durée allongée : la condition est revérifiée.
            let mois: Option<i32> =
                sqlx::query_scalar("SELECT mois_apres_archivage FROM ent_espace_conservation_reglage WHERE etablissement_id = $1")
                    .bind(etab)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
            let limite = maintenant
                - Duration::days(i64::from(mois.unwrap_or(CONSERVATION_DEFAUT_MOIS)) * 30);
            let encore: Vec<Uuid> = sqlx::query(&format!(
                "{SELECT_ADMINISTRE}{} AND e.id IN (SELECT c.espace_id FROM ent_espace_lot_cible c WHERE c.etablissement_id = $1 AND c.lot_id = $3)
                 FOR UPDATE OF e",
                condition_a_effacer()
            ))
            .bind(etab)
            .bind(limite)
            .bind(lot_id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
            .iter()
            .map(|r| r.get(0))
            .collect();
            documents = sqlx::query(
                "UPDATE ent_espace_element x
                    SET etat_avant_corbeille = x.etat, etat = 'corbeille', corbeille_le = $3,
                        corbeille_par_personne_id = $4, corbeille_lot_id = $2, modifie_le = $3
                  WHERE x.etablissement_id = $1 AND x.espace_id = ANY($5)
                    AND x.etat IN ('analyse', 'disponible', 'quarantaine', 'masque')",
            )
            .bind(etab)
            .bind(lot_id)
            .bind(maintenant)
            .bind(moi.personne)
            .bind(&encore)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        }
        let etat = if valider { "execute" } else { "annule" };
        sqlx::query("UPDATE ent_espace_lot SET etat = $3, traite_par = $4, traite_le = $5 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(lot_id)
            .bind(etat)
            .bind(moi.personne)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            etab,
            None,
            None,
            Some(moi.personne),
            "lot.traite",
            Some(etat),
            maintenant,
        )
        .await?;
        if valider {
            publier_evenement(
                &mut tx,
                etab,
                "espaces.lot_efface",
                lot_id,
                Some(user),
                json!({ "lot_id": lot_id, "nb_elements": documents }),
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(documents)
    }

    /// ETR-285 : les élèves d'un espace qui n'ont ouvert aucun document depuis `jours` jours (animateurs).
    pub async fn espaces_eleves_sans_ouverture(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        espace_id: Uuid,
        jours: i64,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<String>, EntDbError> {
        if !(1..=365).contains(&jours) {
            return Err(invalide("La période va de 1 à 365 jours."));
        }
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (_, r) = exiger_membre(&mut tx, etab, espace_id, moi.personne, jour, false).await?;
        if !r.est_animateur() {
            return Err(interdit("Réservé aux animateurs."));
        }
        sqlx::query_scalar(
            "SELECT btrim(COALESCE(p.prenom || ' ', '') || p.nom) FROM ent_personne p
              WHERE p.etablissement_id = $1 AND p.eleve_id IS NOT NULL
                AND p.id IN (SELECT personne_id FROM ent_espace_membres_a($1, $2, $3))
                AND NOT EXISTS (SELECT 1 FROM ent_espace_journal j
                                 WHERE j.etablissement_id = $1 AND j.espace_id = $2 AND j.acteur_personne_id = p.id
                                   AND j.action_code = 'element.telecharge' AND j.le >= $4)
              ORDER BY lower(p.nom), lower(COALESCE(p.prenom, ''))",
        )
        .bind(etab)
        .bind(espace_id)
        .bind(jour)
        .bind(maintenant - Duration::days(jours))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)
    }
}
