//! Socle 31, lots AU8 et AU12 : contrôles de cohérence et vigilance précoce. Rien n'est calculé tant que l'établissement
//! n'a pas coché le contrôle, ou activé la vigilance. Les contrôles ne corrigent rien : ils montrent quoi corriger.

use std::collections::{HashMap, HashSet};

use chrono::{Duration, NaiveDate};
use ent_auth::Action;
use ent_types::regles::*;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::personnels::{conflit, db, ecriture, introuvable, invalide};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};

/// Élève présent à la date du jour (`$2`), commun aux contrôles d'élèves.
macro_rules! eleves {
    ($condition:literal) => {
        concat!(
            "SELECT e.id, e.prenom || ' ' || e.nom FROM ent_eleve e
              WHERE e.etablissement_id = $1 AND e.status = 'actif' AND e.fusionne_dans IS NULL
                AND (e.date_entree IS NULL OR e.date_entree <= $2) AND (e.date_sortie IS NULL OR e.date_sortie > $2) AND ",
            $condition
        )
    };
}

struct Controle {
    code: &'static str,
    titre: &'static str,
    /// Rend `(objet, libellé)` pour l'établissement `$1` au jour `$2`.
    requete: &'static str,
}

const CONTROLES: &[Controle] = &[
    Controle {
        code: "eleve_sans_classe",
        titre: "Élèves inscrits sans classe",
        requete: eleves!(
            "NOT EXISTS (SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id
                AND a.classe_id IS NOT NULL AND a.date_debut <= $2 AND (a.date_fin IS NULL OR a.date_fin >= $2))"
        ),
    },
    Controle {
        code: "eleve_sans_responsable",
        titre: "Élèves mineurs sans responsable joignable",
        requete: eleves!(
            "NOT ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, $2)
             AND NOT EXISTS (SELECT 1 FROM ent_eleve_lien_annonces_sollicitable l
                WHERE l.etablissement_id = e.etablissement_id AND l.eleve_id = e.id AND l.autorite_parentale)"
        ),
    },
    Controle {
        code: "eleve_sans_naissance",
        titre: "Élèves sans date de naissance",
        requete: eleves!("e.date_naissance IS NULL"),
    },
    Controle {
        code: "classe_sans_pp",
        titre: "Classes sans professeur principal",
        requete: "SELECT c.id, c.libelle FROM ent_classe c
                   WHERE c.etablissement_id = $1 AND c.archivee_le IS NULL
                     AND EXISTS (SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = c.etablissement_id AND a.classe_id = c.id
                                    AND a.date_debut <= $2 AND (a.date_fin IS NULL OR a.date_fin >= $2))
                     AND NOT EXISTS (SELECT 1 FROM ent_mission m
                                       JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'professeur_principal'
                                       JOIN ent_mission_perimetre p ON p.etablissement_id = m.etablissement_id AND p.mission_id = m.id
                                      WHERE m.etablissement_id = c.etablissement_id AND m.annule_le IS NULL AND p.nature = 'classe'
                                        AND p.cible_id = c.id AND m.du <= $2 AND (m.au IS NULL OR m.au >= $2))",
    },
    Controle {
        code: "eleve_sans_contact_parent",
        titre: "Élèves mineurs dont aucun responsable n'a d'e-mail ni de téléphone",
        requete: eleves!(
            "NOT ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, $2)
             AND EXISTS (SELECT 1 FROM ent_eleve_lien_annonces_sollicitable l
                WHERE l.etablissement_id = e.etablissement_id AND l.eleve_id = e.id AND l.autorite_parentale)
             AND NOT EXISTS (SELECT 1 FROM ent_eleve_lien_annonces_sollicitable l
                JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
                WHERE l.etablissement_id = e.etablissement_id AND l.eleve_id = e.id AND l.autorite_parentale
                  AND coalesce(nullif(btrim(p.email), ''), nullif(btrim(p.telephone), ''), nullif(btrim(p.telephone_2), '')) IS NOT NULL)"
        ),
    },
    Controle {
        code: "eleve_interne_sans_chambre",
        titre: "Internes sans chambre",
        requete: eleves!(
            "EXISTS (SELECT 1 FROM ent_internat_sejour s WHERE s.etablissement_id = e.etablissement_id AND s.eleve_id = e.id
                AND s.du <= $2 AND (s.au IS NULL OR s.au >= $2))
             AND NOT EXISTS (SELECT 1 FROM ent_internat_affectation a WHERE a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id
                AND a.debut <= $2 AND (a.fin IS NULL OR a.fin >= $2))"
        ),
    },
    Controle {
        code: "classe_sans_eleve",
        titre: "Classes de l'année sans élève",
        requete: "SELECT c.id, c.libelle FROM ent_classe c
                    JOIN ent_annee_scolaire y ON y.id = c.annee_id AND y.etablissement_id = c.etablissement_id AND y.courante
                   WHERE c.etablissement_id = $1 AND c.archivee_le IS NULL
                     AND NOT EXISTS (SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = c.etablissement_id AND a.classe_id = c.id
                                        AND (a.date_fin IS NULL OR a.date_fin >= $2))",
    },
    Controle {
        code: "sortie_sans_encadrant",
        titre: "Sorties des 14 prochains jours sans encadrant",
        requete: "SELECT s.id, s.titre FROM ent_sortie s
                   WHERE s.etablissement_id = $1 AND s.etat NOT IN ('refusee', 'annulee', 'rentree', 'close')
                     AND s.debut >= $2::date AND s.debut < $2::date + 15
                     AND NOT EXISTS (SELECT 1 FROM ent_sortie_encadrant n WHERE n.etablissement_id = s.etablissement_id
                                        AND n.sortie_id = s.id AND n.role IN ('responsable', 'encadrant'))",
    },
];

