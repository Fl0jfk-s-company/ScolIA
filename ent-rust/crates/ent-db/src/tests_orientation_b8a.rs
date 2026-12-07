//! Socle 23, lot B8a « orientation : destinations et campagnes » : règles testées contre la base locale (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | BUL-302 catalogue des destinations : code unique, archivage, droits | `destinations_du_catalogue` |
//! | BUL-300, BUL-301 campagne : cohérence des étapes (ordre du mode), destinations, une par année et niveau | `campagne_creee_avec_ses_refus` |
//! | machine d'états en base, structure figée hors brouillon, dates décalées en active, journal | `campagne_active_figee_et_journalisee` |
//! | BUL-303 copie de la campagne de l'an passé : dates décalées, destinations archivées écartées | `copie_vers_l_annee_suivante` |

use super::*;
use crate::tests_agenda_ag0::labo;
use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use ent_types::orientation::*;
use uuid::Uuid;

const DIR: &str = "direction";
const CPE: &str = "cpe";
const PROF: &str = "prof";

/// Décembre 2026 pour la saisie ; du printemps 2027 pour la suite du circuit (les mois 1 à 8 sont en 2027).
fn t(m: u32, j: u32) -> DateTime<Utc> {
    let an = if m <= 8 { 2027 } else { 2026 };
    Utc.with_ymd_and_hms(an, m, j, 8, 0, 0).unwrap()
}

fn invalide<T: std::fmt::Debug>(r: Result<T, EntDbError>) {
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Invalide, _))),
        "{r:?}"
    );
}
fn en_conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) {
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Conflit, _))),
        "{r:?}"
    );
}
fn interdit<T: std::fmt::Debug>(r: Result<T, EntDbError>) {
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");
}
fn code<T: std::fmt::Debug>(r: Result<T, sqlx::Error>) -> Option<String> {
    match r {
        Err(sqlx::Error::Database(d)) => d.code().map(|c| c.to_string()),
        autre => panic!("échec de base attendu : {autre:?}"),
    }
}

fn dest(code: &str, nature: &str) -> DestinationSaisieDto {
    DestinationSaisieDto {
        code: code.into(),
        libelle: format!("Destination {code}"),
        nature: nature.into(),
        interne: true,
        niveau_cible_id: None,
        ordre: 0,
    }
}

fn etape(nature: &str, ouvre: DateTime<Utc>, jours: i64) -> EtapeSaisieDto {
    EtapeSaisieDto {
        nature: nature.into(),
        ouvre_le: ouvre,
        ferme_le: ouvre + Duration::days(jours),
    }
}

fn suffixe() -> String {
    Uuid::new_v4().simple().to_string()[..8].to_string()
}

struct Cadre {
    annee: Uuid,
    annee_suivante: Uuid,
    niveau: Uuid,
    d1: Uuid,
    d2: Uuid,
}

/// Un niveau propre au test (la campagne est unique par année et niveau), deux années, deux destinations.
async fn cadre(ent: &PgEnt, etab: Uuid, dir: Uuid) -> Cadre {
    let pool = ent.pool_verif();
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, $2)")
        .bind(etab)
        .bind(NaiveDate::from_ymd_opt(2026, 10, 1).unwrap())
        .fetch_one(pool)
        .await
        .unwrap();
    let (annee_suivante,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, $2)")
        .bind(etab)
        .bind(NaiveDate::from_ymd_opt(2027, 10, 1).unwrap())
        .fetch_one(pool)
        .await
        .unwrap();
    let niveau = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1,$2,$3,'Niveau test')")
        .bind(niveau)
        .bind(etab)
        .bind(format!("N{}", suffixe()))
        .execute(pool)
        .await
        .unwrap();
    let s = suffixe();
    let d1 = ent
        .creer_destination_a(
            etab,
            dir,
            DIR,
            &dest(&format!("seconde_{s}"), "niveau"),
            t(12, 1),
        )
        .await
        .unwrap()
        .id;
    let d2 = ent
        .creer_destination_a(etab, dir, DIR, &dest(&format!("pro_{s}"), "voie"), t(12, 1))
        .await
        .unwrap()
        .id;
    Cadre {
        annee,
        annee_suivante,
        niveau,
        d1,
        d2,
    }
}

