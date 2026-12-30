//! Socle 37 orientation, lot OR10 : tableaux de pilotage et fil de parcours (`37_ORIENTATION.md` §14 ; ORI-350 à 352). **Aucune migration** :
//! lecture seule des tables des lots OR2 à OR9.
//!
//! - **Tableau du professeur principal** (ORI-351) : par élève de ses classes (tout l'établissement pour un gestionnaire) : rencontre
//!   obligatoire, activités manquées, carnet partagé récent (jamais le carnet privé), vœux et saisie Affelnet, admission, fiche Avenir, sans
//!   solution, réorientation en cours ; indicateur « à relancer ».
//! - **Tableau de la direction** (ORI-350) : par niveau, l'avancement de l'année (demi-journées, rencontres, saisies Affelnet, fiches Avenir,
//!   avis du chef à donner, sans-solution). Agrégats d'action : aucun détail par élève.
//! - **Fil de parcours** (ORI-352) : chronologie de l'élève toutes années confondues, **titres neutres** ; ce que voit chacun dépend de son lien
//!   (élève : tout le sien ; famille d'un mineur : ce qui est partagé avec elle ; équipe : ce qui est partagé avec l'équipe). La fiche Avenir n'y
//!   figure pas (communicable seulement à la date nationale, R-OR18).
//!   Hors lot (D-069) : vœux et décisions du socle 23, stages (39), résultats d'examen (38), calendrier personnel (ORI-353).

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::orientation_or2::annee_ou_courante;
use crate::orientation_or7::Lecteur;
use crate::orientation_or8::EST_PP_DE;
use crate::ref_commun::db;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

