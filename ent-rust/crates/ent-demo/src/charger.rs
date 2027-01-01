//! Palier 2 : écriture en base du socle « établissement » (établissement, administrateur, année, matières, salles,
//! classes), par les services métier. Idempotent sur l'identifiant de l'établissement : un second passage ne recrée rien.
//!
//! Hors de ce palier (paliers suivants) : périodes et ouverture de l'année, personnels, élèves, EDT, notes…

use chrono::{Datelike, NaiveDate};
use domain_eleve::CreerSalle;
use ent_db::{Acteur, CreateMatiere, PeriodeSaisie, PgEnt};
use uuid::Uuid;

use crate::{ErreurDemo, Jeu};

/// Compte administrateur de la démo, un par établissement (domaine réservé `.invalid` : ne peut pas exister).
pub fn email_admin(etab: Uuid) -> String {
    format!(
        "admin-{}@demo.scolia.invalid",
        &etab.simple().to_string()[..8]
    )
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Rapport {
    pub etablissement: Option<Uuid>,
    pub admin: Option<Uuid>,
    pub matieres: usize,
    pub salles: usize,
    pub classes: usize,
    pub periodes: usize,
    pub annee_ouverte: bool,
}

fn champ<'a>(jeu: &'a Jeu, fichier: &str, col: &str) -> Vec<&'a str> {
    jeu.tables
        .get(fichier)
        .map(|t| t.colonne(col))
        .unwrap_or_default()
}

fn refus<E: std::fmt::Display>(e: E) -> ErreurDemo {
    ErreurDemo::Ecriture(e.to_string())
}

fn etape<E: std::fmt::Display>(nom: &'static str) -> impl FnOnce(E) -> ErreurDemo {
    move |e| ErreurDemo::Ecriture(format!("{nom} : {e}"))
}

/// Charge le socle établissement. `mot_de_passe` est celui du jeu (`00_hooks_demo.json`), haché par `ent-auth`.
pub async fn charger_socle(
    ent: &PgEnt,
    jeu: &Jeu,
    mot_de_passe: &str,
) -> Result<Rapport, ErreurDemo> {
    let etab_t = jeu
        .tables
        .get("01_etablissement")
        .ok_or(ErreurDemo::Lecture("01_etablissement".into()))?;
    let ligne = etab_t
        .lignes
        .first()
        .ok_or(ErreurDemo::Lecture("01_etablissement".into()))?;
    let etab: Uuid = ligne[0].parse().map_err(refus)?;
    let nom = ligne[etab_t.colonnes.iter().position(|c| c == "nom").unwrap_or(1)].as_str();
    ent.declarer_etablissement_plateforme(
        etab,
        &format!("demo-{}", &etab.simple().to_string()[..8]),
        nom,
    )
    .await
    .map_err(etape("établissement"))?;

    let email = email_admin(etab);
    let admin = match ent
        .register_user(
            &email,
            mot_de_passe,
            Some("Administrateur démo"),
            etab,
            "admin",
        )
        .await
    {
        Ok(u) => u.id,
        Err(_) => {
            ent.login(&email, mot_de_passe, etab)
                .await
                .map_err(refus)?
                .user_id
        }
    };
    let acteur = Acteur {
        etablissement_id: etab,
        user_id: admin,
        role: "admin",
    };
    let mut r = Rapport {
        etablissement: Some(etab),
        admin: Some(admin),
        ..Rapport::default()
    };

    // Année scolaire : « en préparation » (l'ouverture exige les périodes, palier suivant).
    let libelle = champ(jeu, "02_annees_periodes", "annee")
        .first()
        .copied()
        .unwrap_or("2026-2027")
        .to_string();
    let annees = ent.ref_annees(&acteur).await.map_err(refus)?;
    let annee = match annees.into_iter().find(|a| a.libelle == libelle) {
        Some(a) => a.id,
        None => {
            let debut = champ(jeu, "02_annees_periodes", "debut")
                .into_iter()
                .min()
                .ok_or(ErreurDemo::Lecture("02".into()))?;
            let fin = champ(jeu, "02_annees_periodes", "fin")
                .into_iter()
                .max()
                .ok_or(ErreurDemo::Lecture("02".into()))?;
            let d = NaiveDate::parse_from_str(debut, "%Y-%m-%d").map_err(refus)?;
            let f = NaiveDate::parse_from_str(fin, "%Y-%m-%d").map_err(refus)?;
            ent.ref_creer_annee(&acteur, &libelle, d, f)
                .await
                .map_err(etape("année"))?
                .id
        }
    };

    let existantes: Vec<String> = ent
        .list_matieres(etab)
        .await
        .map_err(refus)?
        .into_iter()
        .map(|m| m.code)
        .collect();
    if let Some(t) = jeu.tables.get("05_matieres") {
        let (c, l) = (t.colonne("code"), t.colonne("libelle"));
        for (code, lib) in c.into_iter().zip(l) {
            if existantes.iter().any(|e| e == code) {
                continue;
            }
            let cmd = CreateMatiere {
                etablissement_id: etab,
                code: code.into(),
                libelle: lib.into(),
                source_nomenclature: None,
            };
            ent.create_matiere(cmd, Some(admin.to_string()))
                .await
                .map_err(etape("matière"))?;
            r.matieres += 1;
        }
    }

    // Une salle doit être liée à un site existant (garde SQL) : un site unique pour l'établissement fictif.
    // Identité de l'établissement : documents et bulletins la lisent dans le profil. Jamais réécrite si elle existe.
    let acteur_profil = Acteur {
        etablissement_id: etab,
        user_id: admin,
        role: "admin",
    };
    if ent
        .structure_profil(&acteur_profil)
        .await
        .map_err(etape("profil de l'établissement"))?
        .is_none()
    {
        let val = |c: &str| {
            etab_t
                .colonnes
                .iter()
                .position(|x| x == c)
                .map(|i| ligne[i].clone())
                .filter(|v| !v.is_empty())
        };
        ent.structure_profil_definir(
            &acteur_profil,
            ent_db::structure_etab::ProfilSaisie {
                nom_officiel: nom.to_string(),
                nom_usage: None,
                logo_document_id: None,
                uai: val("uai_fictif"),
                secteur: "prive_sous_contrat".into(),
                contrat_type: Some("association".into()),
                degres: vec!["second".into()],
                types: vec!["college".into(), "lycee".into()],
                academie_code: None,
                departement_code: None,
                zone_calendrier: None,
                regime_local: None,
                tutelle_libelle: val("organisme_gestion"),
                adresse: val("adresse").map(|a| {
                    format!(
                        "{a}, {} {}",
                        val("code_postal").unwrap_or_default(),
                        val("commune").unwrap_or_default()
                    )
                }),
                telephone: val("telephone"),
                courriel_contact: val("courriel"),
                jours_ouvres: None,
                version_attendue: None,
            },
        )
        .await
        .map_err(etape("profil de l'établissement"))?;
    }

    const SITE: &str = "principal";
    if !ent
        .ref_sites(&acteur)
        .await
        .map_err(etape("sites"))?
        .iter()
        .any(|x| x.code == SITE)
    {
        ent.ref_creer_site(&acteur, SITE, "Site principal", None, None)
            .await
            .map_err(etape("site"))?;
    }
    let salles_existantes: Vec<String> = ent
        .list_salles_for_actor(etab, "admin")
        .await
        .map_err(refus)?
        .into_iter()
        .map(|s| s.code)
        .collect();
    if let Some(t) = jeu.tables.get("04_salles") {
        // Colonne absente d'un jeu plus ancien : salle créée sans capacité.
        let places = t.colonne("capacite");
        for (i, (code, lib)) in t.colonne("code").into_iter().zip(t.colonne("libelle")).enumerate() {
            if salles_existantes.iter().any(|e| e == code) {
                continue;
            }
            let cmd = CreerSalle {
                etablissement_id: etab,
                code: code.into(),
                libelle: lib.into(),
                capacite: places.get(i).and_then(|c| c.parse().ok()),
                site: Some(SITE.into()),
                actor_user_id: admin,
            };
            ent.creer_salle_for_actor("admin", cmd)
                .await
                .map_err(etape("salle"))?;
            r.salles += 1;
        }
    }

    let classes_existantes: Vec<String> = ent
        .referentiel_classes("admin", etab, Some(annee), chrono::Utc::now().date_naive())
        .await
        .map_err(refus)?
        .into_iter()
        .map(|c| c.code)
        .collect();
    if let Some(t) = jeu.tables.get("03_classes") {
        for (code, niveau) in t.colonne("code").into_iter().zip(t.colonne("niveau")) {
            if classes_existantes.iter().any(|e| e == code) {
                continue;
            }
            ent.referentiel_creer_classe("admin", etab, Some(annee), code, None, Some(niveau))
                .await
                .map_err(etape("classe"))?;
            r.classes += 1;
        }
    }

    // Périodes (trimestres du jeu, rendus contigus : le week-end entre deux trimestres est absorbé par le premier),
    // puis ouverture de l'année — qui exige au moins une classe et des périodes sans trou.
    let deja = ent.ref_annees(&acteur).await.map_err(etape("années"))?;
    if deja.iter().any(|a| a.id == annee && !a.courante) {
        if ent
            .ref_periodes(&acteur, annee, None)
            .await
            .map_err(etape("périodes"))?
            .is_empty()
        {
            let mut saisies = periodes_du_jeu(jeu)?;
            saisies.sort_by_key(|p| p.date_debut);
            for i in 0..saisies.len().saturating_sub(1) {
                saisies[i].date_fin = saisies[i + 1].date_debut - chrono::Duration::days(1);
            }
            ent.ref_definir_periodes(&acteur, annee, None, &saisies)
                .await
                .map_err(etape("périodes"))?;
            r.periodes = saisies.len();
        }
        ent.ref_ouvrir_annee(&acteur, annee)
            .await
            .map_err(etape("ouverture de l'année"))?;
        r.annee_ouverte = true;
    }
    Ok(r)
}

fn periodes_du_jeu(jeu: &Jeu) -> Result<Vec<PeriodeSaisie>, ErreurDemo> {
    let t = jeu
        .tables
        .get("02_annees_periodes")
        .ok_or(ErreurDemo::Lecture("02_annees_periodes".into()))?;
    let date = |v: &str| NaiveDate::parse_from_str(v, "%Y-%m-%d").map_err(refus);
    let (c, l, d, f) = (
        t.colonne("code"),
        t.colonne("libelle"),
        t.colonne("debut"),
        t.colonne("fin"),
    );
    (0..c.len())
        .map(|i| {
            Ok(PeriodeSaisie {
                code: c[i].into(),
                libelle: l[i].into(),
                kind: "trimestre".into(),
                date_debut: date(d[i])?,
                date_fin: date(f[i])?,
            })
        })
        .collect()
}

/// Palier 4 : comptes de connexion du **personnel** (fichier 14, `type_sujet = personnel`). Les comptes élèves et familles
/// attendent leurs fiches (élèves, responsables). Le profil du fichier devient le rôle `ent-auth` (`agent` → `personnel`).
/// Rejouable : un courriel déjà inscrit est laissé tel quel. Retourne le nombre de comptes créés.
pub async fn charger_comptes_personnel(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
) -> Result<usize, ErreurDemo> {
    let comptes = jeu
        .tables
        .get("14_comptes")
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let perso = jeu
        .tables
        .get("07_personnels")
        .ok_or(ErreurDemo::Lecture("07_personnels".into()))?;
    let noms: std::collections::BTreeMap<&str, String> = perso
        .colonne("id")
        .into_iter()
        .zip(
            perso
                .colonne("prenom")
                .into_iter()
                .zip(perso.colonne("nom")),
        )
        .map(|(id, (p, n))| (id, format!("{p} {n}")))
        .collect();
    let (mail, profil, type_s, sujet, mdp) = (
        comptes.colonne("courriel"),
        comptes.colonne("profil"),
        comptes.colonne("type_sujet"),
        comptes.colonne("sujet_id"),
        comptes.colonne("mot_de_passe_demo"),
    );
    let mut crees = 0;
    for i in 0..mail.len() {
        if type_s[i] != "personnel" || !mail[i].ends_with("@demo.scolia.invalid") {
            continue;
        }
        let role = if profil[i] == "agent" {
            "personnel"
        } else {
            profil[i]
        };
        let nom = noms.get(sujet[i]).map(String::as_str);
        match ent.register_user(mail[i], mdp[i], nom, etab, role).await {
            Ok(_) => crees += 1,
            Err(e)
                if e.to_string().to_lowercase().contains("e-mail")
                    && ent.login(mail[i], mdp[i], etab).await.is_ok() => {}
            Err(e) => return Err(ErreurDemo::Ecriture(format!("compte {} : {e}", mail[i]))),
        }
    }
    Ok(crees)
}

