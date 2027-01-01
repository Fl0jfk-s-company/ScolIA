//! Services de la vie de l'établissement : restauration, internat, périscolaire, transports, matériel, instances,
//! publications, courrier, visiteurs, orientation et compétences.
//! Les données sont **fictives** et calculées à partir des élèves du jeu (régime, sexe), par les services métier.
//! Rejouable : un domaine qui a déjà des données est laissé tel quel.

use crate::{ErreurDemo, Jeu};
use chrono::{Datelike, Duration, NaiveDate, NaiveTime, TimeZone, Utc, Weekday};
use domain_eleve::publication::{CreerPublication, CritereAudience, SensCritere, TypeCritere};

use domain_eleve::{
    Allergene, CategoriePlat, CreerRepasActivite, FormuleCode, JoursMasque, OptionMenu, PresenceAllergene,
    RepasActiviteKind,
};
use ent_auth::{Action, Portee};
use ent_db::competences_c1::{AjouterElement, CreerReferentiel};
use ent_db::competences_c2::Positionner;
use ent_db::documents_courrier::SaisieArrivee;
use ent_db::espaces::NouvelEspace;
use ent_db::inclusion_in2::{NouveauBesoin, OuvrirDossier};
use ent_db::inclusion_in4a::AffecterAccompagnant;
use ent_db::instances_dem0::{AjouterSiege, CreerInstance};
use ent_db::materiel_m1::{BienSaisie, InterventionSaisie, PretSaisie};
use ent_db::orientation_or2::NouvelleActivite;
use ent_db::{Droit, FormuleSaisie, LigneMenuSaisie, PgEnt, PlatSaisi, RoleSaisie};
use ent_discipline::{ObjetConfisque, Origine, RemisePrevue, SensObservation};
use ent_types::absences_personnels::DeclarerAbsenceBody;
use ent_types::accueil::VisiteSaisieDto;
use ent_types::comptabilite::ImporterReleveBody;
use ent_types::comptabilite_achats::{CreerDemandeBody, LigneDemandeBody};
use ent_types::finances_grilles::{ArticleDepuisModeleBody, CreerGrilleBody, TarifGrilleBody};
use ent_types::inscriptions::{CampagneBody, NiveauCampagneDto, PieceCampagneDto};
use ent_types::internat::{AffectationSaisieDto, ChambreSaisieDto};
use ent_types::paiements_prelevements::{PreparerLotBody, RemiseCourrierBody};
use ent_types::periscolaire::{
    AbonnerBody, ArretBody, CreerActiviteBody, CreerLigneBody, GenererSeancesBody, InscrireBody,
};
use ent_types::stages::{CreerPeriodeStageBody, CreerStageBody, PublicPeriodeDto};
use std::collections::{BTreeMap, HashMap};
use uuid::Uuid;

fn etape<E: std::fmt::Display>(nom: &'static str) -> impl FnOnce(E) -> ErreurDemo {
    move |e| ErreurDemo::Ecriture(format!("{nom} : {e}"))
}

