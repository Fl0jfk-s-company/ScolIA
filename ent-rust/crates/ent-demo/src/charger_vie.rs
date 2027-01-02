//! Paliers de la vie scolaire du jeu de démonstration (fichiers 15 à 35 du générateur) : évaluations et notes,
//! appréciations, conseils de classe, absences et retards.
//!
//! Chaque palier **agit comme la personne qui le ferait vraiment** (le professeur pour ses évaluations, la vie scolaire
//! pour les absences…) : il se connecte avec le compte du jeu (fichier 14) et passe par les services métier, qui posent
//! journal, historique et droits. Les identifiants du jeu ne sont pas conservés : élèves retrouvés par leur numéro
//! interne (badge), évaluations par (cours, titre, date). Chaque palier est rejouable.

#![allow(clippy::needless_range_loop, clippy::map_entry)]

use crate::{ErreurDemo, Jeu};
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use ent_db::AppelStatut;
use ent_db::PgEnt;
use std::collections::{BTreeMap, BTreeSet};
use uuid::Uuid;

pub(crate) fn etape<E: std::fmt::Display>(nom: &'static str) -> impl FnOnce(E) -> ErreurDemo {
    move |e| ErreurDemo::Ecriture(format!("{nom} : {e}"))
}

pub(crate) fn date(v: &str) -> Result<NaiveDate, ErreurDemo> {
    NaiveDate::parse_from_str(v, "%Y-%m-%d")
        .map_err(|e| ErreurDemo::Ecriture(format!("date « {v} » : {e}")))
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
    let (mut crees, mut ecrites) = (0, 0);
    for (pers, lignes) in par_prof {
        let c = v.personnel(pers).await?;
        let ens = v
            .ent
            .eva_v3_enseignements_for_actor(v.etab, c.user, &c.role, v.jour)
            .await
            .map_err(etape("enseignements"))?;
        // Grille déjà vue par (cours, période) : titres et dates des évaluations existantes.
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
            let refus_saisie = r
                .cellules
                .iter()
                .find(|x| x.issue == "refuse" || x.issue == "conflit");
            if let Some(refus) = refus_saisie {
                return Err(ErreurDemo::Ecriture(format!(
                    "note refusée : {:?}",
                    refus.message
                )));
            }
            // Publiée aussitôt : sans cela ni les familles ni les élèves ne voient de note.
            v.ent
                .eva_v3_publier_for_actor(
                    v.etab,
                    c.user,
                    &c.role,
                    v.jour,
                    v.maintenant,
                    col.id,
                    &ent_types::evaluations_v3::PublierV3Body {
                        action: "maintenant".into(),
                        prevue_le: None,
                        prevue_locale: None,
                        motif: None,
                    },
                )
                .await
                .map_err(etape("publication de l'évaluation"))?;
        }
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

/// Instruit les absences comme le ferait la vie scolaire à l'écran : l'épisode de chaque absence est qualifié, ce qui pose
/// le libellé vu par la famille (« Absence excusée », « Motif non retenu ») et le statut de l'ancien circuit.
async fn instruire_absences(
    v: &Vie<'_>,
    cpe: &Compte,
    a_instruire: BTreeMap<Uuid, BTreeMap<NaiveDate, bool>>,
) -> Result<(), ErreurDemo> {
    use ent_db::{FiltreEpisodes, QualifierEpisode};
    let Some((&premier, jours)) = a_instruire.iter().next() else {
        return Ok(());
    };
    let jr = jours.keys().next().copied().unwrap_or(v.jour);
    // Le décompte donne leur épisode aux absences déclarées à la journée (une fois pour tout l'établissement).
    v.ent
        .decompte_eleve_explique_for_actor(v.etab, cpe.user, &cpe.role, premier, jr, jr)
        .await
        .map_err(etape("épisodes d'absence"))?;
    for (e, mut jours) in a_instruire {
        let episodes = v
            .ent
            .episodes_for_actor(
                v.etab,
                cpe.user,
                &cpe.role,
                FiltreEpisodes {
                    eleve_id: Some(e),
                    depuis: None,
                    jusqu_au: None,
                    etat: Some("a_qualifier".into()),
                    nature_code: None,
                    avec_justificatif: None,
                    source: None,
                    tous_niveaux: None,
                    limite: Some(500),
                },
            )
            .await
            .map_err(etape("épisodes à qualifier"))?;
        // Des appels peuvent avoir découpé la journée en plusieurs épisodes : ils sont tous qualifiés, sinon l'absence
        // resterait « à traiter ».
        let mut traites: BTreeSet<NaiveDate> = BTreeSet::new();
        for ep in episodes {
            let Some(&justifiee) = jours.get(&ep.jour_debut) else {
                continue;
            };
            traites.insert(ep.jour_debut);
            v.ent
                .qualifier_episode_for_actor(
                    v.etab,
                    cpe.user,
                    &cpe.role,
                    ep.id,
                    QualifierEpisode {
                        qualification: if justifiee {
                            "excuse_valable"
                        } else {
                            "non_valable"
                        }
                        .into(),
                        version: ep.version,
                        nature_code: None,
                        motif_id: None,
                        libelle_famille_code: None,
                        note_interne: Some(
                            if justifiee {
                                "Justificatif reçu"
                            } else {
                                "Aucun justificatif fourni"
                            }
                            .into(),
                        ),
                        proposition_id: None,
                    },
                )
                .await
                .map_err(etape("qualification d'absence"))?;
        }
        jours.retain(|jour, _| !traites.contains(jour));
        if !jours.is_empty() {
            return Err(ErreurDemo::Ecriture(format!(
                "{} absence(s) sans épisode à qualifier",
                jours.len()
            )));
        }
    }
    Ok(())
}

/// Rang (dans la journée, séances triées par heure) des séances laissées sans appel : le dernier jour de cours, puis le
/// précédent. La vie scolaire a ainsi quelques « appels non faits » à relancer, sans que toute l'année soit en alerte.
const SANS_APPEL: [&[usize]; 2] = [&[4, 57, 101], &[12, 80]];

/// Une absence du jeu couvre la séance si celle-ci commence dans sa plage horaire.
fn couvre(plage: &(NaiveTime, NaiveTime), debut_seance: NaiveTime) -> bool {
    plage.0 <= debut_seance && debut_seance < plage.1
}

fn heure(v: &str) -> Result<NaiveTime, ErreurDemo> {
    NaiveTime::parse_from_str(v, "%H:%M").map_err(|_| ErreurDemo::Lecture(format!("heure « {v} »")))
}

/// Compte du professeur de démonstration (celui des scénarios), s'il est dans le jeu.
const PROF_DE_DEMONSTRATION: &str = "martin.chevalier@";

async fn prof_de_demonstration(v: &Vie<'_>) -> Result<Option<Uuid>, ErreurDemo> {
    let Some(comptes) = v.jeu.tables.get("14_comptes") else {
        return Ok(None);
    };
    let (mail, mdp) = (comptes.colonne("courriel"), comptes.colonne("mot_de_passe_demo"));
    let Some(i) = mail.iter().position(|m| m.starts_with(PROF_DE_DEMONSTRATION)) else {
        return Ok(None);
    };
    let session = v
        .ent
        .login(mail[i], mdp[i], v.etab)
        .await
        .map_err(etape("connexion du professeur de démonstration"))?;
    Ok(Some(session.user_id))
}

/// Appels des séances passées, faits par le professeur de chaque séance depuis la rentrée jusqu'à la veille : les absents
/// du fichier 19 aux séances de leur plage, les retards sans motif du fichier 20 à la séance d'arrivée (ceux qui ont un
/// motif restent saisis par la vie scolaire), présents les autres. Aucun appel les jours sans cours. Rejouable : un appel
/// déjà fait est laissé tel quel. Retourne le nombre d'appels faits.
async fn charger_appels(v: &Vie<'_>) -> Result<usize, ErreurDemo> {
    use ent_db::{SaisieLigne, ValidationAppel};

    let mut absents: BTreeMap<(NaiveDate, Uuid), (NaiveTime, NaiveTime)> = BTreeMap::new();
    let abs = v
        .jeu
        .tables
        .get("19_absences")
        .ok_or(ErreurDemo::Lecture("19_absences".into()))?;
    let (eleve, jour, debut, fin) = (
        abs.colonne("eleve_id"),
        abs.colonne("date"),
        abs.colonne("debut"),
        abs.colonne("fin"),
    );
    for i in 0..eleve.len() {
        if let Some(e) = v.eleve(eleve[i]) {
            absents.insert((date(jour[i])?, e), (heure(debut[i])?, heure(fin[i])?));
        }
    }
    let mut retards: BTreeMap<(NaiveDate, Uuid), (NaiveTime, i32)> = BTreeMap::new();
    let ret = v
        .jeu
        .tables
        .get("20_retards")
        .ok_or(ErreurDemo::Lecture("20_retards".into()))?;
    let (eleve, jour, h, minutes, motif) = (
        ret.colonne("eleve_id"),
        ret.colonne("date"),
        ret.colonne("heure"),
        ret.colonne("minutes"),
        ret.colonne("motif"),
    );
    for i in 0..eleve.len() {
        let (Some(e), Ok(m)) = (v.eleve(eleve[i]), minutes[i].parse()) else {
            continue;
        };
        if motif[i].is_empty() {
            retards.insert((date(jour[i])?, e), (heure(h[i])?, m));
        }
    }

    let rentree = v
        .jeu
        .tables
        .get("02_annees_periodes")
        .and_then(|t| t.colonne("debut").first().copied())
        .ok_or(ErreurDemo::Lecture("02_annees_periodes".into()))
        .and_then(date)?;
    let aujourdhui = v
        .ent
        .aujourdhui_etablissement(v.etab)
        .await
        .map_err(etape("jour de l'établissement"))?;

    // Le professeur de démonstration garde un appel à faire sur le dernier jour de cours : pendant des vacances, la
    // démonstration ouvre `/web/appel?jour=<ce jour>` et fait l'appel en direct, avec le comportement normal de l'ENT.
    let mut a_laisser = prof_de_demonstration(v).await?;

    // Jours de cours passés, du plus récent au plus ancien : les deux premiers gardent des séances sans appel.
    let mut jours_de_cours = 0;
    let mut faits = 0;
    let mut jr = aujourdhui;
    while let Some(veille) = jr.pred_opt().filter(|j| *j >= rentree) {
        jr = veille;
        let mut seances = v
            .ent
            .seances_du_jour(v.etab, jr)
            .await
            .map_err(etape("séances du jour"))?;
        if seances.is_empty() {
            continue;
        }
        seances.sort_by(|a, b| {
            (a.heure_debut, &a.classe, a.seance_ref).cmp(&(b.heure_debut, &b.classe, b.seance_ref))
        });
        let sans: &[usize] = SANS_APPEL.get(jours_de_cours).copied().unwrap_or(&[]);
        jours_de_cours += 1;
        for (rang, s) in seances.iter().enumerate() {
            if sans.contains(&rang) {
                continue;
            }
            if jours_de_cours == 1 && a_laisser == Some(s.prof_user_id) {
                a_laisser = None;
                continue;
            }
            let (appel, lignes) = v
                .ent
                .ouvrir_appel(v.etab, s.seance_ref, jr, s.prof_user_id, "prof")
                .await
                .map_err(etape("ouverture d'appel"))?;
            if appel.statut != AppelStatut::Ouvert {
                continue;
            }
            for l in &lignes {
                let cle = (jr, l.eleve_id);
                let saisie = if absents.get(&cle).is_some_and(|p| couvre(p, s.heure_debut)) {
                    Some(("absent", None))
                } else if retards.get(&cle).is_some_and(|(h, _)| *h == s.heure_debut) {
                    retards.get(&cle).map(|(_, m)| ("retard", Some(*m)))
                } else {
                    None
                };
                let Some((etat, minutes)) = saisie else {
                    continue;
                };
                v.ent
                    .pointer_ligne_v2(
                        v.etab,
                        appel.id,
                        l.eleve_id,
                        s.prof_user_id,
                        "prof",
                        SaisieLigne {
                            etat: etat.into(),
                            minutes,
                            lieu_code: None,
                        },
                        "web",
                    )
                    .await
                    .map_err(etape("pointage"))?;
            }
            v.ent
                .valider_appel_v2(
                    v.etab,
                    appel.id,
                    s.prof_user_id,
                    "prof",
                    ValidationAppel {
                        confirme_non_pointes: true,
                        canal: None,
                    },
                )
                .await
                .map_err(etape("validation d'appel"))?;
            faits += 1;
        }
    }
    Ok(faits)
}

/// Absences (fichier 19) et retards (fichier 20), saisis par la vie scolaire (CPE) : une absence par élève et par jour,
/// justifiée, refusée ou laissée à traiter selon le jeu ; retards avec leur durée. Les appels des séances passées sont
/// faits au passage (voir [`charger_appels`]). Retourne (absences, retards, appels) créés.
pub async fn charger_absences_retards(
    v: &mut Vie<'_>,
) -> Result<(usize, usize, usize), ErreurDemo> {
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
    // Élève → (jour, justifiée ?) des absences à instruire.
    let mut a_instruire: BTreeMap<Uuid, BTreeMap<NaiveDate, bool>> = BTreeMap::new();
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
            v.ent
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
                "justifiee" | "non_justifiee" => {
                    a_instruire
                        .entry(e)
                        .or_default()
                        .insert(jr, st == "justifiee");
                }
                _ => {}
            }
            crees_a += 1;
        }
    }
    // Les appels se font entre la déclaration et l'instruction : l'absent d'une séance est rattaché à l'absence encore
    // à traiter du jour, sans doublon.
    let crees_appels = charger_appels(v).await?;
    instruire_absences(v, &cpe, a_instruire).await?;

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
    Ok((crees_a, crees_r, crees_appels))
}

