//! Paliers de la vie scolaire du jeu de démonstration (fichiers 15 à 35 du générateur) : évaluations et notes,
//! appréciations, conseils de classe, absences et retards.
//!
//! Chaque palier **agit comme la personne qui le ferait vraiment** (le professeur pour ses évaluations, la vie scolaire
//! pour les absences…) : il se connecte avec le compte du jeu (fichier 14) et passe par les services métier, qui posent
//! journal, historique et droits. Les identifiants du jeu ne sont pas conservés : élèves retrouvés par leur numéro
//! interne (badge), évaluations par (cours, titre, date). Chaque palier est rejouable.

#![allow(clippy::needless_range_loop, clippy::map_entry)]

use crate::{ErreurDemo, Jeu};
use chrono::{DateTime, NaiveDate, Utc};
use ent_db::PgEnt;
use futures_util::StreamExt;
use std::collections::BTreeMap;
use uuid::Uuid;

pub(crate) fn etape<E: std::fmt::Display>(nom: &'static str) -> impl FnOnce(E) -> ErreurDemo {
    move |e| ErreurDemo::Ecriture(format!("{nom} : {e}"))
}

pub(crate) fn date(v: &str) -> Result<NaiveDate, ErreurDemo> {
    NaiveDate::parse_from_str(v, "%Y-%m-%d")
        .map_err(|e| ErreurDemo::Ecriture(format!("date « {v} » : {e}")))
}

/// Nombre de professeurs servis en même temps par les paliers qui écrivent « comme chaque professeur » (notes,
/// appréciations). Chacun écrit dans ses propres cours : les écritures ne se marchent pas dessus, seule la base est
/// sollicitée en parallèle. `SCOLIA_DEMO_PARALLELISME=1` rétablit le passage strictement séquentiel.
pub(crate) fn parallelisme() -> usize {
    std::env::var("SCOLIA_DEMO_PARALLELISME")
        .ok()
        .and_then(|x| x.parse::<usize>().ok())
        .map_or(4, |n| n.clamp(1, 8))
}

/// Compte connecté : utilisateur et rôle de session.
#[derive(Clone, Debug)]
pub struct Compte {
    pub user: Uuid,
    pub role: String,
}

/// Contexte partagé par les paliers : élèves réels, comptes connectés (mis en cache), jour de référence.
pub struct Vie<'a> {
    pub ent: &'a PgEnt,
    pub jeu: &'a Jeu,
    pub etab: Uuid,
    pub admin: Uuid,
    pub eleves: BTreeMap<String, Uuid>,
    comptes: BTreeMap<String, Compte>,
    pub jour: NaiveDate,
    pub maintenant: DateTime<Utc>,
}

impl<'a> Vie<'a> {
    pub async fn ouvrir(
        ent: &'a PgEnt,
        jeu: &'a Jeu,
        etab: Uuid,
        admin: Uuid,
    ) -> Result<Vie<'a>, ErreurDemo> {
        let eleves = crate::charger_modules::eleves_reels(ent, jeu, etab).await?;
        let maintenant = Utc::now();
        Ok(Vie {
            ent,
            jeu,
            etab,
            admin,
            eleves,
            comptes: BTreeMap::new(),
            jour: maintenant.date_naive(),
            maintenant,
        })
    }

    /// Se connecte avec le compte du personnel (fichier 14, `sujet_id` = identifiant du personnel dans le fichier 07).
    pub async fn personnel(&mut self, pers_id: &str) -> Result<Compte, ErreurDemo> {
        if let Some(c) = self.comptes.get(pers_id) {
            return Ok(c.clone());
        }
        let t = self
            .jeu
            .tables
            .get("14_comptes")
            .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
        let (sujet, mel, mdp) = (
            t.colonne("sujet_id"),
            t.colonne("courriel"),
            t.colonne("mot_de_passe_demo"),
        );
        let i = sujet.iter().position(|s| *s == pers_id).ok_or_else(|| {
            ErreurDemo::Ecriture(format!("pas de compte pour le personnel {pers_id}"))
        })?;
        let s = self
            .ent
            .login(mel[i], mdp[i], self.etab)
            .await
            .map_err(etape("connexion"))?;
        let c = Compte {
            user: s.user_id,
            role: s.role,
        };
        self.comptes.insert(pers_id.to_string(), c.clone());
        Ok(c)
    }

    /// Personnel du jeu dont la fonction contient ce motif (fichier 07).
    pub fn personnel_par_fonction(&self, motif: &str) -> Option<String> {
        let t = self.jeu.tables.get("07_personnels")?;
        let (ids, fon) = (t.colonne("id"), t.colonne("fonction"));
        fon.iter()
            .position(|f| f.contains(motif))
            .map(|i| ids[i].to_string())
    }

    pub fn eleve(&self, id: &str) -> Option<Uuid> {
        self.eleves.get(id).copied()
    }
}

