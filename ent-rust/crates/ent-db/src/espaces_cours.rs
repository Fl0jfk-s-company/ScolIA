//! Socle 32, lot ET2 — espaces de cours (`32_BUREAUTIQUE.md` §6.4, §8.1 à §8.3, §17.1 ; ETR-100 à ETR-102, ETR-108, ETR-109,
//! ETR-140 à ETR-147 ; R-ET1, R-ET11, R-ET12, R-ET16 ; CET-01 à CET-05).
//!
//! * Un cours (socle 5) a **au plus un espace** : **proposé** à la rentrée à ses professeurs (tâche, ETR-100), **ouvert** par
//!   un animateur avec une date d'ouverture aux élèves (ETR-101), **archivé** (lecture seule, ETR-108), **rouvert**
//!   (ETR-109, animateur ou direction).
//! * Les membres **calculés** viennent du cœur (fonction SQL `ent_espace_membres_a`, migration 2644) : jamais recopiés ; un
//!   membre calculé s'écarte par une **exclusion** motivée et datée (ETR-142), un membre s'ajoute nominativement (ETR-141).
//! * Un élève n'est ajouté qu'à l'espace d'un animateur qui l'a **en cours** à la date (R-ET12) ; jamais animateur (ETR-143) ;
//!   un espace n'est jamais sans animateur adulte actif (R-ET16, CET-05).
//! * **Hors lot (ET2b)** : l'accès des élèves eux-mêmes (droit `espaces.utiliser` pour le rôle élève, aperçu des contributions,
//!   désarmement des PDF, journal des téléchargements) et la reconduction des **éléments** (un objet partagé entre deux
//!   versions suppose de relâcher l'unicité de `ent_espace_version.objet_id` et de compter les références avant tout effacement).
//!   Les élèves figurent donc dans la liste des membres effectifs mais n'ont encore aucune porte d'entrée.
//! * Même discipline que l'ET1 : droit puis rôle d'espace relus en base ; non-membre = « introuvable » ; l'instant est un
//!   paramètre ; journal en ajout seul ; événements dans la transaction.

#![allow(clippy::type_complexity, clippy::too_many_arguments)]

use crate::espaces::*;
use crate::espaces_quota::occupation_assurer;
use crate::espaces_service::*;
use crate::notifications::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};
use chrono::{DateTime, NaiveDate, Utc};
use serde::Serialize;
use serde_json::json;
use sqlx::Row;
use uuid::Uuid;

/// Bilan d'une passe de proposition (ETR-100).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct BilanProposition {
    pub proposes: usize,
    /// Cours ouverts sans aucun professeur (poste vacant) : rien n'est proposé, ils le seront à l'arrivée du professeur.
    pub sans_professeur: usize,
}

/// Un membre effectif ; l'origine n'est servie qu'aux animateurs (ETR-140).
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MembreEffectifVue {
    pub personne_id: Uuid,
    pub nom_affiche: String,
    pub role: RoleEspace,
    pub est_eleve: bool,
    pub origine: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VisibiliteArrivant {
    DepuisRentree,
    DepuisArrivee,
}

impl VisibiliteArrivant {
    pub fn code(self) -> &'static str {
        match self {
            Self::DepuisRentree => "depuis_rentree",
            Self::DepuisArrivee => "depuis_arrivee",
        }
    }
}

fn code_motif(m: &str) -> Result<&str, EntDbError> {
    let ok = !m.is_empty()
        && m.len() <= 40
        && m.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    if ok {
        Ok(m)
    } else {
        Err(invalide("Motif invalide (code court en minuscules)."))
    }
}

/// Un compte de direction ou d'administration (ETR-109 : rouvrir sans être membre).
fn est_direction(role: &str) -> bool {
    matches!(role, "direction" | "admin")
}

struct CoursEspace {
    annee_fin: NaiveDate,
    annee_debut: NaiveDate,
}

async fn annee_de(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    espace: Uuid,
) -> Result<CoursEspace, EntDbError> {
    let r = sqlx::query(
        "SELECT COALESCE(y.date_debut, DATE '0001-01-01'), COALESCE(y.date_fin, DATE '9999-12-31') FROM ent_espace e
           LEFT JOIN ent_annee_scolaire y ON y.id = e.annee_id AND y.etablissement_id = e.etablissement_id
          WHERE e.etablissement_id = $1 AND e.id = $2 AND e.type IN ('cours', 'groupe', 'classe', 'equipe', 'projet', 'service', 'instance', 'delegues')
            AND (e.annee_id IS NULL) = (y.id IS NULL)",
    )
    .bind(etab)
    .bind(espace)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .ok_or_else(|| conflit("Cette action ne concerne que les espaces de cours."))?;
    Ok(CoursEspace {
        annee_debut: r.get(0),
        annee_fin: r.get(1),
    })
}

async fn nombre_animateurs(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    espace: Uuid,
    jour: NaiveDate,
) -> Result<i64, EntDbError> {
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_espace_membres_a($1, $2, $3) WHERE role = 'animateur'",
    )
    .bind(etab)
    .bind(espace)
    .bind(jour)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