fn saisie(c: &Cadre) -> CampagneSaisieDto {
    CampagneSaisieDto {
        annee_id: c.annee,
        niveau_id: c.niveau,
        libelle: "Orientation de troisième".into(),
        gabarit_code: "fiche_dialogue".into(),
        mode: "famille_dabord".into(),
        destinations: vec![
            CampagneDestinationDto {
                destination_id: c.d1,
                par_defaut: true,
            },
            CampagneDestinationDto {
                destination_id: c.d2,
                par_defaut: false,
            },
        ],
        etapes: vec![
            etape("demande_definitive", t(4, 1), 30),
            etape("demande_provisoire", t(12, 1), 60),
            etape("decision", t(6, 10), 3),
        ],
    }
}

#[tokio::test]
async fn destinations_du_catalogue() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof, cpe) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
        cast.cpe.user_id,
    );
    let s = suffixe();
    let c = format!("lycee_{s}");
    let d = ent
        .creer_destination_a(etab, dir, DIR, &dest(&c, "voie"), t(12, 1))
        .await
        .unwrap();
    assert!(!d.archivee);
    en_conflit(
        ent.creer_destination_a(etab, dir, DIR, &dest(&c, "voie"), t(12, 1))
            .await,
    );
    invalide(
        ent.creer_destination_a(etab, dir, DIR, &dest("Mauvais Code", "voie"), t(12, 1))
            .await,
    );
    invalide(
        ent.creer_destination_a(
            etab,
            dir,
            DIR,
            &dest(&format!("x_{s}"), "sanction"),
            t(12, 1),
        )
        .await,
    );
    // Ni le professeur ni le CPE ne gèrent le catalogue ; le CPE le lit, pas le professeur.
    interdit(
        ent.creer_destination_a(etab, prof, PROF, &dest(&format!("y_{s}"), "voie"), t(12, 1))
            .await,
    );
    interdit(
        ent.creer_destination_a(etab, cpe, CPE, &dest(&format!("z_{s}"), "voie"), t(12, 1))
            .await,
    );
    interdit(ent.lister_destinations_a(etab, prof, PROF, false).await);
    assert!(ent
        .lister_destinations_a(etab, cpe, CPE, false)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == d.id));
    // Archivée : disparaît de la liste courante, reste dans la liste complète ; rétablie ensuite.
    ent.modifier_destination_a(
        etab,
        dir,
        DIR,
        d.id,
        &DestinationMajDto {
            libelle: "Lycée pro".into(),
            ordre: Some(3),
            archivee: Some(true),
        },
        t(12, 2),
    )
    .await
    .unwrap();
    assert!(!ent
        .lister_destinations_a(etab, dir, DIR, false)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == d.id));
    let tout = ent
        .lister_destinations_a(etab, dir, DIR, true)
        .await
        .unwrap();
    let a = tout.iter().find(|x| x.id == d.id).unwrap();
    assert!(a.archivee && a.libelle == "Lycée pro" && a.ordre == 3);
    // Un renommage qui ne dit rien de l'ordre ni de l'archivage ne les change pas.
    ent.modifier_destination_a(
        etab,
        dir,
        DIR,
        d.id,
        &DestinationMajDto {
            libelle: "Lycée professionnel".into(),
            ordre: None,
            archivee: None,
        },
        t(12, 2),
    )
    .await
    .unwrap();
    let tout = ent
        .lister_destinations_a(etab, dir, DIR, true)
        .await
        .unwrap();
    let a = tout.iter().find(|x| x.id == d.id).unwrap();
    assert!(a.archivee && a.ordre == 3 && a.libelle == "Lycée professionnel");
    ent.modifier_destination_a(
        etab,
        dir,
        DIR,
        d.id,
        &DestinationMajDto {
            libelle: "Lycée pro".into(),
            ordre: Some(3),
            archivee: Some(false),
        },
        t(12, 3),
    )
    .await
    .unwrap();
    assert!(ent
        .lister_destinations_a(etab, dir, DIR, false)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == d.id));
    assert!(matches!(
        ent.modifier_destination_a(
            etab,
            dir,
            DIR,
            Uuid::new_v4(),
            &DestinationMajDto {
                libelle: "x".into(),
                ordre: None,
                archivee: None
            },
            t(12, 3)
        )
        .await,
        Err(EntDbError::Domain(_))
    ));
}

