//! Palier 2 : écriture en base du socle « établissement » (établissement, administrateur, année, matières, salles,
//! classes), par les services métier. Idempotent sur l'identifiant de l'établissement : un second passage ne recrée rien.
//!
//! Hors de ce palier (paliers suivants) : périodes et ouverture de l'année, personnels, élèves, EDT, notes…

use chrono::NaiveDate;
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
        for (code, lib) in t.colonne("code").into_iter().zip(t.colonne("libelle")) {
            if salles_existantes.iter().any(|e| e == code) {
                continue;
            }
            let cmd = CreerSalle {
                etablissement_id: etab,
                code: code.into(),
                libelle: lib.into(),
                capacite: None,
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
    for i in 0..rid.len() {
        let Some(&c) = compte_de.get(rid[i]) else {
            continue;
        };
        let u = ent
            .register_user(
                cm[c],
                cw[c],
                Some(&format!("{} {}", rpr[i], rnom[i])),
                etab,
                "parent",
            )
            .await
            .map_err(etape("compte famille"))?;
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
            siren: None,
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
/// déléguée à la protection des données, qui atteste l'avis favorable N-1 ; un rôle « Santé (démo) » pour l'admin
/// (demande, activation, cercle de soins) ; l'infirmière scolaire entre dans le cercle. Rejouable (déjà en N-1 : rien).
/// Retourne le nombre d'éléments créés.
pub async fn charger_sante(ent: &PgEnt, jeu: &Jeu, etab: Uuid, admin: Uuid) -> Result<usize, ErreurDemo> {
    use ent_auth::{Action, Portee};
    use ent_db::sante_s1::{AjoutMembre, Attester};
    use ent_db::{Droit, RoleSaisie};
    // Les droits de santé de l'admin viennent du rôle « Santé (démo) » : le créer d'abord si besoin.
    let mut n = 0;
    let roles = ent.list_roles_for_actor(etab, admin, "admin").await.map_err(etape("rôles"))?;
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
            vec![Action::SanteModuleLire, Action::SanteModuleAttester, Action::SanteJournalLire],
        ),
    ];
    let mut ids = Vec::new();
    for (nom, actions, existant) in a_creer {
        let id = match existant {
            Some(id) => id,
            None => {
                let droits = actions
                    .into_iter()
                    .map(|action| Droit { action, portee: Portee::Etablissement, cibles: vec![] })
                    .collect();
                n += 1;
                ent.creer_role_for_actor(
                    etab,
                    admin,
                    "admin",
                    RoleSaisie { nom: nom.into(), description: Some("Rôle de démonstration".into()), modele: None, droits },
                )
                .await
                .map_err(etape("rôle santé"))?
                .id
            }
        };
        ids.push(id);
    }
    // Comptes : DPO (fonction du fichier 07) et infirmière, via le fichier des comptes.
    let pers = jeu.tables.get("07_personnels").ok_or(ErreurDemo::Lecture("07_personnels".into()))?;
    let comptes = jeu.tables.get("14_comptes").ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (pid, pfon) = (pers.colonne("id"), pers.colonne("fonction"));
    let (cs, cm, cw) = (comptes.colonne("sujet_id"), comptes.colonne("courriel"), comptes.colonne("mot_de_passe_demo"));
    let trouver = |motif: &str| -> Option<(&str, &str)> {
        let i = pfon.iter().position(|f| f.contains(motif))?;
        let j = cs.iter().position(|s| *s == pid[i])?;
        Some((cm[j], cw[j]))
    };
    let (Some(dpo), Some(inf)) = (trouver("protection des données"), trouver("Infirmière")) else {
        return Err(ErreurDemo::Manifeste);
    };
    let dpo_s = ent.login(dpo.0, dpo.1, etab).await.map_err(etape("connexion du DPO"))?;
    let inf_s = ent.login(inf.0, inf.1, etab).await.map_err(etape("connexion de l'infirmière"))?;
    let _ = ent.attribuer_role_for_actor(etab, admin, "admin", ids[0], admin, None).await;
    let _ = ent.attribuer_role_for_actor(etab, admin, "admin", ids[1], dpo_s.user_id, None).await;

    let e = ent.sante_module_etat_for_actor(etab, admin, "admin").await.map_err(etape("état du module santé"))?;
    if e.niveau == "n1" {
        return Ok(n);
    }
    if e.demande.is_none() {
        ent.sante_module_demander_for_actor(etab, admin, "admin", "n1").await.map_err(etape("demande N-1"))?;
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
        let m = AjoutMembre { user_id: inf_s.user_id, fonction: "infirmier".into(), du: jour, au: None };
        ent.sante_cercle_ajouter_for_actor(etab, admin, "admin", m).await.map_err(etape("cercle de soins"))?;
        n += 1;
    }
    ent.sante_module_activer_for_actor(etab, admin, "admin", "n1").await.map_err(etape("activation N-1"))?;
    n += 1;
    Ok(n)
}

fn ent_demo_jour() -> NaiveDate {
    chrono::Utc::now().date_naive()
}

/// Palier 9 : enseignements (fichier 08) : un cours par couple (classe, matière) et le professeur qui le tient, avec le
/// professeur principal. Rejouable (un cours déjà ouvert pour la classe et la matière est conservé, son service aussi).
/// Retourne `(cours créés, services posés)`.
pub async fn charger_enseignements(ent: &PgEnt, jeu: &Jeu, etab: Uuid, admin: Uuid) -> Result<(usize, usize), ErreurDemo> {
    use ent_db::structure_cours::CoursSaisie;
    let acteur = Acteur { etablissement_id: etab, user_id: admin, role: "admin" };
    let t = jeu.tables.get("08_enseignements").ok_or(ErreurDemo::Lecture("08_enseignements".into()))?;
    let comptes = jeu.tables.get("14_comptes").ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (cs, cm, cw) = (comptes.colonne("sujet_id"), comptes.colonne("courriel"), comptes.colonne("mot_de_passe_demo"));

    let annees = ent.ref_annees(&acteur).await.map_err(etape("années"))?;
    let libelle = champ(jeu, "02_annees_periodes", "annee").first().copied().unwrap_or("2026-2027").to_string();
    let annee = annees.into_iter().find(|a| a.libelle == libelle).ok_or(ErreurDemo::Manifeste)?.id;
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
    let (mut cours_crees, mut services) = (0, 0);
    let (c_classe, c_mat, c_ens, c_h, c_pp) = (
        t.colonne("classe"),
        t.colonne("matiere"),
        t.colonne("enseignant_id"),
        t.colonne("heures_hebdo"),
        t.colonne("professeur_principal"),
    );
    for i in 0..c_classe.len() {
        let classe = classes.iter().find(|c| c.code == c_classe[i]).ok_or(ErreurDemo::Manifeste)?;
        let matiere = matieres.iter().find(|m| m.code == c_mat[i]).ok_or(ErreurDemo::Manifeste)?;
        let prof = match profs.get(c_ens[i]) {
            Some(u) => *u,
            None => {
                let j = cs.iter().position(|s| *s == c_ens[i]).ok_or(ErreurDemo::Manifeste)?;
                let u = ent.login(cm[j], cw[j], etab).await.map_err(etape("connexion du professeur"))?.user_id;
                profs.insert(c_ens[i].to_string(), u);
                u
            }
        };
        let cours = match existants.iter().find(|c| c.classe_id == Some(classe.id) && c.matiere_id == Some(matiere.id)) {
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
                ent.structure_cours_creer(&acteur, s).await.map_err(etape("cours"))?
            }
        };
        if cours.nb_services == 0 {
            ent.structure_cours_pourvoir(&acteur, cours.id, prof, c_pp[i] == "1")
                .await
                .map_err(etape("service du professeur"))?;
            services += 1;
        }
    }
    Ok((cours_crees, services))
}

