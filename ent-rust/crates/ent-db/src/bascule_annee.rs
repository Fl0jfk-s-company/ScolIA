//! Bascule d'année : montée de classe triée par situation (EQ026) et contrôle avant ouverture
//! (EQ031). Rien n'est écrit sans validation : l'aperçu lit, l'application ne crée que les
//! affectations proposées ou choisies à la main, et n'écrase jamais une affectation existante.

use crate::orientation_fiches::{passages_de_l_annee, Passage};
use std::collections::{HashMap, HashSet};

use ent_auth::Action;
use ent_types::referentiel_admin::{
    ChoixMonteeDto, ControleOuvertureDto, LigneMonteeDto, PointControleDto, SituationMontee,
};
use serde_json::json;
use sqlx::PgConnection;
use uuid::Uuid;

use crate::copilote::Niveau;
use crate::ref_commun::{conflit, db, introuvable, publier_ref, Acteur};
use crate::referentiel_annee::RapportLot;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// États d'un dossier qui disent que l'élève ne sera pas là l'année visée.
const ETATS_DEPART: &str =
    "('non_reinscription_famille','non_reinscription_etablissement','desiste','non_presente')";

/// La fiche de dialogue d'orientation l'emporte sur la proposition du conseil : passage acquis, redoublement ou départ
/// quand la décision est définitive ; sinon la situation reste à décider à la main (lot B10).
fn selon_fiche(passage: Option<Passage>) -> Option<&'static str> {
    passage.map(|p| match p {
        Passage::EnAttente => "attente",
        Passage::Passe => "passage",
        Passage::Maintien => "redoublement",
        Passage::Depart => "depart",
    })
}

fn libelle_passage(p: Passage) -> &'static str {
    match p {
        Passage::EnAttente => "Décision d'orientation non définitive",
        Passage::Passe => "Passage décidé (fiche de dialogue)",
        Passage::Maintien => "Redoublement décidé (fiche de dialogue)",
        Passage::Depart => "Départ décidé (fiche de dialogue)",
    }
}

/// Range un élève d'après sa situation (fonction pure). `decision` : dernière décision du conseil
/// de l'année ; `conseil_decide` : le conseil a rendu des décisions pour sa classe. Une terminale sans
/// classe d'arrivée quitte l'établissement ; une classe choisie à l'écran l'emporte.
fn situer(
    part: bool,
    decision: Option<&str>,
    conseil_decide: bool,
    arrivee: Option<Uuid>,
    redoublement: Option<Uuid>,
    terminale: bool,
) -> (SituationMontee, Option<Uuid>) {
    if part {
        return (SituationMontee::Part, None);
    }
    match decision {
        Some("redoublement") => (SituationMontee::Redouble, redoublement),
        Some("depart") => (SituationMontee::Part, None),
        Some("attente") => (SituationMontee::ADecider, None),
        Some("orientation" | "reserve") => (SituationMontee::ADecider, None),
        None if conseil_decide => (SituationMontee::ADecider, None),
        _ => match arrivee {
            Some(c) => (SituationMontee::Monte, Some(c)),
            None if terminale => (SituationMontee::Part, None),
            None => (SituationMontee::SansClasseArrivee, None),
        },
    }
}

/// Dernière décision de passage rendue par les conseils de l'année (« aucune » ne décide rien).
async fn decisions_du_conseil(
    conn: &mut PgConnection,
    etab: Uuid,
    annee: Uuid,
) -> Result<HashMap<Uuid, String>, EntDbError> {
    Ok(sqlx::query_as::<_, (Uuid, String)>(
        "SELECT DISTINCT ON (d.eleve_id) d.eleve_id, d.decision_code
           FROM ent_conseil_classe_dossier d
           JOIN ent_conseil_classe k ON k.id = d.conseil_id AND k.etablissement_id = d.etablissement_id
           JOIN ent_note_periode np ON np.id = k.periode_id AND np.etablissement_id = k.etablissement_id
           JOIN ent_annee_scolaire y ON y.etablissement_id = k.etablissement_id AND y.id = $2
            AND np.date_debut BETWEEN y.date_debut AND y.date_fin
          WHERE d.etablissement_id = $1 AND k.statut <> 'annule'
            AND d.decided_at IS NOT NULL AND d.decision_code IS NOT NULL AND d.decision_code <> 'aucune'
          ORDER BY d.eleve_id, d.decided_at DESC",
    )
    .bind(etab)
    .bind(annee)
    .fetch_all(conn)
    .await
    .map_err(db)?
    .into_iter()
    .collect())
}

