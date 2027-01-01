//! Socle 22 (compétences), lot C3a : synthèses de période (`22_COMPETENCES.md` §7.3, §8.1 ; CMP-140 à CMP-142, CMP-148 ;
//! R-C1, R-C5). Migration 2446.
//!
//! - La **proposition** est calculée par une règle déterministe et expliquée (« 4 éléments, 9 positionnements ; derniers
//!   niveaux : … ; médiane : … »). Ce n'est pas un système d'IA ; elle n'est **jamais enregistrée** par défaut : le niveau
//!   reste vide tant que le professeur ne l'a pas validé ou choisi (R-C9 par analogie).
//! - Méthodes : « le plus récent prévaut » (défaut) ou « le meilleur atteint », puis médiane des équivalences de maîtrise,
//!   arrondie **vers le niveau le plus récent** en cas d'égalité. Pas de moyenne, pas de pondération (D-023). **Moins de deux
//!   éléments positionnés : pas de proposition.**
//! - Seuls comptent les positionnements « positionné » non annulés ; « absent », « non évalué » n'entrent pas (R-C5).
//! - Une synthèse validée ne s'écrase pas : chaque changement conserve l'ancienne valeur (déclencheur, R-C1).
//! - Une période fermée ne se modifie plus par cette voie.
//!
//! Droit : `competences.evaluer` sur l'élève (le droit dédié `syntheses_valider` viendra avec le catalogue de la suite).

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::{Action, Role};
use ent_events::{AggregateKind, MetierEventDraft};
use serde::{Deserialize, Serialize};
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::outbox::Publier;
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub mod types {
    pub const SYNTHESE_VALIDEE: &str = "competences.syntheses_validees";
}

/// Un positionnement retenu pour le calcul : élément, date, équivalent de maîtrise (1 à 4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointCalcul {
    pub element: Uuid,
    pub date: NaiveDate,
    pub equivalent: i16,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Proposition {
    /// Rang proposé (1 à 4), vide si « pas assez d'éléments ».
    pub rang: Option<i16>,
    pub niveau_code: Option<String>,
    pub nb_elements: usize,
    pub nb_positionnements: usize,
    pub methode: String,
    /// Phrase d'explication affichée au professeur.
    pub explication: String,
}

pub const SEUIL_ELEMENTS: usize = 2;

fn nom_niveau(rang: i16) -> &'static str {
    match rang {
        1 => "insuffisante",
        2 => "fragile",
        3 => "satisfaisante",
        _ => "très bonne",
    }
}