/// Palier 10 : grille horaire du jeu, version d'emploi du temps « de démonstration » et publication (fichier 06). Les
/// créneaux des classes sont posés ; ceux des groupes de spécialités attendent leurs groupes (palier suivant). La
/// publication prend effet au début de l'année (forçage motivé, direction) pour que l'historique du jeu ait ses séances.
/// Rejouable (une version de ce libellé existe : rien). Retourne `(placements posés, créneaux de groupe laissés)`.
pub async fn charger_edt(ent: &PgEnt, jeu: &Jeu, etab: Uuid, admin: Uuid) -> Result<(usize, usize), ErreurDemo> {
    use ent_db::edt_versions::{NouveauPlacement, PositionPlacement};
    use ent_db::CreneauGrilleSaisie;
    const LIBELLE: &str = "EDT de démonstration 2026-2027";
    let acteur = Acteur { etablissement_id: etab, user_id: admin, role: "admin" };
    let t = jeu.tables.get("06_edt_creneaux").ok_or(ErreurDemo::Lecture("06_edt_creneaux".into()))?;
    let annees = ent.ref_annees(&acteur).await.map_err(etape("années"))?;
    let libelle = champ(jeu, "02_annees_periodes", "annee").first().copied().unwrap_or("2026-2027").to_string();
    let annee = annees.into_iter().find(|a| a.libelle == libelle).ok_or(ErreurDemo::Manifeste)?;

    let versions = ent.edt_versions(&acteur, annee.id).await.map_err(etape("versions d'EDT"))?;
    let existante = versions.iter().find(|v| v.libelle == LIBELLE).cloned();
    if existante.as_ref().is_some_and(|v| v.publiee_le.is_some()) {
        return Ok((0, 0));
    }

    // Droits de publication : rôle « EDT (démo) » pour l'admin (publier, forcer l'effet au début de l'année).
    {
        use ent_auth::{Action, Portee};
        use ent_db::{Droit, RoleSaisie};
        const NOM: &str = "EDT (démo)";
        let roles = ent.list_roles_for_actor(etab, admin, "admin").await.map_err(etape("rôles"))?;
        let role = match roles.iter().find(|r| r.nom == NOM) {
            Some(r) => r.id,
            None => {
                let droits = [Action::EdtGerer, Action::EdtPublier, Action::EdtForcerConflit]
                    .into_iter()
                    .map(|action| Droit { action, portee: Portee::Etablissement, cibles: vec![] })
                    .collect();
                ent.creer_role_for_actor(
                    etab,
                    admin,
                    "admin",
                    RoleSaisie { nom: NOM.into(), description: Some("Rôle de démonstration".into()), modele: None, droits },
                )
                .await
                .map_err(etape("rôle EDT"))?
                .id
            }
        };
        let _ = ent.attribuer_role_for_actor(etab, admin, "admin", role, admin, None).await;
    }
    if let Some(v) = existante {
        return publier_edt(ent, &acteur, v.id, annee.date_debut).await.map(|_| (0, 0));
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
            demi_journee: if cc[i].starts_with('M') { "matin" } else { "apres_midi" }.into(),
            heure_debut: h(cd[i])?,
            heure_fin: h(cf[i])?,
        });
    }
    grille.sort_by_key(|g| g.heure_debut);
    ent.ref_definir_grille(&acteur, None, &grille).await.map_err(etape("grille horaire"))?;

    let classes = ent
        .referentiel_classes("admin", etab, Some(annee.id), chrono::Utc::now().date_naive())
        .await
        .map_err(refus)?;
    let matieres = ent.list_matieres(etab).await.map_err(refus)?;
    let salles = ent.list_salles_for_actor(etab, "admin").await.map_err(refus)?;
    let cours = ent
        .structure_cours_liste(&acteur, Some(annee.id), None, None, false, false)
        .await
        .map_err(etape("cours"))?;

    let groupes_vues = ent
        .structure_groupes_liste(&acteur, Some(annee.id), None, None, false, Some(annee.date_debut))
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
            let classe = classes.iter().find(|c| c.code == cl[i]).ok_or(ErreurDemo::Manifeste)?;
            let matiere = matieres.iter().find(|m| m.code == cm[i]).ok_or(ErreurDemo::Manifeste)?;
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
        let lieux = salles.iter().find(|s| s.code == cs[i]).map(|s| vec![s.id]).unwrap_or_default();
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
        ent.edt_placement_creer(&acteur, cmd).await.map_err(etape("placement d'EDT"))?;
        poses += 1;
    }
    publier_edt(ent, &acteur, version.id, annee.date_debut).await?;
    Ok((poses, groupes))
}

