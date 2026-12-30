//! Socle 45 (CDI), lot BIB8 (première tranche) : manuels scolaires. La liste d'une classe est calculée depuis les élèves
//! présents dans la classe et les enseignements optionnels suivis (D-022). Un manuel remis est « exclu du prêt » au CDI
//! jusqu'à son retour.

use domain_eleve::{manuel_degrade, EtatExemplaire, StatutExemplaire};
use ent_auth::Action;
use ent_types::cdi_manuels::*;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::cdi::journaliser_exemplaire;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

fn conflit(m: &'static str) -> EntDbError {
    refus(RefusMetier::Conflit, m)
}

/// Élèves concernés par un titre : dans une classe du niveau, et, pour un titre d'enseignement optionnel, qui le suivent.
/// `$1` = établissement ; `t` = le titre ; `a`, `c` = l'affectation de classe en cours et la classe.
/// L'offre change d'identifiant chaque année : on compare son code, dans l'année de la classe.
pub(crate) const CONCERNE: &str = "a.etablissement_id = $1 AND c.etablissement_id = $1 AND a.classe_id = c.id
    AND COALESCE(NULLIF(btrim(c.niveau), ''), (SELECT nv.libelle FROM ent_niveau nv WHERE nv.etablissement_id = $1 AND nv.id = c.niveau_id)) = t.niveau
    AND a.date_debut <= ent_aujourdhui_etab($1) AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1))
    AND (t.offre_id IS NULL OR EXISTS (SELECT 1 FROM ent_eleve_enseignement ee
          JOIN ent_offre_enseignement suivie ON suivie.etablissement_id = $1 AND suivie.id = ee.offre_id
          JOIN ent_offre_enseignement voulue ON voulue.etablissement_id = $1 AND voulue.id = t.offre_id AND voulue.code = suivie.code
          WHERE ee.etablissement_id = $1 AND ee.eleve_id = a.eleve_id AND ee.annee_id = c.annee_id AND ee.etat IN ('choisi', 'accepte')
            AND (ee.quitte_le IS NULL OR ee.quitte_le >= ent_aujourdhui_etab($1))))";

async fn titres_tx(c: &mut PgConnection, etab: Uuid) -> Result<Vec<TitreManuelDto>, EntDbError> {
    let l = sqlx::query(
        "SELECT t.id, n.titre, t.niveau, o.libelle,
                (SELECT count(*) FROM ent_exemplaire e WHERE e.etablissement_id = $1 AND e.notice_id = t.notice_id AND e.statut <> 'retire'),
                (SELECT count(*) FROM ent_exemplaire e WHERE e.etablissement_id = $1 AND e.notice_id = t.notice_id AND e.statut = 'disponible')
           FROM ent_manuel_titre t
           JOIN ent_cdi_notice n ON n.etablissement_id = t.etablissement_id AND n.id = t.notice_id
           LEFT JOIN ent_offre_enseignement o ON o.etablissement_id = t.etablissement_id AND o.id = t.offre_id
          WHERE t.etablissement_id = $1 AND t.retire_le IS NULL ORDER BY t.niveau, n.titre",
    )
    .bind(etab)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.iter()
        .map(|r| TitreManuelDto {
            id: r.get(0),
            titre: r.get(1),
            niveau: r.get(2),
            enseignement: r.get(3),
            exemplaires: r.get(4),
            disponibles: r.get(5),
        })
        .collect())
}

async fn choix_tx(
    c: &mut PgConnection,
    etab: Uuid,
    requete: &'static str,
) -> Result<Vec<ChoixCdi>, EntDbError> {
    let l = sqlx::query(requete)
        .bind(etab)
        .fetch_all(c)
        .await
        .map_err(db)?;
    Ok(l.iter()
        .map(|r| ChoixCdi {
            id: r.get(0),
            libelle: r.get(1),
        })
        .collect())
}

