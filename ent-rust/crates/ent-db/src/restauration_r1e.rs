//! Socle 40, écrans restants du lot R1 : inscriptions au service (liste, incohérences « sans payeur » ou « parti »,
//! inscription d'une classe, reconduction) et non-repas d'un élève (liste, pour pouvoir les annuler).
//!
//! Aucune règle de droit ici : la grille datée reste posée par le chemin unique (`poser_grille_repas`).

use std::collections::HashMap;

use chrono::NaiveDate;
use domain_eleve::{DomainError, JoursMasque, PoserGrilleRepas, RegimeCode, SourceNonRepas};
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::TenantTx;

/// Au-delà, la liste demande de choisir une classe.
const INSCRIPTIONS_MAX: usize = 3000;

fn db(e: sqlx::Error) -> EntDbError {
    EntDbError::Domain(crate::pg_err::map_sqlx("restauration_r1e", e))
}

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, m)
}

/// Une inscription au service en cours à la date demandée, avec ses anomalies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct InscriptionRepas {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub activite_id: Uuid,
    pub service: String,
    /// Lundi à dimanche.
    pub jours: [bool; 7],
    pub debut: NaiveDate,
    pub fin: Option<NaiveDate>,
    /// Aucun payeur complet pour la restauration à la date.
    pub sans_payeur: bool,
    /// L'élève a quitté l'établissement mais reste inscrit.
    pub parti: bool,
}

/// Ce que ferait (ou a fait) une inscription en lot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ElevePropose {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    /// Pourquoi l'élève n'est pas inscrit ; absent : il l'est (ou le sera).
    pub ecarte: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LotInscription {
    pub apercu: bool,
    pub eleves: Vec<ElevePropose>,
    pub inscrits: usize,
}

/// Un non-repas en vigueur d'un élève.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NonRepasVue {
    pub id: Uuid,
    pub activite_id: Uuid,
    pub service: String,
    pub jour: NaiveDate,
    pub cause: String,
    /// Faux quand il vient d'un autre module (il s'annule à la source) ou que le délai est passé.
    pub annulable: bool,
}

struct Candidat {
    eleve_id: Uuid,
    nom: String,
    prenom: String,
    classe: Option<String>,
    regime: Option<String>,
    activite_id: Uuid,
    jours: [bool; 7],
    /// L'inscription reconduite avait été close par une décision de la direction.
    close_par_direction: bool,
}

impl PgEnt {
    fn exiger_gestion_inscriptions(role: &str) -> Result<(), EntDbError> {
        if Self::role_can_manage_repas(role) {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Les inscriptions au service en cours à `date` (RES-124), toutes classes ou une seule.
    pub async fn repas_inscriptions_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        date: NaiveDate,
        classe: Option<&str>,
    ) -> Result<Vec<InscriptionRepas>, EntDbError> {
        Self::exiger_gestion_inscriptions(role)?;
        let classe = classe.map(str::trim).filter(|c| !c.is_empty());
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT e.id, e.nom, e.prenom, e.classe, (e.date_sortie IS NOT NULL AND e.date_sortie < $2) AS parti,
                    a.id AS activite_id, a.libelle, g.lun, g.mar, g.mer, g.jeu, g.ven, g.sam, g.dim,
                    g.date_debut, g.date_fin
               FROM ent_eleve_grille_repas g
               JOIN ent_eleve e ON e.etablissement_id = g.etablissement_id AND e.id = g.eleve_id
               JOIN ent_repas_activite a ON a.etablissement_id = g.etablissement_id AND a.id = g.activite_id
              WHERE g.etablissement_id = $1 AND g.date_debut <= $2 AND (g.date_fin IS NULL OR g.date_fin >= $2)
                AND ($3::text IS NULL OR e.classe = $3)
              ORDER BY e.classe, e.nom, e.prenom, a.code LIMIT 3001",
        )
        .bind(etab)
        .bind(date)
        .bind(classe)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if rows.len() > INSCRIPTIONS_MAX {
            return Err(invalide("trop d'inscriptions : choisissez une classe"));
        }
        let ids: Vec<Uuid> = rows.iter().map(|r| r.get("id")).collect();
        let caches = self
            .eleves_caches_au_tiers(etab, acteur, role, &ids)
            .await?;
        let mut payeur: HashMap<Uuid, bool> = HashMap::new();
        let mut v = Vec::with_capacity(rows.len());
        for r in &rows {
            let eleve: Uuid = r.get("id");
            if caches.contains(&eleve) {
                continue;
            }
            let complet = match payeur.get(&eleve) {
                Some(c) => *c,
                None => {
                    let lus = crate::facturation_payeurs::payeurs_a(
                        &mut tx,
                        etab,
                        eleve,
                        "restauration",
                        date,
                        false,
                    )
                    .await?;
                    let c = lus.complete();
                    payeur.insert(eleve, c);
                    c
                }
            };
            v.push(InscriptionRepas {
                eleve_id: eleve,
                nom: r.get("nom"),
                prenom: r.get("prenom"),
                classe: r.get("classe"),
                activite_id: r.get("activite_id"),
                service: r.get("libelle"),
                jours: [
                    r.get("lun"),
                    r.get("mar"),
                    r.get("mer"),
                    r.get("jeu"),
                    r.get("ven"),
                    r.get("sam"),
                    r.get("dim"),
                ],
                debut: r.get("date_debut"),
                fin: r.get("date_fin"),
                sans_payeur: !complet,
                parti: r.get("parti"),
            });
        }
        // La consultation n'écrit rien.
        drop(tx);
        Ok(v)
    }