#[tokio::test]
async fn campagne_creee_avec_ses_refus() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof, cpe) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
        cast.cpe.user_id,
    );
    let c = cadre(&ent, etab, dir).await;
    // Droits.
    interdit(
        ent.creer_campagne_a(etab, prof, PROF, &saisie(&c), t(12, 1))
            .await,
    );
    interdit(
        ent.creer_campagne_a(etab, cpe, CPE, &saisie(&c), t(12, 1))
            .await,
    );
    // Cohérence des étapes.
    let mut b = saisie(&c);
    b.etapes.retain(|e| e.nature != "decision");
    invalide(ent.creer_campagne_a(etab, dir, DIR, &b, t(12, 1)).await);
    let mut b = saisie(&c);
    b.etapes.push(etape("decision", t(6, 20), 3));
    invalide(ent.creer_campagne_a(etab, dir, DIR, &b, t(12, 1)).await);
    let mut b = saisie(&c);
    b.etapes[2] = etape("decision", t(3, 1), 3); // s'ouvre avant la demande définitive
    invalide(ent.creer_campagne_a(etab, dir, DIR, &b, t(12, 1)).await);
    let mut b = saisie(&c);
    b.etapes[0].ferme_le = b.etapes[0].ouvre_le;
    invalide(ent.creer_campagne_a(etab, dir, DIR, &b, t(12, 1)).await);
    let mut b = saisie(&c);
    b.etapes.push(etape("inconnue", t(7, 1), 2));
    invalide(ent.creer_campagne_a(etab, dir, DIR, &b, t(12, 1)).await);
    let mut b = saisie(&c);
    b.mode = "au_hasard".into();
    invalide(ent.creer_campagne_a(etab, dir, DIR, &b, t(12, 1)).await);
    // Destinations.
    let mut b = saisie(&c);
    b.destinations[1].par_defaut = true;
    invalide(ent.creer_campagne_a(etab, dir, DIR, &b, t(12, 1)).await);
    let mut b = saisie(&c);
    b.destinations.clear();
    invalide(ent.creer_campagne_a(etab, dir, DIR, &b, t(12, 1)).await);
    let mut b = saisie(&c);
    b.destinations[1].destination_id = b.destinations[0].destination_id;
    invalide(ent.creer_campagne_a(etab, dir, DIR, &b, t(12, 1)).await);
    let mut b = saisie(&c);
    b.destinations[1].destination_id = Uuid::new_v4();
    invalide(ent.creer_campagne_a(etab, dir, DIR, &b, t(12, 1)).await);
    let mut b = saisie(&c);
    b.niveau_id = Uuid::new_v4();
    invalide(ent.creer_campagne_a(etab, dir, DIR, &b, t(12, 1)).await);
    // Rien n'a été créé par les refus ; la bonne passe, dans l'ordre du circuit.
    let ok = ent
        .creer_campagne_a(etab, dir, DIR, &saisie(&c), t(12, 1))
        .await
        .unwrap();
    assert_eq!(ok.etat, "brouillon");
    let natures: Vec<&str> = ok.etapes.iter().map(|e| e.nature.as_str()).collect();
    assert_eq!(
        natures,
        ["demande_provisoire", "demande_definitive", "decision"]
    );
    assert_eq!(
        ok.etapes.iter().map(|e| e.ordre).collect::<Vec<_>>(),
        [1, 3, 5]
    );
    assert_eq!(ok.destinations.len(), 2);
    assert_eq!(ok.destinations.iter().filter(|d| d.par_defaut).count(), 1);
    // Une seule campagne vivante par année et niveau.
    en_conflit(
        ent.creer_campagne_a(etab, dir, DIR, &saisie(&c), t(12, 2))
            .await,
    );
    // Mode « conseil d'abord » : la proposition précède la demande définitive.
    let mut autre = saisie(&c);
    autre.annee_id = c.annee_suivante;
    autre.mode = "conseil_dabord".into();
    autre.etapes = vec![
        etape("proposition", t(5, 1), 10),
        etape("demande_definitive", t(4, 1), 10), // avant la proposition : refusé dans ce mode
        etape("decision", t(6, 10), 3),
    ];
    invalide(ent.creer_campagne_a(etab, dir, DIR, &autre, t(12, 2)).await);
    autre.etapes[1] = etape("demande_definitive", t(5, 20), 10);
    let n = ent
        .creer_campagne_a(etab, dir, DIR, &autre, t(12, 2))
        .await
        .unwrap();
    assert_eq!(
        n.etapes.iter().map(|e| e.ordre).collect::<Vec<_>>(),
        [3, 4, 5]
    );
    // Lecture : le CPE suit, le professeur non.
    let vue = ent.voir_campagne_a(etab, cpe, CPE, ok.id).await.unwrap();
    assert_eq!(vue.id, ok.id);
    interdit(ent.voir_campagne_a(etab, prof, PROF, ok.id).await);
    let liste = ent
        .lister_campagnes_a(etab, cpe, CPE, Some(c.annee))
        .await
        .unwrap();
    assert!(liste.iter().any(|x| x.id == ok.id) && !liste.iter().any(|x| x.id == n.id));
    // Une destination archivée ne se propose plus.
    ent.modifier_destination_a(
        etab,
        dir,
        DIR,
        c.d2,
        &DestinationMajDto {
            libelle: "Archivée".into(),
            ordre: None,
            archivee: Some(true),
        },
        t(12, 3),
    )
    .await
    .unwrap();
    let mut b = saisie(&c);
    b.annee_id = c.annee_suivante;
    b.niveau_id = {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1,$2,$3,'Niveau bis')")
            .bind(id)
            .bind(etab)
            .bind(format!("M{}", suffixe()))
            .execute(ent.pool_verif())
            .await
            .unwrap();
        id
    };
    invalide(ent.creer_campagne_a(etab, dir, DIR, &b, t(12, 4)).await);
}

