//! Socle 39, lot ST1 (b) : dossier de stage, horaires, activités, exigences, contrôles, transitions et
//! journal (`docs/socles/39_STAGES.md` §8.1, §12.3, §12.4). Contre la base locale de labo ; sans
//! `ENT_DATABASE_URL`, les scénarios sont ignorés.

use super::*;
use chrono::NaiveDate;
use domain_eleve::{CreerEntreprise, DomainError, StageErreur};
use ent_types::stages::*;
use uuid::Uuid;

pub(crate) async fn labo() -> Option<(PgEnt, LaboCast, sqlx::PgPool)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    let cast = ent.seed_labo_cast().await.expect("seed cast");
    let pool = sqlx::PgPool::connect(&url).await.expect("pool");
    Some((ent, cast, pool))
}

fn est_refus<T: std::fmt::Debug>(r: &Result<T, EntDbError>, motif: StageErreur) -> bool {
    matches!(r, Err(EntDbError::Refus(_, m)) if *m == motif.message())
        || matches!(r, Err(EntDbError::Domain(DomainError::Stage(e))) if *e == motif)
}

pub(crate) fn d(a: i32, m: u32, j: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, j).unwrap()
}

/// Année scolaire lointaine et une classe, pour des périodes qui ne touchent pas l'année courante.
async fn annee_et_classe(pool: &sqlx::PgPool, etab: Uuid) -> (Uuid, Uuid) {
    let (annee, classe) = (Uuid::new_v4(), Uuid::new_v4());
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin, courante) VALUES ($1,$2,'2098-2099',DATE '2098-09-01',DATE '2099-08-31',false)")
        .bind(annee)
        .bind(etab)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle) VALUES ($1,$2,$3,'3A','3e A')")
        .bind(classe)
        .bind(etab)
        .bind(annee)
        .execute(pool)
        .await
        .unwrap();
    (annee, classe)
}

async fn organisme(ent: &PgEnt, cast: &LaboCast) -> Uuid {
    ent.creer_entreprise_for_actor(
        "administratif",
        CreerEntreprise {
            etablissement_id: cast.etablissement_id,
            raison_sociale: "Ollivander".into(),
            siret: None,
            adresse: "Chemin de Traverse".into(),
            actor_user_id: cast.administratif.user_id,
        },
    )
    .await
    .expect("organisme")
    .id
}

pub(crate) struct Decor {
    pub(crate) periode: Uuid,
    pub(crate) organisme: Uuid,
    pub(crate) site: Uuid,
    pub(crate) tuteur: Uuid,
    pub(crate) referent: Uuid,
}

pub(crate) fn plage(h1: u16, h2: u16) -> PlageStageDto {
    PlageStageDto {
        debut_min: h1 * 60,
        fin_min: h2 * 60,
    }
}

pub(crate) fn semaine(plages: Vec<PlageStageDto>) -> Vec<JourTypeDto> {
    (1..=5)
        .map(|j| JourTypeDto {
            jour_semaine: j,
            plages: plages.clone(),
        })
        .collect()
}

