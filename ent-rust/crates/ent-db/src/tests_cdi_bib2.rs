//! Socle 45, lot BIB2 : catégories, cartes à jeton, prêt, retour, prolongation, déliement. Tests contre la base
//! locale (feature `labo`). Sans `ENT_DATABASE_URL`, scénarios ignorés.

use super::*;
use crate::cdi::*;
use crate::cdi_pret::*;
use crate::tests_cdi_bib3::ouvrir_cdi;
use crate::tests_evaluations::labo;
use chrono::Datelike;
use uuid::Uuid;

fn est_refus<T>(r: &Result<T, EntDbError>, nature: RefusMetier) -> bool {
    matches!(r, Err(EntDbError::Refus(n, _)) if *n == nature)
}

fn isbn_unique() -> String {
    let n = (Uuid::new_v4().as_u128() % 1_000_000_000) as u64;
    let corps = format!("978{:09}", n);
    let ch: Vec<u32> = corps.chars().map(|c| c.to_digit(10).unwrap()).collect();
    let s: u32 = ch
        .iter()
        .enumerate()
        .map(|(i, d)| if i % 2 == 0 { *d } else { 3 * d })
        .sum();
    format!("{corps}{}", (10 - s % 10) % 10)
}

async fn personne(ent: &PgEnt, etab: Uuid, nom: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_personne (id, etablissement_id, nom, prenom) VALUES ($1, $2, $3, 'Test')",
    )
    .bind(id)
    .bind(etab)
    .bind(nom)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    id
}

/// Un fonds de `n` exemplaires disponibles d'une même notice ; retourne leurs codes-barres.
async fn fonds(ent: &PgEnt, etab: Uuid, dir: Uuid, n: i32, nature: &str) -> Vec<String> {
    let loc = ent
        .cdi_localisation_poser_for_actor(
            etab,
            dir,
            "direction",
            PoserLocalisationCdi {
                id: None,
                libelle: format!("Prêt {}", Uuid::new_v4().simple()),
                site_id: None,
                salle_id: None,
                actif: true,
            },
        )
        .await
        .unwrap()
        .id;
    let notice = ent
        .cdi_notice_creer_for_actor(
            etab,
            dir,
            "direction",
            NoticeSaisie {
                nature: nature.into(),
                titre: format!("Prêtable {}", Uuid::new_v4().simple()),
                sous_titre: None,
                serie_id: None,
                rang_serie: None,
                editeur: None,
                collection: None,
                annee: None,
                isbn: Some(isbn_unique()),
                issn: None,
                langue: None,
                pages: None,
                niveau: None,
                genre_code: None,
                resume: None,
                cote: None,
                adaptation: None,
                avertissement: None,
                lien_ressource: None,
                origine: None,
                date_parution: None,
                auteurs: vec![],
                sujets: vec![],
                confirmer_doublon: false,
                version: None,
            },
        )
        .await
        .unwrap();
    ent.cdi_exemplaires_creer_for_actor(
        etab,
        dir,
        "direction",
        CreerExemplaires {
            notice_id: notice.id,
            nombre: n,
            localisation_id: loc,
            etat: None,
            acquisition_mode: None,
            acquis_le: None,
            prix_centimes: None,
            cote: None,
            code_barres: None,
        },
    )
    .await
    .unwrap()
    .into_iter()
    .map(|e| e.code_barres)
    .collect()
}

fn pret(jeton: &str, code: &str, motif: Option<&str>) -> OuvrirPret {
    OuvrirPret {
        jeton: jeton.into(),
        personne_id: None,
        code_barres: code.into(),
        derogation_motif: motif.map(str::to_string),
    }
}