/// Périodes de notes (T1, T2, T3) : sans elles, aucune évaluation n'est créable. Rejouable (même service que le palier 13 de
/// `charger`, qui peut déjà les avoir créées).
pub async fn assurer_periodes_notes(v: &Vie<'_>) -> Result<usize, ErreurDemo> {
    let t = v
        .jeu
        .tables
        .get("02_annees_periodes")
        .ok_or(ErreurDemo::Lecture("02_annees_periodes".into()))?;
    let (code, lib, deb, fin) = (
        t.colonne("code"),
        t.colonne("libelle"),
        t.colonne("debut"),
        t.colonne("fin"),
    );
    let existantes = v
        .ent
        .list_note_periodes(v.etab)
        .await
        .map_err(etape("périodes de notes"))?;
    let mut n = 0;
    for i in 0..code.len() {
        if existantes.iter().any(|e| e.code == code[i]) {
            continue;
        }
        v.ent
            .creer_note_periode(ent_db::CreerNotePeriode {
                etablissement_id: v.etab,
                code: code[i].into(),
                libelle: lib[i].into(),
                date_debut: date(deb[i])?,
                date_fin: date(fin[i])?,
                actor_user_id: None,
            })
            .await
            .map_err(etape("période de notes"))?;
        n += 1;
    }
    Ok(n)
}