/// Trimestre 1 déjà clôturé par un chargement précédent (un conseil du T1 est « tenu ») : appréciations et décisions sont
/// alors complètes (la clôture vient après elles) et la saisie est fermée, un rejeu les laisse telles quelles.
async fn trimestre1_clos(v: &Vie<'_>) -> Result<bool, ErreurDemo> {
    let t1 = v
        .ent
        .list_note_periodes(v.etab)
        .await
        .map_err(etape("périodes de notes"))?
        .into_iter()
        .find(|p| p.code == "T1");
    let Some(t1) = t1 else { return Ok(false) };
    let ctx = crate::charger_modules::contexte(v.ent, v.jeu, v.etab).await?;
    for &classe in ctx.classes.values() {
        let conseils = v
            .ent
            .conseils_eva_for_actor(v.etab, v.admin, "admin", Some(classe))
            .await
            .map_err(etape("conseils de la classe"))?;
        if conseils
            .iter()
            .any(|c| c.periode_id == Some(t1.id) && c.statut == "tenu")
        {
            return Ok(true);
        }
    }
    Ok(false)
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
    if trimestre1_clos(v).await? {
        return Ok(0);
    }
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
    // Chaque saisie recalcule les moyennes de la classe (≈ 0,5 s) : par défaut, les trois matières principales de chaque
    // élève ; `SCOLIA_DEMO_APPRECIATIONS=toutes` charge tout le fichier (une heure environ).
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
    let mut ecrites = 0;
    for (pers, lignes) in par_prof {
        let c = v.personnel(pers).await?;
        let ens = v
            .ent
            .eva_v3_enseignements_for_actor(v.etab, c.user, &c.role, v.jour)
            .await
            .map_err(etape("enseignements"))?;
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
            let res = v
                .ent
                .eva_v6_saisir_for_actor(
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
    if trimestre1_clos(v).await? {
        return Ok((0, 0));
    }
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
    // Date, heure et salle du conseil : les mêmes que dans le module conseils (fichier 18c).
    let mut seance_de: BTreeMap<&str, (NaiveDate, chrono::NaiveTime, &str)> = BTreeMap::new();
    if let Some(s) = v.jeu.tables.get("18c_conseils_seances") {
        let (cl, per, deb, salle) = (
            s.colonne("classe"),
            s.colonne("periode"),
            s.colonne("debut"),
            s.colonne("salle"),
        );
        for i in 0..cl.len() {
            if per[i] != "T1" {
                continue;
            }
            let Ok(d) = chrono::NaiveDateTime::parse_from_str(deb[i], "%Y-%m-%dT%H:%M:%S") else {
                continue;
            };
            seance_de.insert(cl[i], (d.date(), d.time(), salle[i]));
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
                            jour: seance_de.get(cl).map_or(v.jour, |s| s.0),
                            heure: seance_de.get(cl).map_or_else(
                                || chrono::NaiveTime::from_hms_opt(17, 0, 0).unwrap_or_default(),
                                |s| s.1,
                            ),
                            lieu: seance_de.get(cl).map_or_else(
                                || "Salle des professeurs".into(),
                                |s| format!("Salle {}", s.2),
                            ),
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

/// Clôture du trimestre 1, comme la direction le ferait après les conseils : chaque conseil passe à « tenu », la période est
/// fermée, les bulletins sont générés puis publiés aux familles. Rejouable (un conseil tenu et un bulletin inchangé sont
/// laissés tels quels). Retourne (conseils tenus, bulletins publiés).
pub async fn charger_cloture_t1(v: &mut Vie<'_>) -> Result<(usize, usize), ErreurDemo> {
    use ent_types::evaluations::{GenererBulletinsBody, PublierBulletinsBody};
    if !v.jeu.tables.contains_key("18_conseil_de_classe_T1") {
        return Ok((0, 0));
    }
    let ctx = crate::charger_modules::contexte(v.ent, v.jeu, v.etab).await?;
    let t1 = v
        .ent
        .list_note_periodes(v.etab)
        .await
        .map_err(etape("périodes de notes"))?
        .into_iter()
        .find(|p| p.code == "T1")
        .ok_or(ErreurDemo::Ecriture("période T1 absente".into()))?;
    let mut tenus = 0;
    let mut classes = Vec::new();
    for &classe in ctx.classes.values() {
        let conseils = v
            .ent
            .conseils_eva_for_actor(v.etab, v.admin, "admin", Some(classe))
            .await
            .map_err(etape("conseils de la classe"))?;
        let Some(c) = conseils.into_iter().find(|c| c.periode_id == Some(t1.id)) else {
            continue;
        };
        if c.statut != "tenu" {
            v.ent
                .tenir_conseil_classe_for_actor(v.etab, "admin", c.id, v.admin)
                .await
                .map_err(etape("conseil tenu"))?;
            tenus += 1;
        }
        classes.push(classe);
    }
    if classes.is_empty() {
        return Ok((tenus, 0));
    }
    if t1.statut != domain_eleve::NotePeriodeStatut::Fermee {
        v.ent
            .set_note_periode_statut(
                v.etab,
                t1.id,
                domain_eleve::NotePeriodeStatut::Fermee,
                Some(v.admin.to_string()),
            )
            .await
            .map_err(etape("fermeture du trimestre"))?;
    }
    let mut publies = 0;
    for classe in classes {
        // Rejeu : une classe dont les bulletins sont publiés n'en reçoit pas une seconde version.
        let deja = v
            .ent
            .bulletins_classe_for_actor(v.etab, v.admin, "admin", classe, t1.id)
            .await
            .map_err(etape("bulletins de la classe"))?;
        if deja.iter().any(|b| b.statut == "publie") {
            continue;
        }
        v.ent
            .generer_bulletins_for_actor(
                v.etab,
                v.admin,
                "admin",
                &GenererBulletinsBody {
                    classe_id: classe,
                    periode_id: t1.id,
                    motif: Some("Génération du jeu de démonstration".into()), sans_conseil: true },
            )
            .await
            .map_err(etape("génération des bulletins"))?;
        let r = v
            .ent
            .publier_bulletins_for_actor(
                v.etab,
                v.admin,
                "admin",
                &PublierBulletinsBody {
                    classe_id: classe,
                    periode_id: t1.id,
                },
            )
            .await
            .map_err(etape("publication des bulletins"))?;
        publies += r.bulletins.len();
    }
    Ok((tenus, publies))
}

impl Vie<'_> {
    /// Comptes connectés d'un profil du jeu (`prof`, `famille`…), `n` au plus.
    pub async fn comptes_du_profil(&mut self, profil: &str, n: usize) -> Result<Vec<Compte>, ErreurDemo> {
        let t = self.jeu.tables.get("14_comptes").ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
        let (pro, mel, mdp) = (t.colonne("profil"), t.colonne("courriel"), t.colonne("mot_de_passe_demo"));
        let choisis: Vec<(String, String)> =
            (0..pro.len()).filter(|i| pro[*i] == profil).take(n).map(|i| (mel[i].to_string(), mdp[i].to_string())).collect();
        let mut v = Vec::new();
        for (m, p) in choisis {
            let s = self.ent.login(&m, &p, self.etab).await.map_err(etape("connexion"))?;
            v.push(Compte { user: s.user_id, role: s.role });
        }
        Ok(v)
    }
}

/// Demandes de démonstration : ouvre les démarches par défaut, puis dépose des demandes du personnel et des
/// familles, une fiche santé et sécurité, et une réponse. Rejouable : un demandeur déjà servi n'est pas resservi.
pub async fn charger_demandes(v: &mut Vie<'_>) -> Result<usize, ErreurDemo> {
    use ent_db::demandes::{DepotDemande, Geste, Valeur, ValeurSaisie};
    v.ent.ouvrir_demandes_defaut(v.etab).await.map_err(etape("ouverture des démarches"))?;
    let profs = v.comptes_du_profil("prof", 3).await?;
    let familles = v.comptes_du_profil("famille", 2).await?;
    let secretariat = v.comptes_du_profil("administratif", 5).await?;
    let champ = |code: &str, valeur: Valeur| ValeurSaisie { champ: code.into(), rang: 0, valeur };
    let depot = |nature: &str, objet: &str, texte: &str, valeurs: Vec<ValeurSaisie>| DepotDemande {
        nature_code: nature.into(),
        objet: objet.into(),
        texte: Some(texte.into()),
        valeurs,
        urgence: None,
        eleve_id: None,
        pour_le_compte_de: None,
        canal: None,
        volet: None,
    };
    let mut a_deposer = Vec::new();
    if let Some(p) = profs.first() {
        a_deposer.push((p.clone(), depot(
            "maintenance.intervention",
            "Vidéoprojecteur de la salle 12 en panne",
            "L'image s'éteint après quelques minutes.",
            vec![champ("gravite", Valeur::Code("gene".into()))],
        )));
    }
    if let Some(p) = profs.get(1) {
        a_deposer.push((p.clone(), depot(
            "securite.signalement_rsst",
            "Sol glissant devant le gymnase",
            "Une dalle reste mouillée après la pluie ; un élève a failli tomber.",
            vec![
                champ("date_constat", Valeur::Date(v.jour)),
                champ("lieu", Valeur::Texte("Entrée du gymnase".into())),
                champ("suggestions", Valeur::Texte("Poser un revêtement antidérapant.".into())),
                champ("signe", Valeur::Bool(true)),
            ],
        )));
    }
    if let Some(f) = familles.first() {
        a_deposer.push((f.clone(), depot(
            "secretariat.demande_famille",
            "Changement d'adresse à prendre en compte",
            "Nous déménageons à la fin du mois.",
            vec![],
        )));
    }
    let mut n = 0;
    let mut premiere = None;
    for (compte, d) in a_deposer {
        if !v.ent.mes_demandes_for_actor(v.etab, compte.user).await.map_err(etape("mes demandes"))?.is_empty() {
            continue;
        }
        let src = v
            .ent
            .sources_demandes_for_actor(v.etab, compte.user, &compte.role, Some(&d))
            .await
            .map_err(etape("routage"))?;
        match v.ent.deposer_demande_for_actor(v.etab, compte.user, &compte.role, &src, d).await {
            Ok(e) => {
                n += 1;
                premiere.get_or_insert(e);
            }
            // Un compte sans fiche de personne ou sans droit ne doit pas arrêter le chargement de la démo.
            Err(e) => eprintln!("  demande de démonstration non déposée : {e}"),
        }
    }
    // Le secrétariat ou la maintenance répond à la première : la démo montre un échange.
    if let Some(d) = premiere {
        for s in secretariat {
            let src = v.ent.sources_demandes_for_actor(v.etab, s.user, &s.role, None).await.map_err(etape("files"))?;
            if v.ent.agir_sur_demande_for_actor(v.etab, s.user, &s.role, &src, d.id, d.version, Geste::Prendre).await.is_ok() {
                v.ent
                    .repondre_demande_for_actor(v.etab, s.user, &s.role, &src, d.id, "Bien reçu, un technicien passe jeudi matin.", false, vec![])
                    .await
                    .map_err(etape("réponse"))?;
                break;
            }
        }
    }
    Ok(n)
}

/// Quelques conseils du 1er trimestre vont jusqu'au procès-verbal validé (ceux que le jeu donne « signé ») : sans eux,
/// la démo ne montre ni le procès-verbal ni son versement au registre annuel. Chaque étape passe par le service métier,
/// à la date du conseil, par sa présidence. Rejouable : un conseil déjà sorti de la planification est laissé tel quel.
pub async fn charger_pv_conseils(v: &mut Vie<'_>) -> Result<usize, ErreurDemo> {
    use ent_types::conseils::{ArretEnLotDto, PvSaisieDto};
    let Some(s) = v.jeu.tables.get("18c_conseils_seances") else {
        return Ok(0);
    };
    let (cl, per, pres, pv) = (
        s.colonne("classe"),
        s.colonne("periode"),
        s.colonne("president_id"),
        s.colonne("pv_etat"),
    );
    let el = v.jeu.tables.get("11_eleves").ok_or(ErreurDemo::Lecture("11_eleves".into()))?;
    let (e_id, e_classe) = (el.colonne("id"), el.colonne("classe"));
    let ctx = crate::charger_modules::contexte(v.ent, v.jeu, v.etab).await?;
    let mut faits = 0;
    for i in (0..cl.len()).filter(|&i| per[i] == "T1" && pv[i] == "signe").take(3) {
        let Some(&classe) = ctx.classes.get(cl[i]) else {
            continue;
        };
        let Some(conseil) = v
            .ent
            .lister_conseils_a(v.etab, v.admin, "admin", None, Some(classe))
            .await
            .map_err(etape("conseils de la classe"))?
            .into_iter()
            .find(|c| c.etat == "planifie" && c.debut < v.maintenant)
        else {
            continue;
        };
        let p = v.personnel(pres[i]).await?;
        let (ent, etab, le) = (v.ent, v.etab, conseil.debut + chrono::Duration::minutes(30));
        let eleves: Vec<Uuid> = (0..e_id.len())
            .filter(|&k| e_classe[k] == cl[i])
            .filter_map(|k| v.eleve(e_id[k]))
            .collect();
        let deroulement = async {
            ent.convoquer_conseil_a(etab, p.user, &p.role, conseil.id).await?;
            ent.ouvrir_preparation_a(etab, p.user, &p.role, conseil.id, le).await?;
            ent.ouvrir_seance_a(etab, p.user, &p.role, conseil.id, le).await?;
            ent.arreter_en_lot_a(etab, p.user, &p.role, conseil.id, &ArretEnLotDto { eleve_ids: eleves }, le).await?;
            ent.cloturer_seance_a(etab, p.user, &p.role, conseil.id, le).await?;
            let saisie = PvSaisieDto {
                texte_synthese: Some(format!(
                    "Conseil de classe de {} : trimestre d'installation satisfaisant, travail régulier attendu au suivant.",
                    cl[i]
                )),
                interventions_delegues: Some("Les délégués demandent un meilleur étalement des évaluations.".into()),
            };
            let brouillon = ent.noter_pv_a(etab, p.user, &p.role, conseil.id, &saisie, le).await?;
            ent.valider_pv_a(etab, p.user, &p.role, conseil.id, brouillon.version, le).await
        };
        match deroulement.await {
            Ok(_) => faits += 1,
            Err(e) => eprintln!("procès-verbal du conseil {} non établi : {e}", cl[i]),
        }
    }
    Ok(faits)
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