    async fn repas_poser_lot(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        candidats: Vec<Candidat>,
        debut: NaiveDate,
        apercu: bool,
    ) -> Result<LotInscription, EntDbError> {
        let ids: Vec<Uuid> = candidats.iter().map(|c| c.eleve_id).collect();
        let caches = self
            .eleves_caches_au_tiers(etab, acteur, role, &ids)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let deja: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT eleve_id, activite_id FROM ent_eleve_grille_repas
              WHERE etablissement_id = $1 AND eleve_id = ANY($2) AND (date_fin IS NULL OR date_fin >= $3)",
        )
        .bind(etab)
        .bind(&ids)
        .bind(debut)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let deja: std::collections::HashSet<(Uuid, Uuid)> = deja.into_iter().collect();
        let mut eleves = Vec::with_capacity(candidats.len());
        let mut inscrits = 0;
        for c in candidats {
            if caches.contains(&c.eleve_id) {
                continue;
            }
            let externe =
                c.regime.as_deref().and_then(RegimeCode::depuis_texte) == Some(RegimeCode::Externe);
            let mut ecarte = if deja.contains(&(c.eleve_id, c.activite_id)) {
                Some("déjà inscrit à cette date".to_string())
            } else if externe {
                Some("externe : pas d'inscription au forfait".to_string())
            } else if c.close_par_direction {
                Some("inscription close par la direction : à reprendre avec elle".to_string())
            } else {
                None
            };
            if ecarte.is_none() {
                if !apercu {
                    let j = c.jours;
                    let pose = self
                        .poser_grille_repas(PoserGrilleRepas {
                            etablissement_id: etab,
                            eleve_id: c.eleve_id,
                            activite_id: c.activite_id,
                            jours: JoursMasque {
                                lun: j[0],
                                mar: j[1],
                                mer: j[2],
                                jeu: j[3],
                                ven: j[4],
                                sam: j[5],
                                dim: j[6],
                            },
                            date_debut: debut,
                            actor_user_id: Some(acteur.to_string()),
                        })
                        .await;
                    match pose {
                        Ok(_) => inscrits += 1,
                        // Un refus sur un élève (parti, protégé) n'arrête pas les autres ; une panne, si.
                        Err(
                            e @ (EntDbError::Domain(DomainError::NotFound | DomainError::Conflit)
                            | EntDbError::Refus(..)
                            | EntDbError::ConflitDossier(..)),
                        ) => {
                            ecarte = Some(e.to_string());
                        }
                        Err(e) => return Err(e),
                    }
                } else {
                    inscrits += 1;
                }
            }
            eleves.push(ElevePropose {
                eleve_id: c.eleve_id,
                nom: c.nom,
                prenom: c.prenom,
                classe: c.classe,
                ecarte,
            });
        }
        Ok(LotInscription {
            apercu,
            eleves,
            inscrits,
        })
    }

    /// Inscrit une classe au service à partir d'une date (RES-133), avec aperçu.
    #[allow(clippy::too_many_arguments)]
    pub async fn repas_inscrire_classe_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: &str,
        activite: Uuid,
        jours: [bool; 7],
        debut: NaiveDate,
        apercu: bool,
    ) -> Result<LotInscription, EntDbError> {
        Self::exiger_gestion_inscriptions(role)?;
        if !jours.contains(&true) {
            return Err(invalide("choisissez au moins un jour"));
        }
        let classe = classe.trim();
        if classe.is_empty() {
            return Err(invalide("indiquez la classe"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT id, nom, prenom, classe, regime FROM ent_eleve
              WHERE etablissement_id = $1 AND classe = $2 AND (date_sortie IS NULL OR date_sortie >= $3)
              ORDER BY nom, prenom, id LIMIT 500",
        )
        .bind(etab)
        .bind(classe)
        .bind(debut)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let candidats = rows
            .iter()
            .map(|r| Candidat {
                eleve_id: r.get("id"),
                nom: r.get("nom"),
                prenom: r.get("prenom"),
                classe: r.get("classe"),
                regime: r.get("regime"),
                activite_id: activite,
                jours,
                close_par_direction: false,
            })
            .collect();
        self.repas_poser_lot(etab, acteur, role, candidats, debut, apercu)
            .await
    }

    /// Reconduit à `debut` les inscriptions closes entre `du` et `au` (fin de l'année passée) des élèves toujours
    /// présents (RES-134), avec aperçu.
    #[allow(clippy::too_many_arguments)]
    pub async fn repas_reconduire_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
        debut: NaiveDate,
        apercu: bool,
    ) -> Result<LotInscription, EntDbError> {
        Self::exiger_gestion_inscriptions(role)?;
        if au < du || debut <= au || (au - du).num_days() > 92 {
            return Err(invalide(
                "période de fin (3 mois au plus) puis date de reprise postérieure",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT DISTINCT ON (g.eleve_id, g.activite_id) e.id, e.nom, e.prenom, e.classe, e.regime, g.activite_id,
                    g.lun, g.mar, g.mer, g.jeu, g.ven, g.sam, g.dim,
                    EXISTS (SELECT 1 FROM ent_repas_fin_inscription f
                             WHERE f.etablissement_id = g.etablissement_id AND f.eleve_id = g.eleve_id
                               AND f.date_fin = g.date_fin) AS close_par_direction
               FROM ent_eleve_grille_repas g
               JOIN ent_eleve e ON e.etablissement_id = g.etablissement_id AND e.id = g.eleve_id
              WHERE g.etablissement_id = $1 AND g.date_fin BETWEEN $2 AND $3
                AND (e.date_sortie IS NULL OR e.date_sortie >= $4)
              ORDER BY g.eleve_id, g.activite_id, g.date_fin DESC LIMIT 3000",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .bind(debut)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let candidats = rows
            .iter()
            .map(|r| Candidat {
                eleve_id: r.get("id"),
                nom: r.get("nom"),
                prenom: r.get("prenom"),
                classe: r.get("classe"),
                regime: r.get("regime"),
                activite_id: r.get("activite_id"),
                jours: [
                    r.get("lun"),
                    r.get("mar"),
                    r.get("mer"),
                    r.get("jeu"),
                    r.get("ven"),
                    r.get("sam"),
                    r.get("dim"),
                ],
                close_par_direction: r.get("close_par_direction"),
            })
            .collect();
        self.repas_poser_lot(etab, acteur, role, candidats, debut, apercu)
            .await
    }

    /// Les non-repas posés (et non annulés) d'un élève, pour les voir et les annuler (RES-127).
    pub async fn repas_non_repas_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<NonRepasVue>, EntDbError> {
        Self::exiger_gestion_inscriptions(role)?;
        self.exiger_eleve_visible(etab, acteur, role, eleve).await?;
        if au < du || (au - du).num_days() > 366 {
            return Err(invalide("période invalide (un an au plus)"));
        }
        let limite = domain_eleve::horloge::jour_paris()
            - chrono::Duration::days(domain_eleve::DELAI_A_POSTERIORI_JOURS);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let rows = sqlx::query(
            "SELECT n.id, n.activite_id, a.libelle, n.jour, n.cause, n.source_socle
               FROM ent_repas_non_repas n
               JOIN ent_repas_activite a ON a.etablissement_id = n.etablissement_id AND a.id = n.activite_id
              WHERE n.etablissement_id = $1 AND n.eleve_id = $2 AND n.jour BETWEEN $3 AND $4 AND n.annule_le IS NULL
              ORDER BY n.jour, a.code",
        )
        .bind(etab)
        .bind(eleve)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(rows
            .iter()
            .map(|r| {
                let source: String = r.get("source_socle");
                let jour: NaiveDate = r.get("jour");
                NonRepasVue {
                    id: r.get("id"),
                    activite_id: r.get("activite_id"),
                    service: r.get("libelle"),
                    jour,
                    cause: r.get("cause"),
                    annulable: jour >= limite
                        && !SourceNonRepas::parse(&source).is_some_and(SourceNonRepas::automatique),
                }
            })
            .collect())
    }
}