async fn classes_tx(c: &mut PgConnection, etab: Uuid) -> Result<Vec<ClasseManuelsDto>, EntDbError> {
    let l = sqlx::query(
        "SELECT c.id, c.libelle, v.niveau FROM ent_classe c
          CROSS JOIN LATERAL (SELECT COALESCE(NULLIF(btrim(c.niveau), ''),
                (SELECT nv.libelle FROM ent_niveau nv WHERE nv.etablissement_id = $1 AND nv.id = c.niveau_id)) AS niveau) v
          WHERE c.etablissement_id = $1 AND v.niveau IS NOT NULL AND EXISTS (SELECT 1 FROM ent_affectation a
                WHERE a.etablissement_id = $1 AND a.classe_id = c.id AND a.date_debut <= ent_aujourdhui_etab($1)
                  AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1)))
          ORDER BY v.niveau, c.libelle",
    )
    .bind(etab)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.iter()
        .map(|r| ClasseManuelsDto {
            id: r.get(0),
            libelle: r.get(1),
            niveau: r.get(2),
        })
        .collect())
}

/// Le manuel revient sur l'étagère (ou est déclaré perdu) : statut, état et journal de l'exemplaire.
async fn liberer_tx(
    c: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    exemplaire: Uuid,
    statut: StatutExemplaire,
    etat: Option<EtatExemplaire>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "UPDATE ent_exemplaire SET statut = $3, etat = COALESCE($4, etat), version = version + 1, modifie_le = now(), modifie_par = $5
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(exemplaire)
    .bind(statut.code())
    .bind(etat.map(|e| e.code()))
    .bind(acteur)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    journaliser_exemplaire(
        c,
        etab,
        exemplaire,
        "statut",
        Some(StatutExemplaire::ExcluPret.code()),
        Some(statut.code()),
        acteur,
        Some("retour de manuel"),
    )
    .await
}

impl PgEnt {
    pub async fn cdi_manuels_reference_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ReferenceManuelsDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = ReferenceManuelsDto {
            titres: titres_tx(&mut tx, etab).await?,
            classes: classes_tx(&mut tx, etab).await?,
            notices: choix_tx(&mut tx, etab, "SELECT id, titre FROM ent_cdi_notice WHERE etablissement_id = $1 AND nature_code = 'manuel' AND retiree_le IS NULL ORDER BY titre LIMIT 500").await?,
            enseignements: choix_tx(&mut tx, etab, "SELECT o.id, o.libelle FROM ent_offre_enseignement o
                JOIN ent_annee_scolaire y ON y.etablissement_id = $1 AND y.id = o.annee_id
                WHERE o.etablissement_id = $1 AND o.ferme_le IS NULL AND y.date_debut <= ent_aujourdhui_etab($1) AND y.date_fin >= ent_aujourdhui_etab($1)
                ORDER BY o.ordre, o.libelle LIMIT 500").await?,
        };
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    pub async fn cdi_manuel_titre_ajouter_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouveauTitreManuel,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiCataloguer)
            .await?;
        let niveau = n.niveau.trim();
        if niveau.is_empty() || niveau.chars().count() > 60 {
            return Err(conflit("choisissez un niveau"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ok: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cdi_notice WHERE etablissement_id = $1 AND id = $2 AND nature_code = 'manuel')
                AND ($3::uuid IS NULL OR EXISTS (SELECT 1 FROM ent_offre_enseignement WHERE etablissement_id = $1 AND id = $3))",
        )
        .bind(etab)
        .bind(n.notice_id)
        .bind(n.offre_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !ok {
            return Err(introuvable());
        }
        let ajoute = sqlx::query(
            "INSERT INTO ent_manuel_titre (id, etablissement_id, notice_id, niveau, offre_id, cree_par) VALUES ($1,$2,$3,$4,$5,$6)
             ON CONFLICT (etablissement_id, notice_id, niveau) WHERE retire_le IS NULL DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(n.notice_id)
        .bind(niveau)
        .bind(n.offre_id)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        if ajoute == 0 {
            return Err(conflit("ce manuel est déjà au programme de ce niveau"));
        }
        Ok(())
    }

    /// Les remises en cours restent suivies : retirer un titre ne fait que l'enlever des prochaines distributions.
    pub async fn cdi_manuel_titre_retirer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiCataloguer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_manuel_titre SET retire_le = now() WHERE etablissement_id = $1 AND id = $2 AND retire_le IS NULL")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?
            .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(introuvable());
        }
        Ok(())
    }

