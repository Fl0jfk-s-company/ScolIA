//! Palier « vie scolaire » : incidents de discipline, punitions, procédures disciplinaires (fichiers 21 et 22), passages
//! à l'infirmerie et PAI (fichiers 23 et 24), par les services métier des socles 13 (discipline) et 34 (santé).
//!
//! Rejouable : un incident déjà chargé (même élève, même instant, même gravité) n'est pas redéclaré ; un passage déjà
//! consigné (même élève, même jour, même motif déclaré) ne l'est pas deux fois ; le PAI et les contraintes se mettent à
//! jour sur place. Les refus d'un service sont rapportés, jamais forcés.
//!
//! Ce que les services interdisent de reproduire tel quel (et que ce chargeur ne contourne pas) :
//! * une **sanction de l'échelle** ne se décide qu'après notification et délai de défense : les deux sanctions de
//!   l'échelle du jeu (avertissement, exclusion temporaire) arrivent donc en procédure engagée, information préalable
//!   émise, et le **conseil de discipline** est saisi puis planifié (jamais tenu : rien n'est décidé sans la direction) ;
//! * une **exclusion de cours** ne se donne que depuis l'appel : elle est portée par l'incident (mesure immédiate) et un
//!   entretien, sans punition fictive ;
//! * la date de création d'une punition, d'une procédure ou d'un passage est celle du chargement (seuls l'instant du
//!   fait et le jour du passage viennent du jeu).

use std::collections::{BTreeMap, HashMap};

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, TimeZone, Utc, Weekday};
use domain_eleve::UpsertPai;
use ent_db::PgEnt;
use ent_db::discipline_d1::{DeclarerIncidentD1, PersonneDeclaree};
use ent_db::discipline_d2::DonnerPunitions;
use ent_db::discipline_d3::EngagerProcedure;
use ent_db::discipline_d5::{AjouterMembre, Convoquer, PlanifierSeance, SiegeEntree};
use ent_db::sante_acc::{Audience, ExtrasPai, NouveauPassage, PublierContrainte};
use ent_discipline::{
    FormationConseil, Gravite, InstanceSeance, LieuType, ModeRemise, NaturePieceProcedure,
    NaturePunition, NatureSuite, Origine, Precision, QualiteMembre, RoleImplique,
};
use uuid::Uuid;

use crate::{ErreurDemo, Jeu, Table};

fn etape<E: std::fmt::Display>(nom: &'static str) -> impl FnOnce(E) -> ErreurDemo {
    move |e| ErreurDemo::Ecriture(format!("{nom} : {e}"))
}

fn table<'a>(jeu: &'a Jeu, nom: &str) -> Result<&'a Table, ErreurDemo> {
    jeu.tables.get(nom).ok_or(ErreurDemo::Lecture(nom.into()))
}

/// Colonnes d'un fichier sous forme de lignes `nom de colonne → valeur`.
fn lignes(t: &Table) -> Vec<BTreeMap<&str, &str>> {
    t.lignes
        .iter()
        .map(|l| {
            t.colonnes
                .iter()
                .map(String::as_str)
                .zip(l.iter().map(String::as_str))
                .collect()
        })
        .collect()
}

/// Session d'un membre du personnel (compte du fichier 14), pour que « signalé par » soit la vraie personne.
/// `None` si le compte n'ouvre pas de session sans seconde étape : l'administrateur de la démo prend le relais.
async fn session_personnel(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    personnel_id: &str,
    cache: &mut HashMap<String, Option<(Uuid, String)>>,
) -> Option<(Uuid, String)> {
    if let Some(s) = cache.get(personnel_id) {
        return s.clone();
    }
    let comptes = jeu.tables.get("14_comptes")?;
    let (cs, cm, cw) = (
        comptes.colonne("sujet_id"),
        comptes.colonne("courriel"),
        comptes.colonne("mot_de_passe_demo"),
    );
    let s = match cs.iter().position(|s| *s == personnel_id) {
        Some(j) => ent
            .login(cm[j], cw[j], etab)
            .await
            .ok()
            .map(|s| (s.user_id, s.role)),
        None => None,
    };
    cache.insert(personnel_id.to_string(), s.clone());
    s
}