/// Dispositif activé, assurance (ou non), année, période publiée, organisme avec site et tuteur, référent,
/// élève Léa née en 2012 (14 ans pendant le stage).
pub(crate) async fn decor(
    ent: &PgEnt,
    cast: &LaboCast,
    pool: &sqlx::PgPool,
    assurance: bool,
) -> Decor {
    let etab = cast.etablissement_id;
    let (dir, adm) = (cast.direction.user_id, cast.administratif.user_id);
    ent.activer_dispositif_stage_for_actor(etab, dir, "direction", "observation_college", true)
        .await
        .unwrap();
    if assurance {
        ent.modifier_parametres_stage_for_actor(
            etab,
            dir,
            "direction",
            ModifierParametresStageBody {
                assurance: Some(Some(AssuranceBody {
                    assureur_nom: "MAE".into(),
                    contrat: "C-42".into(),
                })),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    }
    let (annee, classe) = annee_et_classe(pool, etab).await;
    let p = ent
        .creer_periode_stage_for_actor(
            etab,
            dir,
            "direction",
            CreerPeriodeStageBody {
                annee_id: annee,
                dispositif_code: "observation_college".into(),
                libelle: "Stage de 3e".into(),
                du: d(2098, 12, 8),
                au: d(2098, 12, 12),
                individuelle: false,
                motif: None,
                publics: vec![PublicPeriodeDto {
                    classe_id: Some(classe),
                    ..Default::default()
                }],
            },
        )
        .await
        .unwrap();
    ent.publier_periode_stage_for_actor(etab, dir, "direction", p.id, p.version)
        .await
        .unwrap();
    let organisme = organisme(ent, cast).await;
    let s = ent
        .creer_site_stage_for_actor(
            etab,
            adm,
            "administratif",
            organisme,
            SiteStageBody {
                version: None,
                libelle: "Boutique".into(),
                adresse_ligne1: "1 Chemin de Traverse".into(),
                adresse_ligne2: None,
                code_postal: "75005".into(),
                commune: "Paris".into(),
                pays: None,
            },
        )
        .await
        .unwrap();
    let c = ent
        .creer_contact_stage_for_actor(
            etab,
            adm,
            "administratif",
            organisme,
            ContactStageBody {
                version: None,
                nom: "Weasley".into(),
                prenom: "Fred".into(),
                fonction: None,
                email: Some("fred@wwws.example".into()),
                telephone: None,
                est_tuteur: true,
                est_signataire: false,
                est_rh: false,
            },
        )
        .await
        .unwrap();
    let referent = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom) VALUES ($1, $2, 'Flitwick')")
        .bind(referent)
        .bind(etab)
        .execute(pool)
        .await
        .unwrap();
    // L'identité de l'élève ne s'écrit pas directement : la projection de labo est ouverte le temps de la mise en place.
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('ent.identite_projection', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_eleve SET date_naissance = DATE '2084-03-10' WHERE id = $1")
        .bind(cast.eleve_lea_id)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    Decor {
        periode: p.id,
        organisme,
        site: s.id,
        tuteur: c.id,
        referent,
    }
}

pub(crate) fn corps_creation(cast: &LaboCast, dec: &Decor) -> CreerStageBody {
    CreerStageBody {
        eleve_id: cast.eleve_lea_id,
        periode_id: Some(dec.periode),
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
    }
}

pub(crate) fn corps_fiche(version: i32, dec: &Decor) -> ModifierStageBody {
    ModifierStageBody {
        version,
        periode_id: Some(dec.periode),
        entreprise_id: Some(dec.organisme),
        site_id: Some(dec.site),
        tuteur_contact_id: Some(dec.tuteur),
        signataire_contact_id: None,
        referent_personne_id: Some(dec.referent),
        du: Some(d(2098, 12, 8)),
        au: Some(d(2098, 12, 12)),
        suivi_mode: Some("sur_site".into()),
        travaux_reglementes: false,
    }
}

fn statut<'a>(s: &'a StageDto, code: &str) -> &'a str {
    &s.exigences.iter().find(|e| e.code == code).unwrap().statut
}