    /// Besoins et distribution d'une classe.
    pub async fn cdi_manuels_classe_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: Uuid,
    ) -> Result<ClasseDistributionDto, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes = sqlx::query(&format!(
            "SELECT a.eleve_id, trim(concat_ws(' ', el.prenom, el.nom)), t.id, n.titre, r.id, x.code_barres, r.etat_remise
               FROM ent_classe c
               JOIN ent_manuel_titre t ON t.etablissement_id = $1 AND t.retire_le IS NULL
               JOIN ent_affectation a ON {CONCERNE}
               JOIN ent_eleve el ON el.etablissement_id = $1 AND el.id = a.eleve_id
               JOIN ent_cdi_notice n ON n.etablissement_id = $1 AND n.id = t.notice_id
               LEFT JOIN ent_manuel_remise r ON r.etablissement_id = $1 AND r.titre_id = t.id AND r.eleve_id = a.eleve_id AND r.rendu_le IS NULL
               LEFT JOIN ent_exemplaire x ON x.etablissement_id = $1 AND x.id = r.exemplaire_id
              WHERE c.id = $2
              ORDER BY el.nom, el.prenom, a.eleve_id, n.titre"
        ))
        .bind(etab)
        .bind(classe)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let titres = titres_tx(&mut tx, etab).await?;
        let kits = sqlx::query(
            "SELECT k.eleve_id, n.titre, x.code_barres FROM ent_manuel_kit k
               JOIN ent_manuel_titre t ON t.etablissement_id = $1 AND t.id = k.titre_id
               JOIN ent_cdi_notice n ON n.etablissement_id = $1 AND n.id = t.notice_id
               JOIN ent_exemplaire x ON x.etablissement_id = $1 AND x.id = k.exemplaire_id
              WHERE k.etablissement_id = $1 ORDER BY n.titre",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut eleves: Vec<EleveManuelsDto> = Vec::new();
        let mut comptes: Vec<(Uuid, String, i64, i64)> = Vec::new();
        for l in &lignes {
            let eleve_id: Uuid = l.get(0);
            let titre_id: Uuid = l.get(2);
            let titre: String = l.get(3);
            let remise: Option<Uuid> = l.get(4);
            if eleves.last().is_none_or(|e| e.eleve_id != eleve_id) {
                let kit = kits
                    .iter()
                    .filter(|k| k.get::<Uuid, _>(0) == eleve_id)
                    .map(|k| ManuelCodeDto {
                        titre: k.get(1),
                        code_barres: k.get(2),
                    })
                    .collect();
                eleves.push(EleveManuelsDto {
                    eleve_id,
                    eleve: l.get(1),
                    a_remettre: Vec::new(),
                    kit,
                    remises: Vec::new(),
                });
            }
            let i = comptes
                .iter()
                .position(|c| c.0 == titre_id)
                .unwrap_or_else(|| {
                    comptes.push((titre_id, titre.clone(), 0, 0));
                    comptes.len() - 1
                });
            comptes[i].2 += 1;
            if let Some(e) = eleves.last_mut() {
                match remise {
                    Some(id) => {
                        comptes[i].3 += 1;
                        e.remises.push(RemiseManuelDto {
                            id,
                            titre,
                            code_barres: l.get(5),
                            etat_remise: l.get(6),
                        });
                    }
                    None => e.a_remettre.push(titre),
                }
            }
        }
        let besoins = comptes
            .into_iter()
            .map(|(id, titre, attendus, remis)| {
                let disponibles = titres
                    .iter()
                    .find(|t| t.id == id)
                    .map_or(0, |t| t.disponibles);
                BesoinManuelDto {
                    titre,
                    attendus,
                    remis,
                    disponibles,
                    manque: (attendus - remis - disponibles).max(0),
                }
            })
            .collect();
        Ok(ClasseDistributionDto { besoins, eleves })
    }

    /// CDI-186 et 188 : remise d'un exemplaire à un élève ; le titre se déduit de l'exemplaire et de la classe de l'élève.
    pub async fn cdi_manuel_remettre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        m: RemettreManuel,
    ) -> Result<String, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let x = sqlx::query("SELECT id, statut, etat, notice_id FROM ent_exemplaire WHERE etablissement_id = $1 AND code_barres = $2 FOR UPDATE")
            .bind(etab)
            .bind(m.code_barres.trim())
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let (exemplaire, statut, etat, notice): (Uuid, String, String, Option<Uuid>) =
            (x.get(0), x.get(1), x.get(2), x.get(3));
        let prepare_pour: Option<Uuid> = sqlx::query_scalar("SELECT eleve_id FROM ent_manuel_kit WHERE etablissement_id = $1 AND exemplaire_id = $2")
            .bind(etab)
            .bind(exemplaire)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let dans_son_kit =
            prepare_pour == Some(m.eleve_id) && statut == StatutExemplaire::ExcluPret.code();
        if statut != StatutExemplaire::Disponible.code() && !dans_son_kit {
            return Err(conflit("cet exemplaire n'est pas disponible"));
        }
        if etat == EtatExemplaire::HorsService.code() {
            return Err(conflit("cet exemplaire est hors service"));
        }
        let titre = sqlx::query(&format!(
            "SELECT t.id, n.titre FROM ent_manuel_titre t
               JOIN ent_cdi_notice n ON n.etablissement_id = $1 AND n.id = t.notice_id
               JOIN ent_classe c ON c.etablissement_id = $1
               JOIN ent_affectation a ON {CONCERNE}
              WHERE t.etablissement_id = $1 AND t.retire_le IS NULL AND t.notice_id = $2 AND a.eleve_id = $3 LIMIT 1"
        ))
        .bind(etab)
        .bind(notice)
        .bind(m.eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| conflit("cet élève n'est pas concerné par ce manuel"))?;
        let (titre_id, libelle): (Uuid, String) = (titre.get(0), titre.get(1));
        // Verrou sur l'élève : deux guichets ne lui remettent pas deux fois le même titre.
        sqlx::query(
            "SELECT 1 FROM ent_eleve WHERE etablissement_id = $1 AND id = $2 FOR NO KEY UPDATE",
        )
        .bind(etab)
        .bind(m.eleve_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_manuel_remise WHERE etablissement_id = $1 AND titre_id = $2 AND eleve_id = $3 AND rendu_le IS NULL)",
        )
        .bind(etab)
        .bind(titre_id)
        .bind(m.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if deja {
            return Err(conflit("cet élève a déjà ce manuel"));
        }
        // La ligne de kit de ce titre tombe ; un autre exemplaire préparé retourne en rayon.
        crate::cdi_manuels_suivi::oublier_kit_tx(
            &mut tx, etab, acteur, titre_id, m.eleve_id, exemplaire,
        )
        .await?;
        sqlx::query("INSERT INTO ent_manuel_remise (id, etablissement_id, titre_id, exemplaire_id, eleve_id, etat_remise, remis_par) VALUES ($1,$2,$3,$4,$5,$6,$7)")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(titre_id)
            .bind(exemplaire)
            .bind(m.eleve_id)
            .bind(&etat)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query("UPDATE ent_exemplaire SET statut = 'exclu_pret', version = version + 1, modifie_le = now(), modifie_par = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(exemplaire)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        journaliser_exemplaire(
            &mut tx,
            etab,
            exemplaire,
            "statut",
            Some(&statut),
            Some(StatutExemplaire::ExcluPret.code()),
            acteur,
            Some("remise de manuel"),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(libelle)
    }

    /// Retour d'un manuel (scan). Retour sain : l'élève est détaché ; dégradation significative : elle reste à traiter.
    /// Rend vrai quand une dégradation est proposée.
    pub async fn cdi_manuel_rendre_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        m: RendreManuel,
    ) -> Result<bool, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let etat = EtatExemplaire::parse(&m.etat).ok_or_else(|| conflit("état inconnu"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "SELECT r.id, r.exemplaire_id, r.etat_remise FROM ent_manuel_remise r
               JOIN ent_exemplaire x ON x.etablissement_id = $1 AND x.id = r.exemplaire_id
              WHERE r.etablissement_id = $1 AND x.code_barres = $2 AND r.rendu_le IS NULL FOR UPDATE OF r",
        )
        .bind(etab)
        .bind(m.code_barres.trim())
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(|| conflit("ce code n'est pas un manuel remis"))?;
        let (id, exemplaire, remis): (Uuid, Uuid, String) = (r.get(0), r.get(1), r.get(2));
        let degrade = EtatExemplaire::parse(&remis).is_some_and(|a| manuel_degrade(a, etat));
        sqlx::query(
            "UPDATE ent_manuel_remise SET rendu_le = now(), etat_retour = $3, suite = $4, eleve_id = CASE WHEN $4 IS NULL THEN NULL ELSE eleve_id END
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(etat.code())
        .bind(degrade.then_some("degrade"))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        liberer_tx(
            &mut tx,
            etab,
            acteur,
            exemplaire,
            StatutExemplaire::Disponible,
            Some(etat),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(degrade)
    }

    /// Manuel non rendu : l'exemplaire est déclaré perdu, le dossier reste à traiter.
    pub async fn cdi_manuel_non_rendu_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "UPDATE ent_manuel_remise SET rendu_le = now(), suite = 'non_rendu' WHERE etablissement_id = $1 AND id = $2 AND rendu_le IS NULL RETURNING exemplaire_id",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        liberer_tx(
            &mut tx,
            etab,
            acteur,
            r.get(0),
            StatutExemplaire::Perdu,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)
    }

    /// Dégradations et non-rendus à traiter, et manuels encore dehors que la page d'une classe ne montre plus : élève
    /// parti ou changé de niveau, titre retiré du programme.
    pub async fn cdi_manuels_suites_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<SuiteManuelDto>, EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query(&format!(
            "SELECT r.id, trim(concat_ws(' ', el.prenom, el.nom)), n.titre, x.code_barres, COALESCE(r.suite, 'a_rendre')
               FROM ent_manuel_remise r
               JOIN ent_manuel_titre tr ON tr.etablissement_id = $1 AND tr.id = r.titre_id
               JOIN ent_cdi_notice n ON n.etablissement_id = $1 AND n.id = tr.notice_id
               JOIN ent_exemplaire x ON x.etablissement_id = $1 AND x.id = r.exemplaire_id
               JOIN ent_eleve el ON el.etablissement_id = $1 AND el.id = r.eleve_id
              WHERE r.etablissement_id = $1
                AND ((r.suite IS NOT NULL AND r.classe_le IS NULL)
                  OR (r.rendu_le IS NULL AND NOT EXISTS (
                        SELECT 1 FROM ent_manuel_titre t JOIN ent_classe c ON c.etablissement_id = $1 JOIN ent_affectation a ON {CONCERNE}
                         WHERE t.etablissement_id = $1 AND t.id = r.titre_id AND t.retire_le IS NULL AND a.eleve_id = r.eleve_id)))
              ORDER BY el.nom, el.prenom, n.titre LIMIT 500"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.iter()
            .map(|r| SuiteManuelDto {
                id: r.get(0),
                eleve: r.get(1),
                titre: r.get(2),
                code_barres: r.get(3),
                suite: r.get(4),
            })
            .collect())
    }

    /// Dossier traité : l'élève est détaché (R-CDI2).
    pub async fn cdi_manuel_classer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, Action::CdiPreter)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_manuel_remise SET classe_le = now(), eleve_id = NULL WHERE etablissement_id = $1 AND id = $2 AND suite IS NOT NULL AND classe_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        tx.commit().await.map_err(db)?;
        if n == 0 {
            return Err(introuvable());
        }
        Ok(())
    }
}