/// Règle déterministe de la synthèse (§7.3). `methode` : `plus_recent` ou `meilleur`. L'ordre des saisies est sans effet.
pub fn proposer(points: &[PointCalcul], methode: &str, seuil: usize) -> Proposition {
    use std::collections::BTreeMap;
    let mut par_element: BTreeMap<Uuid, Vec<PointCalcul>> = BTreeMap::new();
    for p in points {
        par_element.entry(p.element).or_default().push(*p);
    }
    let nb_positionnements = points.len();
    let nb_elements = par_element.len();
    let mut retenus: Vec<(NaiveDate, i16)> = Vec::new();
    for liste in par_element.values() {
        let r = if methode == "meilleur" {
            // Le plus haut atteint ; à égalité, la date la plus récente.
            liste.iter().max_by_key(|p| (p.equivalent, p.date))
        } else {
            // Le plus récent ; à égalité de date, le niveau le plus haut (ordre des saisies sans effet).
            liste.iter().max_by_key(|p| (p.date, p.equivalent))
        };
        if let Some(p) = r {
            retenus.push((p.date, p.equivalent));
        }
    }
    let methode_s = if methode == "meilleur" { "meilleur" } else { "plus_recent" }.to_string();
    if nb_elements < seuil {
        return Proposition {
            rang: None,
            niveau_code: None,
            nb_elements,
            nb_positionnements,
            methode: methode_s,
            explication: format!("Pas assez d'éléments positionnés ({nb_elements} sur {seuil} au moins) : positionnez directement ou laissez « non évalué »."),
        };
    }
    // Médiane des équivalences ; en cas d'égalité entre deux rangs, celui de l'élément positionné le plus récemment.
    let mut tries: Vec<i16> = retenus.iter().map(|r| r.1).collect();
    tries.sort_unstable();
    let n = tries.len();
    let rang = if n % 2 == 1 {
        tries[n / 2]
    } else {
        let (bas, haut) = (tries[n / 2 - 1], tries[n / 2]);
        if bas == haut {
            bas
        } else {
            let plus_recent = retenus.iter().max_by_key(|r| (r.0, r.1)).map(|r| r.1).unwrap_or(haut);
            if (plus_recent - bas).abs() <= (haut - plus_recent).abs() { bas } else { haut }
        }
    };
    let derniers: Vec<&str> = tries.iter().map(|r| nom_niveau(*r)).collect();
    Proposition {
        rang: Some(rang),
        niveau_code: Some(match rang { 1 => "insuffisante", 2 => "fragile", 3 => "satisfaisante", _ => "tres_bonne" }.into()),
        nb_elements,
        nb_positionnements,
        methode: methode_s,
        explication: format!(
            "{nb_elements} éléments, {nb_positionnements} positionnements ; niveaux retenus : {} ; médiane : {}",
            derniers.join(", "),
            nom_niveau(rang)
        ),
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct ValiderSynthese {
    pub eleve_id: Uuid,
    pub matiere_id: Uuid,
    pub periode_id: Uuid,
    /// `valide` (avec niveau), `non_evalue` ou `non_evalue_prof_absent` (sans niveau).
    pub statut: String,
    pub niveau: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SyntheseVue {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub matiere_id: Uuid,
    pub periode_id: Uuid,
    pub statut: String,
    pub niveau_code: Option<String>,
    pub proposition_rang: Option<i16>,
    /// Vrai si le niveau retenu diffère de la proposition (contrôle de cohérence, non bloquant).
    pub different_de_la_proposition: bool,
    pub version: i32,
    pub auteur_user_id: Uuid,
    pub modifie_le: DateTime<Utc>,
}

impl PgEnt {
    async fn c3_exiger_eleve(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid) -> Result<(), EntDbError> {
        if Role::parse(role).is_some_and(|r| r.is_staff()) && self.autoriser_eleve(etab, acteur, role, Action::CompetencesEvaluer, eleve).await? {
            Ok(())
        } else {
            Err(introuvable())
        }
    }

    /// Proposition de synthèse pour (élève, enseignement, période) avec son explication (CMP-140). Rien n'est enregistré.
    pub async fn competences_synthese_proposer_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid, matiere: Uuid, periode: Uuid) -> Result<Proposition, EntDbError> {
        self.c3_exiger_eleve(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = c3_proposition(&mut tx, etab, eleve, matiere, periode).await?;
        tx.commit().await.map_err(db)?;
        Ok(p)
    }

    /// Valide ou choisit la synthèse (CMP-141, CMP-142, CMP-148). Corriger crée une version ; l'ancienne valeur est conservée.
    pub async fn competences_synthese_valider_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, cmd: ValiderSynthese) -> Result<SyntheseVue, EntDbError> {
        self.c3_exiger_eleve(etab, acteur, role, cmd.eleve_id).await?;
        if !self.autoriser_eleve(etab, acteur, role, Action::CompetencesSynthesesValider, cmd.eleve_id).await? {
            return Err(EntDbError::Forbidden);
        }
        if !["valide", "non_evalue", "non_evalue_prof_absent"].contains(&cmd.statut.as_str()) {
            return Err(refus(RefusMetier::Invalide, "statut de synthèse inconnu"));
        }
        if (cmd.statut == "valide") != cmd.niveau.is_some() {
            return Err(refus(RefusMetier::Invalide, "un niveau si et seulement si la synthèse est validée (aucun statut n'est converti en niveau)"));
        }
        // « Professeur absent » : geste de la direction (CC-22).
        if cmd.statut == "non_evalue_prof_absent" && !matches!(Role::parse(role), Some(Role::Admin | Role::Direction)) {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let per: Option<(NaiveDate, NaiveDate)> = sqlx::query_as("SELECT date_debut, date_fin FROM ent_note_periode WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(cmd.periode_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        let (debut, fin) = per.ok_or_else(introuvable)?;
        // Les synthèses se valident jusqu'à la clôture des appréciations de la classe de l'élève (§8.1, socle 21).
        let classe: Option<Uuid> = sqlx::query_scalar("SELECT eva_classe_rattachement($1, $2, $3, $4)")
            .bind(etab)
            .bind(cmd.eleve_id)
            .bind(debut)
            .bind(fin)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if let Some(classe) = classe {
            if matches!(crate::competences_c2::c_etat_periode_verrouille(&mut tx, etab, cmd.periode_id, classe).await?.as_deref(), Some("appreciations_closes" | "conseil_tenu" | "close")) {
                return Err(refus(RefusMetier::Conflit, "appréciations closes : la synthèse ne se modifie plus (correction par la direction)"));
            }
        }
        let matiere: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM ent_matiere WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(cmd.matiere_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        matiere.ok_or_else(introuvable)?;
        // « Professeur du cours » : quand la matière a un service déclaré sur la classe de l'élève, seul un professeur
        // de ce service pose la synthèse (la direction passe toujours).
        if !matches!(Role::parse(role), Some(Role::Admin | Role::Direction)) {
            if let Some(classe) = classe {
                let declare: bool = sqlx::query_scalar(
                    "SELECT EXISTS (SELECT 1 FROM ent_service_enseignement s \
                       LEFT JOIN ent_groupe g ON g.id = s.groupe_id AND g.etablissement_id = s.etablissement_id \
                      WHERE s.etablissement_id = $1 AND s.matiere_id = $3 AND s.etat <> 'annule' AND s.prof_user_id IS NOT NULL \
                        AND (s.classe_id = $2 OR g.classe_id = $2 OR EXISTS (SELECT 1 FROM ent_groupe_classe gc \
                              WHERE gc.etablissement_id = s.etablissement_id AND gc.groupe_id = s.groupe_id AND gc.classe_id = $2)))",
                )
                .bind(etab)
                .bind(classe)
                .bind(cmd.matiere_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if declare && !crate::competences_c3b::c3b_enseigne(&mut tx, etab, acteur, classe, Some(cmd.matiere_id), true).await? {
                    return Err(EntDbError::Forbidden);
                }
            }
        }
        let prop = c3_proposition(&mut tx, etab, cmd.eleve_id, cmd.matiere_id, cmd.periode_id).await?;
        let niveau_id = match cmd.niveau.as_deref() {
            None => None,
            Some(code) => {
                let n: Option<(Uuid,)> = sqlx::query_as(
                    "SELECT n.id FROM ref_cmp_echelle_niveau n JOIN ref_cmp_echelle e ON e.id = n.echelle_id WHERE e.code = 'maitrise' AND n.code = $1",
                )
                .bind(code.trim())
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                Some(n.ok_or_else(|| refus(RefusMetier::Invalide, "niveau inconnu"))?.0)
            }
        };
        let ecart = prop.rang.is_some() && cmd.niveau.as_deref() != prop.niveau_code.as_deref();
        let existant: Option<(Uuid, i32)> = sqlx::query_as(
            "SELECT id, version FROM cmp_synthese WHERE etablissement_id = $1 AND eleve_id = $2 AND matiere_id = $3 AND periode_id = $4 FOR UPDATE",
        )
        .bind(etab)
        .bind(cmd.eleve_id)
        .bind(cmd.matiere_id)
        .bind(cmd.periode_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let id = match existant {
            Some((id, v)) => {
                sqlx::query(
                    "UPDATE cmp_synthese SET statut = $3, niveau_id = $4, proposition_rang = $5, ecart_motive = false, version = $6, auteur_user_id = $7, modifie_le = now()
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(id)
                .bind(&cmd.statut)
                .bind(niveau_id)
                .bind(prop.rang)
                .bind(v + 1)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                id
            }
            None => {
                let id = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO cmp_synthese (id, etablissement_id, eleve_id, matiere_id, periode_id, statut, niveau_id, proposition_rang, auteur_user_id)
                     VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
                )
                .bind(id)
                .bind(etab)
                .bind(cmd.eleve_id)
                .bind(cmd.matiere_id)
                .bind(cmd.periode_id)
                .bind(&cmd.statut)
                .bind(niveau_id)
                .bind(prop.rang)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                id
            }
        };
        (*tx)
            .publier(MetierEventDraft {
                etablissement_id: etab,
                type_name: types::SYNTHESE_VALIDEE.to_string(),
                aggregate: AggregateKind::Competence,
                aggregate_id: id,
                eleve_id: Some(cmd.eleve_id),
                // Enveloppe neutre : l'identifiant seulement.
                payload: serde_json::json!({ "id": id }),
                actor_user_id: Some(acteur.to_string()),
            })
            .await?;
        let v = c3_vue(&mut tx, etab, id, ecart).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Synthèses d'une période pour un enseignement (état de préparation : celles qui manquent se voient par différence).
    pub async fn competences_syntheses_for_actor(&self, etab: Uuid, acteur: Uuid, role: &str, eleve: Uuid, periode: Uuid) -> Result<Vec<SyntheseVue>, EntDbError> {
        self.c3_exiger_eleve(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<(Uuid,)> = sqlx::query_as("SELECT id FROM cmp_synthese WHERE etablissement_id = $1 AND eleve_id = $2 AND periode_id = $3 ORDER BY matiere_id")
            .bind(etab)
            .bind(eleve)
            .bind(periode)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let mut out = Vec::new();
        for (id,) in ids {
            out.push(c3_vue(&mut tx, etab, id, false).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }
}

async fn c3_proposition(conn: &mut PgConnection, etab: Uuid, eleve: Uuid, matiere: Uuid, periode: Uuid) -> Result<Proposition, EntDbError> {
    let per: Option<(NaiveDate, NaiveDate)> = sqlx::query_as("SELECT date_debut, date_fin FROM ent_note_periode WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(periode)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
    let (debut, fin) = per.ok_or_else(introuvable)?;
    let rows = sqlx::query(
        "SELECT p.element_id, p.date_positionnement, n.equivalent_maitrise
           FROM cmp_positionnement p
           JOIN cmp_element e ON e.etablissement_id = p.etablissement_id AND e.id = p.element_id
           JOIN cmp_referentiel_version v ON v.etablissement_id = e.etablissement_id AND v.id = e.version_id
           JOIN cmp_referentiel r ON r.etablissement_id = v.etablissement_id AND r.id = v.referentiel_id
           JOIN ref_cmp_echelle_niveau n ON n.id = p.niveau_id
          WHERE p.etablissement_id = $1 AND p.eleve_id = $2 AND r.matiere_id = $3 AND p.statut = 'positionne' AND p.annule_le IS NULL
            AND p.date_positionnement BETWEEN $4 AND $5 AND n.equivalent_maitrise IS NOT NULL",
    )
    .bind(etab)
    .bind(eleve)
    .bind(matiere)
    .bind(debut)
    .bind(fin)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let points: Vec<PointCalcul> = rows
        .iter()
        .map(|r| PointCalcul { element: r.get("element_id"), date: r.get("date_positionnement"), equivalent: r.get("equivalent_maitrise") })
        .collect();
    let (methode, seuil) = c3_reglage(conn, etab, eleve, fin).await?;
    Ok(proposer(&points, &methode, seuil))
}

/// Méthode et nombre minimum d'éléments de l'année pour le niveau de la classe de l'élève (`cmp_parametre_annee`) ;
/// « plus récent » et deux éléments par défaut.
async fn c3_reglage(conn: &mut PgConnection, etab: Uuid, eleve: Uuid, date: NaiveDate) -> Result<(String, usize), EntDbError> {
    let classe: Option<Uuid> = sqlx::query_scalar("SELECT eva_classe_rattachement($1, $2, $3, $3)")
        .bind(etab)
        .bind(eleve)
        .bind(date)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    let defaut = || ("plus_recent".to_string(), SEUIL_ELEMENTS);
    let Some(classe) = classe else { return Ok(defaut()) };
    let m: Option<(String, i16)> = sqlx::query_as(
        "SELECT p.methode_synthese, p.seuil_elements FROM ent_classe c
           JOIN cmp_parametre_annee p ON p.etablissement_id = c.etablissement_id AND p.annee_id = c.annee_id AND p.niveau_id = c.niveau_id
          WHERE c.etablissement_id = $1 AND c.id = $2",
    )
    .bind(etab)
    .bind(classe)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(m.map(|(m, s)| (m, usize::try_from(s).unwrap_or(SEUIL_ELEMENTS))).unwrap_or_else(defaut))
}

async fn c3_vue(conn: &mut PgConnection, etab: Uuid, id: Uuid, ecart_recalcule: bool) -> Result<SyntheseVue, EntDbError> {
    let r = sqlx::query(
        "SELECT s.id, s.eleve_id, s.matiere_id, s.periode_id, s.statut, n.code AS niveau_code, n.equivalent_maitrise AS rang_retenu,
                s.proposition_rang, s.version, s.auteur_user_id, s.modifie_le
           FROM cmp_synthese s LEFT JOIN ref_cmp_echelle_niveau n ON n.id = s.niveau_id
          WHERE s.etablissement_id = $1 AND s.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_one(conn)
    .await
    .map_err(db)?;
    let proposition: Option<i16> = r.get("proposition_rang");
    let retenu: Option<i16> = r.get("rang_retenu");
    Ok(SyntheseVue {
        id: r.get("id"),
        eleve_id: r.get("eleve_id"),
        matiere_id: r.get("matiere_id"),
        periode_id: r.get("periode_id"),
        statut: r.get("statut"),
        niveau_code: r.get("niveau_code"),
        proposition_rang: proposition,
        different_de_la_proposition: ecart_recalcule || (proposition.is_some() && retenu.is_some() && proposition != retenu),
        version: r.get("version"),
        auteur_user_id: r.get("auteur_user_id"),
        modifie_le: r.get("modifie_le"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(m: u32, j: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2031, m, j).unwrap()
    }

    /// Test d'or du §7.5 : Léa, 4ᵉ B, français, T1.
    #[test]
    fn exemple_de_lea_donne_satisfaisante() {
        let (e1, e2, e3, e4) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3), Uuid::from_u128(4));
        let pts = [
            PointCalcul { element: e1, date: d(9, 19), equivalent: 2 },
            PointCalcul { element: e1, date: d(11, 14), equivalent: 3 },
            PointCalcul { element: e2, date: d(10, 3), equivalent: 2 },
            // 10/10 « absent » n'entre pas : il n'est pas un point de calcul.
            PointCalcul { element: e3, date: d(11, 7), equivalent: 3 },
            PointCalcul { element: e4, date: d(11, 21), equivalent: 4 },
        ];
        for methode in ["plus_recent", "meilleur"] {
            let p = proposer(&pts, methode, 2);
            assert_eq!(p.rang, Some(3), "{methode}");
            assert_eq!(p.niveau_code.as_deref(), Some("satisfaisante"));
            assert_eq!((p.nb_elements, p.nb_positionnements), (4, 5));
        }
    }

    #[test]
    fn l_ordre_des_saisies_est_sans_effet_et_moins_de_deux_elements_ne_propose_rien() {
        let (a, b) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let pts = vec![
            PointCalcul { element: a, date: d(9, 1), equivalent: 1 },
            PointCalcul { element: a, date: d(10, 1), equivalent: 4 },
            PointCalcul { element: b, date: d(10, 5), equivalent: 2 },
        ];
        let mut inverse = pts.clone();
        inverse.reverse();
        assert_eq!(proposer(&pts, "plus_recent", 2), proposer(&inverse, "plus_recent", 2));
        // plus récent : a=4, b=2 → égalité 2/4 → le plus récent (b=2) l'emporte vers le bas.
        assert_eq!(proposer(&pts, "plus_recent", 2).rang, Some(2));
        // meilleur : a=4, b=2, même répartition.
        assert_eq!(proposer(&pts, "meilleur", 2).rang, Some(2));
        let seul = proposer(&pts[..2], "plus_recent", 2);
        assert_eq!(seul.rang, None);
        assert!(seul.explication.contains("Pas assez"));
        assert_eq!(proposer(&[], "plus_recent", 2).rang, None);
    }
}