/// Fenêtre de la vigilance, et durée pendant laquelle « vu » retire un élève de la liste.
const JOURS_VIGILANCE: i64 = 28;

async fn objets(
    conn: &mut PgConnection,
    etab: Uuid,
    c: &Controle,
    jour: NaiveDate,
) -> Result<Vec<(Uuid, String)>, EntDbError> {
    sqlx::query_as(c.requete)
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)
}

/// Ouvre les anomalies nouvelles, referme celles dont la cause a disparu, rouvre les mises de côté échues.
async fn passer(
    conn: &mut PgConnection,
    etab: Uuid,
    c: &Controle,
    jour: NaiveDate,
) -> Result<usize, EntDbError> {
    let presents: HashSet<Uuid> = objets(conn, etab, c, jour)
        .await?
        .into_iter()
        .map(|o| o.0)
        .collect();
    let ids: Vec<Uuid> = presents.iter().copied().collect();
    sqlx::query("UPDATE ent_controle_anomalie SET close_le = now() WHERE etablissement_id = $1 AND controle_code = $2 AND close_le IS NULL AND NOT (objet_id = ANY($3))")
        .bind(etab)
        .bind(c.code)
        .bind(&ids)
        .execute(&mut *conn)
        .await
        .map_err(ecriture)?;
    sqlx::query("UPDATE ent_controle_anomalie SET ignoree_motif = NULL, reexamen_le = NULL WHERE etablissement_id = $1 AND controle_code = $2 AND close_le IS NULL AND reexamen_le <= $3")
        .bind(etab)
        .bind(c.code)
        .bind(jour)
        .execute(&mut *conn)
        .await
        .map_err(ecriture)?;
    let ouvertes: Vec<Uuid> = sqlx::query_scalar("SELECT objet_id FROM ent_controle_anomalie WHERE etablissement_id = $1 AND controle_code = $2 AND close_le IS NULL")
        .bind(etab)
        .bind(c.code)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
    let ouvertes: HashSet<Uuid> = ouvertes.into_iter().collect();
    let mut n = 0;
    for objet in presents.difference(&ouvertes) {
        sqlx::query("INSERT INTO ent_controle_anomalie (id, etablissement_id, controle_code, objet_id) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING")
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(c.code)
            .bind(objet)
            .execute(&mut *conn)
            .await
            .map_err(ecriture)?;
        n += 1;
    }
    Ok(n)
}

