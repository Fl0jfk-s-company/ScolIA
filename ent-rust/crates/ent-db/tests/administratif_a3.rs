#![cfg(feature = "labo")]
//! Socle 4, lot A3a : foyers datés, adresses structurées, déménagement, résidence de l'élève, échange ponctuel de garde et
//! foyer du jour. Test d'intégration contre la base locale (migrations 4000 et 4001). Sans `ENT_DATABASE_URL`, il s'ignore en local et
//! échoue en CI (`CI` défini).

use chrono::{Datelike, Duration};
use domain_eleve::DomainError;
use ent_auth::Role;
use ent_db::{EntDbError, PgEnt, RefusMetier};
use ent_types::dossier_foyers::*;
use sqlx::PgPool;
use uuid::Uuid;

struct Labo {
    ent: PgEnt,
    pool: PgPool,
    etab: Uuid,
    direction: Uuid,
    prof: Uuid,
}

impl Labo {
    fn pool_verif(&self) -> &PgPool {
        &self.pool
    }
}

async fn labo() -> Option<Labo> {
    let url = ent_db::url_base_de_test()?;
    let ent = PgEnt::connect(&url).await.expect("connexion");
    ent.migrate().await.expect("migrations");
    let pool = PgPool::connect(&url).await.expect("pool");
    let cast = ent.seed_labo_cast().await.expect("jeu de labo");
    Some(Labo {
        ent,
        pool,
        etab: cast.etablissement_id,
        direction: cast.direction.user_id,
        prof: cast.prof.user_id,
    })
}

fn dir(l: &Labo) -> (Uuid, &'static str) {
    (l.direction, Role::Direction.as_str())
}

async fn eleve_neuf(l: &Labo, etab: Uuid, nom: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, created_at, updated_at)
         VALUES ($1,$2,$3,'Test','preinscrit', now(), now())",
    )
    .bind(id)
    .bind(etab)
    .bind(nom)
    .execute(l.pool_verif())
    .await
    .unwrap();
    id
}

fn conflit<T>(r: Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _)))
}

fn adresse(voie: &str, cp: &str, commune: &str, cog: &str) -> AdresseSaisie {
    AdresseSaisie {
        voie: Some(voie.into()),
        numero: Some("12".into()),
        code_postal: Some(cp.into()),
        commune_libelle: Some(commune.into()),
        commune_cog: Some(cog.into()),
        ..Default::default()
    }
}

async fn personne_neuve(lab: &Labo, etab: Uuid, nom: &str) -> Uuid {
    let p = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, source) VALUES ($1,$2,$3,'Foy','saisie')")
        .bind(p)
        .bind(etab)
        .bind(nom)
        .execute(lab.pool_verif())
        .await
        .unwrap();
    p
}

fn foyer_vide(libelle: &str) -> CreerFoyerBody {
    CreerFoyerBody {
        libelle: Some(libelle.into()),
        ..Default::default()
    }
}