impl PgEnt {
    /// ETR-100 : propose à la rentrée un espace par cours aux professeurs, à partir des cours ouverts de l'année. Tâche
    /// système, **idempotente** (un cours a au plus un espace) ; un cours sans professeur n'en reçoit pas ; les cours « de
    /// reprise » (hors publics) sont ignorés.
    pub async fn espaces_proposer_cours(
        &self,
        etab: Uuid,
        annee: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<BilanProposition, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Deux passes simultanées (deux instances du serveur) : la seconde attend, relit et ne trouve plus rien à proposer.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 2644))")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let fin: Option<NaiveDate> = sqlx::query_scalar(
            "SELECT date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let fin = fin.ok_or_else(introuvable)?;
        let jour_calcul = jour.min(fin);
        let cours = sqlx::query(
            "SELECT c.id, c.libelle,
                    (SELECT pe.id FROM ent_service_enseignement s
                       JOIN ent_service_intervenant i ON i.etablissement_id = s.etablissement_id AND i.service_id = s.id
                            AND i.annule_le IS NULL AND i.nature IN ('titulaire', 'co_enseignant', 'suppleant', 'intervenant')
                            AND i.du <= $3 AND (i.au IS NULL OR i.au >= $3)
                       JOIN ent_agent ag ON ag.etablissement_id = i.etablissement_id AND ag.id = i.agent_id
                       JOIN ent_personne pe ON pe.etablissement_id = ag.etablissement_id AND pe.id = ag.personne_id AND pe.fusionnee_dans IS NULL
                      WHERE s.etablissement_id = c.etablissement_id AND s.cours_id = c.id AND s.etat IN ('ouvert', 'clos')
                      ORDER BY (i.nature = 'titulaire') DESC, i.du, pe.id LIMIT 1) AS createur,
                    (SELECT pe.id FROM ent_service_enseignement s
                       JOIN ent_personne pe ON pe.etablissement_id = s.etablissement_id AND pe.user_id = s.prof_user_id
                      WHERE s.etablissement_id = c.etablissement_id AND s.cours_id = c.id AND s.etat IN ('ouvert', 'clos')
                        AND NOT EXISTS (SELECT 1 FROM ent_service_intervenant z WHERE z.etablissement_id = s.etablissement_id AND z.service_id = s.id)
                      ORDER BY pe.id LIMIT 1) AS repli
               FROM ent_cours c
              WHERE c.etablissement_id = $1 AND c.annee_id = $2 AND c.source <> 'reprise'
                AND c.ouvert_le <= $3 AND (c.ferme_le IS NULL OR c.ferme_le >= $3)
                AND NOT EXISTS (SELECT 1 FROM ent_espace_ancrage a WHERE a.etablissement_id = c.etablissement_id AND a.cours_id = c.id AND a.type = 'cours')
              ORDER BY c.id",
        )
        .bind(etab)
        .bind(annee)
        .bind(jour_calcul)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut bilan = BilanProposition::default();
        let mut a_prevenir: std::collections::BTreeMap<Uuid, (Uuid, Uuid)> =
            std::collections::BTreeMap::new();
        for c in &cours {
            let (cours_id, libelle): (Uuid, String) = (c.get(0), c.get(1));
            let createur: Option<Uuid> =
                c.get::<Option<Uuid>, _>(2).or(c.get::<Option<Uuid>, _>(3));
            let Some(createur) = createur else {
                bilan.sans_professeur += 1;
                continue;
            };
            let nom = nom_propre(&libelle, NOM_MAX).unwrap_or_else(|_| "Cours".to_string());
            let quota = quota_du_profil(&mut tx, etab, "cours").await?;
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_espace
                    (id, etablissement_id, type, annee_id, libelle, couleur_code, icone_code, etat, quota_octets,
                     cree_par_personne_id, derniere_activite_le, cree_le, modifie_le)
                 VALUES ($1, $2, 'cours', $3, $4, 'bleu', 'livre', 'propose', $5, $6, $7, $7, $7)",
            )
            .bind(id)
            .bind(etab)
            .bind(annee)
            .bind(&nom)
            .bind(quota)
            .bind(createur)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query("INSERT INTO ent_espace_ancrage (espace_id, etablissement_id, type, cours_id, cree_le) VALUES ($1, $2, 'cours', $3, $4)")
                .bind(id)
                .bind(etab)
                .bind(cours_id)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            occupation_assurer(&mut tx, etab, id).await?;
            journaliser(
                &mut tx,
                etab,
                Some(id),
                None,
                None,
                "espace.propose",
                Some("cours"),
                maintenant,
            )
            .await?;
            let evt = publier_evenement(
                &mut tx,
                etab,
                "espaces.propose",
                id,
                None,
                json!({ "espace_id": id, "cours_id": cours_id }),
            )
            .await?;
            let animateurs: Vec<Uuid> = sqlx::query_scalar(
                "SELECT personne_id FROM ent_espace_membres_a($1, $2, $3) WHERE role = 'animateur'",
            )
            .bind(etab)
            .bind(id)
            .bind(jour_calcul)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for a in animateurs {
                a_prevenir.entry(a).or_insert((id, evt));
            }
            bilan.proposes += 1;
        }
        // Un seul avis par professeur et par passe, dans l'ENT seulement : à la rentrée (ou au premier démarrage), un professeur de
        // dix cours recevrait sinon dix e-mails d'un coup.
        for (a, (id, evt)) in a_prevenir {
            avertir_sur(
                &mut tx,
                etab,
                a,
                "espaces.propose",
                "Des espaces de cours vous sont proposés",
                "Ouvrez « Mes espaces » dans l'ENT pour les préparer et les ouvrir à vos élèves.",
                id,
                evt,
                maintenant,
                &[],
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(bilan)
    }

    /// Passe d'ordonnanceur (ETR-100) : propose les espaces des cours de **l'année en cours** (à la date de chaque
    /// établissement) dans tous les établissements. Rejouable à volonté : un cours créé, ou pourvu d'un professeur, en cours
    /// d'année reçoit son espace à la passe suivante. L'échec d'un établissement n'arrête pas les autres.
    pub async fn espaces_proposer_cours_tous_etablissements(
        &self,
        maintenant: DateTime<Utc>,
    ) -> Result<BilanProposition, EntDbError> {
        let etabs = etablissements_systeme(
            self.pool(),
            ContexteSysteme::JobPlanifie("espaces_proposition"),
        )
        .await
        .map_err(db)?;
        let mut total = BilanProposition::default();
        for etab in etabs {
            match self.espaces_proposer_annee_en_cours(etab, maintenant).await {
                Ok(b) => {
                    total.proposes += b.proposes;
                    total.sans_professeur += b.sans_professeur;
                }
                Err(e) => {
                    tracing::warn!(%etab, erreur = %e, "espaces : proposition des espaces de cours")
                }
            }
        }
        Ok(total)
    }

    /// Propose les espaces de cours de l'année scolaire en cours d'un établissement (rien hors de l'année : vacances d'été).
    pub async fn espaces_proposer_annee_en_cours(
        &self,
        etab: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<BilanProposition, EntDbError> {
        let annees: Vec<Uuid> = {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let jour = jour_a(&mut tx, etab, maintenant).await?;
            let l = sqlx::query_scalar(
                "SELECT id FROM ent_annee_scolaire
                  WHERE etablissement_id = $1 AND date_debut <= $2 AND date_fin >= $2 AND statut <> 'cloturee' ORDER BY date_debut, id",
            )
            .bind(etab)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            tx.commit().await.map_err(db)?;
            l
        };
        let mut total = BilanProposition::default();
        for annee in annees {
            let b = self.espaces_proposer_cours(etab, annee, maintenant).await?;
            total.proposes += b.proposes;
            total.sans_professeur += b.sans_professeur;
        }
        Ok(total)
    }

    /// ETR-101 : ouvre un espace proposé aux élèves à la date choisie (défaut : premier jour de cours de l'année, ou
    /// aujourd'hui si elle est passée). Animateur. Refait, la commande ne fait que changer la date tant que l'espace
    /// n'est pas archivé.
    pub async fn espaces_cours_ouvrir(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        espace_id: Uuid,
        date_ouverture: Option<NaiveDate>,
        maintenant: DateTime<Utc>,
    ) -> Result<NaiveDate, EntDbError> {
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (e, r) = exiger_membre(&mut tx, etab, espace_id, moi.personne, jour, true).await?;
        exiger_role(r, RoleEspace::Animateur)?;
        let a = annee_de(&mut tx, etab, espace_id).await?;
        if e.etat == "archive" {
            return Err(conflit("Cet espace est archivé : rouvrez-le d'abord."));
        }
        let date = date_ouverture.unwrap_or_else(|| a.annee_debut.max(jour));
        if date > a.annee_fin {
            return Err(invalide(
                "La date d'ouverture dépasse la fin de l'année scolaire.",
            ));
        }
        sqlx::query("UPDATE ent_espace SET etat = 'ouvert', ouvert_eleves_le = $3, modifie_le = $4, derniere_activite_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(espace_id)
            .bind(date)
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
            "espace.ouvert",
            None,
            maintenant,
        )
        .await?;
        publier_evenement(
            &mut tx,
            etab,
            "espaces.ouvert",
            espace_id,
            Some(user),
            json!({ "espace_id": espace_id }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(date)
    }

    /// ETR-108 : archive un espace de cours avant la fin d'année (lecture seule pour tous).
    pub async fn espaces_cours_archiver(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        espace_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (e, r) = exiger_membre(&mut tx, etab, espace_id, moi.personne, jour, true).await?;
        exiger_role(r, RoleEspace::Animateur)?;
        annee_de(&mut tx, etab, espace_id).await?;
        if e.etat == "archive" {
            return Err(conflit("Cet espace est déjà archivé."));
        }
        // Les espaces de groupe suivent leur espace parent.
        sqlx::query("UPDATE ent_espace SET etat = 'archive', archive_le = $3, modifie_le = $3 WHERE etablissement_id = $1 AND (id = $2 OR (parent_espace_id = $2 AND type = 'groupe' AND etat <> 'efface'))")
            .bind(etab)
            .bind(espace_id)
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
            "espace.archive",
            None,
            maintenant,
        )
        .await?;
        publier_evenement(
            &mut tx,
            etab,
            "espaces.archive",
            espace_id,
            Some(user),
            json!({ "espace_id": espace_id }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// ETR-109 : rouvre un espace archivé (correction) : animateur ou direction, **dans l'année qui suit** l'archivage
    /// (fin de l'année scolaire + 1 an), journalisé. Un espace qui ne contient aucun animateur reçoit la direction.
    pub async fn espaces_cours_rouvrir(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        espace_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let e = ligne_espace(&mut tx, etab, espace_id, true)
            .await?
            .ok_or_else(introuvable)?;
        let est_anim = matches!(
            role_dans_espace(&mut tx, etab, &e, moi.personne, jour).await?,
            Some(RoleEspace::Animateur)
        );
        if !est_anim && !est_direction(role) {
            return Err(introuvable());
        }
        let a = annee_de(&mut tx, etab, espace_id).await?;
        if e.etat != "archive" {
            return Err(conflit("Cet espace n'est pas archivé."));
        }
        let limite = a.annee_fin + chrono::Duration::days(365);
        if jour > limite {
            return Err(conflit("Le délai pour rouvrir cet espace est dépassé."));
        }
        sqlx::query("UPDATE ent_espace SET etat = 'ouvert', archive_le = NULL, modifie_le = $3, derniere_activite_le = $3 WHERE etablissement_id = $1 AND (id = $2 OR (parent_espace_id = $2 AND type = 'groupe' AND etat = 'archive'))")
            .bind(etab)
            .bind(espace_id)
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
            "espace.rouvert",
            None,
            maintenant,
        )
        .await?;
        publier_evenement(
            &mut tx,
            etab,
            "espaces.rouvert",
            espace_id,
            Some(user),
            json!({ "espace_id": espace_id }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// ETR-140 : les membres effectifs. L'animateur voit l'origine (calculé, ajouté) ; les autres, les noms et les rôles.
    pub async fn espaces_cours_membres(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        espace_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<MembreEffectifVue>, EntDbError> {
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (_, r) = exiger_membre(&mut tx, etab, espace_id, moi.personne, jour, false).await?;
        let lignes = sqlx::query(
            "SELECT m.personne_id, btrim(COALESCE(p.prenom || ' ', '') || p.nom), m.role, (p.eleve_id IS NOT NULL), m.origine
               FROM (SELECT personne_id,
                            (array_agg(role ORDER BY CASE role WHEN 'animateur' THEN 0 WHEN 'contributeur' THEN 1 ELSE 2 END))[1] AS role,
                            min(origine) AS origine
                       FROM ent_espace_membres_a($1, $2, $3) GROUP BY personne_id) m
               JOIN ent_personne p ON p.etablissement_id = $1 AND p.id = m.personne_id
              ORDER BY (m.role = 'animateur') DESC, (p.eleve_id IS NOT NULL), lower(p.nom), lower(COALESCE(p.prenom, ''))",
        )
        .bind(etab)
        .bind(espace_id)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let voit_origine = r.est_animateur();
        // Un élève (ou son compte famille) ne voit pas la liste nominative de ses camarades : les adultes de l'espace et lui-même.
        let compte_eleve = matches!(role, "eleve" | "parent");
        Ok(lignes
            .iter()
            .filter(|l| {
                !compte_eleve || !l.get::<bool, _>(3) || l.get::<Uuid, _>(0) == moi.personne
            })
            .filter_map(|l| {
                Some(MembreEffectifVue {
                    personne_id: l.get(0),
                    nom_affiche: l.get(1),
                    role: RoleEspace::depuis_code(&l.get::<String, _>(2))?,
                    est_eleve: l.get(3),
                    origine: voit_origine.then(|| l.get::<String, _>(4)),
                })
            })
            .collect())
    }

    /// ETR-141, ETR-145 : ajoute un membre nominatif, daté, avec rôle. Un personnel de l'établissement (co-animateur, AESH,
    /// assistant d'éducation, intervenant) ; un **élève** seulement si l'animateur qui agit l'a en cours à la date (R-ET12),
    /// jamais animateur (ETR-143).
    pub async fn espaces_cours_membre_ajouter(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        espace_id: Uuid,
        m: NouveauMembre,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (e, r) = exiger_membre(&mut tx, etab, espace_id, moi.personne, jour, true).await?;
        exiger_role(r, RoleEspace::Animateur)?;
        exiger_ouvert(&e)?;
        annee_de(&mut tx, etab, espace_id).await?;
        let eleve: Option<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_personne WHERE etablissement_id = $1 AND id = $2 AND fusionnee_dans IS NULL",
        )
        .bind(etab)
        .bind(m.personne_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .flatten();
        match eleve {
            Some(eleve_id) => {
                if e.type_espace == "equipe" || e.type_espace == "service" {
                    return Err(invalide(
                        "Un espace d'équipe ou de service n'accueille pas d'élève.",
                    ));
                }
                if m.role == RoleEspace::Animateur {
                    return Err(invalide("Un élève n'est jamais animateur d'un espace."));
                }
                let en_cours: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM ent_public_cours_jour($1, $2, NULL, $3, $4))",
                )
                .bind(etab)
                .bind(jour)
                .bind(user)
                .bind(eleve_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if !en_cours {
                    // Même message que « inconnu » : on ne révèle pas l'existence d'un élève hors de sa portée.
                    return Err(invalide("Cet élève ne peut pas être ajouté à cet espace."));
                }
                // Un groupe se compose des élèves de l'espace de cours parent (ETR-103) : ajouté d'abord au parent.
                if e.type_espace == "groupe" {
                    let du_parent: bool = sqlx::query_scalar(
                        "SELECT EXISTS (SELECT 1 FROM ent_espace x
                                          JOIN LATERAL ent_espace_membres_a($1, x.parent_espace_id, $3) mp ON mp.personne_id = $4
                                         WHERE x.etablissement_id = $1 AND x.id = $2)",
                    )
                    .bind(etab)
                    .bind(espace_id)
                    .bind(jour)
                    .bind(m.personne_id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db)?;
                    if !du_parent {
                        return Err(invalide(
                            "Cet élève n'appartient pas à l'espace de cours du groupe.",
                        ));
                    }
                }
            }
            None => exiger_collegue_actif(&mut tx, etab, m.personne_id, jour).await?,
        }
        if m.personne_id == moi.personne {
            return Err(invalide("Vous êtes déjà membre de cet espace."));
        }
        ajouter_membre_interne(&mut tx, etab, espace_id, moi, &m, jour, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// ETR-142 : retire un membre ajouté, ou **exclut** un membre calculé (motif codé, daté). Un élève exclu garde son
    /// casier (ET7). Il reste toujours un animateur (R-ET16, CET-05).
    pub async fn espaces_cours_membre_retirer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        espace_id: Uuid,
        personne_id: Uuid,
        motif: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let motif = code_motif(motif)?;
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (e, r) = exiger_membre(&mut tx, etab, espace_id, moi.personne, jour, true).await?;
        exiger_role(r, RoleEspace::Animateur)?;
        exiger_ouvert(&e)?;
        annee_de(&mut tx, etab, espace_id).await?;
        if personne_id == moi.personne {
            return Err(invalide(
                "Pour vous retirer, transférez d'abord l'animation.",
            ));
        }
        let ajoute: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_espace_membre_ajoute WHERE etablissement_id = $1 AND espace_id = $2 AND personne_id = $3
                              AND retire_le IS NULL AND debut <= $4 AND (fin IS NULL OR fin >= $4))",
        )
        .bind(etab)
        .bind(espace_id)
        .bind(personne_id)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let present: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_espace_membres_a($1, $2, $3) WHERE personne_id = $4)",
        )
        .bind(etab)
        .bind(espace_id)
        .bind(jour)
        .bind(personne_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !present {
            return Err(introuvable());
        }
        if ajoute {
            sqlx::query(
                "UPDATE ent_espace_membre_ajoute SET retire_le = $4, retire_par_personne_id = $5, retire_motif_code = $6
                  WHERE etablissement_id = $1 AND espace_id = $2 AND personne_id = $3 AND retire_le IS NULL",
            )
            .bind(etab)
            .bind(espace_id)
            .bind(personne_id)
            .bind(maintenant)
            .bind(moi.personne)
            .bind(motif)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        // S'il reste un droit calculé (professeur du cours, élève du public), l'exclusion le retire pour de bon.
        let encore: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_espace_membres_a($1, $2, $3) WHERE personne_id = $4)",
        )
        .bind(etab)
        .bind(espace_id)
        .bind(jour)
        .bind(personne_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if encore {
            sqlx::query(
                "INSERT INTO ent_espace_membre_exclu (id, etablissement_id, espace_id, personne_id, debut, motif_code, exclu_par_personne_id, cree_le)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(espace_id)
            .bind(personne_id)
            .bind(jour)
            .bind(motif)
            .bind(moi.personne)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        if nombre_animateurs(&mut tx, etab, espace_id, jour).await? == 0 {
            return Err(conflit(
                "Un espace ne reste jamais sans animateur : désignez d'abord un autre animateur.",
            ));
        }
        toucher_activite(&mut tx, etab, espace_id, maintenant).await?;
        journaliser(
            &mut tx,
            etab,
            Some(espace_id),
            None,
            Some(moi.personne),
            if encore {
                "membre.exclu"
            } else {
                "membre.retire"
            },
            Some(motif),
            maintenant,
        )
        .await?;
        publier_evenement(
            &mut tx,
            etab,
            "espaces.membre_retire",
            espace_id,
            Some(user),
            json!({ "espace_id": espace_id, "personne_id": personne_id }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// ETR-143 : change le rôle d'un membre **ajouté** (lecteur, contributeur, co-animateur) ; un élève n'est jamais animateur.
    pub async fn espaces_cours_membre_role(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        espace_id: Uuid,
        personne_id: Uuid,
        nouveau: RoleEspace,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (e, r) = exiger_membre(&mut tx, etab, espace_id, moi.personne, jour, true).await?;
        exiger_role(r, RoleEspace::Animateur)?;
        exiger_ouvert(&e)?;
        annee_de(&mut tx, etab, espace_id).await?;
        let est_eleve: bool = sqlx::query_scalar(
            "SELECT eleve_id IS NOT NULL FROM ent_personne WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(personne_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .unwrap_or(false);
        if est_eleve && nouveau == RoleEspace::Animateur {
            return Err(invalide("Un élève n'est jamais animateur d'un espace."));
        }
        let ajoute: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_espace_membre_ajoute WHERE etablissement_id = $1 AND espace_id = $2 AND personne_id = $3
                              AND retire_le IS NULL AND debut <= $4 AND (fin IS NULL OR fin >= $4))",
        )
        .bind(etab)
        .bind(espace_id)
        .bind(personne_id)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !ajoute {
            return Err(conflit("Le rôle d'un membre calculé suit la structure : excluez-le, ou ajoutez-le avec un autre rôle."));
        }
        changer_role_interne(
            &mut tx,
            etab,
            espace_id,
            personne_id,
            nouveau,
            moi.personne,
            jour,
            maintenant,
        )
        .await?;
        if nombre_animateurs(&mut tx, etab, espace_id, jour).await? == 0 {
            return Err(conflit("Un espace ne reste jamais sans animateur."));
        }
        journaliser(
            &mut tx,
            etab,
            Some(espace_id),
            None,
            Some(moi.personne),
            "membre.role_change",
            Some(nouveau.code()),
            maintenant,
        )
        .await?;
        publier_evenement(
            &mut tx,
            etab,
            "espaces.role_change",
            espace_id,
            Some(user),
            json!({ "espace_id": espace_id, "personne_id": personne_id, "role": nouveau.code() }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// ETR-146 : transfère l'animation d'un espace de cours à un autre personnel (animateur ou direction). L'animateur
    /// sortant, s'il n'est pas professeur du cours, devient contributeur ; il reste au moins un animateur.
    pub async fn espaces_cours_transferer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        espace_id: Uuid,
        vers: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let e = ligne_espace(&mut tx, etab, espace_id, true)
            .await?
            .ok_or_else(introuvable)?;
        let r = role_dans_espace(&mut tx, etab, &e, moi.personne, jour).await?;
        if r != Some(RoleEspace::Animateur) && !est_direction(role) {
            return Err(introuvable());
        }
        exiger_ouvert(&e)?;
        annee_de(&mut tx, etab, espace_id).await?;
        exiger_collegue_actif(&mut tx, etab, vers, jour).await?;
        let deja: Option<RoleEspace> = role_dans_espace(&mut tx, etab, &e, vers, jour).await?;
        if deja == Some(RoleEspace::Animateur) {
            return Err(conflit("Cette personne anime déjà l'espace."));
        }
        // Une ligne « ajoutée » active est promue ; sinon une ligne est ajoutée (même pour un membre calculé en lecture).
        let ajoute: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_espace_membre_ajoute WHERE etablissement_id = $1 AND espace_id = $2 AND personne_id = $3
                              AND retire_le IS NULL AND debut <= $4 AND (fin IS NULL OR fin >= $4))",
        )
        .bind(etab)
        .bind(espace_id)
        .bind(vers)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ajoute {
            changer_role_interne(
                &mut tx,
                etab,
                espace_id,
                vers,
                RoleEspace::Animateur,
                moi.personne,
                jour,
                maintenant,
            )
            .await?;
        } else {
            let nv = NouveauMembre {
                personne_id: vers,
                role: RoleEspace::Animateur,
            };
            ajouter_membre_interne(&mut tx, etab, espace_id, moi, &nv, jour, maintenant).await?;
        }
        journaliser(
            &mut tx,
            etab,
            Some(espace_id),
            None,
            Some(moi.personne),
            "espace.animation_transferee",
            None,
            maintenant,
        )
        .await?;
        publier_evenement(
            &mut tx,
            etab,
            "espaces.animation_transferee",
            espace_id,
            Some(user),
            json!({ "espace_id": espace_id }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// ETR-144 : ce que voit un élève arrivé en cours d'année (défaut : depuis la rentrée, S-3216).
    pub async fn espaces_cours_visibilite_arrivant(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        espace_id: Uuid,
        v: VisibiliteArrivant,
        maintenant: DateTime<Utc>,
    ) -> Result<(), EntDbError> {
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (e, r) = exiger_membre(&mut tx, etab, espace_id, moi.personne, jour, true).await?;
        exiger_role(r, RoleEspace::Animateur)?;
        exiger_ouvert(&e)?;
        annee_de(&mut tx, etab, espace_id).await?;
        sqlx::query("UPDATE ent_espace SET visibilite_arrivant = $3, modifie_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(espace_id)
            .bind(v.code())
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
            "espace.visibilite_arrivant",
            Some(v.code()),
            maintenant,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// ETR-147 : historique des membres (entrées, sorties, exclusions, changements de rôle, avec les motifs), du plus
    /// récent au plus ancien. Animateur ou direction.
    pub async fn espaces_cours_historique_membres(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        espace_id: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<LigneHistoriqueMembre>, EntDbError> {
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let e = ligne_espace(&mut tx, etab, espace_id, false)
            .await?
            .ok_or_else(introuvable)?;
        let r = role_dans_espace(&mut tx, etab, &e, moi.personne, jour).await?;
        if r != Some(RoleEspace::Animateur) && !est_direction(role) {
            return Err(introuvable());
        }
        let l = sqlx::query(
            "SELECT le, action_code, detail_code FROM ent_espace_journal
              WHERE etablissement_id = $1 AND espace_id = $2 AND action_code LIKE 'membre.%'
              ORDER BY le DESC, id LIMIT 500",
        )
        .bind(etab)
        .bind(espace_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.iter()
            .map(|x| LigneHistoriqueMembre {
                le: x.get(0),
                action: x.get(1),
                detail: x.get(2),
            })
            .collect())
    }

    /// ETR-102 : reconduit **la structure de dossiers** d'un espace de l'année précédente dans l'espace neuf d'un même
    /// animateur (sans contributions d'élèves ni commentaires). Refusée si la cible a déjà des dossiers. La reconduction des
    /// éléments est le lot ET2b (objet partagé).
    pub async fn espaces_cours_reconduire(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        source: Uuid,
        cible: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<usize, EntDbError> {
        if source == cible {
            return Err(invalide("Choisissez deux espaces différents."));
        }
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (_, rs) = exiger_membre(&mut tx, etab, source, moi.personne, jour, false).await?;
        exiger_role(rs, RoleEspace::Animateur)?;
        let (ec, rc) = exiger_membre(&mut tx, etab, cible, moi.personne, jour, true).await?;
        exiger_role(rc, RoleEspace::Animateur)?;
        exiger_ouvert(&ec)?;
        annee_de(&mut tx, etab, source).await?;
        annee_de(&mut tx, etab, cible).await?;
        let (annee_s, annee_c): (Option<Uuid>, Option<Uuid>) = (
            sqlx::query_scalar(
                "SELECT annee_id FROM ent_espace WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(source)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?,
            sqlx::query_scalar(
                "SELECT annee_id FROM ent_espace WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(cible)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?,
        );
        let (Some(annee_s), Some(annee_c)) = (annee_s, annee_c) else {
            return Err(conflit(
                "On ne reconduit qu'entre deux espaces rattachés à une année scolaire.",
            ));
        };
        let (debut_s, debut_c): (NaiveDate, NaiveDate) = (
            sqlx::query_scalar(
                "SELECT date_debut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(annee_s)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?,
            sqlx::query_scalar(
                "SELECT date_debut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(annee_c)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?,
        );
        if debut_s >= debut_c {
            return Err(conflit("On ne reconduit que depuis une année antérieure."));
        }
        let deja: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_espace_dossier WHERE etablissement_id = $1 AND espace_id = $2")
            .bind(etab)
            .bind(cible)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if deja > 0 {
            return Err(conflit("L'espace cible contient déjà des dossiers."));
        }
        let dossiers = sqlx::query(
            "WITH RECURSIVE arbre AS (
                 SELECT id, parent_id, nom, nom_normalise, regle, 0 AS niveau FROM ent_espace_dossier
                  WHERE etablissement_id = $1 AND espace_id = $2 AND parent_id IS NULL AND supprime_le IS NULL
                 UNION ALL
                 SELECT d.id, d.parent_id, d.nom, d.nom_normalise, d.regle, a.niveau + 1 FROM ent_espace_dossier d
                   JOIN arbre a ON d.parent_id = a.id
                  WHERE d.etablissement_id = $1 AND d.espace_id = $2 AND d.supprime_le IS NULL)
             SELECT id, parent_id, nom, nom_normalise, regle FROM arbre ORDER BY niveau, nom_normalise",
        )
        .bind(etab)
        .bind(source)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut nouveaux = std::collections::HashMap::<Uuid, Uuid>::new();
        for d in &dossiers {
            let (ancien, parent): (Uuid, Option<Uuid>) = (d.get(0), d.get(1));
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_espace_dossier (id, etablissement_id, espace_id, parent_id, nom, nom_normalise, regle, cree_par_personne_id, cree_le, modifie_le)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $9)",
            )
            .bind(id)
            .bind(etab)
            .bind(cible)
            .bind(parent.and_then(|p| nouveaux.get(&p).copied()))
            .bind(d.get::<String, _>(2))
            .bind(d.get::<String, _>(3))
            .bind(d.get::<String, _>(4))
            .bind(moi.personne)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            nouveaux.insert(ancien, id);
        }
        sqlx::query("UPDATE ent_espace SET reconduit_de_espace_id = $3, modifie_le = $4 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(cible)
            .bind(source)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        toucher_activite(&mut tx, etab, cible, maintenant).await?;
        journaliser(
            &mut tx,
            etab,
            Some(cible),
            None,
            Some(moi.personne),
            "espace.reconduit",
            Some("dossiers"),
            maintenant,
        )
        .await?;
        publier_evenement(
            &mut tx,
            etab,
            "espaces.reconduit",
            cible,
            Some(user),
            json!({ "espace_id": cible, "source_id": source }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(dossiers.len())
    }
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct LigneHistoriqueMembre {
    pub le: DateTime<Utc>,
    pub action: String,
    pub detail: Option<String>,
}

// ───────────────────────── Espaces de groupe (lot ET3 : ETR-103, ETR-104) ─────────────────────────

/// Mode de répartition automatique des élèves d'un cours en groupes (ETR-104). L'aléatoire est **déterministe** : le
/// graine vient de l'appelant (règle 33 : aucune source d'aléa cachée dans la logique), ce qui rend l'aperçu reproductible.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModeRepartition {
    Alphabetique,
    Aleatoire { graine: u64 },
}

/// Répartit `eleves` (déjà triés par nom) en `n` groupes d'effectifs équilibrés (écart d'au plus un). Pure : testée sans base.
pub fn repartir(mut eleves: Vec<Uuid>, n: usize, mode: ModeRepartition) -> Vec<Vec<Uuid>> {
    let n = n.clamp(1, eleves.len().max(1));
    if let ModeRepartition::Aleatoire { graine } = mode {
        // Mélange de Fisher-Yates avec un générateur xorshift64* à graine donnée.
        let mut x = graine | 1;
        for i in (1..eleves.len()).rev() {
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            let r = x.wrapping_mul(0x2545_F491_4F6C_DD1D);
            eleves.swap(i, (r % (i as u64 + 1)) as usize);
        }
    }
    let (base, reste) = (eleves.len() / n, eleves.len() % n);
    let mut out = Vec::with_capacity(n);
    let mut it = eleves.into_iter();
    for g in 0..n {
        out.push(it.by_ref().take(base + usize::from(g < reste)).collect());
    }
    out
}

/// Un groupe à créer : un libellé et ses élèves (personnes).
#[derive(Debug, Clone, serde::Deserialize)]
pub struct NouveauGroupe {
    pub libelle: String,
    pub eleves: Vec<Uuid>,
}

impl PgEnt {
    /// ETR-104 : aperçu de la répartition des élèves du cours en `n` groupes (rien n'est créé). Animateur.
    pub async fn espaces_groupes_apercu(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        parent: Uuid,
        n: usize,
        mode: ModeRepartition,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<Vec<MembreEffectifVue>>, EntDbError> {
        if n == 0 || n > 30 {
            return Err(invalide(
                "Le nombre de groupes doit être compris entre 1 et 30.",
            ));
        }
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (e, r) = exiger_membre(&mut tx, etab, parent, moi.personne, jour, false).await?;
        exiger_role(r, RoleEspace::Animateur)?;
        if e.type_espace != "cours" {
            return Err(conflit("Les groupes se créent dans un espace de cours."));
        }
        let l = sqlx::query(
            "SELECT p.id, btrim(COALESCE(p.prenom || ' ', '') || p.nom), m.role
               FROM (SELECT DISTINCT personne_id, role FROM ent_espace_membres_a($1, $2, $3)) m
               JOIN ent_personne p ON p.etablissement_id = $1 AND p.id = m.personne_id AND p.eleve_id IS NOT NULL
              ORDER BY lower(p.nom), lower(COALESCE(p.prenom, '')), p.id",
        )
        .bind(etab)
        .bind(parent)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let fiches: std::collections::HashMap<Uuid, MembreEffectifVue> = l
            .iter()
            .filter_map(|r| {
                let id: Uuid = r.get(0);
                Some((
                    id,
                    MembreEffectifVue {
                        personne_id: id,
                        nom_affiche: r.get(1),
                        role: RoleEspace::depuis_code(&r.get::<String, _>(2))?,
                        est_eleve: true,
                        origine: None,
                    },
                ))
            })
            .collect();
        let ordre: Vec<Uuid> = l.iter().map(|r| r.get(0)).collect();
        Ok(repartir(ordre, n, mode)
            .into_iter()
            .map(|g| g.iter().filter_map(|i| fiches.get(i).cloned()).collect())
            .collect())
    }

    /// ETR-103 : crée des espaces de groupe dans un espace de cours. Animateur du parent ; les élèves sont **choisis parmi
    /// ceux du parent** (membres effectifs) ; les animateurs du groupe sont ceux du cours (calculés, jamais recopiés) ;
    /// un élève n'est que contributeur. Un même élève n'est pas dans deux groupes créés ensemble.
    pub async fn espaces_groupes_creer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        parent: Uuid,
        groupes: Vec<NouveauGroupe>,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<Uuid>, EntDbError> {
        if groupes.is_empty() || groupes.len() > 30 {
            return Err(invalide(
                "Le nombre de groupes doit être compris entre 1 et 30.",
            ));
        }
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (e, r) = exiger_membre(&mut tx, etab, parent, moi.personne, jour, true).await?;
        exiger_role(r, RoleEspace::Animateur)?;
        exiger_ouvert(&e)?;
        if e.type_espace != "cours" {
            return Err(conflit("Les groupes se créent dans un espace de cours."));
        }
        let annee: Uuid = sqlx::query_scalar(
            "SELECT annee_id FROM ent_espace WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(parent)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let eleves_parent: std::collections::HashSet<Uuid> = sqlx::query_scalar(
            "SELECT m.personne_id FROM ent_espace_membres_a($1, $2, $3) m
               JOIN ent_personne p ON p.etablissement_id = $1 AND p.id = m.personne_id AND p.eleve_id IS NOT NULL",
        )
        .bind(etab)
        .bind(parent)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let mut deja = std::collections::HashSet::new();
        for g in &groupes {
            nom_propre(&g.libelle, NOM_MAX).map_err(invalide)?;
            if g.eleves.is_empty() {
                return Err(invalide("Un groupe contient au moins un élève."));
            }
            for el in &g.eleves {
                if !eleves_parent.contains(el) {
                    return Err(invalide("Un élève n'appartient pas à cet espace de cours."));
                }
                if !deja.insert(*el) {
                    return Err(invalide("Un élève ne peut être que dans un groupe."));
                }
            }
        }
        let mut ids = Vec::new();
        for g in groupes {
            let libelle = nom_propre(&g.libelle, NOM_MAX).map_err(invalide)?;
            let quota = quota_du_profil(&mut tx, etab, "groupe").await?;
            let id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_espace
                    (id, etablissement_id, type, annee_id, parent_espace_id, libelle, couleur_code, icone_code, etat, quota_octets,
                     cree_par_personne_id, ouvert_eleves_le, derniere_activite_le, cree_le, modifie_le)
                 VALUES ($1, $2, 'groupe', $3, $4, $5, 'violet', 'equipe', 'ouvert', $6, $7, $8, $9, $9, $9)",
            )
            .bind(id)
            .bind(etab)
            .bind(annee)
            .bind(parent)
            .bind(&libelle)
            .bind(quota)
            .bind(moi.personne)
            .bind(jour)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            occupation_assurer(&mut tx, etab, id).await?;
            for el in &g.eleves {
                sqlx::query(
                    "INSERT INTO ent_espace_membre_ajoute
                        (id, etablissement_id, espace_id, personne_id, role, debut, motif_code, ajoute_par_personne_id, vu_le, cree_le)
                     VALUES ($1, $2, $3, $4, 'contributeur', $5, 'groupe', $6, $7, $7)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(el)
                .bind(jour)
                .bind(moi.personne)
                .bind(maintenant)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            }
            journaliser(
                &mut tx,
                etab,
                Some(id),
                None,
                Some(moi.personne),
                "espace.cree",
                Some("groupe"),
                maintenant,
            )
            .await?;
            publier_evenement(
                &mut tx,
                etab,
                "espaces.cree",
                id,
                Some(user),
                json!({ "espace_id": id, "type": "groupe", "parent_id": parent }),
            )
            .await?;
            ids.push(id);
        }
        toucher_activite(&mut tx, etab, parent, maintenant).await?;
        tx.commit().await.map_err(db)?;
        Ok(ids)
    }
}

/// Familles de fonctions qui peuvent avoir leur espace de service (lot ET3).
pub const FAMILLES_SERVICE: &[(&str, &str)] = &[
    ("direction", "Direction"),
    ("enseignement", "Enseignement"),
    ("education", "Vie scolaire"),
    ("administration", "Administration"),
    ("sante_social", "Santé et social"),
    ("accompagnement", "Accompagnement"),
    ("service_agents", "Services généraux"),
    ("technique", "Technique"),
    ("intervention", "Intervenants"),
];

/// Types d'instance qui n'ont **pas** d'espace partagé : leurs pièces sont confidentielles.
const INSTANCES_SANS_ESPACE: &[&str] = &["conseil_discipline", "commission_educative"];
/// Types d'instance d'élèves : espace de délégués, où les élèves contribuent.
const INSTANCES_DE_DELEGUES: &[&str] = &["cvl", "cvc", "ag_delegues"];

/// Ce qu'on ancre à un espace (lots ET3b et ET3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CibleAncree {
    Classe(Uuid),
    Equipe(Uuid),
    /// Famille de fonctions, parmi [`FAMILLES_SERVICE`].
    Service(&'static str),
    Instance(Uuid),
}

/// Une ancre pour laquelle l'appelant peut créer un espace.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct AncrePossible {
    /// `service` ou `instance`.
    pub genre: String,
    /// Code de la famille, ou identifiant de l'instance.
    pub cible: String,
    pub libelle: String,
}

impl PgEnt {
    /// ETR-104 : crée l'espace d'une **classe** (professeur principal animateur, professeurs de la classe contributeurs, élèves
    /// lecteurs) ou d'une **équipe** (coordinateurs animateurs, membres contributeurs, jamais d'élève ni d'invité). Les membres
    /// sont calculés (jamais recopiés). Réservé à un animateur calculé ou à la direction ; l'espace n'est jamais créé sans
    /// animateur adulte (R-ET16). Une équipe confidentielle ou autour d'un élève n'a pas d'espace partagé. Un seul espace par
    /// classe ou par équipe.
    pub async fn espaces_ancre_creer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        cible: CibleAncree,
        libelle: Option<String>,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let (type_code, annee, libelle_ref, couleur, icone): (
            &str,
            Option<Uuid>,
            String,
            &str,
            &str,
        ) = match cible {
            CibleAncree::Classe(id) => {
                let r = sqlx::query(
                    "SELECT c.annee_id, c.libelle, y.date_fin FROM ent_classe c
                       JOIN ent_annee_scolaire y ON y.id = c.annee_id AND y.etablissement_id = c.etablissement_id
                      WHERE c.etablissement_id = $1 AND c.id = $2",
                )
                .bind(etab)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?;
                let fin: NaiveDate = r.get(2);
                if fin < jour {
                    return Err(conflit("L'année de cette classe est terminée."));
                }
                ("classe", Some(r.get(0)), r.get(1), "vert", "etoile")
            }
            CibleAncree::Equipe(id) => {
                let r = sqlx::query(
                    "SELECT annee_id, libelle, objet_eleve_id IS NOT NULL OR confidentielle, au
                       FROM ent_equipe WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?;
                let confidentielle: bool = r.get(2);
                let au: Option<NaiveDate> = r.get(3);
                if confidentielle {
                    return Err(conflit(
                        "Une équipe confidentielle ou autour d'un élève n'a pas d'espace partagé.",
                    ));
                }
                if au.is_some_and(|d| d < jour) {
                    return Err(conflit("Cette équipe est terminée."));
                }
                ("equipe", r.get(0), r.get(1), "orange", "equipe")
            }
            CibleAncree::Service(famille) => {
                exiger_personnel(role)?;
                let libelle = FAMILLES_SERVICE
                    .iter()
                    .find(|f| f.0 == famille)
                    .ok_or_else(|| invalide("Service inconnu."))?
                    .1;
                ("service", None, libelle.to_string(), "orange", "equipe")
            }
            CibleAncree::Instance(id) => {
                exiger_personnel(role)?;
                let r = sqlx::query(
                    "SELECT i.annee_id, i.libelle, i.etat, i.au, COALESCE(t.code, '') FROM ent_instance i
                       LEFT JOIN ref_instance_type t ON t.id = i.type_id
                      WHERE i.etablissement_id = $1 AND i.id = $2",
                )
                .bind(etab)
                .bind(id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?
                .ok_or_else(introuvable)?;
                let etat: String = r.get(2);
                let au: Option<NaiveDate> = r.get(3);
                let code: String = r.get(4);
                if etat == "close" || au.is_some_and(|d| d < jour) {
                    return Err(conflit("Cette instance est close."));
                }
                if INSTANCES_SANS_ESPACE.contains(&code.as_str()) {
                    return Err(conflit(
                        "Cette instance est confidentielle : elle n'a pas d'espace partagé.",
                    ));
                }
                let type_code = if INSTANCES_DE_DELEGUES.contains(&code.as_str()) {
                    "delegues"
                } else {
                    "instance"
                };
                (type_code, r.get(0), r.get(1), "violet", "equipe")
            }
        };
        let existe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_espace_ancrage a
               JOIN ent_espace e ON e.etablissement_id = a.etablissement_id AND e.id = a.espace_id AND e.etat <> 'efface'
              WHERE a.etablissement_id = $1 AND a.type = $2
                AND COALESCE(a.classe_id::text, a.equipe_id::text, a.instance_id::text, a.service_famille) = $3)",
        )
        .bind(etab)
        .bind(type_code)
        .bind(match cible {
            CibleAncree::Classe(i) | CibleAncree::Equipe(i) | CibleAncree::Instance(i) => i.to_string(),
            CibleAncree::Service(f) => f.to_string(),
        })
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if existe {
            return Err(conflit("Cet élément a déjà son espace."));
        }
        let nom = match libelle {
            Some(l) => nom_propre(&l, NOM_MAX).map_err(invalide)?,
            None => nom_propre(&libelle_ref, NOM_MAX).unwrap_or_else(|_| "Espace".to_string()),
        };
        let quota = quota_du_profil(
            &mut tx,
            etab,
            if type_code == "classe" {
                "classe"
            } else {
                "equipe"
            },
        )
        .await?;
        let id = Uuid::new_v4();
        let ouvert_le = if type_code == "classe" {
            Some(jour)
        } else {
            None
        };
        sqlx::query(
            "INSERT INTO ent_espace
                (id, etablissement_id, type, annee_id, libelle, couleur_code, icone_code, etat, quota_octets,
                 cree_par_personne_id, ouvert_eleves_le, contributions_eleves_ouvertes, derniere_activite_le, cree_le, modifie_le)
             VALUES ($1, $2, $3, $4, $5, $6, $7, 'ouvert', $8, $9, $10, false, $11, $11, $11)",
        )
        .bind(id)
        .bind(etab)
        .bind(type_code)
        .bind(annee)
        .bind(&nom)
        .bind(couleur)
        .bind(icone)
        .bind(quota)
        .bind(moi.personne)
        .bind(ouvert_le)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        match cible {
            CibleAncree::Classe(c) => {
                sqlx::query("INSERT INTO ent_espace_ancrage (espace_id, etablissement_id, type, classe_id, cree_le) VALUES ($1, $2, 'classe', $3, $4)")
                    .bind(id)
                    .bind(etab)
                    .bind(c)
                    .bind(maintenant)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
            CibleAncree::Equipe(q) => {
                sqlx::query("INSERT INTO ent_espace_ancrage (espace_id, etablissement_id, type, equipe_id, cree_le) VALUES ($1, $2, 'equipe', $3, $4)")
                    .bind(id)
                    .bind(etab)
                    .bind(q)
                    .bind(maintenant)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
            CibleAncree::Service(f) => {
                sqlx::query("INSERT INTO ent_espace_ancrage (espace_id, etablissement_id, type, service_famille, cree_le) VALUES ($1, $2, 'service', $3, $4)")
                    .bind(id)
                    .bind(etab)
                    .bind(f)
                    .bind(maintenant)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
            CibleAncree::Instance(i) => {
                sqlx::query("INSERT INTO ent_espace_ancrage (espace_id, etablissement_id, type, instance_id, cree_le) VALUES ($1, $2, $3, $4, $5)")
                    .bind(id)
                    .bind(etab)
                    .bind(type_code)
                    .bind(i)
                    .bind(maintenant)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
            }
        }
        // Un service ou une instance n'a pas d'animateur calculé : la personne qui le crée (membre ou direction) l'anime.
        if matches!(cible, CibleAncree::Service(_) | CibleAncree::Instance(_)) {
            let membre: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_espace_membres_a($1, $2, $3) WHERE personne_id = $4)")
                .bind(etab)
                .bind(id)
                .bind(jour)
                .bind(moi.personne)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if !membre && !est_direction(role) {
                return Err(introuvable());
            }
            sqlx::query(
                "INSERT INTO ent_espace_membre_ajoute
                    (id, etablissement_id, espace_id, personne_id, role, debut, motif_code, ajoute_par_personne_id, vu_le, cree_le)
                 VALUES ($1, $2, $3, $4, 'animateur', $5, 'createur', $4, $6, $6)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(moi.personne)
            .bind(jour)
            .bind(maintenant)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        let animateurs: Vec<Uuid> = sqlx::query_scalar(
            "SELECT personne_id FROM ent_espace_membres_a($1, $2, $3) WHERE role = 'animateur'",
        )
        .bind(etab)
        .bind(id)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if animateurs.is_empty() {
            return Err(conflit("Cet espace n'aurait aucun animateur : désignez d'abord un professeur principal ou un coordinateur."));
        }
        if !animateurs.contains(&moi.personne) && !est_direction(role) {
            // Même réponse qu'un élément hors de portée : on ne révèle pas la composition d'une classe ou d'une équipe.
            return Err(introuvable());
        }
        occupation_assurer(&mut tx, etab, id).await?;
        journaliser(
            &mut tx,
            etab,
            Some(id),
            None,
            Some(moi.personne),
            "espace.cree",
            Some(type_code),
            maintenant,
        )
        .await?;
        let evt = publier_evenement(
            &mut tx,
            etab,
            "espaces.cree",
            id,
            Some(user),
            json!({ "espace_id": id, "type": type_code }),
        )
        .await?;
        for a in animateurs.iter().filter(|a| **a != moi.personne) {
            avertir(
                &mut tx,
                etab,
                *a,
                "espaces.cree",
                "Un espace partagé a été créé pour vous",
                "Ouvrez « Mes espaces » dans l'ENT : vous en êtes animateur.",
                id,
                evt,
                maintenant,
            )
            .await?;
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Services et instances pour lesquels je peux créer un espace (et qui n'en ont pas encore) : les miens, ou tous pour la
    /// direction.
    pub async fn espaces_ancres_possibles(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Vec<AncrePossible>, EntDbError> {
        exiger_personnel(role)?;
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let dir = est_direction(role);
        let pris: Vec<String> = sqlx::query_scalar(
            "SELECT COALESCE(a.instance_id::text, a.service_famille) FROM ent_espace_ancrage a
               JOIN ent_espace e ON e.etablissement_id = a.etablissement_id AND e.id = a.espace_id AND e.etat <> 'efface'
              WHERE a.etablissement_id = $1 AND a.type IN ('service', 'instance', 'delegues')",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let miennes: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT fo.famille FROM ent_agent ag
               JOIN ent_agent_fonction af ON af.etablissement_id = $1 AND af.agent_id = ag.id AND af.annule_le IS NULL
                AND af.du <= $3 AND (af.au IS NULL OR af.au >= $3)
               JOIN ent_fonction fo ON fo.id = af.fonction_id
              WHERE ag.etablissement_id = $1 AND ag.personne_id = $2",
        )
        .bind(etab)
        .bind(moi.personne)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out: Vec<AncrePossible> = FAMILLES_SERVICE
            .iter()
            .filter(|(code, _)| {
                (dir || miennes.iter().any(|m| m == code)) && !pris.iter().any(|p| p == code)
            })
            .map(|(code, libelle)| AncrePossible {
                genre: "service".into(),
                cible: code.to_string(),
                libelle: libelle.to_string(),
            })
            .collect();
        let instances = sqlx::query(
            "SELECT i.id, i.libelle, COALESCE(t.code, ''),
                    EXISTS (SELECT 1 FROM ent_mandat m WHERE m.etablissement_id = $1 AND m.instance_id = i.id AND m.personne_id = $2
                             AND m.du <= $3 AND (m.clos_le IS NULL OR m.clos_le > $3))
               FROM ent_instance i LEFT JOIN ref_instance_type t ON t.id = i.type_id
              WHERE i.etablissement_id = $1 AND i.etat <> 'close' AND (i.au IS NULL OR i.au >= $3)
              ORDER BY i.libelle",
        )
        .bind(etab)
        .bind(moi.personne)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for r in &instances {
            let id: Uuid = r.get(0);
            let code: String = r.get(2);
            let mandat: bool = r.get(3);
            if (dir || mandat)
                && !INSTANCES_SANS_ESPACE.contains(&code.as_str())
                && !pris.contains(&id.to_string())
            {
                out.push(AncrePossible {
                    genre: "instance".into(),
                    cible: id.to_string(),
                    libelle: r.get(1),
                });
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// ETR-105 : crée un espace de **projet** (membres ajoutés nominativement, personnel uniquement ; le créateur en est
    /// l'animateur). Les élèves s'y ajoutent ensuite sous la règle R-ET12.
    pub async fn espaces_projet_creer(
        &self,
        etab: Uuid,
        user: Uuid,
        role: &str,
        libelle: &str,
        maintenant: DateTime<Utc>,
    ) -> Result<Uuid, EntDbError> {
        let (mut tx, moi) = self.espaces_debut(etab, user, role).await?;
        exiger_personnel(role)?;
        let jour = jour_a(&mut tx, etab, maintenant).await?;
        let nom = nom_propre(libelle, NOM_MAX).map_err(invalide)?;
        let quota = quota_du_profil(&mut tx, etab, "projet").await?;
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_espace
                (id, etablissement_id, type, libelle, couleur_code, icone_code, etat, quota_octets,
                 cree_par_personne_id, derniere_activite_le, cree_le, modifie_le)
             VALUES ($1, $2, 'projet', $3, 'turquoise', 'projet', 'ouvert', $4, $5, $6, $6, $6)",
        )
        .bind(id)
        .bind(etab)
        .bind(&nom)
        .bind(quota)
        .bind(moi.personne)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_espace_membre_ajoute
                (id, etablissement_id, espace_id, personne_id, role, debut, motif_code, ajoute_par_personne_id, vu_le, cree_le)
             VALUES ($1, $2, $3, $4, 'animateur', $5, 'createur', $4, $6, $6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(moi.personne)
        .bind(jour)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        occupation_assurer(&mut tx, etab, id).await?;
        journaliser(
            &mut tx,
            etab,
            Some(id),
            None,
            Some(moi.personne),
            "espace.cree",
            Some("projet"),
            maintenant,
        )
        .await?;
        publier_evenement(
            &mut tx,
            etab,
            "espaces.cree",
            id,
            Some(user),
            json!({ "espace_id": id, "type": "projet" }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }
}
