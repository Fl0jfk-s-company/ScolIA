//! Socle 44, lot RM8 (migration 7490) : prévision et préparation de rentrée. Besoins (par élève, par classe ou quantité fixe)
//! comparés au stock, quantités à commander, tâches de rentrée avec rappels. Les manuels sont traités par le CDI.
//!
//! - **Droits** : gérer (`agenda.lieux.gerer`), comme le reste du matériel.
//! - **Effectifs** : la saisie prime ; sinon les affectations de l'année préparée ; sinon (avant la rentrée) celles de l'année
//!   en cours, et l'écran le dit. Aucun nom d'élève, des comptes seulement.
//! - **Stock** : saisi, sinon les biens en service non prêtés de même catégorie et de même désignation.
//! - **Rappels** : un avis par tâche et par palier, au responsable désigné, sinon aux gestionnaires.

use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_auth::{Action, Portee};
use ent_types::materiel_rentree::*;
use sqlx::{FromRow, PgConnection};
use uuid::Uuid;

use crate::materiel_m1::CATEGORIES;
use crate::notif_modules::{notifier_comptes, Avis};
use crate::ref_commun::{conflit, db, introuvable, invalide, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::{texte, texte_opt, tx};

pub const KIND_RENTREE: &str = "materiel.rentree";

/// Tâches proposées : code, libellé, décalage en jours par rapport à la rentrée.
pub const MODELES: [(&str, &str, i64); 7] = [
    (
        "commandes",
        "Arrêter les besoins et passer les commandes de rentrée",
        -90,
    ),
    (
        "parc",
        "Vérifier le parc et clore les réparations en cours",
        -45,
    ),
    (
        "cles",
        "Préparer les clés et badges des personnels arrivants",
        -30,
    ),
    ("casiers", "Préparer l'attribution des casiers", -21),
    (
        "salles",
        "Préparer les salles (vidéoprojecteurs, ordinateurs, mobilier)",
        -14,
    ),
    (
        "securite",
        "Vérifier les extincteurs, les affichages et le registre de sécurité",
        -7,
    ),
    (
        "exercice",
        "Organiser le premier exercice d'évacuation de l'année",
        30,
    ),
];

/// Règles pures.
pub mod regles {
    /// Quantité totale : la marge ne s'applique qu'aux besoins proportionnels, arrondie à l'entier supérieur.
    pub fn total(base: &str, quantite: i32, effectif: i32, marge_pct: i32) -> i32 {
        if base == "fixe" {
            return quantite;
        }
        let brut = i64::from(quantite) * i64::from(effectif) * i64::from(100 + marge_pct);
        i32::try_from((brut + 99) / 100).unwrap_or(i32::MAX)
    }

    pub fn a_commander(total: i32, stock: i32) -> i32 {
        total.saturating_sub(stock).max(0)
    }
}

const REGLAGE_DEFAUT: RentreeReglageDto = RentreeReglageDto {
    marge_pct: 5,
    rappel_jours: 7,
};

async fn reglage_tx(c: &mut PgConnection, etab: Uuid) -> Result<RentreeReglageDto, EntDbError> {
    let r: Option<(i32, i32)> =
        sqlx::query_as("SELECT marge_pct, rappel_jours FROM ent_materiel_rentree_reglage WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_optional(c)
            .await
            .map_err(db)?;
    Ok(r.map_or(REGLAGE_DEFAUT, |(marge_pct, rappel_jours)| {
        RentreeReglageDto {
            marge_pct,
            rappel_jours,
        }
    }))
}

#[derive(FromRow)]
struct LigneBesoin {
    id: Uuid,
    libelle: String,
    categorie: String,
    niveau: Option<String>,
    base: String,
    quantite: i32,
    effectif_prevu: Option<i32>,
    stock_saisi: Option<i32>,
    version: i32,
    stock_parc: i64,
}

#[derive(FromRow)]
struct Effectif {
    niveau: Option<String>,
    eleves: i64,
    classes: i64,
}

async fn effectifs(
    c: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
    jour: NaiveDate,
) -> Result<Vec<Effectif>, EntDbError> {
    sqlx::query_as::<_, Effectif>(
        "SELECT c.niveau, count(DISTINCT af.eleve_id) AS eleves, count(DISTINCT c.id) AS classes FROM ent_classe c \
           LEFT JOIN ent_affectation af ON af.etablissement_id = c.etablissement_id AND af.classe_id = c.id \
                AND (af.date_fin IS NULL OR af.date_fin >= $3) \
          WHERE c.etablissement_id = $1 AND c.annee_id = $2 GROUP BY c.niveau",
    )
    .bind(etab)
    .bind(annee)
    .bind(jour)
    .fetch_all(c)
    .await
    .map_err(db)
}

/// Nombre retenu pour un besoin, `None` si l'année ne donne rien.
fn compter(e: &[Effectif], niveau: Option<&str>, base: &str) -> Option<i32> {
    let n: i64 = e
        .iter()
        .filter(|x| niveau.is_none() || x.niveau.as_deref() == niveau)
        .map(|x| {
            if base == "classe" {
                x.classes
            } else {
                x.eleves
            }
        })
        .sum();
    (n > 0).then(|| i32::try_from(n).unwrap_or(i32::MAX))
}

fn bornes(quantite: i32, effectif: Option<i32>, stock: Option<i32>) -> Result<(), EntDbError> {
    if !(1..=100_000).contains(&quantite)
        || effectif.is_some_and(|x| !(0..=100_000).contains(&x))
        || stock.is_some_and(|x| !(0..=1_000_000).contains(&x))
    {
        return Err(invalide());
    }
    Ok(())
}

async fn annee_existe(
    c: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
) -> Result<NaiveDate, EntDbError> {
    sqlx::query_scalar(
        "SELECT date_debut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(annee)
    .fetch_optional(c)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

impl PgEnt {
    /// Comptes du personnel qui portent le droit de gérer les lieux sur tout l'établissement.
    pub(crate) async fn materiel_gestionnaires(
        &self,
        c: &mut PgConnection,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let membres: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT m.user_id, m.role FROM ent_membership m WHERE m.etablissement_id = $1 AND m.role NOT IN ('parent', 'eleve') \
                AND COALESCE(m.etat, 'ouvert') = 'ouvert' AND (m.date_fin IS NULL OR m.date_fin >= $2)",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (u, role) in membres {
            let droits = self.droits_effectifs_conn(&mut *c, etab, u, &role).await?;
            if droits
                .iter()
                .any(|d| d.action == Action::AgendaLieuxGerer && d.portee == Portee::Etablissement)
            {
                out.push(u);
            }
        }
        Ok(out)
    }

    /// Tableau de rentrée d'une année (par défaut la prochaine, sinon l'année en cours).
    #[allow(clippy::type_complexity)]
    pub async fn rentree_tableau(
        &self,
        a: &Acteur<'_>,
        annee: Option<Uuid>,
    ) -> Result<RentreeTableauDto, EntDbError> {
        self.materiel_gerer(a).await?;
        let etab = a.etablissement_id;
        let jour = self.jour_etablissement(etab).await?;
        let mut t = tx(self, a).await?;
        let reglage = reglage_tx(&mut t, etab).await?;
        let lignes: Vec<(Uuid, String, NaiveDate, bool)> = sqlx::query_as(
            "SELECT id, libelle, date_debut, courante FROM ent_annee_scolaire WHERE etablissement_id = $1 ORDER BY date_debut",
        )
        .bind(etab)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let courante = lignes.iter().find(|l| l.3).map(|l| l.0);
        let choisie = annee
            .filter(|x| lignes.iter().any(|l| l.0 == *x))
            .or_else(|| lignes.iter().find(|l| l.2 > jour).map(|l| l.0))
            .or(courante)
            .or_else(|| lignes.last().map(|l| l.0));
        let annees = lignes
            .iter()
            .map(|l| RentreeAnneeDto {
                id: l.0,
                libelle: l.1.clone(),
                date_debut: l.2,
            })
            .collect();
        let personnes: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT m.user_id, COALESCE(u.display_name, 'Compte sans nom') AS nom FROM ent_membership m \
               JOIN ent_user u ON u.id = m.user_id \
              WHERE m.etablissement_id = $1 AND m.role NOT IN ('parent', 'eleve') AND COALESCE(m.etat, 'ouvert') = 'ouvert' \
              ORDER BY nom LIMIT 1000",
        )
        .bind(etab)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let niveaux: Vec<String> = sqlx::query_scalar(
            "SELECT DISTINCT niveau FROM ent_classe WHERE etablissement_id = $1 AND niveau IS NOT NULL \
                AND (annee_id = $2 OR annee_id = $3) ORDER BY niveau",
        )
        .bind(etab)
        .bind(choisie)
        .bind(courante)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        let mut besoins = Vec::new();
        let mut taches = Vec::new();
        if let Some(an) = choisie {
            let prevus = effectifs(&mut t, etab, an, jour).await?;
            let actuels = match courante {
                Some(c) if c != an => effectifs(&mut t, etab, c, jour).await?,
                _ => Vec::new(),
            };
            let l = sqlx::query_as::<_, LigneBesoin>(
                "SELECT b.id, b.libelle, b.categorie, b.niveau, b.base, b.quantite, b.effectif_prevu, b.stock_saisi, b.version, \
                    (SELECT count(*) FROM ent_materiel_bien m WHERE m.etablissement_id = b.etablissement_id \
                        AND m.categorie = b.categorie AND lower(btrim(m.libelle)) = lower(btrim(b.libelle)) AND m.etat = 'en_service' \
                        AND NOT EXISTS (SELECT 1 FROM ent_materiel_pret p WHERE p.etablissement_id = m.etablissement_id \
                            AND p.bien_id = m.id AND p.retour_le IS NULL)) AS stock_parc \
                 FROM ent_materiel_rentree_besoin b WHERE b.etablissement_id = $1 AND b.annee_id = $2 AND b.actif \
                 ORDER BY b.niveau NULLS FIRST, b.libelle LIMIT 500",
            )
            .bind(etab)
            .bind(an)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
            for b in l {
                let (effectif, source) = if b.base == "fixe" {
                    (0, "fixe")
                } else if let Some(n) = b.effectif_prevu {
                    (n, "saisi")
                } else if let Some(n) = compter(&prevus, b.niveau.as_deref(), &b.base) {
                    (n, "annee")
                } else if let Some(n) = compter(&actuels, b.niveau.as_deref(), &b.base) {
                    (n, "annee_courante")
                } else {
                    (0, "sans")
                };
                let total = regles::total(&b.base, b.quantite, effectif, reglage.marge_pct);
                let stock = b
                    .stock_saisi
                    .unwrap_or_else(|| i32::try_from(b.stock_parc).unwrap_or(i32::MAX));
                besoins.push(RentreeBesoinDto {
                    id: b.id,
                    libelle: b.libelle,
                    categorie: b.categorie,
                    niveau: b.niveau,
                    base: b.base,
                    quantite: b.quantite,
                    effectif_prevu: b.effectif_prevu,
                    stock_saisi: b.stock_saisi,
                    version: b.version,
                    effectif,
                    effectif_source: source.to_string(),
                    total,
                    stock,
                    a_commander: regles::a_commander(total, stock),
                });
            }
            let l: Vec<(Uuid, String, NaiveDate, Option<Uuid>, Option<String>, Option<DateTime<Utc>>)> = sqlx::query_as(
                "SELECT x.id, x.libelle, x.echeance, x.responsable_user_id, u.display_name, x.fait_le \
                   FROM ent_materiel_rentree_tache x LEFT JOIN ent_user u ON u.id = x.responsable_user_id \
                  WHERE x.etablissement_id = $1 AND x.annee_id = $2 AND x.retiree_le IS NULL ORDER BY x.echeance, x.libelle LIMIT 500",
            )
            .bind(etab)
            .bind(an)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
            let limite = jour + Duration::days(i64::from(reglage.rappel_jours));
            taches = l
                .into_iter()
                .map(
                    |(id, libelle, echeance, responsable_user_id, responsable_nom, fait_le)| {
                        let etat = if fait_le.is_some() {
                            "faite"
                        } else if echeance < jour {
                            "retard"
                        } else if echeance <= limite {
                            "proche"
                        } else {
                            "a_venir"
                        };
                        RentreeTacheDto {
                            id,
                            libelle,
                            echeance,
                            responsable_user_id,
                            responsable_nom,
                            fait_le,
                            etat: etat.to_string(),
                        }
                    },
                )
                .collect();
        }
        t.commit().await.map_err(db)?;
        Ok(RentreeTableauDto {
            annee_id: choisie,
            annees,
            niveaux,
            personnes: personnes
                .into_iter()
                .map(|(user_id, nom)| RentreePersonneDto { user_id, nom })
                .collect(),
            reglage,
            besoins,
            taches,
        })
    }

    pub async fn rentree_regler(
        &self,
        a: &Acteur<'_>,
        s: RentreeReglageDto,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        if !(0..=50).contains(&s.marge_pct) || !(0..=60).contains(&s.rappel_jours) {
            return Err(invalide());
        }
        let mut t = tx(self, a).await?;
        sqlx::query(
            "INSERT INTO ent_materiel_rentree_reglage (etablissement_id, marge_pct, rappel_jours, modifie_par) VALUES ($1,$2,$3,$4) \
             ON CONFLICT (etablissement_id) DO UPDATE SET marge_pct = $2, rappel_jours = $3, modifie_par = $4, modifie_le = now()",
        )
        .bind(a.etablissement_id)
        .bind(s.marge_pct)
        .bind(s.rappel_jours)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn rentree_besoin_creer(
        &self,
        a: &Acteur<'_>,
        s: RentreeBesoinSaisieDto,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        if !CATEGORIES.contains(&s.categorie.as_str())
            || !["eleve", "classe", "fixe"].contains(&s.base.as_str())
        {
            return Err(invalide());
        }
        bornes(s.quantite, s.effectif_prevu, s.stock_saisi)?;
        let libelle = texte(&s.libelle, 200)?;
        let niveau = texte_opt(s.niveau.as_deref(), 60)?;
        let mut t = tx(self, a).await?;
        annee_existe(&mut t, a.etablissement_id, s.annee_id).await?;
        sqlx::query(
            "INSERT INTO ent_materiel_rentree_besoin (id, etablissement_id, annee_id, libelle, categorie, niveau, base, quantite, \
                effectif_prevu, stock_saisi, cree_par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(s.annee_id)
        .bind(&libelle)
        .bind(&s.categorie)
        .bind(&niveau)
        .bind(&s.base)
        .bind(s.quantite)
        .bind(s.effectif_prevu)
        .bind(s.stock_saisi)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn rentree_besoin_modifier(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: RentreeBesoinModifDto,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        bornes(s.quantite, s.effectif_prevu, s.stock_saisi)?;
        let mut t = tx(self, a).await?;
        let n = sqlx::query(
            "UPDATE ent_materiel_rentree_besoin SET quantite = $4, effectif_prevu = $5, stock_saisi = $6, actif = $7, version = version + 1 \
              WHERE etablissement_id = $1 AND id = $2 AND version = $3",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(s.version)
        .bind(s.quantite)
        .bind(s.effectif_prevu)
        .bind(s.stock_saisi)
        .bind(s.actif)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit());
        }
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Ajoute les tâches types de l'année ; rejouable (une seule par modèle, même retirée).
    pub async fn rentree_preparer(&self, a: &Acteur<'_>, annee: Uuid) -> Result<usize, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let rentree = annee_existe(&mut t, a.etablissement_id, annee).await?;
        let mut n = 0;
        for (code, libelle, decalage) in MODELES {
            n += sqlx::query(
                "INSERT INTO ent_materiel_rentree_tache (id, etablissement_id, annee_id, modele_code, libelle, echeance, cree_par_user_id) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7) ON CONFLICT DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(a.etablissement_id)
            .bind(annee)
            .bind(code)
            .bind(libelle)
            .bind(rentree + Duration::days(decalage))
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?
            .rows_affected() as usize;
        }
        t.commit().await.map_err(db)?;
        Ok(n)
    }

    pub async fn rentree_tache_creer(
        &self,
        a: &Acteur<'_>,
        s: RentreeTacheSaisieDto,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        let libelle = texte(&s.libelle, 200)?;
        let mut t = tx(self, a).await?;
        annee_existe(&mut t, a.etablissement_id, s.annee_id).await?;
        if let Some(r) = s.responsable_user_id {
            let personnel: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent', 'eleve') \
                 AND COALESCE(etat, 'ouvert') = 'ouvert' AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1)))",
            )
            .bind(a.etablissement_id)
            .bind(r)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
            if !personnel {
                return Err(invalide());
            }
        }
        sqlx::query(
            "INSERT INTO ent_materiel_rentree_tache (id, etablissement_id, annee_id, libelle, echeance, responsable_user_id, cree_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(s.annee_id)
        .bind(&libelle)
        .bind(s.echeance)
        .bind(s.responsable_user_id)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn rentree_tache_fait(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        fait: bool,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let n = sqlx::query(
            "UPDATE ent_materiel_rentree_tache SET fait_le = CASE WHEN $3 THEN now() END, \
                fait_par_user_id = CASE WHEN $3 THEN $4::uuid END WHERE etablissement_id = $1 AND id = $2 AND retiree_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(fait)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        t.commit().await.map_err(db)?;
        Ok(())
    }

    /// Rappels d'un établissement au jour donné. Idempotent : un avis par tâche et par palier.
    pub(crate) async fn rentree_rappels_a(
        &self,
        etab: Uuid,
        jour: NaiveDate,
    ) -> Result<usize, EntDbError> {
        let mut t = crate::tenant_tx::TenantTx::begin(self.pool(), etab)
            .await
            .map_err(db)?;
        let r = reglage_tx(&mut t, etab).await?;
        let taches: Vec<(Uuid, String, NaiveDate, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, libelle, echeance, responsable_user_id FROM ent_materiel_rentree_tache \
              WHERE etablissement_id = $1 AND fait_le IS NULL AND retiree_le IS NULL AND echeance BETWEEN $2 AND $3 \
              ORDER BY echeance LIMIT 200",
        )
        .bind(etab)
        .bind(jour - Duration::days(60))
        .bind(jour + Duration::days(i64::from(r.rappel_jours)))
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        if !taches.is_empty() {
            let gestionnaires = self.materiel_gestionnaires(&mut t, etab, jour).await?;
            for (id, libelle, echeance, responsable) in &taches {
                let palier = if *echeance < jour {
                    "depasse"
                } else {
                    "proche"
                };
                let corps = format!(
                    "Rentrée : « {libelle} », à faire pour le {}.",
                    echeance.format("%d/%m/%Y")
                );
                let comptes = responsable.map_or_else(|| gestionnaires.clone(), |u| vec![u]);
                notifier_comptes(
                    &mut t,
                    &Avis {
                        etablissement_id: etab,
                        kind: KIND_RENTREE,
                        titre: "Préparation de rentrée",
                        corps: &corps,
                        eleve_id: None,
                        objet_id: *id,
                        cle: format!("rentree:{id}:{echeance}:{palier}"),
                    },
                    &comptes,
                )
                .await?;
            }
        }
        t.commit().await.map_err(db)?;
        Ok(taches.len())
    }

    /// Passage de la tâche de fond `materiel.rentree`, établissement par établissement.
    pub async fn rentree_rappels_tache(&self) -> Result<usize, EntDbError> {
        let borne = crate::service::etablissements_du_test();
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("materiel_rentree"),
        )
        .await
        .map_err(db)?
        {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            let jour = self.jour_etablissement(etab).await?;
            match self.rentree_rappels_a(etab, jour).await {
                Ok(n) => total += n,
                Err(e) => {
                    tracing::warn!(error = %e, "rappels de rentrée non exécutés pour un établissement")
                }
            }
        }
        Ok(total)
    }
}