/// Évaluations (fichier 15) et notes (fichier 16) : chaque professeur crée ses évaluations dans son cours, puis saisit les
/// notes en lot. Retourne `(évaluations créées, notes écrites)`. Une évaluation déjà présente (même cours, titre et date) est
/// conservée et ses notes ne sont pas ressaisies.
pub async fn charger_notes(v: &mut Vie<'_>) -> Result<(usize, usize), ErreurDemo> {
    use ent_types::evaluations_v3::{CelluleSaisieDto, CreerEvaluationV3Body, SaisieLotBody};
    let (Some(evals), Some(notes)) = (
        v.jeu.tables.get("15_evaluations"),
        v.jeu.tables.get("16_notes"),
    ) else {
        return Ok((0, 0));
    };
    assurer_periodes_notes(v).await?;
    let matieres: BTreeMap<String, Uuid> = v
        .ent
        .list_matieres(v.etab)
        .await
        .map_err(etape("matières"))?
        .into_iter()
        .map(|m| (m.code, m.id))
        .collect();
    let (id, cible, mat, prof, jour, titre, coef, bareme) = (
        evals.colonne("id"),
        evals.colonne("cible"),
        evals.colonne("matiere"),
        evals.colonne("enseignant_id"),
        evals.colonne("date"),
        evals.colonne("titre"),
        evals.colonne("coefficient"),
        evals.colonne("bareme"),
    );
    // Notes par évaluation du jeu.
    let (n_eval, n_eleve, n_val, n_statut) = (
        notes.colonne("evaluation_id"),
        notes.colonne("eleve_id"),
        notes.colonne("valeur"),
        notes.colonne("statut"),
    );
    let mut notes_de: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (k, e) in n_eval.iter().enumerate() {
        notes_de.entry(e).or_default().push(k);
    }
    // Évaluations regroupées par professeur (une connexion chacun).
    let mut par_prof: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, p) in prof.iter().enumerate() {
        par_prof.entry(p).or_default().push(i);
    }
    // Connexions d'abord (une par professeur, mises en cache), puis écritures : professeurs en parallèle (chacun crée
    // ses évaluations dans ses propres cours), chaque écriture passant par les services de l'écran de saisie.
    let mut comptes = Vec::new();
    for (pers, lignes) in par_prof {
        comptes.push((pers.to_string(), v.personnel(pers).await?, lignes));
    }
    let (v, matieres, notes_de) = (&*v, &matieres, &notes_de);
    let (id, cible, mat, jour, titre, coef, bareme) =
        (&id, &cible, &mat, &jour, &titre, &coef, &bareme);
    let (n_eleve, n_val, n_statut) = (&n_eleve, &n_val, &n_statut);
    let travail = move |(pers, c, lignes): (String, Compte, Vec<usize>)| async move {
        let ens = v
            .ent
            .eva_v3_enseignements_for_actor(v.etab, c.user, &c.role, v.jour)
            .await
            .map_err(etape("enseignements"))?;
        // Grille déjà vue par (cours, période) : titres et dates des évaluations existantes.
        let (mut crees, mut ecrites) = (0usize, 0usize);
        let mut existantes: BTreeMap<Uuid, Vec<(String, NaiveDate)>> = BTreeMap::new();
        for i in lignes {
            let base = mat[i].strip_suffix("_SPE").unwrap_or(mat[i]);
            let m = matieres.get(base).copied();
            let cours = ens
                .iter()
                .find(|e| e.cible_code == cible[i] && (m.is_none() || e.matiere_id == m))
                .ok_or_else(|| {
                    ErreurDemo::Ecriture(format!(
                        "pas d'enseignement pour {} ({}) chez le professeur {pers}",
                        cible[i], mat[i]
                    ))
                })?;
            let jour_eval = date(jour[i])?;
            if !existantes.contains_key(&cours.cours_id) {
                let mut vues = Vec::new();
                let periodes = v
                    .ent
                    .eva_v3_periodes_for_actor(v.etab, c.user, &c.role, cours.cours_id, v.jour)
                    .await
                    .map_err(etape("périodes du cours"))?;
                for p in periodes {
                    let g = v
                        .ent
                        .eva_v3_grille_for_actor(
                            v.etab,
                            c.user,
                            &c.role,
                            cours.cours_id,
                            p.id,
                            v.jour,
                            v.maintenant,
                        )
                        .await
                        .map_err(etape("grille"))?;
                    vues.extend(g.evaluations.into_iter().map(|e| (e.titre, e.date_eval)));
                }
                existantes.insert(cours.cours_id, vues);
            }
            if existantes[&cours.cours_id]
                .iter()
                .any(|(t, d)| t == titre[i] && *d == jour_eval)
            {
                continue;
            }
            let col = v
                .ent
                .eva_v3_creer_evaluation_for_actor(
                    v.etab,
                    c.user,
                    &c.role,
                    v.jour,
                    v.maintenant,
                    &CreerEvaluationV3Body {
                        cours_id: cours.cours_id,
                        titre: titre[i].into(),
                        date_eval: jour_eval,
                        bareme_m: (bareme[i].parse::<f64>().unwrap_or(20.0) * 1000.0).round()
                            as i64,
                        coef_m: (coef[i].parse::<f64>().unwrap_or(1.0) * 1000.0).round() as i64,
                        comptage: None,
                        hors_bareme_autorise: false,
                        sous_matiere_id: None,
                        restreinte_a: vec![],
                        publication: None,
                        publication_prevue_le: None,
                        annoncee: false,
                    },
                )
                .await
                .map_err(etape("évaluation"))?;
            if let Some(l) = existantes.get_mut(&cours.cours_id) {
                l.push((titre[i].to_string(), jour_eval));
            }
            crees += 1;
            let mut cellules = Vec::new();
            for &k in notes_de.get(id[i]).map(Vec::as_slice).unwrap_or(&[]) {
                let Some(eleve) = v.eleve(n_eleve[k]) else {
                    continue;
                };
                let texte = if n_statut[k] == "absent" {
                    "abs".to_string()
                } else {
                    n_val[k].to_string()
                };
                cellules.push(CelluleSaisieDto {
                    evaluation_id: col.id,
                    eleve_id: eleve,
                    texte,
                    version_attendue: None,
                    motif: None,
                });
            }
            if cellules.is_empty() {
                continue;
            }
            let r = v
                .ent
                .eva_v3_saisir_lot_for_actor(
                    v.etab,
                    c.user,
                    &c.role,
                    v.jour,
                    &SaisieLotBody {
                        cours_id: cours.cours_id,
                        cellules,
                        origine: Some("import".into()),
                    },
                )
                .await
                .map_err(etape("saisie des notes"))?;
            ecrites += r.cellules.iter().filter(|x| x.issue == "ecrit").count();
            if let Some(refus) = r
                .cellules
                .iter()
                .find(|x| x.issue == "refuse" || x.issue == "conflit")
            {
                return Err(ErreurDemo::Ecriture(format!(
                    "note refusée : {:?}",
                    refus.message
                )));
            }
        }
        Ok::<(usize, usize), ErreurDemo>((crees, ecrites))
    };
    let mut flux = futures_util::stream::iter(comptes)
        .map(travail)
        .buffer_unordered(parallelisme());
    let (mut crees, mut ecrites) = (0, 0);
    while let Some(r) = flux.next().await {
        let (c, e) = r?;
        crees += c;
        ecrites += e;
    }
    Ok((crees, ecrites))
}

