//! École maternelle et primaire du jeu (fichiers `95*_pd_*`), rattachée à l'établissement : site et profil d'école,
//! classes et niveaux, professeurs des écoles et ATSEM, élèves, foyers et comptes famille, appel, cahier journal et
//! positionnements du livret, par les services métier. À lancer **en dernier** : les élèves de l'école n'entrent ainsi
//! dans aucun des traitements du second degré (facturation, notes, emplois du temps).

use ent_db::scolarite::InscriptionAnnuelle;
use std::collections::{BTreeMap, BTreeSet};

use chrono::{Datelike, NaiveDate, NaiveTime, Weekday};
use domain_eleve::{domaines_livret, JoursMasque};
use ent_db::{
    Acteur, CreateLien, EcoleProfilSaisi, EntDbError, EntreeCahierSaisie, LigneAppelSaisie,
    MembreEquipeSaisi, PgEnt, PositionLivret, RefusMetier,
};
use uuid::Uuid;

use crate::{ErreurDemo, Jeu};

const SITE: &str = "ECOLE";
/// Niveaux du premier degré : code, libellé, ordre (avant la sixième), cycle.
const NIVEAUX: [(&str, &str, i16, i16); 9] = [
    ("TPS", "Toute petite section", -9, 1),
    ("PS", "Petite section", -8, 1),
    ("MS", "Moyenne section", -7, 1),
    ("GS", "Grande section", -6, 1),
    ("CP", "Cours préparatoire", -5, 2),
    ("CE1", "Cours élémentaire 1re année", -4, 2),
    ("CE2", "Cours élémentaire 2e année", -3, 2),
    ("CM1", "Cours moyen 1re année", -2, 3),
    ("CM2", "Cours moyen 2e année", -1, 3),
];

#[derive(Debug, Default)]
pub struct RapportPremierDegre {
    pub classes: usize,
    pub eleves: usize,
    pub comptes_famille: usize,
    pub appels: usize,
    pub pages_cahier: usize,
    pub positionnements: usize,
}

fn etape<E: std::fmt::Display>(nom: &'static str) -> impl FnOnce(E) -> ErreurDemo {
    move |e| ErreurDemo::Ecriture(format!("école, {nom} : {e}"))
}

fn date(v: &str) -> Result<NaiveDate, ErreurDemo> {
    NaiveDate::parse_from_str(v, "%Y-%m-%d").map_err(etape("date"))
}

/// Les lignes d'un fichier, chacune accessible par nom de colonne.
fn lignes<'a>(jeu: &'a Jeu, fichier: &str) -> Result<Vec<BTreeMap<&'a str, &'a str>>, ErreurDemo> {
    let t = jeu
        .tables
        .get(fichier)
        .ok_or_else(|| ErreurDemo::Lecture(fichier.into()))?;
    Ok(t.lignes
        .iter()
        .map(|l| {
            t.colonnes
                .iter()
                .map(String::as_str)
                .zip(l.iter().map(String::as_str))
                .collect()
        })
        .collect())
}

/// Le jeu donne la même adresse à des homonymes de deux familles : la seconde reçoit un rang (`nom.2@…`).
fn courriels_uniques<'a>(courriels: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut vus: BTreeMap<&str, usize> = BTreeMap::new();
    courriels
        .map(|c| {
            let n = vus.entry(c).or_default();
            *n += 1;
            match c.split_once('@') {
                Some((nom, domaine)) if *n > 1 => format!("{nom}.{n}@{domaine}"),
                _ => c.to_string(),
            }
        })
        .collect()
}