async fn actifs(conn: &mut PgConnection, etab: Uuid) -> Result<HashSet<String>, EntDbError> {
    let l: Vec<String> = sqlx::query_scalar(
        "SELECT controle_code FROM ent_controle_reglage WHERE etablissement_id = $1 AND actif",
    )
    .bind(etab)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter().collect())
}

fn pluriel(n: i64) -> &'static str {
    if n > 1 {
        "s"
    } else {
        ""
    }
}

/// Élèves qui réunissent au moins deux des trois indices sur quatre semaines, hors élèves déjà « vus ».
async fn vigilance(
    conn: &mut PgConnection,
    etab: Uuid,
    jour: NaiveDate,
    seuil_retards: i32,
    seuil_absences: i32,
) -> Result<Vec<VigilanceEleveDto>, EntDbError> {
    let l: Vec<(Uuid, String, i64, i64, i64)> = sqlx::query_as(
        "SELECT e.id, e.prenom || ' ' || e.nom,
                -- L'appel et les billets d'entrée (hors annulés et hors car) ; le même retard vu par les deux compte une fois.
                (SELECT coalesce(sum(m), 0)::bigint FROM (SELECT jour, max(n) AS m FROM (
                    SELECT r.jour, count(*) AS n FROM ent_retard r
                     WHERE r.etablissement_id = e.etablissement_id AND r.eleve_id = e.id AND r.jour BETWEEN $3 AND $2 GROUP BY r.jour
                    UNION ALL
                    SELECT b.jour, count(*) AS n FROM ent_asd_retard b
                     WHERE b.etablissement_id = e.etablissement_id AND b.eleve_id = e.id AND b.jour BETWEEN $3 AND $2
                       AND b.compte AND b.annule_le IS NULL GROUP BY b.jour) t GROUP BY jour) u),
                (SELECT count(*) FROM ent_absence a WHERE a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id
                    AND a.debut::date BETWEEN $3 AND $2 AND a.statut <> 'annulee_present'),
                (SELECT count(*) FROM ent_absence a WHERE a.etablissement_id = e.etablissement_id AND a.eleve_id = e.id
                    AND a.debut::date BETWEEN $3 AND $2 AND a.statut = 'refusee')
           FROM ent_eleve e
          WHERE e.etablissement_id = $1 AND e.status = 'actif' AND e.fusionne_dans IS NULL
            AND (e.date_entree IS NULL OR e.date_entree <= $2) AND (e.date_sortie IS NULL OR e.date_sortie > $2)
            AND NOT EXISTS (SELECT 1 FROM ent_vigilance_vu v WHERE v.etablissement_id = e.etablissement_id AND v.eleve_id = e.id AND v.jusqu_au >= $2)
          ORDER BY e.nom, e.prenom",
    )
    .bind(etab)
    .bind(jour)
    .bind(jour - Duration::days(JOURS_VIGILANCE - 1))
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .filter_map(|(eleve_id, nom, retards, absences, refusees)| {
            let mut faits = Vec::new();
            if retards >= i64::from(seuil_retards) {
                faits.push(format!("{retards} retard{}", pluriel(retards)));
            }
            if absences >= i64::from(seuil_absences) {
                faits.push(format!("{absences} absence{}", pluriel(absences)));
            }
            if refusees >= 2 {
                faits.push(format!(
                    "{refusees} absence{} au motif refusé",
                    pluriel(refusees)
                ));
            }
            (faits.len() >= 2).then_some(VigilanceEleveDto {
                eleve_id,
                nom,
                faits,
            })
        })
        .collect())
}