/// Cycle complet : recherche, trouvé, préparation, horaires contrôlés selon l'âge, soumission
/// refusée tant que des exigences manquent, validation, renvoi avec motif, correction, annulation.
#[tokio::test]
async fn st1b_dossier_cycle_complet_horaires_exigences_et_journal() {
    let Some((ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let adm = cast.administratif.user_id;
    let dec = decor(&ent, &cast, &pool, false).await;

    // Droits : le professeur ne crée pas, ne lit pas à l'échelle de l'établissement.
    let r = ent
        .creer_dossier_stage_for_actor(etab, cast.prof.user_id, "prof", corps_creation(&cast, &dec))
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");
    let r = ent
        .dossiers_stage_for_actor(
            etab,
            cast.prof.user_id,
            "prof",
            &FiltreStagesDossiers::default(),
        )
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");

    // Référents proposables : lisibles du secrétariat, pas du professeur ; aucun compte hors personnel.
    let ref_ok = ent
        .referents_stage_for_actor(etab, adm, "administratif")
        .await
        .unwrap();
    assert!(ref_ok
        .iter()
        .all(|r| ["prof", "cpe", "direction", "administratif"].contains(&r.role.as_str())));
    let r = ent
        .referents_stage_for_actor(etab, cast.prof.user_id, "prof")
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");

    // Création : « en recherche », dispositif déduit de la période, élève inconnu refusé.
    let mut inconnu = corps_creation(&cast, &dec);
    inconnu.eleve_id = Uuid::new_v4();
    let r = ent
        .creer_dossier_stage_for_actor(etab, adm, "administratif", inconnu)
        .await;
    assert!(
        matches!(r, Err(EntDbError::Domain(DomainError::NotFound))),
        "{r:?}"
    );
    let mut faux = corps_creation(&cast, &dec);
    faux.dispositif_code = Some("seconde_gt".into());
    let r = ent
        .creer_dossier_stage_for_actor(etab, adm, "administratif", faux)
        .await;
    assert!(est_refus(&r, StageErreur::StageIncoherent), "{r:?}");
    let s = ent
        .creer_dossier_stage_for_actor(etab, adm, "administratif", corps_creation(&cast, &dec))
        .await
        .unwrap();
    assert_eq!(
        (s.etat.as_str(), s.dispositif_code.as_str(), s.version),
        ("recherche", "observation_college", 1)
    );
    assert_eq!(statut(&s, "organisme"), "attendue");
    assert_eq!(
        statut(&s, "activites"),
        "sans_objet",
        "observation : aucun travail confié"
    );
    assert!(!s.soumission_possible);

    // La fiche : organisme + dates → « trouvé ». Un site d'un autre organisme est incohérent.
    let mut faux_site = corps_fiche(1, &dec);
    faux_site.site_id = Some(Uuid::new_v4());
    let r = ent
        .modifier_dossier_stage_for_actor(etab, adm, "administratif", s.id, faux_site)
        .await;
    assert!(est_refus(&r, StageErreur::StageIncoherent), "{r:?}");
    let mut dates_inv = corps_fiche(1, &dec);
    dates_inv.au = Some(d(2098, 12, 1));
    let r = ent
        .modifier_dossier_stage_for_actor(etab, adm, "administratif", s.id, dates_inv)
        .await;
    assert!(est_refus(&r, StageErreur::DatesInvalides), "{r:?}");
    let r = ent
        .modifier_dossier_stage_for_actor(etab, adm, "administratif", s.id, corps_fiche(7, &dec))
        .await;
    assert!(est_refus(&r, StageErreur::ConflitDeVersion), "{r:?}");
    let s = ent
        .modifier_dossier_stage_for_actor(etab, adm, "administratif", s.id, corps_fiche(1, &dec))
        .await
        .unwrap();
    assert_eq!((s.etat.as_str(), s.version), ("trouve", 2));
    assert_eq!(statut(&s, "organisme"), "remplie");
    assert_eq!(statut(&s, "tuteur"), "remplie");
    assert_eq!(statut(&s, "horaires"), "attendue");
    assert_eq!(
        statut(&s, "assurance"),
        "attendue",
        "DN-18 : pas d'assurance, pas de convention"
    );

    // Horaires : avant d'avoir des dates, impossible ; puis 9 h par jour = bloquant pour 14 ans.
    let h_lourd = DefinirHorairesBody {
        version: 2,
        semaine_type: semaine(vec![plage(8, 12), plage(13, 18)]),
        exceptions: vec![],
    };
    let s = ent
        .definir_horaires_stage_for_actor(etab, adm, "administratif", s.id, h_lourd)
        .await
        .unwrap();
    assert_eq!(s.version, 3);
    let bloquants: Vec<&str> = s
        .controles
        .iter()
        .filter(|c| c.niveau == "bloquant")
        .map(|c| c.code.as_str())
        .collect();
    assert!(
        bloquants.contains(&"duree_quotidienne") && bloquants.contains(&"duree_hebdomadaire"),
        "{bloquants:?}"
    );
    assert_eq!(statut(&s, "horaires"), "bloquante");
    // Horaires invalides : plages chevauchées, exception hors des dates, jour 9.
    for h in [
        DefinirHorairesBody {
            version: 3,
            semaine_type: semaine(vec![plage(8, 12), plage(11, 13)]),
            exceptions: vec![],
        },
        DefinirHorairesBody {
            version: 3,
            semaine_type: vec![],
            exceptions: vec![ExceptionHoraireDto {
                jour: d(2098, 12, 20),
                plages: vec![],
            }],
        },
        DefinirHorairesBody {
            version: 3,
            semaine_type: vec![JourTypeDto {
                jour_semaine: 9,
                plages: vec![],
            }],
            exceptions: vec![],
        },
    ] {
        let r = ent
            .definir_horaires_stage_for_actor(etab, adm, "administratif", s.id, h)
            .await;
        assert!(est_refus(&r, StageErreur::HorairesInvalides), "{r:?}");
    }
    // Soumettre sans passer par la préparation, puis avec horaires bloquants : refusé.
    let r = ent
        .transition_stage_for_actor(
            etab,
            adm,
            "administratif",
            s.id,
            TransitionStageBody {
                version: 3,
                vers: "a_valider".into(),
                motif: None,
            },
        )
        .await;
    assert!(est_refus(&r, StageErreur::EtatStageInvalide), "{r:?}");
    let s = ent
        .transition_stage_for_actor(
            etab,
            adm,
            "administratif",
            s.id,
            TransitionStageBody {
                version: 3,
                vers: "en_preparation".into(),
                motif: None,
            },
        )
        .await
        .unwrap();
    assert_eq!((s.etat.as_str(), s.version), ("en_preparation", 4));
    let r = ent
        .transition_stage_for_actor(
            etab,
            adm,
            "administratif",
            s.id,
            TransitionStageBody {
                version: 4,
                vers: "a_valider".into(),
                motif: None,
            },
        )
        .await;
    assert!(est_refus(&r, StageErreur::SoumissionImpossible), "{r:?}");

    // Horaires conformes (7 h par jour, pause comprise) : plus de bloquant ; l'exception du vendredi après-midi.
    let h_ok = DefinirHorairesBody {
        version: 4,
        semaine_type: semaine(vec![plage(9, 12), plage(13, 17)]),
        exceptions: vec![ExceptionHoraireDto {
            jour: d(2098, 12, 12),
            plages: vec![plage(9, 12)],
        }],
    };
    let s = ent
        .definir_horaires_stage_for_actor(etab, adm, "administratif", s.id, h_ok)
        .await
        .unwrap();
    assert_eq!(
        s.controles
            .iter()
            .filter(|c| c.niveau == "bloquant")
            .count(),
        0,
        "{:?}",
        s.controles
    );
    assert_eq!(s.horaires.exceptions.len(), 1);
    assert_eq!(s.horaires.semaine_type.len(), 5);
    assert_eq!(statut(&s, "horaires"), "remplie");
    // L'assurance de l'établissement manque encore (légale) : la soumission reste impossible.
    assert!(!s.soumission_possible);
    let r = ent
        .transition_stage_for_actor(
            etab,
            adm,
            "administratif",
            s.id,
            TransitionStageBody {
                version: s.version,
                vers: "a_valider".into(),
                motif: None,
            },
        )
        .await;
    assert!(est_refus(&r, StageErreur::SoumissionImpossible), "{r:?}");
    ent.modifier_parametres_stage_for_actor(
        etab,
        cast.direction.user_id,
        "direction",
        ModifierParametresStageBody {
            assurance: Some(Some(AssuranceBody {
                assureur_nom: "MAE".into(),
                contrat: "C-42".into(),
            })),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let s = ent
        .dossier_stage_for_actor(etab, adm, "administratif", s.id)
        .await
        .unwrap();
    assert!(s.soumission_possible, "{:?}", s.exigences);

    // Soumission, puis dossier figé : modifier, horaires et activités refusés.
    let s = ent
        .transition_stage_for_actor(
            etab,
            adm,
            "administratif",
            s.id,
            TransitionStageBody {
                version: s.version,
                vers: "a_valider".into(),
                motif: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(s.etat, "a_valider");
    let r = ent
        .modifier_dossier_stage_for_actor(
            etab,
            adm,
            "administratif",
            s.id,
            corps_fiche(s.version, &dec),
        )
        .await;
    assert!(est_refus(&r, StageErreur::StageNonModifiable), "{r:?}");
    let r = ent
        .definir_activites_stage_for_actor(
            etab,
            adm,
            "administratif",
            s.id,
            DefinirActivitesBody {
                version: s.version,
                activites: vec!["Accueil".into()],
            },
        )
        .await;
    assert!(est_refus(&r, StageErreur::StageNonModifiable), "{r:?}");
    // Renvoi : motif obligatoire.
    let r = ent
        .transition_stage_for_actor(
            etab,
            adm,
            "administratif",
            s.id,
            TransitionStageBody {
                version: s.version,
                vers: "a_corriger".into(),
                motif: Some("  ".into()),
            },
        )
        .await;
    assert!(est_refus(&r, StageErreur::MotifStageRequis), "{r:?}");
    let s = ent
        .transition_stage_for_actor(
            etab,
            adm,
            "administratif",
            s.id,
            TransitionStageBody {
                version: s.version,
                vers: "a_corriger".into(),
                motif: Some("Précisez le tuteur".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(s.etat, "a_corriger");
    let s = ent
        .definir_activites_stage_for_actor(
            etab,
            adm,
            "administratif",
            s.id,
            DefinirActivitesBody {
                version: s.version,
                activites: vec!["Accueil".into(), "Rangement".into()],
            },
        )
        .await
        .unwrap();
    assert_eq!(s.activites, ["Accueil", "Rangement"]);
    let r = ent
        .definir_activites_stage_for_actor(
            etab,
            adm,
            "administratif",
            s.id,
            DefinirActivitesBody {
                version: s.version,
                activites: vec![String::new()],
            },
        )
        .await;
    assert!(est_refus(&r, StageErreur::ActivitesInvalides), "{r:?}");
    // Annulation : motif obligatoire, puis plus aucune transition.
    let r = ent
        .transition_stage_for_actor(
            etab,
            adm,
            "administratif",
            s.id,
            TransitionStageBody {
                version: s.version,
                vers: "annule".into(),
                motif: None,
            },
        )
        .await;
    assert!(est_refus(&r, StageErreur::MotifStageRequis), "{r:?}");
    let s = ent
        .transition_stage_for_actor(
            etab,
            adm,
            "administratif",
            s.id,
            TransitionStageBody {
                version: s.version,
                vers: "annule".into(),
                motif: Some("L'élève change de ville".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(s.etat, "annule");
    let r = ent
        .transition_stage_for_actor(
            etab,
            adm,
            "administratif",
            s.id,
            TransitionStageBody {
                version: s.version,
                vers: "en_preparation".into(),
                motif: None,
            },
        )
        .await;
    assert!(est_refus(&r, StageErreur::EtatStageInvalide), "{r:?}");

    // Journal : ordre des faits, auteur et motifs ; ajout seul (le trigger refuse la mise à jour).
    let types: Vec<(&str, Option<&str>)> = s
        .journal
        .iter()
        .map(|f| (f.type_fait.as_str(), f.etat_apres.as_deref()))
        .collect();
    assert_eq!(types.first(), Some(&("cree", Some("recherche"))));
    assert_eq!(types.last(), Some(&("transition", Some("annule"))));
    assert!(s
        .journal
        .iter()
        .any(|f| f.motif.as_deref() == Some("Précisez le tuteur")));
    let r = sqlx::query("UPDATE ent_stage_fait SET motif_texte = 'x' WHERE stage_id = $1")
        .bind(s.id)
        .execute(&pool)
        .await;
    assert!(r.is_err(), "le journal est en ajout seul");

    // Minimisation : aucun nom, aucune coordonnée dans les événements.
    let payloads: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(payload::text, ' '), '') FROM ent_metier_event
          WHERE etablissement_id = $1 AND type LIKE 'stages.%stage%'",
    )
    .bind(etab)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert!(
        !payloads.contains("Weasley")
            && !payloads.contains("fred@")
            && !payloads.contains("Précisez"),
        "{payloads}"
    );
    assert!(payloads.contains("stages.stage_cree") || !payloads.is_empty());
}

/// RS-09 : un élève n'a pas deux stages qui se chevauchent ; un stage annulé libère les dates.
/// RLS : un autre établissement ne voit rien. Organisme interdit refusé.
#[tokio::test]
async fn st1b_chevauchement_cloisonnement_et_organisme_interdit() {
    let Some((ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let adm = cast.administratif.user_id;
    let dec = decor(&ent, &cast, &pool, true).await;
    let a = ent
        .creer_dossier_stage_for_actor(etab, adm, "administratif", corps_creation(&cast, &dec))
        .await
        .unwrap();
    let a = ent
        .modifier_dossier_stage_for_actor(
            etab,
            adm,
            "administratif",
            a.id,
            corps_fiche(a.version, &dec),
        )
        .await
        .unwrap();
    assert_eq!(a.etat, "trouve");
    // Deuxième dossier : en recherche (sans dates) toléré ; avec les mêmes dates, refusé.
    let b = ent
        .creer_dossier_stage_for_actor(etab, adm, "administratif", corps_creation(&cast, &dec))
        .await
        .unwrap();
    assert_eq!(b.etat, "recherche");
    let r = ent
        .modifier_dossier_stage_for_actor(
            etab,
            adm,
            "administratif",
            b.id,
            corps_fiche(b.version, &dec),
        )
        .await;
    assert!(est_refus(&r, StageErreur::Chevauchement), "{r:?}");
    // Le premier annulé : les dates se libèrent.
    ent.transition_stage_for_actor(
        etab,
        adm,
        "administratif",
        a.id,
        TransitionStageBody {
            version: a.version,
            vers: "annule".into(),
            motif: Some("Doublon".into()),
        },
    )
    .await
    .unwrap();
    let b = ent
        .modifier_dossier_stage_for_actor(
            etab,
            adm,
            "administratif",
            b.id,
            corps_fiche(b.version, &dec),
        )
        .await
        .unwrap();
    assert_eq!(b.etat, "trouve");

    // Liste et filtres.
    let tous = ent
        .dossiers_stage_for_actor(etab, adm, "administratif", &FiltreStagesDossiers::default())
        .await
        .unwrap();
    assert_eq!(tous.len(), 2);
    let trouves = ent
        .dossiers_stage_for_actor(
            etab,
            adm,
            "administratif",
            &FiltreStagesDossiers {
                etat: Some("trouve".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!((trouves.len(), trouves[0].id), (1, b.id));
    assert_eq!(trouves[0].organisme.as_deref(), Some("Ollivander"));

    // Autre établissement : aucune lecture ni écriture croisée (404 uniforme).
    let autre = ent.seed_labo_cast().await.unwrap();
    let (ae, au) = (autre.etablissement_id, autre.administratif.user_id);
    let r = ent
        .dossier_stage_for_actor(ae, au, "administratif", b.id)
        .await;
    assert!(
        matches!(r, Err(EntDbError::Domain(DomainError::NotFound))),
        "{r:?}"
    );
    assert!(ent
        .dossiers_stage_for_actor(ae, au, "administratif", &FiltreStagesDossiers::default())
        .await
        .unwrap()
        .is_empty());
    let r = ent
        .transition_stage_for_actor(
            ae,
            au,
            "administratif",
            b.id,
            TransitionStageBody {
                version: b.version,
                vers: "annule".into(),
                motif: Some("x".into()),
            },
        )
        .await;
    assert!(
        matches!(r, Err(EntDbError::Domain(DomainError::NotFound))),
        "{r:?}"
    );

    // Organisme interdit : refusé à l'affectation.
    sqlx::query("UPDATE ent_entreprise SET etat = 'interdit' WHERE id = $1")
        .bind(dec.organisme)
        .execute(&pool)
        .await
        .unwrap();
    let c = ent
        .creer_dossier_stage_for_actor(etab, adm, "administratif", {
            let mut x = corps_creation(&cast, &dec);
            x.entreprise_id = Some(dec.organisme);
            x
        })
        .await;
    assert!(est_refus(&c, StageErreur::OrganismeInterdit), "{c:?}");
}

/// STG-133 et STG-216 : référent en lot sur une période, puis avis unique par palier pour une convention non signée.
#[tokio::test]
async fn st1b_referent_en_lot_et_alerte_convention_incomplete() {
    let Some((ent, cast, pool)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let adm = cast.administratif.user_id;
    let dec = decor(&ent, &cast, &pool, false).await;
    let s = ent
        .creer_dossier_stage_for_actor(etab, adm, "administratif", corps_creation(&cast, &dec))
        .await
        .unwrap();
    let periode = s.periode_id.expect("période");
    let referent = ent
        .referents_stage_for_actor(etab, adm, "administratif")
        .await
        .unwrap()
        .first()
        .expect("un personnel")
        .id;
    let mut autre = corps_creation(&cast, &dec);
    autre.eleve_id = cast.eleve_tom_id;
    ent.creer_dossier_stage_for_actor(etab, adm, "administratif", autre)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_stage_parametre (etablissement_id, max_stagiaires_referent) VALUES ($1, 1)
                 ON CONFLICT (etablissement_id) DO UPDATE SET max_stagiaires_referent = 1",
    )
    .bind(etab)
    .execute(&pool)
    .await
    .unwrap();
    let acteur = crate::ref_commun::Acteur {
        etablissement_id: etab,
        user_id: adm,
        role: "administratif",
    };
    let r = ent
        .stages_affecter_referent_for_actor(&acteur, periode, referent)
        .await
        .unwrap();
    assert_eq!(
        (r.affectes, r.restants),
        (1, 1),
        "maximum de stagiaires par référent"
    );
    let r = ent
        .stages_affecter_referent_for_actor(&acteur, periode, referent)
        .await
        .unwrap();
    assert_eq!(r.affectes, 0, "un référent déjà désigné n'est pas remplacé");

    // STG-227 : annulé à tort, la direction le rétablit ; pas le secrétariat.
    let version = ent
        .dossier_stage_for_actor(etab, adm, "administratif", s.id)
        .await
        .unwrap()
        .version;
    let annule = ent
        .transition_stage_for_actor(
            etab,
            adm,
            "administratif",
            s.id,
            ent_types::stages::TransitionStageBody {
                vers: "annule".into(),
                motif: Some("erreur de saisie".into()),
                version,
            },
        )
        .await
        .unwrap();
    let r = ent
        .stages_retablir_for_actor(etab, adm, "administratif", s.id, annule.version)
        .await;
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");
    let repris = ent
        .stages_retablir_for_actor(
            etab,
            cast.direction.user_id,
            "direction",
            s.id,
            annule.version,
        )
        .await
        .unwrap();
    assert_eq!(repris.etat, "recherche");

    sqlx::query("UPDATE ent_stage SET du = ent_aujourdhui_etab(etablissement_id) + 3, au = ent_aujourdhui_etab(etablissement_id) + 10 WHERE id = $1")
        .bind(s.id)
        .execute(&pool)
        .await
        .unwrap();
    assert!(ent.stages_alerter_incompletes(etab).await.unwrap() > 0);
    assert_eq!(
        ent.stages_alerter_incompletes(etab).await.unwrap(),
        0,
        "un avis par palier"
    );
}