/// Les comptes du personnel créent leur fiche avec le nom complet dans `nom` (déclencheur de reprise des comptes) : on sépare
/// nom et prénom d'après le fichier 07, par le service de séparation (la DSN exige les prénoms). Rejouable : seules les
/// fiches sans prénom sont proposées. Retourne le nombre de fiches séparées.
pub async fn charger_noms_personnel(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<usize, ErreurDemo> {
    let perso = jeu
        .tables
        .get("07_personnels")
        .ok_or(ErreurDemo::Lecture("07_personnels".into()))?;
    // Nom affiché à la création du compte → (nom, prénom).
    let connus: std::collections::BTreeMap<String, (&str, &str)> = perso
        .colonne("prenom")
        .into_iter()
        .zip(perso.colonne("nom"))
        .map(|(p, n)| (format!("{p} {n}").trim().to_string(), (n, p)))
        .collect();
    let mut faits = 0;
    loop {
        let items: Vec<ent_db::SeparationNom> = ent
            .propositions_separation_noms_for_actor(etab, admin, "admin", 500)
            .await
            .map_err(etape("noms à séparer"))?
            .into_iter()
            .filter_map(|p| {
                let (nom, prenom) = connus.get(p.nom_actuel.trim())?;
                Some(ent_db::SeparationNom {
                    personne_id: p.personne_id,
                    nom: (*nom).to_string(),
                    prenom: (*prenom).to_string(),
                })
            })
            .take(200)
            .collect();
        if items.is_empty() {
            return Ok(faits);
        }
        faits += ent
            .separer_noms_for_actor(etab, admin, "admin", &items)
            .await
            .map_err(etape("séparation du nom et du prénom"))?;
    }
}

/// Palier 5 : les élèves (fichier 11), puis **leur inscription dans la classe du référentiel** à la date d'entrée (sans
/// elle, l'effectif des classes reste à zéro). Le numéro interne du jeu (`DEMO00001`) devient le numéro de badge : il sert
/// de clé de rejeu (un élève déjà présent n'est pas recréé). Retourne le nombre d'élèves créés.
///
/// Les foyers, responsables, liens et comptes élèves/familles sont des paliers à part (ils passent par les services
/// `individu`).
pub async fn charger_eleves(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<usize, ErreurDemo> {
    use domain_eleve::{EtatInscription, StatutApprenant};
    use ent_db::scolarite::InscriptionAnnuelle;
    let t = jeu
        .tables
        .get("11_eleves")
        .ok_or(ErreurDemo::Lecture("11_eleves".into()))?;
    let col = |n: &str| t.colonne(n);
    let (prenoms, noms, sexes, naissances) = (
        col("prenom"),
        col("nom"),
        col("sexe"),
        col("date_naissance"),
    );
    let (classes, regimes, entrees, sorties) = (
        col("classe"),
        col("regime"),
        col("date_entree"),
        col("date_sortie"),
    );
    let badges = col("numero_interne");
    // L'inscription de l'année (effectifs, pilotage) se rattache au niveau de la classe : nomenclature déjà amorcée.
    let acteur = Acteur {
        etablissement_id: etab,
        user_id: admin,
        role: "admin",
    };
    let niveaux = ent.ref_niveaux(&acteur).await.map_err(etape("niveaux"))?;
    let classes_annee = ent
        .referentiel_classes("admin", etab, None, chrono::Utc::now().date_naive())
        .await
        .map_err(refus)?;
    let date = |v: &str| -> Result<Option<NaiveDate>, ErreurDemo> {
        if v.is_empty() {
            Ok(None)
        } else {
            NaiveDate::parse_from_str(v, "%Y-%m-%d")
                .map(Some)
                .map_err(refus)
        }
    };
    let mut crees = 0;
    for i in 0..prenoms.len() {
        let deja = ent
            .search_eleves(etab, badges[i], 5, domain_eleve::NiveauIdentite::Complet)
            .await
            .map_err(etape("recherche d'élève"))?;
        if deja
            .iter()
            .any(|e| e.numero_badge.as_deref() == Some(badges[i]))
        {
            continue;
        }
        let entree = date(entrees[i])?;
        let cmd = domain_eleve::CreateEleve {
            etablissement_id: etab,
            nom: noms[i].into(),
            prenom: prenoms[i].into(),
            ine: None,
            sexe: Some(sexes[i].into()).filter(|s: &String| !s.is_empty()),
            date_naissance: date(naissances[i])?,
            numero_badge: Some(badges[i].into()),
            redoublant: false,
            classe: Some(classes[i].into()),
            regime: Some(regimes[i].into()).filter(|s: &String| !s.is_empty()),
            mef: None,
            site: None,
            date_entree: entree,
            date_sortie: date(sorties[i])?,
            motif_sortie: None,
            actor_user_id: Some(admin.to_string()),
        };
        let eleve = ent.create_eleve(cmd).await.map_err(etape("élève"))?;
        if let Some(d) = entree {
            ent.sync_affectation_classe(etab, eleve.id, classes[i], d)
                .await
                .map_err(etape("inscription en classe"))?;
            if let Some(classe) = classes_annee.iter().find(|c| c.code == classes[i]) {
                let niveau_id = classe.niveau.as_deref().and_then(|n| {
                    niveaux
                        .iter()
                        .find(|x| {
                            x.libelle_court
                                .as_deref()
                                .is_some_and(|c| c.eq_ignore_ascii_case(n))
                        })
                        .map(|x| x.id)
                });
                ent.enregistrer_inscription_annuelle_systeme(InscriptionAnnuelle {
                    etablissement_id: etab,
                    eleve_id: eleve.id,
                    annee_id: classe.annee_id,
                    niveau_id,
                    mef_id: None,
                    statut_apprenant: StatutApprenant::Scolaire,
                    etat: EtatInscription::EnCours,
                    redoublement: None,
                    source: "import".into(),
                    acteur: Some(admin),
                })
                .await
                .map_err(etape("inscription de l'année"))?;
            }
        }
        crees += 1;
    }
    Ok(crees)
}

/// Palier 6 : foyers, responsables (avec compte famille), liens responsable ↔ élève, comptes élèves rattachés à leur
/// fiche. Les identifiants du jeu ne sont pas conservés par les services : on retrouve les élèves par leur numéro interne
/// (badge) et on tient une table de correspondance le temps du chargement.
///
/// Rejeu : si le premier compte famille existe déjà, tout le palier est considéré comme chargé (rien n'est recréé).
/// Retourne `(foyers, comptes famille, liens, comptes élèves)` créés.
pub async fn charger_familles(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
) -> Result<(usize, usize, usize, usize), ErreurDemo> {
    use std::collections::BTreeMap;
    let table = |n: &str| jeu.tables.get(n).ok_or(ErreurDemo::Lecture(n.into()));
    let (foyers, resp, liens, eleves, comptes) = (
        table("09_foyers")?,
        table("10_responsables")?,
        table("12_liens_responsables")?,
        table("11_eleves")?,
        table("14_comptes")?,
    );

    // Rejeu : premier compte famille déjà inscrit ?
    let (cm, cp, ct, cs, cw) = (
        comptes.colonne("courriel"),
        comptes.colonne("profil"),
        comptes.colonne("type_sujet"),
        comptes.colonne("sujet_id"),
        comptes.colonne("mot_de_passe_demo"),
    );
    if let Some(i) = (0..cm.len()).find(|&i| ct[i] == "responsable") {
        if ent.login(cm[i], cw[i], etab).await.is_ok() {
            return Ok((0, 0, 0, 0));
        }
    }

    // Élèves du jeu → élèves créés (par numéro interne).
    let mut eleve_reel: BTreeMap<&str, Uuid> = BTreeMap::new();
    for (id, badge) in eleves
        .colonne("id")
        .into_iter()
        .zip(eleves.colonne("numero_interne"))
    {
        let trouves = ent
            .search_eleves(etab, badge, 5, domain_eleve::NiveauIdentite::Complet)
            .await
            .map_err(etape("recherche d'élève"))?;
        let e = trouves
            .into_iter()
            .find(|e| e.numero_badge.as_deref() == Some(badge))
            .ok_or_else(|| {
                ErreurDemo::Ecriture(format!("élève {badge} absent : charger les élèves d'abord"))
            })?;
        eleve_reel.insert(id, e.id);
    }
    let foyer_de_eleve: BTreeMap<&str, &str> = eleves
        .colonne("id")
        .into_iter()
        .zip(eleves.colonne("foyer_id"))
        .collect();

    let mut r = (0, 0, 0, 0);
    let mut foyer_reel: BTreeMap<&str, Uuid> = BTreeMap::new();
    for (id, nom) in foyers.colonne("id").into_iter().zip(foyers.colonne("nom")) {
        foyer_reel.insert(
            id,
            ent.create_foyer(etab, Some(nom))
                .await
                .map_err(etape("foyer"))?,
        );
        r.0 += 1;
    }

    // Comptes : personne (responsable ou élève) → (courriel, mot de passe).
    let compte_de: BTreeMap<&str, usize> = (0..cm.len()).map(|i| (cs[i], i)).collect();
    let mut user_resp: BTreeMap<&str, Uuid> = BTreeMap::new();
    let (rid, rpr, rnom) = (
        resp.colonne("id"),
        resp.colonne("prenom"),
        resp.colonne("nom"),
    );
    let rtel = resp.colonne("telephone");
    // Les hachages Argon2id (le gros du temps) se font en parallèle : un seul appel pour tous les comptes famille.
    let (mut positions, mut lot) = (Vec::new(), Vec::new());
    for i in 0..rid.len() {
        let Some(&c) = compte_de.get(rid[i]) else {
            continue;
        };
        positions.push(i);
        lot.push((
            cm[c].to_string(),
            cw[c].to_string(),
            Some(format!("{} {}", rpr[i], rnom[i])),
            etab,
            "parent".to_string(),
        ));
    }
    for (i, u) in positions.into_iter().zip(ent.register_users(&lot).await) {
        let u = u.map_err(etape("compte famille"))?;
        if let Some(tel) = rtel.get(i).filter(|t| !t.is_empty()) {
            ent.set_user_telephone(u.id, tel)
                .await
                .map_err(etape("téléphone du responsable"))?;
        }
        user_resp.insert(rid[i], u.id);
        r.1 += 1;
    }

    let (l_resp, l_el, l_lien, l_auto, l_legal, l_payeur) = (
        liens.colonne("responsable_id"),
        liens.colonne("eleve_id"),
        liens.colonne("lien"),
        liens.colonne("autorite_parentale"),
        liens.colonne("responsable_legal"),
        liens.colonne("payeur"),
    );
    for i in 0..l_resp.len() {
        let (Some(&user), Some(&eleve)) = (user_resp.get(l_resp[i]), eleve_reel.get(l_el[i]))
        else {
            continue;
        };
        let foyer = foyer_de_eleve
            .get(l_el[i])
            .and_then(|f| foyer_reel.get(f))
            .copied();
        let autorite = l_auto[i] == "1";
        let payeur = l_payeur[i] == "1";
        ent.link_parent(ent_db::CreateLien {
            etablissement_id: etab,
            eleve_id: eleve,
            user_id: user,
            foyer_id: foyer,
            lien: if l_lien[i] == "mere" {
                "mère".into()
            } else {
                "père".into()
            },
            peut_voir_notes: l_legal[i] == "1",
            peut_voir_vs: l_legal[i] == "1",
            peut_justifier_absence: autorite,
            peut_autoriser_sorties: autorite,
            est_payeur: payeur,
            part_paiement: if payeur { Some(100) } else { None },
        })
        .await
        .map_err(etape("lien famille"))?;
        r.2 += 1;
    }

    for (id, &eleve) in &eleve_reel {
        let Some(&c) = compte_de.get(id) else {
            continue;
        };
        if cp[c] != "eleve" {
            continue;
        }
        let nom = eleves.colonne("id").iter().position(|x| x == id).map(|k| {
            format!(
                "{} {}",
                eleves.colonne("prenom")[k],
                eleves.colonne("nom")[k]
            )
        });
        let u = ent
            .register_user(cm[c], cw[c], nom.as_deref(), etab, "eleve")
            .await
            .map_err(etape("compte élève"))?;
        ent.link_eleve_compte(etab, eleve, u.id)
            .await
            .map_err(etape("rattachement du compte élève"))?;
        r.3 += 1;
    }
    Ok(r)
}

/// Comptes du plan livré qui manquent au jeu. Vide depuis la renumérotation du jeu vers les comptes du plan livré
/// (218400, 437000, 613500, 622600, 215000, 741000).
const COMPTES_MANQUANTS: [(&str, &str); 0] = [];

/// Palier 7 : comptabilité. Aucun profil n'a les droits comptables par défaut (D-017) : on crée le rôle « Comptable (démo) »
/// avec les droits de lecture, saisie, validation, paramétrage, export et budget, attribué aux comptes de la compta, de la
/// direction et de l'administration ; puis l'entité comptable, le premier exercice et les 6 comptes absents du plan livré.
/// Rejouable. Retourne le nombre d'éléments créés et les comptes que le plan livré ne permet pas d'ajouter (aucun compte
/// parent : le jeu de données ou le plan doit être aligné, voir la livraison).
pub async fn charger_compta(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<(usize, Vec<&'static str>), ErreurDemo> {
    use ent_auth::{Action, Portee};
    use ent_db::{Droit, RoleSaisie};
    let mut n = 0;
    const NOM: &str = "Comptable (démo)";
    let roles = ent
        .list_roles_for_actor(etab, admin, "admin")
        .await
        .map_err(etape("rôles"))?;
    let role = match roles.iter().find(|r| r.nom == NOM) {
        Some(r) => r.id,
        None => {
            let droits = [
                Action::ComptabiliteLire,
                Action::ComptabiliteSaisir,
                Action::ComptabiliteValider,
                Action::ComptabiliteParametrer,
                Action::ComptabiliteExporter,
                Action::BudgetLire,
                Action::BudgetPreparer,
                Action::BudgetVoter,
                Action::FournisseursGerer,
                Action::FournisseursIbanValider,
                Action::FacturesFournisseursDeposer,
                Action::FacturesFournisseursGerer,
                Action::FacturesFournisseursValider,
                Action::PaiementsFournisseursPreparer,
                Action::PaiementsFournisseursValider,
                Action::AchatsDemander,
                Action::AchatsValider,
                Action::AchatsCommander,
                Action::AchatsReceptionner,
                Action::ImmobilisationsLire,
                Action::ImmobilisationsGerer,
                Action::TresorerieLire,
                Action::TresorerieGerer,
                Action::TresorerieSigner,
            ]
            .into_iter()
            .map(|action| Droit {
                action,
                portee: Portee::Etablissement,
                cibles: vec![],
            })
            .collect();
            let saisie = RoleSaisie {
                nom: NOM.into(),
                description: Some("Rôle de démonstration".into()),
                modele: None,
                droits,
            };
            n += 1;
            ent.creer_role_for_actor(etab, admin, "admin", saisie)
                .await
                .map_err(etape("rôle comptable"))?
                .id
        }
    };
    // Attribution : comptes de profil compta, direction et admin du jeu.
    let comptes = jeu
        .tables
        .get("14_comptes")
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (cm, cp, cw) = (
        comptes.colonne("courriel"),
        comptes.colonne("profil"),
        comptes.colonne("mot_de_passe_demo"),
    );
    let mut users = vec![admin];
    for i in 0..cm.len() {
        if matches!(cp[i], "compta" | "direction" | "admin") {
            users.push(
                ent.login(cm[i], cw[i], etab)
                    .await
                    .map_err(etape("connexion du compte"))?
                    .user_id,
            );
        }
    }
    for u in users {
        // Déjà attribué : refus de chevauchement, sans conséquence au rejeu.
        let _ = ent
            .attribuer_role_for_actor(etab, admin, "admin", role, u, None)
            .await;
    }

    let entite = ent.cg_entite_a(etab, admin, "admin").await;
    if entite.is_err() {
        let b = ent_types::comptabilite::CreerEntiteBody {
            raison_sociale: "OGEC Sainte-Aurore (fictif)".into(),
            // SIREN fictif de clé valide : sans lui, le FEC reste provisoire (anomalie de format).
            siren: Some("123456782".into()),
            regime: None,
            seuil_double_validation_centimes: None,
        };
        ent.cg_creer_entite_a(etab, admin, "admin", &b, chrono::Utc::now())
            .await
            .map_err(etape("entité comptable"))?;
        n += 1;
    }
    if ent
        .cg_exercices_a(etab, admin, "admin")
        .await
        .map_err(etape("exercices"))?
        .is_empty()
    {
        let b = ent_types::comptabilite::OuvrirExerciceBody {
            du: NaiveDate::from_ymd_opt(2026, 9, 1).ok_or(ErreurDemo::Manifeste)?,
            au: NaiveDate::from_ymd_opt(2027, 8, 31).ok_or(ErreurDemo::Manifeste)?,
        };
        ent.cg_ouvrir_exercice_a(etab, admin, "admin", &b, chrono::Utc::now())
            .await
            .map_err(etape("exercice"))?;
        n += 1;
    }
    let plan = ent
        .cg_plan_a(etab, admin, "admin")
        .await
        .map_err(etape("plan comptable"))?;
    let mut sans_parent = Vec::new();
    for (numero, libelle) in COMPTES_MANQUANTS {
        if plan.iter().any(|c| c.numero == numero) {
            continue;
        }
        let b = ent_types::comptabilite::AjouterCompteBody {
            numero: numero.into(),
            libelle: libelle.into(),
        };
        match ent
            .cg_ajouter_compte_a(etab, admin, "admin", &b, chrono::Utc::now())
            .await
        {
            Ok(_) => n += 1,
            // Le plan livré n'a aucun compte parent (un sous-compte prolonge un compte existant) : à signaler, pas à forcer.
            Err(e) if e.to_string().contains("aucun compte parent") => sans_parent.push(numero),
            Err(e) => return Err(etape("compte comptable")(e)),
        }
    }
    Ok((n, sans_parent))
}

/// Palier 8 : activation du module santé (B6 de la répétition à blanc). Parcours réel : un rôle « DPO (démo) » pour la
/// déléguée à la protection des données, qui atteste l'avis favorable N-1 ; un rôle « Santé (démo) » pour la cheffe
/// d'établissement (demande, activation, cercle de soins) ; l'infirmière scolaire entre dans le cercle. Rejouable (déjà en N-1 : rien).
/// Retourne le nombre d'éléments créés.
pub async fn charger_sante(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<usize, ErreurDemo> {
    use ent_auth::{Action, Portee};
    use ent_db::sante_s1::{AjoutMembre, Attester};
    use ent_db::{Droit, RoleSaisie};
    // Les droits de santé de la cheffe d'établissement viennent du rôle « Santé (démo) » : le créer d'abord si besoin.
    let mut n = 0;
    let roles = ent
        .list_roles_for_actor(etab, admin, "admin")
        .await
        .map_err(etape("rôles"))?;
    let creer = |nom: &'static str, actions: Vec<Action>| {
        let existant = roles.iter().find(|r| r.nom == nom).map(|r| r.id);
        (nom, actions, existant)
    };
    let a_creer = [
        creer(
            "Santé (démo)",
            vec![
                Action::SanteModuleLire,
                Action::SanteModuleGerer,
                Action::SanteCercleGerer,
                Action::SanteJournalLire,
            ],
        ),
        creer(
            "DPO (démo)",
            vec![
                Action::SanteModuleLire,
                Action::SanteModuleAttester,
                Action::SanteJournalLire,
            ],
        ),
    ];
    let mut ids = Vec::new();
    for (nom, actions, existant) in a_creer {
        let id = match existant {
            Some(id) => id,
            None => {
                let droits = actions
                    .into_iter()
                    .map(|action| Droit {
                        action,
                        portee: Portee::Etablissement,
                        cibles: vec![],
                    })
                    .collect();
                n += 1;
                ent.creer_role_for_actor(
                    etab,
                    admin,
                    "admin",
                    RoleSaisie {
                        nom: nom.into(),
                        description: Some("Rôle de démonstration".into()),
                        modele: None,
                        droits,
                    },
                )
                .await
                .map_err(etape("rôle santé"))?
                .id
            }
        };
        ids.push(id);
    }
    // Comptes : DPO (fonction du fichier 07) et infirmière, via le fichier des comptes.
    let pers = jeu
        .tables
        .get("07_personnels")
        .ok_or(ErreurDemo::Lecture("07_personnels".into()))?;
    let comptes = jeu
        .tables
        .get("14_comptes")
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (pid, pfon) = (pers.colonne("id"), pers.colonne("fonction"));
    let (cs, cm, cw) = (
        comptes.colonne("sujet_id"),
        comptes.colonne("courriel"),
        comptes.colonne("mot_de_passe_demo"),
    );
    let trouver = |motif: &str| -> Option<(&str, &str)> {
        let i = pfon.iter().position(|f| f.contains(motif))?;
        let j = cs.iter().position(|s| *s == pid[i])?;
        Some((cm[j], cw[j]))
    };
    let (Some(dpo), Some(inf), Some(chef)) = (
        trouver("protection des données"),
        trouver("Infirmière"),
        trouver("Cheffe d'établissement"),
    ) else {
        return Err(ErreurDemo::Manifeste);
    };
    let dpo_s = ent
        .login(dpo.0, dpo.1, etab)
        .await
        .map_err(etape("connexion du DPO"))?;
    let inf_s = ent
        .login(inf.0, inf.1, etab)
        .await
        .map_err(etape("connexion de l'infirmière"))?;
    // Personne ne s'accorde à soi-même un droit de santé : l'admin le donne à la cheffe d'établissement, qui agit.
    let chef_s = ent
        .login(chef.0, chef.1, etab)
        .await
        .map_err(etape("connexion de la cheffe d'établissement"))?;
    let (chef_id, chef_role) = (chef_s.user_id, chef_s.role.as_str());
    let _ = ent
        .attribuer_role_for_actor(etab, admin, "admin", ids[0], chef_id, None)
        .await;
    let _ = ent
        .attribuer_role_for_actor(etab, admin, "admin", ids[1], dpo_s.user_id, None)
        .await;

    let e = ent
        .sante_module_etat_for_actor(etab, chef_id, chef_role)
        .await
        .map_err(etape("état du module santé"))?;
    if e.niveau == "n1" {
        return Ok(n);
    }
    if e.demande.is_none() {
        ent.sante_module_demander_for_actor(etab, chef_id, chef_role, "n1")
            .await
            .map_err(etape("demande N-1"))?;
        n += 1;
    }
    let jour = ent_demo_jour();
    if e.attestation_en_vigueur.is_none() {
        let a = Attester {
            niveau: "n1".into(),
            avis: "favorable".into(),
            reference: "Avis DPO démo n° 2026-01 (fictif)".into(),
            avis_le: jour,
            document_id: None,
        };
        ent.sante_module_attester_for_actor(etab, dpo_s.user_id, &dpo_s.role, a)
            .await
            .map_err(etape("attestation du DPO"))?;
        n += 1;
    }
    if !e.cercle.iter().any(|m| m.user_id == inf_s.user_id) {
        let m = AjoutMembre {
            user_id: inf_s.user_id,
            fonction: "infirmier".into(),
            du: jour,
            au: None,
        };
        ent.sante_cercle_ajouter_for_actor(etab, chef_id, chef_role, m)
            .await
            .map_err(etape("cercle de soins"))?;
        n += 1;
    }
    ent.sante_module_activer_for_actor(etab, chef_id, chef_role, "n1")
        .await
        .map_err(etape("activation N-1"))?;
    n += 1;
    Ok(n)
}

/// Jour civil de l'établissement (Paris) : une date UTC est la veille entre minuit à Paris et minuit UTC, et le cercle
/// de soins refuse alors la désignation comme rétroactive.
pub(crate) fn ent_demo_jour() -> NaiveDate {
    domain_eleve::horloge::jour_paris()
}

/// Palier 9 : enseignements (fichier 08) : un cours par couple (classe, matière) et le professeur qui le tient, avec le
/// professeur principal. Rejouable (un cours déjà ouvert pour la classe et la matière est conservé, son service aussi).
/// Retourne `(cours créés, services posés)`.
pub async fn charger_enseignements(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<(usize, usize), ErreurDemo> {
    use ent_db::structure_cours::CoursSaisie;
    let acteur = Acteur {
        etablissement_id: etab,
        user_id: admin,
        role: "admin",
    };
    let t = jeu
        .tables
        .get("08_enseignements")
        .ok_or(ErreurDemo::Lecture("08_enseignements".into()))?;
    let comptes = jeu
        .tables
        .get("14_comptes")
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (cs, cm, cw) = (
        comptes.colonne("sujet_id"),
        comptes.colonne("courriel"),
        comptes.colonne("mot_de_passe_demo"),
    );

    let annees = ent.ref_annees(&acteur).await.map_err(etape("années"))?;
    let libelle = champ(jeu, "02_annees_periodes", "annee")
        .first()
        .copied()
        .unwrap_or("2026-2027")
        .to_string();
    let annee = annees
        .into_iter()
        .find(|a| a.libelle == libelle)
        .ok_or(ErreurDemo::Manifeste)?
        .id;
    let classes = ent
        .referentiel_classes("admin", etab, Some(annee), chrono::Utc::now().date_naive())
        .await
        .map_err(refus)?;
    let matieres = ent.list_matieres(etab).await.map_err(refus)?;
    let existants = ent
        .structure_cours_liste(&acteur, Some(annee), None, None, false, false)
        .await
        .map_err(etape("cours existants"))?;

    let mut profs: std::collections::HashMap<String, Uuid> = std::collections::HashMap::new();
    let mut principaux: Vec<(Uuid, Uuid)> = Vec::new();
    let (mut cours_crees, mut services) = (0, 0);
    let (c_classe, c_mat, c_ens, c_h, c_pp) = (
        t.colonne("classe"),
        t.colonne("matiere"),
        t.colonne("enseignant_id"),
        t.colonne("heures_hebdo"),
        t.colonne("professeur_principal"),
    );
    for i in 0..c_classe.len() {
        let classe = classes
            .iter()
            .find(|c| c.code == c_classe[i])
            .ok_or(ErreurDemo::Manifeste)?;
        let matiere = matieres
            .iter()
            .find(|m| m.code == c_mat[i])
            .ok_or(ErreurDemo::Manifeste)?;
        let prof = match profs.get(c_ens[i]) {
            Some(u) => *u,
            None => {
                let j = cs
                    .iter()
                    .position(|s| *s == c_ens[i])
                    .ok_or(ErreurDemo::Manifeste)?;
                let u = ent
                    .login(cm[j], cw[j], etab)
                    .await
                    .map_err(etape("connexion du professeur"))?
                    .user_id;
                profs.insert(c_ens[i].to_string(), u);
                u
            }
        };
        let cours = match existants
            .iter()
            .find(|c| c.classe_id == Some(classe.id) && c.matiere_id == Some(matiere.id))
        {
            Some(c) => c.clone(),
            None => {
                let s = CoursSaisie {
                    classe_id: Some(classe.id),
                    groupe_id: None,
                    matiere_id: Some(matiere.id),
                    libelle: None,
                    offre_id: None,
                    heures_hebdo: c_h[i].replace(',', ".").parse().ok(),
                    semaines: None,
                    ouvert_le: None,
                };
                cours_crees += 1;
                ent.structure_cours_creer(&acteur, s)
                    .await
                    .map_err(etape("cours"))?
            }
        };
        if cours.nb_services == 0 {
            ent.structure_cours_pourvoir(&acteur, cours.id, prof, c_pp[i] == "1")
                .await
                .map_err(etape("service du professeur"))?;
            services += 1;
        }
        if c_pp[i] == "1" {
            principaux.push((classe.id, prof));
        }
    }
    nommer_principaux(ent, etab, admin, annee, &principaux).await?;
    Ok((cours_crees, services))
}

/// La mission de professeur principal, que lisent « Ma classe », l'orientation ou les stages : le service
/// d'enseignement seul ne la donne pas. Rejouable (une classe qui a déjà son professeur principal est laissée).
async fn nommer_principaux(
    ent: &PgEnt,
    etab: Uuid,
    admin: Uuid,
    annee: Uuid,
    principaux: &[(Uuid, Uuid)],
) -> Result<(), ErreurDemo> {
    let tableau = ent
        .tableau_pp_for_actor(etab, admin, "admin", Some(annee))
        .await
        .map_err(etape("professeurs principaux"))?;
    let debut = ent
        .ref_annees(&Acteur {
            etablissement_id: etab,
            user_id: admin,
            role: "admin",
        })
        .await
        .map_err(etape("années"))?
        .into_iter()
        .find(|a| a.id == annee)
        .ok_or(ErreurDemo::Manifeste)?
        .date_debut;
    let mut nominations = Vec::new();
    for (classe, prof) in principaux {
        if !tableau.classes_sans_pp.contains(classe) {
            continue;
        }
        if let Some(agent) = ent
            // Au jour du chargement : les engagements du jeu peuvent commencer après la rentrée.
            .agent_du_compte(etab, *prof, chrono::Utc::now().date_naive())
            .await
            .map_err(etape("agent du professeur principal"))?
        {
            nominations.push(ent_types::personnels_missions::PpClasseBody {
                classe_id: *classe,
                agent_id: agent.agent_id,
            });
        }
    }
    if !nominations.is_empty() {
        let corps = ent_types::personnels_missions::NommerPpLotBody {
            nominations,
            du: Some(debut),
            au: None,
            annee_id: Some(annee),
        };
        ent.nommer_pp_lot_for_actor(etab, admin, "admin", &corps)
            .await
            .map_err(etape("nomination des professeurs principaux"))?;
    }
    Ok(())
}

/// Palier 10 : grille horaire du jeu, version d'emploi du temps « de démonstration » et publication (fichier 06). Les
/// créneaux des classes sont posés ; ceux des groupes de spécialités attendent leurs groupes (palier suivant). La
/// publication prend effet au début de l'année (forçage motivé, direction) pour que l'historique du jeu ait ses séances.
/// Rejouable (une version de ce libellé existe : rien). Retourne `(placements posés, créneaux de groupe laissés)`.
pub async fn charger_edt(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<(usize, usize), ErreurDemo> {
    use ent_db::edt_versions::{NouveauPlacement, PositionPlacement};
    use ent_db::CreneauGrilleSaisie;
    const LIBELLE: &str = "EDT de démonstration 2026-2027";
    let acteur = Acteur {
        etablissement_id: etab,
        user_id: admin,
        role: "admin",
    };
    let t = jeu
        .tables
        .get("06_edt_creneaux")
        .ok_or(ErreurDemo::Lecture("06_edt_creneaux".into()))?;
    let annees = ent.ref_annees(&acteur).await.map_err(etape("années"))?;
    let libelle = champ(jeu, "02_annees_periodes", "annee")
        .first()
        .copied()
        .unwrap_or("2026-2027")
        .to_string();
    let annee = annees
        .into_iter()
        .find(|a| a.libelle == libelle)
        .ok_or(ErreurDemo::Manifeste)?;

    let versions = ent
        .edt_versions(&acteur, annee.id)
        .await
        .map_err(etape("versions d'EDT"))?;
    let existante = versions.iter().find(|v| v.libelle == LIBELLE).cloned();
    if existante.as_ref().is_some_and(|v| v.publiee_le.is_some()) {
        return Ok((0, 0));
    }

    // Droits de publication : rôle « EDT (démo) » pour l'admin (publier, forcer l'effet au début de l'année).
    {
        use ent_auth::{Action, Portee};
        use ent_db::{Droit, RoleSaisie};
        const NOM: &str = "EDT (démo)";
        let roles = ent
            .list_roles_for_actor(etab, admin, "admin")
            .await
            .map_err(etape("rôles"))?;
        let role = match roles.iter().find(|r| r.nom == NOM) {
            Some(r) => r.id,
            None => {
                let droits = [
                    Action::EdtGerer,
                    Action::EdtPublier,
                    Action::EdtForcerConflit,
                ]
                .into_iter()
                .map(|action| Droit {
                    action,
                    portee: Portee::Etablissement,
                    cibles: vec![],
                })
                .collect();
                ent.creer_role_for_actor(
                    etab,
                    admin,
                    "admin",
                    RoleSaisie {
                        nom: NOM.into(),
                        description: Some("Rôle de démonstration".into()),
                        modele: None,
                        droits,
                    },
                )
                .await
                .map_err(etape("rôle EDT"))?
                .id
            }
        };
        let _ = ent
            .attribuer_role_for_actor(etab, admin, "admin", role, admin, None)
            .await;
    }
    if let Some(v) = existante {
        return publier_edt(ent, &acteur, v.id, annee.date_debut)
            .await
            .map(|_| (0, 0));
    }

    // Grille : les horaires du jeu (codes M1…S4 du fichier 06).
    let mut grille: Vec<CreneauGrilleSaisie> = Vec::new();
    let (cc, cd, cf) = (t.colonne("creneau"), t.colonne("debut"), t.colonne("fin"));
    for i in 0..cc.len() {
        if grille.iter().any(|g| g.code == cc[i]) {
            continue;
        }
        let h = |s: &str| chrono::NaiveTime::parse_from_str(s, "%H:%M").map_err(refus);
        grille.push(CreneauGrilleSaisie {
            code: cc[i].into(),
            libelle: format!("Créneau {}", cc[i]),
            demi_journee: if cc[i].starts_with('M') {
                "matin"
            } else {
                "apres_midi"
            }
            .into(),
            heure_debut: h(cd[i])?,
            heure_fin: h(cf[i])?,
        });
    }
    grille.sort_by_key(|g| g.heure_debut);
    ent.ref_definir_grille(&acteur, None, &grille)
        .await
        .map_err(etape("grille horaire"))?;

    let classes = ent
        .referentiel_classes(
            "admin",
            etab,
            Some(annee.id),
            chrono::Utc::now().date_naive(),
        )
        .await
        .map_err(refus)?;
    let matieres = ent.list_matieres(etab).await.map_err(refus)?;
    let salles = ent
        .list_salles_for_actor(etab, "admin")
        .await
        .map_err(refus)?;
    let cours = ent
        .structure_cours_liste(&acteur, Some(annee.id), None, None, false, false)
        .await
        .map_err(etape("cours"))?;

    let groupes_vues = ent
        .structure_groupes_liste(
            &acteur,
            Some(annee.id),
            None,
            None,
            false,
            Some(annee.date_debut),
        )
        .await
        .map_err(etape("groupes"))?;
    let version = ent
        .edt_version_creer(&acteur, annee.id, LIBELLE, None, None)
        .await
        .map_err(etape("version d'EDT"))?;
    let (cl, cg, cm, cs, cj) = (
        t.colonne("classe"),
        t.colonne("groupe"),
        t.colonne("matiere"),
        t.colonne("salle"),
        t.colonne("jour"),
    );
    let (mut poses, mut groupes) = (0, 0);
    for i in 0..cl.len() {
        let c = if cl[i].is_empty() {
            // Créneau d'un groupe de spécialité : son cours existe si `charger_groupes` est passé avant.
            let Some(g) = groupes_vues.iter().find(|g| g.code == cg[i]) else {
                groupes += 1;
                continue;
            };
            let Some(c) = cours.iter().find(|c| c.groupe_id == Some(g.id)) else {
                groupes += 1;
                continue;
            };
            c
        } else {
            let classe = classes
                .iter()
                .find(|c| c.code == cl[i])
                .ok_or(ErreurDemo::Manifeste)?;
            let matiere = matieres
                .iter()
                .find(|m| m.code == cm[i])
                .ok_or(ErreurDemo::Manifeste)?;
            cours
                .iter()
                .find(|c| c.classe_id == Some(classe.id) && c.matiere_id == Some(matiere.id))
                .ok_or(ErreurDemo::Manifeste)?
        };
        let jour: i16 = match cj[i] {
            "lundi" => 1,
            "mardi" => 2,
            "mercredi" => 3,
            "jeudi" => 4,
            "vendredi" => 5,
            "samedi" => 6,
            _ => return Err(ErreurDemo::Manifeste),
        };
        let lieux = salles
            .iter()
            .find(|s| s.code == cs[i])
            .map(|s| vec![s.id])
            .unwrap_or_default();
        let cmd = NouveauPlacement {
            version_id: version.id,
            cours_id: c.id,
            position: PositionPlacement {
                jour_semaine: jour,
                creneau_debut_code: cc[i].into(),
                duree_creneaux: 1,
                semaine_type: "toutes".into(),
                lieux,
            },
        };
        ent.edt_placement_creer(&acteur, cmd)
            .await
            .map_err(etape("placement d'EDT"))?;
        poses += 1;
    }
    let codes: Vec<String> = grille.iter().map(|g| g.code.clone()).collect();
    poses +=
        crate::charger_edt_postbac::placer(ent, jeu, &acteur, annee.id, version.id, &codes).await?;
    publier_edt(ent, &acteur, version.id, annee.date_debut).await?;
    Ok((poses, groupes))
}

async fn publier_edt(
    ent: &PgEnt,
    acteur: &Acteur<'_>,
    version: Uuid,
    debut: NaiveDate,
) -> Result<(), ErreurDemo> {
    use ent_db::edt_publication::CmdPublier;
    let r = ent
        .edt_publier(
            acteur,
            &CmdPublier {
                version_id: version,
                a_partir_du: Some(debut),
                forcer_effet_immediat: Some("Chargement de la démonstration (jeu fictif)".into()),
                deux_temps: Some(false),
                ..Default::default()
            },
        )
        .await
        .map_err(etape("publication de l'EDT"))?;
    if !r.applique && !r.diffusee {
        eprintln!("publication non appliquée : {:?}", r.bloquants);
        return Err(ErreurDemo::Manifeste);
    }
    Ok(())
}

/// Palier 11 : groupes de spécialités (fichiers 08b et 13). Un groupe d'enseignement par (niveau, code), ses membres
/// (dès le début de l'année), un cours par groupe et le professeur qui le tient. Les créneaux de ces cours sont posés par
/// `charger_edt` (à lancer après). Rejouable. Retourne `(groupes, membres ajoutés, cours de groupe)`.
pub async fn charger_groupes(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<(usize, usize, usize), ErreurDemo> {
    use ent_db::structure_composition::CompositionSaisie;
    use ent_db::structure_cours::CoursSaisie;
    use ent_db::structure_groupes::GroupeSaisie;
    let acteur = Acteur {
        etablissement_id: etab,
        user_id: admin,
        role: "admin",
    };
    let g8 = jeu
        .tables
        .get("08b_groupes_specialites")
        .ok_or(ErreurDemo::Lecture("08b".into()))?;
    let g13 = jeu
        .tables
        .get("13_eleves_specialites")
        .ok_or(ErreurDemo::Lecture("13".into()))?;
    let eleves = jeu
        .tables
        .get("11_eleves")
        .ok_or(ErreurDemo::Lecture("11_eleves".into()))?;
    let comptes = jeu
        .tables
        .get("14_comptes")
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let annees = ent.ref_annees(&acteur).await.map_err(etape("années"))?;
    let libelle_annee = champ(jeu, "02_annees_periodes", "annee")
        .first()
        .copied()
        .unwrap_or("2026-2027")
        .to_string();
    let annee = annees
        .into_iter()
        .find(|a| a.libelle == libelle_annee)
        .ok_or(ErreurDemo::Manifeste)?;

    let matieres = ent.list_matieres(etab).await.map_err(refus)?;
    let classes_ref = ent
        .referentiel_classes(
            "admin",
            etab,
            Some(annee.id),
            chrono::Utc::now().date_naive(),
        )
        .await
        .map_err(refus)?;
    let mut groupes = ent
        .structure_groupes_liste(
            &acteur,
            Some(annee.id),
            None,
            None,
            false,
            Some(annee.date_debut),
        )
        .await
        .map_err(etape("groupes"))?;
    let mut cours = ent
        .structure_cours_liste(&acteur, Some(annee.id), None, None, false, false)
        .await
        .map_err(etape("cours"))?;
    let (mut n_groupes, mut n_membres, mut n_cours) = (0, 0, 0);
    let mut profs: std::collections::HashMap<String, Uuid> = std::collections::HashMap::new();
    let (cs, cm, cw) = (
        comptes.colonne("sujet_id"),
        comptes.colonne("courriel"),
        comptes.colonne("mot_de_passe_demo"),
    );
    let (gn, gc, gl, gp, gh) = (
        g8.colonne("niveau"),
        g8.colonne("code"),
        g8.colonne("libelle"),
        g8.colonne("enseignant_id"),
        g8.colonne("heures_hebdo"),
    );
    let mut ids: std::collections::HashMap<String, Uuid> = std::collections::HashMap::new();
    for i in 0..gn.len() {
        let cle = format!("{}|{}", gn[i], gc[i]);
        // Classes d'origine : celles du même niveau (un cours sans classe d'origine ne se publie pas dans l'EDT).
        let origines: Vec<Uuid> = jeu
            .tables
            .get("03_classes")
            .map(|t| {
                t.colonne("code")
                    .into_iter()
                    .zip(t.colonne("niveau"))
                    .filter(|(_, n)| *n == gn[i])
                    .filter_map(|(c, _)| classes_ref.iter().find(|x| x.code == c).map(|x| x.id))
                    .collect()
            })
            .unwrap_or_default();
        let groupe = match groupes.iter().find(|g| g.code == cle) {
            Some(g) => g.clone(),
            None => {
                let g = ent
                    .structure_groupe_creer(
                        &acteur,
                        GroupeSaisie {
                            code: cle.clone(),
                            libelle: Some(gl[i].into()),
                            nature: "enseignement".into(),
                            classes: origines.clone(),
                            offre_id: None,
                            capacite: None,
                            capacite_bloquante: false,
                            annee_id: Some(annee.id),
                            ouvert_le: Some(annee.date_debut),
                            ouvre_droits: None,
                        },
                    )
                    .await
                    .map_err(etape("groupe"))?;
                n_groupes += 1;
                groupes.push(g.clone());
                g
            }
        };
        ids.insert(cle, groupe.id);
        let prefixe = gc[i].split('-').next().unwrap_or("");
        let matiere = matieres.iter().find(|m| m.code == prefixe).map(|m| m.id);
        let c = match cours.iter().find(|c| c.groupe_id == Some(groupe.id)) {
            Some(c) => c.clone(),
            None => {
                let c = ent
                    .structure_cours_creer(
                        &acteur,
                        CoursSaisie {
                            classe_id: None,
                            groupe_id: Some(groupe.id),
                            matiere_id: matiere,
                            libelle: Some(gl[i].into()),
                            offre_id: None,
                            heures_hebdo: gh[i].replace(',', ".").parse().ok(),
                            semaines: None,
                            ouvert_le: None,
                        },
                    )
                    .await
                    .map_err(etape("cours de groupe"))?;
                n_cours += 1;
                cours.push(c.clone());
                c
            }
        };
        if c.nb_services == 0 {
            let prof = match profs.get(gp[i]) {
                Some(u) => *u,
                None => {
                    let j = cs
                        .iter()
                        .position(|s| *s == gp[i])
                        .ok_or(ErreurDemo::Manifeste)?;
                    let u = ent
                        .login(cm[j], cw[j], etab)
                        .await
                        .map_err(etape("connexion du professeur"))?
                        .user_id;
                    profs.insert(gp[i].to_string(), u);
                    u
                }
            };
            ent.structure_cours_pourvoir(&acteur, c.id, prof, false)
                .await
                .map_err(etape("service du professeur de groupe"))?;
        }
    }

    // Membres : élève du jeu (fichier 13) -> numéro interne (fichier 11) -> élève créé.
    let (e_id, e_num) = (eleves.colonne("id"), eleves.colonne("numero_interne"));
    let (m_el, m_ni, m_co) = (
        g13.colonne("eleve_id"),
        g13.colonne("niveau"),
        g13.colonne("groupe_code"),
    );
    let mut par_groupe: std::collections::BTreeMap<String, Vec<Uuid>> =
        std::collections::BTreeMap::new();
    let mut crees: std::collections::HashMap<String, Uuid> = std::collections::HashMap::new();
    for i in 0..m_el.len() {
        let badge = e_id
            .iter()
            .position(|x| *x == m_el[i])
            .map(|k| e_num[k])
            .ok_or(ErreurDemo::Manifeste)?;
        let eleve = match crees.get(badge) {
            Some(u) => *u,
            None => {
                let r = ent
                    .search_eleves(etab, badge, 5, domain_eleve::NiveauIdentite::Complet)
                    .await
                    .map_err(etape("recherche d'élève"))?;
                let e = r
                    .iter()
                    .find(|e| e.numero_badge.as_deref() == Some(badge))
                    .ok_or(ErreurDemo::Manifeste)?;
                crees.insert(badge.to_string(), e.id);
                e.id
            }
        };
        par_groupe
            .entry(format!("{}|{}", m_ni[i], m_co[i]))
            .or_default()
            .push(eleve);
    }
    for (cle, entrants) in par_groupe {
        let gid = *ids.get(&cle).ok_or(ErreurDemo::Manifeste)?;
        let r = ent
            .structure_composition_modifier(
                &acteur,
                gid,
                CompositionSaisie {
                    entrants,
                    sortants: vec![],
                    date_effet: Some(annee.date_debut),
                    motif_code: Some("rentree".into()),
                    apercu: false,
                },
            )
            .await
            .map_err(etape("composition du groupe"))?;
        n_membres += r.entrants.len();
    }
    Ok((n_groupes, n_membres, n_cours))
}

/// Palier 12 : rôle « Paie et RH (démo) » (aucun profil n'a ces droits par défaut, D-017), attribué à la gestionnaire RH
/// et paie et à la direction (cheffe d'établissement). Les données de paie (fichiers 50 à 52) viennent au palier suivant.
/// Rejouable. Retourne le nombre de rôles créés.
pub async fn charger_roles_paie(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<usize, ErreurDemo> {
    use ent_auth::{Action, Portee};
    use ent_db::{Droit, RoleSaisie};
    const NOM: &str = "Paie et RH (démo)";
    let mut n = 0;
    let roles = ent
        .list_roles_for_actor(etab, admin, "admin")
        .await
        .map_err(etape("rôles"))?;
    let role = match roles.iter().find(|r| r.nom == NOM) {
        Some(r) => r.id,
        None => {
            let droits = [
                Action::RhParametrer,
                Action::RhDossierLire,
                Action::RhDossierGerer,
                Action::RhContratPreparer,
                Action::RhContratSigner,
                Action::RhEcheancesLire,
                Action::RhRegistreLire,
                Action::RhRecruter,
                Action::RhTempsGerer,
                Action::RhTempsValider,
                Action::RhSstGerer,
                Action::RhEntretiensGerer,
                Action::RhFormationGerer,
                Action::RhRapports,
                Action::RhRegimeLire,
                Action::RhRegimeConfirmer,
                Action::RhEtatsExporter,
                Action::RhPayeurParametrer,
                Action::RhEtatArreter,
                Action::RhPublicGerer,
                Action::RhCollectiviteGerer,
                Action::PaieRemunerationsGerer,
                Action::PaieIbanValider,
                Action::PaiePayer,
                Action::PaieDsnDeposer,
                Action::PaieDsnGenerer,
                Action::PaieLireRemunerations,
                Action::PaieVariablesGerer,
                Action::PaieVariablesDecider,
                Action::PaieArreter,
                Action::PaieExporter,
                Action::PaieBulletinsLire,
                Action::PaieLireAgrege,
                Action::PaieCalculer,
                Action::PaieValider,
            ]
            .into_iter()
            .map(|action| Droit {
                action,
                portee: Portee::Etablissement,
                cibles: vec![],
            })
            .collect();
            n += 1;
            ent.creer_role_for_actor(
                etab,
                admin,
                "admin",
                RoleSaisie {
                    nom: NOM.into(),
                    description: Some("Rôle de démonstration".into()),
                    modele: None,
                    droits,
                },
            )
            .await
            .map_err(etape("rôle paie"))?
            .id
        }
    };
    let pers = jeu
        .tables
        .get("07_personnels")
        .ok_or(ErreurDemo::Lecture("07_personnels".into()))?;
    let comptes = jeu
        .tables
        .get("14_comptes")
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (pid, pfon) = (pers.colonne("id"), pers.colonne("fonction"));
    let (cs, cm, cw) = (
        comptes.colonne("sujet_id"),
        comptes.colonne("courriel"),
        comptes.colonne("mot_de_passe_demo"),
    );
    for motif in ["Gestionnaire (RH et paie)", "Cheffe d'établissement"] {
        let Some(i) = pfon.iter().position(|f| *f == motif) else {
            continue;
        };
        let Some(j) = cs.iter().position(|s| *s == pid[i]) else {
            continue;
        };
        let u = ent
            .login(cm[j], cw[j], etab)
            .await
            .map_err(etape("connexion"))?
            .user_id;
        let _ = ent
            .attribuer_role_for_actor(etab, admin, "admin", role, u, None)
            .await;
    }
    let _ = ent
        .attribuer_role_for_actor(etab, admin, "admin", role, admin, None)
        .await;

    // Le président de l'OGEC, non salarié, valide la paie à l'écran (la cheffe figure dans le calcul). Il ne fait que valider :
    // sans `paie.calculer`, il ne voit ni net ni impôt. Jeu sans ce compte : rien à faire.
    const VALIDATION: &str = "Validation de la paie (démo)";
    let Some(j) = pfon
        .iter()
        .position(|f| *f == "Président de l'OGEC (bénévole)")
        .and_then(|i| cs.iter().position(|s| *s == pid[i]))
    else {
        return Ok(n);
    };
    let role = match roles.iter().find(|r| r.nom == VALIDATION) {
        Some(r) => r.id,
        None => {
            n += 1;
            ent.creer_role_for_actor(
                etab,
                admin,
                "admin",
                RoleSaisie {
                    nom: VALIDATION.into(),
                    description: Some("Rôle de démonstration".into()),
                    modele: None,
                    droits: vec![Droit {
                        action: Action::PaieValider,
                        portee: Portee::Etablissement,
                        cibles: vec![],
                    }],
                },
            )
            .await
            .map_err(etape("rôle de validation de la paie"))?
            .id
        }
    };
    let u = ent
        .login(cm[j], cw[j], etab)
        .await
        .map_err(etape("connexion du président"))?
        .user_id;
    let _ = ent
        .attribuer_role_for_actor(etab, admin, "admin", role, u, None)
        .await;
    Ok(n)
}

/// Palier 13 : périodes de notes (T1, T2, T3 du fichier 02). Sans elles, l'écran « Évaluations » des professeurs répond
/// « Aucune période de notes » et aucune évaluation ne peut être créée (répétition du 2026-12-19). Passe par le service
/// métier `creer_note_periode` ; un trigger rapatrie la période dans le référentiel. Rejouable : un code déjà présent
/// n'est pas recréé. Retourne le nombre de périodes créées.
pub async fn charger_periodes_notes(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
) -> Result<usize, ErreurDemo> {
    let existantes = ent
        .list_note_periodes(etab)
        .await
        .map_err(etape("périodes de notes"))?;
    let mut n = 0;
    for p in periodes_du_jeu(jeu)? {
        if existantes.iter().any(|e| e.code == p.code) {
            continue;
        }
        ent.creer_note_periode(ent_db::CreerNotePeriode {
            etablissement_id: etab,
            code: p.code,
            libelle: p.libelle,
            date_debut: p.date_debut,
            date_fin: p.date_fin,
            actor_user_id: None,
        })
        .await
        .map_err(etape("période de notes"))?;
        n += 1;
    }
    Ok(n)
}

/// Palier 13 : données de comptabilité (fichiers 41, 44, 45) par les services métier : fournisseurs, écritures saisies
/// en brouillard puis validées quand le jeu les donne validées, budget proposé puis voté. Rejouable : chaque bloc est
/// ignoré s'il existe déjà des données. Retourne (fournisseurs, écritures, lignes de budget) créés et la liste des
/// refus rencontrés (le chargeur continue : un refus est un constat, pas une panne).
pub async fn charger_compta_donnees(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<(usize, usize, usize, Vec<String>), ErreurDemo> {
    use ent_types::comptabilite::{
        CreerBudgetBody, LigneBudgetBody, LigneOdBody, SaisirOdBody, ValiderBody, VoterBudgetBody,
    };
    use ent_types::comptabilite_achats::{CreerFournisseurBody, FiltreFournisseurs};
    let (mut nf, mut ne, mut nb) = (0, 0, 0);
    let mut refus_vus: Vec<String> = Vec::new();
    let maintenant = chrono::Utc::now();

    // Fournisseurs.
    let existants = ent
        .cg_fournisseurs_a(etab, admin, "admin", &FiltreFournisseurs::default())
        .await
        .map_err(etape("fournisseurs"))?;
    if existants.is_empty() {
        if let Some(t) = jeu.tables.get("41_fournisseurs") {
            for nom in t.colonne("nom") {
                let b = CreerFournisseurBody {
                    raison_sociale: nom.to_string(),
                    delai_reglement_jours: Some(30),
                    ..Default::default()
                };
                match ent
                    .cg_creer_fournisseur_a(etab, admin, "admin", &b, maintenant)
                    .await
                {
                    Ok(_) => nf += 1,
                    Err(e) => refus_vus.push(format!("fournisseur {nom} : {e}")),
                }
            }
        }
    }

    // Écritures du jeu, regroupées par `ecriture_id`.
    let exercices = ent
        .cg_exercices_a(etab, admin, "admin")
        .await
        .map_err(etape("exercices"))?;
    let Some(exo) = exercices.first() else {
        return Ok((nf, ne, nb, refus_vus));
    };
    let deja = ent
        .cg_ecritures_a(etab, admin, "admin", exo.id, None, None)
        .await
        .map_err(etape("écritures"))?;
    if deja.is_empty() {
        if let Some(t) = jeu.tables.get("45_compta_ecritures") {
            let (eid, jr, dt, pc, lb, cp, de, cr, st) = (
                t.colonne("ecriture_id"),
                t.colonne("journal"),
                t.colonne("date"),
                t.colonne("piece"),
                t.colonne("libelle"),
                t.colonne("compte"),
                t.colonne("debit_centimes"),
                t.colonne("credit_centimes"),
                t.colonne("statut"),
            );
            let mut ordre: Vec<&str> = Vec::new();
            for id in &eid {
                if !ordre.contains(id) {
                    ordre.push(id);
                }
            }
            let aux = t.colonne("auxiliaire");
            // Un compte collectif (401, 411, 421) exige un tiers : le jeu ne détaille pas les familles, un tiers récapitulatif
            // par compte et par auxiliaire est créé à la demande.
            let mut tiers: std::collections::HashMap<(String, String), Uuid> =
                std::collections::HashMap::new();
            let mut a_valider: Vec<Uuid> = Vec::new();
            for id in ordre {
                let idx: Vec<usize> = (0..eid.len()).filter(|&i| eid[i] == id).collect();
                let i0 = idx[0];
                let Ok(date) = NaiveDate::parse_from_str(dt[i0], "%Y-%m-%d") else {
                    continue;
                };
                // Ventes, achats et paie viennent de la facturation, des factures fournisseurs et du journal de paie
                // (paliers 14 à 16) : jamais d'une saisie.
                if matches!(jr[i0], "VT" | "HA" | "PA") {
                    continue;
                }
                // Encaissements des familles, rejets et paiements de fournisseurs : ces écritures naissent des faits (règlements
                // comptabilisés, lots de paiement). Les saisir aussi les compterait deux fois : le 411 et le 401 ne diraient
                // plus ce qui reste à encaisser ou à payer.
                if idx
                    .iter()
                    .any(|&i| cp[i].starts_with("401") || cp[i].starts_with("411"))
                {
                    continue;
                }
                for &i in &idx {
                    let type_tiers = match cp[i].get(..3) {
                        Some("401") => "fournisseur",
                        Some("411") => "client",
                        Some("421") => "personnel",
                        _ => continue,
                    };
                    let cle = (
                        cp[i].to_string(),
                        aux.get(i).map(|a| (*a).to_string()).unwrap_or_default(),
                    );
                    if tiers.contains_key(&cle) {
                        continue;
                    }
                    let b = ent_types::comptabilite::CreerTiersBody {
                        type_tiers: type_tiers.to_string(),
                        fin_compte_id: None,
                        compte_collectif_numero: Some(cle.0.clone()),
                    };
                    match ent
                        .cg_creer_tiers_a(etab, admin, "admin", &b, maintenant)
                        .await
                    {
                        Ok(x) => {
                            tiers.insert(cle, x.id);
                        }
                        Err(e) => {
                            if refus_vus.len() < 12 {
                                refus_vus.push(format!("tiers {} {} : {e}", cle.0, cle.1));
                            }
                        }
                    }
                }
                let lignes = idx
                    .iter()
                    .map(|&i| LigneOdBody {
                        compte_numero: cp[i].to_string(),
                        section_activite_id: None,
                        tiers_id: tiers
                            .get(&(
                                cp[i].to_string(),
                                aux.get(i).map(|a| (*a).to_string()).unwrap_or_default(),
                            ))
                            .copied(),
                        libelle: None,
                        debit_centimes: de[i].parse().unwrap_or(0),
                        credit_centimes: cr[i].parse().unwrap_or(0),
                        echeance: None,
                    })
                    .collect();
                let s = SaisirOdBody {
                    // Le jeu nomme `BQ` la banque (journal `BQ1` ici) ; les ventes et la paie ne se saisissent pas en
                    // opération diverse (elles viennent de la facturation et de la paie) : repli sur `OD`, signalé au bilan.
                    journal_code: Some(match jr[i0] {
                        "BQ" => "BQ1".to_string(),
                        "VT" | "PA" => "OD".to_string(),
                        autre => autre.to_string(),
                    }),
                    date_ecriture: date,
                    date_piece: Some(date),
                    piece_ref: Some(pc[i0].to_string()),
                    libelle: lb[i0].to_string(),
                    lignes,
                };
                match ent
                    .cg_saisir_od_a(etab, admin, "admin", &s, maintenant)
                    .await
                {
                    Ok(e) => {
                        ne += 1;
                        if st[i0] == "validee" {
                            a_valider.push(e.id);
                        }
                    }
                    Err(e) => {
                        let m = format!("écriture {} : {e}", pc[i0]);
                        if refus_vus.len() < 12 {
                            refus_vus.push(m);
                        }
                    }
                }
            }
            for lot in a_valider.chunks(200) {
                if let Err(e) = ent
                    .cg_valider_a(
                        etab,
                        admin,
                        "admin",
                        &ValiderBody {
                            ecriture_ids: lot.to_vec(),
                        },
                        maintenant,
                    )
                    .await
                {
                    refus_vus.push(format!("validation : {e}"));
                }
            }
        }
    }

    // Budget voté.
    let budgets = ent
        .cg_budgets_a(etab, admin, "admin", exo.id)
        .await
        .map_err(etape("budgets"))?;
    if budgets.is_empty() {
        if let Some(t) = jeu.tables.get("44_budget") {
            let b = ent
                .cg_creer_budget_a(
                    etab,
                    admin,
                    "admin",
                    &CreerBudgetBody {
                        exercice_id: exo.id,
                        libelle: "Budget 2026-2027".into(),
                        partir_du_realise_precedent: false,
                    },
                    maintenant,
                )
                .await
                .map_err(etape("budget"))?;
            let (cp, mt) = (t.colonne("compte"), t.colonne("montant_vote_centimes"));
            for i in 0..cp.len() {
                let l = LigneBudgetBody {
                    compte_numero: cp[i].to_string(),
                    montant_centimes: mt[i].parse().unwrap_or(0),
                    commentaire: None,
                };
                match ent
                    .cg_budget_ligne_a(etab, admin, "admin", b.id, &l, maintenant)
                    .await
                {
                    Ok(_) => nb += 1,
                    Err(e) => refus_vus.push(format!("budget {} : {e}", cp[i])),
                }
            }
            let _ = ent
                .cg_budget_proposer_a(etab, admin, "admin", b.id, maintenant)
                .await;
            if let Err(e) = ent
                .cg_budget_voter_a(
                    etab,
                    admin,
                    "admin",
                    b.id,
                    &VoterBudgetBody {
                        date_vote: NaiveDate::from_ymd_opt(2026, 6, 25)
                            .ok_or(ErreurDemo::Manifeste)?,
                        instance: "Conseil d'administration de l'OGEC".into(),
                        deliberation_ref: None,
                    },
                    maintenant,
                )
                .await
            {
                refus_vus.push(format!("vote du budget : {e}"));
            }
        }
    }
    Ok((nf, ne, nb, refus_vus))
}

/// Palier 14 : contrats de paie (fichier 50) par `rh_preparer_contrat_a` puis `rh_signer_contrat_a`. Le salarié est le
/// compte de connexion du personnel (fichier 14). Rejouable (un salarié qui a déjà un contrat est ignoré). Les bulletins
/// (51, 52) se recalculent : ils ne sont pas chargés ici.
pub async fn charger_paie_contrats(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<(usize, Vec<String>), ErreurDemo> {
    use ent_types::paie_rh::{
        DeclarerEmployeurBody, EnrolerSalarieBody, PreparerContratBody, SignerBody,
    };
    let Some(contrats) = jeu.tables.get("50_paie_contrats") else {
        return Ok((0, vec![]));
    };
    let comptes = jeu
        .tables
        .get("14_comptes")
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (mail, sujet, mdp, ts) = (
        comptes.colonne("courriel"),
        comptes.colonne("sujet_id"),
        comptes.colonne("mot_de_passe_demo"),
        comptes.colonne("type_sujet"),
    );
    let (pid, nat, qt, ent_d, fin) = (
        contrats.colonne("personnel_id"),
        contrats.colonne("nature"),
        contrats.colonne("quotite_pct"),
        contrats.colonne("date_entree"),
        contrats.colonne("fin"),
    );
    let jour = ent_demo_jour();
    let mut n = 0;
    let mut refus_vus = Vec::new();
    let employeurs = ent
        .rh_employeurs_a(etab, admin, "admin")
        .await
        .map_err(etape("employeurs"))?;
    let employeur = match employeurs.first() {
        Some(e) => e.id,
        None => {
            ent.rh_declarer_employeur_a(
                etab,
                admin,
                "admin",
                &DeclarerEmployeurBody {
                    raison_sociale: "OGEC Sainte-Aurore (fictif)".into(),
                    siret: "12345678900019".into(),
                    idcc: Some("3218".into()),
                    logiciel_paie: None,
                    gestionnaire_etablissement: Some(true),
                },
                chrono::Utc::now(),
            )
            .await
            .map_err(etape("employeur"))?
            .id
        }
    };
    // La signature est attestée par la direction (`rh.contrat.signer`), pas par l'administrateur du chargeur.
    let cheffe = (0..mail.len())
        .find(|&k| mail[k].starts_with("helene.vasseur@"))
        .ok_or(ErreurDemo::Lecture(
            "compte de la cheffe d'établissement".into(),
        ))?;
    let cheffe_id = ent
        .login(mail[cheffe], mdp[cheffe], etab)
        .await
        .map_err(etape("connexion de la direction"))?
        .user_id;
    // R-RH41 : la cheffe est salariée de l'OGEC et ne signe pas son propre contrat. Son contrat est préparé par la
    // gestionnaire et signé par le compte administrateur (qui porte le rôle paie du jeu) : jamais le même compte.
    let gestionnaire = (0..mail.len())
        .find(|&k| mail[k].starts_with("olivier.bremond@"))
        .ok_or(ErreurDemo::Lecture("compte de la gestionnaire".into()))?;
    let gestionnaire = ent
        .login(mail[gestionnaire], mdp[gestionnaire], etab)
        .await
        .map_err(etape("connexion de la gestionnaire"))?;
    let salaries = ent
        .rh_salaries_a(etab, admin, "admin", None)
        .await
        .map_err(etape("salariés"))?;
    for i in 0..pid.len() {
        let Some(c) = (0..mail.len()).find(|&k| ts[k] == "personnel" && sujet[k] == pid[i]) else {
            continue;
        };
        let user = ent
            .login(mail[c], mdp[c], etab)
            .await
            .map_err(etape("connexion du salarié"))?
            .user_id;
        let Some(agent) = ent
            .agent_du_compte(etab, user, jour)
            .await
            .map_err(etape("agent du compte"))?
        else {
            refus_vus.push(format!(
                "contrat {} : aucun agent actif pour le compte",
                pid[i]
            ));
            continue;
        };
        let salarie = match salaries.iter().find(|x| x.agent_id == agent.agent_id) {
            Some(x) => x.id,
            None => {
                // NIR fictif mais de forme valide : 2 + rang, clé de contrôle calculée.
                let base: u64 = 2_850_599_000_000 + (i as u64) * 17 + 1;
                let nir = format!("{base:013}{:02}", 97 - base % 97);
                let sal = ent
                    .rh_enroler_salarie_a(
                        etab,
                        admin,
                        "admin",
                        &EnrolerSalarieBody {
                            agent_id: agent.agent_id,
                            employeur_id: employeur,
                            matricule: format!("DEMO-{:03}", i + 1),
                            nir,
                        },
                        chrono::Utc::now(),
                    )
                    .await
                    .map_err(etape("salarié"))?;
                sal.id
            }
        };
        let user = salarie;
        let deja = ent
            .rh_contrats_a(etab, admin, "admin", user, jour)
            .await
            .unwrap_or_default();
        if !deja.is_empty() {
            continue;
        }
        let (type_contrat, motif) = match nat[i] {
            "CDI" => ("cdi", None),
            "Apprentissage" => ("alternance", None),
            // « CDD de remplacement » : le salarié remplacé n'est pas dans le jeu, motif générique.
            _ => ("cdd", Some("accroissement_temporaire".to_string())),
        };
        let du =
            NaiveDate::parse_from_str(ent_d[i], "%Y-%m-%d").map_err(|_| ErreurDemo::Manifeste)?;
        // Le contrat porté par le jeu est celui de l'année : un contrat plus ancien démarre à la rentrée 2026.
        let debut = du.max(NaiveDate::from_ymd_opt(2026, 9, 1).ok_or(ErreurDemo::Manifeste)?);
        let au = if type_contrat == "cdi" {
            None
        } else {
            NaiveDate::from_ymd_opt(2027, 6, 30)
        };
        let _ = fin;
        let body = PreparerContratBody {
            type_contrat: type_contrat.into(),
            motif_cdd: motif,
            remplace_salarie_id: None,
            du: debut,
            au,
            terme_imprecis: false,
            quotite_bps: qt[i].parse::<i32>().unwrap_or(100) * 100,
            // 35 h au prorata de la quotité : sans durée, le salaire à temps partiel passerait sous le SMIC horaire.
            duree_hebdo_minutes: Some(2100 * qt[i].parse::<i32>().unwrap_or(100) / 100),
            anciennete_du: Some(du),
            essai_fin: None,
            document_id: None,
        };
        let maintenant = chrono::Utc::now();
        let (preparateur, role_preparateur) = if c == cheffe {
            (gestionnaire.user_id, gestionnaire.role.as_str())
        } else {
            (admin, "admin")
        };
        match ent
            .rh_preparer_contrat_a(etab, preparateur, role_preparateur, user, &body, maintenant)
            .await
        {
            Ok(ct) => {
                let sg = SignerBody {
                    signe_salarie_le: debut,
                    signe_employeur_le: debut,
                };
                let (signataire, role_signataire) = if c == cheffe {
                    (admin, "admin")
                } else {
                    (cheffe_id, "direction")
                };
                match ent
                    .rh_signer_contrat_a(
                        etab,
                        signataire,
                        role_signataire,
                        ct.id,
                        &sg,
                        maintenant,
                        jour,
                    )
                    .await
                {
                    Ok(_) => n += 1,
                    Err(e) => refus_vus.push(format!("signature du contrat {} : {e}", pid[i])),
                }
            }
            Err(e) => refus_vus.push(format!("contrat {} : {e}", pid[i])),
        }
    }
    Ok((n, refus_vus))
}

/// Palier 15 : bulletins de paie de septembre à novembre, **recalculés par le moteur** (jamais copiés du fichier 51 : le
/// moteur est la source de vérité). Chaîne réelle : référentiel national illustratif (saisi par une équipe, validé par une
/// autre), paramètres de l'employeur (saisis par la gestionnaire, validés par la direction), rémunération et profil de
/// cotisation de chaque contrat, puis calcul du mois par la gestionnaire et validation par la direction.
/// Rejouable : un mois déjà calculé est ignoré. Retourne le nombre de bulletins validés et les refus rencontrés.
pub async fn charger_paie_bulletins(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<(usize, Vec<String>), ErreurDemo> {
    use crate::paie_referentiel::{EMP, NAT};
    use ent_types::paie_rh::{
        AffecterProfilBody, FixerRemunerationBody, SaisirParamEmployeurBody, SaisirParametreBody,
    };
    let mut refus_vus: Vec<String> = Vec::new();
    let Some(contrats) = jeu.tables.get("50_paie_contrats") else {
        return Ok((0, refus_vus));
    };
    let comptes = jeu
        .tables
        .get("14_comptes")
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (mail, sujet, mdp) = (
        comptes.colonne("courriel"),
        comptes.colonne("sujet_id"),
        comptes.colonne("mot_de_passe_demo"),
    );
    let compte = |debut: &str| (0..mail.len()).find(|&k| mail[k].starts_with(debut));
    let (Some(g), Some(d)) = (compte("olivier.bremond@"), compte("helene.vasseur@")) else {
        return Err(ErreurDemo::Lecture(
            "comptes gestionnaire ou direction".into(),
        ));
    };
    let gest = ent
        .login(mail[g], mdp[g], etab)
        .await
        .map_err(etape("connexion gestionnaire"))?;
    let dir = ent
        .login(mail[d], mdp[d], etab)
        .await
        .map_err(etape("connexion direction"))?;
    let (rg, rd) = (gest.role.as_str(), dir.role.as_str());
    let now = chrono::Utc::now();
    let d1 = NaiveDate::from_ymd_opt(2026, 1, 1).ok_or(ErreurDemo::Manifeste)?;

    // Référentiel national (appel plateforme) : déjà présent => la première saisie est refusée, on passe.
    let mut premier = true;
    for (code, cle, valeur) in NAT {
        let r = ent
            .paie_parametre_saisir(
                &SaisirParametreBody {
                    code: (*code).into(),
                    cle: (*cle).into(),
                    idcc: code.starts_with("ccn_").then(|| "3218".to_string()),
                    valeur: *valeur,
                    du: d1,
                    au: None,
                    source_texte: "Valeur illustrative du jeu de démonstration, non réglementaire"
                        .into(),
                    source_url: None,
                },
                "Équipe paie A",
                now,
            )
            .await;
        match r {
            Ok(id) => {
                ent.paie_parametre_valider(id, "Équipe paie B", now)
                    .await
                    .map_err(etape("validation du référentiel"))?;
            }
            Err(e) if premier => {
                refus_vus.push(format!("référentiel national déjà chargé ou refusé : {e}"));
                break;
            }
            Err(e) => return Err(etape("référentiel national")(e)),
        }
        premier = false;
    }

    let employeur = ent
        .rh_employeurs_a(etab, admin, "admin")
        .await
        .map_err(etape("employeurs"))?
        .first()
        .map(|e| e.id)
        .ok_or(ErreurDemo::Lecture("employeur de paie".into()))?;
    for (code, cle, valeur) in EMP {
        let r = ent
            .rh_param_employeur_saisir_a(
                etab,
                gest.user_id,
                rg,
                &SaisirParamEmployeurBody {
                    employeur_id: employeur,
                    code: (*code).into(),
                    cle: (*cle).into(),
                    valeur: *valeur,
                    du: d1,
                    au: None,
                    source_texte: "Valeur illustrative du jeu de démonstration".into(),
                    source_url: None,
                },
                now,
            )
            .await;
        if let Ok(id) = r {
            ent.rh_param_employeur_valider_a(etab, dir.user_id, rd, id, now)
                .await
                .map_err(etape("validation des paramètres de l'employeur"))?;
        }
    }

    // Rémunération et profil de chaque contrat.
    let (pid, cls, cat, base, qt) = (
        contrats.colonne("personnel_id"),
        contrats.colonne("classification"),
        contrats.colonne("categorie"),
        contrats.colonne("salaire_base_temps_plein_centimes"),
        contrats.colonne("quotite_pct"),
    );
    let _ = cls;
    let ts = comptes.colonne("type_sujet");
    let jour = ent_demo_jour();
    let debut = NaiveDate::from_ymd_opt(2026, 9, 1).ok_or(ErreurDemo::Manifeste)?;
    let personnels = jeu.tables.get("07_personnels");
    let mut agents: std::collections::HashMap<String, (Uuid, Uuid, String)> =
        std::collections::HashMap::new();
    let mut salaries: std::collections::HashMap<String, Uuid> = std::collections::HashMap::new();
    for i in 0..pid.len() {
        let Some(c) = (0..mail.len()).find(|&k| ts[k] == "personnel" && sujet[k] == pid[i]) else {
            continue;
        };
        let session = ent
            .login(mail[c], mdp[c], etab)
            .await
            .map_err(etape("connexion du salarié"))?;
        let user = session.user_id;
        let Some(agent) = ent
            .agent_du_compte(etab, user, jour)
            .await
            .map_err(etape("agent"))?
        else {
            continue;
        };
        let Some(sal) = ent
            .rh_salaries_a(etab, admin, "admin", None)
            .await
            .map_err(etape("salariés"))?
            .into_iter()
            .find(|s| s.agent_id == agent.agent_id)
        else {
            continue;
        };
        // Le compte du personnel crée un engagement « à préciser / employeur inconnu » : on le qualifie (organisme de
        // gestion, nature du fichier 07), sans quoi les absences suivraient le circuit de l'État (pas d'éléments de paie).
        if let Some(eng) = agent
            .engagements
            .iter()
            .find(|e| e.employeur_type == "inconnu")
        {
            let nature = personnels
                .and_then(|t| {
                    let ids = t.colonne("id");
                    let nat = t.colonne("nature_engagement");
                    (0..ids.len())
                        .find(|&n| ids[n] == pid[i])
                        .map(|n| nat[n].to_string())
                })
                .filter(|n| ent_db::personnels::NATURES_ENGAGEMENT.contains(&n.as_str()))
                .unwrap_or_else(|| "salarie_organisme".to_string());
            // L'engagement créé avec le compte commence à la date du chargement : il est annulé (jamais supprimé) et
            // remplacé par un engagement daté de la rentrée, pour que les absences de septembre à novembre le rencontrent.
            let corps = ent_types::personnels::EngagementBody {
                du: Some(debut),
                au: None,
                nature,
                employeur_type: "organisme_gestion".into(),
                quotite_pct: qt[i].parse::<f64>().ok(),
                ..Default::default()
            };
            let resultat = match ent
                .corriger_engagement_for_actor(etab, admin, "admin", eng.id)
                .await
            {
                Ok(()) => ent
                    .ajouter_engagement_for_actor(etab, admin, "admin", agent.agent_id, &corps)
                    .await
                    .map(|_| ()),
                Err(e) => Err(e),
            };
            if let Err(e) = resultat {
                refus_vus.push(format!("engagement de {} : {e}", pid[i]));
            }
        }
        agents.insert(
            pid[i].to_string(),
            (agent.agent_id, user, session.role.clone()),
        );
        salaries.insert(pid[i].to_string(), sal.id);
        let Some(contrat) = ent
            .rh_contrats_a(etab, admin, "admin", sal.id, jour)
            .await
            .map_err(etape("contrats"))?
            .into_iter()
            .next()
        else {
            continue;
        };
        let quotite = qt[i].parse::<i64>().unwrap_or(100);
        let mut salaire = base[i].parse::<i64>().unwrap_or(0) * quotite / 100;
        // Plusieurs salaires du fichier 50 sont sous le minimum conventionnel illustratif (a1 : 1 825 €, b2 : 2 100 € à
        // temps plein) : le moteur le refuse (anomalie bloquante). On les relève au plancher, sauf l'apprentie (régime à
        // part). Constat porté au bilan : le générateur du jeu doit produire des salaires conformes à ses propres minima.
        if cat[i] != "Apprenti" {
            let minimum = if cat[i] == "Cadre" { 210_000 } else { 182_500 };
            let plancher = minimum * quotite / 100 + 5;
            if salaire < plancher {
                salaire = plancher;
            }
        }
        // R-RH41 : la rémunération ne se fixe jamais par l'intéressé. Celle de la directrice est fixée par le compte
        // administrateur, qui porte aussi le rôle paie de démo ; sans cela elle est refusée et plus aucune paie ne se calcule.
        let (decideur, role_decideur) = if user == dir.user_id {
            (admin, "admin")
        } else {
            (dir.user_id, rd)
        };
        if let Err(e) = ent
            .rh_fixer_remuneration_a(
                etab,
                decideur,
                role_decideur,
                contrat.id,
                &FixerRemunerationBody {
                    du: debut,
                    salaire_base_mensuel_centimes: salaire,
                    taux_horaire_centimes: None,
                },
                now,
            )
            .await
        {
            refus_vus.push(format!("rémunération {} : {e}", pid[i]));
        }
        let (population, classification) = match cat[i] {
            "Cadre" => ("cadre", Some("b2")),
            "Apprenti" => ("apprenti", None),
            _ => ("non_cadre", Some("a1")),
        };
        // R-RH41 : la gestionnaire est salariée et n'affecte pas son propre profil.
        let (affecte_par, role_affecte) = if user == gest.user_id {
            (admin, "admin")
        } else {
            (gest.user_id, rg)
        };
        if let Err(e) = ent
            .paie_profil_affecter_a(
                etab,
                affecte_par,
                role_affecte,
                contrat.id,
                &AffecterProfilBody {
                    du: debut,
                    population: population.into(),
                    classification: classification.map(str::to_string),
                    couvert_prevoyance: true,
                    couvert_mutuelle: population == "non_cadre",
                },
                now,
            )
            .await
        {
            refus_vus.push(format!("profil {} : {e}", pid[i]));
        }
    }

    let perso_de = |debut: &str| compte(debut).map(|k| sujet[k].to_string());
    let valides = charger_paie_mois(
        ent,
        etab,
        employeur,
        (gest.user_id, rg),
        (dir.user_id, rd),
        (admin, "admin"),
        &agents,
        &salaries,
        [
            perso_de("joel.fabien@"),
            perso_de("melanie.couturier@"),
            perso_de("karim.ouedraogo@"),
            perso_de("olivier.bremond@"),
            perso_de("nadia.berthier@"),
        ],
        &mut refus_vus,
    )
    .await?;
    // RH3c : compteurs de congés réglés depuis septembre et remplis (« Mes compteurs »).
    let depuis = NaiveDate::from_ymd_opt(2026, 9, 1);
    let now = chrono::Utc::now();
    if let Err(e) = ent.rh_installer_reglages_conges_a(etab, gest.user_id, rg, depuis, now).await {
        refus_vus.push(format!("réglages des compteurs : {e}"));
    } else if let Err(e) = ent.rh_passer_compteurs_a(etab, gest.user_id, rg, now).await {
        refus_vus.push(format!("compteurs : {e}"));
    }
    Ok((valides, refus_vus))
}

/// Paie de septembre à novembre par le flux réel des variables, puis décembre « en préparation ».
///
/// * Les absences sans solde du jeu (générateur : Joël Fabien 2 j en octobre, Mélanie Couturier 3 j et Karim Ouedraogo 8 j
///   en novembre) sont **déclarées** par la direction (nature « convenance », sans solde), **confirmées** par l'agent, puis
///   **validées** par la direction (jamais par l'intéressé) ; la nature est liée au traitement « non rémunérée » (retenue au jour ouvré) ; les éléments de paie sont
///   préparés, la période du mois est ouverte, les variables importées, validées, la période arrêtée par la direction, la paie
///   calculée par la gestionnaire puis validée par le compte administrateur (la directrice figure dans la paie) : la retenue d'absence figure donc sur le bulletin.
/// * Décembre : période ouverte, trois primes (gestionnaire, CPE collège, CPE lycée) **décidées par la direction** (jamais
///   pour soi-même : la prime de la cheffe d'établissement du fichier 51 n'est pas chargée) et posées **en brouillon** par la
///   gestionnaire : « primes à valider ». La période n'est pas arrêtée.
///
/// Rejouable : une période déjà ouverte n'est pas reprise (ni absences, ni primes), un mois déjà calculé est refusé et
/// signalé dans les refus.
#[allow(clippy::too_many_arguments)]
async fn charger_paie_mois(
    ent: &PgEnt,
    etab: Uuid,
    employeur: Uuid,
    gest: (Uuid, &str),
    dir: (Uuid, &str),
    valideur: (Uuid, &str),
    agents: &std::collections::HashMap<String, (Uuid, Uuid, String)>,
    salaries: &std::collections::HashMap<String, Uuid>,
    [joel, melanie, karim, gestionnaire, cpe2]: [Option<String>; 5],
    refus_vus: &mut Vec<String>,
) -> Result<usize, ErreurDemo> {
    use ent_types::absences_personnels::{
        ConfirmerBody, DecisionBody, DeclarerAbsenceBody, PreparerPaieBody,
    };
    use ent_types::paie_rh::{OuvrirPeriodeBody, PoserVariableBody, PrendreDecisionBody};
    use ent_types::paie_rh12c::DefinirLiaisonBody;
    use ent_types::paie_rh13a::DefinirRegleBody;
    let now = chrono::Utc::now();
    let jour = |m: u32, j: u32| NaiveDate::from_ymd_opt(2026, m, j).ok_or(ErreurDemo::Manifeste);
    let (gu, gr) = gest;
    let (du, dr) = dir;
    // R-RH62 : la directrice est elle-même dans le calcul ; la validation revient à un autre compte habilité.
    let (vu, vr) = valideur;
    // Nature sans solde : retenue au jour ouvré, aucun maintien de salaire.
    if let Err(e) = ent
        .paie_definir_liaison_absence_a(
            etab,
            gu,
            gr,
            "convenance",
            &DefinirLiaisonBody {
                traitement: "non_remuneree".into(),
            },
            now,
        )
        .await
    {
        refus_vus.push(format!("liaison de la nature « convenance » : {e}"));
    }
    if let Err(e) = ent
        .paie_definir_regle_absence_a(
            etab,
            gu,
            gr,
            "convenance",
            &DefinirRegleBody {
                methode_retenue: "jours_ouvres".into(),
                maintien: "aucun".into(),
            },
            now,
        )
        .await
    {
        refus_vus.push(format!("règle de la nature « convenance » : {e}"));
    }
    // (mois, personnel, premier jour, dernier jour) : 2 + 3 + 8 jours ouvrés.
    let absences = [
        (10u32, &joel, jour(10, 12)?, jour(10, 13)?),
        (11, &melanie, jour(11, 3)?, jour(11, 5)?),
        (11, &karim, jour(11, 16)?, jour(11, 25)?),
    ];
    let mut valides = 0;
    for mois in [9u32, 10, 11] {
        let debut = jour(mois, 1)?;
        let deja = ent
            .rh_periodes_a(etab, du, dr)
            .await
            .map_err(etape("périodes de paie"))?
            .into_iter()
            .any(|p| p.mois == debut);
        if !deja {
            for (m, perso, d, f) in &absences {
                if *m != mois {
                    continue;
                }
                let Some((agent, user_agent, role_agent)) =
                    perso.as_ref().and_then(|p| agents.get(p)).cloned()
                else {
                    continue;
                };
                let cree = ent
                    .declarer_absence_for_actor(
                        etab,
                        du,
                        dr,
                        &DeclarerAbsenceBody {
                            agent_id: Some(agent),
                            nature_code: Some("convenance".into()),
                            debut: *d,
                            fin: *f,
                            ..Default::default()
                        },
                    )
                    .await;
                match cree {
                    Ok(dec) => {
                        for a in dec.absences {
                            // Déclarée par un tiers : l'absence reste « signalée » tant que l'agent ne l'a pas confirmée.
                            if let Err(e) = ent
                                .confirmer_absence_for_actor(
                                    etab,
                                    user_agent,
                                    &role_agent,
                                    a.id,
                                    &ConfirmerBody {
                                        nature_code: Some("convenance".into()),
                                    },
                                    false,
                                )
                                .await
                            {
                                refus_vus.push(format!("confirmation de l'absence {d} : {e}"));
                            }
                            if let Err(e) = ent
                                .valider_absence_for_actor(
                                    etab,
                                    du,
                                    dr,
                                    a.id,
                                    &DecisionBody::default(),
                                )
                                .await
                            {
                                refus_vus.push(format!("validation de l'absence {d} : {e}"));
                            }
                        }
                    }
                    Err(e) => refus_vus.push(format!("déclaration de l'absence du {d} : {e}")),
                }
            }
            if let Err(e) = ent
                .preparer_elements_paie_for_actor(etab, gu, gr, &PreparerPaieBody { mois: debut })
                .await
            {
                refus_vus.push(format!("éléments de paie {mois}/2026 : {e}"));
            }
        }
        let periode = ent
            .rh_ouvrir_periode_a(
                etab,
                gu,
                gr,
                &OuvrirPeriodeBody {
                    employeur_id: employeur,
                    mois: debut,
                },
                now,
            )
            .await
            .map_err(etape("ouverture de la période de paie"))?;
        if !deja {
            if let Err(e) = ent
                .rh_importer_variables_a(etab, gu, gr, periode.id, now)
                .await
            {
                refus_vus.push(format!("variables {mois}/2026 : {e}"));
            }
            if let Err(e) = ent
                .rh_valider_variables_a(etab, gu, gr, periode.id, now)
                .await
            {
                refus_vus.push(format!("validation des variables {mois}/2026 : {e}"));
            }
            if let Err(e) = ent
                .rh_arreter_periode_a(etab, du, dr, periode.id, now)
                .await
            {
                refus_vus.push(format!("arrêté de la période {mois}/2026 : {e}"));
                continue;
            }
        }
        match ent
            .paie_calculer_periode_a(etab, gu, gr, periode.id, now)
            .await
        {
            Ok(c) => match ent.paie_valider_a(etab, vu, vr, c.id, now).await {
                Ok(v) => {
                    valides += v.bulletins.len();
                    // Journal de paie passé en comptabilité (brouillard à valider par la comptable).
                    if let Err(e) = ent
                        .paie_ecriture_journal_transmettre_a(etab, vu, vr, c.id, now)
                        .await
                    {
                        refus_vus.push(format!("journal de paie {mois}/2026 : {e}"));
                    }
                }
                Err(e) => refus_vus.push(format!("validation de la paie {mois}/2026 : {e}")),
            },
            Err(e) => refus_vus.push(format!("calcul de la paie {mois}/2026 : {e}")),
        }
    }

    // Décembre : période ouverte, primes décidées par la direction et posées en brouillon.
    let dec = jour(12, 1)?;
    let existe = ent
        .rh_periodes_a(etab, du, dr)
        .await
        .map_err(etape("périodes de paie"))?
        .into_iter()
        .any(|p| p.mois == dec);
    let periode = ent
        .rh_ouvrir_periode_a(
            etab,
            gu,
            gr,
            &OuvrirPeriodeBody {
                employeur_id: employeur,
                mois: dec,
            },
            now,
        )
        .await
        .map_err(etape("ouverture de la période de décembre"))?;
    if !existe {
        // (personnel, montant en centimes, motif) : fichier 51, primes de fonction ; hors cheffe d'établissement.
        for (perso, montant, motif) in [
            (
                &gestionnaire,
                15_000,
                "Prime de fonction (jeu de démonstration)",
            ),
            (&karim, 8_000, "Prime de fonction (jeu de démonstration)"),
            (&cpe2, 8_000, "Prime de fonction (jeu de démonstration)"),
        ] {
            let Some(salarie) = perso.as_ref().and_then(|p| salaries.get(p)).copied() else {
                continue;
            };
            let decision = ent
                .rh_prendre_decision_a(
                    etab,
                    du,
                    dr,
                    &PrendreDecisionBody {
                        salarie_id: salarie,
                        nature: "prime".into(),
                        montant_centimes: montant,
                        motif: motif.into(),
                    },
                    now,
                )
                .await;
            match decision {
                Ok(d) => {
                    // R-RH41 : la gestionnaire ne pose pas sa propre prime.
                    let (pu, pr) = if *perso == gestionnaire {
                        (vu, vr)
                    } else {
                        (gu, gr)
                    };
                    if let Err(e) = ent
                        .rh_poser_variable_a(
                            etab,
                            pu,
                            pr,
                            periode.id,
                            &PoserVariableBody {
                                salarie_id: salarie,
                                rubrique: "prime".into(),
                                montant_centimes: None,
                                decision_id: Some(d.id),
                                motif: None,
                            },
                            now,
                        )
                        .await
                    {
                        refus_vus.push(format!("prime de décembre : {e}"));
                    }
                }
                Err(e) => refus_vus.push(format!("décision de prime de décembre : {e}")),
            }
        }
        // Les absences déjà passées en paie ne se retrouvent pas en décembre : l'import ne ramène que ce qui reste.
        if let Err(e) = ent
            .rh_importer_variables_a(etab, gu, gr, periode.id, now)
            .await
        {
            refus_vus.push(format!("variables de décembre : {e}"));
        }
    }
    Ok(valides)
}

/// Palier 16 : achats fournisseurs (fichiers 41 et 42) par le flux réel : IBAN proposé (admin), contre-appel puis
/// validation par la comptable (une autre personne), compte émetteur, factures déposées par l'administrateur,
/// rapprochées, puis bon à payer par la comptable (et par la direction au-delà du seuil). Le fournisseur
/// « iban_modifie_a_valider » garde sa proposition en attente (scénario du changement d'IBAN bloqué). Les factures
/// « payées » du jeu restent à « bon à payer » : le paiement exige un lot, après la carence de l'IBAN (R-CG26), déjà passée.
/// Rejouable (des factures existent : rien). Retourne le nombre de factures déposées et les refus rencontrés.
pub async fn charger_achats_fournisseurs(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<(usize, Vec<String>), ErreurDemo> {
    use ent_types::comptabilite_achats::{
        ContreAppelBody, DefinirEmetteurBody, DeposerFactureBody, FiltreFactures,
        FiltreFournisseurs, LigneFactureBody, ProposerIbanBody,
    };
    let mut refus_vus: Vec<String> = Vec::new();
    let (Some(four), Some(fact)) = (
        jeu.tables.get("41_fournisseurs"),
        jeu.tables.get("42_factures_fournisseurs"),
    ) else {
        return Ok((0, refus_vus));
    };
    let deja = ent
        .cg_factures_a(etab, admin, "admin", &FiltreFactures::default())
        .await
        .map_err(etape("factures fournisseurs"))?;
    if !deja.is_empty() {
        return Ok((0, refus_vus));
    }
    let comptes = jeu
        .tables
        .get("14_comptes")
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (mail, mdp) = (
        comptes.colonne("courriel"),
        comptes.colonne("mot_de_passe_demo"),
    );
    let session = |debut: &str| {
        (0..mail.len())
            .find(|&k| mail[k].starts_with(debut))
            .map(|k| (mail[k], mdp[k]))
    };
    let (Some(c), Some(d)) = (session("florence.daubigny@"), session("helene.vasseur@")) else {
        return Err(ErreurDemo::Lecture("comptes comptable ou direction".into()));
    };
    let compta = ent
        .login(c.0, c.1, etab)
        .await
        .map_err(etape("connexion comptable"))?;
    let dir = ent
        .login(d.0, d.1, etab)
        .await
        .map_err(etape("connexion direction"))?;
    let now = chrono::Utc::now();

    // Compte émetteur des virements (IBAN fictif de forme valide).
    if let Err(e) = ent
        .cg_definir_emetteur_a(
            etab,
            admin,
            "admin",
            &DefinirEmetteurBody {
                libelle: "Compte courant OGEC (fictif)".into(),
                iban: "FR7630004000031234567890143".into(),
                bic: Some("BNPAFRPP".into()),
                titulaire: "OGEC Sainte-Aurore (fictif)".into(),
            },
            now,
        )
        .await
    {
        refus_vus.push(format!("compte émetteur : {e}"));
    }

    // Compte bancaire de trésorerie (relevés, rapprochement, prévisionnel) : sans lui, le solde de départ du prévisionnel est nul.
    if let Err(e) = ent
        .cg_creer_compte_bancaire_a(
            etab,
            admin,
            "admin",
            &ent_types::comptabilite::CreerCompteBancaireBody {
                libelle: "Compte courant OGEC (fictif)".into(),
                compte_numero: "512000".into(),
                iban: "FR7630004000031234567890143".into(),
                bic: Some("BNPAFRPP".into()),
                date_depart: chrono::NaiveDate::from_ymd_opt(2026, 9, 1).expect("date valide"),
                solde_depart_centimes: 25_000_000,
            },
            now,
        )
        .await
    {
        refus_vus.push(format!("compte bancaire de trésorerie : {e}"));
    }

    // Catalogue d'achat livré : sans lui, aucune demande d'achat ne peut être saisie.
    if let Err(e) = ent
        .cg_initialiser_categories_achat_a(etab, admin, "admin", now)
        .await
    {
        refus_vus.push(format!("catégories d'achat : {e}"));
    }

    // Fournisseurs du jeu (nom -> id) et leur IBAN.
    let existants = ent
        .cg_fournisseurs_a(etab, admin, "admin", &FiltreFournisseurs::default())
        .await
        .map_err(etape("fournisseurs"))?;
    let (fid_jeu, fnom, fiban, fstat, fcompte) = (
        four.colonne("id"),
        four.colonne("nom"),
        four.colonne("iban_fictif"),
        four.colonne("statut"),
        four.colonne("compte_charge"),
    );
    let id_de = |jeu_id: &str| -> Option<Uuid> {
        let i = fid_jeu.iter().position(|x| *x == jeu_id)?;
        existants
            .iter()
            .find(|f| f.raison_sociale == fnom[i])
            .map(|f| f.id)
    };
    // IBAN saisis et validés il y a un mois : le délai de carence est passé, la comptable peut préparer un lot.
    let iban_le = now - chrono::Duration::days(30);
    for i in 0..fnom.len() {
        let Some(id) = existants
            .iter()
            .find(|f| f.raison_sociale == fnom[i])
            .map(|f| f.id)
        else {
            continue;
        };
        // Le contre-appel se fait à un numéro enregistré **avant** la proposition d'IBAN.
        let tel = format!("01 99 00 10 {:02}", i + 1);
        if let Err(e) = ent
            .cg_ajouter_contact_fournisseur_a(
                etab,
                admin,
                "admin",
                id,
                &ent_types::comptabilite_achats::AjouterContactBody {
                    nom: "Service comptabilité".into(),
                    fonction: Some("Comptabilité clients".into()),
                    courriel: None,
                    telephone: Some(tel.clone()),
                    principal: true,
                },
                iban_le - chrono::Duration::days(2),
            )
            .await
        {
            refus_vus.push(format!("contact de {} : {e}", fnom[i]));
        }
        let prop = ent
            .cg_proposer_iban_a(
                etab,
                admin,
                "admin",
                id,
                &ProposerIbanBody {
                    // Les IBAN du fichier 41 ont 33 caractères (un IBAN français en compte 27) : IBAN fictif valide.
                    iban: iban_fr_fictif(i as u64 + 1),
                    bic: None,
                    titulaire: fnom[i].to_string(),
                    rib_reference: Some(format!("RIB-DEMO-{:02}", i + 1)),
                },
                iban_le,
            )
            .await;
        let banque = match prop {
            Ok(p) => p.banque.id,
            Err(e) => {
                refus_vus.push(format!("IBAN de {} : {e}", fnom[i]));
                continue;
            }
        };
        // Le fournisseur « iban_modifie_a_valider » reste en attente de validation.
        if fstat[i] == "iban_modifie_a_valider" {
            continue;
        }
        let contre = ent
            .cg_contre_appel_iban_a(
                etab,
                admin,
                "admin",
                banque,
                &ContreAppelBody {
                    numero: tel.clone(),
                    note: "Contre-appel au numéro connu du fournisseur (démo)".into(),
                },
                iban_le,
            )
            .await;
        if let Err(e) = contre {
            refus_vus.push(format!("contre-appel {} : {e}", fnom[i]));
            continue;
        }
        if let Err(e) = ent
            .cg_valider_iban_a(etab, compta.user_id, &compta.role, banque, iban_le)
            .await
        {
            refus_vus.push(format!("validation de l'IBAN {} : {e}", fnom[i]));
        }
    }
    let _ = (fcompte, fiban);

    // Factures.
    let (fid, fref, fdate, fech, fht, ftva, fcompte_ch) = (
        fact.colonne("fournisseur_id"),
        fact.colonne("reference"),
        fact.colonne("date"),
        fact.colonne("echeance"),
        fact.colonne("montant_ht_centimes"),
        fact.colonne("tva_centimes"),
        fact.colonne("compte_charge"),
    );
    let mut n = 0;
    for i in 0..fref.len() {
        let Some(fournisseur_id) = id_de(fid[i]) else {
            continue;
        };
        let (Ok(date), Ok(ech)) = (
            NaiveDate::parse_from_str(fdate[i], "%Y-%m-%d"),
            NaiveDate::parse_from_str(fech[i], "%Y-%m-%d"),
        ) else {
            continue;
        };
        let ht: i64 = fht[i].parse().unwrap_or(0);
        let tva: i64 = ftva[i].parse().unwrap_or(0);
        let tva_bp = if ht > 0 {
            Some((tva * 10_000 / ht) as i32)
        } else {
            Some(0)
        };
        let corps = DeposerFactureBody {
            fournisseur_id,
            nature: None,
            facture_origine_id: None,
            commande_id: None,
            contrat_id: None,
            reference_fournisseur: fref[i].to_string(),
            date_facture: date,
            date_echeance: Some(ech),
            iban_imprime: None,
            piece_reference: None,
            lignes: vec![LigneFactureBody {
                designation: format!("Facture {}", fref[i]),
                quantite: 1,
                prix_unitaire_ht_centimes: ht,
                tva_bp,
                compte_numero: Some(fcompte_ch[i].to_string()),
                commande_ligne_id: None,
            }],
        };
        let dep = match ent
            .cg_deposer_facture_a(etab, admin, "admin", &corps, now)
            .await
        {
            Ok(f) => f,
            Err(e) => {
                if refus_vus.len() < 12 {
                    refus_vus.push(format!("facture {} : {e}", fref[i]));
                }
                continue;
            }
        };
        n += 1;
        // Déjà rapprochée au dépôt, ou bloquée : l'état est celui du moteur ; on note le premier motif.
        if let Err(e) = ent
            .cg_accepter_ecart_a(
                etab,
                admin,
                "admin",
                dep.facture.id,
                &ent_types::comptabilite_achats::DecisionDemandeBody {
                    motif: Some("Facture récurrente sans commande (jeu de démonstration)".into()),
                },
                now,
            )
            .await
        {
            if refus_vus.len() < 4 {
                refus_vus.push(format!("rapprochement {} : {e}", fref[i]));
            }
        }
        if let Err(e) = ent
            .cg_bon_a_payer_a(etab, compta.user_id, &compta.role, dep.facture.id, now)
            .await
        {
            if refus_vus.len() < 4 {
                refus_vus.push(format!("bon à payer {} : {e}", fref[i]));
            }
        }
        let _ = ent
            .cg_bon_a_payer_a(etab, dir.user_id, &dir.role, dep.facture.id, now)
            .await;
    }
    Ok((n, refus_vus))
}

/// L'export des prélèvements exige un créancier validé à deux : l'administrateur le propose, le comptable le valide.
/// Daté d'avant-hier pour que le délai d'un nouveau compte soit passé. Rien à faire s'il existe déjà.
async fn creancier_de_demo(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<(), ErreurDemo> {
    let deja = ent
        .creanciers_for_actor(etab, admin, "admin")
        .await
        .map_err(etape("créancier"))?;
    if !deja.is_empty() {
        return Ok(());
    }
    let comptes = jeu
        .tables
        .get("14_comptes")
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (cm, cp, cw) = (
        comptes.colonne("courriel"),
        comptes.colonne("profil"),
        comptes.colonne("mot_de_passe_demo"),
    );
    let Some(i) = (0..cm.len()).find(|&i| cp[i] == "compta") else {
        return Ok(());
    };
    let second = ent
        .login(cm[i], cw[i], etab)
        .await
        .map_err(etape("connexion du comptable"))?
        .user_id;
    let avant_hier = chrono::Utc::now() - chrono::Duration::days(2);
    let propose = ent
        .proposer_creancier(
            etab,
            admin,
            "admin",
            &ent_types::paiements_prelevements::ProposerCreancierBody {
                serie: None,
                nom: "OGEC Sainte-Aurore (fictif)".into(),
                ics: "FR72ZZZ123456".into(),
                iban: iban_fr_fictif(1),
                bic: Some("BNPAFRPP".into()),
                adresse: ent_types::paiements_prelevements::AdresseCreancierDto {
                    rue: "1 rue de l'École".into(),
                    numero: None,
                    code_postal: "14000".into(),
                    ville: "Caen".into(),
                    pays: None,
                },
            },
            avant_hier,
        )
        .await
        .map_err(etape("proposition du créancier"))?;
    ent.valider_creancier(etab, second, "compta", propose.id, avant_hier)
        .await
        .map_err(etape("validation du créancier"))?;
    Ok(())
}

/// IBAN français fictif de forme valide (clé mod 97), banque et guichet de test, compte dérivé du rang.
fn iban_fr_fictif(rang: u64) -> String {
    let bban = format!("3000400003{:011}00", 12_345_000_000 + rang);
    // Clé : 98 - (BBAN + « FR00 » converti) mod 97, avec F=15 et R=27.
    let nombre: u128 = format!("{bban}152700").parse().unwrap_or(0);
    let cle = 98 - (nombre % 97);
    format!("FR{cle:02}{bban}")
}

/// Résultat du chargement de la facturation des familles (fichiers 30 à 35).
#[derive(Debug, Default, PartialEq, Eq)]
pub struct RapportFacturation {
    pub articles: usize,
    pub lignes: usize,
    pub factures_emises: usize,
    pub avoirs: usize,
    pub reglements: usize,
    pub mandats: usize,
    pub rejets: usize,
    pub refus: Vec<String>,
}

/// Modèle d'article du catalogue livré (nature légale et TVA exigées avant toute émission) pour un article du jeu.
fn modele_article(code: &str) -> Option<&'static str> {
    match code {
        "A-CONTRIB-C" | "A-CONTRIB-L" => Some("CONTRIBUTION"),
        "A-REPAS" => Some("DEMI_PENSION_REPAS"),
        "A-INTERNAT" => Some("INTERNAT"),
        "A-DOSSIER" => Some("FRAIS_DOSSIER"),
        _ => None,
    }
}

fn moyen_reglement(m: &str) -> (&'static str, Option<&'static str>) {
    match m {
        "Chèque" => ("cheque", None),
        "Virement" => ("virement", None),
        _ => ("autre", Some("Prélèvement SEPA")),
    }
}

/// Facturation des familles (fichiers 30 à 35), **par le moteur de facturation** : une facture émise ne se réécrit pas
/// (R-F2) et les services datent les pièces du jour du chargement. Ce que le moteur permet est donc chargé ; les écarts
/// avec le jeu sont les suivants :
///
/// * articles (30) : créés depuis les modèles du catalogue livré (nature légale et TVA exigées), le prix est celui des
///   lignes (32) ; fratrie et bourse n'ont pas d'article de vente : elles passent par des avoirs ;
/// * factures (31) et lignes (32) : une facture par foyer et par mois, émise mois par mois (numéros du moteur, date du
///   jour de chargement) ; les lignes négatives (fratrie, bourse) deviennent un **avoir** émis sur la facture ;
/// * règlements (33) : saisis à leur date réelle, imputés par le moteur aux plus anciennes factures du foyer ; quand le jeu
///   laisse une facture ouverte avant une facture réglée (109 foyers), le règlement est porté sur sa facture et daté du
///   jour du chargement (seul chemin qui vise une facture) ; le prélèvement SEPA
///   exécuté est saisi en moyen « autre » (le moteur ne constate une exécution que par un fichier exporté) ; les deux
///   prélèvements du jeu marqués `rejete` ne sont pas des règlements ;
/// * rejets (34) : le foyer reçoit son mandat, un prélèvement est préparé, exporté puis rejeté par le moteur (retour
///   au paiement manuel compris) ; la date du rejet est celle du chargement, et les frais de rejet du jeu (8 €) ne sont
///   pas facturés : le moteur interdit tout frais de recouvrement à la famille (décision juridique requise) ;
/// * mandats (35) : mandat actif par foyer, IBAN fictif de forme valide (ceux du fichier n'ont pas la bonne longueur).
///
/// Rejouable : chaque palier se reconnaît à ce qu'il a déjà posé et ne recrée rien.
pub async fn charger_facturation_familles(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<RapportFacturation, ErreurDemo> {
    use ent_types::finances::{
        AvoirBody, ConsommationBody, EmissionBody, ExportPrelevementsBody, ParametresFinancesBody,
        PreparationBody, ReglementBody, RejetBody,
    };
    use ent_types::finances_grilles::ArticleDepuisModeleBody;
    use std::collections::BTreeMap;

    let mut rap = RapportFacturation::default();
    let (Some(t_art), Some(t_fac), Some(t_lig)) = (
        jeu.tables.get("30_facturation_articles"),
        jeu.tables.get("31_factures"),
        jeu.tables.get("32_lignes_facture"),
    ) else {
        return Ok(rap);
    };
    let role = "admin";
    let aujourd_hui = chrono::Utc::now().date_naive();

    // -- Articles (30) ------------------------------------------------------------------------------------------------
    let existants = ent
        .articles_for_actor(etab, admin, role)
        .await
        .map_err(etape("articles"))?;
    let mut article_id: BTreeMap<String, Uuid> =
        existants.iter().map(|a| (a.code.clone(), a.id)).collect();
    let (codes, libelles, comptes) = (
        t_art.colonne("code"),
        t_art.colonne("libelle"),
        t_art.colonne("compte_produit"),
    );
    for i in 0..codes.len() {
        // Les réductions (fratrie, bourse) passent par des avoirs : pas d'article de vente.
        let Some(modele) = modele_article(codes[i]) else {
            continue;
        };
        if article_id.contains_key(codes[i]) {
            continue;
        }
        let a = ent
            .article_depuis_modele_for_actor(
                etab,
                admin,
                role,
                &ArticleDepuisModeleBody {
                    modele_code: modele.to_string(),
                    code: Some(codes[i].to_string()),
                    libelle: Some(libelles[i].to_string()),
                    compte_produit: Some(comptes[i].to_string()),
                },
            )
            .await
            .map_err(etape("article"))?;
        article_id.insert(a.code, a.id);
        rap.articles += 1;
    }

    // -- Comptes famille : responsable du jeu -> compte utilisateur -> foyer réel ---------------------------------------
    let comptes_jeu = jeu
        .tables
        .get("14_comptes")
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (c_mail, c_mdp, c_sujet) = (
        comptes_jeu.colonne("courriel"),
        comptes_jeu.colonne("mot_de_passe_demo"),
        comptes_jeu.colonne("sujet_id"),
    );
    let resp = jeu
        .tables
        .get("10_responsables")
        .ok_or(ErreurDemo::Lecture("10_responsables".into()))?;
    let (r_id, r_prenom, r_nom, r_foyer) = (
        resp.colonne("id"),
        resp.colonne("prenom"),
        resp.colonne("nom"),
        resp.colonne("foyer_id"),
    );
    let mut foyer_reel: BTreeMap<String, Uuid> = BTreeMap::new(); // foyer du jeu -> foyer réel
    let resolu = |foyer_jeu: &str, resp_pref: Option<&str>| -> Option<(String, String)> {
        // Un responsable du foyer qui a un compte : le payeur de la facture en premier.
        let mut candidats: Vec<usize> = (0..r_id.len())
            .filter(|&k| r_foyer[k] == foyer_jeu)
            .collect();
        if let Some(p) = resp_pref {
            candidats.sort_by_key(|&k| r_id[k] != p);
        }
        candidats.into_iter().find_map(|k| {
            (0..c_sujet.len())
                .find(|&c| c_sujet[c] == r_id[k])
                .map(|c| (c_mail[c].to_string(), c_mdp[c].to_string()))
        })
    };
    // Résout le foyer réel d'un foyer du jeu par le compte famille d'un de ses responsables.
    async fn foyer_de(
        ent: &PgEnt,
        etab: Uuid,
        cache: &mut BTreeMap<String, Uuid>,
        foyer_jeu: &str,
        compte: Option<(String, String)>,
    ) -> Result<Option<Uuid>, ErreurDemo> {
        if let Some(f) = cache.get(foyer_jeu) {
            return Ok(Some(*f));
        }
        let Some((mail, mdp)) = compte else {
            return Ok(None);
        };
        let s = ent
            .login(&mail, &mdp, etab)
            .await
            .map_err(etape("connexion d'un payeur"))?;
        let esp = ent
            .espace_finances_famille(etab, s.user_id)
            .await
            .map_err(etape("espace famille"))?;
        let Some(c) = esp.comptes.first() else {
            return Ok(None);
        };
        cache.insert(foyer_jeu.to_string(), c.foyer_id);
        Ok(Some(c.foyer_id))
    }

    // -- Factures (31) et lignes (32), mois par mois --------------------------------------------------------------------
    let deja = ent
        .factures_for_actor(etab, admin, role, Some("emise".into()), None, None)
        .await
        .map_err(etape("factures"))?;
    let facturation_deja_chargee = !deja.is_empty();
    // Négatifs (fratrie, bourse) par facture du jeu : (montant, libellé).
    let (l_id, l_fac, l_art, l_lib, l_qte, l_pu, l_mt, l_el) = (
        t_lig.colonne("id"),
        t_lig.colonne("facture_id"),
        t_lig.colonne("article"),
        t_lig.colonne("libelle"),
        t_lig.colonne("quantite"),
        t_lig.colonne("prix_unitaire_centimes"),
        t_lig.colonne("montant_centimes"),
        t_lig.colonne("eleve_id"),
    );
    let mut lignes_de: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, fac) in l_fac.iter().enumerate() {
        lignes_de.entry(fac).or_default().push(i);
    }
    let (f_id, f_emission) = (t_fac.colonne("id"), t_fac.colonne("date_emission"));
    let f_num = t_fac.colonne("numero");
    if !facturation_deja_chargee {
        // Élève du jeu -> élève réel (numéro interne).
        let eleves = jeu
            .tables
            .get("11_eleves")
            .ok_or(ErreurDemo::Lecture("11_eleves".into()))?;
        let mut eleve_reel: BTreeMap<&str, Uuid> = BTreeMap::new();
        for (id, badge) in eleves
            .colonne("id")
            .into_iter()
            .zip(eleves.colonne("numero_interne"))
        {
            let trouves = ent
                .search_eleves(etab, badge, 5, domain_eleve::NiveauIdentite::Complet)
                .await
                .map_err(etape("recherche d'élève"))?;
            if let Some(e) = trouves
                .into_iter()
                .find(|e| e.numero_badge.as_deref() == Some(badge))
            {
                eleve_reel.insert(id, e.id);
            }
        }
        let mut mois: Vec<&str> = f_emission.iter().map(|d| &d[..7]).collect();
        mois.sort();
        mois.dedup();
        for m in mois {
            let debut = NaiveDate::parse_from_str(&format!("{m}-01"), "%Y-%m-%d").map_err(refus)?;
            let fin = {
                let (a, mo) = (debut.year(), debut.month());
                let (a2, m2) = if mo == 12 { (a + 1, 1) } else { (a, mo + 1) };
                NaiveDate::from_ymd_opt(a2, m2, 1)
                    .and_then(|d| d.pred_opt())
                    .unwrap_or(debut)
            };
            let mut factures_du_mois: Vec<usize> = (0..f_id.len())
                .filter(|&i| f_emission[i].starts_with(m))
                .collect();
            factures_du_mois.sort_by_key(|&i| f_num[i]);
            let mut moteur: BTreeMap<&str, Uuid> = BTreeMap::new(); // facture du jeu -> pièce du moteur
            let mut negatifs: BTreeMap<&str, (i64, Vec<String>)> = BTreeMap::new();
            for &i in &factures_du_mois {
                for &k in lignes_de.get(f_id[i]).map(Vec::as_slice).unwrap_or(&[]) {
                    let pu: i64 = l_pu[k].parse().unwrap_or(0);
                    let mt: i64 = l_mt[k].parse().unwrap_or(0);
                    if mt < 0 {
                        let e = negatifs.entry(f_id[i]).or_default();
                        e.0 += -mt;
                        e.1.push(l_lib[k].split(" — ").next().unwrap_or(l_lib[k]).to_string());
                        continue;
                    }
                    let (Some(&art), Some(&eleve)) =
                        (article_id.get(l_art[k]), eleve_reel.get(l_el[k]))
                    else {
                        if rap.refus.len() < 12 {
                            rap.refus
                                .push(format!("ligne {} : article ou élève introuvable", l_id[k]));
                        }
                        continue;
                    };
                    let r = ent
                        .facturer_consommation_for_actor(
                            etab,
                            admin,
                            role,
                            &ConsommationBody {
                                source: format!("demo:{}", l_id[k]),
                                eleve_id: eleve,
                                article_id: art,
                                libelle: l_lib[k].to_string(),
                                quantite: l_qte[k].parse().unwrap_or(1),
                                montant_unitaire_centimes: pu,
                                periode_debut: Some(debut),
                                periode_fin: Some(fin),
                            },
                        )
                        .await;
                    match r {
                        Ok(r) => {
                            rap.lignes += r.lignes_creees as usize;
                            if let Some(&p) = r.factures.first() {
                                moteur.entry(f_id[i]).or_insert(p);
                            }
                        }
                        Err(e) => {
                            if rap.refus.len() < 12 {
                                rap.refus
                                    .push(format!("ligne {} ({}) : {e}", l_id[k], l_art[k]));
                            }
                        }
                    }
                }
            }
            // Émission du mois (par paquets : 500 pièces au plus).
            let brouillons = ent
                .factures_for_actor(etab, admin, role, Some("brouillon".into()), None, None)
                .await
                .map_err(etape("brouillons"))?;
            let ids: Vec<Uuid> = brouillons
                .iter()
                .filter(|f| f.type_piece == "facture")
                .map(|f| f.id)
                .collect();
            for lot in ids.chunks(500) {
                // Plus de 20 pièces : un échantillon se relit avant d'émettre (FAC-158).
                if lot.len() > 20 {
                    ent.echantillon_emission_for_actor(etab, admin, role, lot)
                        .await
                        .map_err(etape("échantillon"))?;
                }
                let r = ent
                    .emettre_for_actor(
                        etab,
                        admin,
                        role,
                        &EmissionBody {
                            factures: lot.to_vec(),
                        },
                    )
                    .await
                    .map_err(etape("émission"))?;
                rap.factures_emises += r.emises.len();
                for x in r.refus.iter().take(4) {
                    rap.refus.push(format!("émission : {}", x.motif));
                }
            }
            // Réductions (fratrie, bourse) : un avoir sur la facture du mois, émis aussitôt.
            let mut avoirs: Vec<Uuid> = Vec::new();
            for (jeu_fac, (montant, motifs)) in negatifs {
                let Some(&piece) = moteur.get(jeu_fac) else {
                    continue;
                };
                let mut motifs = motifs;
                motifs.sort();
                motifs.dedup();
                match ent
                    .creer_avoir_for_actor(
                        etab,
                        admin,
                        role,
                        piece,
                        &AvoirBody {
                            motif: motifs.join(", "),
                            montant_centimes: Some(montant), ..Default::default()
},
                    )
                    .await
                {
                    Ok(d) => avoirs.push(d.facture.id),
                    Err(e) => {
                        if rap.refus.len() < 12 {
                            rap.refus.push(format!("avoir sur {jeu_fac} : {e}"));
                        }
                    }
                }
            }
            for lot in avoirs.chunks(500) {
                if lot.len() > 20 {
                    ent.echantillon_emission_for_actor(etab, admin, role, lot)
                        .await
                        .map_err(etape("échantillon des avoirs"))?;
                }
                match ent
                    .emettre_for_actor(
                        etab,
                        admin,
                        role,
                        &EmissionBody {
                            factures: lot.to_vec(),
                        },
                    )
                    .await
                {
                    Ok(r) => rap.avoirs += r.emises.len(),
                    Err(e) => rap.refus.push(format!("émission des avoirs : {e}")),
                }
            }
        }
    }

    // -- Règlements (33) ------------------------------------------------------------------------------------------------
    // Une facture (pas un avoir) soldée prouve que les règlements sont passés : les avoirs réduisent le reste mais ne soldent jamais
    // une facture du jeu.
    let deja_regle = ent
        .factures_for_actor(etab, admin, role, Some("soldee".into()), None, None)
        .await
        .map_err(etape("factures soldées"))?
        .iter()
        .any(|f| f.type_piece == "facture");
    if !deja_regle {
        if let Some(t_reg) = jeu.tables.get("33_reglements") {
            let (g_id, g_fac, g_foyer, g_date, g_mt, g_moyen, g_rapp) = (
                t_reg.colonne("id"),
                t_reg.colonne("facture_id"),
                t_reg.colonne("foyer_id"),
                t_reg.colonne("date"),
                t_reg.colonne("montant_centimes"),
                t_reg.colonne("moyen"),
                t_reg.colonne("rapprochement"),
            );
            let payeur_de: BTreeMap<&str, &str> = f_id
                .iter()
                .copied()
                .zip(t_fac.colonne("responsable_payeur_id"))
                .collect();
            let (f_foyer, f_numero) = (t_fac.colonne("foyer_id"), t_fac.colonne("numero"));
            // Règlements du jeu par foyer (les deux prélèvements `rejete` n'ont rien encaissé).
            let mut par_foyer: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
            for i in 0..g_fac.len() {
                if g_rapp[i] != "rejete" {
                    par_foyer.entry(g_foyer[i]).or_default().push(i);
                }
            }
            for (fj, mut regs) in par_foyer {
                regs.sort_by_key(|&i| g_date[i]);
                // Les factures du foyer dans l'ordre d'émission, et lesquelles le jeu a réglées.
                let mut factures_jeu: Vec<usize> =
                    (0..f_id.len()).filter(|&i| f_foyer[i] == fj).collect();
                factures_jeu.sort_by_key(|&i| (f_emission[i], f_numero[i]));
                let payee = |i: usize| regs.iter().any(|&r| g_fac[r] == f_id[i]);
                // Imputation du moteur : toujours la plus ancienne facture ouverte. Elle ne reproduit le jeu que si aucune
                // facture non réglée ne précède une facture réglée ; sinon on encaisse facture par facture.
                let (mut ouverte_vue, mut trou) = (false, false);
                for &i in &factures_jeu {
                    if !payee(i) {
                        ouverte_vue = true;
                    } else if ouverte_vue {
                        trou = true;
                    }
                }
                let compte = resolu(
                    fj,
                    regs.first().and_then(|&r| payeur_de.get(g_fac[r]).copied()),
                );
                let Some(foyer) = foyer_de(ent, etab, &mut foyer_reel, fj, compte).await? else {
                    if rap.refus.len() < 12 {
                        rap.refus
                            .push(format!("règlements du foyer {fj} : aucun compte famille"));
                    }
                    continue;
                };
                let pieces: Vec<Uuid> = if trou {
                    let mut v = ent
                        .factures_for_actor(etab, admin, role, None, None, Some(foyer))
                        .await
                        .map_err(etape("factures du foyer"))?;
                    v.retain(|f| f.type_piece == "facture");
                    v.sort_by(|a, b| a.numero.cmp(&b.numero));
                    v.into_iter().map(|f| f.id).collect()
                } else {
                    Vec::new()
                };
                if trou && pieces.len() != factures_jeu.len() {
                    if rap.refus.len() < 12 {
                        rap.refus.push(format!(
                            "foyer {fj} : {} factures du jeu pour {} du moteur",
                            factures_jeu.len(),
                            pieces.len()
                        ));
                    }
                    continue;
                }
                for i in regs {
                    let Ok(date) = NaiveDate::parse_from_str(g_date[i], "%Y-%m-%d") else {
                        continue;
                    };
                    let montant: i64 = g_mt[i].parse().unwrap_or(0);
                    let resultat = if trou {
                        let rang = factures_jeu.iter().position(|&k| f_id[k] == g_fac[i]);
                        match rang.and_then(|r| pieces.get(r)) {
                            Some(&piece) => ent
                                .encaisser_facture_for_actor(
                                    role,
                                    domain_eleve::EncaisserFacture {
                                        etablissement_id: etab,
                                        facture_id: piece,
                                        montant_centimes: montant,
                                        moyen: match g_moyen[i] {
                                            "Chèque" => domain_eleve::MoyenPaiement::Cheque,
                                            "Virement" => domain_eleve::MoyenPaiement::Virement,
                                            _ => domain_eleve::MoyenPaiement::Prelevement,
                                        },
                                        reference: Some(format!("DEMO-{}", g_id[i])),
                                        actor_user_id: admin,
                                    },
                                )
                                .await
                                .map(|_| ())
                                .map_err(|e| e.to_string()),
                            None => Err("facture introuvable".to_string()),
                        }
                    } else {
                        let (moyen, ref_pref) = moyen_reglement(g_moyen[i]);
                        ent.enregistrer_reglement_for_actor(
                            etab,
                            admin,
                            role,
                            &ReglementBody {
                                foyer_id: foyer,
                                montant_centimes: montant,
                                moyen: moyen.to_string(),
                                reference: Some(format!(
                                    "{} {} {}",
                                    ref_pref.unwrap_or("Démo"),
                                    date.format("%m/%Y"),
                                    &g_id[i][..8]
                                )),
                                recu_le: Some(date.min(aujourd_hui)),
                            },
                        )
                        .await
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                    };
                    match resultat {
                        Ok(()) => rap.reglements += 1,
                        Err(e) => {
                            if rap.refus.len() < 12 {
                                rap.refus.push(format!("règlement {} : {e}", g_fac[i]));
                            }
                        }
                    }
                }
            }
        }
    }

    // -- Mandats (35) et rejets (34) ------------------------------------------------------------------------------------
    let Some(t_man) = jeu.tables.get("35_mandats_sepa") else {
        return Ok(rap);
    };
    let (m_foyer, m_resp, m_statut) = (
        t_man.colonne("foyer_id"),
        t_man.colonne("responsable_id"),
        t_man.colonne("statut"),
    );
    let deja_mandats = ent
        .list_mandats_sepa_for_actor(etab, admin, role)
        .await
        .map_err(etape("mandats"))?;
    let foyers_avec_mandat: std::collections::BTreeSet<Uuid> =
        deja_mandats.iter().map(|m| m.foyer_id).collect();
    let mut rang: u64 = 100;

    // Rejets : le foyer concerné reçoit d'abord son mandat, puis le moteur prépare, exporte et rejette.
    if let Some(t_rej) = jeu.tables.get("34_rejets_prelevement") {
        let deja_rejets = ent
            .rejets_for_actor(etab, admin, role)
            .await
            .map_err(etape("rejets"))?;
        if deja_rejets.is_empty() && !t_rej.lignes.is_empty() {
            let (j_foyer, j_mt, j_motif) = (
                t_rej.colonne("foyer_id"),
                t_rej.colonne("montant_centimes"),
                t_rej.colonne("motif"),
            );
            ent.modifier_parametres_finances_for_actor(
                etab,
                admin,
                role,
                &ParametresFinancesBody {
                    crediteur_nom: Some("OGEC Sainte-Aurore (fictif)".into()),
                    crediteur_ics: Some("FR00ZZZ000000".into()),
                    ..Default::default()
                },
            )
            .await
            .map_err(etape("paramètres de facturation"))?;
            let mut foyers_rejet: Vec<&str> = j_foyer.clone();
            foyers_rejet.sort();
            foyers_rejet.dedup();
            let mut reels: Vec<(&str, Uuid)> = Vec::new();
            for fj in foyers_rejet {
                let compte = resolu(fj, None);
                let Some(foyer) = foyer_de(ent, etab, &mut foyer_reel, fj, compte).await? else {
                    continue;
                };
                if !foyers_avec_mandat.contains(&foyer) {
                    let k = (0..m_foyer.len())
                        .find(|&k| m_foyer[k] == fj && m_statut[k] != "actif")
                        .or_else(|| (0..m_foyer.len()).find(|&k| m_foyer[k] == fj));
                    if let Some(k) = k {
                        let (iban, titulaire) = (iban_fr_fictif(900 + reels.len() as u64), {
                            (0..r_id.len())
                                .find(|&r| r_id[r] == m_resp[k])
                                .map(|r| format!("{} {}", r_prenom[r], r_nom[r]))
                                .unwrap_or_else(|| "Titulaire fictif".into())
                        });
                        ent.creer_mandat_sepa_for_actor(
                            role,
                            admin,
                            domain_eleve::CreerMandatSepa {
                                etablissement_id: etab,
                                foyer_id: foyer,
                                rum: String::new(),
                                iban,
                                bic: Some("BNPAFRPP".into()),
                                titulaire,
                                signe_at: chrono::Utc::now() - chrono::Duration::days(110),
                                actor_user_id: admin,
                            },
                        )
                        .await
                        .map_err(etape("mandat du foyer en rejet"))?;
                        rap.mandats += 1;
                    }
                }
                reels.push((fj, foyer));
            }
            creancier_de_demo(ent, jeu, etab, admin).await?;
            let execution = aujourd_hui + chrono::Duration::days(30);
            let prep = ent
                .preparer_prelevements_for_actor(
                    etab,
                    admin,
                    role,
                    &PreparationBody {
                        date_execution: execution,
                    },
                )
                .await
                .map_err(etape("préparation des prélèvements"))?;
            for e in prep.ecartes.iter().take(4) {
                rap.refus
                    .push(format!("prélèvement écarté ({}) : {}", e.foyer, e.motif));
            }
            // Sans créancier validé à deux, l'export est refusé : le chargeur le dit et continue (la démo ne vit pas de ce palier).
            if let Err(e) = ent
                .exporter_prelevements_for_actor(
                    etab,
                    admin,
                    role,
                    &ExportPrelevementsBody {
                        date_execution: execution,
                        format: Some("csv".into()),
                    },
                )
                .await
            {
                rap.refus.push(format!("export des prélèvements : {e}"));
            }
            let exportes = ent
                .prelevements_for_actor(etab, admin, role, Some("exporte".into()), Some(execution))
                .await
                .map_err(etape("prélèvements exportés"))?;
            for i in 0..j_foyer.len() {
                let Some(&(_, foyer)) = reels.iter().find(|(fj, _)| *fj == j_foyer[i]) else {
                    continue;
                };
                let montant: i64 = j_mt[i].parse().unwrap_or(0);
                let code = j_motif[i].split_whitespace().next().unwrap_or("AM04");
                let Some(p) = exportes
                    .iter()
                    .find(|p| p.foyer_id == foyer && p.montant_centimes == montant)
                else {
                    rap.refus.push(format!(
                        "rejet {} : aucun prélèvement de {} centimes",
                        j_foyer[i], montant
                    ));
                    continue;
                };
                match ent
                    .traiter_rejet_for_actor(
                        etab,
                        admin,
                        role,
                        p.id,
                        &RejetBody {
                            code: code.to_string(),
                        },
                    )
                    .await
                {
                    Ok(_) => rap.rejets += 1,
                    Err(e) => rap.refus.push(format!("rejet {code} : {e}")),
                }
            }
        }
    }

    // Les autres mandats actifs du jeu.
    let deja_mandats = ent
        .list_mandats_sepa_for_actor(etab, admin, role)
        .await
        .map_err(etape("mandats"))?;
    let mut foyers_avec_mandat: std::collections::BTreeSet<Uuid> =
        deja_mandats.iter().map(|m| m.foyer_id).collect();
    for k in 0..m_foyer.len() {
        if m_statut[k] != "actif" {
            continue;
        }
        let compte = resolu(m_foyer[k], Some(m_resp[k]));
        let Some(foyer) = foyer_de(ent, etab, &mut foyer_reel, m_foyer[k], compte).await? else {
            continue;
        };
        if foyers_avec_mandat.contains(&foyer) {
            continue;
        }
        rang += 1;
        let titulaire = (0..r_id.len())
            .find(|&r| r_id[r] == m_resp[k])
            .map(|r| format!("{} {}", r_prenom[r], r_nom[r]))
            .unwrap_or_else(|| "Titulaire fictif".into());
        let r = ent
            .creer_mandat_sepa_for_actor(
                role,
                admin,
                domain_eleve::CreerMandatSepa {
                    etablissement_id: etab,
                    foyer_id: foyer,
                    rum: String::new(),
                    iban: iban_fr_fictif(rang),
                    bic: Some("BNPAFRPP".into()),
                    titulaire,
                    signe_at: chrono::Utc::now() - chrono::Duration::days(110),
                    actor_user_id: admin,
                },
            )
            .await;
        match r {
            Ok(_) => {
                rap.mandats += 1;
                foyers_avec_mandat.insert(foyer);
            }
            Err(e) => {
                if rap.refus.len() < 12 {
                    rap.refus
                        .push(format!("mandat du foyer {} : {e}", m_foyer[k]));
                }
            }
        }
    }
    Ok(rap)
}

/// Suites de jours fermés → périodes `(type, premier jour de semaine, dernier jour de semaine)` : trois jours de
/// semaine ou plus = « vacances », moins = « ferie ». Une suite sans jour de semaine (week-end seul) est ignorée.
pub fn periodes_de_fermeture(
    mut fermes: Vec<NaiveDate>,
) -> Vec<(&'static str, NaiveDate, NaiveDate)> {
    use chrono::{Datelike, Weekday};
    fermes.sort();
    fermes.dedup();
    let mut suites: Vec<Vec<NaiveDate>> = Vec::new();
    for j in fermes {
        match suites.last_mut() {
            Some(s) if s.last().is_some_and(|d| (j - *d).num_days() == 1) => s.push(j),
            _ => suites.push(vec![j]),
        }
    }
    let semaine = |d: &&NaiveDate| !matches!(d.weekday(), Weekday::Sat | Weekday::Sun);
    suites
        .iter()
        .filter_map(|s| {
            let (du, au) = (s.iter().find(semaine)?, s.iter().rev().find(semaine)?);
            let nb = s.iter().filter(semaine).count();
            Some((if nb >= 3 { "vacances" } else { "ferie" }, *du, *au))
        })
        .collect()
}

/// Palier 13 : vacances et jours fériés (fichier `02b_calendrier`), dans le référentiel que lit le moteur d'EDT.
///
/// Chaque suite de jours fermés qui contient au moins un jour de semaine devient une période (`ref_creer_vacances`),
/// bornée à son premier et à son dernier jour de semaine : le week-end est déjà fermé par la grille. Trois jours de
/// semaine ou plus : « vacances » ; moins : « ferie ». Sans ce palier, le moteur génère des séances (donc des appels)
/// pendant les vacances. Rejouable : si une période de ce palier existe, rien n'est recréé.
/// Retourne le nombre de périodes créées.
pub async fn charger_calendrier(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<usize, ErreurDemo> {
    const PREFIXE: &str = "(démo) ";
    let t = jeu
        .tables
        .get("02b_calendrier")
        .ok_or(ErreurDemo::Lecture("02b_calendrier".into()))?;
    let acteur = Acteur {
        etablissement_id: etab,
        user_id: admin,
        role: "admin",
    };
    let deja = ent
        .list_periodes_vacances_for_actor(etab, "admin")
        .await
        .map_err(etape("vacances"))?;
    if deja.iter().any(|p| p.libelle.starts_with(PREFIXE)) {
        return Ok(0);
    }
    let (jours, ouvres) = (t.colonne("jour"), t.colonne("ouvre"));
    let mut fermes: Vec<NaiveDate> = Vec::new();
    for (j, o) in jours.iter().zip(ouvres.iter()) {
        if *o == "0" {
            fermes
                .push(NaiveDate::parse_from_str(j, "%Y-%m-%d").map_err(|_| ErreurDemo::Manifeste)?);
        }
    }
    let mut n = 0;
    for (kind, du, au) in periodes_de_fermeture(fermes) {
        let nom = if kind == "vacances" {
            "Vacances"
        } else {
            "Jour férié ou pont"
        };
        ent.ref_creer_vacances(&acteur, &format!("{PREFIXE}{nom}"), kind, du, au)
            .await
            .map_err(etape("période de vacances"))?;
        n += 1;
    }
    Ok(n)
}

/// Palier 14 : séances passées, de la rentrée à la veille du jour du chargement, à partir de l'EDT publié.
///
/// Le moteur d'EDT ne publie jamais une version avec effet dans le passé : celle du palier 10 prend effet le jour du
/// chargement, et la version « reprise » qu'il ouvre pour le passé est vide. Sans toucher au moteur, ce palier (labo
/// seulement, base du jeu) range la version « reprise » (état « remplacée ») et fait valoir la version publiée dès la
/// rentrée, puis appelle la génération normale (`ref_generer_seances`) de la rentrée à la veille, et régénère la suite
/// de l'année pour tenir compte du calendrier (à lancer après `charger_edt` et `charger_calendrier`). L'assiduité et le
/// cahier de textes du jeu s'appuient alors sur des séances datées de l'historique.
/// Rejouable (rien à créer au second passage). Retourne `(séances passées créées, séances futures retirées ou créées)`.
pub async fn charger_seances_passees(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
    url_base: &str,
) -> Result<(i64, i64), ErreurDemo> {
    use sqlx::postgres::PgPoolOptions;
    let acteur = Acteur {
        etablissement_id: etab,
        user_id: admin,
        role: "admin",
    };
    let libelle = champ(jeu, "02_annees_periodes", "annee")
        .first()
        .copied()
        .unwrap_or("2026-2027")
        .to_string();
    let annees = ent.ref_annees(&acteur).await.map_err(etape("années"))?;
    let annee = annees
        .into_iter()
        .find(|a| a.libelle == libelle)
        .ok_or(ErreurDemo::Manifeste)?;

    // La version publiée doit valoir dès la rentrée (le moteur la fait valoir dès le jour du chargement).
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(url_base)
        .await
        .map_err(etape("connexion"))?;
    let mut tx = pool.begin().await.map_err(etape("transaction"))?;
    sqlx::query("SELECT set_config('app.etablissement_id', $1, true)")
        .bind(etab.to_string())
        .execute(&mut *tx)
        .await
        .map_err(etape("contexte d'établissement"))?;
    // Les versions « reprise » publiées (vides : le jeu n'a aucun créneau historique) laissent la place.
    sqlx::query(
        "UPDATE ent_edt_version v SET etat = 'remplacee', remplace_etat_avant = 'publiee'
          WHERE v.etablissement_id = $1 AND v.annee_id = $2 AND v.origine = 'reprise' AND v.nature = 'base'
            AND v.etat = 'publiee'
            AND NOT EXISTS (SELECT 1 FROM ent_edt_placement p WHERE p.etablissement_id = v.etablissement_id AND p.version_id = v.id)",
    )
    .bind(etab)
    .bind(annee.id)
    .execute(&mut *tx)
    .await
    .map_err(etape("version de reprise"))?;
    sqlx::query(
        "UPDATE ent_edt_version SET valable_du = $3
          WHERE etablissement_id = $1 AND annee_id = $2 AND origine = 'saisie' AND nature = 'base'
            AND etat = 'publiee' AND valable_du > $3",
    )
    .bind(etab)
    .bind(annee.id)
    .bind(annee.date_debut)
    .execute(&mut *tx)
    .await
    .map_err(etape("validité de la version publiée"))?;
    tx.commit().await.map_err(etape("validation"))?;
    pool.close().await;

    let aujourdhui = ent
        .aujourdhui_etablissement(etab)
        .await
        .map_err(etape("jour de l'établissement"))?;
    let passees = match aujourdhui.pred_opt() {
        Some(veille) if veille >= annee.date_debut => {
            let r = ent
                .ref_generer_seances(
                    &acteur,
                    annee.id,
                    Some(annee.date_debut),
                    Some(veille.min(annee.date_fin)),
                )
                .await
                .map_err(etape("séances passées"))?;
            r.creees
        }
        _ => 0,
    };
    // La suite de l'année : les séances posées pendant les vacances (calendrier chargé après) sont retirées.

    let r = ent
        .ref_generer_seances(
            &acteur,
            annee.id,
            Some(aujourdhui.max(annee.date_debut)),
            Some(annee.date_fin),
        )
        .await
        .map_err(etape("séances à venir"))?;
    Ok((passees, r.creees + r.supprimees + r.retirees))
}

/// Caisse de guichet (socle 25, P1a à P1c) : la caisse de l'accueil avec sa session du jour (apport de monnaie, trois règlements en
/// espèces encaissés), deux enveloppes déposées à l'accueil (une reçue par la comptabilité, une à remettre) et un bordereau de remise
/// de trois chèques. Retourne ce qui a été créé, sous forme de phrase pour le bilan ; les refus sont listés, jamais fatals.
pub async fn charger_caisse_guichet(
    ent: &PgEnt,
    etab: Uuid,
    admin: Uuid,
) -> Result<(String, Vec<String>), ErreurDemo> {
    use ent_types::finances::ReglementBody;
    use ent_types::paiements_caisse::{
        CreerCaisseBody, CreerRemiseBody, MouvementBody, ReceptionnerEnveloppeBody, RecevoirEnveloppeBody,
    };
    let role = "admin";
    let mut refus: Vec<String> = Vec::new();
    let mut note = |r: Result<(), String>, quoi: &str| {
        if let Err(e) = r {
            if refus.len() < 12 {
                refus.push(format!("{quoi} : {e}"));
            }
        }
    };
    let existantes = ent
        .reglements_for_actor(etab, admin, role, None)
        .await
        .map_err(|e| ErreurDemo::Ecriture(e.to_string()))?;
    let a_remettre = ent
        .reglements_a_remettre_for_actor(etab, admin, role, "cheque")
        .await
        .map_err(|e| ErreurDemo::Ecriture(e.to_string()))?;
    let mut foyers: Vec<Uuid> = Vec::new();
    for r in &existantes {
        if !foyers.contains(&r.foyer_id) {
            foyers.push(r.foyer_id);
        }
    }
    let caisse = ent
        .creer_caisse_for_actor(
            etab,
            admin,
            role,
            &CreerCaisseBody {
                libelle: "Caisse de l'accueil".into(),
                lieu: Some("Hall d'accueil".into()),
                nature: Some("permanente".into()),
            },
        )
        .await
        .map_err(|e| ErreurDemo::Ecriture(e.to_string()))?;
    note(
        ent.ouvrir_caisse_for_actor(etab, admin, role, caisse.id)
            .await
            .map(|_| ())
            .map_err(|e| e.to_string()),
        "ouverture de la caisse",
    );
    note(
        ent.mouvement_caisse_for_actor(
            etab,
            admin,
            role,
            caisse.id,
            &MouvementBody {
                nature: "apport".into(),
                montant_centimes: Some(20_000),
                reglement_id: None,
                recharge_id: None,
                reference: None,
                motif: Some("Fond de monnaie du matin".into()),
            },
        )
        .await
        .map(|_| ())
        .map_err(|e| e.to_string()),
        "apport de monnaie",
    );
    let jour = chrono::Utc::now().date_naive();
    let mut encaisses = 0;
    for (foyer, montant) in foyers.iter().zip([4_500_i64, 12_000, 6_300]) {
        let reglement = ent
            .enregistrer_reglement_for_actor(
                etab,
                admin,
                role,
                &ReglementBody {
                    foyer_id: *foyer,
                    montant_centimes: montant,
                    moyen: "especes".into(),
                    reference: Some("Guichet démo".into()),
                    recu_le: Some(jour),
                },
            )
            .await;
        match reglement {
            Ok(r) => {
                let entree = ent.mouvement_caisse_for_actor(
                    etab,
                    admin,
                    role,
                    caisse.id,
                    &MouvementBody {
                        nature: "encaissement".into(),
                        montant_centimes: None,
                        reglement_id: Some(r.id),
                        recharge_id: None,
                        reference: None,
                        motif: None,
                    },
                )
                .await;
                encaisses += usize::from(entree.is_ok());
                note(entree.map(|_| ()).map_err(|e| e.to_string()), "encaissement en espèces");
            }
            Err(e) => note(Err(e.to_string()), "règlement en espèces"),
        }
    }
    let mut enveloppes = 0;
    for (moyen, montant, famille) in [("cheque", 25_000_i64, "Famille Morel (4e B)"), ("especes", 8_000, "Famille Diallo (6e A)")] {
        match ent
            .recevoir_enveloppe_for_actor(
                etab,
                admin,
                role,
                &RecevoirEnveloppeBody {
                    moyen: moyen.into(),
                    montant_declare_centimes: montant,
                    compte_id: None,
                    depose_par: Some(famille.into()),
                },
            )
            .await
        {
            Ok(e) => {
                enveloppes += 1;
                if moyen == "cheque" {
                    note(
                        ent.receptionner_enveloppe_for_actor(
                            etab,
                            admin,
                            role,
                            e.id,
                            &ReceptionnerEnveloppeBody {
                                montant_compte_centimes: montant,
                                motif_ecart: None,
                            },
                        )
                        .await
                        .map(|_| ())
                        .map_err(|e| e.to_string()),
                        "réception d'enveloppe",
                    );
                }
            }
            Err(e) => note(Err(e.to_string()), "enveloppe"),
        }
    }
    let cheques: Vec<Uuid> = a_remettre.iter().take(3).map(|r| r.id).collect();
    let mut remise = 0;
    if !cheques.is_empty() {
        match ent
            .creer_remise_for_actor(etab, admin, role, &CreerRemiseBody { reglement_ids: cheques })
            .await
        {
            Ok(_) => remise = 1,
            Err(e) => note(Err(e.to_string()), "remise de chèques"),
        }
    }
    Ok((
        format!("caisse de guichet : 1 caisse, {encaisses} règlement(s) en espèces, {enveloppes} enveloppe(s), {remise} remise(s) de chèques"),
        refus,
    ))
}