#[derive(Debug, Clone, Serialize)]
pub struct LigneTableau {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub rencontre: Option<String>,
    pub activites_manquees: i64,
    pub carnet_recent: i64,
    pub voeux_affelnet: i64,
    pub affelnet_saisi: bool,
    pub admission: Option<String>,
    pub fiche_avenir: Option<String>,
    pub sans_solution: bool,
    pub reorientation_en_cours: bool,
    /// Rencontre attendue ou proposée, saisie Affelnet à faire, ou suivi sans solution ouvert.
    pub a_relancer: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneNiveau {
    pub niveau_id: Uuid,
    pub libelle: String,
    pub eleves: i64,
    pub demi_journees_prevues: Option<i16>,
    pub demi_journees_tenues: i64,
    pub rencontres_attendues: i64,
    pub rencontres_faites: i64,
    pub affelnet_saisis: i64,
    pub fiches_validees: i64,
    pub fiches_reportees: i64,
    pub avis_a_donner: i64,
    pub sans_solution_ouverts: i64,
}

#[derive(Debug, Clone, Serialize)]
pub struct EvenementFil {
    pub quand: DateTime<Utc>,
    pub nature: String,
    pub titre: String,
    pub detail: Option<String>,
}

impl PgEnt {
    /// Le tableau du professeur principal (ses élèves) ou d'un gestionnaire (tous) ; `a_relancer` ne garde que les élèves à relancer.
    pub async fn orientation_tableau_pp_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        a_relancer: bool,
    ) -> Result<Vec<LigneTableau>, EntDbError> {
        let gestion = self.ori_gestion(etab, acteur, role).await.is_ok();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if !gestion {
            let pp: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_mission m JOIN ent_mission_type t ON t.id = m.type_id AND t.code = 'professeur_principal' WHERE m.etablissement_id = $1 AND m.agent_id = $2 AND m.annule_le IS NULL)")
                .bind(etab).bind(acteur).fetch_one(&mut *tx).await.map_err(db)?;
            if !pp {
                return Err(EntDbError::Forbidden);
            }
        }
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        type Brut = (
            Uuid,
            String,
            String,
            Option<String>,
            i64,
            i64,
            i64,
            bool,
            Option<String>,
            Option<String>,
            bool,
            bool,
        );
        let l: Vec<Brut> = sqlx::query_as(&format!(
            "SELECT e.id, e.nom, e.prenom,
                    (SELECT r.etat FROM ent_ori_rencontre r JOIN ent_ori_rencontre_campagne c ON c.etablissement_id = r.etablissement_id AND c.id = r.campagne_id AND c.annee_id = $3
                      WHERE r.etablissement_id = $1 AND r.eleve_id = e.id ORDER BY r.cree_le DESC LIMIT 1),
                    (SELECT count(*) FROM ent_ori_participation p JOIN ent_ori_activite ac ON ac.etablissement_id = p.etablissement_id AND ac.id = p.activite_id AND ac.annee_id = $3 AND ac.etat = 'tenue'
                      WHERE p.etablissement_id = $1 AND p.eleve_id = e.id AND p.retire_le IS NULL AND p.presence = 'absent'),
                    (SELECT count(*) FROM ent_ori_carnet_entree ce WHERE ce.etablissement_id = $1 AND ce.eleve_id = e.id AND ce.supprime_le IS NULL
                        AND ce.visibilite IN ('partagee_equipe', 'partagee_famille') AND ce.cree_le > now() - interval '30 days'),
                    (SELECT count(*) FROM ent_ori_aff_voeu v JOIN ent_ori_aff_campagne ca ON ca.etablissement_id = v.etablissement_id AND ca.id = v.campagne_id AND ca.annee_id = $3
                      WHERE v.etablissement_id = $1 AND v.eleve_id = e.id AND v.retire_le IS NULL),
                    EXISTS (SELECT 1 FROM ent_ori_aff_suivi s JOIN ent_ori_aff_campagne ca ON ca.etablissement_id = s.etablissement_id AND ca.id = s.campagne_id AND ca.annee_id = $3
                             WHERE s.etablissement_id = $1 AND s.eleve_id = e.id AND s.saisi_le IS NOT NULL),
                    (SELECT ad.etat FROM ent_ori_admission ad WHERE ad.etablissement_id = $1 AND ad.eleve_id = e.id AND ad.annee_id = $3),
                    (SELECT f.etat FROM ent_ori_fiche_avenir f WHERE f.etablissement_id = $1 AND f.eleve_id = e.id AND f.annee_id = $3 ORDER BY f.version DESC LIMIT 1),
                    EXISTS (SELECT 1 FROM ent_ori_suivi su WHERE su.etablissement_id = $1 AND su.eleve_id = e.id AND su.annee_id = $3 AND su.etat = 'ouvert'),
                    EXISTS (SELECT 1 FROM ent_ori_reorientation ro WHERE ro.etablissement_id = $1 AND ro.eleve_id = e.id AND ro.annee_id = $3 AND ro.etat IN ('demandee', 'instruite'))
               FROM ent_eleve e
              WHERE e.etablissement_id = $1 AND e.status = 'actif' AND ($4 OR {EST_PP_DE})
                AND EXISTS (SELECT 1 FROM ent_affectation af WHERE af.etablissement_id = e.etablissement_id AND af.eleve_id = e.id
                              AND af.date_debut <= ent_aujourdhui_etab($1) AND (af.date_fin IS NULL OR af.date_fin >= ent_aujourdhui_etab($1)))
              ORDER BY e.nom, e.prenom, e.id LIMIT 2000"))
            .bind(etab).bind(acteur).bind(annee).bind(gestion).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    eleve_id,
                    nom,
                    prenom,
                    rencontre,
                    activites_manquees,
                    carnet_recent,
                    voeux_affelnet,
                    affelnet_saisi,
                    admission,
                    fiche_avenir,
                    sans_solution,
                    reorientation_en_cours,
                )| {
                    let relancer = matches!(rencontre.as_deref(), Some("attendue" | "proposee"))
                        || (voeux_affelnet > 0 && !affelnet_saisi)
                        || sans_solution;
                    LigneTableau {
                        eleve_id,
                        nom,
                        prenom,
                        rencontre,
                        activites_manquees,
                        carnet_recent,
                        voeux_affelnet,
                        affelnet_saisi,
                        admission,
                        fiche_avenir,
                        sans_solution,
                        reorientation_en_cours,
                        a_relancer: relancer,
                    }
                },
            )
            .filter(|t| !a_relancer || t.a_relancer)
            .collect())
    }

    /// Le tableau de bord de la direction, par niveau, pour l'année courante.
    pub async fn orientation_tableau_direction_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<LigneNiveau>, EntDbError> {
        self.ori_parametrage(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee = annee_ou_courante(&mut tx, etab, None).await?;
        type Brut = (
            Uuid,
            String,
            i64,
            Option<i16>,
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
            i64,
        );
        let l: Vec<Brut> = sqlx::query_as(
            "WITH el AS (
                SELECT DISTINCT c.niveau_id, a.eleve_id FROM ent_affectation a JOIN ent_classe c ON c.etablissement_id = a.etablissement_id AND c.id = a.classe_id
                 WHERE a.etablissement_id = $1 AND a.date_debut <= ent_aujourdhui_etab($1) AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1)))
             SELECT n.id, n.libelle,
                    (SELECT count(*) FROM el WHERE el.niveau_id = n.id),
                    (SELECT p.demi_journees_prevues FROM ent_ori_plan_niveau p WHERE p.etablissement_id = $1 AND p.annee_id = $2 AND p.niveau_id = n.id),
                    (SELECT count(DISTINCT ac.id) FROM ent_ori_activite ac JOIN ent_ori_activite_public ap ON ap.etablissement_id = ac.etablissement_id AND ap.activite_id = ac.id AND ap.niveau_id = n.id
                      WHERE ac.etablissement_id = $1 AND ac.annee_id = $2 AND ac.etat = 'tenue' AND ac.compte_demi_journee),
                    (SELECT count(*) FROM ent_ori_rencontre r JOIN ent_ori_rencontre_campagne c ON c.etablissement_id = r.etablissement_id AND c.id = r.campagne_id AND c.annee_id = $2 AND c.niveau_id = n.id WHERE r.etablissement_id = $1),
                    (SELECT count(*) FROM ent_ori_rencontre r JOIN ent_ori_rencontre_campagne c ON c.etablissement_id = r.etablissement_id AND c.id = r.campagne_id AND c.annee_id = $2 AND c.niveau_id = n.id WHERE r.etablissement_id = $1 AND r.etat = 'faite'),
                    (SELECT count(*) FROM ent_ori_aff_suivi s JOIN ent_ori_aff_campagne ca ON ca.etablissement_id = s.etablissement_id AND ca.id = s.campagne_id AND ca.annee_id = $2
                      JOIN el ON el.eleve_id = s.eleve_id AND el.niveau_id = n.id WHERE s.etablissement_id = $1 AND s.saisi_le IS NOT NULL),
                    (SELECT count(*) FROM ent_ori_fiche_avenir f JOIN el ON el.eleve_id = f.eleve_id AND el.niveau_id = n.id WHERE f.etablissement_id = $1 AND f.annee_id = $2 AND f.etat IN ('validee', 'reportee', 'figee')),
                    (SELECT count(*) FROM ent_ori_fiche_avenir f JOIN el ON el.eleve_id = f.eleve_id AND el.niveau_id = n.id WHERE f.etablissement_id = $1 AND f.annee_id = $2 AND f.etat IN ('reportee', 'figee')),
                    (SELECT count(*) FROM ent_ori_avis_chef av JOIN el ON el.eleve_id = av.eleve_id AND el.niveau_id = n.id WHERE av.etablissement_id = $1 AND av.annee_id = $2 AND av.etat = 'brouillon'),
                    (SELECT count(*) FROM ent_ori_suivi su JOIN el ON el.eleve_id = su.eleve_id AND el.niveau_id = n.id WHERE su.etablissement_id = $1 AND su.annee_id = $2 AND su.etat = 'ouvert')
               FROM ent_niveau n WHERE n.etablissement_id = $1 ORDER BY n.libelle, n.id LIMIT 100")
            .bind(etab).bind(annee).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(
                |(
                    niveau_id,
                    libelle,
                    eleves,
                    demi_journees_prevues,
                    demi_journees_tenues,
                    rencontres_attendues,
                    rencontres_faites,
                    affelnet_saisis,
                    fiches_validees,
                    fiches_reportees,
                    avis_a_donner,
                    sans_solution_ouverts,
                )| LigneNiveau {
                    niveau_id,
                    libelle,
                    eleves,
                    demi_journees_prevues,
                    demi_journees_tenues,
                    rencontres_attendues,
                    rencontres_faites,
                    affelnet_saisis,
                    fiches_validees,
                    fiches_reportees,
                    avis_a_donner,
                    sans_solution_ouverts,
                },
            )
            .collect())
    }

    /// Le fil de parcours d'un élève (ORI-352) : lui-même, l'équipe habilitée ou la famille d'un mineur ; plus récent d'abord, 300 événements au plus.
    pub async fn orientation_fil_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Option<Uuid>,
    ) -> Result<Vec<EvenementFil>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (cible, lecteur) = self
            .psup_lecteur(&mut tx, etab, acteur, role, eleve)
            .await?;
        let l: Vec<(DateTime<Utc>, String, String, Option<String>)> = sqlx::query_as(
            "SELECT quand, nature, titre, detail FROM (
                SELECT a.debut AS quand, 'activite' AS nature, a.titre AS titre, p.presence AS detail
                  FROM ent_ori_participation p JOIN ent_ori_activite a ON a.etablissement_id = p.etablissement_id AND a.id = p.activite_id AND a.etat IN ('publiee', 'tenue')
                 WHERE p.etablissement_id = $1 AND p.eleve_id = $2 AND p.retire_le IS NULL AND p.inscription <> 'attente'
                UNION ALL
                SELECT en.tenu_le, 'entretien', 'Entretien d''orientation', NULL FROM ent_ori_entretien en
                 WHERE en.etablissement_id = $1 AND en.eleve_id = $2 AND en.etat = 'tenu' AND en.tenu_le IS NOT NULL
                UNION ALL
                SELECT s.du::timestamptz, 'stage', 'Stage' || COALESCE(' chez ' || o.raison_sociale, ''), s.etat FROM ent_stage s
                  LEFT JOIN ent_entreprise o ON o.etablissement_id = s.etablissement_id AND o.id = s.entreprise_id
                 WHERE s.etablissement_id = $1 AND s.eleve_id = $2 AND s.du IS NOT NULL AND s.du <= ent_aujourdhui_etab($1, now())
                   AND NOT EXISTS (SELECT 1 FROM ent_stage_mise_a_l_abri ab WHERE ab.etablissement_id = s.etablissement_id AND ab.stage_id = s.id AND ab.levee_le IS NULL)
                   AND s.source <> 'reprise_rust_082' AND s.etat IN ('signe', 'en_cours', 'interrompu', 'termine', 'evalue', 'clos')
                UNION ALL
                SELECT r.faite_le::timestamptz, 'rencontre', 'Rencontre d''orientation', NULL FROM ent_ori_rencontre r
                 WHERE r.etablissement_id = $1 AND r.eleve_id = $2 AND r.etat = 'faite' AND r.faite_le IS NOT NULL
                UNION ALL
                SELECT ce.cree_le, 'carnet', ce.titre, ce.nature FROM ent_ori_carnet_entree ce
                 WHERE ce.etablissement_id = $1 AND ce.eleve_id = $2 AND ce.supprime_le IS NULL
                   AND ($3 OR ($4 AND ce.visibilite IN ('partagee_equipe', 'partagee_famille')) OR ($5 AND ce.visibilite = 'partagee_famille'))
                UNION ALL
                SELECT rs.cree_le, 'affectation', 'Résultat d''affectation', rs.issue FROM ent_ori_aff_resultat rs
                 WHERE rs.etablissement_id = $1 AND rs.eleve_id = $2 AND rs.retire_le IS NULL AND (rs.confirme_le IS NOT NULL OR rs.declare_par = 'secretariat')
                   -- L'élève et la famille ne voient le résultat du secrétariat qu'à la date nationale (R-OR16).
                   AND ($4 OR rs.declare_par = 'famille' OR EXISTS (SELECT 1 FROM ent_ori_aff_campagne ca
                         JOIN ent_ori_calendrier_date d ON d.etablissement_id = ca.etablissement_id AND d.annee_id = ca.annee_id AND d.nature = 'affelnet_resultats' AND d.retire_le IS NULL
                        WHERE ca.etablissement_id = rs.etablissement_id AND ca.id = rs.campagne_id AND d.le <= ent_aujourdhui_etab($1)))
                UNION ALL
                SELECT fp.tenu_le::timestamptz, 'psychologue', 'Entretien avec la psychologue', NULL FROM ent_ori_fait_psy fp
                 WHERE fp.etablissement_id = $1 AND fp.eleve_id = $2 AND fp.retire_le IS NULL AND ($3 OR $4 OR ($5 AND fp.avec_famille))
                UNION ALL
                SELECT ad.modifie_le, 'admission', 'Admission Parcoursup', ad.etat FROM ent_ori_admission ad
                 WHERE ad.etablissement_id = $1 AND ad.eleve_id = $2 AND ad.etat IS NOT NULL
                UNION ALL
                SELECT ro.cree_le, 'reorientation', 'Demande de réorientation', ro.etat FROM ent_ori_reorientation ro
                 WHERE ro.etablissement_id = $1 AND ro.eleve_id = $2
                UNION ALL
                SELECT d.le::timestamptz, 'devenir', 'Devenir', d.situation FROM ent_ori_devenir d
                 WHERE d.etablissement_id = $1 AND d.eleve_id = $2 AND d.efface_le IS NULL
             ) x ORDER BY quand DESC, nature, titre LIMIT 300")
            .bind(etab).bind(cible).bind(lecteur == Lecteur::Eleve).bind(lecteur == Lecteur::Equipe).bind(lecteur == Lecteur::Famille).fetch_all(&mut *tx).await.map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.into_iter()
            .map(|(quand, nature, titre, detail)| EvenementFil {
                quand,
                nature,
                titre,
                detail,
            })
            .collect())
    }
}
