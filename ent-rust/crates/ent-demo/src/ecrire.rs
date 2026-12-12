//! Écriture en base du jeu de démonstration, **par les services métier** d'`ent-db` (jamais de SQL brut) : journal,
//! historique et contrôles de droits sont ceux de l'application. Un palier par groupe de fichiers, dans l'ordre de
//! `MAPPING_TABLES.md`. Ce palier : établissement, compte administrateur, année scolaire, matières, classes.
//!
//! Le chargement vise **une base vide** : un établissement de démonstration déjà présent arrête le chargeur (aucune
//! écriture partielle sur un établissement existant). La garde « base locale ou labo » reste à la charge de l'appelant.

use std::collections::BTreeMap;

use chrono::{Datelike, NaiveDate};
use ent_db::structure_calendrier::EvenementSaisie;
use ent_db::structure_lieux::SalleSaisie;
use ent_db::structure_offre::MatiereSaisie;
use ent_db::structure_periodes::{CibleSaisie, PeriodeS7Saisie, PeriodisationSaisie};
use ent_db::{Acteur, InvitationEmise, PgEnt, ResultatCreationAgent};
use ent_types::personnels::{
    AccepterInvitationBody, CreerAgentBody, EngagementBody, InviterAgentBody, PersonneAgentBody,
};
use uuid::Uuid;

use crate::{ErreurDemo, Jeu};

/// Identifiant court (slug) de l'établissement de démonstration.
pub const SLUG_DEMO: &str = "demo-sainte-aurore";

/// Ce que le palier a écrit, et les identifiants créés (clé du CSV → identifiant en base) pour les paliers suivants.
#[derive(Debug, Default)]
pub struct RapportStructure {
    pub etablissement_id: Uuid,
    pub admin_id: Uuid,
    pub annee_id: Uuid,
    pub matieres: BTreeMap<String, Uuid>,
    pub classes: BTreeMap<String, Uuid>,
}

fn echec(etape: &str, e: impl std::fmt::Display) -> ErreurDemo {
    ErreurDemo::Ecriture(format!("{etape} : {e}"))
}

fn date(texte: &str, ou: &str) -> Result<NaiveDate, ErreurDemo> {
    NaiveDate::parse_from_str(texte, "%Y-%m-%d").map_err(|_| echec(ou, "date illisible"))
}

/// Une ligne du fichier, par nom de colonne.
fn champ<'a>(t: &'a crate::Table, ligne: &'a [String], col: &str) -> Result<&'a str, ErreurDemo> {
    t.colonnes
        .iter()
        .position(|c| c == col)
        .map(|i| ligne[i].as_str())
        .ok_or_else(|| echec("colonne", format!("« {col} » absente")))
}

fn table<'a>(jeu: &'a Jeu, nom: &str) -> Result<&'a crate::Table, ErreurDemo> {
    jeu.tables
        .get(nom)
        .ok_or_else(|| ErreurDemo::Lecture(nom.to_string()))
}

/// Libellé de l'année et ses bornes : le 1er jour ouvré du calendrier jusqu'à son dernier jour.
fn annee_du_jeu(jeu: &Jeu) -> Result<(String, NaiveDate, NaiveDate), ErreurDemo> {
    let t = table(jeu, "02_annees_periodes")?;
    let libelle = t
        .lignes
        .first()
        .map(|l| champ(t, l, "annee").map(str::to_string))
        .transpose()?
        .ok_or_else(|| echec("année", "aucune ligne"))?;
    let cal = table(jeu, "02b_calendrier")?;
    let jours: Vec<NaiveDate> = cal
        .lignes
        .iter()
        .map(|l| champ(cal, l, "jour").and_then(|j| date(j, "calendrier")))
        .collect::<Result<_, _>>()?;
    let debut = jours
        .iter()
        .min()
        .copied()
        .ok_or_else(|| echec("calendrier", "vide"))?;
    let fin = jours
        .iter()
        .max()
        .copied()
        .ok_or_else(|| echec("calendrier", "vide"))?;
    Ok((libelle, debut, fin))
}

