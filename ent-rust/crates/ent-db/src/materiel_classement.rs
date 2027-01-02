//! Socle 44, RM1 et RM5 : sous-catégories de l'établissement et badges d'accès (RSM-100, RSM-195). Un badge est un bien
//! prêté comme un autre ; aucun journal de passages n'est importé (R-RM22).

use ent_types::materiel::{ClassementDto, ClassementSaisieDto, SousCategorieDto, SousCategorieSaisieDto};
use sqlx::Row;
use uuid::Uuid;

use crate::cdi_pret::invalide;
use crate::materiel_m1::CATEGORIES;
use crate::ref_commun::{conflit, db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::{texte, tx};

impl PgEnt {
    pub async fn materiel_sous_categories(&self, a: &Acteur<'_>) -> Result<Vec<SousCategorieDto>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query(
            "SELECT id, categorie, libelle FROM ent_materiel_sous_categorie
              WHERE etablissement_id = $1 AND actif ORDER BY categorie, libelle")
            .bind(a.etablissement_id).fetch_all(&mut *t).await.map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l.iter().map(|r| SousCategorieDto { id: r.get("id"), categorie: r.get("categorie"), libelle: r.get("libelle") }).collect())
    }

    /// Ajoute une sous-catégorie (ou rétablit celle qui avait été retirée sous le même nom).
    pub async fn materiel_sous_categorie_creer(&self, a: &Acteur<'_>, s: SousCategorieSaisieDto) -> Result<Uuid, EntDbError> {
        self.materiel_gerer(a).await?;
        if !CATEGORIES.contains(&s.categorie.as_str()) {
            return Err(invalide("famille inconnue"));
        }
        let libelle = texte(&s.libelle, 80)?;
        let mut t = tx(self, a).await?;
        // « Tablette » et « tablette » sont la même : on reprend celle qui existe.
        let existante: Option<Uuid> = sqlx::query_scalar(
            "UPDATE ent_materiel_sous_categorie SET actif = true
              WHERE etablissement_id = $1 AND categorie = $2 AND lower(libelle) = lower($3) RETURNING id")
            .bind(a.etablissement_id).bind(&s.categorie).bind(&libelle)
            .fetch_optional(&mut *t).await.map_err(db)?;
        if let Some(id) = existante {
            t.commit().await.map_err(db)?;
            return Ok(id);
        }
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO ent_materiel_sous_categorie (id, etablissement_id, categorie, libelle)
             VALUES ($1, $2, $3, $4)
             ON CONFLICT (etablissement_id, categorie, libelle) DO UPDATE SET actif = true
             RETURNING id")
            .bind(Uuid::new_v4()).bind(a.etablissement_id).bind(&s.categorie).bind(&libelle)
            .fetch_one(&mut *t).await.map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Retire de la liste de choix ; les biens déjà classés gardent leur famille.
    pub async fn materiel_sous_categorie_retirer(&self, a: &Acteur<'_>, id: Uuid) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let n = sqlx::query("UPDATE ent_materiel_sous_categorie SET actif = false WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id).bind(id).execute(&mut *t).await.map_err(db)?.rows_affected();
        t.commit().await.map_err(db)?;
        if n == 0 { Err(introuvable()) } else { Ok(()) }
    }

    /// Biens classés ou badges. Un badge perdu attend sa désactivation même si personne ne l'a demandée.
    pub async fn materiel_classement(&self, a: &Acteur<'_>) -> Result<Vec<ClassementDto>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query(
            "SELECT b.id, b.etiquette, b.libelle, s.libelle AS sous_categorie, b.badge,
                    (b.badge AND b.desactivation_faite_le IS NULL
                       AND (b.etat = 'perdu' OR b.desactivation_demandee_le IS NOT NULL
                            -- Détenteur dont le départ est enregistré : à reprendre avant la fin de ses accès.
                            OR EXISTS (SELECT 1 FROM ent_materiel_pret m
                                         JOIN ent_personne p ON p.etablissement_id = m.etablissement_id AND p.user_id = m.user_id
                                         JOIN ent_agent ag ON ag.etablissement_id = p.etablissement_id AND ag.personne_id = p.id
                                         JOIN ent_agent_depart dp ON dp.etablissement_id = ag.etablissement_id AND dp.agent_id = ag.id
                                        WHERE m.etablissement_id = b.etablissement_id AND m.bien_id = b.id AND m.retour_le IS NULL
                                          AND dp.statut <> 'annule' AND dp.date_depart <= ent_aujourdhui_etab($1) + 30))) AS a_desactiver,
                    b.desactivation_faite_le IS NOT NULL AS desactive
               FROM ent_materiel_bien b
               LEFT JOIN ent_materiel_sous_categorie s
                 ON s.etablissement_id = b.etablissement_id AND s.id = b.sous_categorie_id
              WHERE b.etablissement_id = $1 AND (b.badge OR b.sous_categorie_id IS NOT NULL)
              ORDER BY a_desactiver DESC, b.etiquette LIMIT 2000")
            .bind(a.etablissement_id).fetch_all(&mut *t).await.map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l.iter().map(|r| ClassementDto {
            bien_id: r.get("id"),
            etiquette: r.get("etiquette"),
            libelle: r.get("libelle"),
            sous_categorie: r.get("sous_categorie"),
            badge: r.get("badge"),
            a_desactiver: r.get("a_desactiver"),
            desactive: r.get("desactive"),
        }).collect())
    }

    /// Classe un bien (désigné par son étiquette) : sous-catégorie de sa famille, et badge d'accès ou non.
    pub async fn materiel_classer(&self, a: &Acteur<'_>, s: ClassementSaisieDto) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        let etiquette = texte(&s.etiquette, 60)?;
        let mut t = tx(self, a).await?;
        let (bien, categorie): (Uuid, String) = sqlx::query_as(
            "SELECT id, categorie FROM ent_materiel_bien WHERE etablissement_id = $1 AND etiquette = $2 FOR UPDATE")
            .bind(a.etablissement_id).bind(&etiquette).fetch_optional(&mut *t).await.map_err(db)?
            .ok_or_else(introuvable)?;
        if let Some(sc) = s.sous_categorie_id {
            let famille: Option<String> = sqlx::query_scalar(
                "SELECT categorie FROM ent_materiel_sous_categorie WHERE etablissement_id = $1 AND id = $2 AND actif")
                .bind(a.etablissement_id).bind(sc).fetch_optional(&mut *t).await.map_err(db)?;
            if famille.as_deref() != Some(categorie.as_str()) {
                return Err(invalide("cette sous-catégorie n'est pas de la famille du bien"));
            }
        }
        sqlx::query("UPDATE ent_materiel_bien SET sous_categorie_id = $3, badge = $4, version = version + 1, modifie_le = now()
                      WHERE etablissement_id = $1 AND id = $2")
            .bind(a.etablissement_id).bind(bien).bind(s.sous_categorie_id).bind(s.badge)
            .execute(&mut *t).await.map_err(db)?;
        t.commit().await.map_err(db)
    }

    /// RSM-195 : la désactivation d'un badge est demandée, puis notée faite dans le système d'accès. Un badge retrouvé
    /// peut faire l'objet d'une nouvelle demande.
    pub async fn materiel_badge_desactivation(&self, a: &Acteur<'_>, bien: Uuid, faite: bool) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        let requete = if faite {
            "UPDATE ent_materiel_bien SET desactivation_demandee_le = COALESCE(desactivation_demandee_le, now()),
                    desactivation_faite_le = now(), modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND badge AND desactivation_faite_le IS NULL"
        } else {
            "UPDATE ent_materiel_bien SET desactivation_demandee_le = now(), desactivation_faite_le = NULL, modifie_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND badge"
        };
        let mut t = tx(self, a).await?;
        let n = sqlx::query(requete).bind(a.etablissement_id).bind(bien).execute(&mut *t).await.map_err(db)?.rows_affected();
        t.commit().await.map_err(db)?;
        if n == 0 { Err(conflit()) } else { Ok(()) }
    }
}
