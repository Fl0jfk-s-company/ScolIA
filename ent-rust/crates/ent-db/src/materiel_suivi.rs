//! Socle 44 : qui traite une demande d'intervention, ce qu'elle attend, ce qu'elle a coûté, à qui elle a été
//! transmise (RSM-167 à 179) ; salle, garantie et valeur d'un bien (RSM-103, 106, 114, 116).
//! Rien n'est envoyé à l'extérieur : la transmission est consignée.

use chrono::{Duration, Utc};
use ent_types::materiel_suivi::*;
use sqlx::Row;
use uuid::Uuid;

use crate::cdi_pret::invalide;
use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::voyages_repo::{texte_opt, tx};

fn delai_jours(urgence: &str) -> i64 {
    match urgence {
        "haute" => 2,
        "basse" => 30,
        _ => 10,
    }
}

impl PgEnt {
    /// Les demandes ouvertes : toutes pour qui gère, sinon celles qui me sont confiées (la « journée » de l'agent).
    pub async fn materiel_traitements(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<TraitementDto>, EntDbError> {
        let gerer = self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query(
            "SELECT i.id, COALESCE(b.libelle, i.lieu_libelle, ''), i.description, i.urgence, i.etat, i.cree_le,
                    i.affecte_user_id, u.display_name, i.attente_motif, i.temps_minutes, i.cout_centimes, i.transmise_a, i.transmise_le
               FROM ent_materiel_intervention i
               LEFT JOIN ent_materiel_bien b ON b.etablissement_id = i.etablissement_id AND b.id = i.bien_id
               LEFT JOIN ent_user u ON u.id = i.affecte_user_id
              WHERE i.etablissement_id = $1 AND i.etat IN ('ouverte', 'en_cours') AND ($2 OR i.affecte_user_id = $3)
              ORDER BY CASE i.urgence WHEN 'haute' THEN 0 WHEN 'normale' THEN 1 ELSE 2 END, i.cree_le LIMIT 500",
        )
        .bind(a.etablissement_id)
        .bind(gerer)
        .bind(a.user_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        let maintenant = Utc::now();
        Ok(l.iter()
            .map(|r| {
                let urgence: String = r.get(3);
                let cree_le: chrono::DateTime<Utc> = r.get(5);
                TraitementDto {
                    id: r.get(0),
                    ou: r.get(1),
                    description: r.get(2),
                    en_retard: maintenant - cree_le > Duration::days(delai_jours(&urgence)),
                    urgence,
                    etat: r.get(4),
                    cree_le,
                    affecte_user_id: r.get(6),
                    affecte_nom: r.get(7),
                    attente_motif: r.get(8),
                    temps_minutes: r.get(9),
                    cout_centimes: r.get(10),
                    transmise_a: r.get(11),
                    transmise_le: r.get(12),
                }
            })
            .collect())
    }

    /// Qui gère affecte et transmet ; l'agent à qui la demande est confiée note l'attente, le temps et le coût.
    pub async fn materiel_traiter(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        s: TraitementSaisieDto,
    ) -> Result<(), EntDbError> {
        let gerer = self.materiel_signaler(a).await?;
        let attente = texte_opt(Some(s.attente_motif.as_str()), 200)?;
        let transmise = texte_opt(Some(s.transmise_a.as_str()), 120)?;
        if s.temps_minutes.is_some_and(|m| !(0..=100_000).contains(&m))
            || s.cout_centimes
                .is_some_and(|c| !(0..=100_000_000).contains(&c))
        {
            return Err(invalide("temps ou coût hors limites"));
        }
        let mut t = tx(self, a).await?;
        let r = sqlx::query("SELECT affecte_user_id FROM ent_materiel_intervention WHERE etablissement_id = $1 AND id = $2 AND etat IN ('ouverte','en_cours') FOR UPDATE")
            .bind(a.etablissement_id)
            .bind(id)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let actuel: Option<Uuid> = r.get(0);
        if !gerer && actuel != Some(a.user_id) {
            return Err(introuvable());
        }
        if gerer {
            if let Some(u) = s.affecte_user_id {
                let membre: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2 AND role NOT IN ('parent','eleve'))",
                )
                .bind(a.etablissement_id)
                .bind(u)
                .fetch_one(&mut *t)
                .await
                .map_err(db)?;
                if !membre {
                    return Err(invalide(
                        "on ne confie une demande qu'à un membre du personnel",
                    ));
                }
            }
        }
        sqlx::query(
            "UPDATE ent_materiel_intervention SET
                affecte_user_id = CASE WHEN $3 THEN $4 ELSE affecte_user_id END,
                transmise_le = CASE WHEN NOT $3 THEN transmise_le WHEN $8::text IS NULL THEN NULL
                                    WHEN transmise_a IS DISTINCT FROM $8 THEN $9 ELSE transmise_le END,
                transmise_a = CASE WHEN $3 THEN $8 ELSE transmise_a END,
                attente_motif = $5, temps_minutes = $6, cout_centimes = $7, modifie_le = now(), version = version + 1
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(gerer)
        .bind(s.affecte_user_id)
        .bind(attente)
        .bind(s.temps_minutes)
        .bind(s.cout_centimes)
        .bind(transmise)
        .bind(domain_eleve::horloge::jour_paris())
        .execute(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)
    }

    pub async fn materiel_salles(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<SalleMaterielDto>, EntDbError> {
        self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query("SELECT id, libelle FROM ent_salle WHERE etablissement_id = $1 AND actif ORDER BY libelle LIMIT 1000")
            .bind(a.etablissement_id)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l.iter()
            .map(|r| SalleMaterielDto {
                id: r.get(0),
                libelle: r.get(1),
            })
            .collect())
    }

    /// Les biens avec salle, garantie et valeur (hors réformés) : par salle, pour l'export et les fins de garantie.
    pub async fn materiel_fiches(&self, a: &Acteur<'_>) -> Result<Vec<BienFicheDto>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query(
            "SELECT b.id, b.etiquette, b.libelle, b.etat, b.salle_id, s.libelle, b.acquis_le, b.garantie_fin, b.valeur_centimes
               FROM ent_materiel_bien b
               LEFT JOIN ent_salle s ON s.etablissement_id = b.etablissement_id AND s.id = b.salle_id
              WHERE b.etablissement_id = $1 AND b.etat <> 'reforme' ORDER BY s.libelle NULLS LAST, b.libelle, b.etiquette LIMIT 3000",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l.iter()
            .map(|r| BienFicheDto {
                id: r.get(0),
                etiquette: r.get(1),
                libelle: r.get(2),
                etat: r.get(3),
                salle_id: r.get(4),
                salle: r.get(5),
                acquis_le: r.get(6),
                garantie_fin: r.get(7),
                valeur_centimes: r.get(8),
            })
            .collect())
    }