/// Écrit l'établissement, son administrateur, l'année scolaire (en préparation), les matières et les classes.
pub async fn charger_structure(ent: &PgEnt, jeu: &Jeu) -> Result<RapportStructure, ErreurDemo> {
    // 1. Établissement : le nom vient du fichier, l'identifiant est celui de la plateforme.
    let et = table(jeu, "01_etablissement")?;
    let ligne = et
        .lignes
        .first()
        .ok_or_else(|| echec("établissement", "aucune ligne"))?;
    let nom = champ(et, ligne, "nom")?;
    let etab = ent
        .creer_etablissement_plateforme(SLUG_DEMO, nom)
        .await
        .map_err(|e| match e {
            ent_db::EntDbError::Domain(_) => ErreurDemo::DejaCharge,
            e => echec("établissement", e),
        })?;

    // 2. Administrateur : le seul compte nécessaire pour poser la structure (les autres : palier « personnes »).
    let comptes = table(jeu, "14_comptes")?;
    let admin = comptes
        .lignes
        .iter()
        .find(|l| champ(comptes, l, "profil").is_ok_and(|p| p == "admin"))
        .ok_or_else(|| echec("compte administrateur", "absent du fichier 14_comptes"))?;
    let courriel = champ(comptes, admin, "courriel")?;
    let mot_de_passe = champ(comptes, admin, "mot_de_passe_demo")?;
    let u = ent
        .register_user(
            courriel,
            mot_de_passe,
            Some("Administrateur de démonstration"),
            etab.id,
            "admin",
        )
        .await
        .map_err(|e| echec("compte administrateur", e))?;
    let acteur = Acteur {
        etablissement_id: etab.id,
        user_id: u.id,
        role: "admin",
    };

    // 3. Année scolaire (en préparation : son ouverture exige périodes et classes, palier suivant).
    let (libelle, debut, fin) = annee_du_jeu(jeu)?;
    let annee = ent
        .ref_creer_annee(&acteur, &libelle, debut, fin)
        .await
        .map_err(|e| echec("année scolaire", e))?;

    let mut r = RapportStructure {
        etablissement_id: etab.id,
        admin_id: u.id,
        annee_id: annee.id,
        ..Default::default()
    };

    // 4. Matières.
    let mt = table(jeu, "05_matieres")?;
    for l in &mt.lignes {
        let code = champ(mt, l, "code")?;
        let m = ent
            .structure_matiere_creer(
                &acteur,
                MatiereSaisie {
                    code: code.to_string(),
                    libelle: champ(mt, l, "libelle")?.to_string(),
                    libelle_court: None,
                    couleur: None,
                    famille: None,
                    parent_id: None,
                    code_national: None,
                },
            )
            .await
            .map_err(|e| echec(&format!("matière {code}"), e))?;
        r.matieres.insert(code.to_string(), m.id);
    }

    // 5. Classes de l'année.
    let ct = table(jeu, "03_classes")?;
    for l in &ct.lignes {
        let code = champ(ct, l, "code")?;
        let niveau = champ(ct, l, "niveau")?;
        let c = ent
            .referentiel_creer_classe("admin", etab.id, Some(annee.id), code, None, Some(niveau))
            .await
            .map_err(|e| echec(&format!("classe {code}"), e))?;
        r.classes.insert(code.to_string(), c.id);
    }
    Ok(r)
}

/// Une période du fichier 02, contiguë à la suivante (le serveur exige une périodisation d'évaluation sans trou :
/// chaque période court jusqu'à la veille de la suivante, la première commence au début d'année, la dernière finit avec elle).
pub fn periodes_contigues(
    jeu: &Jeu,
    debut: NaiveDate,
    fin: NaiveDate,
) -> Result<Vec<PeriodeS7Saisie>, ErreurDemo> {
    let t = table(jeu, "02_annees_periodes")?;
    let mut v: Vec<(String, String, NaiveDate, Option<NaiveDate>)> = Vec::new();
    for l in &t.lignes {
        let conseil = champ(t, l, "conseil_de_classe_le")?;
        v.push((
            champ(t, l, "code")?.to_string(),
            champ(t, l, "libelle")?.to_string(),
            date(champ(t, l, "debut")?, "période")?,
            (!conseil.is_empty())
                .then(|| date(conseil, "conseil de classe"))
                .transpose()?,
        ));
    }
    v.sort_by_key(|p| p.2);
    let mut sortie = Vec::with_capacity(v.len());
    for (i, (code, libelle, d, conseil)) in v.iter().enumerate() {
        let d_ok = if i == 0 { debut } else { *d };
        let f = v
            .get(i + 1)
            .map_or(fin, |s| s.2 - chrono::Duration::days(1));
        sortie.push(PeriodeS7Saisie {
            code: code.clone(),
            libelle: libelle.clone(),
            kind: "trimestre".into(),
            date_debut: d_ok,
            date_fin: f,
            date_arret_notes: None,
            date_conseil: conseil.filter(|c| *c >= d_ok && *c <= fin),
        });
    }
    Ok(sortie)
}