/// Identifiant du jeu → identifiant réel de l'élève (les services ne conservent pas les identifiants du jeu : on retrouve
/// l'élève par son numéro interne, devenu numéro de badge).
async fn eleves_reels(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
) -> Result<HashMap<String, Uuid>, ErreurDemo> {
    let t = table(jeu, "11_eleves")?;
    let mut m = HashMap::new();
    for (id, badge) in t.colonne("id").into_iter().zip(t.colonne("numero_interne")) {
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
        m.insert(id.to_string(), e.id);
    }
    Ok(m)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct RapportDiscipline {
    pub incidents: usize,
    pub deja_la: usize,
    pub punitions: usize,
    pub procedures: usize,
    pub conseil_planifie: bool,
    /// Sièges du conseil pourvus et convoqués.
    pub sieges: usize,
    pub refus: Vec<String>,
}

/// Instant du fait : 8 h (UTC) du jour du jeu, décalé d'une minute par fait du même élève ce jour-là (identifie le fait au rejeu).
fn instant_du_fait(jour: NaiveDate, rang: i64) -> DateTime<Utc> {
    Utc.from_utc_datetime(&jour.and_hms_opt(8, 0, 0).unwrap_or_default()) + Duration::minutes(rang)
}

fn lieu_du_fait(faits: &str) -> LieuType {
    let f = faits.to_lowercase();
    if f.contains("cour") {
        LieuType::Cour
    } else if f.contains("en ligne") {
        LieuType::EnLigne
    } else {
        LieuType::Salle
    }
}

/// Prochain jour ouvré à au moins `jours` jours d'aujourd'hui (séance du conseil : délai de convocation du code).
fn jour_de_seance(aujourdhui: NaiveDate, jours: i64) -> NaiveDate {
    let mut j = aujourdhui + Duration::days(jours);
    while matches!(j.weekday(), Weekday::Sat | Weekday::Sun) {
        j += Duration::days(1);
    }
    j
}

/// Charge les incidents (fichier 21) et ce qui en découle (fichier 22). Retourne le rapport.
pub async fn charger_discipline(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<RapportDiscipline, ErreurDemo> {
    let incidents = lignes(table(jeu, "21_incidents_discipline")?);
    let sanctions: HashMap<&str, BTreeMap<&str, &str>> = lignes(table(jeu, "22_sanctions")?)
        .into_iter()
        .filter_map(|s| s.get("incident_id").copied().map(|i| (i, s)))
        .collect();
    let types: HashMap<String, Uuid> = ent
        .discipline_types_punition_for_actor(etab, admin, "admin")
        .await
        .map_err(etape("types de punition"))?
        .into_iter()
        .map(|t| (t.nature, t.id))
        .collect();
    let reels = eleves_reels(ent, jeu, etab).await?;
    let mut r = RapportDiscipline::default();
    let mut sessions = HashMap::new();
    // Un fait par minute pour un même élève et un même jour.
    let mut rang_du_jour: HashMap<(String, String), i64> = HashMap::new();
    let mut conseil: Vec<Uuid> = Vec::new();
    // Saisir et planifier le conseil est réservé au profil direction (R511-14) : la cheffe d'établissement du jeu.
    let pers = table(jeu, "07_personnels")?;
    let (pid, pfon) = (pers.colonne("id"), pers.colonne("fonction"));
    let direction = match pfon
        .iter()
        .position(|f| f.contains("Cheffe d'établissement"))
    {
        Some(i) => session_personnel(ent, jeu, etab, pid[i], &mut sessions).await,
        None => None,
    };

    let mut ordre: Vec<&BTreeMap<&str, &str>> = incidents.iter().collect();
    ordre.sort_by_key(|i| (i["date"], i["id"]));
    for inc in ordre {
        let (id_jeu, eleve_s, date_s, faits) =
            (inc["id"], inc["eleve_id"], inc["date"], inc["faits"]);
        let eleve = *reels.get(eleve_s).ok_or(ErreurDemo::Manifeste)?;
        let jour =
            NaiveDate::parse_from_str(date_s, "%Y-%m-%d").map_err(etape("date de l'incident"))?;
        let rang = {
            let n = rang_du_jour
                .entry((eleve_s.into(), date_s.into()))
                .or_insert(0);
            *n += 1;
            *n - 1
        };
        let survenu_le = instant_du_fait(jour, rang);
        let gravite = match inc["gravite"] {
            "3" => Gravite::Immediate,
            "2" => Gravite::Importante,
            _ => Gravite::Ordinaire,
        };
        // Rejeu : le fait est déjà au dossier de l'élève.
        let existants = ent
            .discipline_incidents_eleve_for_actor(etab, admin, "admin", eleve)
            .await
            .map_err(etape("incidents de l'élève"))?;
        if existants
            .iter()
            .any(|e| e.survenu_le == survenu_le && e.gravite == gravite.code())
        {
            r.deja_la += 1;
            continue;
        }
        let sanction = sanctions.get(id_jeu);
        let type_sanction = sanction.and_then(|s| s.get("type").copied()).unwrap_or("");
        let executee = sanction.and_then(|s| s.get("statut").copied()) == Some("executee");

        let mesures = (type_sanction == "exclusion_de_cours").then(|| {
            "Élève exclu du cours avec un travail à faire, accompagné à la vie scolaire."
                .to_string()
        });
        let cmd = DeclarerIncidentD1 {
            etablissement_id: etab,
            survenu_le,
            precision: Precision::Heure,
            lieu_type: lieu_du_fait(faits),
            lieu_texte: None,
            seance_ref: None,
            faits_internes: format!("{faits}."),
            mesures_immediates: mesures,
            gravite,
            categories: vec![],
            personnes: vec![PersonneDeclaree {
                eleve_id: Some(eleve),
                personne_id: None,
                externe: None,
                role: RoleImplique::AuteurPresume,
                anonymat_motif: None,
            }],
            origine: Origine::Ecran,
        };
        // Le signalant déclare s'il le peut (« signalé par » fidèle) ; sinon l'administrateur de la démo.
        let signalant = session_personnel(ent, jeu, etab, inc["signale_par"], &mut sessions).await;
        let declare = match &signalant {
            Some((u, role)) => ent
                .discipline_declarer_incident_for_actor(*u, role, cmd.clone())
                .await
                .ok(),
            None => None,
        };
        let declare = match declare {
            Some(d) => d,
            None => ent
                .discipline_declarer_incident_for_actor(admin, "admin", cmd)
                .await
                .map_err(etape("déclaration d'incident"))?,
        };
        r.incidents += 1;
        let detail = ent
            .discipline_incident_for_actor(etab, admin, "admin", declare.id)
            .await
            .map_err(etape("lecture de l'incident"))?;
        let Some(implique) = detail
            .impliques
            .iter()
            .find(|i| i.eleve_id == Some(eleve))
            .map(|i| i.id)
        else {
            r.refus
                .push(format!("{id_jeu} : élève absent de l'incident"));
            continue;
        };

        match type_sanction {
            // Punitions du catalogue : donnée, rattachée à l'incident, suite décidée, faite si le jeu la dit exécutée.
            "retenue" | "travail_supplementaire" | "observation_carnet" => {
                let nature = match type_sanction {
                    "retenue" => NaturePunition::Retenue,
                    "travail_supplementaire" => NaturePunition::DevoirSupplementaire,
                    _ => NaturePunition::InscriptionCarnet,
                };
                let Some(type_id) = types.get(nature.code()).copied() else {
                    r.refus.push(format!(
                        "{id_jeu} : pas de type de punition « {} »",
                        nature.code()
                    ));
                    continue;
                };
                let travail = (nature == NaturePunition::DevoirSupplementaire).then(|| {
                    "Reprendre et rendre le travail non fait, corrigé, au prochain cours."
                        .to_string()
                });
                let donnees = ent
                    .discipline_donner_punitions_for_actor(
                        admin,
                        "admin",
                        DonnerPunitions {
                            etablissement_id: etab,
                            type_id,
                            eleves: vec![(eleve, format!("{faits}."))],
                            motif_interne: None,
                            travail,
                            echeance: None,
                            duree_minutes: None,
                            incident_id: Some(declare.id),
                            seance_id: None,
                            origine: Origine::Ecran,
                        },
                    )
                    .await;
                match donnees {
                    Ok(p) => {
                        r.punitions += p.len();
                        for pu in &p {
                            ent.discipline_decider_suite_for_actor(
                                etab,
                                admin,
                                "admin",
                                implique,
                                NatureSuite::Punition,
                                None,
                                Some(pu.id),
                            )
                            .await
                            .map_err(etape("suite : punition"))?;
                            if executee {
                                ent.discipline_punition_effectuee_for_actor(
                                    etab, admin, "admin", pu.id,
                                )
                                .await
                                .map_err(etape("punition effectuée"))?;
                            }
                        }
                    }
                    Err(e) => {
                        r.refus.push(format!("{id_jeu} : punition refusée : {e}"));
                        continue;
                    }
                }
                if inc["statut"] == "clos" {
                    if let Err(e) = ent
                        .discipline_clore_incident_for_actor(etab, admin, "admin", declare.id)
                        .await
                    {
                        r.refus.push(format!("{id_jeu} : clôture refusée : {e}"));
                    }
                }
            }
            // Exclusion de cours : portée par l'incident ; entretien avec l'élève comme suite.
            "exclusion_de_cours" => {
                ent.discipline_decider_suite_for_actor(
                    etab,
                    admin,
                    "admin",
                    implique,
                    NatureSuite::Entretien,
                    None,
                    None,
                )
                .await
                .map_err(etape("suite : entretien"))?;
                if inc["statut"] == "clos" {
                    if let Err(e) = ent
                        .discipline_clore_incident_for_actor(etab, admin, "admin", declare.id)
                        .await
                    {
                        r.refus.push(format!("{id_jeu} : clôture refusée : {e}"));
                    }
                }
            }
            // Sanctions de l'échelle : procédure engagée par la direction (information préalable émise), conseil saisi.
            "avertissement_conduite" | "exclusion_temporaire" | "conseil_de_discipline" => {
                let faits_reproches = format!("{faits}, le {}.", jour.format("%d/%m/%Y"));
                let engagee = ent
                    .discipline_engager_procedure_for_actor(
                        admin,
                        "admin",
                        EngagerProcedure {
                            etablissement_id: etab,
                            eleve_id: eleve,
                            incident_ids: vec![declare.id],
                            faits_reproches,
                            demande_id: None,
                            origine: Origine::Ecran,
                        },
                    )
                    .await;
                let proc = match engagee {
                    Ok(p) => {
                        r.procedures += 1;
                        p
                    }
                    Err(e) => {
                        r.refus.push(format!("{id_jeu} : procédure refusée : {e}"));
                        continue;
                    }
                };
                if type_sanction == "conseil_de_discipline" {
                    let Some((dir_user, dir_role)) = direction.as_ref() else {
                        r.refus.push(format!(
                            "{id_jeu} : pas de session direction pour saisir le conseil"
                        ));
                        continue;
                    };
                    match ent
                        .discipline_saisir_conseil_for_actor(etab, *dir_user, dir_role, proc.id)
                        .await
                    {
                        Ok(_) => conseil.push(proc.id),
                        Err(e) => r
                            .refus
                            .push(format!("{id_jeu} : saisine du conseil refusée : {e}")),
                    }
                } else if let Err(e) = ent
                    .discipline_emettre_piece_for_actor(
                        etab,
                        admin,
                        "admin",
                        proc.id,
                        ent_db::discipline_d3::EmettrePiece {
                            nature: NaturePieceProcedure::InformationPrealable,
                            mode: ModeRemise::RemiseMainPropre,
                            modes: vec![],
                            proteges: vec![],
                        },
                    )
                    .await
                {
                    r.refus
                        .push(format!("{id_jeu} : information préalable refusée : {e}"));
                }
            }
            autre => r
                .refus
                .push(format!("{id_jeu} : type de sanction inconnu « {autre} »")),
        }
    }

    // Conseil de discipline : une séance planifiée (délai de convocation respecté), jamais tenue.
    if let (false, Some((dir_user, dir_role))) = (conseil.is_empty(), direction.as_ref()) {
        let aujourdhui = ent
            .aujourdhui_etablissement(etab)
            .await
            .map_err(etape("jour de l'établissement"))?;
        let conseil_procedure = conseil[0];
        let jour = jour_de_seance(aujourdhui, 21);
        let debut = Utc.from_utc_datetime(
            &jour.and_time(NaiveTime::from_hms_opt(14, 0, 0).unwrap_or_default()),
        );
        match ent
            .discipline_planifier_seance_for_actor(
                etab,
                *dir_user,
                dir_role,
                PlanifierSeance {
                    instance: InstanceSeance::Conseil,
                    formation: FormationConseil::Lycee,
                    debut,
                    lieu: "Salle des conseils".into(),
                    delocalisation_motif: None,
                    procedures: conseil.clone(),
                },
            )
            .await
        {
            Ok(seance) => {
                r.conseil_planifie = true;
                let procedure = conseil_procedure;
                match composer_et_convoquer(
                    ent,
                    jeu,
                    etab,
                    (*dir_user, dir_role),
                    seance.id,
                    procedure,
                    &mut sessions,
                )
                .await
                {
                    Ok(n) => r.sieges = n,
                    Err(e) => r.refus.push(format!(
                        "composition ou convocation du conseil refusée : {e}"
                    )),
                }
            }
            Err(e) => r.refus.push(format!("séance du conseil refusée : {e}")),
        }
    }
    Ok(r)
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct RapportSante {
    pub passages: usize,
    pub deja_la: usize,
    pub pai: usize,
    pub contraintes: usize,
    pub refus: Vec<String>,
}

/// Motif du registre (liste fermée) selon ce que dit le jeu : accident pour une blessure, malaise pour un malaise ou
/// une gêne respiratoire, soins sinon. Le motif déclaré par l'élève reste tel quel dans la note.
fn motif_du_passage(motif_declare: &str) -> &'static str {
    let m = motif_declare.to_lowercase();
    if m.contains("blessure") {
        "accident"
    } else if m.contains("malaise") || m.contains("respiratoire") {
        "malaise"
    } else {
        "soins"
    }
}

/// Issue du passage d'après la conduite tenue. Un renvoi au domicile se consigne à la clôture, avec la personne qui
/// récupère l'élève : « sortie anticipée » est donc consignée comme famille appelée.
fn issue_du_passage(conduite: &str) -> &'static str {
    let c = conduite.to_lowercase();
    if c.contains("parents prévenus") || c.contains("sortie anticipée") {
        "famille_appelee"
    } else if c.contains("repos") && !c.contains("retour en classe") {
        "repos_infirmerie"
    } else {
        "retour_classe"
    }
}

/// Charge les passages à l'infirmerie (fichier 23) et le PAI (fichier 24) comme l'infirmière scolaire, qui est dans le
/// cercle de soins (module santé actif : voir `charger_sante`). Les contraintes du PAI sont publiées au catalogue
/// (jamais le diagnostic) : repas sans arachide pour la restauration, pas d'effort intense pour les enseignants.
pub async fn charger_infirmerie(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
) -> Result<RapportSante, ErreurDemo> {
    let pers = table(jeu, "07_personnels")?;
    let (pid, pfon) = (pers.colonne("id"), pers.colonne("fonction"));
    let Some(inf) = pfon
        .iter()
        .position(|f| f.contains("Infirmière"))
        .map(|i| pid[i])
    else {
        return Err(ErreurDemo::Manifeste);
    };
    let mut sessions = HashMap::new();
    let Some((inf_user, inf_role)) = session_personnel(ent, jeu, etab, inf, &mut sessions).await
    else {
        return Err(ErreurDemo::Ecriture(
            "connexion de l'infirmière impossible".into(),
        ));
    };
    let reels = eleves_reels(ent, jeu, etab).await?;
    let mut r = RapportSante::default();

    for p in lignes(table(jeu, "23_sante_passages")?) {
        let eleve = *reels.get(p["eleve_id"]).ok_or(ErreurDemo::Manifeste)?;
        let jour =
            NaiveDate::parse_from_str(p["date"], "%Y-%m-%d").map_err(etape("jour du passage"))?;
        let existants = ent
            .passages_sante_for_actor(etab, inf_user, &inf_role, Some(eleve), Some(jour))
            .await
            .map_err(etape("passages de l'élève"))?;
        if existants.iter().any(|e| e.note_soins == p["motif_declare"]) {
            r.deja_la += 1;
            continue;
        }
        let saisie = ent
            .enregistrer_passage_for_actor(
                inf_user,
                &inf_role,
                NouveauPassage {
                    etablissement_id: etab,
                    eleve_id: eleve,
                    jour,
                    heure_arrivee: None,
                    motif: motif_du_passage(p["motif_declare"]).into(),
                    note_soins: p["motif_declare"].into(),
                    soins: p["conduite_tenue"].into(),
                    visible_famille: false,
                    issue: issue_du_passage(p["conduite_tenue"]).into(),
                    informer_famille: false,
                },
            )
            .await;
        match saisie {
            Ok(_) => r.passages += 1,
            Err(e) => r.refus.push(format!("passage {} refusé : {e}", p["id"])),
        }
    }

    for pai in lignes(table(jeu, "24_sante_pai")?) {
        let eleve = *reels.get(pai["eleve_id"]).ok_or(ErreurDemo::Manifeste)?;
        let annee: i32 = pai["valide_jusqu_annee"].parse().unwrap_or(2027);
        let debut = NaiveDate::from_ymd_opt(annee - 1, 9, 1).ok_or(ErreurDemo::Manifeste)?;
        let fin = NaiveDate::from_ymd_opt(annee, 8, 31).ok_or(ErreurDemo::Manifeste)?;
        // Le jeu ne distingue que « protocole » et « alimentaire » : ils sont les mesures d'accueil, l'urgence est le protocole.
        let mesures = [pai["protocole"], pai["alimentaire"]]
            .iter()
            .filter(|s| !s.is_empty())
            .copied()
            .collect::<Vec<_>>()
            .join(" ; ");
        let saisie = ent
            .enregistrer_pai_for_actor(
                &inf_role,
                UpsertPai {
                    etablissement_id: etab,
                    eleve_id: eleve,
                    motif: pai["pathologie"].into(),
                    mesures_accueil: mesures,
                    protocole_urgence: pai["protocole"].into(),
                    note_interne: String::new(),
                    date_debut: debut,
                    date_fin: Some(fin),
                    actif: pai["statut"] == "actif",
                    actor_user_id: inf_user,
                },
                Some(ExtrasPai {
                    date_revision: Some(fin),
                    trousse_urgence: true,
                    trousse_lieu: "infirmerie".into(),
                    trousse_peremption: None,
                }),
            )
            .await;
        match saisie {
            Ok(_) => r.pai += 1,
            Err(e) => {
                r.refus.push(format!("PAI {} refusé : {e}", pai["id"]));
                continue;
            }
        }
        // Contraintes publiées : la contrainte, jamais le diagnostic.
        let mut a_publier: Vec<(&str, Audience)> =
            vec![("pas_effort_intense", Audience::Enseignants)];
        if pai["alimentaire"].to_lowercase().contains("arachide") {
            a_publier.push(("repas_sans_arachide", Audience::Restauration));
        }
        for (code, audience) in a_publier {
            let publiee = ent
                .publier_contrainte_for_actor(
                    inf_user,
                    &inf_role,
                    PublierContrainte {
                        etablissement_id: etab,
                        eleve_id: eleve,
                        code: code.into(),
                        audiences: vec![audience],
                        date_fin: Some(fin),
                    },
                )
                .await;
            match publiee {
                Ok(_) => r.contraintes += 1,
                Err(e) => r.refus.push(format!("contrainte {code} refusée : {e}")),
            }
        }
    }
    Ok(r)
}

/// Premiers comptes (de la liste de sujets du jeu) qui ouvrent une session : `(sujet, user, rôle)`.
async fn premiers_comptes(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    sujets: Vec<&str>,
    combien: usize,
    cache: &mut HashMap<String, Option<(Uuid, String)>>,
) -> Vec<Uuid> {
    let mut v = Vec::new();
    for s in sujets {
        if v.len() == combien {
            break;
        }
        if let Some((u, _)) = session_personnel(ent, jeu, etab, s, cache).await {
            if !v.contains(&u) {
                v.push(u);
            }
        }
    }
    v
}

/// Compose le conseil de discipline du lycée (14 sièges, D511-20) avec les comptes du jeu, arrête la composition de la
/// séance et convoque : président (la cheffe d'établissement), adjointe du lycée, CPE du lycée, gestionnaire, quatre
/// professeurs, l'infirmière (personnel de santé), deux parents et trois élèves d'autres foyers, jamais l'élève concerné.
/// Rejouable : un membre déjà au conseil n'est pas ajouté deux fois. Retourne le nombre de sièges.
async fn composer_et_convoquer(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    (dir_user, dir_role): (Uuid, &str),
    seance: Uuid,
    procedure: Uuid,
    cache: &mut HashMap<String, Option<(Uuid, String)>>,
) -> Result<usize, ErreurDemo> {
    let pers = table(jeu, "07_personnels")?;
    let (pid, pfon) = (pers.colonne("id"), pers.colonne("fonction"));
    let par_fonction = |motif: &str, n: usize| -> Vec<&str> {
        pfon.iter()
            .enumerate()
            .filter(|(_, f)| f.contains(motif))
            .map(|(i, _)| pid[i])
            .take(n)
            .collect()
    };
    // Élèves et responsables du lycée, hors l'élève concerné et hors élèves déjà au dossier disciplinaire.
    let concerne = lignes(table(jeu, "22_sanctions")?)
        .into_iter()
        .find(|s| s["type"] == "conseil_de_discipline")
        .and_then(|s| s.get("incident_id").copied().map(str::to_string))
        .and_then(|inc| {
            lignes(jeu.tables.get("21_incidents_discipline")?)
                .into_iter()
                .find(|i| i["id"] == inc)
                .map(|i| i["eleve_id"].to_string())
        })
        .ok_or(ErreurDemo::Manifeste)?;
    let au_dossier: Vec<&str> = table(jeu, "21_incidents_discipline")?.colonne("eleve_id");
    let lycee: Vec<&str> = {
        let t = table(jeu, "11_eleves")?;
        t.colonne("id")
            .into_iter()
            .zip(t.colonne("niveau"))
            .filter(|(id, n)| {
                matches!(*n, "2nde" | "1re" | "Tle") && *id != concerne && !au_dossier.contains(id)
            })
            .map(|(id, _)| id)
            .collect()
    };
    let liens = lignes(table(jeu, "12_liens_responsables")?);
    let resp_concerne: Vec<&str> = liens
        .iter()
        .filter(|l| l["eleve_id"] == concerne)
        .map(|l| l["responsable_id"])
        .collect();
    let parents: Vec<&str> = liens
        .iter()
        .filter(|l| lycee.contains(&l["eleve_id"]) && !resp_concerne.contains(&l["responsable_id"]))
        .map(|l| l["responsable_id"])
        .collect();
    let profs: Vec<&str> = par_fonction("Professeur", 12);
    let grille: Vec<(QualiteMembre, Vec<Uuid>)> = vec![
        (QualiteMembre::President, vec![dir_user]),
        (
            QualiteMembre::Adjoint,
            premiers_comptes(
                ent,
                jeu,
                etab,
                par_fonction("Directrice adjointe (lycée)", 1),
                1,
                cache,
            )
            .await,
        ),
        (
            QualiteMembre::Cpe,
            premiers_comptes(ent, jeu, etab, par_fonction("CPE lycée", 1), 1, cache).await,
        ),
        (
            QualiteMembre::Gestionnaire,
            premiers_comptes(ent, jeu, etab, par_fonction("Gestionnaire", 1), 1, cache).await,
        ),
        (
            QualiteMembre::PersonnelEnseignement,
            premiers_comptes(ent, jeu, etab, profs, 4, cache).await,
        ),
        (
            QualiteMembre::PersonnelAtss,
            premiers_comptes(ent, jeu, etab, par_fonction("Infirmière", 1), 1, cache).await,
        ),
        (
            QualiteMembre::Parent,
            premiers_comptes(ent, jeu, etab, parents, 2, cache).await,
        ),
        (
            QualiteMembre::Eleve,
            premiers_comptes(ent, jeu, etab, lycee, 3, cache).await,
        ),
    ];
    let existants = ent
        .discipline_membres_conseil_for_actor(etab, dir_user, dir_role, None)
        .await
        .map_err(etape("membres du conseil"))?;
    let mut entrees = Vec::new();
    for (qualite, users) in grille {
        for user_id in users {
            let id = match existants
                .iter()
                .find(|m| m.user_id == user_id && m.qualite == qualite.code())
            {
                Some(m) => m.id,
                None => {
                    ent.discipline_ajouter_membre_conseil_for_actor(
                        etab,
                        dir_user,
                        dir_role,
                        AjouterMembre {
                            user_id,
                            qualite,
                            suppleant_de: None,
                            debut: None,
                            fin: None,
                        },
                    )
                    .await
                    .map_err(etape("membre du conseil"))?
                    .id
                }
            };
            entrees.push(SiegeEntree {
                membre_id: id,
                deport: None,
                deport_detail: None,
            });
        }
    }
    let n = entrees.len();
    ent.discipline_arreter_composition_for_actor(etab, dir_user, dir_role, seance, entrees)
        .await
        .map_err(etape("composition de la séance"))?;
    ent.discipline_convoquer_for_actor(
        etab,
        dir_user,
        dir_role,
        seance,
        Convoquer {
            procedure_id: procedure,
            mode_parties: ModeRemise::RemiseMainPropre,
            mode_membres: ModeRemise::Courriel,
            temoins: vec![],
        },
    )
    .await
    .map_err(etape("convocation"))?;
    Ok(n)
}

/// Autorisation annuelle de sortie d'internat, activée et publiée : sans elle, les familles de la démo n'ont rien à
/// signer. Rend `false` si l'établissement l'avait déjà activée (rien n'est touché).
pub async fn charger_accords(ent: &PgEnt, jeu: &Jeu, etab: Uuid) -> Result<bool, ErreurDemo> {
    const CODE: &str = "sortie_internat";
    // L'administrateur technique n'a aucun droit `autorisations.*` : c'est la direction qui active et publie, comme dans la vraie vie.
    let direction = lignes(table(jeu, "14_comptes")?)
        .into_iter()
        .find(|c| c.get("profil") == Some(&"direction"))
        .and_then(|c| c.get("sujet_id").map(|s| s.to_string()))
        .ok_or(ErreurDemo::Manifeste)?;
    let (acteur, role) = session_personnel(ent, jeu, etab, &direction, &mut HashMap::new())
        .await
        .ok_or_else(|| ErreurDemo::Ecriture("connexion de la direction".into()))?;
    let objets = ent
        .accords_objets(etab, acteur, &role)
        .await
        .map_err(etape("lecture des autorisations"))?;
    if objets.iter().any(|o| o.catalogue_code.as_deref() == Some(CODE)) {
        return Ok(false);
    }
    ent.accords_activer_objet(etab, acteur, &role, CODE)
        .await
        .map_err(etape("activation de l'autorisation de sortie"))?;
    ent.accords_publier_version(etab, acteur, &role, CODE, None)
        .await
        .map_err(etape("publication de l'autorisation de sortie"))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn motifs_et_issues_du_registre() {
        assert_eq!(
            motif_du_passage("petite blessure à la récréation"),
            "accident"
        );
        assert_eq!(motif_du_passage("gêne respiratoire à l'effort"), "malaise");
        assert_eq!(motif_du_passage("malaise léger"), "malaise");
        assert_eq!(motif_du_passage("mal de tête"), "soins");
        assert_eq!(
            issue_du_passage("parents prévenus, sortie anticipée"),
            "famille_appelee"
        );
        assert_eq!(
            issue_du_passage("repos 30 min puis retour en classe"),
            "retour_classe"
        );
        assert_eq!(
            issue_du_passage("paracétamol sur autorisation parentale"),
            "retour_classe"
        );
    }

    #[test]
    fn jour_de_seance_est_ouvre_et_apres_le_delai() {
        let vendredi = NaiveDate::from_ymd_opt(2026, 12, 18).unwrap();
        for jours in [5, 21] {
            let j = jour_de_seance(vendredi, jours);
            assert!(!matches!(j.weekday(), Weekday::Sat | Weekday::Sun));
            assert!(j >= vendredi + Duration::days(jours));
        }
    }

    #[test]
    fn instant_du_fait_distingue_deux_faits_du_meme_jour() {
        let j = NaiveDate::from_ymd_opt(2026, 11, 27).unwrap();
        assert_ne!(instant_du_fait(j, 0), instant_du_fait(j, 1));
        assert_eq!(instant_du_fait(j, 0), instant_du_fait(j, 0));
    }

    #[test]
    fn lieu_du_fait_depuis_les_faits() {
        assert_eq!(lieu_du_fait("Bagarre dans la cour"), LieuType::Cour);
        assert_eq!(lieu_du_fait("Propos déplacés en ligne"), LieuType::EnLigne);
        assert_eq!(lieu_du_fait("Retard répété"), LieuType::Salle);
    }
}
