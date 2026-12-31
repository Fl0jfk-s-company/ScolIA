//! Socle 42, lot V3a (migration 732) : appel de départ et constat du retour.
//! Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::tests_voyages_v2a::{suivi, Suivi};
use crate::voyages_appel::{AppelDepartSaisie, RemiseSaisie};
use ent_auth::Role;

/// Un parent titulaire (autorité parentale) de l'élève, reconnu par la porte unique de remise de l'internat.
async fn parent_titulaire(x: &Suivi, eleve: uuid::Uuid) -> uuid::Uuid {
    let user = crate::tests_voyages_v0a::compte(&x.c.ent, x.c.etab, "parent").await;
    let personne = uuid::Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, email, user_id, source) VALUES ($1,$2,'Titulaire','Avec',$3,$4,'saisie')")
        .bind(personne)
        .bind(x.c.etab)
        .bind(format!("titulaire.{personne}@ecole.test"))
        .bind(user)
        .execute(x.c.ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, personne_id, lien, autorite_parentale)
         VALUES ($1, $2, $3, $4, $5, 'parent', true)",
    )
    .bind(uuid::Uuid::new_v4())
    .bind(x.c.etab)
    .bind(eleve)
    .bind(user)
    .bind(personne)
    .execute(x.c.ent.pool_verif())
    .await
    .unwrap();
    personne
}