/// Code de motif d'absence connu de l'ENT pour un motif du jeu (le jeu en emploie de plus fins).
fn motif_absence(motif: &str) -> &'static str {
    match motif {
        "maladie" | "rendez_vous_medical" => "maladie",
        "evenement_familial" => "familial",
        "transport" => "autre",
        _ => "appel",
    }
}

fn libelle_retard(motif: &str) -> Option<String> {
    match motif {
        "reveil" => Some("Réveil tardif".into()),
        "transport" => Some("Transport".into()),
        "" => None,
        autre => Some(autre.replace('_', " ")),
    }
}

/// Absences (fichier 19) et retards (fichier 20), saisis par la vie scolaire (CPE) : une absence par élève et par jour,
/// justifiée, refusée ou laissée à traiter selon le jeu ; retards avec leur durée. Retourne (absences, retards) créés.
pub async fn charger_absences_retards(v: &mut Vie<'_>) -> Result<(usize, usize), ErreurDemo> {
    let cpe = v
        .personnel_par_fonction("CPE collège")
        .ok_or(ErreurDemo::Ecriture("pas de CPE dans le jeu".into()))?;
    let cpe = v.personnel(&cpe).await?;

    let mut crees_a = 0;
    let abs = v
        .jeu
        .tables
        .get("19_absences")
        .ok_or(ErreurDemo::Lecture("19_absences".into()))?;
    let (eleve, jour, motif, statut) = (
        abs.colonne("eleve_id"),
        abs.colonne("date"),
        abs.colonne("motif"),
        abs.colonne("statut_justification"),
    );
    let mut par_eleve: BTreeMap<Uuid, Vec<(NaiveDate, &str, &str)>> = BTreeMap::new();
    for i in 0..eleve.len() {
        let Some(e) = v.eleve(eleve[i]) else { continue };
        par_eleve
            .entry(e)
            .or_default()
            .push((date(jour[i])?, motif[i], statut[i]));
    }
    for (e, lignes) in par_eleve {
        let existantes = v
            .ent
            .list_absences_eleve(v.etab, e)
            .await
            .map_err(etape("absences existantes"))?;
        let mut vus: Vec<NaiveDate> = existantes.iter().map(|a| a.debut).collect();
        for (jr, mo, st) in lignes {
            if vus.contains(&jr) {
                continue;
            }
            vus.push(jr);
            let a = v
                .ent
                .declare_absence(domain_eleve::DeclareAbsence {
                    etablissement_id: v.etab,
                    eleve_id: e,
                    debut: jr,
                    fin: jr,
                    motif: motif_absence(mo).into(),
                    actor_user_id: Some(cpe.user.to_string()),
                })
                .await
                .map_err(etape("absence"))?;
            match st {
                "justifiee" => {
                    v.ent
                        .accepter_justificatif_for_actor(
                            v.etab,
                            cpe.user,
                            &cpe.role,
                            a.id,
                            Some("Justificatif reçu".into()),
                        )
                        .await
                        .map_err(etape("justification d'absence"))?;
                }
                "non_justifiee" => {
                    v.ent
                        .refuser_justificatif_for_actor(
                            v.etab,
                            cpe.user,
                            &cpe.role,
                            a.id,
                            Some("Aucun justificatif fourni".into()),
                        )
                        .await
                        .map_err(etape("refus de justification"))?;
                }
                _ => {}
            }
            crees_a += 1;
        }
    }

    let mut crees_r = 0;
    let ret = v
        .jeu
        .tables
        .get("20_retards")
        .ok_or(ErreurDemo::Lecture("20_retards".into()))?;
    let (eleve, jour, minutes, motif) = (
        ret.colonne("eleve_id"),
        ret.colonne("date"),
        ret.colonne("minutes"),
        ret.colonne("motif"),
    );
    type LigneRetard = (NaiveDate, Option<i32>, Option<String>);
    let mut par_eleve: BTreeMap<Uuid, Vec<LigneRetard>> = BTreeMap::new();
    for i in 0..eleve.len() {
        let Some(e) = v.eleve(eleve[i]) else { continue };
        par_eleve.entry(e).or_default().push((
            date(jour[i])?,
            minutes[i].parse().ok(),
            libelle_retard(motif[i]),
        ));
    }
    for (e, lignes) in par_eleve {
        let existants = v
            .ent
            .list_retards_eleve_for_actor(v.etab, cpe.user, &cpe.role, e, 500)
            .await
            .map_err(etape("retards existants"))?;
        let mut vus: Vec<NaiveDate> = existants.iter().map(|r| r.jour).collect();
        for (jr, mi, mo) in lignes {
            if vus.contains(&jr) {
                continue;
            }
            vus.push(jr);
            v.ent
                .declarer_retard_for_actor(
                    &cpe.role,
                    ent_db::DeclarerRetard {
                        etablissement_id: v.etab,
                        eleve_id: e,
                        jour: jr,
                        minutes: mi,
                        motif: mo,
                        source_appel_id: None,
                        actor_user_id: Some(cpe.user),
                    },
                )
                .await
                .map_err(etape("retard"))?;
            crees_r += 1;
        }
    }
    Ok((crees_a, crees_r))
}

