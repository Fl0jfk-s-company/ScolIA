//! Socle 22 (compétences), lot C2, seconde partie : éléments portés par une évaluation et positionnements saisis **dans la
//! grille de l'évaluation** (`22_COMPETENCES.md` §17.2 CMP-120, CMP-123 ; §18 R-C1, R-C5, R-C7). Migration 2454.
//!
//! - les éléments proposés sont ceux des versions **publiées** de la matière du cours (ou transversaux) ;
//! - un élève absent, à rattraper, dispensé ou qui n'a pas rendu ne se positionne pas (R-C5) ; s'il l'était déjà, son
//!   positionnement s'annule (déclencheur de 2454) ;
//! - vider une case annule le positionnement (jamais supprimé) ; la période arrêtée ne se modifie plus ;
//! - la famille lit un positionnement d'évaluation quand l'évaluation est publiée (ou le bulletin de la période) ;
//! - saisie : professeur du cours en saisie ; lecture : professeurs du cours et direction (§15.2).

use chrono::NaiveDate;
use ent_auth::Role;
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::competences_c2::{
    c2_echelle_de_l_element, c2_echelle_de_l_eleve, c2_evenement, c2_exiger_periode_ouverte, types,
};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Au-delà, l'écran avertit (S22-02) ; le maximum accepté est plus large.
pub const ELEMENTS_CONSEILLES: usize = 8;
pub const ELEMENTS_MAX: usize = 40;
const SAISIES_MAX: usize = 2000;