/// Pourquoi la montée rapide ne peut pas faire monter un élève : la décision du conseil ou de la fiche de dialogue
/// (qui prime) dit autre chose qu'un passage, ou n'est pas encore définitive. Absent de la table : rien ne s'y oppose.
fn motif_bloquant(decision: Option<&str>) -> Option<&'static str> {
    match decision {
        Some("redoublement") => Some("redoublement_decide"),
        Some("depart") => Some("depart_decide"),
        Some("attente" | "orientation" | "reserve") => Some("decision_en_attente"),
        _ => None,
    }
}

impl PgEnt {
    /// Élèves que la montée rapide de l'année `annee` (libellé « 2026-2027 ») doit laisser à part, avec le motif.
    pub(crate) async fn blocages_de_montee(&self, etab: Uuid, annee: &str) -> Result<HashMap<Uuid, &'static str>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let id: Option<Uuid> =
            sqlx::query_scalar("SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND libelle = $2")
                .bind(etab)
                .bind(annee)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let Some(id) = id else {
            return Ok(HashMap::new());
        };
        let mut decisions = decisions_du_conseil(&mut tx, etab, id).await?;
        for (eleve, passage) in passages_de_l_annee(&mut tx, etab, id, chrono::Utc::now()).await? {
            if let Some(d) = selon_fiche(Some(passage)) {
                decisions.insert(eleve, d.to_string());
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(decisions.into_iter().filter_map(|(e, d)| motif_bloquant(Some(&d)).map(|m| (e, m))).collect())
    }

    /// Aperçu servi à l'écran : les élèves protégés cachés à ce lecteur n'y sont pas nommés.
    pub async fn ref_apercu_montee(
        &self,
        a: &Acteur<'_>,
        source_id: Uuid,
        cible_id: Uuid,
        correspondances: &[(Uuid, Uuid)],
    ) -> Result<Vec<LigneMonteeDto>, EntDbError> {
        let mut lignes = self.lignes_montee(a, source_id, cible_id, correspondances).await?;
        self.retirer_eleves_caches(a.etablissement_id, a.user_id, a.role, &mut lignes, |l| l.eleve_id)
            .await?;
        Ok(lignes)
    }

    /// Aperçu de la montée, élève par élève. Ne modifie rien. Liste complète : un élève protégé
    /// doit monter avec sa classe même si le lecteur ne le voit pas.
    async fn lignes_montee(
        &self,
        a: &Acteur<'_>,
        source_id: Uuid,
        cible_id: Uuid,
        correspondances: &[(Uuid, Uuid)],
    ) -> Result<Vec<LigneMonteeDto>, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let annee_cible: Option<(String, chrono::NaiveDate)> = sqlx::query_as(
            "SELECT libelle, date_debut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(cible_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((libelle_cible, debut_cible)) = annee_cible else {
            return Err(introuvable());
        };
        let classes = |annee: Uuid| {
            sqlx::query_as::<_, (Uuid, String, Option<String>)>(
                "SELECT id, code, niveau FROM ent_classe
                  WHERE etablissement_id = $1 AND annee_id = $2 AND archivee_le IS NULL ORDER BY code",
            )
            .bind(e)
            .bind(annee)
        };
        let sources = classes(source_id).fetch_all(&mut *tx).await.map_err(db)?;
        let cibles = classes(cible_id).fetch_all(&mut *tx).await.map_err(db)?;
        let arrivees: HashMap<Uuid, Uuid> = correspondances.iter().copied().collect();
        if arrivees.iter().any(|(s, c)| {
            !sources.iter().any(|x| x.0 == *s) || !cibles.iter().any(|x| x.0 == *c)
        }) {
            return Err(introuvable());
        }
        // Redoublement : la classe de même code, à défaut l'unique classe du même niveau.
        let redoublement: HashMap<Uuid, Option<Uuid>> = sources
            .iter()
            .map(|(id, code, niveau)| {
                let meme_code = cibles.iter().find(|c| c.1 == *code).map(|c| c.0);
                let meme_niveau = || {
                    let mut it = cibles.iter().filter(|c| niveau.is_some() && c.2 == *niveau);
                    match (it.next(), it.next()) {
                        (Some(c), None) => Some(c.0),
                        _ => None,
                    }
                };
                (*id, meme_code.or_else(meme_niveau))
            })
            .collect();
        let terminales: HashSet<Uuid> = sources
            .iter()
            .filter(|(_, code, niveau)| Niveau::Terminale.contient_classe(code, niveau.as_deref()))
            .map(|c| c.0)
            .collect();
        let eleves: Vec<(Uuid, String, String, Uuid, String, bool)> = sqlx::query_as(
            "SELECT DISTINCT el.id, el.nom, el.prenom, c.id, c.code,
                    (el.date_sortie IS NOT NULL AND el.date_sortie < $3) AS sorti
               FROM ent_affectation af
               JOIN ent_eleve el ON el.id = af.eleve_id AND el.etablissement_id = af.etablissement_id
               JOIN ent_classe c ON c.id = af.classe_id AND c.etablissement_id = af.etablissement_id
              WHERE af.etablissement_id = $1 AND af.annee_id = $2 AND af.date_fin IS NULL
              ORDER BY c.code, el.nom, el.prenom",
        )
        .bind(e)
        .bind(source_id)
        .bind(debut_cible)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let decisions = decisions_du_conseil(&mut tx, e, source_id).await?;
        // Les fiches de dialogue de l'année : leur décision définitive prime sur le conseil.
        let passages = passages_de_l_annee(&mut tx, e, source_id, chrono::Utc::now()).await?;
        let dossiers: Vec<(Uuid, bool, bool)> = sqlx::query_as(&format!(
            "SELECT d.eleve_id, bool_or(d.etat IN {ETATS_DEPART}),
                    bool_or(d.etat IN ('a_confirmer','sans_reponse'))
               FROM ent_inscription_dossier d
               JOIN ent_inscription_campagne c ON c.id = d.campagne_id AND c.etablissement_id = d.etablissement_id
              WHERE d.etablissement_id = $1 AND c.annee_cible = $2 AND d.eleve_id IS NOT NULL
              GROUP BY d.eleve_id"
        ))
        .bind(e)
        .bind(&libelle_cible)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let partants: HashSet<Uuid> = dossiers.iter().filter(|d| d.1).map(|d| d.0).collect();
        let sans_reponse: HashSet<Uuid> = dossiers.iter().filter(|d| d.2).map(|d| d.0).collect();
        let deja: HashMap<Uuid, Uuid> = sqlx::query_as::<_, (Uuid, Uuid)>(
            "SELECT eleve_id, classe_id FROM ent_affectation
              WHERE etablissement_id = $1 AND annee_id = $2 AND classe_id IS NOT NULL AND date_fin IS NULL",
        )
        .bind(e)
        .bind(cible_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let decidees: HashSet<Uuid> = eleves
            .iter()
            .filter(|x| decisions.contains_key(&x.0))
            .map(|x| x.3)
            .collect();
        Ok(eleves
            .into_iter()
            .map(|(id, nom, prenom, classe, code, sorti)| {
                let (situation, classe_proposee_id) = situer(
                    sorti || partants.contains(&id),
                    selon_fiche(passages.get(&id).copied())
                        .or_else(|| decisions.get(&id).map(String::as_str)),
                    decidees.contains(&classe),
                    arrivees.get(&classe).copied(),
                    redoublement.get(&classe).copied().flatten(),
                    terminales.contains(&classe),
                );
                LigneMonteeDto {
                    eleve_id: id,
                    nom,
                    prenom,
                    classe_source_id: classe,
                    classe_source: code,
                    situation,
                    classe_proposee_id,
                    deja_affecte_id: deja.get(&id).copied(),
                    orientation: passages.get(&id).map(|p| libelle_passage(*p).to_string()),
                    sans_reponse: sans_reponse.contains(&id),
                }
            })
            .collect())
    }

    /// Montée : chaque élève suit sa situation ; les choix faits à la main l'emportent.
    pub async fn ref_monter_avec_choix(
        &self,
        a: &Acteur<'_>,
        source_id: Uuid,
        cible_id: Uuid,
        correspondances: &[(Uuid, Uuid)],
        choix: &[ChoixMonteeDto],
        apercu: bool,
    ) -> Result<RapportLot, EntDbError> {
        let lignes = self
            .lignes_montee(a, source_id, cible_id, correspondances)
            .await?;
        let choisis: HashMap<Uuid, Option<Uuid>> =
            choix.iter().map(|c| (c.eleve_id, c.classe_id)).collect();
        let items: Vec<(Uuid, Uuid)> = lignes
            .iter()
            .filter_map(|l| {
                choisis
                    .get(&l.eleve_id)
                    .copied()
                    .unwrap_or(l.classe_proposee_id)
                    .map(|c| (l.eleve_id, c))
            })
            .collect();
        let a_la_main = choix.iter().map(|c| c.eleve_id).collect();
        self.ref_affecter_lot_avec_choix(a, cible_id, &items, apercu, "montee", &a_la_main)
            .await
    }

    /// Montée sans choix manuel.
    pub async fn ref_monter(
        &self,
        a: &Acteur<'_>,
        source_id: Uuid,
        cible_id: Uuid,
        correspondances: &[(Uuid, Uuid)],
        apercu: bool,
    ) -> Result<RapportLot, EntDbError> {
        self.ref_monter_avec_choix(a, source_id, cible_id, correspondances, &[], apercu)
            .await
    }

    /// Annule la montée tant que l'année d'arrivée n'est pas ouverte : seules les affectations
    /// créées par la montée sont retirées.
    pub async fn ref_annuler_montee(
        &self,
        a: &Acteur<'_>,
        cible_id: Uuid,
    ) -> Result<i64, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let statut: Option<String> = sqlx::query_scalar(
            "SELECT statut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(e)
        .bind(cible_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        match statut.as_deref() {
            None => return Err(introuvable()),
            Some("preparation") => {}
            Some(_) => return Err(conflit()),
        }
        let n = sqlx::query(
            "DELETE FROM ent_affectation WHERE etablissement_id = $1 AND annee_id = $2 AND source = 'montee'",
        )
        .bind(e)
        .bind(cible_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        let n = i64::try_from(n).unwrap_or(i64::MAX);
        let ev = publier_ref(
            &mut tx,
            a,
            "referentiel.affectations_lot",
            cible_id,
            json!({ "source": "montee_annulee", "retirees": n }),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.diffuser_apres_commit(&[ev]);
        Ok(n)
    }

    /// Contrôle chiffré avant d'ouvrir une année. Seule l'absence de classes préparées bloque.
    pub async fn ref_controle_ouverture(
        &self,
        a: &Acteur<'_>,
        annee_id: Uuid,
    ) -> Result<ControleOuvertureDto, EntDbError> {
        self.exiger_referentiel(a, Action::ReferentielGerer).await?;
        let e = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), e).await.map_err(db)?;
        let annee: Option<(String, chrono::NaiveDate)> = sqlx::query_as(
            "SELECT libelle, date_debut FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(e)
        .bind(annee_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((libelle, debut)) = annee else {
            return Err(introuvable());
        };
        let classes: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM ent_classe
              WHERE etablissement_id = $1 AND annee_id = $2 AND archivee_le IS NULL",
        )
        .bind(e)
        .bind(annee_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let mut points = Vec::new();
        if classes == 0 {
            points.push(PointControleDto {
                code: "sans_classes".into(),
                libelle: "Aucune classe n'est préparée pour cette année".into(),
                nombre: 1,
                exemples: Vec::new(),
                lien: "/web/referentiel/classes".into(),
                bloquant: true,
            });
        }
        // Élèves attendus : présents à la rentrée et dont le départ n'est pas annoncé.
        let attendus = format!(
            "el.etablissement_id = $1
             AND (el.status = 'actif' OR (el.status = 'preinscrit' AND EXISTS (
                  SELECT 1 FROM ent_inscription_dossier v
                    JOIN ent_inscription_campagne vc ON vc.id = v.campagne_id AND vc.etablissement_id = v.etablissement_id
                   WHERE v.etablissement_id = $1 AND v.eleve_id = el.id AND vc.annee_cible = $2 AND v.etat = 'validee')))
             AND (el.date_sortie IS NULL OR el.date_sortie >= $3)
             AND NOT EXISTS (SELECT 1 FROM ent_inscription_dossier d
                   JOIN ent_inscription_campagne c ON c.id = d.campagne_id AND c.etablissement_id = d.etablissement_id
                  WHERE d.etablissement_id = $1 AND d.eleve_id = el.id AND c.annee_cible = $2
                    AND d.etat IN {ETATS_DEPART})"
        );
        let dossier = "FROM ent_inscription_dossier d
               JOIN ent_inscription_campagne c ON c.id = d.campagne_id AND c.etablissement_id = d.etablissement_id
               JOIN ent_eleve el ON el.id = d.eleve_id AND el.etablissement_id = d.etablissement_id
              WHERE d.etablissement_id = $1 AND c.annee_cible = $2 AND el.date_sortie IS NULL";
        let controles: [(&str, &str, &str, String); 5] = [
            (
                "sans_classe",
                "Élèves attendus sans classe",
                "/web/referentiel/annees",
                format!(
                    "FROM ent_eleve el WHERE {attendus} AND NOT EXISTS (
                        SELECT 1 FROM ent_affectation af
                          JOIN ent_annee_scolaire y ON y.id = af.annee_id AND y.etablissement_id = af.etablissement_id
                         WHERE af.etablissement_id = $1 AND af.eleve_id = el.id AND y.libelle = $2
                           AND af.classe_id IS NOT NULL AND af.date_fin IS NULL)"
                ),
            ),
            (
                "sans_regime",
                "Élèves attendus sans régime",
                "/web/eleves",
                format!("FROM ent_eleve el WHERE {attendus} AND coalesce(btrim(el.regime), '') = ''"),
            ),
            (
                "sans_reponse",
                "Réinscriptions sans réponse de la famille",
                "/web/inscriptions",
                format!("{dossier} AND d.etat IN ('a_confirmer','sans_reponse')"),
            ),
            (
                "non_valides",
                "Dossiers d'inscription non validés",
                "/web/inscriptions",
                format!(
                    "{dossier} AND d.etat NOT IN ('validee','a_confirmer','sans_reponse','brouillon',
                        'refuse','retire','annule','reaffecte','sans_suite','importe')
                     AND d.etat NOT IN {ETATS_DEPART}"
                ),
            ),
            (
                "departs_non_clos",
                "Départs annoncés sans sortie enregistrée",
                "/web/eleves",
                format!("{dossier} AND d.etat IN {ETATS_DEPART}"),
            ),
        ];
        for (code, texte, lien, suite) in controles {
            let lignes: Vec<(String, i64, Uuid)> = sqlx::query_as(&format!(
                "SELECT DISTINCT_NOMS.nom, count(*) OVER (), DISTINCT_NOMS.id FROM (
                    SELECT DISTINCT el.id, btrim(el.nom || ' ' || el.prenom) AS nom {suite}
                      AND ($3::date IS NOT NULL)
                 ) AS DISTINCT_NOMS ORDER BY 1"
            ))
            .bind(e)
            .bind(&libelle)
            .bind(debut)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            if let Some(&(_, nombre, _)) = lignes.first() {
                // Le nombre reste complet ; seuls les noms des élèves protégés sont tus.
                let ids: Vec<Uuid> = lignes.iter().map(|l| l.2).collect();
                let caches = self
                    .eleves_caches_au_tiers_conn(&mut tx, e, a.user_id, a.role, &ids)
                    .await?;
                points.push(PointControleDto {
                    code: code.into(),
                    libelle: texte.into(),
                    nombre,
                    exemples: lignes
                        .iter()
                        .filter(|l| !caches.contains(&l.2))
                        .take(20)
                        .map(|l| l.0.clone())
                        .collect(),
                    lien: lien.into(),
                    bloquant: false,
                });
            }
        }
        Ok(ControleOuvertureDto { annee_id, points })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn situations() {
        let (a, r) = (Some(Uuid::from_u128(1)), Some(Uuid::from_u128(2)));
        assert_eq!(situer(false, None, false, a, r, false), (SituationMontee::Monte, a));
        assert_eq!(situer(false, Some("passage"), true, a, r, false), (SituationMontee::Monte, a));
        assert_eq!(situer(false, Some("redoublement"), true, a, r, false), (SituationMontee::Redouble, r));
        // La fiche de dialogue : départ décidé, puis décision encore en attente.
        let fiche = |p| selon_fiche(Some(p));
        assert_eq!(situer(false, fiche(Passage::Depart), true, a, r, false), (SituationMontee::Part, None));
        assert_eq!(situer(false, fiche(Passage::EnAttente), false, a, r, false), (SituationMontee::ADecider, None));
        assert_eq!(situer(false, fiche(Passage::Maintien), false, a, r, false), (SituationMontee::Redouble, r));
        assert_eq!(situer(false, None, true, a, r, false), (SituationMontee::ADecider, None));
        assert_eq!(situer(false, Some("orientation"), true, a, r, false), (SituationMontee::ADecider, None));
        assert_eq!(situer(true, Some("passage"), true, a, r, false), (SituationMontee::Part, None));
        assert_eq!(situer(false, None, false, None, r, false), (SituationMontee::SansClasseArrivee, None));
        // Terminale sans classe d'arrivée : départ, sauf redoublement.
        assert_eq!(situer(false, None, false, None, r, true), (SituationMontee::Part, None));
        assert_eq!(situer(false, None, false, a, r, true), (SituationMontee::Monte, a));
        assert_eq!(situer(false, Some("redoublement"), true, None, r, true), (SituationMontee::Redouble, r));
    }
}

#[cfg(test)]
mod tests_montee_rapide {
    use super::motif_bloquant;

    #[test]
    fn seul_un_passage_ou_aucune_decision_laisse_monter() {
        assert_eq!(motif_bloquant(None), None);
        assert_eq!(motif_bloquant(Some("passage")), None);
        assert_eq!(motif_bloquant(Some("redoublement")), Some("redoublement_decide"));
        assert_eq!(motif_bloquant(Some("depart")), Some("depart_decide"));
        for d in ["attente", "orientation", "reserve"] {
            assert_eq!(motif_bloquant(Some(d)), Some("decision_en_attente"));
        }
    }
}
