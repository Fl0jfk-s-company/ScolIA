//! Socle 22, lot C8a (NOT-10, T-28) : **pré-contrôle avant le LSU**. Lecture seule : ce qui manquera à la saisie d'une
//! classe pour une période, chaque manque désignant l'écran qui le corrige. Le format officiel du LSU reste hors
//! périmètre (D-2) ; le bilan de fin de cycle (C4) n'existe pas encore et n'est donc pas contrôlé.

use chrono::NaiveDate;
use ent_auth::{Action, Role};
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::sante_s1::introuvable;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, Serialize)]
pub struct EleveSansIne {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ManqueMatiere {
    pub matiere_id: Uuid,
    pub matiere_libelle: String,
    /// Élèves de la classe sans synthèse pour la période ; vide en classe évaluée par les seules notes.
    pub syntheses_manquantes: i64,
    pub elements_travailles_absents: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct PreControle {
    pub effectif: i64,
    /// `notes`, `positionnements` ou `les_deux` : les synthèses ne sont attendues que hors « notes ».
    pub mode: String,
    pub sans_ine: Vec<EleveSansIne>,
    pub matieres: Vec<ManqueMatiere>,
    /// Projets de l'année déclarés sans aucun élève.
    pub projets_sans_eleves: Vec<String>,
    /// Le lecteur peut-il compléter lui-même (direction) ? Le secrétariat des exports voit les manques et les transmet.
    pub peut_completer: bool,
}

impl PgEnt {
    /// CMP-223 : le tableau de travail pour saisir le LSU à la main (une ligne par élève et par matière) : INE, synthèse
    /// validée, éléments travaillés. Ce n'est **pas** le format officiel d'import (spécification éditeur attendue, C8b).
    pub async fn competences_aide_lsu_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: Uuid,
        periode: Uuid,
    ) -> Result<String, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::ExportsOfficiels)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(Option<String>, String, String, String, String, Option<String>)> = sqlx::query_as(
            "SELECT e.ine, e.nom, e.prenom, m.libelle,
                    COALESCE((SELECT n.libelle FROM cmp_synthese s JOIN ref_cmp_echelle_niveau n ON n.id = s.niveau_id
                               WHERE s.etablissement_id = $1 AND s.eleve_id = e.id AND s.matiere_id = m.id
                                 AND s.periode_id = $3 AND s.statut = 'valide'), ''),
                    (SELECT t.texte FROM cmp_elements_travailles t WHERE t.etablissement_id = $1 AND t.classe_id = $2
                        AND t.matiere_id = m.id AND t.periode_id = $3)
               FROM ent_note_periode p
               JOIN ent_eleve e ON e.etablissement_id = p.etablissement_id AND e.status = 'actif'
                    AND EXISTS (SELECT 1 FROM ent_affectation f WHERE f.etablissement_id = $1 AND f.eleve_id = e.id
                                   AND f.classe_id = $2 AND f.date_debut <= p.date_fin AND (f.date_fin IS NULL OR f.date_fin >= p.date_debut))
               JOIN ent_matiere m ON m.etablissement_id = $1
                    AND EXISTS (SELECT 1 FROM ent_cours c WHERE c.etablissement_id = $1 AND c.classe_id = $2 AND c.matiere_id = m.id
                                  AND (c.ferme_le IS NULL OR c.ferme_le >= p.date_debut))
              WHERE p.etablissement_id = $1 AND p.id = $3
              ORDER BY e.nom, e.prenom, e.id, m.libelle",
        )
        .bind(etab)
        .bind(classe)
        .bind(periode)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Cellules protégées contre l'injection de formules dans un tableur.
        let cellule = |v: &str| {
            let v = v.replace(['\r', '\n'], " ");
            let v = if v.starts_with(['=', '+', '-', '@', '\t']) {
                format!("'{v}")
            } else {
                v
            };
            format!("\"{}\"", v.replace('"', "\"\""))
        };
        let mut csv = String::from("\u{feff}INE;Nom;Prénom;Matière;Synthèse;Éléments travaillés\n");
        for (ine, nom, prenom, matiere, synthese, elements) in lignes {
            let l = [
                ine.unwrap_or_default(),
                nom,
                prenom,
                matiere,
                synthese,
                elements.unwrap_or_default(),
            ];
            csv.push_str(&l.iter().map(|x| cellule(x)).collect::<Vec<_>>().join(";"));
            csv.push('\n');
        }
        Ok(csv)
    }

    /// CMP-147 : prévient les professeurs des cours de la classe dont des synthèses manquent (direction). Le message ne
    /// nomme aucun élève ; au plus un par jour et par classe. Rend le nombre de personnes prévenues.
    pub async fn competences_relancer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: Uuid,
        periode: Uuid,
    ) -> Result<u32, EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Admin | Role::Direction)) {
            return Err(EntDbError::Forbidden);
        }
        let manquantes: Vec<Uuid> = self
            .competences_pre_controle_for_actor(etab, acteur, role, classe, periode)
            .await?
            .matieres
            .into_iter()
            .filter(|m| m.syntheses_manquantes > 0)
            .map(|m| m.matiere_id)
            .collect();
        if manquantes.is_empty() {
            return Ok(0);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = crate::sante_s2c::jour_etab(&mut tx, etab).await?;
        let profs: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT x.u FROM ent_cours c
               JOIN ent_service_enseignement s ON s.etablissement_id = c.etablissement_id AND s.cours_id = c.id
                    AND s.etat IN ('ouvert', 'clos')
               CROSS JOIN LATERAL (
                    SELECT s.prof_user_id AS u
                    UNION
                    SELECT pe.user_id FROM ent_service_intervenant i
                      JOIN ent_agent ag ON ag.etablissement_id = i.etablissement_id AND ag.id = i.agent_id
                      JOIN ent_personne pe ON pe.etablissement_id = ag.etablissement_id AND pe.id = ag.personne_id
                     WHERE i.etablissement_id = c.etablissement_id AND i.service_id = s.id AND i.annule_le IS NULL) x
              WHERE c.etablissement_id = $1 AND c.classe_id = $2 AND c.matiere_id = ANY($3)
                AND x.u IS NOT NULL AND ent_prof_sur_cours($1, c.id, x.u, $4, true)",
        )
        .bind(etab)
        .bind(classe)
        .bind(&manquantes)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let (code, periode_libelle): (String, String) = sqlx::query_as(
            "SELECT cl.code, p.libelle FROM ent_classe cl, ent_note_periode p
              WHERE cl.etablissement_id = $1 AND cl.id = $2 AND p.etablissement_id = $1 AND p.id = $3",
        )
        .bind(etab)
        .bind(classe)
        .bind(periode)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let titre = format!("Synthèses de compétences à valider en {code}");
        let corps = format!(
            "Il manque des synthèses pour la période « {periode_libelle} » dans la classe {code}."
        );
        let avis = crate::notif_modules::Avis {
            etablissement_id: etab,
            kind: "competences.relance",
            titre: &titre,
            corps: &corps,
            eleve_id: None,
            objet_id: classe,
            cle: format!("competences.relance:{classe}:{periode}:{jour}"),
        };
        crate::notif_modules::notifier_comptes(&mut tx, &avis, &profs).await?;
        tx.commit().await.map_err(db)?;
        Ok(profs.len() as u32)
    }

    /// CMP-222 : état de préparation d'une classe pour une période de notes (direction et secrétariat des exports).
    pub async fn competences_pre_controle_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: Uuid,
        periode: Uuid,
    ) -> Result<PreControle, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::ExportsOfficiels)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = sqlx::query(
            "SELECT annee_id, niveau_id FROM ent_classe WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(classe)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let annee: Uuid = c.try_get("annee_id").map_err(db)?;
        let niveau: Option<Uuid> = c.try_get("niveau_id").map_err(db)?;
        let p = sqlx::query("SELECT date_debut, date_fin FROM ent_note_periode WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(periode)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        let debut: NaiveDate = p.try_get("date_debut").map_err(db)?;
        let fin: NaiveDate = p.try_get("date_fin").map_err(db)?;
        let mode: String = sqlx::query_scalar(
            "SELECT mode FROM cmp_parametre_annee WHERE etablissement_id = $1 AND annee_id = $2 AND niveau_id = $3",
        )
        .bind(etab)
        .bind(annee)
        .bind(niveau)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .unwrap_or_else(|| "notes".to_string());
        let eleves = sqlx::query(
            "SELECT e.id, e.nom, e.prenom, e.ine FROM ent_eleve e
              WHERE e.etablissement_id = $1 AND e.status = 'actif'
                AND EXISTS (SELECT 1 FROM ent_affectation f WHERE f.etablissement_id = e.etablissement_id AND f.eleve_id = e.id
                               AND f.classe_id = $2 AND f.date_debut <= $4 AND (f.date_fin IS NULL OR f.date_fin >= $3))
              ORDER BY e.nom, e.prenom, e.id",
        )
        .bind(etab)
        .bind(classe)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = eleves.iter().map(|r| r.get("id")).collect();
        let sans_ine = eleves
            .iter()
            .filter(|r| {
                r.get::<Option<String>, _>("ine")
                    .is_none_or(|i| i.trim().is_empty())
            })
            .map(|r| EleveSansIne {
                eleve_id: r.get("id"),
                nom: r.get("nom"),
                prenom: r.get("prenom"),
            })
            .collect();
        // Cours de la classe (les groupes inter-classes ne sont pas contrôlés ici).
        let matieres = sqlx::query(
            "SELECT m.id, m.libelle,
                    (SELECT count(*) FROM unnest($4::uuid[]) AS x(eleve)
                      WHERE NOT EXISTS (SELECT 1 FROM cmp_synthese s WHERE s.etablissement_id = $1 AND s.eleve_id = x.eleve
                                           AND s.matiere_id = m.id AND s.periode_id = $3)) AS manquantes,
                    NOT EXISTS (SELECT 1 FROM cmp_elements_travailles t WHERE t.etablissement_id = $1 AND t.classe_id = $2
                                   AND t.matiere_id = m.id AND t.periode_id = $3) AS sans_elements
               FROM ent_matiere m
              WHERE m.etablissement_id = $1
                AND EXISTS (SELECT 1 FROM ent_cours c WHERE c.etablissement_id = $1 AND c.classe_id = $2 AND c.matiere_id = m.id
                              AND (c.ferme_le IS NULL OR c.ferme_le >= $5))
              ORDER BY m.libelle, m.id",
        )
        .bind(etab)
        .bind(classe)
        .bind(periode)
        .bind(&ids)
        .bind(debut)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| ManqueMatiere {
            matiere_id: r.get("id"),
            matiere_libelle: r.get("libelle"),
            syntheses_manquantes: if mode == "notes" { 0 } else { r.get("manquantes") },
            elements_travailles_absents: r.get("sans_elements"),
        })
        .collect();
        let projets_sans_eleves: Vec<String> = sqlx::query_scalar(
            "SELECT p.intitule FROM cmp_projet p WHERE p.etablissement_id = $1 AND p.annee_id = $2
                AND NOT EXISTS (SELECT 1 FROM cmp_projet_eleve e WHERE e.etablissement_id = p.etablissement_id AND e.projet_id = p.id)
              ORDER BY p.intitule",
        )
        .bind(etab)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let peut_completer = matches!(Role::parse(role), Some(Role::Admin | Role::Direction));
        Ok(PreControle {
            effectif: ids.len() as i64,
            mode,
            sans_ine,
            matieres,
            projets_sans_eleves,
            peut_completer,
        })
    }
}