#[derive(Debug, Clone, Serialize)]
pub struct ElementGrille {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CaseCompetence {
    pub element_id: Uuid,
    /// Échelle de la case (celle de l'élément, à défaut celle de l'année du niveau de l'élève).
    pub echelle_code: String,
    pub statut: Option<String>,
    pub niveau_code: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneCompetences {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    /// Statut du résultat de l'évaluation qui interdit de positionner : `absent`, `a_rattraper`, `dispense` ou `non_rendu`.
    pub empeche: Option<String>,
    pub saisie_ouverte: bool,
    pub cases: Vec<CaseCompetence>,
}

#[derive(Debug, Clone, Serialize)]
pub struct GrilleCompetences {
    pub evaluation_id: Uuid,
    pub cours_id: Uuid,
    pub titre: String,
    pub date: NaiveDate,
    pub peut_saisir: bool,
    pub elements: Vec<ElementGrille>,
    /// Éléments que l'on peut ajouter (versions publiées de la matière et transversales).
    pub disponibles: Vec<ElementGrille>,
    pub eleves: Vec<LigneCompetences>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ChoisirElements {
    pub element_ids: Vec<Uuid>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaisieCase {
    pub eleve_id: Uuid,
    pub element_id: Uuid,
    /// `positionne`, `non_evalue`, `non_evaluable` ; absent : la case se vide.
    #[serde(default)]
    pub statut: Option<String>,
    #[serde(default)]
    pub niveau: Option<String>,
    #[serde(default)]
    pub motif: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct SaisirColonnes {
    pub saisies: Vec<SaisieCase>,
}

struct Evaluation {
    cours_id: Uuid,
    matiere_id: Option<Uuid>,
    titre: String,
    date: NaiveDate,
    etat: String,
}

async fn c2b_evaluation(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<Evaluation, EntDbError> {
    let r = sqlx::query(
        "SELECT e.cours_id, c.matiere_id, e.titre, e.date_eval, e.etat
           FROM eva_evaluation e JOIN ent_cours c ON c.etablissement_id = e.etablissement_id AND c.id = e.cours_id
          WHERE e.etablissement_id = $1 AND e.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)?;
    Ok(Evaluation {
        cours_id: r.get("cours_id"),
        matiere_id: r.get("matiere_id"),
        titre: r.get("titre"),
        date: r.get("date_eval"),
        etat: r.get("etat"),
    })
}

/// Éléments positionnables des versions publiées : ceux de la matière du cours et ceux d'aucune matière.
async fn c2b_disponibles(
    conn: &mut PgConnection,
    etab: Uuid,
    matiere_id: Option<Uuid>,
) -> Result<Vec<ElementGrille>, EntDbError> {
    let rows = sqlx::query(
        "SELECT e.id, e.code, e.libelle_officiel
           FROM cmp_element e
           JOIN cmp_referentiel_version v ON v.etablissement_id = e.etablissement_id AND v.id = e.version_id
           JOIN cmp_referentiel r ON r.etablissement_id = v.etablissement_id AND r.id = v.referentiel_id
          WHERE e.etablissement_id = $1 AND v.etat = 'publiee' AND e.retire_le IS NULL AND e.nature <> 'bloc'
            AND (r.matiere_id IS NULL OR r.matiere_id = $2)
          ORDER BY r.code, e.ordre, e.code, e.id LIMIT 1000",
    )
    .bind(etab)
    .bind(matiere_id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(rows
        .iter()
        .map(|r| ElementGrille {
            id: r.get("id"),
            code: r.get("code"),
            libelle: r.get("libelle_officiel"),
        })
        .collect())
}

async fn c2b_elements(
    conn: &mut PgConnection,
    etab: Uuid,
    evaluation_id: Uuid,
) -> Result<Vec<ElementGrille>, EntDbError> {
    let rows = sqlx::query(
        "SELECT e.id, e.code, e.libelle_officiel
           FROM eva_evaluation_element l JOIN cmp_element e ON e.etablissement_id = l.etablissement_id AND e.id = l.element_id
          WHERE l.etablissement_id = $1 AND l.evaluation_id = $2 ORDER BY l.ordre, e.code, e.id",
    )
    .bind(etab)
    .bind(evaluation_id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(rows
        .iter()
        .map(|r| ElementGrille {
            id: r.get("id"),
            code: r.get("code"),
            libelle: r.get("libelle_officiel"),
        })
        .collect())
}

impl PgEnt {
    /// (saisie, lecture) des compétences d'une évaluation : le professeur du cours, la direction en lecture (§15.2).
    async fn c2b_acces(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        evaluation_id: Uuid,
    ) -> Result<(bool, Evaluation), EntDbError> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ev = c2b_evaluation(&mut tx, etab, evaluation_id).await?;
        tx.commit().await.map_err(db)?;
        let acces = self
            .eva_v3_acces(etab, acteur, role, ev.cours_id, jour)
            .await?;
        let direction = matches!(Role::parse(role), Some(Role::Admin | Role::Direction));
        if !acces.prof_du_cours && !direction {
            return Err(EntDbError::Forbidden);
        }
        Ok((acces.saisie, ev))
    }

    /// Colonnes « compétences » d'une évaluation : éléments choisis, éléments proposables et cases des élèves concernés.
    pub async fn competences_grille_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        evaluation_id: Uuid,
    ) -> Result<GrilleCompetences, EntDbError> {
        let (saisie, ev) = self
            .c2b_acces(etab, acteur, role, jour, evaluation_id)
            .await?;
        let profil = self.profil_champs(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let elements = c2b_elements(&mut tx, etab, evaluation_id).await?;
        let disponibles = if saisie {
            c2b_disponibles(&mut tx, etab, ev.matiere_id).await?
        } else {
            Vec::new()
        };
        let publics: Vec<(Uuid, String, String, bool, Option<String>)> = sqlx::query_as(
            "SELECT el.id, el.nom, el.prenom, COALESCE(g.saisie_ouverte, false),
                    (SELECT r.statut FROM eva_resultat r WHERE r.etablissement_id = $1 AND r.evaluation_id = $2
                        AND r.eleve_id = el.id AND r.statut IN ('absent', 'a_rattraper', 'dispense', 'non_rendu') LIMIT 1)
               FROM eva_grille_eleves($1, $2) g JOIN ent_eleve el ON el.etablissement_id = $1 AND el.id = g.eleve_id
              ORDER BY lower(el.nom), lower(el.prenom), el.id",
        )
        .bind(etab)
        .bind(evaluation_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let saisis = sqlx::query(
            "SELECT p.eleve_id, p.element_id, p.statut, n.code AS niveau_code
               FROM cmp_positionnement p LEFT JOIN ref_cmp_echelle_niveau n ON n.id = p.niveau_id
              WHERE p.etablissement_id = $1 AND p.evaluation_id = $2 AND p.annule_le IS NULL",
        )
        .bind(etab)
        .bind(evaluation_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let saisis: std::collections::HashMap<(Uuid, Uuid), (String, Option<String>)> = saisis
            .iter()
            .map(|r| {
                (
                    (r.get("eleve_id"), r.get("element_id")),
                    (r.get("statut"), r.get("niveau_code")),
                )
            })
            .collect();
        // Une lecture pour les échelles propres aux éléments, une par élève pour celle de son année : pas une par case.
        let ids_elements: Vec<Uuid> = elements.iter().map(|e| e.id).collect();
        let propres: std::collections::HashMap<Uuid, String> =
            sqlx::query_as::<_, (Uuid, String)>("SELECT element_id, echelle_code FROM cmp_element_echelle WHERE etablissement_id = $1 AND element_id = ANY($2)")
                .bind(etab)
                .bind(&ids_elements)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?
                .into_iter()
                .collect();
        let echelle_commune = elements.iter().any(|e| !propres.contains_key(&e.id));
        let mut eleves = Vec::with_capacity(publics.len());
        for (id, nom, prenom, ouverte, empeche) in publics {
            let celle_de_l_annee = if echelle_commune {
                c2_echelle_de_l_eleve(&mut tx, etab, id, ev.date).await?
            } else {
                String::new()
            };
            let mut cases = Vec::with_capacity(elements.len());
            for e in &elements {
                let echelle_code = propres.get(&e.id).unwrap_or(&celle_de_l_annee).clone();
                let (statut, niveau_code) = match saisis.get(&(id, e.id)) {
                    Some((s, n)) => (Some(s.clone()), n.clone()),
                    None => (None, None),
                };
                cases.push(CaseCompetence {
                    element_id: e.id,
                    echelle_code,
                    statut,
                    niveau_code,
                });
            }
            eleves.push(LigneCompetences {
                eleve_id: id,
                nom,
                prenom,
                empeche,
                saisie_ouverte: ouverte,
                cases,
            });
        }
        tx.commit().await.map_err(db)?;
        let ids: Vec<Uuid> = eleves.iter().map(|e| e.eleve_id).collect();
        let caches = self.proteges_caches(etab, role, &profil, &ids).await?;
        eleves.retain(|e| !caches.contains(&e.eleve_id));
        Ok(GrilleCompetences {
            evaluation_id,
            cours_id: ev.cours_id,
            titre: ev.titre,
            date: ev.date,
            peut_saisir: saisie && ev.etat == "ouverte",
            elements,
            disponibles,
            eleves,
        })
    }

    /// Choisit les éléments que porte l'évaluation (CMP-120). Un élément déjà positionné ne se retire pas.
    pub async fn competences_grille_elements_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        evaluation_id: Uuid,
        cmd: ChoisirElements,
    ) -> Result<GrilleCompetences, EntDbError> {
        let (saisie, ev) = self
            .c2b_acces(etab, acteur, role, jour, evaluation_id)
            .await?;
        if !saisie {
            return Err(EntDbError::Forbidden);
        }
        if ev.etat != "ouverte" {
            return Err(refus(
                RefusMetier::Conflit,
                "cette évaluation n'est pas ouverte",
            ));
        }
        let mut ids = Vec::new();
        for id in cmd.element_ids {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        if ids.len() > ELEMENTS_MAX {
            return Err(refus(
                RefusMetier::Invalide,
                "trop d'éléments pour une évaluation (40 au plus)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Verrou : deux choix simultanés ne se mêlent pas.
        sqlx::query(
            "SELECT 1 FROM eva_evaluation WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(evaluation_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let actuels: Vec<Uuid> = c2b_elements(&mut tx, etab, evaluation_id)
            .await?
            .into_iter()
            .map(|e| e.id)
            .collect();
        let disponibles: Vec<Uuid> = c2b_disponibles(&mut tx, etab, ev.matiere_id)
            .await?
            .into_iter()
            .map(|e| e.id)
            .collect();
        if ids
            .iter()
            .any(|i| !actuels.contains(i) && !disponibles.contains(i))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "élément inconnu, retiré, non publié ou d'une autre matière",
            ));
        }
        let positionne: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM cmp_positionnement WHERE etablissement_id = $1 AND evaluation_id = $2
                AND annule_le IS NULL AND NOT (element_id = ANY($3)))",
        )
        .bind(etab)
        .bind(evaluation_id)
        .bind(&ids)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if positionne {
            return Err(refus(
                RefusMetier::Conflit,
                "des élèves sont positionnés sur un élément retiré : videz d'abord ses cases",
            ));
        }
        sqlx::query(
            "DELETE FROM eva_evaluation_element WHERE etablissement_id = $1 AND evaluation_id = $2",
        )
        .bind(etab)
        .bind(evaluation_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for (ordre, id) in ids.iter().enumerate() {
            sqlx::query("INSERT INTO eva_evaluation_element (etablissement_id, evaluation_id, element_id, ordre, ajoute_par) VALUES ($1, $2, $3, $4, $5)")
                .bind(etab)
                .bind(evaluation_id)
                .bind(id)
                .bind(ordre as i16)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        self.competences_grille_for_actor(etab, acteur, role, jour, evaluation_id)
            .await
    }

    /// Enregistre des cases (CMP-123) : tout ou rien. Vider une case annule son positionnement.
    pub async fn competences_grille_saisir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
        evaluation_id: Uuid,
        cmd: SaisirColonnes,
    ) -> Result<GrilleCompetences, EntDbError> {
        let (saisie, ev) = self
            .c2b_acces(etab, acteur, role, jour, evaluation_id)
            .await?;
        if !saisie {
            return Err(EntDbError::Forbidden);
        }
        if ev.etat != "ouverte" {
            return Err(refus(
                RefusMetier::Conflit,
                "cette évaluation n'est pas ouverte",
            ));
        }
        if cmd.saisies.len() > SAISIES_MAX {
            return Err(refus(RefusMetier::Invalide, "trop de cases en une fois"));
        }
        let profil = self.profil_champs(etab, acteur, role).await?;
        let ids: Vec<Uuid> = cmd.saisies.iter().map(|s| s.eleve_id).collect();
        let caches = self.proteges_caches(etab, role, &profil, &ids).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let elements: Vec<Uuid> = c2b_elements(&mut tx, etab, evaluation_id)
            .await?
            .into_iter()
            .map(|e| e.id)
            .collect();
        let publics: Vec<(Uuid,)> =
            sqlx::query_as("SELECT eleve_id FROM eva_grille_eleves($1, $2)")
                .bind(etab)
                .bind(evaluation_id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        let publics: std::collections::HashSet<Uuid> = publics.into_iter().map(|(i,)| i).collect();
        let mut verifies = std::collections::HashSet::new();
        // Ordre de verrouillage stable entre deux enregistrements simultanés.
        let mut saisies = cmd.saisies;
        saisies.sort_by_key(|s| (s.eleve_id, s.element_id));
        for s in &saisies {
            if !publics.contains(&s.eleve_id)
                || caches.contains(&s.eleve_id)
                || !elements.contains(&s.element_id)
            {
                return Err(refus(
                    RefusMetier::Invalide,
                    "élève ou élément hors de cette évaluation",
                ));
            }
            if verifies.insert(s.eleve_id) {
                c2_exiger_periode_ouverte(&mut tx, etab, s.eleve_id, s.eleve_id, ev.date).await?;
            }
            let vivant: Option<(Uuid, i32, String, Option<Uuid>, Option<String>)> = sqlx::query_as(
                "SELECT id, version, statut, niveau_id, motif_non_evaluable_code FROM cmp_positionnement
                  WHERE etablissement_id = $1 AND evaluation_id = $2 AND eleve_id = $3 AND element_id = $4 AND annule_le IS NULL FOR UPDATE",
            )
            .bind(etab)
            .bind(evaluation_id)
            .bind(s.eleve_id)
            .bind(s.element_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let Some(statut) = s.statut.as_deref() else {
                if let Some((id, ..)) = vivant {
                    sqlx::query("UPDATE cmp_positionnement SET annule_le = now(), annule_par = $3, motif_annulation_code = 'erreur_saisie', version = version + 1, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
                        .bind(etab)
                        .bind(id)
                        .bind(acteur)
                        .execute(&mut *tx)
                        .await
                        .map_err(db)?;
                    c2_evenement(
                        &mut tx,
                        etab,
                        types::POSITIONNEMENT_ANNULE,
                        id,
                        s.eleve_id,
                        acteur,
                    )
                    .await?;
                }
                continue;
            };
            if !["positionne", "non_evalue", "non_evaluable"].contains(&statut) {
                return Err(refus(
                    RefusMetier::Invalide,
                    "statut de positionnement inconnu",
                ));
            }
            if (statut == "positionne") != s.niveau.is_some() {
                return Err(refus(
                    RefusMetier::Invalide,
                    "un niveau si et seulement si l'élève est positionné",
                ));
            }
            match (statut, s.motif.as_deref()) {
                ("non_evaluable", Some(m))
                    if crate::competences_c2::MOTIFS_NON_EVALUABLE.contains(&m) => {}
                ("non_evaluable", _) => {
                    return Err(refus(
                        RefusMetier::Invalide,
                        "un « non évaluable » porte un motif interne codé",
                    ))
                }
                (_, Some(_)) => {
                    return Err(refus(
                        RefusMetier::Invalide,
                        "le motif ne s'applique qu'à un « non évaluable »",
                    ))
                }
                _ => {}
            }
            let empeche: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM eva_resultat WHERE etablissement_id = $1 AND evaluation_id = $2 AND eleve_id = $3 AND statut IN ('absent', 'a_rattraper', 'dispense', 'non_rendu'))",
            )
            .bind(etab)
            .bind(evaluation_id)
            .bind(s.eleve_id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if empeche {
                return Err(refus(RefusMetier::Conflit, "élève absent, dispensé ou sans copie à cette évaluation : il ne se positionne pas"));
            }
            let niveau_id = match s.niveau.as_deref() {
                None => None,
                Some(code) => {
                    let echelle =
                        c2_echelle_de_l_element(&mut tx, etab, s.element_id, s.eleve_id, ev.date)
                            .await?;
                    let n: Option<(Uuid,)> = sqlx::query_as(
                        "SELECT n.id FROM ref_cmp_echelle_niveau n JOIN ref_cmp_echelle e ON e.id = n.echelle_id WHERE e.code = $1 AND n.code = $2",
                    )
                    .bind(&echelle)
                    .bind(code.trim())
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
                    Some(
                        n.ok_or_else(|| {
                            refus(
                                RefusMetier::Invalide,
                                "niveau inconnu pour l'échelle de cet élève",
                            )
                        })?
                        .0,
                    )
                }
            };
            match vivant {
                Some((id, version, ancien, ancien_niveau, ancien_motif)) => {
                    if ancien == statut && ancien_niveau == niveau_id && ancien_motif == s.motif {
                        continue;
                    }
                    sqlx::query("UPDATE cmp_positionnement SET niveau_id = $3, statut = $4, version = $5, motif_non_evaluable_code = $6, auteur_user_id = $7, modifie_le = now() WHERE etablissement_id = $1 AND id = $2")
                        .bind(etab)
                        .bind(id)
                        .bind(niveau_id)
                        .bind(statut)
                        .bind(version + 1)
                        .bind(s.motif.as_deref())
                        .bind(acteur)
                        .execute(&mut *tx)
                        .await
                        .map_err(db)?;
                    c2_evenement(
                        &mut tx,
                        etab,
                        types::POSITIONNEMENT_MODIFIE,
                        id,
                        s.eleve_id,
                        acteur,
                    )
                    .await?;
                }
                None => {
                    let id = Uuid::new_v4();
                    sqlx::query(
                        "INSERT INTO cmp_positionnement (id, etablissement_id, eleve_id, element_id, date_positionnement, niveau_id, statut, source, auteur_user_id, motif_non_evaluable_code, evaluation_id)
                         VALUES ($1, $2, $3, $4, $5, $6, $7, 'evaluation', $8, $9, $10)",
                    )
                    .bind(id)
                    .bind(etab)
                    .bind(s.eleve_id)
                    .bind(s.element_id)
                    .bind(ev.date)
                    .bind(niveau_id)
                    .bind(statut)
                    .bind(acteur)
                    .bind(s.motif.as_deref())
                    .bind(evaluation_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db)?;
                    c2_evenement(
                        &mut tx,
                        etab,
                        types::POSITIONNEMENTS_SAISIS,
                        id,
                        s.eleve_id,
                        acteur,
                    )
                    .await?;
                }
            }
        }
        tx.commit().await.map_err(db)?;
        self.competences_grille_for_actor(etab, acteur, role, jour, evaluation_id)
            .await
    }
}