/// Les vacances du calendrier (fichier 02b) : suites d'au moins cinq jours de semaine non ouvrés, week-ends compris
/// entre deux jours de la suite. Les fériés isolés sont calculés par le serveur : ils ne sont pas redéclarés ici.
pub fn vacances_du_calendrier(jeu: &Jeu) -> Result<Vec<(NaiveDate, NaiveDate)>, ErreurDemo> {
    let cal = table(jeu, "02b_calendrier")?;
    let mut fermes: Vec<NaiveDate> = Vec::new();
    for l in &cal.lignes {
        if champ(cal, l, "ouvre")? == "0" {
            let j = date(champ(cal, l, "jour")?, "calendrier")?;
            if j.weekday().number_from_monday() <= 5 {
                fermes.push(j);
            }
        }
    }
    fermes.sort();
    let mut suites: Vec<(NaiveDate, NaiveDate, usize)> = Vec::new();
    for j in fermes {
        match suites.last_mut() {
            // Même suite si seuls des jours de week-end séparent les deux jours de semaine.
            Some((_, fin, n))
                if (1..=3).contains(&(j - *fin).num_days())
                    && (1..(j - *fin).num_days()).all(|i| {
                        (*fin + chrono::Duration::days(i))
                            .weekday()
                            .number_from_monday()
                            > 5
                    }) =>
            {
                *fin = j;
                *n += 1;
            }
            _ => suites.push((j, j, 1)),
        }
    }
    Ok(suites
        .into_iter()
        .filter(|(_, _, n)| *n >= 5)
        .map(|(d, f, _)| (d, f))
        .collect())
}

/// Périodes d'évaluation (trimestres), vacances, puis ouverture de l'année : la classe de chaque élève en dépend.
pub async fn charger_periodes_et_calendrier(
    ent: &PgEnt,
    jeu: &Jeu,
    r: &RapportStructure,
) -> Result<(), ErreurDemo> {
    let acteur = Acteur {
        etablissement_id: r.etablissement_id,
        user_id: r.admin_id,
        role: "admin",
    };
    let (_, debut, fin) = annee_du_jeu(jeu)?;
    ent.structure_periodisation_creer(
        &acteur,
        r.annee_id,
        PeriodisationSaisie {
            code: "TRIMESTRES".into(),
            libelle: "Trimestres".into(),
            usage: "evaluation".into(),
            modele: None,
            periodes: Some(periodes_contigues(jeu, debut, fin)?),
            cibles: vec![CibleSaisie {
                niveau_id: None,
                mef_id: None,
                classe_id: None,
                defaut: true,
            }],
        },
    )
    .await
    .map_err(|e| echec("périodes", e))?;
    for (du, au) in vacances_du_calendrier(jeu)? {
        ent.structure_calendrier_evenement_creer(
            &acteur,
            EvenementSaisie {
                annee_id: r.annee_id,
                type_evenement: "vacances".into(),
                libelle: "Vacances scolaires".into(),
                du,
                au,
                du_demi: None,
                au_demi: None,
                effet: None,
                cibles: Vec::new(),
                publie_familles: false,
                publie_personnels: false,
                motif: None,
                jour_reference: None,
            },
        )
        .await
        .map_err(|e| echec(&format!("vacances du {du}"), e))?;
    }
    ent.ref_ouvrir_annee(&acteur, r.annee_id)
        .await
        .map_err(|e| echec("ouverture de l'année", e))?;
    Ok(())
}

/// Type de salle du jeu → type reconnu par le référentiel des lieux.
pub fn type_de_salle(type_jeu: &str) -> &'static str {
    match type_jeu {
        "labo" => "laboratoire",
        "info" => "informatique",
        "sport" => "gymnase",
        "techno" => "atelier",
        "musique" => "musique",
        "arts" => "arts",
        _ => "banalisee",
    }
}