async fn publier_edt(ent: &PgEnt, acteur: &Acteur<'_>, version: Uuid, debut: NaiveDate) -> Result<(), ErreurDemo> {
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
pub async fn charger_groupes(ent: &PgEnt, jeu: &Jeu, etab: Uuid, admin: Uuid) -> Result<(usize, usize, usize), ErreurDemo> {
    use ent_db::structure_cours::CoursSaisie;
    use ent_db::structure_composition::CompositionSaisie;
    use ent_db::structure_groupes::GroupeSaisie;
    let acteur = Acteur { etablissement_id: etab, user_id: admin, role: "admin" };
    let g8 = jeu.tables.get("08b_groupes_specialites").ok_or(ErreurDemo::Lecture("08b".into()))?;
    let g13 = jeu.tables.get("13_eleves_specialites").ok_or(ErreurDemo::Lecture("13".into()))?;
    let eleves = jeu.tables.get("11_eleves").ok_or(ErreurDemo::Lecture("11_eleves".into()))?;
    let comptes = jeu.tables.get("14_comptes").ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let annees = ent.ref_annees(&acteur).await.map_err(etape("années"))?;
    let libelle_annee = champ(jeu, "02_annees_periodes", "annee").first().copied().unwrap_or("2026-2027").to_string();
    let annee = annees.into_iter().find(|a| a.libelle == libelle_annee).ok_or(ErreurDemo::Manifeste)?;

    let matieres = ent.list_matieres(etab).await.map_err(refus)?;
    let classes_ref = ent
        .referentiel_classes("admin", etab, Some(annee.id), chrono::Utc::now().date_naive())
        .await
        .map_err(refus)?;
    let mut groupes = ent
        .structure_groupes_liste(&acteur, Some(annee.id), None, None, false, Some(annee.date_debut))
        .await
        .map_err(etape("groupes"))?;
    let mut cours = ent
        .structure_cours_liste(&acteur, Some(annee.id), None, None, false, false)
        .await
        .map_err(etape("cours"))?;
    let (mut n_groupes, mut n_membres, mut n_cours) = (0, 0, 0);
    let mut profs: std::collections::HashMap<String, Uuid> = std::collections::HashMap::new();
    let (cs, cm, cw) = (comptes.colonne("sujet_id"), comptes.colonne("courriel"), comptes.colonne("mot_de_passe_demo"));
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
                    let j = cs.iter().position(|s| *s == gp[i]).ok_or(ErreurDemo::Manifeste)?;
                    let u = ent.login(cm[j], cw[j], etab).await.map_err(etape("connexion du professeur"))?.user_id;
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
    let (m_el, m_ni, m_co) = (g13.colonne("eleve_id"), g13.colonne("niveau"), g13.colonne("groupe_code"));
    let mut par_groupe: std::collections::BTreeMap<String, Vec<Uuid>> = std::collections::BTreeMap::new();
    let mut crees: std::collections::HashMap<String, Uuid> = std::collections::HashMap::new();
    for i in 0..m_el.len() {
        let badge = e_id.iter().position(|x| *x == m_el[i]).map(|k| e_num[k]).ok_or(ErreurDemo::Manifeste)?;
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
        par_groupe.entry(format!("{}|{}", m_ni[i], m_co[i])).or_default().push(eleve);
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
pub async fn charger_roles_paie(ent: &PgEnt, jeu: &Jeu, etab: Uuid, admin: Uuid) -> Result<usize, ErreurDemo> {
    use ent_auth::{Action, Portee};
    use ent_db::{Droit, RoleSaisie};
    const NOM: &str = "Paie et RH (démo)";
    let mut n = 0;
    let roles = ent.list_roles_for_actor(etab, admin, "admin").await.map_err(etape("rôles"))?;
    let role = match roles.iter().find(|r| r.nom == NOM) {
        Some(r) => r.id,
        None => {
            let droits = [
                Action::RhDossierLire,
                Action::RhDossierGerer,
                Action::RhContratPreparer,
                Action::RhContratSigner,
                Action::RhEcheancesLire,
                Action::RhRegistreLire,
                Action::PaieRemunerationsGerer,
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
            .map(|action| Droit { action, portee: Portee::Etablissement, cibles: vec![] })
            .collect();
            n += 1;
            ent.creer_role_for_actor(
                etab,
                admin,
                "admin",
                RoleSaisie { nom: NOM.into(), description: Some("Rôle de démonstration".into()), modele: None, droits },
            )
            .await
            .map_err(etape("rôle paie"))?
            .id
        }
    };
    let pers = jeu.tables.get("07_personnels").ok_or(ErreurDemo::Lecture("07_personnels".into()))?;
    let comptes = jeu.tables.get("14_comptes").ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (pid, pfon) = (pers.colonne("id"), pers.colonne("fonction"));
    let (cs, cm, cw) = (comptes.colonne("sujet_id"), comptes.colonne("courriel"), comptes.colonne("mot_de_passe_demo"));
    for motif in ["Gestionnaire (RH et paie)", "Cheffe d'établissement"] {
        let Some(i) = pfon.iter().position(|f| *f == motif) else { continue };
        let Some(j) = cs.iter().position(|s| *s == pid[i]) else { continue };
        let u = ent.login(cm[j], cw[j], etab).await.map_err(etape("connexion"))?.user_id;
        let _ = ent.attribuer_role_for_actor(etab, admin, "admin", role, u, None).await;
    }
    let _ = ent.attribuer_role_for_actor(etab, admin, "admin", role, admin, None).await;
    Ok(n)
}

/// Palier 13 : évaluations et notes du premier et du deuxième trimestre (fichiers 15 et 16). Chaque évaluation est créée
/// par le professeur du cours (sa session, ses droits), puis ses notes sont saisies en un lot (« abs » pour les absents).
/// Rejouable par garde : si des évaluations existent déjà, rien n'est chargé. Retourne `(évaluations, notes)`.
pub async fn charger_notes(ent: &PgEnt, jeu: &Jeu, etab: Uuid, admin: Uuid) -> Result<(usize, usize), ErreurDemo> {
    use ent_types::evaluations_v3::{CelluleSaisieDto, CreerEvaluationV3Body, SaisieLotBody};
    let acteur = Acteur { etablissement_id: etab, user_id: admin, role: "admin" };
    let ev = jeu.tables.get("15_evaluations").ok_or(ErreurDemo::Lecture("15_evaluations".into()))?;
    let nt = jeu.tables.get("16_notes").ok_or(ErreurDemo::Lecture("16_notes".into()))?;
    let el = jeu.tables.get("11_eleves").ok_or(ErreurDemo::Lecture("11_eleves".into()))?;
    let comptes = jeu.tables.get("14_comptes").ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (cs, cm, cw) = (comptes.colonne("sujet_id"), comptes.colonne("courriel"), comptes.colonne("mot_de_passe_demo"));

    let annees = ent.ref_annees(&acteur).await.map_err(etape("années"))?;
    let libelle = champ(jeu, "02_annees_periodes", "annee").first().copied().unwrap_or("2026-2027").to_string();
    let annee = annees.into_iter().find(|a| a.libelle == libelle).ok_or(ErreurDemo::Manifeste)?;
    let classes = ent
        .referentiel_classes("admin", etab, Some(annee.id), chrono::Utc::now().date_naive())
        .await
        .map_err(refus)?;
    let matieres = ent.list_matieres(etab).await.map_err(refus)?;
    let groupes = ent
        .structure_groupes_liste(&acteur, Some(annee.id), None, None, false, Some(annee.date_debut))
        .await
        .map_err(etape("groupes"))?;
    let cours = ent
        .structure_cours_liste(&acteur, Some(annee.id), None, None, false, false)
        .await
        .map_err(etape("cours"))?;

    // Notes regroupées par évaluation du jeu.
    let (n_ev, n_el, n_val, n_st) = (
        nt.colonne("evaluation_id"),
        nt.colonne("eleve_id"),
        nt.colonne("valeur"),
        nt.colonne("statut"),
    );
    let mut notes: std::collections::HashMap<&str, Vec<(&str, String)>> = std::collections::HashMap::new();
    for i in 0..n_ev.len() {
        let texte = if n_st[i] == "absent" { "abs".to_string() } else { n_val[i].replace('.', ",") };
        notes.entry(n_ev[i]).or_default().push((n_el[i], texte));
    }
    let (e_id, e_num) = (el.colonne("id"), el.colonne("numero_interne"));
    let mut eleves: std::collections::HashMap<String, Uuid> = std::collections::HashMap::new();
    let mut profs: std::collections::HashMap<String, (Uuid, String)> = std::collections::HashMap::new();

    let (c_id, c_cible, c_mat, c_ens, c_date, c_titre, c_coef, c_bar, c_type) = (
        ev.colonne("id"),
        ev.colonne("cible"),
        ev.colonne("matiere"),
        ev.colonne("enseignant_id"),
        ev.colonne("date"),
        ev.colonne("titre"),
        ev.colonne("coefficient"),
        ev.colonne("bareme"),
        ev.colonne("type_cible"),
    );
    let maintenant = chrono::Utc::now();
    let jour = maintenant.date_naive();
    let (mut n_evals, mut n_notes) = (0, 0);
    let mut existantes: std::collections::HashMap<(Uuid, Uuid), Vec<(String, NaiveDate)>> =
        std::collections::HashMap::new();
    for i in 0..c_id.len() {
        let cours_id = if c_type[i] == "groupe" {
            let g = groupes.iter().find(|g| g.code == c_cible[i]).ok_or(ErreurDemo::Manifeste)?;
            cours.iter().find(|c| c.groupe_id == Some(g.id)).ok_or(ErreurDemo::Manifeste)?.id
        } else {
            let cl = classes.iter().find(|c| c.code == c_cible[i]).ok_or(ErreurDemo::Manifeste)?;
            let m = matieres.iter().find(|m| m.code == c_mat[i]).ok_or(ErreurDemo::Manifeste)?;
            cours
                .iter()
                .find(|c| c.classe_id == Some(cl.id) && c.matiere_id == Some(m.id))
                .ok_or(ErreurDemo::Manifeste)?
                .id
        };
        let (prof, role) = match profs.get(c_ens[i]) {
            Some(p) => p.clone(),
            None => {
                let j = cs.iter().position(|s| *s == c_ens[i]).ok_or(ErreurDemo::Manifeste)?;
                let s = ent.login(cm[j], cw[j], etab).await.map_err(etape("connexion du professeur"))?;
                profs.insert(c_ens[i].to_string(), (s.user_id, s.role.clone()));
                (s.user_id, s.role)
            }
        };
        let milli = |v: &str| -> Result<i64, ErreurDemo> {
            v.replace(',', ".").parse::<f64>().map(|x| (x * 1000.0).round() as i64).map_err(refus)
        };
        let body = CreerEvaluationV3Body {
            cours_id,
            titre: c_titre[i].into(),
            date_eval: NaiveDate::parse_from_str(c_date[i], "%Y-%m-%d").map_err(refus)?,
            bareme_m: milli(c_bar[i])?,
            coef_m: milli(c_coef[i])?,
            comptage: None,
            hors_bareme_autorise: false,
            sous_matiere_id: None,
            restreinte_a: vec![],
            publication: None,
            publication_prevue_le: None,
            annoncee: false,
        };
        // Garde de rejeu : une évaluation de même titre et même date existe déjà dans ce cours et cette période.
        let periodes = ent
            .eva_v3_periodes_for_actor(etab, prof, &role, cours_id, jour)
            .await
            .map_err(etape("périodes du cours"))?;
        if let Some(p) = periodes.iter().find(|p| p.date_debut <= body.date_eval && body.date_eval <= p.date_fin) {
            let cle = (cours_id, p.id);
            if let std::collections::hash_map::Entry::Vacant(vide) = existantes.entry(cle) {
                let g = ent
                    .eva_v3_grille_for_actor(etab, prof, &role, cours_id, p.id, jour, maintenant)
                    .await
                    .map_err(etape("évaluations existantes"))?;
                vide.insert(g.evaluations.into_iter().map(|e| (e.titre, e.date_eval)).collect());
            }
            if existantes[&cle].iter().any(|(t, d)| *t == body.titre && *d == body.date_eval) {
                continue;
            }
        }
        let e = ent
            .eva_v3_creer_evaluation_for_actor(etab, prof, &role, jour, maintenant, &body)
            .await
            .map_err(etape("évaluation"))?;
        n_evals += 1;
        let Some(lignes) = notes.get(c_id[i]) else { continue };
        let mut cellules = Vec::new();
        for (eleve_jeu, texte) in lignes {
            let badge = e_id.iter().position(|x| x == eleve_jeu).map(|k| e_num[k]).ok_or(ErreurDemo::Manifeste)?;
            let eleve = match eleves.get(badge) {
                Some(u) => *u,
                None => {
                    let r = ent
                        .search_eleves(etab, badge, 5, domain_eleve::NiveauIdentite::Complet)
                        .await
                        .map_err(etape("recherche d'élève"))?;
                    let x = r
                        .iter()
                        .find(|x| x.numero_badge.as_deref() == Some(badge))
                        .ok_or(ErreurDemo::Manifeste)?
                        .id;
                    eleves.insert(badge.to_string(), x);
                    x
                }
            };
            cellules.push(CelluleSaisieDto {
                evaluation_id: e.id,
                eleve_id: eleve,
                texte: texte.clone(),
                version_attendue: None,
                motif: None,
            });
        }
        let r = ent
            .eva_v3_saisir_lot_for_actor(
                etab,
                prof,
                &role,
                jour,
                &SaisieLotBody { cours_id, cellules, origine: None },
            )
            .await
            .map_err(etape("saisie des notes"))?;
        n_notes += r.cellules.iter().filter(|c| c.issue == "ecrit").count();
    }
    Ok((n_evals, n_notes))
}