/// Appréciations de cours du trimestre 1 (fichier 17), écrites et validées par le professeur qui a évalué l'élève dans la
/// matière (retrouvé par les notes du fichier 16). Rejouable : une appréciation déjà écrite est laissée telle quelle.
/// Retourne le nombre d'appréciations écrites.
pub async fn charger_appreciations(v: &mut Vie<'_>) -> Result<usize, ErreurDemo> {
    use ent_types::evaluations_v6::SaisirAppreciationBody;
    let (Some(evals), Some(notes), Some(apps)) = (
        v.jeu.tables.get("15_evaluations"),
        v.jeu.tables.get("16_notes"),
        v.jeu.tables.get("17_appreciations_T1"),
    ) else {
        return Ok(0);
    };
    let matieres: BTreeMap<String, Uuid> = v
        .ent
        .list_matieres(v.etab)
        .await
        .map_err(etape("matières"))?
        .into_iter()
        .map(|m| (m.code, m.id))
        .collect();
    let (e_id, e_cible, e_mat, e_prof) = (
        evals.colonne("id"),
        evals.colonne("cible"),
        evals.colonne("matiere"),
        evals.colonne("enseignant_id"),
    );
    let eval_de: BTreeMap<&str, usize> = e_id.iter().enumerate().map(|(i, e)| (*e, i)).collect();
    // (élève, matière) → (professeur, cible) d'après les notes.
    let (n_eval, n_eleve) = (notes.colonne("evaluation_id"), notes.colonne("eleve_id"));
    let mut qui: BTreeMap<(&str, &str), (&str, &str)> = BTreeMap::new();
    for k in 0..n_eval.len() {
        if let Some(&i) = eval_de.get(n_eval[k]) {
            qui.entry((n_eleve[k], e_mat[i]))
                .or_insert((e_prof[i], e_cible[i]));
        }
    }
    let (a_eleve, a_mat, a_texte) = (
        apps.colonne("eleve_id"),
        apps.colonne("matiere"),
        apps.colonne("appreciation"),
    );
    // Par défaut, les trois matières principales de chaque élève ; `SCOLIA_DEMO_APPRECIATIONS=toutes` charge tout le
    // fichier (la saisie sans avertissements et les professeurs en parallèle ramènent cela à quelques minutes).
    let toutes = std::env::var("SCOLIA_DEMO_APPRECIATIONS").is_ok_and(|x| x == "toutes");
    const PRINCIPALES: [&str; 3] = ["FR", "MA", "HG"];
    let mut par_prof: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for i in 0..a_eleve.len() {
        if !toutes && !PRINCIPALES.contains(&a_mat[i]) {
            continue;
        }
        if let Some((prof, _)) = qui.get(&(a_eleve[i], a_mat[i])) {
            par_prof.entry(prof).or_default().push(i);
        }
    }
    // Connexions d'abord (une par professeur, mises en cache), puis écritures : professeurs en parallèle (chacun écrit
    // dans ses propres cours), chaque appréciation passant par le même service que l'écran de saisie.
    let mut comptes = Vec::new();
    for (pers, lignes) in par_prof {
        comptes.push((v.personnel(pers).await?, lignes));
    }
    let (v, matieres, qui) = (&*v, &matieres, &qui);
    let (a_eleve, a_mat, a_texte) = (&a_eleve, &a_mat, &a_texte);
    let travail = move |(c, lignes): (Compte, Vec<usize>)| async move {
        let ens = v
            .ent
            .eva_v3_enseignements_for_actor(v.etab, c.user, &c.role, v.jour)
            .await
            .map_err(etape("enseignements"))?;
        let mut ecrites = 0;
        let mut periode_t1: BTreeMap<Uuid, Uuid> = BTreeMap::new();
        for i in lignes {
            let (_, cible) = qui[&(a_eleve[i], a_mat[i])];
            let base = a_mat[i].strip_suffix("_SPE").unwrap_or(a_mat[i]);
            let m = matieres.get(base).copied();
            let Some(cours) = ens
                .iter()
                .find(|e| e.cible_code == cible && (m.is_none() || e.matiere_id == m))
            else {
                continue;
            };
            let Some(eleve) = v.eleve(a_eleve[i]) else {
                continue;
            };
            if !periode_t1.contains_key(&cours.cours_id) {
                let ps = v
                    .ent
                    .eva_v3_periodes_for_actor(v.etab, c.user, &c.role, cours.cours_id, v.jour)
                    .await
                    .map_err(etape("périodes du cours"))?;
                let Some(p) = ps.iter().find(|p| p.code == "T1") else {
                    continue;
                };
                periode_t1.insert(cours.cours_id, p.id);
            }
            // Sans les avertissements de cohérence du texte : ils ne servent qu'à l'écran de saisie.
            let res = v
                .ent
                .eva_v6_saisir_sans_controles_for_actor(
                    v.etab,
                    c.user,
                    &c.role,
                    v.jour,
                    &SaisirAppreciationBody {
                        periode_id: periode_t1[&cours.cours_id],
                        eleve_id: eleve,
                        type_appreciation: "cours".into(),
                        cours_id: Some(cours.cours_id),
                        texte: a_texte[i].into(),
                        valider: true,
                        version_attendue: None,
                        motif_correction: None,
                    },
                )
                .await;
            match res {
                Ok(_) => ecrites += 1,
                // Déjà écrite par un chargement précédent : on la laisse.
                Err(ent_db::EntDbError::ConflitDossier(m)) if m.contains("relisez") => {}
                Err(e) => return Err(etape::<ent_db::EntDbError>("appréciation")(e)),
            }
        }
        Ok::<usize, ErreurDemo>(ecrites)
    };
    let mut flux = futures_util::stream::iter(comptes)
        .map(travail)
        .buffer_unordered(parallelisme());
    let mut ecrites = 0;
    while let Some(r) = flux.next().await {
        ecrites += r?;
    }
    Ok(ecrites)
}

