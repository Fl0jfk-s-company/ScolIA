//! Semaine de cours des BTS et des prépas, posée dans la version d'emploi du temps de démonstration avant sa
//! publication (voir [`crate::charger::charger_edt`]). Le jeu ne porte ces cours dans aucun fichier : ils sont décrits
//! ici, placés sur les créneaux laissés libres par le secondaire (classe, professeur et salle).

use std::collections::{BTreeMap, BTreeSet};

use ent_db::edt_versions::{NouveauPlacement, PositionPlacement};
use ent_db::structure_cours::CoursSaisie;
use ent_db::{Acteur, CreateMatiere, PgEnt};
use uuid::Uuid;

use crate::{ErreurDemo, Jeu};

/// (matière, heures par semaine, disciplines du secondaire dont les professeurs peuvent l'assurer, préfixe de salle).
type Service = (&'static str, u8, &'static [&'static str], &'static str);

const SIO: &[Service] = &[
    ("INFO", 8, &["SN", "TE"], "I"),
    ("CYBER", 4, &["TE", "SN"], "I"),
    ("CEJM", 4, &["SE", "HG"], "S"),
    ("MA", 3, &["MA"], "S"),
    ("AN", 2, &["AN"], "S"),
    ("FR", 2, &["FR"], "S"),
];
const PREPA: &[Service] = &[
    ("MA", 10, &["MA"], "S"),
    ("PC", 8, &["PC"], "L"),
    ("SN", 2, &["SN", "TE"], "I"),
    ("FR", 2, &["FR", "PH"], "S"),
    ("AN", 2, &["AN"], "S"),
];
/// (fichier du jeu qui active la classe, code, libellé, niveau, services).
const CLASSES: &[(&str, &str, &str, &str, &[Service])] = &[
    ("72_bts_etudiants", "SIO1", "BTS SIO 1", "BTS", SIO),
    ("72_bts_etudiants", "SIO2", "BTS SIO 2", "BTS", SIO),
    ("75d_cpge_etudiants", "MPSI", "MPSI", "CPGE", PREPA),
    ("75d_cpge_etudiants", "MP", "MP", "CPGE", PREPA),
];
const MATIERES: &[(&str, &str)] = &[
    ("INFO", "Informatique"),
    ("CYBER", "Cybersécurité"),
    ("CEJM", "Culture économique, juridique et managériale"),
];

fn etape<E: std::fmt::Display>(nom: &'static str) -> impl FnOnce(E) -> ErreurDemo {
    move |e| ErreurDemo::Ecriture(format!("{nom} : {e}"))
}

/// Pose les cours post-bac dans la version `version` (grille : codes dans l'ordre de la journée). Sans les fichiers
/// d'étudiants, rien. Un cours sans créneau libre est laissé de côté. Retourne le nombre de placements.
pub(crate) async fn placer(
    ent: &PgEnt,
    jeu: &Jeu,
    acteur: &Acteur<'_>,
    annee: Uuid,
    version: Uuid,
    grille: &[String],
) -> Result<usize, ErreurDemo> {
    let classes_actives: Vec<_> = CLASSES
        .iter()
        .filter(|c| jeu.tables.contains_key(c.0))
        .collect();
    if classes_actives.is_empty() {
        return Ok(0);
    }
    let etab = acteur.etablissement_id;
    let admin = acteur.user_id;

    let existantes = ent.list_matieres(etab).await.map_err(etape("matières"))?;
    for (code, libelle) in MATIERES {
        if !existantes.iter().any(|m| m.code == *code) {
            let cmd = CreateMatiere {
                etablissement_id: etab,
                code: (*code).into(),
                libelle: (*libelle).into(),
                source_nomenclature: None,
            };
            ent.create_matiere(cmd, Some(admin.to_string()))
                .await
                .map_err(etape("matière post-bac"))?;
        }
    }
    let matieres = ent.list_matieres(etab).await.map_err(etape("matières"))?;
    let classes = ent
        .referentiel_classes("admin", etab, Some(annee), chrono::Utc::now().date_naive())
        .await
        .map_err(etape("classes"))?;
    let cours = ent
        .structure_cours_liste(acteur, Some(annee), None, None, false, false)
        .await
        .map_err(etape("cours"))?;
    let salles = ent
        .list_salles_for_actor(etab, "admin")
        .await
        .map_err(etape("salles"))?;

    // Créneaux déjà pris par le secondaire : (professeur du jeu ou salle, jour, créneau).
    let colonne = |f: &str, c: &str| jeu.tables.get(f).map(|t| t.colonne(c)).unwrap_or_default();
    let jours = ["lundi", "mardi", "mercredi", "jeudi", "vendredi"];
    let mut pris: BTreeSet<(String, usize, String)> = BTreeSet::new();
    // Le professeur d'un créneau est celui du service (fichiers 08 et 08b) : la colonne `enseignant_id` du fichier 06
    // n'est pas reprise par le chargement.
    let (mat_classe, mat_ens, mat_code) = (
        colonne("08_enseignements", "classe"),
        colonne("08_enseignements", "enseignant_id"),
        colonne("08_enseignements", "matiere"),
    );
    let mut service_de: BTreeMap<(&str, &str), &str> = BTreeMap::new();
    for i in 0..mat_ens.len() {
        service_de.insert((mat_classe[i], mat_code[i]), mat_ens[i]);
    }
    let groupe_de: BTreeMap<String, &str> = colonne("08b_groupes_specialites", "niveau")
        .into_iter()
        .zip(colonne("08b_groupes_specialites", "code"))
        .zip(colonne("08b_groupes_specialites", "enseignant_id"))
        .map(|((n, c), p)| (format!("{n}|{c}"), p))
        .collect();
    let (cla, grp, mat, sal, jou, cre) = (
        colonne("06_edt_creneaux", "classe"),
        colonne("06_edt_creneaux", "groupe"),
        colonne("06_edt_creneaux", "matiere"),
        colonne("06_edt_creneaux", "salle"),
        colonne("06_edt_creneaux", "jour"),
        colonne("06_edt_creneaux", "creneau"),
    );
    for i in 0..jou.len() {
        let Some(j) = jours.iter().position(|x| *x == jou[i]) else {
            continue;
        };
        let prof = if cla[i].is_empty() {
            groupe_de.get(grp[i])
        } else {
            service_de.get(&(cla[i], mat[i]))
        };
        if let Some(p) = prof {
            pris.insert(((*p).into(), j, cre[i].into()));
        }
        pris.insert((sal[i].into(), j, cre[i].into()));
    }
    let (cs, cm, cw) = (
        colonne("14_comptes", "sujet_id"),
        colonne("14_comptes", "courriel"),
        colonne("14_comptes", "mot_de_passe_demo"),
    );
    let mut comptes: BTreeMap<&str, Uuid> = BTreeMap::new();

    let mut poses = 0;
    for (rang, &&(_, code, libelle, niveau, services)) in classes_actives.iter().enumerate() {
        let classe = match classes.iter().find(|c| c.code == code) {
            Some(c) => c.id,
            None => {
                ent.referentiel_creer_classe(
                    "admin",
                    etab,
                    Some(annee),
                    code,
                    Some(libelle),
                    Some(niveau),
                )
                .await
                .map_err(etape("classe post-bac"))?
                .id
            }
        };
        let mut charge = [0usize; 5];
        for &(matiere, heures, disciplines, prefixe) in services {
            let matiere_id = matieres
                .iter()
                .find(|m| m.code == matiere)
                .ok_or(ErreurDemo::Manifeste)?
                .id;
            // Professeurs possibles, dans l'ordre des disciplines ; la rotation par classe répartit la charge.
            let mut candidats: Vec<&str> = Vec::new();
            for d in disciplines {
                let debut = candidats.len();
                for i in 0..mat_ens.len() {
                    if mat_code[i] == *d && !candidats.contains(&mat_ens[i]) {
                        candidats.push(mat_ens[i]);
                    }
                }
                let n = candidats.len() - debut;
                if n > 0 {
                    candidats[debut..].rotate_left(rang % n);
                }
            }
            let libres = |p: &str, pris: &BTreeSet<(String, usize, String)>| {
                (0..5)
                    .flat_map(|j| grille.iter().map(move |g| (j, g.clone())))
                    .filter(|(j, g)| {
                        !pris.contains(&(p.to_string(), *j, g.clone()))
                            && !pris.contains(&(code.to_string(), *j, g.clone()))
                    })
                    .count()
            };
            let Some(prof) = candidats
                .iter()
                .find(|p| libres(p, &pris) >= heures as usize)
                .or_else(|| candidats.iter().max_by_key(|p| libres(p, &pris)))
                .copied()
            else {
                continue;
            };
            let user = match comptes.get(prof) {
                Some(u) => *u,
                None => {
                    let j = cs
                        .iter()
                        .position(|s| *s == prof)
                        .ok_or(ErreurDemo::Manifeste)?;
                    let u = ent
                        .login(cm[j], cw[j], etab)
                        .await
                        .map_err(etape("connexion du professeur"))?
                        .user_id;
                    comptes.insert(prof, u);
                    u
                }
            };
            let c = match cours
                .iter()
                .find(|c| c.classe_id == Some(classe) && c.matiere_id == Some(matiere_id))
            {
                Some(c) => c.clone(),
                None => ent
                    .structure_cours_creer(
                        acteur,
                        CoursSaisie {
                            classe_id: Some(classe),
                            groupe_id: None,
                            matiere_id: Some(matiere_id),
                            libelle: None,
                            offre_id: None,
                            heures_hebdo: Some(f64::from(heures)),
                            semaines: None,
                            ouvert_le: None,
                        },
                    )
                    .await
                    .map_err(etape("cours post-bac"))?,
            };
            if c.nb_services == 0 {
                ent.structure_cours_pourvoir(acteur, c.id, user, false)
                    .await
                    .map_err(etape("service post-bac"))?;
            }
            let mut du_jour = [0usize; 5];
            for _ in 0..heures {
                // Journées équilibrées, la matière étalée, puis le plus tôt possible.
                let choix = (0..5)
                    .flat_map(|j| grille.iter().enumerate().map(move |(r, g)| (j, r, g)))
                    .filter(|(j, _, g)| {
                        !pris.contains(&(prof.to_string(), *j, (*g).clone()))
                            && !pris.contains(&(code.to_string(), *j, (*g).clone()))
                    })
                    .min_by_key(|&(j, r, _)| (du_jour[j] / 2, charge[j], r, j));
                let Some((j, _, g)) = choix else {
                    break;
                };
                // Salle spécialisée libre, sinon une salle banalisée.
                let libre = |p: &str| {
                    salles.iter().find(|s| {
                        s.code.starts_with(p) && !pris.contains(&(s.code.clone(), j, g.clone()))
                    })
                };
                let salle = libre(prefixe).or_else(|| libre("S"));
                let cmd = NouveauPlacement {
                    version_id: version,
                    cours_id: c.id,
                    position: PositionPlacement {
                        jour_semaine: j as i16 + 1,
                        creneau_debut_code: g.clone(),
                        duree_creneaux: 1,
                        semaine_type: "toutes".into(),
                        lieux: salle.map(|s| vec![s.id]).unwrap_or_default(),
                    },
                };
                ent.edt_placement_creer(acteur, cmd)
                    .await
                    .map_err(etape("placement post-bac"))?;
                pris.insert((prof.to_string(), j, g.clone()));
                pris.insert((code.to_string(), j, g.clone()));
                if let Some(s) = salle {
                    pris.insert((s.code.clone(), j, g.clone()));
                }
                du_jour[j] += 1;
                charge[j] += 1;
                poses += 1;
            }
        }
    }
    Ok(poses)
}