    pub async fn materiel_bien_fiche(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        f: FicheBienDto,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        if f.valeur_centimes
            .is_some_and(|v| !(0..=1_000_000_000).contains(&v))
        {
            return Err(invalide("valeur hors limites"));
        }
        let mut t = tx(self, a).await?;
        if let Some(s) = f.salle_id {
            let connue: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_salle WHERE etablissement_id = $1 AND id = $2)",
            )
            .bind(a.etablissement_id)
            .bind(s)
            .fetch_one(&mut *t)
            .await
            .map_err(db)?;
            if !connue {
                return Err(introuvable());
            }
        }
        let n = sqlx::query(
            "UPDATE ent_materiel_bien SET salle_id = $3, garantie_fin = $4, valeur_centimes = $5, modifie_le = now(), version = version + 1
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(f.salle_id)
        .bind(f.garantie_fin)
        .bind(f.valeur_centimes)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        t.commit().await.map_err(db)
    }
}

impl PgEnt {
    pub async fn materiel_stocks(&self, a: &Acteur<'_>) -> Result<Vec<StockDto>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query(
            "SELECT id, libelle, lieu, quantite, seuil FROM ent_materiel_stock WHERE etablissement_id = $1
              ORDER BY (quantite > seuil), libelle LIMIT 1000",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l.iter()
            .map(|r| StockDto {
                id: r.get(0),
                libelle: r.get(1),
                lieu: r.get(2),
                quantite: r.get(3),
                seuil: r.get(4),
            })
            .collect())
    }

    pub async fn materiel_stock_creer(
        &self,
        a: &Acteur<'_>,
        s: StockSaisieDto,
    ) -> Result<Uuid, EntDbError> {
        self.materiel_gerer(a).await?;
        let libelle = texte_opt(Some(s.libelle.as_str()), 120)?
            .ok_or_else(|| invalide("un nom est obligatoire"))?;
        let lieu = texte_opt(Some(s.lieu.as_str()), 120)?.unwrap_or_default();
        if !(0..=1_000_000).contains(&s.quantite) || !(0..=1_000_000).contains(&s.seuil) {
            return Err(invalide("quantité ou seuil hors limites"));
        }
        let id = Uuid::new_v4();
        let mut t = tx(self, a).await?;
        sqlx::query("INSERT INTO ent_materiel_stock (id, etablissement_id, libelle, lieu, quantite, seuil) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(id)
            .bind(a.etablissement_id)
            .bind(libelle)
            .bind(lieu)
            .bind(s.quantite)
            .bind(s.seuil)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Entrée ou sortie de stock ; on ne sort pas plus que ce qu'il reste.
    pub async fn materiel_stock_mouvement(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
        m: MouvementStockDto,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        let motif = texte_opt(Some(m.motif.as_str()), 200)?.unwrap_or_default();
        if m.delta == 0 || m.delta.unsigned_abs() > 100_000 {
            return Err(invalide(
                "indiquez un nombre entré (positif) ou sorti (négatif)",
            ));
        }
        let mut t = tx(self, a).await?;
        let actuel: i32 = sqlx::query_scalar("SELECT quantite FROM ent_materiel_stock WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
            .bind(a.etablissement_id)
            .bind(id)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let apres = i64::from(actuel) + i64::from(m.delta);
        if !(0..=1_000_000).contains(&apres) {
            return Err(invalide("il n'en reste pas assez"));
        }
        sqlx::query(
            "UPDATE ent_materiel_stock SET quantite = $3 WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(i32::try_from(apres).unwrap_or(0))
        .execute(&mut *t)
        .await
        .map_err(db)?;
        sqlx::query("INSERT INTO ent_materiel_stock_mouvement (id, etablissement_id, stock_id, delta, motif, par_user_id) VALUES ($1,$2,$3,$4,$5,$6)")
            .bind(Uuid::new_v4())
            .bind(a.etablissement_id)
            .bind(id)
            .bind(m.delta)
            .bind(motif)
            .bind(a.user_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        t.commit().await.map_err(db)
    }

    /// Qui gère voit tout ; les autres voient les leurs et ceux qui attendent un second constat.
    pub async fn materiel_etats_lieux(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<EtatLieuxDto>, EntDbError> {
        let gerer = self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query(
            "SELECT e.id, e.lieu, e.moment, e.observations, e.fait_le, COALESCE(u.display_name, ''), v.display_name,
                    (e.contre_signe_par IS NULL AND e.fait_par <> $2)
               FROM ent_materiel_etat_lieux e
               LEFT JOIN ent_user u ON u.id = e.fait_par
               LEFT JOIN ent_user v ON v.id = e.contre_signe_par
              WHERE e.etablissement_id = $1 AND ($3 OR e.fait_par = $2 OR e.contre_signe_par = $2 OR e.contre_signe_par IS NULL)
              ORDER BY e.lieu, e.fait_le DESC LIMIT 500",
        )
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .bind(gerer)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l.iter()
            .map(|r| EtatLieuxDto {
                id: r.get(0),
                lieu: r.get(1),
                moment: r.get(2),
                observations: r.get(3),
                fait_le: r.get(4),
                fait_par: r.get(5),
                contre_signe_par: r.get(6),
                a_contresigner: r.get(7),
            })
            .collect())
    }

    pub async fn materiel_etat_lieux_creer(
        &self,
        a: &Acteur<'_>,
        e: EtatLieuxSaisieDto,
    ) -> Result<Uuid, EntDbError> {
        self.materiel_signaler(a).await?;
        let observations = texte_opt(Some(e.observations.as_str()), 2000)?
            .ok_or_else(|| invalide("décrivez l'état"))?;
        if !matches!(e.moment.as_str(), "entree" | "sortie") {
            return Err(invalide("entrée ou sortie"));
        }
        let id = Uuid::new_v4();
        let mut t = tx(self, a).await?;
        let lieu = match e.chambre_id {
            Some(c) => sqlx::query_scalar::<_, String>(
                "SELECT left('Chambre ' || batiment || ' ' || code, 120) FROM ent_internat_chambre \
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(a.etablissement_id)
            .bind(c)
            .fetch_optional(&mut *t)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?,
            None => texte_opt(Some(e.lieu.as_str()), 120)?.ok_or_else(|| invalide("indiquez le lieu"))?,
        };
        sqlx::query("INSERT INTO ent_materiel_etat_lieux (id, etablissement_id, lieu, moment, observations, fait_par, chambre_id) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(id)
            .bind(a.etablissement_id)
            .bind(lieu)
            .bind(&e.moment)
            .bind(observations)
            .bind(a.user_id)
            .bind(e.chambre_id)
            .execute(&mut *t)
            .await
            .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Chambres occupées (ou déjà visitées cette année) : dernière entrée et dernière sortie depuis le 1er septembre.
    pub async fn materiel_chambres_etats(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<ChambreEtatDto>, EntDbError> {
        self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query(
            "WITH annee AS (SELECT make_date(extract(year FROM ent_aujourdhui_etab($1, now()) - interval '8 months')::int, 9, 1) AS debut)
             SELECT c.id, c.batiment || ' ' || c.code, o.n, e.entree, e.sortie
               FROM ent_internat_chambre c, annee,
                    LATERAL (SELECT count(*) AS n FROM ent_internat_affectation f
                              WHERE f.etablissement_id = $1 AND f.chambre_id = c.id
                                AND (f.fin IS NULL OR f.fin >= ent_aujourdhui_etab($1, now()))) o,
                    LATERAL (SELECT max(x.fait_le) FILTER (WHERE x.moment = 'entree') AS entree,
                                    max(x.fait_le) FILTER (WHERE x.moment = 'sortie') AS sortie
                               FROM ent_materiel_etat_lieux x
                              WHERE x.etablissement_id = $1 AND x.chambre_id = c.id AND x.fait_le >= annee.debut) e
              WHERE c.etablissement_id = $1 AND c.actif AND (o.n > 0 OR e.entree IS NOT NULL OR e.sortie IS NOT NULL)
              ORDER BY c.batiment, c.code LIMIT 500",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *t)
        .await
        .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l.iter()
            .map(|r| ChambreEtatDto {
                chambre_id: r.get(0),
                libelle: r.get(1),
                occupants: r.get(2),
                entree_le: r.get(3),
                sortie_le: r.get(4),
            })
            .collect())
    }

    /// Constat contradictoire : une autre personne, une seule fois.
    pub async fn materiel_etat_lieux_contresigner(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.materiel_signaler(a).await?;
        let mut t = tx(self, a).await?;
        let n = sqlx::query(
            "UPDATE ent_materiel_etat_lieux SET contre_signe_par = $3, contre_signe_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND contre_signe_par IS NULL AND fait_par <> $3",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .bind(a.user_id)
        .execute(&mut *t)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        t.commit().await.map_err(db)
    }
}

impl PgEnt {
    pub async fn materiel_durees_pret(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<DureePretDto>, EntDbError> {
        self.materiel_gerer(a).await?;
        let mut t = tx(self, a).await?;
        let l = sqlx::query("SELECT categorie, jours FROM ent_materiel_duree_pret WHERE etablissement_id = $1 ORDER BY categorie")
            .bind(a.etablissement_id)
            .fetch_all(&mut *t)
            .await
            .map_err(db)?;
        t.commit().await.map_err(db)?;
        Ok(l.iter()
            .map(|r| DureePretDto {
                categorie: r.get(0),
                jours: Some(r.get(1)),
            })
            .collect())
    }

    /// Règle ou efface la durée habituelle d'une catégorie.
    pub async fn materiel_duree_pret_regler(
        &self,
        a: &Acteur<'_>,
        d: DureePretDto,
    ) -> Result<(), EntDbError> {
        self.materiel_gerer(a).await?;
        if !crate::materiel_m1::CATEGORIES.contains(&d.categorie.as_str())
            || d.jours.is_some_and(|j| !(1..=730).contains(&j))
        {
            return Err(invalide(
                "catégorie inconnue, ou durée hors de 1 à 730 jours",
            ));
        }
        let mut t = tx(self, a).await?;
        sqlx::query(
            "DELETE FROM ent_materiel_duree_pret WHERE etablissement_id = $1 AND categorie = $2",
        )
        .bind(a.etablissement_id)
        .bind(&d.categorie)
        .execute(&mut *t)
        .await
        .map_err(db)?;
        if let Some(j) = d.jours {
            sqlx::query("INSERT INTO ent_materiel_duree_pret (etablissement_id, categorie, jours) VALUES ($1,$2,$3)")
                .bind(a.etablissement_id)
                .bind(&d.categorie)
                .bind(j)
                .execute(&mut *t)
                .await
                .map_err(db)?;
        }
        t.commit().await.map_err(db)
    }
}