/// Conseils de classe du trimestre 1 (fichier 18) : pour chaque classe, le professeur principal décide pour chacun de ses
/// élèves (mention du jeu, appréciation générale). Le conseil de la classe est repris s'il existe, sinon créé. Rejouable
/// (une décision est réécrite à l'identique). Retourne (conseils créés, décisions écrites).
pub async fn charger_conseils_t1(v: &mut Vie<'_>) -> Result<(usize, usize), ErreurDemo> {
    use ent_types::evaluations::{CreerConseilBody, DecisionConseilBody};
    let Some(dec) = v.jeu.tables.get("18_conseil_de_classe_T1") else {
        return Ok((0, 0));
    };
    let ctx = crate::charger_modules::contexte(v.ent, v.jeu, v.etab).await?;
    let t1 = v
        .ent
        .list_note_periodes(v.etab)
        .await
        .map_err(etape("périodes de notes"))?
        .into_iter()
        .find(|p| p.code == "T1")
        .ok_or(ErreurDemo::Ecriture("période T1 absente".into()))?;
    let el = v
        .jeu
        .tables
        .get("11_eleves")
        .ok_or(ErreurDemo::Lecture("11_eleves".into()))?;
    let (e_id, e_cl) = (el.colonne("id"), el.colonne("classe"));
    let classe_de: BTreeMap<&str, &str> = e_id.iter().copied().zip(e_cl.iter().copied()).collect();
    let ens = v
        .jeu
        .tables
        .get("08_enseignements")
        .ok_or(ErreurDemo::Lecture("08_enseignements".into()))?;
    let (s_cl, s_pp, s_ens) = (
        ens.colonne("classe"),
        ens.colonne("professeur_principal"),
        ens.colonne("enseignant_id"),
    );
    let pp_de: BTreeMap<&str, &str> = (0..s_cl.len())
        .filter(|&i| s_pp[i] == "1")
        .map(|i| (s_cl[i], s_ens[i]))
        .collect();

    let (d_el, d_mention) = (dec.colonne("eleve_id"), dec.colonne("decision"));
    let mut par_classe: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for i in 0..d_el.len() {
        if let Some(cl) = classe_de.get(d_el[i]) {
            par_classe.entry(cl).or_default().push(i);
        }
    }
    let (mut conseils, mut decisions) = (0, 0);
    for (cl, lignes) in par_classe {
        let (Some(&classe), Some(pp)) = (ctx.classes.get(cl), pp_de.get(cl)) else {
            continue;
        };
        let c = v.personnel(pp).await?;
        let existants = v
            .ent
            .conseils_eva_for_actor(v.etab, c.user, &c.role, Some(classe))
            .await
            .map_err(etape("conseils existants"))?;
        let conseil = match existants.into_iter().find(|x| x.periode_id == Some(t1.id)) {
            Some(x) => x,
            None => {
                conseils += 1;
                v.ent
                    .creer_conseil_eva_for_actor(
                        v.etab,
                        c.user,
                        &c.role,
                        &CreerConseilBody {
                            classe_id: classe,
                            periode_id: t1.id,
                            jour: NaiveDate::from_ymd_opt(2026, 12, 15).unwrap_or(v.jour),
                            heure: chrono::NaiveTime::from_hms_opt(17, 0, 0).unwrap_or_default(),
                            lieu: "Salle des professeurs".into(),
                        },
                    )
                    .await
                    .map_err(etape("conseil de classe"))?
            }
        };
        for i in lignes {
            let Some(eleve) = v.eleve(d_el[i]) else {
                continue;
            };
            let (mention, texte) = match d_mention[i] {
                "felicitations" => (
                    "felicitations",
                    "Félicitations du conseil : résultats remarquables.",
                ),
                "compliments" => (
                    "complement",
                    "Compliments du conseil : de très bons résultats, à poursuivre.",
                ),
                "encouragements" => (
                    "encouragements",
                    "Encouragements du conseil : des progrès à confirmer.",
                ),
                "mise_en_garde_travail" => (
                    "mise_en_garde_travail",
                    "Mise en garde sur le travail : un effort plus régulier est attendu.",
                ),
                _ => ("aucune", "Trimestre correct, sans mention particulière."),
            };
            v.ent
                .decider_conseil_eva_for_actor(
                    v.etab,
                    c.user,
                    &c.role,
                    conseil.id,
                    &DecisionConseilBody {
                        eleve_id: eleve,
                        appreciation: texte.into(),
                        mention: Some(mention.into()),
                        decision_code: None,
                        avis_orientation: None,
                    },
                )
                .await
                .map_err(etape("décision du conseil"))?;
            decisions += 1;
        }
    }
    Ok((conseils, decisions))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motifs_du_jeu_ramenes_aux_motifs_de_l_ent() {
        assert_eq!(motif_absence("maladie"), "maladie");
        assert_eq!(motif_absence("rendez_vous_medical"), "maladie");
        assert_eq!(motif_absence("evenement_familial"), "familial");
        assert_eq!(motif_absence("transport"), "autre");
        assert_eq!(motif_absence(""), "appel");
    }

    #[test]
    fn libelles_de_retard() {
        assert_eq!(libelle_retard("reveil").as_deref(), Some("Réveil tardif"));
        assert_eq!(libelle_retard(""), None);
        assert_eq!(
            libelle_retard("rendez_vous").as_deref(),
            Some("rendez vous")
        );
    }

    #[test]
    fn date_du_jeu() {
        assert!(date("2026-12-04").is_ok());
        assert!(date("04/12/2026").is_err());
    }
}