#[tokio::test]
async fn droits_cartes_et_jeton_opaque() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir, prof) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    ent.cdi_categories_amorcer_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    // R-CDI1 : la direction et les professeurs n'ont pas le comptoir.
    let eleve = personne(&ent, etab, "Emprunteur").await;
    for (u, r) in [(dir, "direction"), (prof, "prof")] {
        assert!(
            matches!(
                ent.cdi_carte_emettre_for_actor(etab, u, r, eleve, "eleve_college")
                    .await,
                Err(EntDbError::Forbidden)
            ),
            "{r}"
        );
        assert!(
            matches!(
                ent.cdi_pret_retour_for_actor(
                    etab,
                    u,
                    r,
                    EnregistrerRetour {
                        code_barres: "x".into(),
                        etat: None
                    }
                )
                .await,
                Err(EntDbError::Forbidden)
            ),
            "{r}"
        );
    }
    let carte = ent
        .cdi_carte_emettre_for_actor(etab, adm, "admin", eleve, "eleve_college")
        .await
        .unwrap();
    assert_eq!(carte.jeton.len(), 64);
    // Seule l'empreinte est stockée : le jeton n'apparaît nulle part en base.
    let stocke: String =
        sqlx::query_scalar("SELECT jeton_empreinte FROM ent_pret_carte WHERE id = $1")
            .bind(carte.carte_id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_ne!(stocke, carte.jeton);
    assert!(stocke.starts_with("h1:"));
    let vue = ent
        .cdi_emprunteur_par_carte_for_actor(etab, adm, "admin", &carte.jeton)
        .await
        .unwrap();
    assert_eq!(
        (vue.personne_id, vue.categorie.as_str(), vue.en_cours),
        (eleve, "eleve_college", 0)
    );
    // Carte réémise : l'ancienne est révoquée ; carte inconnue : même message.
    let neuve = ent
        .cdi_carte_emettre_for_actor(etab, adm, "admin", eleve, "eleve_college")
        .await
        .unwrap();
    assert!(est_refus(
        &ent.cdi_emprunteur_par_carte_for_actor(etab, adm, "admin", &carte.jeton)
            .await,
        RefusMetier::Invalide
    ));
    assert!(est_refus(
        &ent.cdi_emprunteur_par_carte_for_actor(etab, adm, "admin", "inconnue")
            .await,
        RefusMetier::Invalide
    ));
    assert!(ent
        .cdi_emprunteur_par_carte_for_actor(etab, adm, "admin", &neuve.jeton)
        .await
        .is_ok());
    // Personne d'un autre établissement ou inexistante : refusée.
    assert!(ent
        .cdi_carte_emettre_for_actor(etab, adm, "admin", Uuid::new_v4(), "eleve_college")
        .await
        .is_err());
    // Une carte ne se supprime pas.
    assert!(sqlx::query("DELETE FROM ent_pret_carte WHERE id = $1")
        .bind(neuve.carte_id)
        .execute(ent.pool_verif())
        .await
        .is_err());
}