#[tokio::test]
async fn campagne_active_figee_et_journalisee() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, cpe) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.cpe.user_id,
    );
    let c = cadre(&ent, etab, dir).await;
    let pool = ent.pool_verif();
    let k = ent
        .creer_campagne_a(etab, dir, DIR, &saisie(&c), t(12, 1))
        .await
        .unwrap();
    // Brouillon : les dates se décalent ; l'ordre du circuit ne se renverse pas.
    let k1 = ent
        .ajuster_etape_a(
            etab,
            dir,
            DIR,
            k.id,
            &etape("decision", t(6, 12), 4),
            t(12, 2),
        )
        .await
        .unwrap();
    assert_eq!(k1.version, 2);
    invalide(
        ent.ajuster_etape_a(
            etab,
            dir,
            DIR,
            k.id,
            &etape("decision", t(2, 1), 4),
            t(12, 2),
        )
        .await,
    );
    invalide(
        ent.ajuster_etape_a(etab, dir, DIR, k.id, &etape("appel", t(7, 1), 4), t(12, 2))
            .await,
    );
    interdit(
        ent.ajuster_etape_a(
            etab,
            cpe,
            CPE,
            k.id,
            &etape("decision", t(6, 12), 4),
            t(12, 2),
        )
        .await,
    );
    // Une destination archivée depuis la création bloque l'activation ; rétablie, l'activation passe.
    ent.modifier_destination_a(
        etab,
        dir,
        DIR,
        c.d2,
        &DestinationMajDto {
            libelle: "Archivée".into(),
            ordre: None,
            archivee: Some(true),
        },
        t(12, 2),
    )
    .await
    .unwrap();
    en_conflit(ent.activer_campagne_a(etab, dir, DIR, k.id, t(12, 3)).await);
    ent.modifier_destination_a(
        etab,
        dir,
        DIR,
        c.d2,
        &DestinationMajDto {
            libelle: "Rétablie".into(),
            ordre: None,
            archivee: Some(false),
        },
        t(12, 2),
    )
    .await
    .unwrap();
    // Activation : on ne l'active qu'une fois.
    interdit(ent.activer_campagne_a(etab, cpe, CPE, k.id, t(12, 3)).await);
    let a = ent
        .activer_campagne_a(etab, dir, DIR, k.id, t(12, 3))
        .await
        .unwrap();
    assert_eq!(a.etat, "active");
    en_conflit(ent.activer_campagne_a(etab, dir, DIR, k.id, t(12, 3)).await);
    en_conflit(
        ent.abandonner_campagne_a(etab, dir, DIR, k.id, t(12, 3))
            .await,
    );
    // Active : les dates se décalent encore, la structure non (en base).
    ent.ajuster_etape_a(
        etab,
        dir,
        DIR,
        k.id,
        &etape("decision", t(6, 14), 4),
        t(12, 4),
    )
    .await
    .unwrap();
    assert_eq!(
        code(
            sqlx::query(
                "INSERT INTO orn_etape (id, etablissement_id, campagne_id, nature, ordre, ouvre_le, ferme_le) \
                 VALUES ($1,$2,$3,'appel',7,now(),now() + interval '1 day')"
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(k.id)
            .execute(pool)
            .await
        )
        .as_deref(),
        Some("23514")
    );
    assert_eq!(
        code(
            sqlx::query("DELETE FROM orn_campagne_destination WHERE etablissement_id = $1 AND campagne_id = $2")
                .bind(etab)
                .bind(k.id)
                .execute(pool)
                .await
        )
        .as_deref(),
        Some("23514")
    );
    assert_eq!(
        code(
            sqlx::query("UPDATE orn_etape SET nature = 'appel', ordre = 7 WHERE etablissement_id = $1 AND campagne_id = $2 AND nature = 'decision'")
                .bind(etab)
                .bind(k.id)
                .execute(pool)
                .await
        )
        .as_deref(),
        Some("23514")
    );
    // Année, niveau et mode ne changent qu'en brouillon ; une campagne ne se supprime pas.
    assert_eq!(
        code(
            sqlx::query("UPDATE orn_campagne SET mode = 'conseil_dabord' WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(k.id)
                .execute(pool)
                .await
        )
        .as_deref(),
        Some("23514")
    );
    assert_eq!(
        code(
            sqlx::query("DELETE FROM orn_campagne WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(k.id)
                .execute(pool)
                .await
        )
        .as_deref(),
        Some("23514")
    );
    // Transitions illégales refusées par la base ; le journal est en ajout seul.
    assert_eq!(
        code(
            sqlx::query(
                "UPDATE orn_campagne SET etat = 'archivee' WHERE etablissement_id = $1 AND id = $2"
            )
            .bind(etab)
            .bind(k.id)
            .execute(pool)
            .await
        )
        .as_deref(),
        Some("23514")
    );
    // On ne clôt pas sans geler d'abord ; une ligne de structure ne change pas de campagne.
    assert_eq!(
        code(
            sqlx::query(
                "UPDATE orn_campagne SET etat = 'close' WHERE etablissement_id = $1 AND id = $2"
            )
            .bind(etab)
            .bind(k.id)
            .execute(pool)
            .await
        )
        .as_deref(),
        Some("23514")
    );
    let autre = ent
        .creer_campagne_a(
            etab,
            dir,
            DIR,
            &saisie(&cadre(&ent, etab, dir).await),
            t(12, 4),
        )
        .await
        .unwrap();
    assert_eq!(
        code(
            sqlx::query("UPDATE orn_etape SET campagne_id = $3 WHERE etablissement_id = $1 AND campagne_id = $2 AND nature = 'decision'")
                .bind(etab)
                .bind(k.id)
                .bind(autre.id)
                .execute(pool)
                .await
        )
        .as_deref(),
        Some("23514")
    );
    sqlx::query("UPDATE orn_campagne SET etat = 'gelee' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(k.id)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("UPDATE orn_campagne SET etat = 'close' WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(k.id)
        .execute(pool)
        .await
        .unwrap();
    // Close : verrouillée.
    assert_eq!(
        code(
            sqlx::query(
                "UPDATE orn_campagne SET libelle = 'Autre' WHERE etablissement_id = $1 AND id = $2"
            )
            .bind(etab)
            .bind(k.id)
            .execute(pool)
            .await
        )
        .as_deref(),
        Some("23514")
    );
    en_conflit(
        ent.ajuster_etape_a(
            etab,
            dir,
            DIR,
            k.id,
            &etape("decision", t(6, 15), 4),
            t(12, 5),
        )
        .await,
    );
    let vers: Vec<String> = sqlx::query_scalar(
        "SELECT vers FROM orn_campagne_transition WHERE etablissement_id = $1 AND campagne_id = $2 ORDER BY cree_le, vers",
    )
    .bind(etab)
    .bind(k.id)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(vers.len(), 4, "{vers:?}");
    for v in ["brouillon", "active", "gelee", "close"] {
        assert!(vers.iter().any(|x| x == v), "{v} absent de {vers:?}");
    }
    assert_eq!(
        code(
            sqlx::query("DELETE FROM orn_campagne_transition WHERE etablissement_id = $1 AND campagne_id = $2")
                .bind(etab)
                .bind(k.id)
                .execute(pool)
                .await
        )
        .as_deref(),
        Some("23514")
    );
    // Une campagne en brouillon s'abandonne (archivée) et libère l'année et le niveau.
    let c2 = cadre(&ent, etab, dir).await;
    let b = ent
        .creer_campagne_a(etab, dir, DIR, &saisie(&c2), t(12, 6))
        .await
        .unwrap();
    let ab = ent
        .abandonner_campagne_a(etab, dir, DIR, b.id, t(12, 6))
        .await
        .unwrap();
    assert_eq!(ab.etat, "archivee");
    ent.creer_campagne_a(etab, dir, DIR, &saisie(&c2), t(12, 7))
        .await
        .unwrap();
}

#[tokio::test]
async fn copie_vers_l_annee_suivante() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, cpe) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.cpe.user_id,
    );
    let c = cadre(&ent, etab, dir).await;
    let k = ent
        .creer_campagne_a(etab, dir, DIR, &saisie(&c), t(12, 1))
        .await
        .unwrap();
    invalide(
        ent.copier_campagne_a(
            etab,
            dir,
            DIR,
            k.id,
            &CampagneCopieDto {
                annee_cible_id: c.annee,
                libelle: None,
            },
            t(12, 2),
        )
        .await,
    );
    interdit(
        ent.copier_campagne_a(
            etab,
            cpe,
            CPE,
            k.id,
            &CampagneCopieDto {
                annee_cible_id: c.annee_suivante,
                libelle: None,
            },
            t(12, 2),
        )
        .await,
    );
    // Une destination archivée entre-temps ne suit pas la copie.
    ent.modifier_destination_a(
        etab,
        dir,
        DIR,
        c.d2,
        &DestinationMajDto {
            libelle: "Archivée".into(),
            ordre: None,
            archivee: Some(true),
        },
        t(12, 3),
    )
    .await
    .unwrap();
    let copie = ent
        .copier_campagne_a(
            etab,
            dir,
            DIR,
            k.id,
            &CampagneCopieDto {
                annee_cible_id: c.annee_suivante,
                libelle: Some("Orientation 2027".into()),
            },
            t(12, 4),
        )
        .await
        .unwrap();
    assert_eq!(copie.etat, "brouillon");
    assert_eq!(copie.libelle, "Orientation 2027");
    assert_eq!(copie.annee_id, c.annee_suivante);
    assert_eq!(copie.niveau_id, c.niveau);
    assert_eq!(copie.mode, k.mode);
    assert_eq!(copie.destinations.len(), 1);
    assert_eq!(copie.destinations[0].destination_id, c.d1);
    let pool = ent.pool_verif();
    let (d_src,): (NaiveDate,) =
        sqlx::query_as("SELECT date_debut FROM ent_annee_scolaire WHERE id = $1")
            .bind(c.annee)
            .fetch_one(pool)
            .await
            .unwrap();
    let (d_cible,): (NaiveDate,) =
        sqlx::query_as("SELECT date_debut FROM ent_annee_scolaire WHERE id = $1")
            .bind(c.annee_suivante)
            .fetch_one(pool)
            .await
            .unwrap();
    let ecart = Duration::days((d_cible - d_src).num_days());
    assert_eq!(copie.etapes.len(), k.etapes.len());
    for (a, b) in k.etapes.iter().zip(&copie.etapes) {
        assert_eq!((a.nature.as_str(), a.ordre), (b.nature.as_str(), b.ordre));
        assert_eq!(a.ouvre_le + ecart, b.ouvre_le);
        assert_eq!(a.ferme_le + ecart, b.ferme_le);
    }
    // La source n'a pas bougé.
    let relue = ent.voir_campagne_a(etab, dir, DIR, k.id).await.unwrap();
    assert_eq!(relue, k);
    // Une seconde copie vers la même année : une campagne vit déjà pour ce niveau.
    en_conflit(
        ent.copier_campagne_a(
            etab,
            dir,
            DIR,
            k.id,
            &CampagneCopieDto {
                annee_cible_id: c.annee_suivante,
                libelle: None,
            },
            t(12, 5),
        )
        .await,
    );
}