async fn reglage_vigilance(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<(bool, i32, i32), EntDbError> {
    let l: Option<(bool, i32, i32)> = sqlx::query_as("SELECT actif, seuil_retards, seuil_absences FROM ent_vigilance_reglage WHERE etablissement_id = $1")
        .bind(etab)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
    Ok(l.unwrap_or((false, 4, 3)))
}

impl PgEnt {
    pub async fn controles_page(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<PageControlesDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AutomatismesLire)
            .await?;
        let peut_regler_vigilance = self
            .a_action_etablissement(etab, actor, role, Action::AutomatismesValider)
            .await?;
        let peut_regler = self
            .a_action_etablissement(etab, actor, role, Action::AutomatismesRegler)
            .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let actifs = actifs(&mut tx, etab).await?;
        let mut controles = Vec::new();
        for c in CONTROLES {
            let actif = actifs.contains(c.code);
            let mut anomalies = Vec::new();
            if actif {
                let libelles: HashMap<Uuid, String> =
                    objets(&mut tx, etab, c, jour).await?.into_iter().collect();
                let l: Vec<(Uuid, Uuid, NaiveDate, Option<Uuid>, Option<NaiveDate>)> = sqlx::query_as(
                    "SELECT id, objet_id, ent_aujourdhui_etab(etablissement_id, ouverte_le), prise_par, reexamen_le FROM ent_controle_anomalie
                      WHERE etablissement_id = $1 AND controle_code = $2 AND close_le IS NULL ORDER BY reexamen_le NULLS FIRST, ouverte_le, id LIMIT 500",
                )
                .bind(etab)
                .bind(c.code)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
                // Une cause corrigée depuis le dernier passage ne s'affiche plus.
                anomalies = l
                    .into_iter()
                    .filter_map(|(id, objet, le, prise, reexamen)| {
                        libelles.get(&objet).map(|libelle| {
                            (
                                objet,
                                AnomalieDto {
                                    id,
                                    libelle: libelle.clone(),
                                    depuis: le,
                                    prise: prise.is_some(),
                                    ignoree_jusqu_au: reexamen,
                                },
                            )
                        })
                    })
                    .collect();
            }
            controles.push((c, actif, anomalies));
        }
        let (vigilance_active, seuil_retards, seuil_absences) =
            reglage_vigilance(&mut tx, etab).await?;
        let mut liste = if vigilance_active {
            vigilance(&mut tx, etab, jour, seuil_retards, seuil_absences).await?
        } else {
            Vec::new()
        };
        tx.commit().await.map_err(db)?;
        // Une fiche protégée reste invisible ici aussi pour qui n'y a pas accès.
        self.retirer_eleves_caches(etab, actor, role, &mut liste, |e| e.eleve_id)
            .await?;
        let mut rendus = Vec::new();
        for (c, actif, mut anomalies) in controles {
            if c.code.starts_with("eleve_") {
                self.retirer_eleves_caches(etab, actor, role, &mut anomalies, |a| a.0)
                    .await?;
            }
            let anomalies = anomalies.into_iter().map(|a| a.1).collect();
            rendus.push(ControleDto {
                code: c.code.into(),
                titre: c.titre.into(),
                actif,
                anomalies,
            });
        }
        Ok(PageControlesDto {
            controles: rendus,
            peut_regler,
            peut_regler_vigilance,
            vigilance_active,
            seuil_retards,
            seuil_absences,
            vigilance: liste,
        })
    }

    /// Coche ou décoche un contrôle. Coché, il passe tout de suite ; décoché, ses anomalies se referment.
    pub async fn controle_activer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        code: &str,
        actif: bool,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AutomatismesRegler)
            .await?;
        let c = CONTROLES
            .iter()
            .find(|c| c.code == code)
            .ok_or_else(introuvable)?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_controle_reglage (id, etablissement_id, controle_code, actif, regle_par) VALUES ($1,$2,$3,$4,$5)
             ON CONFLICT (etablissement_id, controle_code) DO UPDATE SET actif = EXCLUDED.actif, regle_par = EXCLUDED.regle_par, regle_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(c.code)
        .bind(actif)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if actif {
            passer(&mut tx, etab, c, jour).await?;
        } else {
            sqlx::query("UPDATE ent_controle_anomalie SET close_le = now() WHERE etablissement_id = $1 AND controle_code = $2 AND close_le IS NULL")
                .bind(etab)
                .bind(c.code)
                .execute(&mut *tx)
                .await
                .map_err(ecriture)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn anomalie_prendre(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AutomatismesLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_controle_anomalie SET prise_par = $3 WHERE etablissement_id = $1 AND id = $2 AND close_le IS NULL AND prise_par IS NULL")
            .bind(etab)
            .bind(id)
            .bind(actor)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?
            .rows_affected();
        if n == 0 {
            return Err(conflit("Déjà prise en charge, ou déjà corrigée."));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Met une anomalie de côté, au plus un an, avec un motif de la liste.
    pub async fn anomalie_ignorer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &IgnorerAnomalieBody,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AutomatismesRegler)
            .await?;
        if !["normal_ici", "en_cours", "autre"].contains(&b.motif.as_str())
            || !(1..=365).contains(&b.jours)
        {
            return Err(invalide("Motif de la liste et durée de 1 à 365 jours."));
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query("UPDATE ent_controle_anomalie SET ignoree_motif = $3, reexamen_le = $4 WHERE etablissement_id = $1 AND id = $2 AND close_le IS NULL")
            .bind(etab)
            .bind(id)
            .bind(&b.motif)
            .bind(jour + Duration::days(i64::from(b.jours)))
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?
            .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn vigilance_regler(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &ReglerVigilanceBody,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AutomatismesValider)
            .await?;
        if !(1..=100).contains(&b.seuil_retards) || !(1..=100).contains(&b.seuil_absences) {
            return Err(invalide("Seuils de 1 à 100."));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let deja = reglage_vigilance(&mut tx, etab).await?.0;
        if b.actif && !deja && !(b.analyse_impact_faite && b.familles_informees) {
            return Err(invalide("Confirmez l'analyse d'impact et l'information des familles avant d'activer la vigilance."));
        }
        sqlx::query(
            "INSERT INTO ent_vigilance_reglage (etablissement_id, actif, seuil_retards, seuil_absences, regle_par) VALUES ($1,$2,$3,$4,$5)
             ON CONFLICT (etablissement_id) DO UPDATE SET actif = EXCLUDED.actif, seuil_retards = EXCLUDED.seuil_retards,
                seuil_absences = EXCLUDED.seuil_absences, regle_par = EXCLUDED.regle_par, regle_le = now()",
        )
        .bind(etab)
        .bind(b.actif)
        .bind(b.seuil_retards)
        .bind(b.seuil_absences)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// « Vu avec l'élève » : sort de la liste pour quatre semaines.
    pub async fn vigilance_vu(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AutomatismesLire)
            .await?;
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "INSERT INTO ent_vigilance_vu (id, etablissement_id, eleve_id, vu_par, jusqu_au)
             SELECT $1, $2, id, $4, $5 FROM ent_eleve WHERE etablissement_id = $2 AND id = $3
             ON CONFLICT (etablissement_id, eleve_id) DO UPDATE SET vu_par = EXCLUDED.vu_par, jusqu_au = EXCLUDED.jusqu_au, vu_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(actor)
        .bind(jour + Duration::days(JOURS_VIGILANCE))
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Passage des contrôles cochés, pour tous les établissements.
    pub async fn controles_passer_partout(&self) -> Result<usize, EntDbError> {
        let etabs = etablissements_systeme(
            self.pool(),
            ContexteSysteme::JobPlanifie("controles_passage"),
        )
        .await?;
        let mut n = 0;
        for etab in etabs {
            let r: Result<usize, EntDbError> = async {
                let jour = self.aujourdhui_etablissement(etab).await?;
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                let actifs = actifs(&mut tx, etab).await?;
                let mut k = 0;
                for c in CONTROLES.iter().filter(|c| actifs.contains(c.code)) {
                    k += passer(&mut tx, etab, c, jour).await?;
                }
                tx.commit().await.map_err(db)?;
                Ok(k)
            }
            .await;
            match r {
                Ok(k) => n += k,
                Err(e) => tracing::warn!(error = %e, "contrôles : passage non fait"),
            }
        }
        Ok(n)
    }
}