#[tokio::test]
async fn pret_retour_prolongation_et_derogations() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.direction.user_id,
    );
    let cats = ent
        .cdi_categories_amorcer_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    let college = cats.iter().find(|c| c.code == "eleve_college").unwrap();
    // Maximum 3, 21 jours, 1 prolongation : valeurs par défaut prêtes (D-023). Une catégorie déjà réglée n'est pas écrasée.
    assert!(college.max_documents >= 1 && college.duree_jours >= 1);
    let reglee = ent
        .cdi_categorie_regler_for_actor(
            etab,
            dir,
            "direction",
            college.id,
            ReglerCategorie {
                max_documents: 2,
                duree_jours: 14,
                prolongations: 1,
                reservation: true,
                version: college.version,
            },
        )
        .await
        .unwrap();
    assert!(est_refus(
        &ent.cdi_categorie_regler_for_actor(
            etab,
            dir,
            "direction",
            college.id,
            ReglerCategorie {
                max_documents: 2,
                duree_jours: 14,
                prolongations: 1,
                reservation: true,
                version: college.version
            }
        )
        .await,
        RefusMetier::Conflit
    ));
    assert!(est_refus(
        &ent.cdi_categorie_regler_for_actor(
            etab,
            dir,
            "direction",
            college.id,
            ReglerCategorie {
                max_documents: 2,
                duree_jours: 0,
                prolongations: 1,
                reservation: true,
                version: reglee.version
            }
        )
        .await,
        RefusMetier::Invalide
    ));
    let eleve = personne(&ent, etab, "Lecteur").await;
    let jeton = ent
        .cdi_carte_emettre_for_actor(etab, adm, "admin", eleve, "eleve_college")
        .await
        .unwrap()
        .jeton;
    let codes = fonds(&ent, etab, dir, 4, "livre").await;
    // Deux prêts, puis le maximum atteint (2) bloque le troisième, dérogeable avec un motif.
    let p1 = ent
        .cdi_pret_ouvrir_for_actor(etab, adm, "admin", pret(&jeton, &codes[0], None))
        .await
        .unwrap();
    let hui = domain_eleve::horloge::jour_paris();
    assert_eq!(
        p1.echeance,
        ent.cdi_prochaine_ouverture(etab, hui + chrono::Duration::days(14))
            .await
            .unwrap()
    );
    ent.cdi_pret_ouvrir_for_actor(etab, adm, "admin", pret(&jeton, &codes[1], None))
        .await
        .unwrap();
    assert!(est_refus(
        &ent.cdi_pret_ouvrir_for_actor(etab, adm, "admin", pret(&jeton, &codes[2], None))
            .await,
        RefusMetier::Conflit
    ));
    assert!(
        est_refus(
            &ent.cdi_pret_ouvrir_for_actor(etab, adm, "admin", pret(&jeton, &codes[2], Some("x")))
                .await,
            RefusMetier::Invalide
        ),
        "motif trop court"
    );
    ent.cdi_pret_ouvrir_for_actor(
        etab,
        adm,
        "admin",
        pret(
            &jeton,
            &codes[2],
            Some("projet de classe, accord du documentaliste"),
        ),
    )
    .await
    .unwrap();
    // R-CDI23/R-CDI9 : un exemplaire prêté ne se prête pas deux fois, même à un autre emprunteur avec dérogation.
    let autre = personne(&ent, etab, "Autre").await;
    let jeton2 = ent
        .cdi_carte_emettre_for_actor(etab, adm, "admin", autre, "eleve_college")
        .await
        .unwrap()
        .jeton;
    assert!(est_refus(
        &ent.cdi_pret_ouvrir_for_actor(
            etab,
            adm,
            "admin",
            pret(&jeton2, &codes[0], Some("essai de double prêt"))
        )
        .await,
        RefusMetier::Conflit
    ));
    // Comptes et prêts en cours : le comptoir voit les titres, l'identité reste minimale.
    let v = ent
        .cdi_emprunteur_par_carte_for_actor(etab, adm, "admin", &jeton)
        .await
        .unwrap();
    assert_eq!((v.en_cours, v.en_retard), (3, 0));
    assert_eq!(
        ent.cdi_prets_en_cours_for_actor(etab, adm, "admin", &jeton)
            .await
            .unwrap()
            .len(),
        3
    );
    // Prolongation : une fois, puis refus ; l'échéance repart d'aujourd'hui au plus tôt.
    let prol = ent
        .cdi_pret_prolonger_for_actor(etab, adm, "admin", p1.id)
        .await
        .unwrap();
    assert_eq!(prol.prolongations, 1);
    assert!(prol.echeance > p1.echeance);
    assert!(est_refus(
        &ent.cdi_pret_prolonger_for_actor(etab, adm, "admin", p1.id)
            .await,
        RefusMetier::Conflit
    ));
    // Un retard bloque le prêt suivant (R-CDI7) mais pas autre chose : on le simule en reculant l'échéance.
    sqlx::query("UPDATE ent_pret SET echeance = $2 WHERE id = $1")
        .bind(p1.id)
        .bind(hui - chrono::Duration::days(3))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(
        ent.cdi_emprunteur_par_carte_for_actor(etab, adm, "admin", &jeton)
            .await
            .unwrap()
            .en_retard,
        1
    );
    // Retour : n'importe quand, jamais bloquant ; le retard est signalé, l'exemplaire revient disponible.
    let r = ent
        .cdi_pret_retour_for_actor(
            etab,
            adm,
            "admin",
            EnregistrerRetour {
                code_barres: codes[0].clone(),
                etat: Some("use".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!((r.resultat, r.en_retard), ("rendu", true));
    let ex = ent
        .cdi_exemplaire_par_code_for_actor(etab, adm, "admin", &codes[0])
        .await
        .unwrap();
    assert_eq!(
        (ex.statut.as_str(), ex.etat.as_str()),
        ("disponible", "use")
    );
    // Retour d'un exemplaire qui n'était pas prêté : anomalie consignée, pas d'erreur.
    let a = ent
        .cdi_pret_retour_for_actor(
            etab,
            adm,
            "admin",
            EnregistrerRetour {
                code_barres: codes[3].clone(),
                etat: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(a.resultat, "anomalie");
    let anomalies: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_pret_fait WHERE exemplaire_id = $1 AND type = 'retour_sans_pret'",
    )
    .bind(a.exemplaire_id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(anomalies, 1);
    // Un exemplaire rendu « hors service » ne revient pas en circulation.
    let r = ent
        .cdi_pret_retour_for_actor(
            etab,
            adm,
            "admin",
            EnregistrerRetour {
                code_barres: codes[1].clone(),
                etat: Some("hors_service".into()),
            },
        )
        .await
        .unwrap();
    assert_eq!(r.resultat, "rendu");
    assert_eq!(
        ent.cdi_exemplaire_par_code_for_actor(etab, adm, "admin", &codes[1])
            .await
            .unwrap()
            .statut,
        "en_reparation"
    );
    // Un prêt clos ne se modifie plus ni ne se supprime.
    assert!(
        sqlx::query("UPDATE ent_pret SET echeance = echeance + 1 WHERE id = $1")
            .bind(p1.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(sqlx::query("DELETE FROM ent_pret WHERE id = $1")
        .bind(p1.id)
        .execute(ent.pool_verif())
        .await
        .is_err());
}

#[tokio::test]
async fn deliement_des_prets_rendus_et_duree_des_dvd() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.direction.user_id,
    );
    ent.cdi_categories_amorcer_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    let eleve = personne(&ent, etab, "Délié").await;
    let jeton = ent
        .cdi_carte_emettre_for_actor(etab, adm, "admin", eleve, "personnel")
        .await
        .unwrap()
        .jeton;
    // DVD : une semaine, même pour une catégorie à 8 semaines (valeur par défaut des natures courtes).
    let dvd = fonds(&ent, etab, dir, 1, "dvd").await;
    let p = ent
        .cdi_pret_ouvrir_for_actor(etab, adm, "admin", pret(&jeton, &dvd[0], None))
        .await
        .unwrap();
    let dans_sept_jours = domain_eleve::horloge::jour_paris() + chrono::Duration::days(7);
    assert_eq!(
        p.echeance,
        ent.cdi_prochaine_ouverture(etab, dans_sept_jours)
            .await
            .unwrap()
    );
    ent.cdi_pret_retour_for_actor(
        etab,
        adm,
        "admin",
        EnregistrerRetour {
            code_barres: dvd[0].clone(),
            etat: None,
        },
    )
    .await
    .unwrap();
    // Trop récent : rien n'est délié ; puis le retour est vieilli au-delà du délai (30 jours par défaut).
    ent.cdi_prets_delier(etab).await.unwrap();
    let lie: Option<Uuid> =
        sqlx::query_scalar("SELECT emprunteur_personne_id FROM ent_pret WHERE id = $1")
            .bind(p.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(
        lie,
        Some(eleve),
        "le lien reste tant que le délai n'est pas écoulé"
    );
    sqlx::query("ALTER TABLE ent_pret DISABLE TRIGGER ent_pret_garde")
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("UPDATE ent_pret SET rendu_le = now() - interval '45 days' WHERE id = $1")
        .bind(p.id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("ALTER TABLE ent_pret ENABLE TRIGGER ent_pret_garde")
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        ent.cdi_prets_delier_for_actor(etab, dir, "direction")
            .await
            .unwrap()
            >= 1
    );
    let ligne = sqlx::query(
        "SELECT emprunteur_personne_id, delie_le, categorie_id FROM ent_pret WHERE id = $1",
    )
    .bind(p.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    use sqlx::Row;
    assert!(
        ligne
            .get::<Option<Uuid>, _>("emprunteur_personne_id")
            .is_none(),
        "R-CDI2 : plus de lien nominatif"
    );
    assert!(ligne
        .get::<Option<chrono::DateTime<chrono::Utc>>, _>("delie_le")
        .is_some());
    // Les faits n'ont aucune colonne d'emprunteur : ils ne rendent jamais le lien après déliement.
    let colonnes: i64 = sqlx::query_scalar("SELECT count(*) FROM information_schema.columns WHERE table_name = 'ent_pret_fait' AND column_name LIKE '%emprunteur%'")
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(colonnes, 0);
    // Un prêt délié ne se modifie plus.
    assert!(
        sqlx::query("UPDATE ent_pret SET etat_retour = 'neuf' WHERE id = $1")
            .bind(p.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}

/// Relance et « À faire » d'un prêt en retard : l'emprunteur lui-même (compte) est prévenu une fois par palier (ENT, e-mail), la tâche
/// est dans son « À faire » et disparaît au retour ; un emprunteur sans compte n'a ni avis ni tâche (R-CDI4 : jamais de liste pour le
/// personnel).
#[tokio::test]
async fn pret_en_retard_relance_l_emprunteur_et_alimente_son_a_faire() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.direction.user_id,
    );
    ent.cdi_categories_amorcer_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    let lecteur = cast.parent_lea.user_id;
    let personne_lecteur: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2 LIMIT 1",
    )
    .bind(etab)
    .bind(lecteur)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let sans_compte = personne(&ent, etab, "Sans compte").await;
    let codes = fonds(&ent, etab, dir, 2, "livre").await;
    let jeton = ent
        .cdi_carte_emettre_for_actor(etab, adm, "admin", personne_lecteur, "personnel")
        .await
        .unwrap()
        .jeton;
    let jeton_sc = ent
        .cdi_carte_emettre_for_actor(etab, adm, "admin", sans_compte, "personnel")
        .await
        .unwrap()
        .jeton;
    ent.cdi_pret_ouvrir_for_actor(etab, adm, "admin", pret(&jeton, &codes[0], None))
        .await
        .unwrap();
    ent.cdi_pret_ouvrir_for_actor(etab, adm, "admin", pret(&jeton_sc, &codes[1], None))
        .await
        .unwrap();
    // Un lundi à venir : aucune relance ne part le week-end (R-CDI8), et les jours ajoutés restent en semaine.
    let aujourdhui = ent.aujourdhui_etablissement(etab).await.unwrap();
    let jour = aujourdhui
        + chrono::Duration::days(7 - i64::from(aujourdhui.weekday().num_days_from_monday()));
    let nb = |sql: &'static str| {
        let ent = &ent;
        async move {
            let (n,): (i64,) = sqlx::query_as(sql)
                .bind(etab)
                .bind(lecteur)
                .fetch_one(ent.pool_verif())
                .await
                .unwrap();
            n
        }
    };
    let relances = "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'cdi.pret_en_retard'";
    // Pas en retard : rien.
    assert_eq!(ent.cdi_relances_retard_au(etab, jour).await.unwrap(), 0);
    assert_eq!(nb(relances).await, 0);
    // Les deux prêts passent en retard de trois jours.
    sqlx::query(
        "UPDATE ent_pret SET echeance = $2 WHERE etablissement_id = $1 AND etat = 'ouvert'",
    )
    .bind(etab)
    .bind(jour - chrono::Duration::days(3))
    .execute(ent.pool_verif())
    .await
    .unwrap();
    ent.cdi_relances_retard_au(etab, jour).await.unwrap();
    assert_eq!(
        nb(relances).await,
        1,
        "palier 1, à l'emprunteur qui a un compte"
    );
    ent.cdi_relances_retard_au(etab, jour).await.unwrap();
    assert_eq!(nb(relances).await, 1, "un passage rejoué ne renvoie rien");
    // Sept jours de retard : un rappel.
    ent.cdi_relances_retard_au(etab, jour + chrono::Duration::days(7))
        .await
        .unwrap();
    assert_eq!(nb(relances).await, 2, "rappel à sept jours");
    let (titres,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND kind = 'cdi.pret_en_retard' AND (titre ~* 'prétable' OR corps ~* 'prétable')",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(titres, 0, "aucun titre d'ouvrage dans l'avis");
    // À faire : une tâche pour l'emprunteur (rapprochement), aucune ligne pour le personnel.
    // La tâche se juge au jour réel : le retard est reposé par rapport à aujourd'hui.
    sqlx::query(
        "UPDATE ent_pret SET echeance = $2 WHERE etablissement_id = $1 AND etat = 'ouvert'",
    )
    .bind(etab)
    .bind(aujourdhui - chrono::Duration::days(3))
    .execute(ent.pool_verif())
    .await
    .unwrap();
    ent.rapprocher_afaire(etab, chrono::Utc::now())
        .await
        .unwrap();
    // Instant d'affichage décalé de trois jours : hors plage calme (week-end, nuit), la tâche est visible quel que soit le moment du test.
    let mes_taches = |user: Uuid, role: &'static str| {
        let ent = &ent;
        async move {
            ent.a_faire_de(
                etab,
                user,
                role,
                chrono::Utc::now() + chrono::Duration::days(3),
            )
            .await
            .unwrap()
            .taches
            .iter()
            .filter(|t| t.nature == "cdi.rendre_pret")
            .count()
        }
    };
    assert_eq!(mes_taches(lecteur, "parent").await, 1);
    assert_eq!(mes_taches(adm, "admin").await, 0);
    assert_eq!(mes_taches(dir, "direction").await, 0);
    // Retour de l'ouvrage : la tâche disparaît aussitôt (revérifiée à l'affichage).
    ent.cdi_pret_retour_for_actor(
        etab,
        adm,
        "admin",
        EnregistrerRetour {
            code_barres: codes[0].clone(),
            etat: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(mes_taches(lecteur, "parent").await, 0);
}

/// R-CDI8 et CDI-168 : l'échéance d'un prêt glisse hors des vacances saisies après coup ; le passage est idempotent.
#[tokio::test]
async fn les_vacances_reportent_les_echeances_ouvertes() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.direction.user_id,
    );
    ouvrir_cdi(&ent, etab, dir).await;
    ent.cdi_categories_amorcer_for_actor(etab, adm, "admin")
        .await
        .unwrap();
    let lecteur = personne(&ent, etab, "Vacancier").await;
    let codes = fonds(&ent, etab, dir, 1, "livre").await;
    let jeton = ent
        .cdi_carte_emettre_for_actor(etab, adm, "admin", lecteur, "personnel")
        .await
        .unwrap()
        .jeton;
    let p = ent
        .cdi_pret_ouvrir_for_actor(etab, adm, "admin", pret(&jeton, &codes[0], None))
        .await
        .unwrap();
    let reprise = p.echeance + chrono::Duration::days(14);
    sqlx::query("INSERT INTO ent_periode_vacances (id, etablissement_id, libelle, kind, debut, fin, created_by_user_id) VALUES ($1,$2,'Essai','vacances',$3,$4,$5)")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(p.echeance)
        .bind(reprise - chrono::Duration::days(1))
        .bind(dir)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    assert!(ent.cdi_echeances_reporter(etab, jour).await.unwrap() >= 1);
    let (echeance,): (chrono::NaiveDate,) =
        sqlx::query_as("SELECT echeance FROM ent_pret WHERE id = $1")
            .bind(p.id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(echeance >= reprise, "{echeance} avant la reprise {reprise}");
    assert_eq!(
        ent.cdi_echeances_reporter(etab, jour).await.unwrap(),
        0,
        "rejoué : rien"
    );
}

/// CDI-111 : la direction confie le comptoir sans détenir le droit de prêter, et ne se l'attribue pas.
#[tokio::test]
async fn la_direction_habilite_le_comptoir_sans_se_le_donner() {
    use crate::droits_repo::{Droit, RoleSaisie};
    use ent_auth::{Action, Portee};
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    let droit = |action| Droit {
        action,
        portee: Portee::Etablissement,
        cibles: vec![],
    };
    let saisie = RoleSaisie {
        nom: format!("Documentaliste {}", Uuid::new_v4().simple()),
        description: None,
        modele: None,
        droits: vec![
            droit(Action::CdiLire),
            droit(Action::CdiPreter),
            droit(Action::CdiCataloguer),
        ],
    };
    let role = ent
        .creer_role_for_actor(etab, dir, "direction", saisie)
        .await
        .expect("la direction crée le rôle");
    assert!(
        ent.attribuer_role_for_actor(etab, dir, "direction", role.id, dir, None)
            .await
            .is_err(),
        "jamais à soi-même"
    );
    ent.attribuer_role_for_actor(etab, dir, "direction", role.id, prof, None)
        .await
        .expect("attribution au documentaliste");
    ent.cdi_personnes_chercher_for_actor(etab, prof, "prof", "zz")
        .await
        .expect("le documentaliste tient le comptoir");
}