async fn aujourdhui(lab: &Labo, etab: Uuid) -> chrono::NaiveDate {
    let (d,): (chrono::NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(lab.pool_verif())
        .await
        .unwrap();
    d
}

async fn traces_texte(lab: &Labo, etab: Uuid) -> String {
    let j: Vec<(String,)> = sqlx::query_as(
        "SELECT payload::text FROM ent_journal_modif WHERE etablissement_id = $1 AND action LIKE 'foyer_%' OR action LIKE 'eleve_residence%'",
    )
    .bind(etab)
    .fetch_all(lab.pool_verif())
    .await
    .unwrap();
    let e: Vec<(String,)> = sqlx::query_as(
        "SELECT payload::text FROM ent_metier_event WHERE etablissement_id = $1 AND (type LIKE 'foyer.%' OR type LIKE 'eleve.residence%')",
    )
    .bind(etab)
    .fetch_all(lab.pool_verif())
    .await
    .unwrap();
    j.into_iter()
        .chain(e)
        .map(|(t,)| t)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Création, lecture selon les droits, déménagement en une écriture, correction, immuabilité, aucune adresse dans les traces.
#[tokio::test]
async fn foyer_adresse_demenagement_correction() {
    let Some(lab) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = lab.etab;
    let (d, r) = dir(&lab);
    let ent = &lab.ent;
    let m1 = personne_neuve(&lab, etab, "Martin").await;
    let m2 = personne_neuve(&lab, etab, "Durand").await;
    let foyer = ent
        .foyer_creer_for_actor(
            etab,
            d,
            r,
            &CreerFoyerBody {
                libelle: Some("Foyer Martin – Durand".into()),
                membres: vec![m1, m2],
                adresse: Some(adresse("rue des Lilas", "76000", "Rouen", "76540")),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(foyer.membres.len(), 2);
    assert_eq!(foyer.adresses.len(), 1);
    assert_eq!(foyer.adresses[0].nature, "creation");
    // Un professeur n'écrit pas ; il ne lit pas non plus les foyers.
    assert!(matches!(
        ent.foyer_creer_for_actor(etab, lab.prof, Role::Prof.as_str(), &foyer_vide("X"))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.foyer_lire_for_actor(etab, lab.prof, Role::Prof.as_str(), foyer.id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Déménagement : une seule écriture ; l'ancienne période est close la veille.
    let effet = aujourdhui(&lab, etab).await + Duration::days(10);
    let e = ent
        .foyer_demenager_for_actor(
            etab,
            d,
            r,
            foyer.id,
            &AdresseFoyerBody {
                personnes: None,
                adresse: adresse("avenue du Port", "14000", "Caen", "14118"),
                usage: None,
                date_effet: Some(effet),
            },
        )
        .await
        .unwrap();
    assert_eq!(e.membres, 2);
    assert!(e.commune_changee);
    let periodes: Vec<(chrono::NaiveDate, Option<chrono::NaiveDate>, String)> = sqlx::query_as(
        "SELECT du, au, nature FROM ent_foyer_adresse WHERE foyer_id = $1 ORDER BY du",
    )
    .bind(foyer.id)
    .fetch_all(lab.pool_verif())
    .await
    .unwrap();
    assert_eq!(periodes.len(), 2);
    assert_eq!(periodes[0].1, Some(effet - Duration::days(1)));
    assert_eq!(periodes[1], (effet, None, "demenagement".to_string()));
    // Date d'effet antérieure au début de l'adresse actuelle : refusée.
    assert!(ent
        .foyer_demenager_for_actor(
            etab,
            d,
            r,
            foyer.id,
            &AdresseFoyerBody {
                personnes: None,
                adresse: adresse("rue X", "75001", "Paris", "75056"),
                usage: None,
                date_effet: Some(effet)
            },
        )
        .await
        .is_err());
    // Correction : même période, adresse remplacée, commune inchangée.
    let c = ent
        .foyer_adresse_corriger_for_actor(
            etab,
            d,
            r,
            foyer.id,
            &AdresseFoyerBody {
                personnes: None,
                adresse: adresse("avenue du Port-Neuf", "14000", "Caen", "14118"),
                usage: None,
                date_effet: None,
            },
        )
        .await
        .unwrap();
    assert!(!c.commune_changee);
    let lu = ent
        .foyer_lire_for_actor(etab, d, r, foyer.id)
        .await
        .unwrap();
    assert!(!lu.adresses_masquees);
    // Les adresses ouvertes « aujourd'hui » : la nouvelle commence plus tard, la précédente est close la veille.
    assert!(lu.adresses.len() <= 1);
    // Une adresse est immuable.
    let ancien: (Uuid,) = sqlx::query_as(
        "SELECT adresse_id FROM ent_foyer_adresse WHERE foyer_id = $1 ORDER BY du LIMIT 1",
    )
    .bind(foyer.id)
    .fetch_one(lab.pool_verif())
    .await
    .unwrap();
    assert!(
        sqlx::query("UPDATE ent_adresse SET voie = 'x' WHERE id = $1")
            .bind(ancien.0)
            .execute(lab.pool_verif())
            .await
            .is_err()
    );
    // Forme d'adresse : en France voie, code postal et commune ; à l'étranger des lignes libres.
    assert!(ent
        .foyer_demenager_for_actor(
            etab,
            d,
            r,
            foyer.id,
            &AdresseFoyerBody {
                personnes: None,
                adresse: AdresseSaisie {
                    voie: Some("x".into()),
                    ..Default::default()
                },
                usage: None,
                date_effet: Some(effet + Duration::days(5))
            },
        )
        .await
        .is_err());
    ent.foyer_demenager_for_actor(
        etab,
        d,
        r,
        foyer.id,
        &AdresseFoyerBody {
            personnes: None,
            adresse: AdresseSaisie {
                pays_cog: Some("99131".into()),
                lignes_libres: Some(vec!["Rue 1".into(), "Bruxelles".into()]),
                ..Default::default()
            },
            usage: None,
            date_effet: Some(effet + Duration::days(5)),
        },
    )
    .await
    .unwrap();
    // Aucune adresse dans les journaux ni les événements.
    let traces = traces_texte(&lab, etab).await;
    for interdit in ["Port", "Lilas", "Caen", "Rouen", "Bruxelles"] {
        assert!(!traces.contains(interdit), "{interdit} dans les traces");
    }
}

/// Une personne n'est membre que d'un foyer à une date ; retrait daté ; personne d'un autre établissement ou fusionnée refusée.
#[tokio::test]
async fn membres_un_seul_foyer_a_une_date() {
    let Some(lab) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = lab.etab;
    let (d, r) = dir(&lab);
    let ent = &lab.ent;
    let p = personne_neuve(&lab, etab, "Leroy").await;
    let f1 = ent
        .foyer_creer_for_actor(
            etab,
            d,
            r,
            &CreerFoyerBody {
                membres: vec![p],
                ..foyer_vide("F1")
            },
        )
        .await
        .unwrap();
    let f2 = ent
        .foyer_creer_for_actor(etab, d, r, &foyer_vide("F2"))
        .await
        .unwrap();
    assert!(conflit(
        ent.foyer_membre_ajouter_for_actor(
            etab,
            d,
            r,
            f2.id,
            &AjouterMembreBody {
                personne_id: p,
                du: None
            }
        )
        .await
    ));
    ent.foyer_membre_retirer_for_actor(etab, d, r, f1.id, p, &RetirerMembreBody::default())
        .await
        .unwrap();
    let f2b = ent
        .foyer_membre_ajouter_for_actor(
            etab,
            d,
            r,
            f2.id,
            &AjouterMembreBody {
                personne_id: p,
                du: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(f2b.membres.len(), 1);
    // Entrée du jour retirée le jour même : erreur de saisie, aucune ligne ne reste ; l'historique d'une appartenance passée reste.
    let (n,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_foyer_membre WHERE personne_id = $1")
            .bind(p)
            .fetch_one(lab.pool_verif())
            .await
            .unwrap();
    assert_eq!(n, 1);
    sqlx::query("UPDATE ent_foyer_membre SET du = du - 30 WHERE personne_id = $1")
        .bind(p)
        .execute(lab.pool_verif())
        .await
        .unwrap();
    ent.foyer_membre_retirer_for_actor(etab, d, r, f2.id, p, &RetirerMembreBody::default())
        .await
        .unwrap();
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_foyer_membre WHERE personne_id = $1 AND au IS NOT NULL",
    )
    .bind(p)
    .fetch_one(lab.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 1);
    // Autre établissement : introuvable.
    let autre_p = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, source) VALUES ($1,$2,'Ailleurs','saisie')")
        .bind(autre_p)
        .bind(Uuid::new_v4())
        .execute(lab.pool_verif())
        .await
        .unwrap();
    assert!(matches!(
        ent.foyer_membre_ajouter_for_actor(
            etab,
            d,
            r,
            f2.id,
            &AjouterMembreBody {
                personne_id: autre_p,
                du: None
            }
        )
        .await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
    assert!(matches!(
        ent.foyer_lire_for_actor(etab, d, r, Uuid::new_v4()).await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
}

/// Adresse protégée en attente : aucune adresse en clair n'est écrite pour le foyer.
#[tokio::test]
async fn adresse_protegee_bloque_l_ecriture_d_une_adresse() {
    let Some(lab) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = lab.etab;
    let (d, r) = dir(&lab);
    let ent = &lab.ent;
    let p = personne_neuve(&lab, etab, "Protege").await;
    let f = ent
        .foyer_creer_for_actor(
            etab,
            d,
            r,
            &CreerFoyerBody {
                membres: vec![p],
                ..foyer_vide("P")
            },
        )
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_adresse_protegee (id, etablissement_id, personne_id, adresse, origine) VALUES ($1,$2,$3,'enc:v1:x','saisie')")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(p)
        .execute(lab.pool_verif())
        .await
        .unwrap();
    let res = ent
        .foyer_demenager_for_actor(
            etab,
            d,
            r,
            f.id,
            &AdresseFoyerBody {
                personnes: None,
                adresse: adresse("rue Secrète", "76000", "Rouen", "76540"),
                usage: None,
                date_effet: None,
            },
        )
        .await;
    assert!(matches!(
        res,
        Err(EntDbError::Refus(RefusMetier::Interdit, _))
    ));
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_foyer_adresse WHERE foyer_id = $1")
        .bind(f.id)
        .fetch_one(lab.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 0);
}

fn residence(foyer: Uuid, mode: &str, du: chrono::NaiveDate) -> ResidenceBody {
    ResidenceBody {
        foyer_id: foyer,
        mode: mode.into(),
        rythme: None,
        du,
        au: None,
        fondement: "declaration".into(),
        motif_temporaire: None,
    }
}

fn semaines(rang: u8, ref_date: chrono::NaiveDate) -> Option<RythmeBody> {
    Some(RythmeBody {
        type_: "semaines".into(),
        cycle: Some(2),
        rang: Some(rang),
        ref_date: Some(ref_date),
        bascule: Some("lundi".into()),
        jours: None,
    })
}

/// Résidence principale, règles de cumul, alternance par semaines, foyer du jour, exception active puis contestée.
#[tokio::test]
async fn residence_alternance_exception_et_foyer_du_jour() {
    let Some(lab) = labo().await else {
        eprintln!("skip: ENT_DATABASE_URL");
        return;
    };
    let etab = lab.etab;
    let (d, r) = dir(&lab);
    let ent = &lab.ent;
    let eleve = eleve_neuf(&lab, etab, "Residence").await;
    let fa = ent
        .foyer_creer_for_actor(etab, d, r, &foyer_vide("A"))
        .await
        .unwrap()
        .id;
    let fb = ent
        .foyer_creer_for_actor(etab, d, r, &foyer_vide("B"))
        .await
        .unwrap()
        .id;
    let auj = aujourdhui(&lab, etab).await;
    let debut = auj - Duration::days(60);
    // Sans résidence : signalé, jamais bloquant.
    let vide = ent
        .residence_eleve_for_actor(etab, d, r, eleve)
        .await
        .unwrap();
    assert!(vide.sans_residence);
    assert_eq!(vide.aujourdhui.resultat, "aucun");
    // Principale chez A ; une seconde principale se chevauche : refusée ; une alternée aussi.
    let p = ent
        .residence_definir_for_actor(etab, d, r, eleve, &residence(fa, "principale", debut))
        .await
        .unwrap();
    assert!(conflit(
        ent.residence_definir_for_actor(etab, d, r, eleve, &residence(fb, "principale", debut))
            .await
    ));
    let mut alt = residence(fb, "alternee", debut);
    alt.rythme = semaines(1, debut);
    assert!(conflit(
        ent.residence_definir_for_actor(etab, d, r, eleve, &alt)
            .await
    ));
    let vue = ent
        .residence_eleve_for_actor(etab, d, r, eleve)
        .await
        .unwrap();
    assert_eq!(vue.aujourdhui.foyers, vec![fa]);
    // Séparation : la principale est fermée la veille, l'alternance commence.
    ent.residence_fermer_for_actor(
        etab,
        d,
        r,
        eleve,
        p.id,
        &FermerResidenceBody {
            au: auj - Duration::days(8),
        },
    )
    .await
    .unwrap();
    let debut_alt = auj - Duration::days(7);
    let ref_date = auj - Duration::days(i64::from(auj.weekday().num_days_from_monday()));
    let mut a = residence(fa, "alternee", debut_alt);
    a.rythme = semaines(0, ref_date);
    let mut b = residence(fb, "alternee", debut_alt);
    b.rythme = semaines(1, ref_date);
    ent.residence_definir_for_actor(etab, d, r, eleve, &a)
        .await
        .unwrap();
    ent.residence_definir_for_actor(etab, d, r, eleve, &b)
        .await
        .unwrap();
    // Même foyer deux fois en alternance : refusé.
    assert!(conflit(
        ent.residence_definir_for_actor(etab, d, r, eleve, &a).await
    ));
    let vue = ent
        .residence_eleve_for_actor(etab, d, r, eleve)
        .await
        .unwrap();
    // La semaine du lundi de référence est celle du rang 0 : foyer A aujourd'hui ; quatre semaines d'aperçu.
    assert_eq!(vue.aujourdhui.foyers, vec![fa]);
    assert_eq!(vue.apercu.len(), 28);
    // Sur quatre semaines (28 jours), les deux foyers ont l'enfant.
    assert!(vue.apercu.iter().any(|j| j.foyer.foyers == vec![fb]));
    assert!(vue.apercu.iter().any(|j| j.foyer.foyers == vec![fa]));
    assert!(!vue.sans_residence);
    // Échange ponctuel : le foyer du jour est remplacé ; plus de 14 jours refusé ; foyer inconnu refusé.
    assert!(ent
        .exception_residence_declarer_for_actor(
            etab,
            d,
            r,
            eleve,
            &ExceptionResidenceBody {
                foyer_id: fb,
                du: auj,
                au: auj + Duration::days(20)
            }
        )
        .await
        .is_err());
    let inconnu = ent
        .foyer_creer_for_actor(etab, d, r, &foyer_vide("C"))
        .await
        .unwrap()
        .id;
    assert!(conflit(
        ent.exception_residence_declarer_for_actor(
            etab,
            d,
            r,
            eleve,
            &ExceptionResidenceBody {
                foyer_id: inconnu,
                du: auj,
                au: auj
            }
        )
        .await
    ));
    let x = ent
        .exception_residence_declarer_for_actor(
            etab,
            d,
            r,
            eleve,
            &ExceptionResidenceBody {
                foyer_id: fb,
                du: auj,
                au: auj + Duration::days(2),
            },
        )
        .await
        .unwrap();
    assert!(conflit(
        ent.exception_residence_declarer_for_actor(
            etab,
            d,
            r,
            eleve,
            &ExceptionResidenceBody {
                foyer_id: fb,
                du: auj + Duration::days(1),
                au: auj + Duration::days(3)
            }
        )
        .await
    ));
    let vue = ent
        .residence_eleve_for_actor(etab, d, r, eleve)
        .await
        .unwrap();
    assert_eq!(vue.aujourdhui.foyers, vec![fb]);
    // Contestée : on appelle les deux. Annulée : retour au rythme.
    ent.exception_residence_changer_statut_for_actor(etab, d, r, eleve, x.id, true)
        .await
        .unwrap();
    let vue = ent
        .residence_eleve_for_actor(etab, d, r, eleve)
        .await
        .unwrap();
    assert_eq!(vue.aujourdhui.resultat, "plusieurs");
    assert_eq!(vue.aujourdhui.foyers.len(), 2);
    ent.exception_residence_changer_statut_for_actor(etab, d, r, eleve, x.id, false)
        .await
        .unwrap();
    let vue = ent
        .residence_eleve_for_actor(etab, d, r, eleve)
        .await
        .unwrap();
    assert_eq!(vue.aujourdhui.foyers, vec![fa]);
    // Le port de lecture donne le même résultat.
    let mut tx = lab.pool_verif().begin().await.unwrap();
    let j = ent_db::dossier_personnes::foyer_du_jour_tx(&mut tx, etab, eleve, auj)
        .await
        .unwrap();
    assert_eq!(j, domain_eleve::residence::FoyerDuJour::Un(fa));
    // Résidence temporaire : motif obligatoire, date de fin obligatoire, remplace le reste.
    let mut t = residence(inconnu, "temporaire", auj);
    assert!(ent
        .residence_definir_for_actor(etab, d, r, eleve, &t)
        .await
        .is_err());
    t.au = Some(auj + Duration::days(5));
    t.motif_temporaire = Some("hospitalisation_parent".into());
    ent.residence_definir_for_actor(etab, d, r, eleve, &t)
        .await
        .unwrap();
    let vue = ent
        .residence_eleve_for_actor(etab, d, r, eleve)
        .await
        .unwrap();
    assert_eq!(vue.aujourdhui.foyers, vec![inconnu]);
    // Droits et cloisonnement : un professeur n'écrit pas ; un élève d'un autre établissement est introuvable.
    assert!(matches!(
        ent.residence_definir_for_actor(
            etab,
            lab.prof,
            Role::Prof.as_str(),
            eleve,
            &residence(fa, "principale", auj)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .residence_eleve_for_actor(Uuid::new_v4(), d, r, eleve)
        .await
        .is_err());
    let traces = traces_texte(&lab, etab).await;
    assert!(!traces.contains("Residence"), "nom d'élève dans les traces");
}