async fn eleve_de(x: &Suivi, participant: uuid::Uuid) -> uuid::Uuid {
    sqlx::query_scalar(
        "SELECT eleve_id FROM ent_sortie_participant WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(x.c.etab)
    .bind(participant)
    .fetch_one(x.c.ent.pool_verif())
    .await
    .unwrap()
}

async fn rendre_pret(x: &Suivi) {
    sqlx::query("UPDATE ent_sortie_participant SET etat = 'pret' WHERE etablissement_id = $1 AND sortie_id = $2 AND etat = 'inscrit'")
        .bind(x.c.etab)
        .bind(x.s.id)
        .execute(x.c.ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("UPDATE ent_sortie SET etat = 'prete' WHERE etablissement_id = $1 AND id = $2")
        .bind(x.c.etab)
        .bind(x.s.id)
        .execute(x.c.ent.pool_verif())
        .await
        .unwrap();
}

async fn etat(x: &Suivi, p: uuid::Uuid) -> String {
    sqlx::query_scalar(
        "SELECT etat FROM ent_sortie_participant WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(x.c.etab)
    .bind(p)
    .fetch_one(x.c.ent.pool_verif())
    .await
    .unwrap()
}

async fn etat_sortie(x: &Suivi) -> String {
    sqlx::query_scalar("SELECT etat FROM ent_sortie WHERE etablissement_id = $1 AND id = $2")
        .bind(x.c.etab)
        .bind(x.s.id)
        .fetch_one(x.c.ent.pool_verif())
        .await
        .unwrap()
}

/// Appel de départ : présents → partis, absent → absent_depart, sortie en cours, un second appel refusé, un parent écarté.
#[tokio::test]
async fn appel_de_depart_distingue_partis_et_absents() {
    let Some(x) = suivi().await else { return };
    rendre_pret(&x).await;
    let parent = x.c.a(x.c.parent, Role::Parent);
    assert!(x
        .c
        .ent
        .voyage_appel_depart(
            &parent,
            x.s.id,
            AppelDepartSaisie {
                presents: vec![x.p0],
                trousses_absentes_confirmees: false
            }
        )
        .await
        .is_err());
    let prof = x.c.a(x.c.prof, Role::Prof);
    // Identifiant étranger à la sortie : erreur de saisie, rien ne bouge.
    assert!(x
        .c
        .ent
        .voyage_appel_depart(
            &prof,
            x.s.id,
            AppelDepartSaisie {
                presents: vec![uuid::Uuid::new_v4()],
                trousses_absentes_confirmees: false
            }
        )
        .await
        .is_err());
    assert_eq!(etat_sortie(&x).await, "prete");
    let r =
        x.c.ent
            .voyage_appel_depart(
                &prof,
                x.s.id,
                AppelDepartSaisie {
                    presents: vec![x.p0],
                    trousses_absentes_confirmees: false,
                },
            )
            .await
            .unwrap();
    // Le cadre inscrit plus de deux élèves : p0 part, tous les autres prêts sont absents.
    assert_eq!((r.partis, r.absents), (1, x.c.eleves.len() as i32 - 1));
    assert_eq!(etat(&x, x.p0).await, "parti");
    assert_eq!(etat(&x, x.p1).await, "absent_depart");
    assert_eq!(etat_sortie(&x).await, "en_cours");
    assert!(x
        .c
        .ent
        .voyage_appel_depart(
            &prof,
            x.s.id,
            AppelDepartSaisie {
                presents: vec![x.p0],
                trousses_absentes_confirmees: false
            }
        )
        .await
        .is_err());
}

/// Retour : un participant non remis garde la sortie en cours ; tout remis la fait passer `rentree` ; trace sans nom ; ajout seul.
#[tokio::test]
async fn retour_termine_seulement_quand_chacun_est_remis() {
    let Some(x) = suivi().await else { return };
    rendre_pret(&x).await;
    let prof = x.c.a(x.c.prof, Role::Prof);
    let titulaire0 = parent_titulaire(&x, eleve_de(&x, x.p0).await).await;
    x.c.ent
        .voyage_appel_depart(
            &prof,
            x.s.id,
            AppelDepartSaisie {
                presents: vec![x.p0, x.p1],
                trousses_absentes_confirmees: false,
            },
        )
        .await
        .unwrap();
    // Une personne inconnue de l'élève ne le reprend pas ; « remis » sans personne est une saisie invalide ; l'état ne s'écrit pas à la main.
    assert!(x
        .c
        .ent
        .voyage_retour(
            &prof,
            x.s.id,
            vec![RemiseSaisie {
                participant_id: x.p0,
                etat: "remis".into(),
                personne_id: Some(uuid::Uuid::new_v4())
            }]
        )
        .await
        .is_err());
    assert!(x
        .c
        .ent
        .voyage_retour(
            &prof,
            x.s.id,
            vec![RemiseSaisie {
                participant_id: x.p0,
                etat: "remis".into(),
                personne_id: None
            }]
        )
        .await
        .is_err());
    let direct = sqlx::query(
        "UPDATE ent_sortie_participant SET etat = 'remis' WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(x.c.etab)
    .bind(x.p0)
    .execute(x.c.ent.pool_verif())
    .await;
    assert!(direct.is_err(), "pas de remise sans trace");
    assert_eq!(etat(&x, x.p0).await, "parti");
    let r =
        x.c.ent
            .voyage_retour(
                &prof,
                x.s.id,
                vec![RemiseSaisie {
                    participant_id: x.p0,
                    etat: "remis".into(),
                    personne_id: Some(titulaire0),
                }],
            )
            .await
            .unwrap();
    let remises: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_sortie_remise WHERE etablissement_id = $1 AND participant_id = $2")
        .bind(x.c.etab)
        .bind(x.p0)
        .fetch_one(x.c.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(remises, 1, "la remise est tracée");
    assert!(!r.terminee);
    assert_eq!(r.restants, vec![x.p1]);
    assert_eq!(etat_sortie(&x).await, "en_cours");
    // « Parti seul » exige la direction ; un état inconnu est refusé.
    assert!(x
        .c
        .ent
        .voyage_retour(
            &prof,
            x.s.id,
            vec![RemiseSaisie {
                participant_id: x.p1,
                etat: "parti_seul_autorise".into(),
                personne_id: None
            }]
        )
        .await
        .is_err());
    assert!(x
        .c
        .ent
        .voyage_retour(
            &prof,
            x.s.id,
            vec![RemiseSaisie {
                participant_id: x.p1,
                etat: "n_importe_quoi".into(),
                personne_id: None
            }]
        )
        .await
        .is_err());
    let dir = x.c.a(x.c.dir, Role::Direction);
    let r =
        x.c.ent
            .voyage_retour(
                &dir,
                x.s.id,
                vec![RemiseSaisie {
                    participant_id: x.p1,
                    etat: "parti_seul_autorise".into(),
                    personne_id: None,
                }],
            )
            .await
            .unwrap();
    assert!(r.terminee && r.restants.is_empty());
    assert_eq!(etat_sortie(&x).await, "rentree");
    assert_eq!(etat(&x, x.p1).await, "parti_seul_autorise");
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_sortie_appel WHERE etablissement_id = $1 AND sortie_id = $2",
    )
    .bind(x.c.etab)
    .bind(x.s.id)
    .fetch_one(x.c.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 2, "un appel de départ et un constat de retour");
    let r = sqlx::query("DELETE FROM ent_sortie_appel WHERE etablissement_id = $1")
        .bind(x.c.etab)
        .execute(x.c.ent.pool_verif())
        .await;
    assert!(r.is_err(), "ajout seul");
    // Rien après la fin : un retour sur une sortie rentrée est refusé.
    assert!(x
        .c
        .ent
        .voyage_retour(
            &dir,
            x.s.id,
            vec![RemiseSaisie {
                participant_id: x.p1,
                etat: "remis".into(),
                personne_id: Some(titulaire0)
            }]
        )
        .await
        .is_err());
}

/// Un participant absent au départ ne se remet pas ; un élève présent mais non prêt n'est pas embarqué en silence.
#[tokio::test]
async fn absent_au_depart_et_non_pret_presents() {
    let Some(x) = suivi().await else { return };
    rendre_pret(&x).await;
    sqlx::query(
        "UPDATE ent_sortie_participant SET etat = 'bloque' WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(x.c.etab)
    .bind(x.p1)
    .execute(x.c.ent.pool_verif())
    .await
    .unwrap();
    let prof = x.c.a(x.c.prof, Role::Prof);
    let r =
        x.c.ent
            .voyage_appel_depart(
                &prof,
                x.s.id,
                AppelDepartSaisie {
                    presents: vec![x.p0, x.p1],
                    trousses_absentes_confirmees: false,
                },
            )
            .await
            .unwrap();
    assert_eq!(r.non_prets_presents, vec![x.p1]);
    assert_eq!(etat(&x, x.p1).await, "bloque", "non embarqué");
    assert!(x
        .c
        .ent
        .voyage_retour(
            &prof,
            x.s.id,
            vec![RemiseSaisie {
                participant_id: x.p1,
                etat: "remis".into(),
                personne_id: Some(uuid::Uuid::new_v4())
            }]
        )
        .await
        .is_err());
}

/// Sortie sans campagne d'autorisations, sans aucun UPDATE forcé des participants : facultative, personne ne part ;
/// obligatoire (rien à recueillir), les élèves partent.
#[tokio::test]
async fn depart_sans_campagne_selon_la_nature() {
    let Some(x) = suivi().await else { return };
    sqlx::query("UPDATE ent_sortie SET etat = 'prete' WHERE etablissement_id = $1 AND id = $2")
        .bind(x.c.etab)
        .bind(x.s.id)
        .execute(x.c.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(etat(&x, x.p0).await, "inscrit");
    let prof = x.c.a(x.c.prof, Role::Prof);
    let appel = || AppelDepartSaisie {
        presents: vec![x.p0],
        trousses_absentes_confirmees: false,
    };
    // Facultative : sans autorisation, l'élève présent ne part pas.
    assert!(x
        .c
        .ent
        .voyage_appel_depart(&prof, x.s.id, appel())
        .await
        .is_err());
    assert_eq!(etat_sortie(&x).await, "prete");
    sqlx::query(
        "UPDATE ent_sortie SET nature = 'obligatoire' WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(x.c.etab)
    .bind(x.s.id)
    .execute(x.c.ent.pool_verif())
    .await
    .unwrap();
    let r =
        x.c.ent
            .voyage_appel_depart(&prof, x.s.id, appel())
            .await
            .unwrap();
    assert_eq!(r.partis, 1);
    assert_eq!(etat(&x, x.p0).await, "parti");
    assert_eq!(etat_sortie(&x).await, "en_cours");
}

/// Élève sans exigences alors que la campagne est ouverte (ajouté après l'ouverture) : l'appel les recrée et il ne part
/// pas sans autorisation.
#[tokio::test]
async fn eleve_ajoute_apres_l_ouverture_ne_part_pas_sans_autorisation() {
    let Some(x) = suivi().await else { return };
    let prof = x.c.a(x.c.prof, Role::Prof);
    x.c.ent
        .voyage_campagne_ouvrir(
            &prof,
            x.s.id,
            crate::voyages_exigences_repo::CampagneSaisie {
                avec_image: false,
                avec_soins: false,
            },
        )
        .await
        .unwrap();
    sqlx::query(
        "DELETE FROM ent_sortie_exigence WHERE etablissement_id = $1 AND participant_id = $2",
    )
    .bind(x.c.etab)
    .bind(x.p0)
    .execute(x.c.ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("UPDATE ent_sortie SET etat = 'prete' WHERE etablissement_id = $1 AND id = $2")
        .bind(x.c.etab)
        .bind(x.s.id)
        .execute(x.c.ent.pool_verif())
        .await
        .unwrap();
    assert!(x
        .c
        .ent
        .voyage_appel_depart(
            &prof,
            x.s.id,
            AppelDepartSaisie {
                presents: vec![x.p0],
                trousses_absentes_confirmees: false
            }
        )
        .await
        .is_err());
    assert_eq!(etat(&x, x.p0).await, "inscrit");
}

/// VOY-191 : la trousse d'un élève présent non cochée « emportée » bloque l'appel (un nombre, jamais un nom) ; la confirmer le
/// laisse partir, avec trace au journal ; un absent n'oblige pas à emporter sa trousse.
#[tokio::test]
async fn trousse_non_emportee_bloque_l_appel_sauf_confirmation() {
    let Some(x) = suivi().await else { return };
    rendre_pret(&x).await;
    let eleve: uuid::Uuid = sqlx::query_scalar(
        "SELECT eleve_id FROM ent_sortie_participant WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(x.c.etab)
    .bind(x.p0)
    .fetch_one(x.c.ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_san_trousse (id, etablissement_id, nature, eleve_id, lieu, cree_par) VALUES ($1,$2,'eleve',$3,'Infirmerie',$4)")
        .bind(uuid::Uuid::new_v4())
        .bind(x.c.etab)
        .bind(eleve)
        .bind(x.c.sec)
        .execute(x.c.ent.pool_verif())
        .await
        .unwrap();
    let prof = x.c.a(x.c.prof, Role::Prof);
    // Présent sans trousse cochée : bloqué ; la sortie ne bouge pas.
    let bloque =
        x.c.ent
            .voyage_appel_depart(
                &prof,
                x.s.id,
                AppelDepartSaisie {
                    presents: vec![x.p0],
                    trousses_absentes_confirmees: false,
                },
            )
            .await;
    assert!(bloque.is_err());
    assert_eq!(etat_sortie(&x).await, "prete");
    assert_eq!(etat(&x, x.p0).await, "pret");
    // Confirmé : part, et le journal le dit sans nom.
    x.c.ent
        .voyage_appel_depart(
            &prof,
            x.s.id,
            AppelDepartSaisie {
                presents: vec![x.p0],
                trousses_absentes_confirmees: true,
            },
        )
        .await
        .unwrap();
    let apres: Option<String> = sqlx::query_scalar(
        "SELECT apres FROM ent_sortie_journal WHERE etablissement_id = $1 AND sortie_id = $2 AND action = 'appel_depart'",
    )
    .bind(x.c.etab)
    .bind(x.s.id)
    .fetch_one(x.c.ent.pool_verif())
    .await
    .unwrap();
    assert!(apres.unwrap().contains("1 trousse(s) non emportée(s)"));
}

/// VOY-284, VOY-285 : la direction voit les séances vidées et le professeur est prévenu une seule fois.
#[tokio::test]
async fn impact_sur_les_cours_et_avis_au_professeur_une_fois() {
    let Some(x) = suivi().await else { return };
    rendre_pret(&x).await;
    let pool = x.c.ent.pool_verif();
    let eleve = eleve_de(&x, x.p0).await;
    let (classe_id, code, annee): (uuid::Uuid, String, uuid::Uuid) = sqlx::query_as(
        "SELECT c.id, c.code, c.annee_id FROM ent_affectation af JOIN ent_classe c ON c.id = af.classe_id
          WHERE af.etablissement_id = $1 AND af.eleve_id = $2 AND af.classe_id IS NOT NULL LIMIT 1",
    )
    .bind(x.c.etab)
    .bind(eleve)
    .fetch_one(pool)
    .await
    .unwrap();
    let creneau = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_edt_creneau (id, etablissement_id, classe, matiere_libelle, prof_user_id, jour_semaine, heure_debut, heure_fin)
         SELECT $1,$2,$3,'Maths',$4, EXTRACT(ISODOW FROM debut AT TIME ZONE 'Europe/Paris')::int,
                (debut AT TIME ZONE 'Europe/Paris')::time, (debut AT TIME ZONE 'Europe/Paris')::time + interval '30 minutes'
           FROM ent_sortie WHERE id = $5",
    )
    .bind(creneau)
    .bind(x.c.etab)
    .bind(&code)
    .bind(x.c.prof)
    .bind(x.s.id)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_edt_seance (id, etablissement_id, annee_id, creneau_id, jour, classe_id, classe, prof_user_id, matiere_libelle, heure_debut, heure_fin)
         SELECT $1,$2,$3,$4,(debut AT TIME ZONE 'Europe/Paris')::date,$5,$6,$7,'Maths',
                (debut AT TIME ZONE 'Europe/Paris')::time, (debut AT TIME ZONE 'Europe/Paris')::time + interval '30 minutes'
           FROM ent_sortie WHERE id = $8",
    )
    .bind(uuid::Uuid::new_v4())
    .bind(x.c.etab)
    .bind(annee)
    .bind(creneau)
    .bind(classe_id)
    .bind(&code)
    .bind(x.c.prof)
    .bind(x.s.id)
    .execute(pool)
    .await
    .unwrap();
    let direction = x.c.a(x.c.dir, Role::Direction);
    let impact =
        x.c.ent
            .voyage_impact_cours(&direction, x.s.id)
            .await
            .unwrap();
    assert_eq!((impact.seances.len(), impact.professeurs), (1, 1));
    assert!(impact.seances[0].partants >= 1);
    let maintenant = chrono::Utc::now();
    for _ in 0..2 {
        x.c.ent
            .voyages_rappels_traiter(x.c.etab, maintenant)
            .await
            .unwrap();
    }
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'voyages.cours_impacte'",
    )
    .bind(x.c.etab)
    .bind(x.c.prof)
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(n, 1);
}

#[tokio::test]
async fn chambres_enregistrees_relues_et_exportees() {
    let Some(x) = suivi().await else { return };
    rendre_pret(&x).await;
    let a = x.c.a(x.c.dir, Role::Direction);
    let plan = x.c.ent.voyage_chambres(&a, x.s.id).await.unwrap();
    let p = plan
        .personnes
        .iter()
        .find_map(|p| p.participant_id)
        .unwrap();
    let saisie = vec![ent_types::voyages::ChambreDto {
        libelle: "101".into(),
        accessible: true,
        capacite: 4,
        participants: vec![p],
        ..Default::default()
    }];
    x.c.ent
        .voyage_chambres_enregistrer(&a, x.s.id, saisie.clone())
        .await
        .unwrap();
    // Un second enregistrement remplace le premier.
    x.c.ent
        .voyage_chambres_enregistrer(&a, x.s.id, saisie.clone())
        .await
        .unwrap();
    let relu = x.c.ent.voyage_chambres(&a, x.s.id).await.unwrap();
    assert_eq!(relu.chambres, saisie);
    let csv = x.c.ent.voyage_chambres_csv(&a, x.s.id).await.unwrap();
    assert!(csv.contains("101;oui;"), "{csv}");
}