type LigneCar = (&'static str, &'static str, [(&'static str, u32, u32); 3]);

/// Un élève du jeu, avec ce qui sert à peupler les services.
struct Eleve {
    id: Uuid,
    regime: String,
    sexe: String,
    niveau: String,
}

/// Ce qui a été créé, domaine par domaine (zéro : déjà présent).
#[derive(Debug, Default)]
pub struct RapportServices {
    pub menus_cantine: usize,
    pub exercice_fonds_social: usize,
    pub situations_veille: usize,
    pub formules_repas: usize,
    pub menus: usize,
    pub activites: usize,
    pub inscriptions_activites: usize,
    pub lignes_transport: usize,
    pub abonnements_transport: usize,
    pub biens: usize,
    pub prets: usize,
    pub chambres: usize,
    pub internes_loges: usize,
    pub instances: usize,
    pub publications: usize,
    pub courriers: usize,
    pub visites: usize,
    pub activites_orientation: usize,
    pub periodes_stage: usize,
    pub dossiers_stage: usize,
    pub positionnements: usize,
    pub absences_personnel: usize,
    pub espaces: usize,
    pub demandes_achat: usize,
    pub tarifs: usize,
    pub campagnes_inscription: usize,
    pub dossiers_inclusion: usize,
    pub demandes_eleves: usize,
    pub accompagnants_affectes: usize,
    pub mouvements_bancaires: usize,
    pub lots_prelevement: usize,
    pub signalements: usize,
    pub niveau_suivi_active: usize,
    pub observations: usize,
    pub confiscations: usize,
    pub contestations: usize,
}

fn heure(h: u32, m: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(h, m, 0).expect("heure")
}

/// Charge les services. `direction` est un compte de direction du jeu (il a les droits de gestion).
pub async fn charger_services(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    direction: Uuid,
) -> Result<RapportServices, ErreurDemo> {
    let mut r = RapportServices::default();
    let reels = crate::charger_modules::eleves_reels(ent, jeu, etab).await?;
    let t = jeu
        .tables
        .get("11_eleves")
        .ok_or(ErreurDemo::Lecture("11_eleves".into()))?;
    let (ids, regimes, sexes) = (t.colonne("id"), t.colonne("regime"), t.colonne("sexe"));
    let niveaux = t.colonne("niveau");
    let eleves: Vec<Eleve> = (0..ids.len())
        .filter_map(|i| {
            Some(Eleve {
                id: *reels.get(ids[i])?,
                regime: regimes[i].to_string(),
                sexe: sexes[i].to_string(),
                niveau: niveaux[i].to_string(),
            })
        })
        .collect();
    let aujourd_hui = Utc::now().date_naive();
    restauration(ent, etab, direction, &mut r).await?;
    menus(ent, jeu, etab, direction, &mut r).await?;
    periscolaire(ent, etab, direction, &eleves, aujourd_hui, &mut r).await?;
    transports(ent, etab, direction, &eleves, aujourd_hui, &mut r).await?;
    materiel(ent, etab, direction, &eleves, aujourd_hui, &mut r).await?;
    internat(ent, etab, direction, &eleves, aujourd_hui, &mut r).await?;
    instances(ent, etab, direction, &mut r).await?;
    publications(ent, etab, direction, &mut r).await?;
    courrier(ent, etab, direction, aujourd_hui, &mut r).await?;
    visiteurs(ent, etab, direction, &mut r).await?;
    orientation(ent, etab, direction, aujourd_hui, &mut r).await?;
    stages(ent, etab, direction, &eleves, aujourd_hui, &mut r).await?;
    competences(ent, etab, direction, &eleves, &mut r).await?;
    absences_personnel(ent, jeu, etab, aujourd_hui, &mut r).await?;
    espaces(ent, etab, direction, &mut r).await?;
    achats(ent, jeu, etab, &mut r).await?;
    grille(ent, etab, direction, &mut r).await?;
    inscriptions(ent, etab, direction, aujourd_hui, &mut r).await?;
    accompagnement(ent, jeu, etab, direction, &eleves, aujourd_hui, &mut r).await?;
    accompagnants(ent, jeu, etab, direction, &reels, aujourd_hui, &mut r).await?;
    tresorerie(ent, jeu, etab, &mut r).await?;
    lot_de_prelevements(ent, etab, direction, &mut r).await?;
    signalements(ent, jeu, etab, direction, &eleves, aujourd_hui, &mut r).await?;
    niveau_de_coordination(ent, jeu, etab, direction, aujourd_hui, &mut r).await?;
    fonds_et_veille(ent, jeu, etab, direction, &eleves, aujourd_hui, &mut r).await?;
    menus_de_cantine(ent, jeu, etab, direction, aujourd_hui, &mut r).await?;
    discipline_au_quotidien(ent, jeu, etab, &reels, &eleves, &mut r).await?;
    Ok(r)
}

async fn restauration(
    ent: &PgEnt,
    etab: Uuid,
    direction: Uuid,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    if !ent
        .formules_lister(etab)
        .await
        .map_err(etape("formules"))?
        .is_empty()
    {
        return Ok(());
    }
    let midi = ent
        .creer_repas_activite(CreerRepasActivite {
            etablissement_id: etab,
            code: "MIDI".into(),
            libelle: "Déjeuner au self".into(),
            kind: RepasActiviteKind::Midi,
            actor_user_id: Some(direction.to_string()),
        })
        .await
        .map_err(etape("service du midi"))?;
    for (libelle, actif) in [("Self du collège et du lycée", true), ("Cafétéria", true)] {
        ent.point_service_poser_for_actor(etab, "direction", None, libelle, actif)
            .await
            .map_err(etape("point de service"))?;
    }
    ent.service_horaires_poser_for_actor(
        etab,
        "direction",
        midi.id,
        Some((heure(11, 30), heure(13, 45))),
        JoursMasque {
            lun: true,
            mar: true,
            mer: false,
            jeu: true,
            ven: true,
            sam: false,
            dim: false,
        },
    )
    .await
    .map_err(etape("horaires du self"))?;
    for (code, dp, internes, externes, commensaux) in [
        (FormuleCode::Forfait, true, true, false, false),
        (FormuleCode::Ticket, false, false, true, true),
    ] {
        ent.formule_poser_for_actor(
            etab,
            "direction",
            FormuleSaisie {
                activite_id: midi.id,
                code,
                ouverte_dp: dp,
                ouverte_internes: internes,
                ouverte_externes: externes,
                ouverte_commensaux: commensaux,
                heure_limite_reservation: None,
                veille: false,
                heure_limite_annulation: Some(heure(9, 30)),
                annulation_forfait_permise: true,
            },
        )
        .await
        .map_err(etape("formule de repas"))?;
        r.formules_repas += 1;
    }
    Ok(())
}

/// Allergènes annoncés par le jeu pour un menu, rapportés au plat concerné.
fn allergenes_du(mots: &str) -> Vec<Allergene> {
    mots.split(',')
        .filter_map(|m| match m.trim() {
            "gluten" => Some(Allergene::Gluten),
            "lait" => Some(Allergene::Lait),
            "poisson" => Some(Allergene::Poisson),
            "arachide" => Some(Allergene::Arachides),
            _ => None,
        })
        .collect()
}

/// Plats et menus publiés du self (les écrans « Menus » du web et des applis), à partir des menus du jeu. Chaque
/// plat reçoit ses quatorze déclarations : sans elles il n'est pas publiable.
async fn menus(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    direction: Uuid,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    let Some(service) = ent
        .list_repas_activites(etab)
        .await
        .map_err(etape("services de restauration"))?
        .into_iter()
        .find(|a| a.kind == RepasActiviteKind::Midi)
    else {
        return Ok(());
    };
    // Le jeu réduit de la CI n'a pas ce fichier : les autres services se chargent quand même.
    let Some(t) = jeu.tables.get("63_restauration_menus") else {
        return Ok(());
    };
    let (dates, entrees, plats, desserts, mentions) = (
        t.colonne("date"),
        t.colonne("entree"),
        t.colonne("plat"),
        t.colonne("dessert"),
        t.colonne("allergenes"),
    );
    let mut connus: std::collections::HashMap<String, Uuid> = ent
        .plats_lister_for_actor(etab, "direction", false)
        .await
        .map_err(etape("plats"))?
        .into_iter()
        .map(|p| (p.libelle, p.id))
        .collect();
    for i in 0..dates.len() {
        let jour = NaiveDate::parse_from_str(dates[i], "%Y-%m-%d")
            .map_err(|_| ErreurDemo::Ecriture(format!("date illisible : {}", dates[i])))?;
        let deja = ent
            .menus_semaine_for_actor(etab, "direction", service.id, jour)
            .await
            .map_err(etape("menus de la semaine"))?;
        if deja.iter().any(|m| m.jour == jour) {
            continue;
        }
        let dessert = desserts[i];
        let dessert_lait = ["Yaourt", "Fromage", "Mousse"]
            .iter()
            .any(|m| dessert.starts_with(m));
        let annonces = allergenes_du(mentions[i]);
        let mut lignes = Vec::new();
        for (libelle, categorie) in [
            (entrees[i], CategoriePlat::Entree),
            (plats[i], CategoriePlat::Plat),
            (dessert, CategoriePlat::Dessert),
        ] {
            let plat_id = match connus.get(libelle) {
                Some(id) => *id,
                None => {
                    let presents: Vec<Allergene> = match categorie {
                        CategoriePlat::Plat => annonces
                            .iter()
                            .copied()
                            .filter(|a| *a != Allergene::Arachides)
                            .filter(|a| !(*a == Allergene::Lait && dessert_lait))
                            .collect(),
                        CategoriePlat::Dessert => annonces
                            .iter()
                            .copied()
                            .filter(|a| {
                                (*a == Allergene::Arachides && libelle.contains("arachide"))
                                    || (*a == Allergene::Lait && dessert_lait)
                            })
                            .collect(),
                        _ => Vec::new(),
                    };
                    let id = ent
                        .plat_creer_for_actor(
                            etab,
                            "direction",
                            PlatSaisi {
                                libelle: libelle.into(),
                                categorie,
                                vegetarien: categorie != CategoriePlat::Plat
                                    || libelle.contains("végétarien"),
                                origine_viande: None,
                                de_saison: false,
                            },
                        )
                        .await
                        .map_err(etape("plat"))?;
                    let presences: Vec<_> = Allergene::TOUS
                        .into_iter()
                        .map(|a| {
                            let p = if presents.contains(&a) {
                                PresenceAllergene::Present
                            } else {
                                PresenceAllergene::Absent
                            };
                            (a, p)
                        })
                        .collect();
                    ent.plat_allergenes_poser_for_actor(etab, "direction", id, &presences)
                        .await
                        .map_err(etape("allergènes du plat"))?;
                    connus.insert(libelle.to_string(), id);
                    id
                }
            };
            lignes.push(LigneMenuSaisie {
                option: None::<OptionMenu>,
                plat_id,
            });
        }
        let (menu_id, _) = ent
            .menu_brouillon_poser_for_actor(etab, "direction", service.id, jour, &lignes)
            .await
            .map_err(etape("menu"))?;
        ent.menu_publier_for_actor(etab, "direction", direction, menu_id, None)
            .await
            .map_err(etape("publication du menu"))?;
        r.menus += 1;
    }
    Ok(())
}

async fn periscolaire(
    ent: &PgEnt,
    etab: Uuid,
    direction: Uuid,
    eleves: &[Eleve],
    aujourd_hui: NaiveDate,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    if !ent
        .activites_for_actor(etab, direction, "direction")
        .await
        .map_err(etape("activités"))?
        .is_empty()
    {
        return Ok(());
    }
    let activites = [
        (
            "etude_soir",
            "Étude surveillée du soir",
            "etude",
            None,
            vec![1, 2, 4, 5],
            (17, 0),
            (18, 0),
            40,
        ),
        (
            "theatre",
            "Atelier théâtre",
            "atelier",
            Some(18),
            vec![2],
            (17, 0),
            (18, 30),
            14,
        ),
        (
            "echecs",
            "Club d'échecs",
            "club",
            Some(16),
            vec![4],
            (12, 45),
            (13, 45),
            10,
        ),
        (
            "as_hand",
            "Association sportive : handball",
            "association_sportive",
            Some(24),
            vec![3],
            (13, 30),
            (15, 30),
            20,
        ),
    ];
    for (rang, (code, libelle, nature, places, jours, debut, fin, nombre)) in
        activites.into_iter().enumerate()
    {
        let a = ent
            .creer_activite_for_actor(
                etab,
                direction,
                "direction",
                &CreerActiviteBody {
                    code: code.into(),
                    libelle: libelle.into(),
                    nature: nature.into(),
                    site_id: None,
                    responsable_agent_id: None,
                    places,
                    jours,
                    heure_debut: heure(debut.0, debut.1),
                    heure_fin: heure(fin.0, fin.1),
                    du: aujourd_hui - Duration::days(100),
                    au: aujourd_hui + Duration::days(190),
                    tarif_centimes: None,
                },
            )
            .await
            .map_err(etape("activité"))?;
        r.activites += 1;
        ent.changer_etat_activite_for_actor(etab, direction, "direction", a.id, "ouverte")
            .await
            .map_err(etape("ouverture de l'activité"))?;
        for e in eleves.iter().skip(rang * 7).step_by(31).take(nombre) {
            ent.inscrire_for_actor(
                etab,
                direction,
                "direction",
                a.id,
                &InscrireBody {
                    eleve_id: e.id,
                    autorisee_le: Some(aujourd_hui - Duration::days(60)),
                    autorisation_source: Some("secretariat".into()),
                },
            )
            .await
            .map_err(etape("inscription à l'activité"))?;
            r.inscriptions_activites += 1;
        }
        ent.generer_seances_for_actor(
            etab,
            direction,
            "direction",
            a.id,
            &GenererSeancesBody {
                du: aujourd_hui - Duration::days(14),
                au: aujourd_hui + Duration::days(30),
            },
        )
        .await
        .map_err(etape("séances de l'activité"))?;
    }
    Ok(())
}

async fn transports(
    ent: &PgEnt,
    etab: Uuid,
    direction: Uuid,
    eleves: &[Eleve],
    aujourd_hui: NaiveDate,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    if !ent
        .lignes_for_actor(etab, direction, "direction")
        .await
        .map_err(etape("lignes de car"))?
        .is_empty()
    {
        return Ok(());
    }
    let lignes: [LigneCar; 2] = [
        (
            "l12",
            "Ligne 12 : vallée des Aulnes",
            [
                ("Mairie de Saint-Loup", 7, 10),
                ("Les Tilleuls", 7, 22),
                ("Établissement", 7, 50),
            ],
        ),
        (
            "l27",
            "Ligne 27 : gare et centre-ville",
            [
                ("Gare", 7, 25),
                ("Place du marché", 7, 35),
                ("Établissement", 7, 52),
            ],
        ),
    ];
    for (rang, (code, libelle, arrets)) in lignes.into_iter().enumerate() {
        let l = ent
            .creer_ligne_for_actor(
                etab,
                direction,
                "direction",
                &CreerLigneBody {
                    code: code.into(),
                    libelle: libelle.into(),
                    organisateur: "region".into(),
                    arrets: arrets
                        .iter()
                        .enumerate()
                        .map(|(i, (nom, h, m))| ArretBody {
                            ordre: i as i16 + 1,
                            libelle: (*nom).into(),
                            heure_matin: Some(heure(*h, *m)),
                            heure_soir: Some(heure(*h + 10, *m)),
                        })
                        .collect(),
                },
            )
            .await
            .map_err(etape("ligne de car"))?;
        r.lignes_transport += 1;
        let terminus = l.arrets.last().map(|a| a.id);
        for (i, e) in eleves
            .iter()
            .skip(3 + rang * 5)
            .step_by(29)
            .take(18)
            .enumerate()
        {
            let (Some(montee), Some(descente)) = (l.arrets.get(i % 2).map(|a| a.id), terminus)
            else {
                continue;
            };
            ent.abonner_for_actor(
                etab,
                direction,
                "direction",
                l.id,
                &AbonnerBody {
                    eleve_id: e.id,
                    arret_montee_id: montee,
                    arret_descente_id: descente,
                    jours: None,
                    du: aujourd_hui - Duration::days(90),
                    au: None,
                },
            )
            .await
            .map_err(etape("abonnement au car"))?;
            r.abonnements_transport += 1;
        }
    }
    Ok(())
}

async fn materiel(
    ent: &PgEnt,
    etab: Uuid,
    direction: Uuid,
    eleves: &[Eleve],
    aujourd_hui: NaiveDate,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    let acteur = ent_db::Acteur {
        etablissement_id: etab,
        user_id: direction,
        role: "direction",
    };
    if !ent
        .materiel_biens(&acteur, None, None)
        .await
        .map_err(etape("matériel"))?
        .is_empty()
    {
        return Ok(());
    }
    let mut biens = Vec::new();
    let parc: [(&str, &str, &str, &str, usize); 5] = [
        (
            "PC",
            "informatique",
            "Ordinateur portable de prêt",
            "Salle informatique",
            12,
        ),
        (
            "VP",
            "audiovisuel",
            "Vidéoprojecteur mobile",
            "Réserve audiovisuelle",
            4,
        ),
        (
            "MIC",
            "laboratoire",
            "Microscope optique",
            "Laboratoire de SVT",
            8,
        ),
        ("BAL", "sport", "Sac de ballons de handball", "Gymnase", 3),
        ("CLE", "cle", "Clé de la salle polyvalente", "Accueil", 2),
    ];
    for (prefixe, categorie, libelle, lieu, nombre) in parc {
        for n in 1..=nombre {
            let b = ent
                .materiel_bien_creer(
                    &acteur,
                    BienSaisie {
                        etiquette: format!("{prefixe}-{n:03}"),
                        categorie: categorie.into(),
                        libelle: format!("{libelle} n° {n}"),
                        numero_serie: None,
                        acquis_le: Some(aujourd_hui - Duration::days(400 + n as i64 * 20)),
                        lieu_libelle: Some(lieu.into()),
                    },
                )
                .await
                .map_err(etape("bien"))?;
            biens.push((prefixe, b.id));
            r.biens += 1;
        }
    }
    // Des prêts en cours et deux demandes d'intervention.
    for (i, (_, bien)) in biens.iter().filter(|(p, _)| *p == "PC").take(6).enumerate() {
        let Some(e) = eleves.get(11 + i * 37) else {
            break;
        };
        ent.materiel_preter(
            &acteur,
            PretSaisie {
                bien_id: *bien,
                eleve_id: Some(e.id),
                user_id: None,
                classe_id: None,
                responsable_user_id: None,
                retour_prevu: aujourd_hui + Duration::days(21 + i as i64),
                etat_depart: Some("Bon état, chargeur fourni".into()),
            },
        )
        .await
        .map_err(etape("prêt de matériel"))?;
        r.prets += 1;
    }
    for (bien, nature, urgence, texte) in [
        (
            biens.get(12).map(|b| b.1),
            "panne",
            "normale",
            "Le vidéoprojecteur chauffe et s'éteint au bout de vingt minutes.",
        ),
        (
            None,
            "securite",
            "haute",
            "Une dalle de faux plafond est décrochée dans le couloir du premier étage.",
        ),
    ] {
        ent.materiel_intervention_ouvrir(
            &acteur,
            InterventionSaisie {
                bien_id: bien,
                lieu_libelle: bien.is_none().then(|| "Bâtiment A, premier étage".into()),
                nature: nature.into(),
                urgence: Some(urgence.into()),
                description: texte.into(),
            },
        )
        .await
        .map_err(etape("demande d'intervention"))?;
    }
    Ok(())
}

async fn internat(
    ent: &PgEnt,
    etab: Uuid,
    direction: Uuid,
    eleves: &[Eleve],
    aujourd_hui: NaiveDate,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    let deja = ent
        .list_chambres_internat_for_actor(etab, "direction")
        .await
        .map_err(etape("chambres"))?;
    if !deja.is_empty() {
        return Ok(());
    }
    for (public, sexe, batiment) in [
        ("filles", "F", "Internat Camille-Claudel"),
        ("garcons", "M", "Internat Jean-Zay"),
    ] {
        let internes: Vec<&Eleve> = eleves
            .iter()
            .filter(|e| e.regime == "interne" && e.sexe == sexe)
            .collect();
        for (n, groupe) in internes.chunks(3).enumerate() {
            let chambre = ent
                .creer_chambre_etendue_for_actor(
                    etab,
                    direction,
                    "direction",
                    &ChambreSaisieDto {
                        zone_id: None,
                        batiment: batiment.into(),
                        etage: (n / 6) as i16 + 1,
                        code: format!("{}{:02}", if sexe == "F" { "F" } else { "G" }, n + 1),
                        capacite: 3,
                        public: public.into(),
                        accessible_pmr: n == 0,
                        douche: n % 2 == 0,
                        lavabo: true,
                        bureau: true,
                        notes_entretien: None,
                    },
                )
                .await
                .map_err(etape("chambre"))?;
            r.chambres += 1;
            for e in groupe {
                ent.affecter_lit_internat_for_actor(
                    etab,
                    direction,
                    "direction",
                    &AffectationSaisieDto {
                        eleve_id: e.id,
                        chambre_id: chambre.id,
                        lit_id: None,
                        debut: aujourd_hui - Duration::days(100),
                        motif_code: None,
                        besoin_accessibilite: false,
                    },
                )
                .await
                .map_err(etape("affectation du lit"))?;
                r.internes_loges += 1;
            }
        }
    }
    Ok(())
}

pub(crate) async fn annee_courante(ent: &PgEnt, etab: Uuid, direction: Uuid) -> Result<Uuid, ErreurDemo> {
    let acteur = ent_db::Acteur {
        etablissement_id: etab,
        user_id: direction,
        role: "direction",
    };
    ent.ref_annees(&acteur)
        .await
        .map_err(etape("années"))?
        .into_iter()
        .find(|a| a.courante)
        .map(|a| a.id)
        .ok_or_else(|| ErreurDemo::Ecriture("services : aucune année scolaire courante".into()))
}

async fn instances(
    ent: &PgEnt,
    etab: Uuid,
    direction: Uuid,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    let annee = annee_courante(ent, etab, direction).await?;
    if !ent
        .instances_liste_for_actor(etab, direction, "direction", annee)
        .await
        .map_err(etape("instances"))?
        .is_empty()
    {
        return Ok(());
    }
    let du = NaiveDate::from_ymd_opt(2026, 10, 15).expect("date");
    for (code, sieges) in [
        (
            "ca",
            &[
                "Chef d'établissement (présidence)",
                "Représentant des enseignants",
                "Représentant des parents",
                "Représentant des élèves",
                "Représentant de la commune",
            ][..],
        ),
        (
            "commission_educative",
            &[
                "Présidence",
                "Conseiller principal d'éducation",
                "Représentant des parents",
            ][..],
        ),
        (
            "conseil_discipline",
            &[
                "Présidence",
                "Représentant des enseignants",
                "Représentant des parents",
            ][..],
        ),
    ] {
        let i = ent
            .instance_creer_for_actor(
                etab,
                direction,
                "direction",
                CreerInstance {
                    type_code: Some(code.into()),
                    libelle: None,
                    annee_id: annee,
                    du,
                    au: None,
                },
            )
            .await
            .map_err(etape("instance"))?;
        r.instances += 1;
        for libelle in sieges {
            ent.instance_siege_ajouter_for_actor(
                etab,
                direction,
                "direction",
                i.id,
                AjouterSiege {
                    college_code: None,
                    qualite: None,
                    titulaire_siege_id: None,
                    voix: None,
                    libelle: Some((*libelle).into()),
                },
            )
            .await
            .map_err(etape("siège d'instance"))?;
        }
    }
    Ok(())
}

async fn publications(
    ent: &PgEnt,
    etab: Uuid,
    direction: Uuid,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    if !ent
        .pub_mes_publications_for_actor(etab, direction, "direction")
        .await
        .map_err(etape("publications"))?
        .is_empty()
    {
        return Ok(());
    }
    // Une publication à tout l'établissement attend sa validation ; les autres, adressées à une classe, sont en ligne.
    let classes = ent
        .referentiel_classes("direction", etab, None, Utc::now().date_naive())
        .await
        .map_err(etape("classes"))?;
    for (rang, (nature, titre, corps)) in [
        ("actualite", "Semaine des sciences : les classes exposent", "Du lundi au vendredi, les travaux de sciences sont exposés dans le hall. Les familles sont les bienvenues le vendredi de 17 h à 19 h."),
        ("annonce", "Forum de l'orientation samedi matin", "Une vingtaine de formations et de professionnels vous attendent au gymnase de 9 h à 12 h 30."),
        ("lettre", "La lettre de l'établissement : avant les vacances", "Retour sur le premier trimestre, les projets du second, et le calendrier des conseils de classe."),
    ]
    .into_iter()
    .enumerate()
    {
        let entier = rang == 2;
        let cible = match classes.get(rang * 3) {
            Some(c) if !entier => (TypeCritere::Classe, Some(c.id)),
            _ => (TypeCritere::Etablissement, None),
        };
        let p = ent
            .pub_creer_for_actor(
                etab,
                direction,
                "direction",
                CreerPublication {
                    etablissement_id: etab,
                    auteur_user_id: direction,
                    nature: nature.into(),
                    rubrique_code: None,
                    titre: titre.into(),
                    chapeau: None,
                    corps: corps.into(),
                    public_vise: "responsables_et_eleves".into(),
                    importance: "normale".into(),
                    justification_importance: None,
                    criteres: vec![CritereAudience {
                        sens: SensCritere::Inclure,
                        type_: cible.0,
                        cible_id: cible.1,
                    }],
                },
            )
            .await
            .map_err(etape("publication"))?;
        if entier {
            ent.pub_soumettre_for_actor(etab, direction, "direction", p.id)
                .await
                .map_err(etape("soumission de la publication"))?;
            r.publications += 1;
            continue;
        }
        let apercu = ent
            .pub_apercu_for_actor(etab, direction, "direction", p.id)
            .await
            .map_err(etape("aperçu de la publication"))?;
        ent.pub_publier_for_actor(
            etab,
            direction,
            "direction",
            p.id,
            ent_db::publications::ConfirmationPublication {
                empreinte: apercu.empreinte,
                nb_destinataires: apercu.nb_destinataires,
            },
        )
        .await
        .map_err(etape("mise en ligne de la publication"))?;
        r.publications += 1;
    }
    Ok(())
}

async fn courrier(
    ent: &PgEnt,
    etab: Uuid,
    direction: Uuid,
    aujourd_hui: NaiveDate,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    let acteur = ent_db::Acteur {
        etablissement_id: etab,
        user_id: direction,
        role: "direction",
    };
    if !ent
        .lister_courriers_for_actor(&acteur, &Default::default())
        .await
        .map_err(etape("registre du courrier"))?
        .is_empty()
    {
        return Ok(());
    }
    for (jours, correspondant, objet, service) in [
        (
            12,
            "Rectorat de l'académie",
            "Calendrier des examens de la session de juin",
            "Secrétariat",
        ),
        (
            9,
            "Mairie de Saint-Loup",
            "Mise à disposition du gymnase municipal",
            "Direction",
        ),
        (
            6,
            "Conseil départemental",
            "Dotation de fonctionnement de l'année",
            "Intendance",
        ),
        (
            4,
            "Société Ascenseurs du Val",
            "Compte rendu de la visite d'entretien",
            "Intendance",
        ),
        (
            2,
            "Famille Martin",
            "Demande de certificat de scolarité",
            "Secrétariat",
        ),
    ] {
        ent.enregistrer_courrier_arrive_for_actor(
            &acteur,
            &SaisieArrivee {
                date: Some(aujourd_hui - Duration::days(jours)),
                correspondant: correspondant.into(),
                objet: objet.into(),
                sensibilite: "C1".into(),
                document_id: None,
                affecte_a: None,
                service: Some(service.into()),
            },
            Utc::now(),
        )
        .await
        .map_err(etape("courrier arrivé"))?;
        r.courriers += 1;
    }
    Ok(())
}

async fn visiteurs(
    ent: &PgEnt,
    etab: Uuid,
    direction: Uuid,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    let jour = Utc::now().date_naive();
    if !ent
        .lister_visites_a(
            etab,
            direction,
            "direction",
            jour - Duration::days(7),
            jour,
            Utc::now(),
        )
        .await
        .map_err(etape("visites"))?
        .is_empty()
    {
        return Ok(());
    }
    for (i, (prenom, nom, organisme, motif)) in [
        (
            "Julien",
            "Marchand",
            Some("Ascenseurs du Val"),
            "prestataire",
        ),
        ("Nadia", "Benali", None, "rendez_vous"),
        ("Pierre", "Lambert", Some("Librairie du Parc"), "livraison"),
    ]
    .into_iter()
    .enumerate()
    {
        ent.enregistrer_visite_a(
            etab,
            direction,
            "direction",
            &VisiteSaisieDto {
                nom: nom.into(),
                prenom: prenom.into(),
                organisme: organisme.map(str::to_string),
                motif: motif.into(),
                visite_user_id: None,
                service_visite: Some("Accueil".into()),
                badge_numero: Some(format!("V{:02}", i + 1)),
                piece_verifiee: true,
                nb_accompagnants: 0,
            },
            Utc::now() - Duration::minutes(20 + 25 * i as i64),
        )
        .await
        .map_err(etape("visite"))?;
        r.visites += 1;
    }
    Ok(())
}

async fn orientation(
    ent: &PgEnt,
    etab: Uuid,
    direction: Uuid,
    aujourd_hui: NaiveDate,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    if !ent
        .orientation_activites_for_actor(etab, direction, "direction", None)
        .await
        .map_err(etape("activités d'orientation"))?
        .is_empty()
    {
        return Ok(());
    }
    ent.orientation_types_charger_for_actor(etab, direction, "direction")
        .await
        .map_err(etape("types d'activité d'orientation"))?;
    let types = ent
        .orientation_types_for_actor(etab, direction, "direction", false)
        .await
        .map_err(etape("types d'activité d'orientation"))?;
    if types.is_empty() {
        return Ok(());
    }
    for (i, (titre, lieu, dans)) in [
        ("Forum des métiers et des formations", "Gymnase", 40),
        (
            "Atelier Parcoursup : construire ses vœux",
            "Salle polyvalente",
            20,
        ),
        (
            "Journée d'immersion à l'université",
            "Campus universitaire",
            55,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let jour = aujourd_hui + Duration::days(dans);
        let debut = Utc.from_utc_datetime(&jour.and_time(heure(8, 0)));
        let activite = ent
            .orientation_activite_creer_for_actor(
                etab,
                direction,
                "direction",
                NouvelleActivite {
                    annee_id: None,
                    type_id: types[i % types.len()].id,
                    titre: titre.into(),
                    description: Some("Ouverte aux élèves volontaires, sur inscription.".into()),
                    debut,
                    fin: debut + Duration::hours(3),
                    lieu: Some(lieu.into()),
                    capacite: Some(60),
                    mode_public: "volontaires".into(),
                    compte_demi_journee: None,
                },
            )
            .await
            .map_err(etape("activité d'orientation"))?;
        ent.orientation_activite_publier_for_actor(etab, direction, "direction", activite)
            .await
            .map_err(etape("publication de l'activité d'orientation"))?;
        r.activites_orientation += 1;
    }
    Ok(())
}

async fn stages(
    ent: &PgEnt,
    etab: Uuid,
    direction: Uuid,
    eleves: &[Eleve],
    aujourd_hui: NaiveDate,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    let annee = annee_courante(ent, etab, direction).await?;
    if !ent
        .periodes_stage_for_actor(etab, direction, "direction", &Default::default())
        .await
        .map_err(etape("périodes de stage"))?
        .is_empty()
    {
        return Ok(());
    }
    let classes = ent
        .referentiel_classes("direction", etab, None, aujourd_hui)
        .await
        .map_err(etape("classes"))?;
    for (dispositif, libelle, prefixe, du, au) in [
        (
            "observation_college",
            "Stage d'observation de 3e",
            "3",
            (2027, 1, 25),
            (2027, 1, 29),
        ),
        (
            "seconde_gt",
            "Séquence d'observation de 2de",
            "2",
            (2027, 6, 14),
            (2027, 6, 25),
        ),
    ] {
        let publics: Vec<PublicPeriodeDto> = classes
            .iter()
            .filter(|c| c.code.starts_with(prefixe))
            .map(|c| PublicPeriodeDto {
                classe_id: Some(c.id),
                groupe_id: None,
                eleve_id: None,
            })
            .collect();
        if publics.is_empty() {
            continue;
        }
        ent.activer_dispositif_stage_for_actor(etab, direction, "direction", dispositif, true)
            .await
            .map_err(etape("dispositif de stage"))?;
        let jour = |(a, m, j): (i32, u32, u32)| NaiveDate::from_ymd_opt(a, m, j).expect("date");
        let p = ent
            .creer_periode_stage_for_actor(
                etab,
                direction,
                "direction",
                CreerPeriodeStageBody {
                    annee_id: annee,
                    dispositif_code: dispositif.into(),
                    libelle: libelle.into(),
                    du: jour(du),
                    au: jour(au),
                    individuelle: false,
                    motif: None,
                    publics,
                },
            )
            .await
            .map_err(etape("période de stage"))?;
        ent.publier_periode_stage_for_actor(etab, direction, "direction", p.id, p.version)
            .await
            .map_err(etape("publication de la période de stage"))?;
        r.periodes_stage += 1;
        // Des dossiers ouverts pour une partie des élèves concernés : « en recherche » d'un lieu.
        let niveau = if prefixe == "3" { "3e" } else { "2nde" };
        for e in eleves
            .iter()
            .filter(|e| e.niveau == niveau)
            .step_by(7)
            .take(8)
        {
            ent.creer_dossier_stage_for_actor(
                etab,
                direction,
                "direction",
                CreerStageBody {
                    eleve_id: e.id,
                    periode_id: Some(p.id),
                    dispositif_code: None,
                    entreprise_id: None,
                    site_id: None,
                    tuteur_contact_id: None,
                    signataire_contact_id: None,
                    referent_personne_id: None,
                    du: None,
                    au: None,
                    suivi_mode: None,
                    travaux_reglementes: false,
                },
            )
            .await
            .map_err(etape("dossier de stage"))?;
            r.dossiers_stage += 1;
        }
    }
    Ok(())
}

/// Un référentiel de compétences numériques, publié, et des positionnements pour une partie des élèves.
async fn competences(
    ent: &PgEnt,
    etab: Uuid,
    direction: Uuid,
    eleves: &[Eleve],
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    if ent
        .competences_referentiels_for_actor(etab, direction, "direction")
        .await
        .map_err(etape("référentiels"))?
        .iter()
        .any(|x| x.code == "numerique")
    {
        return Ok(());
    }
    let referentiel = ent
        .competences_referentiel_creer_for_actor(
            etab,
            direction,
            "direction",
            CreerReferentiel {
                code: "numerique".into(),
                libelle: "Compétences numériques".into(),
                matiere_id: None,
                diplome_code: None,
            },
        )
        .await
        .map_err(etape("référentiel"))?;
    // La création ouvre déjà le premier brouillon.
    let version = referentiel
        .versions
        .first()
        .map(|v| v.id)
        .ok_or_else(|| ErreurDemo::Ecriture("référentiel : aucun brouillon".into()))?;
    let ajouter = |parent: Option<Uuid>, nature: &str, code: &str, libelle: &str, ordre: i32| {
        AjouterElement {
            parent_id: parent,
            nature: nature.into(),
            code: code.into(),
            libelle_officiel: libelle.into(),
            libelle_famille: None,
            composante: (nature != "bloc").then(|| "msi".into()),
            ordre: Some(ordre),
            niveaux: Vec::new(),
        }
    };
    let mut items = Vec::new();
    for (i, (bloc, libelles)) in [
        (
            "Informations et données",
            [
                "Mener une recherche et vérifier ses sources",
                "Classer et retrouver ses fichiers",
            ],
        ),
        (
            "Communication et collaboration",
            [
                "Écrire un message adapté à son destinataire",
                "Travailler à plusieurs sur un même document",
            ],
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let b = ent
            .competences_element_ajouter_for_actor(
                etab,
                direction,
                "direction",
                version,
                ajouter(None, "bloc", &format!("B{}", i + 1), bloc, i as i32 + 1),
            )
            .await
            .map_err(etape("bloc de compétences"))?;
        for (j, libelle) in libelles.into_iter().enumerate() {
            let e = ent
                .competences_element_ajouter_for_actor(
                    etab,
                    direction,
                    "direction",
                    version,
                    ajouter(
                        Some(b.id),
                        "item",
                        &format!("B{}.{}", i + 1, j + 1),
                        libelle,
                        j as i32 + 1,
                    ),
                )
                .await
                .map_err(etape("compétence"))?;
            items.push(e.id);
        }
    }
    ent.competences_version_publier_for_actor(etab, direction, "direction", version)
        .await
        .map_err(etape("publication du référentiel"))?;
    const NIVEAUX: [&str; 4] = ["satisfaisante", "tres_bonne", "fragile", "satisfaisante"];
    for (n, e) in eleves.iter().step_by(4).take(60).enumerate() {
        for (k, item) in items.iter().enumerate() {
            let cree = ent
                .competences_positionner_for_actor(
                    etab,
                    direction,
                    "direction",
                    Positionner {
                        eleve_id: e.id,
                        element_id: *item,
                        date: None,
                        statut: "positionne".into(),
                        niveau: Some(NIVEAUX[(n + k) % NIVEAUX.len()].into()),
                        motif: None,
                    },
                )
                .await;
            match cree {
                Ok(_) => r.positionnements += 1,
                // Un niveau sans échelle ou une période fermée pour cet élève : on passe au suivant.
                Err(_) => break,
            }
        }
    }
    Ok(())
}

/// Quelques absences à venir, déclarées par des professeurs eux-mêmes : la direction a des demandes à instruire.
async fn absences_personnel(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    aujourd_hui: NaiveDate,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    let t = jeu
        .tables
        .get("14_comptes")
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (courriels, profils, mdps) = (
        t.colonne("courriel"),
        t.colonne("profil"),
        t.colonne("mot_de_passe_demo"),
    );
    let profs: Vec<usize> = (0..profils.len())
        .filter(|i| profils[*i] == "prof")
        .collect();
    for (i, (dans, duree, nature)) in [
        (3, 1, "convenance"),
        (10, 2, "formation"),
        (18, 1, "convenance"),
        (24, 3, "formation"),
    ]
    .into_iter()
    .enumerate()
    {
        let Some(&c) = profs.get(5 + i * 9) else {
            break;
        };
        let session = ent
            .login(courriels[c], mdps[c], etab)
            .await
            .map_err(etape("connexion du professeur"))?;
        // Déjà une absence déclarée par ce professeur : on ne la double pas à la seconde exécution.
        if !ent
            .mes_absences_for_actor(etab, session.user_id, &session.role)
            .await
            .map_err(etape("absences du professeur"))?
            .is_empty()
        {
            continue;
        }
        let debut = aujourd_hui + Duration::days(dans);
        let cree = ent
            .declarer_absence_for_actor(
                etab,
                session.user_id,
                &session.role,
                &DeclarerAbsenceBody {
                    agent_id: None,
                    nature_code: Some(nature.into()),
                    debut,
                    fin: debut + Duration::days(duree - 1),
                    ..Default::default()
                },
            )
            .await;
        match cree {
            Ok(d) => r.absences_personnel += d.absences.len(),
            Err(e) => eprintln!("absence non déclarée : {e}"),
        }
    }
    Ok(())
}

async fn espaces(
    ent: &PgEnt,
    etab: Uuid,
    direction: Uuid,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    if ent
        .espaces_lister(etab, direction, "direction", Utc::now())
        .await
        .map_err(etape("espaces"))?
        .iter()
        .any(|e| e.libelle == "Équipe de direction")
    {
        return Ok(());
    }
    for (libelle, description, dossiers) in [
        (
            "Équipe de direction",
            "Notes de rentrée, comptes rendus et calendrier.",
            ["Comptes rendus", "Calendrier de l'année"],
        ),
        (
            "Conseil pédagogique",
            "Projet d'établissement et travaux par discipline.",
            ["Projet d'établissement", "Progressions"],
        ),
        (
            "Voyages et sorties",
            "Modèles, devis et autorisations.",
            ["Modèles", "Devis"],
        ),
    ] {
        let espace = ent
            .espaces_creer_libre(
                etab,
                direction,
                "direction",
                NouvelEspace {
                    libelle: libelle.into(),
                    description: Some(description.into()),
                    couleur_code: None,
                    icone_code: None,
                    membres: Vec::new(),
                },
                Utc::now(),
            )
            .await
            .map_err(etape("espace partagé"))?;
        for nom in dossiers {
            ent.espaces_dossier_creer(
                etab,
                direction,
                "direction",
                espace.id,
                None,
                nom,
                Utc::now(),
            )
            .await
            .map_err(etape("dossier d'espace"))?;
        }
        r.espaces += 1;
    }
    Ok(())
}

/// Des demandes d'achat déposées par la comptabilité et la direction, à valider par une autre personne.
async fn achats(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    let t = jeu
        .tables
        .get("14_comptes")
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (courriels, profils, mdps) = (
        t.colonne("courriel"),
        t.colonne("profil"),
        t.colonne("mot_de_passe_demo"),
    );
    let de = |profil: &str, rang: usize| {
        (0..profils.len())
            .filter(|i| profils[*i] == profil)
            .nth(rang)
    };
    let demandeurs = [de("compta", 0), de("direction", 1), de("direction", 2)];
    for (i, (objet, designation, quantite, prix)) in [
        (
            "Matériel de sciences pour les 4e",
            "Lot de verrerie de laboratoire",
            6,
            4_500,
        ),
        (
            "Ballons pour l'association sportive",
            "Ballon de handball",
            12,
            1_800,
        ),
        (
            "Livres pour le prix littéraire",
            "Roman en format poche",
            30,
            790,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let Some(c) = demandeurs[i] else {
            continue;
        };
        let session = ent
            .login(courriels[c], mdps[c], etab)
            .await
            .map_err(etape("connexion du demandeur"))?;
        if !ent
            .cg_demandes_a(etab, session.user_id, &session.role, &Default::default())
            .await
            .map_err(etape("mes demandes d'achat"))?
            .is_empty()
        {
            continue;
        }
        let d = ent
            .cg_creer_demande_a(
                etab,
                session.user_id,
                &session.role,
                &CreerDemandeBody {
                    objet: objet.into(),
                    justification: Some("Besoin du second trimestre.".into()),
                    lignes: vec![LigneDemandeBody {
                        designation: Some(designation.into()),
                        quantite,
                        pu_ht_centimes: Some(prix),
                        tva_bp: Some(2000),
                        compte_numero: Some("606400".into()),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                Utc::now(),
            )
            .await
            .map_err(etape("demande d'achat"))?;
        ent.cg_soumettre_demande_a(
            etab,
            session.user_id,
            &session.role,
            d.demande.id,
            &Default::default(),
            Utc::now(),
        )
        .await
        .map_err(etape("soumission de la demande d'achat"))?;
        r.demandes_achat += 1;
    }
    Ok(())
}

/// Un brouillon de grille tarifaire de l'année, à partir des articles types.
async fn grille(
    ent: &PgEnt,
    etab: Uuid,
    direction: Uuid,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    if !ent
        .grilles_for_actor(etab, direction, "direction", None)
        .await
        .map_err(etape("grilles"))?
        .is_empty()
    {
        return Ok(());
    }
    let modeles = ent
        .modeles_articles_for_actor(etab, direction, "direction")
        .await
        .map_err(etape("modèles d'articles"))?;
    let existants = ent
        .articles_qualifies_for_actor(etab, direction, "direction")
        .await
        .map_err(etape("articles"))?;
    let grille = ent
        .creer_grille_for_actor(
            etab,
            direction,
            "direction",
            &CreerGrilleBody {
                annee_scolaire: "2026-2027".into(),
                libelle: Some("Tarifs 2026-2027".into()),
                copier_de: None,
                reprendre_historique: None,
            },
        )
        .await
        .map_err(etape("grille tarifaire"))?;
    for (modele, montant) in modeles
        .iter()
        .take(5)
        .zip([168_000i64, 96_000, 4_500, 3_200, 12_000])
    {
        let article = match existants.iter().find(|a| a.code == modele.code) {
            Some(a) => a.id,
            None => {
                ent.article_depuis_modele_for_actor(
                    etab,
                    direction,
                    "direction",
                    &ArticleDepuisModeleBody {
                        modele_code: modele.code.clone(),
                        code: None,
                        libelle: None,
                        compte_produit: None,
                    },
                )
                .await
                .map_err(etape("article"))?
                .id
            }
        };
        let tarif = ent
            .ajouter_tarif_grille_for_actor(
                etab,
                direction,
                "direction",
                grille.id,
                &TarifGrilleBody {
                    article_id: article,
                    niveau: None,
                    regime: None,
                    classe_id: None,
                    mef_id: None,
                    site_id: None,
                    statut_apprenant: None,
                    qf_min_centimes: None,
                    qf_max_centimes: None,
                    montant_annuel_centimes: montant,
                    tarif_par_defaut: Some(true),
                },
            )
            .await;
        match tarif {
            Ok(_) => r.tarifs += 1,
            Err(e) => eprintln!("tarif non ajouté ({}) : {e}", modele.code),
        }
    }
    Ok(())
}

/// Une campagne d'admission ouverte avec ses places, et la réinscription des élèves présents.
async fn inscriptions(
    ent: &PgEnt,
    etab: Uuid,
    direction: Uuid,
    aujourd_hui: NaiveDate,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    if !ent
        .list_campagnes_for_actor(etab, direction, "direction")
        .await
        .map_err(etape("campagnes"))?
        .is_empty()
    {
        return Ok(());
    }
    let pieces = vec![
        PieceCampagneDto {
            code: "bulletins".into(),
            libelle: "Bulletins de l'année en cours".into(),
            obligatoire: true,
        },
        PieceCampagneDto {
            code: "justificatif_domicile".into(),
            libelle: "Justificatif de domicile".into(),
            obligatoire: true,
        },
    ];
    let niveaux: [(&str, i32); 3] = [("6EME", 110), ("2NDE", 105), ("1RE", 30)];
    for (nature, libelle) in [
        ("admission", "Admissions 2027-2028"),
        ("reinscription", "Réinscriptions 2027-2028"),
    ] {
        let campagne = ent
            .creer_campagne_for_actor(
                etab,
                direction,
                "direction",
                &CampagneBody {
                    nature: nature.into(),
                    libelle: libelle.into(),
                    annee_cible: "2027-2028".into(),
                    date_ouverture: Some(aujourd_hui - Duration::days(10)),
                    date_cloture: Some(aujourd_hui + Duration::days(90)),
                    message_famille: Some(
                        "Le secrétariat répond à vos questions au 02 00 00 00 00.".into(),
                    ),
                    niveaux: niveaux
                        .iter()
                        .map(|(code, capacite)| NiveauCampagneDto {
                            code: (*code).into(),
                            capacite: Some(*capacite),
                        })
                        .collect(),
                    pieces: pieces.clone(),
                    regles: None,
                    motif_modification: None,
                },
            )
            .await
            .map_err(etape("campagne"))?;
        match ent
            .ouvrir_campagne_for_actor(etab, direction, "direction", campagne.id)
            .await
        {
            Ok(o) => println!(
                "campagne « {libelle} » : {} dossier(s) préparé(s)",
                o.dossiers_prepares
            ),
            Err(e) => eprintln!("campagne « {libelle} » non ouverte : {e}"),
        }
        r.campagnes_inscription += 1;
    }
    Ok(())
}

/// Inclusion et suivi : des dossiers d'aménagement, puis des demandes d'élèves à la vie scolaire, à l'infirmerie et au
/// psychologue.
/// Les textes restent neutres : aucune situation personnelle n'est inventée.
async fn accompagnement(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    direction: Uuid,
    eleves: &[Eleve],
    aujourd_hui: NaiveDate,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    if !ent
        .inclusion_dossiers_for_actor(etab, direction, "direction", None, true)
        .await
        .map_err(etape("dossiers d'inclusion"))?
        .is_empty()
    {
        return Ok(());
    }
    for (i, piste) in ["pap", "pap", "ppre", "pap", "ppre"]
        .into_iter()
        .enumerate()
    {
        let Some(e) = eleves.get(17 + i * 53) else {
            break;
        };
        ent.inclusion_dossier_ouvrir_for_actor(
            etab,
            direction,
            "direction",
            OuvrirDossier {
                eleve_id: e.id,
                piste: piste.into(),
                echeance: Some(aujourd_hui + Duration::days(30 + i as i64 * 10)),
                besoin_id: None,
            },
        )
        .await
        .map_err(etape("dossier d'inclusion"))?;
        r.dossiers_inclusion += 1;
    }
    for i in 0..2 {
        let Some(e) = eleves.get(29 + i * 61) else {
            break;
        };
        ent.inclusion_besoin_signaler_for_actor(
            etab,
            direction,
            "direction",
            NouveauBesoin {
                eleve_id: e.id,
                texte: "Difficultés à copier au tableau : à regarder avec la famille (exemple de démonstration).".into(),
            },
        )
        .await
        .map_err(etape("besoin signalé"))?;
    }

    let t = jeu
        .tables
        .get("14_comptes")
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (courriels, profils, mdps) = (
        t.colonne("courriel"),
        t.colonne("profil"),
        t.colonne("mot_de_passe_demo"),
    );
    let comptes = |profil: &str| {
        (0..profils.len())
            .filter(|i| profils[*i] == profil)
            .collect::<Vec<usize>>()
    };
    let lyceens_et_collegiens = comptes("eleve");
    for (i, (vers, message)) in [
        (
            "cpe",
            "J'aimerais un rendez-vous au sujet de mon emploi du temps.",
        ),
        (
            "infirmerie",
            "Est-ce que je peux passer à l'infirmerie pour poser une question ?",
        ),
        (
            "psy",
            "Je voudrais parler de mon orientation avec quelqu'un.",
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let Some(&c) = lyceens_et_collegiens.get(7 + i * 41) else {
            break;
        };
        let session = ent
            .login(courriels[c], mdps[c], etab)
            .await
            .map_err(etape("connexion de l'élève"))?;
        match ent
            .demande_emettre(
                etab,
                session.user_id,
                &session.role,
                vers,
                None,
                false,
                Some(message),
            )
            .await
        {
            Ok(_) => r.demandes_eleves += 1,
            Err(e) => eprintln!("demande d'élève non envoyée : {e}"),
        }
    }
    Ok(())
}

/// Les AESH du jeu accompagnent quelques élèves (classes du collège), par le service d'inclusion : sans eux, la démo
/// ne montre ni le partage d'un sujet adapté, ni l'écran de l'accompagnant. Rejouable.
async fn accompagnants(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    direction: Uuid,
    reels: &BTreeMap<String, Uuid>,
    aujourd_hui: NaiveDate,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    if !ent
        .inclusion_accompagnements_for_actor(etab, direction, "direction", None, false)
        .await
        .map_err(etape("accompagnements"))?
        .is_empty()
    {
        return Ok(());
    }
    let (Some(personnels), Some(comptes), Some(eleves)) = (
        jeu.tables.get("07_personnels"),
        jeu.tables.get("14_comptes"),
        jeu.tables.get("11_eleves"),
    ) else {
        return Ok(());
    };
    let (p_id, p_fonction) = (personnels.colonne("id"), personnels.colonne("fonction"));
    let (c_sujet, courriels, mdps) = (
        comptes.colonne("sujet_id"),
        comptes.colonne("courriel"),
        comptes.colonne("mot_de_passe_demo"),
    );
    let (e_id, e_classe) = (eleves.colonne("id"), eleves.colonne("classe"));
    let aesh = (0..p_id.len()).filter(|&i| p_fonction[i] == "AESH");
    for (i, classes) in aesh.zip([["2A", "2A", "5C"], ["6A", "6A", "3B"]]) {
        let Some(c) = (0..c_sujet.len()).find(|&k| c_sujet[k] == p_id[i]) else {
            continue;
        };
        let user = ent
            .login(courriels[c], mdps[c], etab)
            .await
            .map_err(etape("connexion de l'AESH"))?
            .user_id;
        let Some(agent) = ent
            .agent_du_compte(etab, user, aujourd_hui)
            .await
            .map_err(etape("agent AESH"))?
        else {
            continue;
        };
        for (rang, classe) in classes.into_iter().enumerate() {
            // Le rang évite de reprendre deux fois le même élève d'une classe.
            let Some(eleve) = (0..e_id.len())
                .filter(|&k| e_classe[k] == classe)
                .nth(rang)
                .and_then(|k| reels.get(e_id[k]).copied())
            else {
                continue;
            };
            let a = AffecterAccompagnant {
                eleve_id: eleve,
                agent_id: agent.agent_id,
                type_accompagnement: "mutualisee".into(),
                minutes_notifiees: 360,
                du: None,
                temporaire: false,
            };
            match ent
                .inclusion_accompagnement_affecter_for_actor(etab, direction, "direction", a)
                .await
            {
                Ok(_) => r.accompagnants_affectes += 1,
                Err(e) => eprintln!("accompagnement non affecté : {e}"),
            }
        }
    }
    Ok(())
}

/// Session du premier compte du jeu ayant ce profil.
async fn session_de(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    profil: &str,
    rang: usize,
) -> Result<Option<(Uuid, String)>, ErreurDemo> {
    let t = jeu
        .tables
        .get("14_comptes")
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (courriels, profils, mdps) = (
        t.colonne("courriel"),
        t.colonne("profil"),
        t.colonne("mot_de_passe_demo"),
    );
    let Some(i) = (0..profils.len())
        .filter(|i| profils[*i] == profil)
        .nth(rang)
    else {
        return Ok(None);
    };
    let s = ent
        .login(courriels[i], mdps[i], etab)
        .await
        .map_err(etape("connexion d'un compte"))?;
    Ok(Some((s.user_id, s.role)))
}

/// Un relevé de banque de démonstration : les virements des familles se rapprochent seuls, le reste attend la comptabilité.
async fn tresorerie(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    let Some((compta, role)) = session_de(ent, jeu, etab, "compta", 0).await? else {
        return Ok(());
    };
    let Some(compte) = ent
        .cg_comptes_bancaires_a(etab, compta, &role)
        .await
        .map_err(etape("comptes bancaires"))?
        .into_iter()
        .next()
    else {
        return Ok(());
    };
    if !ent
        .cg_mouvements_a(etab, compta, &role, compte.id, None)
        .await
        .map_err(etape("mouvements bancaires"))?
        .is_empty()
    {
        return Ok(());
    }
    // Solde au 1er septembre : celui du point de départ du compte (250 000 €).
    let releve = "#solde_initial;250000,00\n\
        #solde_final;388951,60\n\
        date;libelle;montant\n\
        2026-09-15;VIR FAMILLES SCOLARITE SEPTEMBRE (demo);42000,00\n\
        2026-09-30;FRAIS DE TENUE DE COMPTE (demo);-24,20\n\
        2026-10-15;VIR FAMILLES SCOLARITE OCTOBRE (demo);42000,00\n\
        2026-10-31;VIR SALAIRES OGEC OCTOBRE (demo);-18500,00\n\
        2026-11-15;VIR FAMILLES SCOLARITE NOVEMBRE (demo);42000,00\n\
        2026-11-28;PRLV ENERGIE (demo);-3184,20\n\
        2026-12-15;VIR FAMILLES SCOLARITE DECEMBRE (demo);42000,00\n\
        2026-12-16;PRLV RESTAURATION (demo);-7340,00\n";
    let maintenant = Utc::now();
    let lu = ent
        .cg_importer_releve_a(
            etab,
            compta,
            &role,
            compte.id,
            &ImporterReleveBody {
                format: "csv".into(),
                contenu: releve.into(),
            },
            maintenant,
        )
        .await
        .map_err(etape("relevé bancaire"))?;
    r.mouvements_bancaires = lu.nb_nouveaux as usize;
    ent.cg_rapprocher_auto_a(etab, compta, &role, compte.id, maintenant)
        .await
        .map_err(etape("rapprochement automatique"))?;
    Ok(())
}

/// Le lot de prélèvements du mois prochain, en brouillon. Le compte du créancier n'est utilisable que 24 h après sa validation :
/// la préparation est datée de dans deux jours.
async fn lot_de_prelevements(
    ent: &PgEnt,
    etab: Uuid,
    direction: Uuid,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    if ent
        .lots_for_actor(etab, direction, "direction")
        .await
        .map_err(etape("lots de prélèvements"))?
        .iter()
        .any(|l| l.statut != "annule")
    {
        return Ok(());
    }
    // Un prélèvement n'entre au lot qu'après une pré-notification prouvée : la démo les prépare et atteste une douzaine de
    // remises par courrier, les autres restent « à remettre ».
    let aujourd_hui = Utc::now().date_naive();
    ent.preparer_prenotifications(etab, direction, "direction", None, aujourd_hui, Utc::now())
        .await
        .map_err(etape("pré-notifications"))?;
    let a_remettre = ent
        .prenotifications_for_actor(etab, direction, "direction", None)
        .await
        .map_err(etape("pré-notifications à remettre"))?;
    for (i, p) in a_remettre
        .iter()
        .filter(|p| p.statut == "a_remettre")
        .take(12)
        .enumerate()
    {
        let body = RemiseCourrierBody {
            jour: aujourd_hui,
            reference: format!("COURRIER-DEMO-{:02}", i + 1),
        };
        if let Err(e) = ent
            .remise_courrier(etab, direction, "direction", p.id, &body, aujourd_hui)
            .await
        {
            eprintln!("remise par courrier non attestée : {e}");
        }
    }
    let maintenant = Utc::now() + Duration::days(2);
    let jour = maintenant.date_naive();
    let mois = (jour + Duration::days(25)).format("%Y-%m").to_string();
    let body = PreparerLotBody { mois, serie: None , exclure_foyers: vec![]};
    match ent
        .preparer_lot(etab, direction, "direction", &body, jour, maintenant)
        .await
    {
        Ok(_) => r.lots_prelevement = 1,
        Err(e) => eprintln!("lot de prélèvements non préparé : {e}"),
    }
    Ok(())
}

/// Les cercles de suivi n'ont aucun membre par défaut (réglage de l'établissement). La démo compose les cercles psy et
/// protection, puis deux professeurs signalent une préoccupation.
async fn signalements(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    direction: Uuid,
    eleves: &[Eleve],
    aujourd_hui: NaiveDate,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    let Some((prof, role_prof)) = session_de(ent, jeu, etab, "prof", 0).await? else {
        return Ok(());
    };
    if !ent
        .preoccupations_mes_statuts(etab, prof, &role_prof)
        .await
        .map_err(etape("signalements du professeur"))?
        .is_empty()
    {
        return Ok(());
    }
    composer_les_cercles(ent, jeu, etab, direction, aujourd_hui).await?;
    for (rang, rang_eleve, cercle, texte) in [
        (
            0,
            41,
            "psy",
            "Élève très en retrait depuis la rentrée de novembre (exemple de démonstration).",
        ),
        (
            1,
            113,
            "protection",
            "Fatigue et absences répétées le lundi matin (exemple de démonstration).",
        ),
    ] {
        let Some((qui, role)) = session_de(ent, jeu, etab, "prof", rang).await? else {
            break;
        };
        let Some(e) = eleves.get(rang_eleve) else {
            break;
        };
        match ent
            .preoccupation_signaler(
                etab, qui, &role, e.id, "direct", None, cercle, None, false, texte,
            )
            .await
        {
            Ok(_) => r.signalements += 1,
            Err(err) => eprintln!("signalement non envoyé : {err}"),
        }
    }
    Ok(())
}

async fn composer_les_cercles(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    direction: Uuid,
    aujourd_hui: NaiveDate,
) -> Result<(), ErreurDemo> {
    role_de_demo(
        ent,
        jeu,
        etab,
        direction,
        "Composition des cercles de suivi",
        &[
            Action::SuiviCerclesGerer,
            Action::SuiviCelluleProtectionGerer,
        ],
    )
    .await?;
    for (profil, cercle, role_cercle) in [
        ("psy", "psy", "titulaire"),
        ("cpe", "protection", "titulaire"),
        ("infirmerie", "protection", "delegue"),
    ] {
        let Some((user, _)) = session_de(ent, jeu, etab, profil, 0).await? else {
            continue;
        };
        let Some(agent) = ent
            .agent_du_compte(etab, user, aujourd_hui)
            .await
            .map_err(etape("fiche agent"))?
        else {
            eprintln!("cercle {cercle} : le compte « {profil} » n'a pas de fiche agent");
            continue;
        };
        if let Err(e) = ent
            .suivi_cercle_ajouter(
                etab,
                direction,
                "direction",
                cercle,
                agent.agent_id,
                role_cercle,
            )
            .await
        {
            eprintln!("cercle {cercle} : {e}");
        }
    }
    Ok(())
}

/// Attribue à `beneficiaire` un rôle de démonstration portant ces droits d'établissement (créé au besoin). Les rôles se
/// créent et s'attribuent par l'administrateur.
async fn role_de_demo(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    beneficiaire: Uuid,
    nom: &'static str,
    actions: &[Action],
) -> Result<(), ErreurDemo> {
    let Some((admin, _)) = session_de(ent, jeu, etab, "admin", 0).await? else {
        return Ok(());
    };
    let roles = ent
        .list_roles_for_actor(etab, admin, "admin")
        .await
        .map_err(etape("rôles"))?;
    let role = match roles.iter().find(|r| r.nom == nom) {
        Some(r) => r.id,
        None => {
            let droits = actions
                .iter()
                .map(|action| Droit {
                    action: *action,
                    portee: Portee::Etablissement,
                    cibles: vec![],
                })
                .collect();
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
            .map_err(etape("rôle de démonstration"))?
            .id
        }
    };
    // Déjà attribué : refus de chevauchement, sans conséquence au rejeu.
    let _ = ent
        .attribuer_role_for_actor(etab, admin, "admin", role, beneficiaire, None)
        .await;
    Ok(())
}

/// Compte du délégué à la protection des données (fictif) : retrouvé par sa fonction dans le fichier des personnels.
async fn session_du_dpo(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
) -> Result<Option<(Uuid, String)>, ErreurDemo> {
    let pers = jeu
        .tables
        .get("07_personnels")
        .ok_or(ErreurDemo::Lecture("07_personnels".into()))?;
    let comptes = jeu
        .tables
        .get("14_comptes")
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (ids, fonctions) = (pers.colonne("id"), pers.colonne("fonction"));
    let (sujets, courriels, mdps) = (
        comptes.colonne("sujet_id"),
        comptes.colonne("courriel"),
        comptes.colonne("mot_de_passe_demo"),
    );
    let Some(i) = fonctions
        .iter()
        .position(|f| f.contains("protection des données"))
        .and_then(|i| sujets.iter().position(|s| *s == ids[i]))
    else {
        return Ok(None);
    };
    let s = ent
        .login(courriels[i], mdps[i], etab)
        .await
        .map_err(etape("connexion du DPO"))?;
    Ok(Some((s.user_id, s.role)))
}

/// Le niveau 1 du suivi social (veille, fonds social, aides aux familles) reste fermé tant que l'avis écrit du DPO n'est
/// pas attesté. La démo dépose un avis fictif, le DPO l'atteste, la direction active le niveau et compose la cellule de
/// veille.
async fn niveau_de_coordination(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    direction: Uuid,
    aujourd_hui: NaiveDate,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    role_de_demo(
        ent,
        jeu,
        etab,
        direction,
        "Activation du suivi social",
        &[Action::SuiviNiveauLire, Action::SuiviNiveauGerer],
    )
    .await?;
    if ent
        .suivi_niveaux_lire(etab, direction, "direction")
        .await
        .map_err(etape("niveaux du suivi"))?
        .iter()
        .any(|n| n.niveau == "n1" && n.actif)
    {
        return Ok(());
    }
    let Some((dpo, role_dpo)) = session_du_dpo(ent, jeu, etab).await? else {
        return Ok(());
    };
    role_de_demo(
        ent,
        jeu,
        etab,
        dpo,
        "Attestation du suivi social (DPO)",
        &[Action::SuiviNiveauLire, Action::SuiviNiveauAttester],
    )
    .await?;
    let Some((compta, role_compta)) = session_de(ent, jeu, etab, "compta", 0).await? else {
        return Ok(());
    };
    // Le seul dépôt de pièce disponible sans dossier métier est celui des justificatifs comptables.
    let avis = ent_pdf::rendre_lignes(
        ent_pdf::Meta {
            titre: "Avis du DPO (démonstration)".into(),
            auteur: "ENT démo".into(),
            creation: None,
        },
        "Document fictif",
        &[
            "Avis du délégué à la protection des données (démonstration)".to_string(),
            "Document fictif, sans valeur : suivi social de niveau 1 (coordination).".to_string(),
        ],
    );
    let piece = ent
        .cg_deposer_justificatif_a(
            etab,
            compta,
            &role_compta,
            "avis-dpo-demo.pdf",
            avis,
            Utc::now(),
        )
        .await
        .map_err(etape("avis du DPO"))?;
    ent.suivi_niveau_attester(etab, dpo, &role_dpo, "n1", piece.objet_id, None)
        .await
        .map_err(etape("attestation du DPO"))?;
    ent.suivi_niveau_gerer(
        etab,
        direction,
        "direction",
        "n1",
        true,
        Some("Démonstration : avis fictif du DPO"),
    )
    .await
    .map_err(etape("activation du niveau 1"))?;
    r.niveau_suivi_active = 1;
    for (profil, role_cercle) in [
        ("cpe", "titulaire"),
        ("direction", "membre"),
        ("psy", "membre"),
        ("infirmerie", "membre"),
    ] {
        let Some((user, _)) = session_de(ent, jeu, etab, profil, 0).await? else {
            continue;
        };
        let Some(agent) = ent
            .agent_du_compte(etab, user, aujourd_hui)
            .await
            .map_err(etape("fiche agent"))?
        else {
            continue;
        };
        if let Err(e) = ent
            .suivi_cercle_ajouter(
                etab,
                direction,
                "direction",
                "veille",
                agent.agent_id,
                role_cercle,
            )
            .await
        {
            eprintln!("cercle veille : {e}");
        }
    }
    Ok(())
}

/// Quelques gestes de vie scolaire : des observations et des objets confisqués saisis par le CPE, et une punition contestée
/// par une famille. Les exclusions de cours naissent d'un appel et ne sont pas chargées.
async fn discipline_au_quotidien(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    reels: &BTreeMap<String, Uuid>,
    eleves: &[Eleve],
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    let Some((cpe, role_cpe)) = session_de(ent, jeu, etab, "cpe", 0).await? else {
        return Ok(());
    };
    let Some(premier) = eleves.get(5) else {
        return Ok(());
    };
    if !ent
        .discipline_observations_eleve_for_actor(etab, cpe, &role_cpe, premier.id)
        .await
        .map_err(etape("observations"))?
        .is_empty()
    {
        return Ok(());
    }
    for (rang, sens, texte, visible) in [
        (
            5,
            SensObservation::Positive,
            "A aidé une camarade à rattraper son cours.",
            true,
        ),
        (
            38,
            SensObservation::Positive,
            "Participation remarquée depuis la rentrée.",
            true,
        ),
        (
            77,
            SensObservation::Negative,
            "Trois oublis de matériel cette semaine.",
            true,
        ),
        (
            121,
            SensObservation::Negative,
            "Agitation répétée en permanence.",
            false,
        ),
    ] {
        let Some(e) = eleves.get(rang) else {
            continue;
        };
        match ent
            .discipline_observer_for_actor(
                etab,
                cpe,
                &role_cpe,
                &[e.id],
                sens,
                None,
                texte,
                Some(visible),
                None,
                Origine::Ecran,
            )
            .await
        {
            Ok(v) => r.observations += v.len(),
            Err(err) => eprintln!("observation refusée : {err}"),
        }
    }
    for (rang, objet, remise) in [
        (12, ObjetConfisque::Telephone, RemisePrevue::EleveFinJournee),
        (64, ObjetConfisque::Telephone, RemisePrevue::Famille),
        (
            150,
            ObjetConfisque::Ecouteurs,
            RemisePrevue::EleveFinJournee,
        ),
    ] {
        let Some(e) = eleves.get(rang) else {
            continue;
        };
        match ent
            .discipline_confisquer_for_actor(
                etab,
                cpe,
                &role_cpe,
                e.id,
                objet,
                None,
                remise,
                None,
                Origine::Ecran,
            )
            .await
        {
            Ok(_) => r.confiscations += 1,
            Err(err) => eprintln!("confiscation refusée : {err}"),
        }
    }
    contester_des_punitions(ent, jeu, etab, (cpe, &role_cpe), reels, r).await
}

/// Deux familles contestent la punition de leur enfant : la direction a des réponses à rendre.
async fn contester_des_punitions(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    cpe: (Uuid, &str),
    reels: &BTreeMap<String, Uuid>,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    let liens = jeu
        .tables
        .get("12_liens_responsables")
        .ok_or(ErreurDemo::Lecture("12_liens_responsables".into()))?;
    let comptes = jeu
        .tables
        .get("14_comptes")
        .ok_or(ErreurDemo::Lecture("14_comptes".into()))?;
    let (responsables, enfants) = (liens.colonne("responsable_id"), liens.colonne("eleve_id"));
    let (sujets, courriels, mdps) = (
        comptes.colonne("sujet_id"),
        comptes.colonne("courriel"),
        comptes.colonne("mot_de_passe_demo"),
    );
    let compte: HashMap<&str, usize> = sujets.iter().enumerate().map(|(i, s)| (*s, i)).collect();
    // Les punitions datent du chargement de la vie scolaire : on parcourt les familles jusqu'à en trouver deux.
    for (responsable, enfant) in responsables.iter().zip(&enfants).take(400) {
        if r.contestations >= 2 {
            break;
        }
        let (Some(&i), Some(&eleve)) = (compte.get(responsable), reels.get(*enfant)) else {
            continue;
        };
        let donnees = ent
            .discipline_punitions_eleve_for_actor(etab, cpe.0, cpe.1, eleve)
            .await
            .map_err(etape("punitions"))?;
        if !donnees.is_empty() {
            let session = ent
                .login(courriels[i], mdps[i], etab)
                .await
                .map_err(etape("connexion d'une famille"))?;
            let punitions = ent
                .discipline_punitions_famille_for_actor(etab, session.user_id, &session.role, eleve)
                .await
                .unwrap_or_default();
            if let Some(p) = punitions.iter().find(|p| p.contestable) {
                match ent
                    .discipline_contester_punition_for_actor(
                        etab,
                        session.user_id,
                        &session.role,
                        p.id,
                        "Notre enfant dit ne pas avoir été à l'origine des faits (démonstration).",
                    )
                    .await
                {
                    Ok(_) => r.contestations += 1,
                    Err(err) => eprintln!("contestation refusée : {err}"),
                }
            }
        }
    }
    Ok(())
}

/// Des menus publiés pour les jours de classe à venir : sans eux, les familles et le self n'ont rien à montrer.
async fn menus_de_cantine(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    direction: Uuid,
    aujourd_hui: NaiveDate,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    if !ent
        .plats_lister_for_actor(etab, "direction", false)
        .await
        .map_err(etape("plats"))?
        .is_empty()
    {
        return Ok(());
    }
    let Some(midi) = ent
        .formules_lister(etab)
        .await
        .map_err(etape("formules"))?
        .first()
        .map(|f| f.activite_id)
    else {
        return Ok(());
    };
    use CategoriePlat::{Accompagnement, Dessert, Entree, Laitage, Plat};
    let carte: [(CategoriePlat, &str, bool, &[Allergene]); 15] = [
        (Entree, "Carottes râpées", true, &[]),
        (Entree, "Salade de tomates", true, &[]),
        (Entree, "Potage de légumes", true, &[Allergene::Celeri]),
        (Entree, "Œufs mimosa", true, &[Allergene::Oeufs]),
        (Plat, "Poulet rôti", false, &[]),
        (
            Plat,
            "Filet de colin au citron",
            false,
            &[Allergene::Poisson],
        ),
        (
            Plat,
            "Lasagnes aux légumes",
            true,
            &[Allergene::Gluten, Allergene::Lait],
        ),
        (Plat, "Chili végétarien", true, &[]),
        (Accompagnement, "Riz pilaf", true, &[]),
        (Accompagnement, "Haricots verts", true, &[]),
        (Accompagnement, "Purée maison", true, &[Allergene::Lait]),
        (Laitage, "Yaourt nature", true, &[Allergene::Lait]),
        (Laitage, "Comté", true, &[Allergene::Lait]),
        (Dessert, "Compote de pommes", true, &[]),
        (
            Dessert,
            "Gâteau au chocolat",
            true,
            &[Allergene::Gluten, Allergene::Oeufs, Allergene::Lait],
        ),
    ];
    let mut plats: Vec<(CategoriePlat, Uuid)> = Vec::new();
    for (categorie, libelle, vegetarien, presents) in carte {
        let id = ent
            .plat_creer_for_actor(
                etab,
                "direction",
                PlatSaisi {
                    libelle: libelle.into(),
                    categorie,
                    vegetarien,
                    origine_viande: (libelle == "Poulet rôti").then(|| "France".into()),
                    de_saison: categorie == Entree,
                },
            )
            .await
            .map_err(etape("plat"))?;
        let allergenes: Vec<(Allergene, PresenceAllergene)> = Allergene::TOUS
            .into_iter()
            .map(|a| {
                let presence = if presents.contains(&a) {
                    PresenceAllergene::Present
                } else {
                    PresenceAllergene::Absent
                };
                (a, presence)
            })
            .collect();
        ent.plat_allergenes_poser_for_actor(etab, "direction", id, &allergenes)
            .await
            .map_err(etape("allergènes"))?;
        plats.push((categorie, id));
    }
    let de = |c: CategoriePlat, rang: usize| {
        let liste: Vec<Uuid> = plats.iter().filter(|p| p.0 == c).map(|p| p.1).collect();
        liste[rang % liste.len()]
    };
    // Les jours de classe du calendrier de démonstration : pas de menu pendant les vacances ni les jours fériés.
    let calendrier = jeu
        .tables
        .get("02b_calendrier")
        .ok_or(ErreurDemo::Lecture("02b_calendrier".into()))?;
    let jours: Vec<NaiveDate> = calendrier
        .colonne("jour")
        .iter()
        .zip(calendrier.colonne("ouvre").iter())
        .filter(|(_, ouvre)| **ouvre == "1")
        .filter_map(|(j, _)| j.parse().ok())
        .filter(|j: &NaiveDate| {
            *j >= aujourd_hui
                && matches!(
                    j.weekday(),
                    Weekday::Mon | Weekday::Tue | Weekday::Thu | Weekday::Fri
                )
        })
        .take(8)
        .collect();
    for (rang, jour) in jours.into_iter().enumerate() {
        let lignes: Vec<LigneMenuSaisie> = [Entree, Plat, Accompagnement, Laitage, Dessert]
            .into_iter()
            .map(|c| LigneMenuSaisie {
                option: None,
                plat_id: de(c, rang),
            })
            .collect();
        let (menu, _) = ent
            .menu_brouillon_poser_for_actor(etab, "direction", midi, jour, &lignes)
            .await
            .map_err(etape("menu"))?;
        ent.menu_publier_for_actor(etab, "direction", direction, menu, None)
            .await
            .map_err(etape("publication du menu"))?;
        r.menus_cantine += 1;
    }
    Ok(())
}

/// Le budget du fonds social de l'année et deux situations suivies par la cellule de veille (niveau 1 ouvert).
async fn fonds_et_veille(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    direction: Uuid,
    eleves: &[Eleve],
    aujourd_hui: NaiveDate,
    r: &mut RapportServices,
) -> Result<(), ErreurDemo> {
    if !ent
        .suivi_niveaux_lire(etab, direction, "direction")
        .await
        .map_err(etape("niveaux du suivi"))?
        .iter()
        .any(|n| n.niveau == "n1" && n.actif)
    {
        return Ok(());
    }
    role_de_demo(
        ent,
        jeu,
        etab,
        direction,
        "Fonds social",
        &[Action::SuiviFondsGerer],
    )
    .await?;
    if ent
        .so6_budget(etab, direction, "direction")
        .await
        .map_err(etape("budget du fonds social"))?
        .is_empty()
    {
        let annee = if aujourd_hui.month() >= 9 {
            aujourd_hui.year()
        } else {
            aujourd_hui.year() - 1
        };
        ent.so6_exercice_creer(etab, direction, "direction", annee, 400_000, 250_000)
            .await
            .map_err(etape("exercice du fonds social"))?;
        r.exercice_fonds_social = 1;
    }
    let Some((cpe, role_cpe)) = session_de(ent, jeu, etab, "cpe", 0).await? else {
        return Ok(());
    };
    role_de_demo(
        ent,
        jeu,
        etab,
        cpe,
        "Cellule de veille",
        &[Action::SuiviVeilleInscrire],
    )
    .await?;
    for (rang, motif) in [(11, "assiduite"), (23, "resultats")] {
        let Some(e) = eleves.get(rang) else {
            continue;
        };
        match ent
            .so7_inscrire(etab, cpe, &role_cpe, e.id, motif, None)
            .await
        {
            Ok(_) => r.situations_veille += 1,
            // Déjà suivi à un chargement précédent.
            Err(e) => eprintln!("veille : {e}"),
        }
    }
    Ok(())
}