/// Domaine du livret (ou du cahier) pour un intitulé du jeu.
fn domaine(intitule: &str) -> Option<&'static str> {
    Some(match intitule {
        "Mobiliser le langage dans toutes ses dimensions" => "langage",
        "Agir, s'exprimer, comprendre à travers l'activité physique" => "eps",
        "Agir, s'exprimer, comprendre à travers les activités artistiques" => "arts",
        "Acquérir les premiers outils mathématiques" => "mathematiques",
        "Explorer le monde" => "explorer_le_monde",
        "Français" => "francais",
        "Mathématiques" => "mathematiques",
        "Langue vivante" => "langues_vivantes",
        "Éducation physique et sportive" => "eps",
        "Arts plastiques et éducation musicale" => "arts",
        "Questionner le monde" => "sciences",
        _ => return None,
    })
}

/// Journées de cahier journal : ce que le professeur a prévu le matin et l'après-midi.
fn entrees_cahier(cycle: &str, rang: usize) -> Vec<EntreeCahierSaisie> {
    let maternelle = [
        [
            (
                "langage",
                "Album lu en petit groupe, puis les personnages sont redits avec les images.",
            ),
            (
                "eps",
                "Parcours de motricité : ramper, sauter, se tenir en équilibre.",
            ),
        ],
        [
            (
                "mathematiques",
                "Trier et dénombrer des collections jusqu'à six.",
            ),
            (
                "arts",
                "Peinture à la brosse : traits longs et traits courts.",
            ),
        ],
        [
            (
                "explorer_le_monde",
                "Observation des plantations de la classe et dessin.",
            ),
            ("langage", "Comptine apprise et chantée en ronde."),
        ],
        [
            (
                "mathematiques",
                "Jeu des formes : reconnaître rond, carré, triangle.",
            ),
            (
                "vie_de_classe",
                "Préparation du goûter et rangement des ateliers.",
            ),
        ],
    ];
    let elementaire = [
        [
            (
                "francais",
                "Lecture à voix haute et questions de compréhension.",
            ),
            (
                "mathematiques",
                "Calcul mental, puis problèmes à une étape.",
            ),
        ],
        [
            (
                "mathematiques",
                "Géométrie : tracer à la règle et à l'équerre.",
            ),
            (
                "sciences",
                "Les états de l'eau : expérience et compte rendu.",
            ),
        ],
        [
            ("francais", "Dictée préparée et copie soignée."),
            ("langues_vivantes", "Anglais : se présenter, les nombres."),
        ],
        [
            ("francais", "Production d'écrit : raconter une sortie."),
            ("eps", "Jeux collectifs au gymnase."),
        ],
    ];
    let modele = if cycle == "1" {
        maternelle
    } else {
        elementaire
    };
    modele[rang % modele.len()]
        .iter()
        .zip(["matin", "apres_midi"])
        .map(|((domaine, contenu), demi)| EntreeCahierSaisie {
            demi_journee: demi.into(),
            domaine: (*domaine).into(),
            contenu: (*contenu).into(),
        })
        .collect()
}

/// L'école a classe ce jour-là : jour ouvert de la semaine, hors vacances, fériés et fermetures du calendrier.
fn jour_de_classe(j: NaiveDate, fermes: &BTreeSet<NaiveDate>) -> bool {
    matches!(
        j.weekday(),
        Weekday::Mon | Weekday::Tue | Weekday::Thu | Weekday::Fri
    ) && !fermes.contains(&j)
}

/// Les `n` derniers jours de classe avant `avant` (du plus ancien au plus récent).
fn derniers_jours(avant: NaiveDate, n: usize, fermes: &BTreeSet<NaiveDate>) -> Vec<NaiveDate> {
    let mut jours: Vec<NaiveDate> = std::iter::successors(avant.pred_opt(), |j| j.pred_opt())
        .filter(|j| jour_de_classe(*j, fermes))
        .take(n)
        .collect();
    jours.reverse();
    jours
}

const APPRECIATIONS: [&str; 4] = [
    "Trimestre régulier : le travail est suivi avec sérieux.",
    "De beaux progrès depuis la rentrée, à poursuivre.",
    "Participe volontiers ; l'attention reste à consolider.",
    "Des acquis solides et une bonne autonomie.",
];