/// Site principal (adresse du fichier 01 ; l'UAI du jeu est volontairement invalide, il n'est pas écrit) puis salles.
pub async fn charger_salles(
    ent: &PgEnt,
    jeu: &Jeu,
    r: &RapportStructure,
) -> Result<BTreeMap<String, Uuid>, ErreurDemo> {
    let acteur = Acteur {
        etablissement_id: r.etablissement_id,
        user_id: r.admin_id,
        role: "admin",
    };
    let et = table(jeu, "01_etablissement")?;
    let ligne = et
        .lignes
        .first()
        .ok_or_else(|| echec("établissement", "aucune ligne"))?;
    let adresse = format!(
        "{}, {} {}",
        champ(et, ligne, "adresse")?,
        champ(et, ligne, "code_postal")?,
        champ(et, ligne, "commune")?
    );
    let site = ent
        .ref_creer_site(&acteur, "PRINCIPAL", "Site principal", Some(&adresse), None)
        .await
        .map_err(|e| echec("site", e))?;
    let st = table(jeu, "04_salles")?;
    let mut salles = BTreeMap::new();
    for l in &st.lignes {
        let code = champ(st, l, "code")?;
        let s = ent
            .structure_salle_creer(
                &acteur,
                SalleSaisie {
                    code: code.to_string(),
                    libelle: champ(st, l, "libelle")?.to_string(),
                    site_id: site.id,
                    batiment_id: None,
                    lieu_id: None,
                    etage: None,
                    type_salle: type_de_salle(champ(st, l, "type")?).to_string(),
                    capacite: None,
                    equipements: Vec::new(),
                    accessible_pmr: None,
                    reservable: None,
                },
            )
            .await
            .map_err(|e| echec(&format!("salle {code}"), e))?;
        salles.insert(code.to_string(), s.id);
    }
    Ok(salles)
}

/// Fonction du catalogue (`ent_fonction`) correspondant au libellé du fichier 07.
pub fn fonction_de(libelle: &str) -> &'static str {
    let l = libelle.to_lowercase();
    let a = |s: &str| l.contains(s);
    if a("protection des données") || a("apprenti") {
        "a_preciser"
    } else if a("adjoint") {
        "adjoint"
    } else if a("chef") && a("cuisine") {
        "chef_cuisine"
    } else if a("cheffe d'établissement") || a("chef d'établissement") {
        "chef_etablissement"
    } else if a("cuisine") {
        "agent_restauration"
    } else if a("cpe") {
        "cpe"
    } else if a("secrétaire de direction") {
        "secretaire_direction"
    } else if a("secrétaire") {
        "secretaire_scolarite"
    } else if a("comptable") {
        "comptable"
    } else if a("gestionnaire") {
        "gestionnaire"
    } else if a("infirmi") {
        "infirmier"
    } else if a("psycholog") {
        "psychologue"
    } else if a("professeur") {
        "enseignant"
    } else if a("documentaliste") {
        "documentaliste"
    } else if a("surveillant") {
        "surveillant"
    } else if a("assistant") && a("éducation") || a("assistante d'éducation") {
        "aed"
    } else if a("aesh") {
        "aesh"
    } else if a("animateur") {
        "animateur"
    } else if a("entretien") {
        "agent_entretien"
    } else if a("accueil") {
        "agent_accueil"
    } else {
        "a_preciser"
    }
}

/// Nature d'engagement reconnue par le serveur (le jeu dit « enseignant_contractuel » : maître contractuel, privé sous contrat).
pub fn nature_de(nature_jeu: &str) -> &str {
    match nature_jeu {
        "enseignant_contractuel" => "maitre_contractuel",
        autre => autre,
    }
}

/// Profil de base d'un accès : « agent » (entretien, cuisine) n'a pas de droit propre.
pub fn profil_acces(profil_jeu: &str) -> &str {
    match profil_jeu {
        "agent" => "personnel",
        autre => autre,
    }
}

/// Agents, engagements et accès du personnel (fichiers 07 et 14), par les services du socle 6 : création de l'agent,
/// engagement à la rentrée, invitation par QR code puis acceptation avec le mot de passe de démonstration (le compte et le
/// lien agent ↔ compte sont posés par le service, comme pour une vraie arrivée). Le compte administrateur existe déjà.
pub async fn charger_personnels(
    ent: &PgEnt,
    jeu: &Jeu,
    r: &RapportStructure,
) -> Result<BTreeMap<String, Uuid>, ErreurDemo> {
    let (_, debut, _) = annee_du_jeu(jeu)?;
    let pt = table(jeu, "07_personnels")?;
    let ct = table(jeu, "14_comptes")?;
    let mut comptes: BTreeMap<&str, (&str, &str)> = BTreeMap::new();
    for l in &ct.lignes {
        if champ(ct, l, "type_sujet")? == "personnel" {
            comptes.insert(
                champ(ct, l, "sujet_id")?,
                (
                    champ(ct, l, "courriel")?,
                    champ(ct, l, "mot_de_passe_demo")?,
                ),
            );
        }
    }
    let mut agents = BTreeMap::new();
    for l in &pt.lignes {
        let id = champ(pt, l, "id")?;
        let profil = champ(pt, l, "profil")?;
        let nom = champ(pt, l, "nom")?;
        let prenom = champ(pt, l, "prenom")?;
        let qui = format!("{prenom} {nom}");
        if profil == "admin" {
            continue; // compte déjà créé avec l'établissement
        }
        let &(courriel, mot_de_passe) = comptes
            .get(id)
            .ok_or_else(|| echec(&qui, "aucun compte dans 14_comptes"))?;
        let fonction = fonction_de(champ(pt, l, "fonction")?);
        let cree = ent
            .creer_agent_for_actor(
                r.etablissement_id,
                r.admin_id,
                "admin",
                &CreerAgentBody {
                    personne: Some(PersonneAgentBody {
                        nom: nom.to_string(),
                        prenom: Some(prenom.to_string()),
                        civilite: Some(
                            if champ(pt, l, "sexe")? == "F" {
                                "mme"
                            } else {
                                "m"
                            }
                            .to_string(),
                        ),
                        email: Some(courriel.to_string()),
                        telephone: None,
                        adresse: None,
                    }),
                    confirmer_nouvelle: true,
                    fonction_code: Some(fonction.to_string()),
                    ..Default::default()
                },
            )
            .await
            .map_err(|e| echec(&qui, e))?;
        let ResultatCreationAgent::Cree(agent) = cree else {
            return Err(echec(&qui, "création à confirmer"));
        };
        let quotite: f64 = champ(pt, l, "quotite_pct")?.parse().unwrap_or(100.0);
        ent.ajouter_engagement_for_actor(
            r.etablissement_id,
            r.admin_id,
            "admin",
            agent.agent_id,
            &EngagementBody {
                du: Some(debut),
                au: None,
                nature: nature_de(champ(pt, l, "nature_engagement")?).to_string(),
                employeur_type: champ(pt, l, "employeur")?.to_string(),
                employeur_organisme_id: None,
                quotite_pct: Some(quotite),
                jours_travailles: None,
                heures_dues_hebdo: None,
                motif_arrivee: Some("rentree".into()),
                referent_agent_id: None,
                remplace_agent_id: None,
            },
        )
        .await
        .map_err(|e| echec(&format!("engagement de {qui}"), e))?;
        if profil_acces(profil) == "personnel" {
            // Le profil minimal n'est pas invitable (contrainte de l'invitation) : l'agent existe, sans accès.
            agents.insert(id.to_string(), agent.agent_id);
            continue;
        }
        let invitation = ent
            .inviter_agent_for_actor(
                r.etablissement_id,
                r.admin_id,
                "admin",
                agent.agent_id,
                &InviterAgentBody {
                    canal: "qr".into(),
                    profil: profil_acces(profil).to_string(),
                    email: Some(courriel.to_string()),
                },
                "https://demo.scolia.invalid",
            )
            .await
            .map_err(|e| echec(&format!("invitation de {qui}"), e))?;
        let InvitationEmise::Qr(qr) = invitation else {
            return Err(echec(&qui, "invitation QR attendue"));
        };
        let jeton = qr
            .lien
            .rsplit(['=', '/'])
            .next()
            .unwrap_or_default()
            .to_string();
        ent.accepter_invitation_personnel(
            &AccepterInvitationBody {
                token: jeton,
                mot_de_passe: Some(mot_de_passe.to_string()),
                email: Some(courriel.to_string()),
                nom_affiche: Some(qui.clone()),
                confirmer_rattachement: false,
            },
            None,
        )
        .await
        .map_err(|e| echec(&format!("accès de {qui}"), format!("{e:?}")))?;
        agents.insert(id.to_string(), agent.agent_id);
    }
    Ok(agents)
}