pub async fn charger_premier_degre(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<RapportPremierDegre, ErreurDemo> {
    let mut r = RapportPremierDegre::default();
    let ecole = lignes(jeu, "95_pd_ecole")?;
    let ecole = ecole
        .first()
        .ok_or(ErreurDemo::Lecture("95_pd_ecole".into()))?;
    let personnels = lignes(jeu, "95b_pd_personnels")?;
    let classes = lignes(jeu, "95c_pd_classes")?;
    let foyers = lignes(jeu, "95d_pd_foyers")?;
    let responsables = lignes(jeu, "95e_pd_responsables")?;
    let eleves = lignes(jeu, "95f_pd_eleves")?;
    let mot_de_passe = jeu
        .tables
        .get("14_comptes")
        .and_then(|t| {
            t.colonne("mot_de_passe_demo")
                .first()
                .map(|s| s.to_string())
        })
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;

    let acteur = Acteur {
        etablissement_id: etab,
        user_id: admin,
        role: "admin",
    };
    let annee = ent
        .ref_annees(&acteur)
        .await
        .map_err(etape("années"))?
        .into_iter()
        .find(|a| a.courante)
        .ok_or_else(|| ErreurDemo::Ecriture("école : aucune année scolaire ouverte".into()))?;

    // Site, niveaux, classes.
    let sites = ent.ref_sites(&acteur).await.map_err(etape("sites"))?;
    let site = match sites.into_iter().find(|s| s.code == SITE) {
        Some(s) => s.id,
        None => {
            let adresse = format!(
                "{}, {} {}",
                ecole["adresse"], ecole["code_postal"], ecole["commune"]
            );
            ent.ref_creer_site(&acteur, SITE, "École Sainte-Aurore", Some(&adresse), None)
                .await
                .map_err(etape("site"))?
                .id
        }
    };
    let connus = ent.ref_niveaux(&acteur).await.map_err(etape("niveaux"))?;
    let mut niveau_de: BTreeMap<&str, Uuid> = BTreeMap::new();
    for (code, libelle, ordre, cycle) in NIVEAUX {
        let id = match connus.iter().find(|n| n.code == code) {
            Some(n) => n.id,
            None => {
                ent.ref_creer_niveau(&acteur, code, libelle, ordre, Some(cycle))
                    .await
                    .map_err(etape("niveau"))?
                    .id
            }
        };
        niveau_de.insert(code, id);
    }

    // Personnel : comptes professeur et ATSEM.
    let mut compte_de: BTreeMap<&str, Uuid> = BTreeMap::new();
    let mut directeur = None;
    for p in &personnels {
        let role = if p["fonction"].starts_with("ASEM") {
            "personnel"
        } else {
            "prof"
        };
        let courriel = p["courriel"];
        let id = match ent.login(courriel, &mot_de_passe, etab).await {
            Ok(s) => s.user_id,
            Err(_) => {
                ent.register_user(
                    courriel,
                    &mot_de_passe,
                    Some(&format!("{} {}", p["prenom"], p["nom"])),
                    etab,
                    role,
                )
                .await
                .map_err(etape("compte du personnel"))?
                .id
            }
        };
        if p["fonction"].contains("directrice") || p["fonction"].contains("directeur") {
            directeur = Some(id);
        }
        compte_de.insert(p["id"], id);
    }

    ent.ecole_profil_poser_for_actor(
        etab,
        "admin",
        EcoleProfilSaisi {
            site_id: site,
            type_ecole: "primaire".into(),
            uai_ecole: Some(ecole["uai_fictif"].to_string()),
            directeur_user_id: directeur,
            jours: JoursMasque {
                lun: true,
                mar: true,
                mer: false,
                jeu: true,
                ven: true,
                sam: false,
                dim: false,
            },
            seuil_signalement: None,
            mois_signalement: None,
            heure_limite_matin: None,
            heure_limite_apres_midi: None,
            alerte_appel_retard: None,
        },
    )
    .await
    .map_err(etape("profil de l'école"))?;

    let aujourd_hui = chrono::Utc::now().date_naive();
    let mut classe_de: BTreeMap<&str, Uuid> = BTreeMap::new();
    let mut niveau_de_classe: BTreeMap<&str, Uuid> = BTreeMap::new();
    for c in &classes {
        let code = c["code"];
        let existantes = ent
            .referentiel_classes("admin", etab, Some(annee.id), aujourd_hui)
            .await
            .map_err(etape("classes"))?;
        let id = match existantes.into_iter().find(|x| x.code == code) {
            Some(x) => x.id,
            None => {
                let id = ent
                    .referentiel_creer_classe(
                        "admin",
                        etab,
                        Some(annee.id),
                        code,
                        None,
                        Some(c["niveau"]),
                    )
                    .await
                    .map_err(etape("classe"))?
                    .id;
                r.classes += 1;
                id
            }
        };
        classe_de.insert(code, id);
        // « TPS-PS » : les deux niveaux ont le même rang, la classe porte la petite section.
        let mut par_rang = BTreeMap::new();
        for n in code.split('-') {
            if let (Some(rang), Some(&id)) = (domain_eleve::rang_niveau(n), niveau_de.get(n)) {
                par_rang.insert(rang, id);
            }
        }
        let niveaux: Vec<Uuid> = par_rang.into_values().collect();
        if let Some(&n) = niveaux.first().or_else(|| niveau_de.get(c["niveau"])) {
            niveau_de_classe.insert(code, n);
        }
        ent.ref_modifier_classe(
            &acteur,
            id,
            None,
            Some(site),
            niveaux.first().copied(),
            None,
            None,
        )
        .await
        .map_err(etape("classe sur le site de l'école"))?;
        ent.classe_niveaux_poser_for_actor(etab, "admin", id, &niveaux)
            .await
            .map_err(etape("niveaux de la classe"))?;
        if ent
            .ecole_equipe_lister(etab, "admin", id)
            .await
            .map_err(etape("équipe"))?
            .is_empty()
        {
            for (colonne, fonction) in [("enseignant_id", "titulaire"), ("asem_id", "atsem")] {
                if let Some(&user_id) = compte_de.get(c[colonne]) {
                    ent.ecole_equipe_affecter_for_actor(
                        etab,
                        "admin",
                        admin,
                        id,
                        MembreEquipeSaisi {
                            user_id,
                            fonction: fonction.into(),
                            du: annee.date_debut,
                            au: None,
                        },
                    )
                    .await
                    .map_err(etape("équipe de classe"))?;
                }
            }
        }
    }

    // Élèves : le numéro de badge `PD…` sert de clé de rejeu.
    let mut eleve_de: BTreeMap<&str, Uuid> = BTreeMap::new();
    for (i, e) in eleves.iter().enumerate() {
        let badge = format!("PD{:05}", i + 1);
        let deja = ent
            .search_eleves(etab, &badge, 5, domain_eleve::NiveauIdentite::Complet)
            .await
            .map_err(etape("recherche d'élève"))?
            .into_iter()
            .find(|x| x.numero_badge.as_deref() == Some(badge.as_str()));
        let id = match deja {
            Some(x) => x.id,
            None => {
                let cmd = domain_eleve::CreateEleve {
                    etablissement_id: etab,
                    nom: e["nom"].into(),
                    prenom: e["prenom"].into(),
                    ine: None,
                    sexe: Some(e["sexe"].into()),
                    date_naissance: Some(date(e["date_naissance"])?),
                    numero_badge: Some(badge),
                    redoublant: false,
                    classe: Some(e["classe"].into()),
                    regime: None,
                    mef: None,
                    site: None,
                    date_entree: Some(annee.date_debut),
                    date_sortie: None,
                    motif_sortie: None,
                    actor_user_id: Some(admin.to_string()),
                };
                let eleve = ent.create_eleve(cmd).await.map_err(etape("élève"))?;
                ent.sync_affectation_classe(etab, eleve.id, e["classe"], annee.date_debut)
                    .await
                    .map_err(etape("inscription en classe"))?;
                // Sans inscription de l'année, le pilotage et le simulateur comptent l'école à zéro.
                ent.enregistrer_inscription_annuelle_systeme(InscriptionAnnuelle {
                    etablissement_id: etab,
                    eleve_id: eleve.id,
                    annee_id: annee.id,
                    niveau_id: niveau_de_classe.get(e["classe"]).copied(),
                    mef_id: None,
                    statut_apprenant: domain_eleve::StatutApprenant::Scolaire,
                    etat: domain_eleve::EtatInscription::EnCours,
                    redoublement: None,
                    source: "import".into(),
                    acteur: Some(admin),
                })
                .await
                .map_err(etape("inscription de l'année"))?;
                r.eleves += 1;
                eleve.id
            }
        };
        eleve_de.insert(e["id"], id);
    }

    // Foyers, comptes famille, liens. Rejeu : le premier compte existe déjà.
    let premier = responsables
        .first()
        .ok_or(ErreurDemo::Lecture("95e_pd_responsables".into()))?;
    if ent
        .login(premier["courriel"], &mot_de_passe, etab)
        .await
        .is_err()
    {
        let mut foyer_reel: BTreeMap<&str, Uuid> = BTreeMap::new();
        for f in &foyers {
            let id = ent
                .create_foyer(etab, Some(f["nom"]))
                .await
                .map_err(etape("foyer"))?;
            foyer_reel.insert(f["id"], id);
        }
        let lot: Vec<_> = responsables
            .iter()
            .zip(courriels_uniques(
                responsables.iter().map(|p| p["courriel"]),
            ))
            .map(|(p, courriel)| {
                (
                    courriel,
                    mot_de_passe.clone(),
                    Some(format!("{} {}", p["prenom"], p["nom"])),
                    etab,
                    "parent".to_string(),
                )
            })
            .collect();
        let comptes = ent.register_users(&lot).await;
        for (p, u) in responsables.iter().zip(comptes) {
            let u = u.map_err(etape("compte famille"))?;
            if !p["telephone"].is_empty() {
                ent.set_user_telephone(u.id, p["telephone"])
                    .await
                    .map_err(etape("téléphone"))?;
            }
            r.comptes_famille += 1;
            for e in eleves.iter().filter(|e| e["foyer_id"] == p["foyer_id"]) {
                ent.link_parent(CreateLien {
                    etablissement_id: etab,
                    eleve_id: eleve_de[e["id"]],
                    user_id: u.id,
                    foyer_id: foyer_reel.get(p["foyer_id"]).copied(),
                    lien: if p["lien"] == "mere" {
                        "mère".into()
                    } else {
                        "père".into()
                    },
                    peut_voir_notes: true,
                    peut_voir_vs: true,
                    peut_justifier_absence: true,
                    peut_autoriser_sorties: true,
                    est_payeur: false,
                    part_paiement: None,
                })
                .await
                .map_err(etape("lien famille"))?;
            }
        }
    }

    // Appel du matin : les jours cités par le jeu et la dernière semaine de classe. Celui du jour reste à faire.
    let presences = lignes(jeu, "95h_pd_presence")?;
    let mut evenements: BTreeMap<(NaiveDate, Uuid), &BTreeMap<&str, &str>> = BTreeMap::new();
    // Le serveur refuse l'appel un jour sans classe : le jeu chargé pendant des vacances remonte à la veille.
    let fermes: BTreeSet<NaiveDate> = ent
        .ref_calendrier(&acteur, aujourd_hui - chrono::Duration::days(400), aujourd_hui)
        .await
        .map_err(etape("calendrier"))?
        .into_iter()
        .filter(|j| j.site_id.is_none_or(|s| s == site))
        .map(|j| j.jour)
        .collect();
    let derniers = derniers_jours(aujourd_hui, 4, &fermes);
    let mut jours: BTreeSet<NaiveDate> = derniers.iter().copied().collect();
    for p in &presences {
        let j = date(p["date"])?;
        if j < aujourd_hui && jour_de_classe(j, &fermes) {
            jours.insert(j);
            if let Some(&eleve) = eleve_de.get(p["eleve_id"]) {
                evenements.insert((j, eleve), p);
            }
        }
    }
    for c in &classes {
        let (Some(&classe), Some(&prof)) =
            (classe_de.get(c["code"]), compte_de.get(c["enseignant_id"]))
        else {
            continue;
        };
        for &j in &jours {
            let appel = ent
                .ecole_appel_ouvrir_for_actor(etab, "prof", prof, classe, j, "matin")
                .await
                .map_err(etape("ouverture de l'appel"))?;
            if appel.cloture {
                continue;
            }
            let saisie: Vec<LigneAppelSaisie> = appel
                .attendus
                .iter()
                .map(|&eleve_id| {
                    let p = evenements.get(&(j, eleve_id));
                    let statut = match p.map(|p| p["type"]) {
                        Some("retard") => "retard",
                        Some(_) => "absent",
                        None => "present",
                    };
                    let motif = p.map(|p| match p["motif"] {
                        "maladie" => "maladie",
                        "rendez-vous médical" => "rdv_medical",
                        "raison familiale" => "famille",
                        _ => "inconnu",
                    });
                    LigneAppelSaisie {
                        eleve_id,
                        statut: statut.into(),
                        heure_arrivee: (statut == "retard")
                            .then(|| NaiveTime::from_hms_opt(8, 45, 0))
                            .flatten(),
                        motif: motif.map(String::from),
                    }
                })
                .collect();
            ent.ecole_appel_saisir_for_actor(etab, "prof", prof, appel.id, &saisie)
                .await
                .map_err(etape("appel"))?;
            ent.ecole_appel_cloturer_for_actor(etab, "prof", prof, appel.id)
                .await
                .map_err(etape("clôture de l'appel"))?;
            r.appels += 1;
        }

        for (rang, j) in derniers.iter().copied().enumerate() {
            let deja = ent
                .ecole_cahier_journal_lire(etab, "prof", prof, classe, j)
                .await
                .map_err(etape("cahier journal"))?;
            if deja.is_none() {
                ent.ecole_cahier_journal_ecrire_for_actor(
                    etab,
                    "prof",
                    prof,
                    classe,
                    j,
                    &entrees_cahier(c["cycle"], rang),
                )
                .await
                .map_err(etape("cahier journal"))?;
                r.pages_cahier += 1;
            }
        }
    }

    // Livret du premier trimestre : un positionnement par domaine, saisi par le titulaire.
    let mut livret: BTreeMap<(&str, &str), Vec<PositionLivret>> = BTreeMap::new();
    for l in lignes(jeu, "95g_pd_livret")? {
        let Some(code) = domaine(l["domaine"]) else {
            return Err(ErreurDemo::Ecriture(format!(
                "école, livret : domaine inconnu {}",
                l["domaine"]
            )));
        };
        let maitrise = match l["niveau_maitrise"] {
            "1" => "non_atteints",
            "2" => "partiellement_atteints",
            "3" => "atteints",
            _ => "depasses",
        };
        livret
            .entry((l["eleve_id"], l["periode"]))
            .or_default()
            .push(PositionLivret {
                domaine: code.into(),
                maitrise: maitrise.into(),
            });
    }
    // Le jeu ne note que six disciplines en élémentaire : les autres sont complétées pour que la direction
    // puisse valider un livret entier. La maternelle (cinq domaines) est déjà complète.
    for positions in livret.values_mut() {
        if positions.len() <= domaines_livret(1).len() {
            continue;
        }
        for domaine in domaines_livret(2) {
            if !positions.iter().any(|p| p.domaine == *domaine) {
                positions.push(PositionLivret {
                    domaine: (*domaine).into(),
                    maitrise: "atteints".into(),
                });
            }
        }
    }
    let prof_de_classe: BTreeMap<&str, Uuid> = classes
        .iter()
        .filter_map(|c| Some((c["code"], *compte_de.get(c["enseignant_id"])?)))
        .collect();
    for e in &eleves {
        for (&(eleve, periode), positions) in livret.range((e["id"], "")..=(e["id"], "~")) {
            let Some(&prof) = prof_de_classe.get(e["classe"]) else {
                continue;
            };
            // Rejouable : un trimestre déjà visé n'est plus modifiable, on le laisse tel quel.
            match ent
                .ecole_livret_positionner_for_actor(
                    etab,
                    "prof",
                    prof,
                    annee.id,
                    eleve_de[eleve],
                    periode,
                    positions,
                )
                .await
            {
                Ok(_) => r.positionnements += positions.len(),
                Err(EntDbError::Refus(RefusMetier::Conflit, _)) => continue,
                Err(e) => return Err(etape("livret")(e)),
            }
            // La direction valide le trimestre : la famille le lit. Un livret incomplet reste en préparation.
            if periode != "T1" {
                continue;
            }
            let Some(directeur) = directeur else { continue };
            let appreciation = APPRECIATIONS[r.positionnements % APPRECIATIONS.len()];
            ent.ecole_livret_apprecier_for_actor(
                etab,
                "prof",
                prof,
                annee.id,
                eleve_de[eleve],
                periode,
                appreciation,
            )
            .await
            .map_err(etape("appréciation du livret"))?;
            match ent
                .ecole_livret_viser_for_actor(
                    etab,
                    "direction",
                    directeur,
                    annee.id,
                    eleve_de[eleve],
                    periode,
                )
                .await
            {
                Ok(_) | Err(EntDbError::Refus(RefusMetier::Conflit, _)) => {}
                Err(e) => return Err(etape("visa du livret")(e)),
            }
        }
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_domaines_du_jeu_sont_ceux_du_livret() {
        for (niveau, intitule) in [
            ("ps", "Explorer le monde"),
            ("cp", "Questionner le monde"),
            ("cm2", "Langue vivante"),
        ] {
            assert!(domain_eleve::domaine_du_niveau(
                &niveau.to_uppercase(),
                domaine(intitule).unwrap()
            ));
        }
        assert_eq!(domaine("Latin"), None);
    }

    #[test]
    fn deux_homonymes_ont_deux_adresses() {
        let c = courriels_uniques(["a.b@x.invalid", "c@x.invalid", "a.b@x.invalid"].into_iter());
        assert_eq!(c, ["a.b@x.invalid", "c@x.invalid", "a.b.2@x.invalid"]);
    }

    #[test]
    fn les_derniers_jours_de_classe_sautent_mercredi_et_week_end() {
        let jours = derniers_jours(date("2026-12-18").unwrap(), 4, &BTreeSet::new());
        let attendus = ["2026-12-11", "2026-12-14", "2026-12-15", "2026-12-17"];
        assert_eq!(jours, attendus.map(|j| date(j).unwrap()));
    }

    #[test]
    fn les_derniers_jours_de_classe_sautent_les_vacances() {
        let fermes: BTreeSet<NaiveDate> = date("2026-12-19")
            .unwrap()
            .iter_days()
            .take(16)
            .collect();
        let jours = derniers_jours(date("2026-12-26").unwrap(), 2, &fermes);
        assert_eq!(jours, ["2026-12-17", "2026-12-18"].map(|j| date(j).unwrap()));
    }
}
