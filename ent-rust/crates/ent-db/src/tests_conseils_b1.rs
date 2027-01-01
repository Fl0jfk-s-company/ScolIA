//! Socle 23, lot B1 « conseils de classe : modèle et planification » : règles testées contre la base locale (feature
//! `labo`) ; sans `ENT_DATABASE_URL`, scénarios ignorés en local (échec explicite en CI). Chaque test crée sa propre
//! période (code unique) : aucun ne dépend d'un autre ni de l'heure réelle.
//!
//! | Règle | Test |
//! |---|---|
//! | R-B4 aucune mention « avertissement » ni « blâme » (service et SQL) | `mentions_sans_sanction` |
//! | R-B2 machine d'états et verrou en base, journal d'ajout seul | `machine_d_etats_et_verrou_en_base` |
//! | §7.2 un conseil par (classe, période), refus avant l'arrêt, avertissements | `planification_refus_et_avertissements` |
//! | §7.2 salle prise, report, annulation motivée | `report_annulation_et_salle` |
//! | CB-01 présidence déléguée | `presidence_deleguee` |
//! | BUL-105 série tout ou rien | `serie_tout_ou_rien` |
//! | BUL-109, R-B6 participants | `participants_et_invite_pour_un_cas` |
//! | droits (D-017), événements sans texte | `droits_et_evenements` |

use super::*;
use crate::tests_agenda_ag0::labo;
use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use domain_eleve::DomainError;
use ent_types::conseils::*;
use serde_json::json;
use sqlx::PgPool;
use uuid::Uuid;

const DIR: &str = "direction";
const SEC: &str = "administratif";
const PROF: &str = "prof";

fn t(j: u32, h: u32, m: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, j, h, m, 0).unwrap()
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

struct Cadre {
    periode: Uuid,
    classes: Vec<Uuid>,
}

/// Une période propre au test (arrêt le 1ᵉʳ décembre 2026) et trois classes de l'année courante.
async fn cadre(ent: &PgEnt, etab: Uuid) -> Cadre {
    let pool: &PgPool = ent.pool_verif();
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, $2)")
        .bind(etab)
        .bind(NaiveDate::from_ymd_opt(2026, 10, 1).unwrap())
        .fetch_one(pool)
        .await
        .unwrap();
    let periode = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_periode (id, etablissement_id, annee_id, code, libelle, kind, date_debut, date_fin, date_arret_notes) \
         VALUES ($1,$2,$3,$4,'Trimestre test','trimestre','2026-09-01','2026-12-20','2026-12-01')",
    )
    .bind(periode)
    .bind(etab)
    .bind(annee)
    .bind(format!("B1{}", &periode.simple().to_string()[..10]))
    .execute(pool)
    .await
    .unwrap();
    let classes: Vec<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_classe WHERE etablissement_id = $1 AND annee_id = $2 ORDER BY code LIMIT 3",
    )
    .bind(etab)
    .bind(annee)
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(
        classes.len() >= 3,
        "le labo fournit au moins 3 classes : {classes:?}"
    );
    Cadre { periode, classes }
}

fn conseil(c: &Cadre, classe: usize, debut: DateTime<Utc>, president: Uuid) -> ConseilSaisieDto {
    ConseilSaisieDto {
        classe_id: c.classes[classe],
        periode_id: c.periode,
        serie_id: None,
        debut,
        fin: None,
        salle_id: None,
        president_user_id: president,
        secretaire_user_id: None,
    }
}

async fn evenements(ent: &PgEnt, etab: Uuid, type_event: &str) -> Vec<serde_json::Value> {
    sqlx::query_scalar::<_, serde_json::Value>(
        "SELECT payload FROM ent_metier_event WHERE etablissement_id = $1 AND type = $2 ORDER BY created_at, id",
    )
    .bind(etab)
    .bind(type_event)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap()
}

#[tokio::test]
async fn mentions_sans_sanction() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let code = format!("m{}", &Uuid::new_v4().simple().to_string()[..8]);
    let saisie = |code: &str, libelle: &str, nature: &str| MentionTypeSaisieDto {
        code: code.into(),
        libelle: libelle.into(),
        nature: nature.into(),
        imprimee: true,
        ordre: 1,
        regle_moyenne_min: Some(14.0),
        regle_aucune_sous: None,
        regle_absences_nj_max: Some(3),
    };
    let m = ent
        .creer_mention_type_a(
            etab,
            dir,
            DIR,
            &saisie(&code, "Compliments", "distinction"),
            t(1, 8, 0),
        )
        .await
        .unwrap();
    assert_eq!((m.libelle.as_str(), m.archivee), ("Compliments", false));
    // R-B4 : sanctions refusées, quelle que soit la casse ou l'accent.
    for l in ["Avertissement travail", "BLÂME", "blame conduite"] {
        invalide(
            ent.creer_mention_type_a(
                etab,
                dir,
                DIR,
                &saisie("autre1", l, "mise_en_garde"),
                t(1, 8, 0),
            )
            .await,
        );
    }
    invalide(
        ent.creer_mention_type_a(
            etab,
            dir,
            DIR,
            &saisie("avertissement", "Mise en garde", "mise_en_garde"),
            t(1, 8, 0),
        )
        .await,
    );
    invalide(
        ent.creer_mention_type_a(
            etab,
            dir,
            DIR,
            &saisie("Mauvais Code", "X", "distinction"),
            t(1, 8, 0),
        )
        .await,
    );
    invalide(
        ent.creer_mention_type_a(
            etab,
            dir,
            DIR,
            &saisie("autre2", "X", "inconnue"),
            t(1, 8, 0),
        )
        .await,
    );
    en_conflit(
        ent.creer_mention_type_a(
            etab,
            dir,
            DIR,
            &saisie(&code, "Autre", "distinction"),
            t(1, 8, 0),
        )
        .await,
    );
    // La base refuse aussi, sans passer par le service.
    let r = sqlx::query(
        "INSERT INTO cns_mention_type (id, etablissement_id, code, libelle, nature) VALUES ($1,$2,'direct1','Avertissement conduite','mise_en_garde')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .execute(ent.pool_verif())
    .await;
    assert!(r.is_err(), "la contrainte SQL refuse « avertissement »");
    // Archivage : la mention reste lisible, en dernier.
    ent.archiver_mention_type_a(etab, dir, DIR, m.id, t(2, 8, 0))
        .await
        .unwrap();
    let l = ent.lister_mentions_types_a(etab, dir, DIR).await.unwrap();
    assert!(l.iter().any(|x| x.id == m.id && x.archivee));
    assert!(matches!(
        ent.archiver_mention_type_a(etab, dir, DIR, m.id, t(2, 9, 0))
            .await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
}

#[tokio::test]
async fn machine_d_etats_et_verrou_en_base() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let c = cadre(&ent, etab).await;
    let cn = ent
        .planifier_conseil_a(
            etab,
            dir,
            DIR,
            &conseil(&c, 0, t(10, 18, 0), dir),
            t(1, 8, 0),
        )
        .await
        .unwrap();
    assert_eq!(cn.etat, "planifie");
    let pool = ent.pool_verif();
    let maj = |sql: &'static str| {
        let (id, pool) = (cn.id, pool.clone());
        async move { sqlx::query(sql).bind(id).execute(&pool).await }
    };
    // Transitions interdites : refusées par la base elle-même.
    assert!(
        maj("UPDATE cns_conseil SET etat = 'tenu', tenu_le = now() WHERE id = $1")
            .await
            .is_err()
    );
    assert!(
        maj("UPDATE cns_conseil SET etat = 'en_seance' WHERE id = $1")
            .await
            .is_err()
    );
    assert!(
        maj("UPDATE cns_conseil SET etat = 'clos', tenu_le = now() WHERE id = $1")
            .await
            .is_err()
    );
    assert!(
        maj("DELETE FROM cns_conseil WHERE id = $1").await.is_err(),
        "un conseil ne se supprime pas"
    );
    // La classe et la période ne changent jamais.
    assert!(maj("UPDATE cns_conseil SET classe_id = (SELECT id FROM ent_classe WHERE id <> cns_conseil.classe_id LIMIT 1) WHERE id = $1").await.is_err());
    // Un report n'est possible qu'avant la séance : en base aussi, la date ne bouge plus une fois en séance.
    // Chemin légitime : planifié → préparé → en séance → tenu.
    maj("UPDATE cns_conseil SET etat = 'prepare' WHERE id = $1")
        .await
        .unwrap();
    maj("UPDATE cns_conseil SET etat = 'en_seance' WHERE id = $1")
        .await
        .unwrap();
    maj("UPDATE cns_conseil SET etat = 'tenu', tenu_le = now() WHERE id = $1")
        .await
        .unwrap();
    // Verrou (R-B2) : plus rien d'autre que l'état ne change ; le service refuse aussi.
    assert!(
        maj("UPDATE cns_conseil SET debut = debut + interval '1 day' WHERE id = $1")
            .await
            .is_err()
    );
    assert!(
        maj("UPDATE cns_conseil SET president_user_id = secretaire_user_id WHERE id = $1")
            .await
            .is_err()
    );
    en_conflit(
        ent.reporter_conseil_a(
            etab,
            dir,
            DIR,
            cn.id,
            &ConseilReportDto {
                debut: t(11, 18, 0),
                fin: None,
                salle_id: None,
                motif: "essai".into(),
            },
            t(5, 8, 0),
        )
        .await,
    );
    en_conflit(
        ent.annuler_conseil_a(
            etab,
            dir,
            DIR,
            cn.id,
            &MotifDto {
                motif: "essai".into(),
            },
            t(5, 8, 0),
        )
        .await,
    );
    en_conflit(
        ent.definir_secretaire_a(etab, dir, DIR, cn.id, Some(cast.cpe.user_id), t(5, 8, 0))
            .await,
    );
    // Réouverture : motif et durée obligatoires (contraintes) ; puis retour à « tenu ».
    assert!(
        maj("UPDATE cns_conseil SET etat = 'reouvert' WHERE id = $1")
            .await
            .is_err()
    );
    maj("UPDATE cns_conseil SET etat = 'reouvert', motif_etat_texte = 'erreur de saisie', rouvert_jusqu_au = now() + interval '48 hours' WHERE id = $1")
        .await
        .unwrap();
    maj("UPDATE cns_conseil SET etat = 'tenu' WHERE id = $1")
        .await
        .unwrap();
    maj("UPDATE cns_conseil SET etat = 'clos' WHERE id = $1")
        .await
        .unwrap();
    assert!(
        maj("UPDATE cns_conseil SET etat = 'tenu' WHERE id = $1")
            .await
            .is_err(),
        "clos est terminal"
    );
    // Journal : chaque transition a laissé sa trace, dans l'ordre, et le journal est en ajout seul.
    let j = ent
        .transitions_conseil_a(etab, dir, DIR, cn.id)
        .await
        .unwrap();
    let suite: Vec<(Option<&str>, &str)> = j
        .iter()
        .map(|x| (x.de.as_deref(), x.vers.as_str()))
        .collect();
    assert_eq!(
        suite,
        vec![
            (None, "planifie"),
            (Some("planifie"), "prepare"),
            (Some("prepare"), "en_seance"),
            (Some("en_seance"), "tenu"),
            (Some("tenu"), "reouvert"),
            (Some("reouvert"), "tenu"),
            (Some("tenu"), "clos"),
        ]
    );
    assert_eq!(j[4].motif.as_deref(), Some("erreur de saisie"));
    let r = sqlx::query("UPDATE cns_conseil_transition SET vers = 'x' WHERE conseil_id = $1")
        .bind(cn.id)
        .execute(pool)
        .await;
    assert!(r.is_err());
    let r = sqlx::query("DELETE FROM cns_conseil_transition WHERE conseil_id = $1")
        .bind(cn.id)
        .execute(pool)
        .await;
    assert!(r.is_err());
}

#[tokio::test]
async fn planification_refus_et_avertissements() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, sec) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
    );
    let c = cadre(&ent, etab).await;
    // Avant l'arrêt de la classe (1ᵉʳ décembre) : refus.
    invalide(
        ent.planifier_conseil_a(
            etab,
            dir,
            DIR,
            &conseil(&c, 0, t(1, 0, 0) - Duration::days(2), dir),
            t(1, 8, 0),
        )
        .await,
    );
    // Fin avant le début : refus.
    let mut b = conseil(&c, 0, t(10, 18, 0), dir);
    b.fin = Some(t(10, 17, 0));
    invalide(
        ent.planifier_conseil_a(etab, dir, DIR, &b, t(1, 8, 0))
            .await,
    );
    // Président hors personnel (un parent), classe ou période inconnues : refus.
    invalide(
        ent.planifier_conseil_a(
            etab,
            dir,
            DIR,
            &conseil(&c, 0, t(10, 18, 0), cast.parent_lea.user_id),
            t(1, 8, 0),
        )
        .await,
    );
    let mut b = conseil(&c, 0, t(10, 18, 0), dir);
    b.classe_id = Uuid::new_v4();
    invalide(
        ent.planifier_conseil_a(etab, dir, DIR, &b, t(1, 8, 0))
            .await,
    );
    let mut b = conseil(&c, 0, t(10, 18, 0), dir);
    b.periode_id = Uuid::new_v4();
    invalide(
        ent.planifier_conseil_a(etab, dir, DIR, &b, t(1, 8, 0))
            .await,
    );
    // Conseil à 18 h (heure de Paris ; 17 h UTC en décembre) : aucun avertissement d'horaire.
    let ok = ent
        .planifier_conseil_a(
            etab,
            dir,
            DIR,
            &conseil(&c, 0, t(10, 17, 0), dir),
            t(1, 8, 0),
        )
        .await
        .unwrap();
    assert!(ok.avertissements.is_empty(), "{:?}", ok.avertissements);
    // Un seul conseil vivant par (classe, période).
    en_conflit(
        ent.planifier_conseil_a(
            etab,
            dir,
            DIR,
            &conseil(&c, 0, t(12, 17, 0), dir),
            t(1, 8, 0),
        )
        .await,
    );
    // Conseil à 14 h (13 h UTC) : avertissement « parents délégués » ; même créneau, même président : conflit signalé.
    let tot = ent
        .planifier_conseil_a(
            etab,
            dir,
            DIR,
            &conseil(&c, 1, t(10, 13, 0), dir),
            t(1, 8, 0),
        )
        .await
        .unwrap();
    let codes: Vec<&str> = tot.avertissements.iter().map(|a| a.code.as_str()).collect();
    assert_eq!(codes, vec!["horaire_parents_delegues"]);
    let chevauche = ent
        .planifier_conseil_a(
            etab,
            dir,
            DIR,
            &conseil(&c, 2, t(10, 13, 30), dir),
            t(1, 8, 0),
        )
        .await
        .unwrap();
    let codes: Vec<&str> = chevauche
        .avertissements
        .iter()
        .map(|a| a.code.as_str())
        .collect();
    assert!(codes.contains(&"participant_en_conflit"), "{codes:?}");
    // Le secrétariat planifie lui aussi (droit `conseils.planifier`) ; l'annulation libère la classe.
    ent.annuler_conseil_a(
        etab,
        sec,
        SEC,
        chevauche.id,
        &MotifDto {
            motif: "erreur de classe".into(),
        },
        t(2, 8, 0),
    )
    .await
    .unwrap();
    assert!(ent
        .planifier_conseil_a(
            etab,
            sec,
            SEC,
            &conseil(&c, 2, t(11, 17, 0), dir),
            t(2, 9, 0)
        )
        .await
        .is_ok());
}

#[tokio::test]
async fn report_annulation_et_salle() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let c = cadre(&ent, etab).await;
    // Une salle suppose un site (déclencheur `ent_salle_site_garde`) : on crée les deux, avec un code propre au test.
    let (salle, site) = (Uuid::new_v4(), Uuid::new_v4());
    let code = format!("B1{}", &salle.simple().to_string()[..8]);
    sqlx::query(
        "INSERT INTO ent_site (id, etablissement_id, code, libelle) VALUES ($1,$2,$3,'Site B1')",
    )
    .bind(site)
    .bind(etab)
    .bind(&code)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_salle (id, etablissement_id, code, libelle, site_id, created_by_user_id) VALUES ($1,$2,$3,'Salle B1',$4,$5)")
        .bind(salle)
        .bind(etab)
        .bind(&code)
        .bind(site)
        .bind(dir)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let mut a = conseil(&c, 0, t(10, 17, 0), dir);
    a.salle_id = Some(salle);
    let a = ent
        .planifier_conseil_a(etab, dir, DIR, &a, t(1, 8, 0))
        .await
        .unwrap();
    // Même salle au même moment : refus ; salle inconnue : refus ; après la fin du premier : accepté.
    let mut b = conseil(&c, 1, t(10, 17, 30), cast.cpe.user_id);
    b.salle_id = Some(salle);
    en_conflit(
        ent.planifier_conseil_a(etab, dir, DIR, &b, t(1, 8, 0))
            .await,
    );
    b.salle_id = Some(Uuid::new_v4());
    invalide(
        ent.planifier_conseil_a(etab, dir, DIR, &b, t(1, 8, 0))
            .await,
    );
    b.salle_id = Some(salle);
    b.debut = t(10, 19, 0);
    let b = ent
        .planifier_conseil_a(etab, dir, DIR, &b, t(1, 8, 0))
        .await
        .unwrap();
    // Report : motif obligatoire, nouvelle date, version +1 ; une salle prise refuse le report.
    let rep = |debut, motif: &str| ConseilReportDto {
        debut,
        fin: None,
        salle_id: Some(salle),
        motif: motif.into(),
    };
    invalide(
        ent.reporter_conseil_a(etab, dir, DIR, a.id, &rep(t(11, 17, 0), "  "), t(2, 8, 0))
            .await,
    );
    en_conflit(
        ent.reporter_conseil_a(
            etab,
            dir,
            DIR,
            a.id,
            &rep(t(10, 19, 30), "salle"),
            t(2, 8, 0),
        )
        .await,
    );
    invalide(
        ent.reporter_conseil_a(
            etab,
            dir,
            DIR,
            a.id,
            &rep(t(1, 0, 0) - Duration::days(3), "avant l'arrêt"),
            t(2, 8, 0),
        )
        .await,
    );
    let r = ent
        .reporter_conseil_a(
            etab,
            dir,
            DIR,
            a.id,
            &rep(t(11, 17, 0), "président empêché"),
            t(2, 8, 0),
        )
        .await
        .unwrap();
    assert_eq!(
        (r.debut, r.version, r.etat.as_str()),
        (t(11, 17, 0), a.version + 1, "planifie")
    );
    // Report sans choisir de salle : la sienne est gardée si elle est libre, sinon rendue (b l'occupe le 10 à 19 h).
    let sans_salle = |debut| ConseilReportDto {
        debut,
        fin: None,
        salle_id: None,
        motif: "sans choisir de salle".into(),
    };
    let r = ent
        .reporter_conseil_a(etab, dir, DIR, a.id, &sans_salle(t(11, 18, 0)), t(2, 8, 0))
        .await
        .unwrap();
    assert_eq!(r.salle_id, Some(salle));
    let r = ent
        .reporter_conseil_a(etab, dir, DIR, a.id, &sans_salle(t(10, 19, 15)), t(2, 8, 0))
        .await
        .unwrap();
    assert_eq!(r.salle_id, None);
    // Un report n'est pas un conflit avec soi-même.
    assert!(ent
        .reporter_conseil_a(
            etab,
            dir,
            DIR,
            a.id,
            &rep(t(11, 17, 15), "ajustement"),
            t(2, 9, 0)
        )
        .await
        .is_ok());
    // Annulation : motif obligatoire, une seule fois, le conseil annulé ne se reporte plus.
    invalide(
        ent.annuler_conseil_a(
            etab,
            dir,
            DIR,
            b.id,
            &MotifDto { motif: "".into() },
            t(3, 8, 0),
        )
        .await,
    );
    let an = ent
        .annuler_conseil_a(
            etab,
            dir,
            DIR,
            b.id,
            &MotifDto {
                motif: "fusion de conseils".into(),
            },
            t(3, 8, 0),
        )
        .await
        .unwrap();
    assert_eq!(an.etat, "annule");
    en_conflit(
        ent.annuler_conseil_a(
            etab,
            dir,
            DIR,
            b.id,
            &MotifDto {
                motif: "encore".into(),
            },
            t(3, 9, 0),
        )
        .await,
    );
    en_conflit(
        ent.reporter_conseil_a(etab, dir, DIR, b.id, &rep(t(12, 17, 0), "x"), t(3, 9, 0))
            .await,
    );
    // Conseil inconnu.
    assert!(matches!(
        ent.annuler_conseil_a(
            etab,
            dir,
            DIR,
            Uuid::new_v4(),
            &MotifDto { motif: "x".into() },
            t(3, 9, 0)
        )
        .await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
    // Le journal garde le motif du report (version replanifiée) et de l'annulation.
    let j = ent
        .transitions_conseil_a(etab, dir, DIR, b.id)
        .await
        .unwrap();
    assert_eq!(
        j.last().unwrap().motif.as_deref(),
        Some("fusion de conseils")
    );
}

#[tokio::test]
async fn presidence_deleguee() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, cpe, adm) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.cpe.user_id,
        cast.administratif.user_id,
    );
    let c = cadre(&ent, etab).await;
    let cn = ent
        .planifier_conseil_a(
            etab,
            dir,
            DIR,
            &conseil(&c, 0, t(10, 17, 0), dir),
            t(1, 8, 0),
        )
        .await
        .unwrap();
    let del = |delegue, du, au, motif: &str| DelegationSaisieDto {
        conseil_id: Some(cn.id),
        serie_id: None,
        delegue_user_id: delegue,
        du,
        au,
        motif: motif.into(),
    };
    // Avant toute délégation : le président désigné.
    assert_eq!(
        ent.president_effectif_a(etab, dir, DIR, cn.id, t(10, 17, 30))
            .await
            .unwrap(),
        dir
    );
    // Refus : motif vide, fin avant début, à soi-même, délégué hors personnel, ni conseil ni série.
    invalide(
        ent.deleguer_presidence_a(
            etab,
            dir,
            DIR,
            &del(cpe, t(10, 12, 0), t(10, 20, 0), " "),
            t(10, 8, 0),
        )
        .await,
    );
    invalide(
        ent.deleguer_presidence_a(
            etab,
            dir,
            DIR,
            &del(cpe, t(10, 20, 0), t(10, 12, 0), "x"),
            t(10, 8, 0),
        )
        .await,
    );
    invalide(
        ent.deleguer_presidence_a(
            etab,
            dir,
            DIR,
            &del(dir, t(10, 12, 0), t(10, 20, 0), "x"),
            t(10, 8, 0),
        )
        .await,
    );
    invalide(
        ent.deleguer_presidence_a(
            etab,
            dir,
            DIR,
            &del(cast.parent_lea.user_id, t(10, 12, 0), t(10, 20, 0), "x"),
            t(10, 8, 0),
        )
        .await,
    );
    let mut vide = del(cpe, t(10, 12, 0), t(10, 20, 0), "x");
    vide.conseil_id = None;
    invalide(
        ent.deleguer_presidence_a(etab, dir, DIR, &vide, t(10, 8, 0))
            .await,
    );
    // Le secrétariat ne délègue pas (droit `conseils.deleguer`, direction seule).
    assert!(matches!(
        ent.deleguer_presidence_a(
            etab,
            adm,
            SEC,
            &del(cpe, t(10, 12, 0), t(10, 20, 0), "x"),
            t(10, 8, 0)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    // Délégation le jour même (CB-01) ; une plus récente l'emporte ; la borne haute est exclue.
    ent.deleguer_presidence_a(
        etab,
        dir,
        DIR,
        &del(cpe, t(10, 12, 0), t(10, 20, 0), "empêchée ce matin"),
        t(10, 9, 0),
    )
    .await
    .unwrap();
    assert_eq!(
        ent.president_effectif_a(etab, dir, DIR, cn.id, t(10, 17, 30))
            .await
            .unwrap(),
        cpe
    );
    ent.deleguer_presidence_a(
        etab,
        dir,
        DIR,
        &del(
            adm,
            t(10, 16, 0),
            t(10, 18, 0),
            "changement de dernière minute",
        ),
        t(10, 10, 0),
    )
    .await
    .unwrap();
    assert_eq!(
        ent.president_effectif_a(etab, dir, DIR, cn.id, t(10, 17, 30))
            .await
            .unwrap(),
        adm
    );
    assert_eq!(
        ent.president_effectif_a(etab, dir, DIR, cn.id, t(10, 18, 0))
            .await
            .unwrap(),
        cpe
    );
    assert_eq!(
        ent.president_effectif_a(etab, dir, DIR, cn.id, t(10, 20, 0))
            .await
            .unwrap(),
        dir
    );
    // Ajout seul : une délégation ne se modifie ni ne se supprime.
    let r = sqlx::query("UPDATE cns_delegation SET motif = 'x' WHERE conseil_id = $1")
        .bind(cn.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err());
    let r = sqlx::query("DELETE FROM cns_delegation WHERE conseil_id = $1")
        .bind(cn.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err());
    // Événement : identifiants et dates, jamais le motif.
    let ev = evenements(&ent, etab, "conseils.presidence_deleguee").await;
    assert!(!ev.is_empty());
    assert!(!format!("{ev:?}").contains("empêchée"));
}

#[tokio::test]
async fn serie_tout_ou_rien() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let c = cadre(&ent, etab).await;
    let classe = |i: usize, h: u32| ClasseDeSerieDto {
        classe_id: c.classes[i],
        debut: t(10, h, 0),
        fin: None,
        salle_id: None,
    };
    let serie = |classes: Vec<ClasseDeSerieDto>| SerieSaisieDto {
        periode_id: c.periode,
        niveau_id: None,
        libelle: "Conseils du trimestre".into(),
        president_user_id: dir,
        classes,
    };
    // Une classe inconnue fait échouer toute la série : aucune ligne laissée.
    let mut mauvaise = classe(1, 19);
    mauvaise.classe_id = Uuid::new_v4();
    invalide(
        ent.creer_serie_a(
            etab,
            dir,
            DIR,
            &serie(vec![classe(0, 17), mauvaise]),
            t(1, 8, 0),
        )
        .await,
    );
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM cns_serie WHERE etablissement_id = $1 AND periode_ref_id = $2",
    )
    .bind(etab)
    .bind(c.periode)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 0, "rien n'est resté de la série refusée");
    invalide(
        ent.creer_serie_a(etab, dir, DIR, &serie(vec![]), t(1, 8, 0))
            .await,
    );
    // Série valide : un conseil par classe, tous rattachés à la série.
    let s = ent
        .creer_serie_a(
            etab,
            dir,
            DIR,
            &serie(vec![classe(0, 17), classe(1, 19)]),
            t(1, 8, 0),
        )
        .await
        .unwrap();
    assert_eq!(s.conseils.len(), 2);
    assert!(s
        .conseils
        .iter()
        .all(|x| x.serie_id == Some(s.id) && x.etat == "planifie"));
    // Une seconde série pour la même période et le même niveau : refus.
    en_conflit(
        ent.creer_serie_a(etab, dir, DIR, &serie(vec![classe(2, 17)]), t(1, 9, 0))
            .await,
    );
    let ev = evenements(&ent, etab, "conseils.serie_creee").await;
    assert!(ev.iter().any(|p| p["serie_id"] == json!(s.id)));
    // Lecture filtrée par période.
    let l = ent
        .lister_conseils_a(etab, dir, DIR, Some(c.periode), None)
        .await
        .unwrap();
    assert_eq!(l.len(), 2);
    assert!(l[0].debut <= l[1].debut);
    // Rappel de préparation : dans les trois jours qui précèdent, un seul avis même rejoué.
    let id = l[0].id;
    sqlx::query(
        "INSERT INTO cns_participant (id, etablissement_id, conseil_id, user_id, role, presence) \
         VALUES (gen_random_uuid(), $1, $2, $3, 'professeur', 'convoque')",
    )
    .bind(etab)
    .bind(id)
    .bind(dir)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let avis = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 \
                AND kind = 'conseils.rappel_preparation'",
        )
        .bind(etab)
        .bind(dir)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
    };
    let avant = avis().await;
    ent.conseils_rappels_preparation(etab, t(1, 8, 0)).await.unwrap();
    assert_eq!(avis().await, avant, "trop tôt");
    ent.conseils_rappels_preparation(etab, t(8, 8, 0)).await.unwrap();
    let apres = avis().await;
    assert!(apres > avant);
    ent.conseils_rappels_preparation(etab, t(8, 9, 0)).await.unwrap();
    assert_eq!(avis().await, apres, "rejoué sans doublon");
    // BUL-114 : reprise sur une autre période, 52 semaines plus tard à la même heure locale.
    let autre = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_periode (id, etablissement_id, annee_id, code, libelle, kind, date_debut, date_fin, date_arret_notes) \
         SELECT $1, etablissement_id, annee_id, $2, 'Trimestre suivant', kind, date_debut, date_fin, date_arret_notes \
           FROM ent_periode WHERE id = $3",
    )
    .bind(autre)
    .bind(format!("B2{}", &autre.simple().to_string()[..10]))
    .bind(c.periode)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let (copie, absentes) = ent
        .copier_serie_a(
            etab,
            dir,
            DIR,
            &CopieSerieDto {
                source_serie_id: s.id,
                periode_id: autre,
                libelle: "Reprise".into(),
                president_user_id: dir,
            },
            t(1, 8, 0),
        )
        .await
        .unwrap();
    assert!(absentes.is_empty());
    assert_eq!(copie.conseils.len(), 2);
    assert_eq!(
        copie.conseils.iter().map(|x| x.debut).min().unwrap(),
        l[0].debut + chrono::Duration::days(364)
    );
}

#[tokio::test]
async fn participants_et_invite_pour_un_cas() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, cpe) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.cpe.user_id,
    );
    let c = cadre(&ent, etab).await;
    // Un professeur principal et un professeur de la classe, pour l'année du test.
    let annee: Uuid = sqlx::query_scalar("SELECT annee_id FROM ent_periode WHERE id = $1")
        .bind(c.periode)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let prof = cast.prof.user_id;
    sqlx::query(
        "INSERT INTO ent_service_enseignement (id, etablissement_id, annee_id, prof_user_id, matiere_libelle, classe_id, professeur_principal) \
         VALUES ($1,$2,$3,$4,$5,$6,false) ON CONFLICT DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(annee)
    .bind(prof)
    .bind(format!("Test B1 {}", Uuid::new_v4().simple()))
    .bind(c.classes[0])
    .execute(ent.pool_verif())
    .await
    .unwrap();
    // Un professeur de spécialité : il n'enseigne qu'à un groupe où se trouve un élève de la classe.
    let specialiste = cast.psys[0].user_id;
    let groupe = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_groupe (id, etablissement_id, annee_id, code, libelle) VALUES ($1, $2, $3, $4, $4)")
        .bind(groupe)
        .bind(etab)
        .bind(annee)
        .bind(format!("B1G{}", &groupe.simple().to_string()[..8]))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, groupe_id, date_debut, source) \
         SELECT $1, etablissement_id, annee_id, eleve_id, $2, date_debut, 'saisie' FROM ent_affectation \
          WHERE etablissement_id = $3 AND classe_id = $4 AND date_debut <= '2026-12-01' LIMIT 1",
    )
    .bind(Uuid::new_v4())
    .bind(groupe)
    .bind(etab)
    .bind(c.classes[0])
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_service_enseignement (id, etablissement_id, annee_id, prof_user_id, matiere_libelle, groupe_id, professeur_principal) \
         VALUES ($1,$2,$3,$4,$5,$6,false)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(annee)
    .bind(specialiste)
    .bind(format!("Spé B1 {}", &groupe.simple().to_string()[..8]))
    .bind(groupe)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    // Un service encore vacant (sans professeur) n'empêche ni de planifier ni de convoquer.
    sqlx::query(
        "INSERT INTO ent_service_enseignement (id, etablissement_id, annee_id, prof_user_id, matiere_libelle, classe_id, professeur_principal) \
         VALUES ($1,$2,$3,NULL,'Vacant B1',$4,false)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(annee)
    .bind(c.classes[0])
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let mut b = conseil(&c, 0, t(10, 17, 0), dir);
    b.secretaire_user_id = Some(cpe);
    let cn = ent
        .planifier_conseil_a(etab, dir, DIR, &b, t(1, 8, 0))
        .await
        .unwrap();
    let l = ent
        .calculer_participants_a(etab, dir, DIR, cn.id, t(2, 8, 0))
        .await
        .unwrap();
    let a = |u: Uuid, r: &str| l.iter().any(|p| p.user_id == u && p.role == r);
    assert!(a(dir, "president") && a(cpe, "secretaire"));
    assert!(
        l.iter()
            .any(|p| p.user_id == prof && (p.role == "professeur" || p.role == "pp")),
        "{l:?}"
    );
    assert!(a(specialiste, "professeur"), "le professeur de spécialité est convoqué : {l:?}");
    // Le secrétaire qui n'enseigne pas à la classe ouvre la fiche et voit les élèves, sans gérer d'avis.
    let f = ent.conseil_fiche_a(etab, cpe, "cpe", cn.id, t(3, 8, 0)).await.unwrap();
    assert!(f.secretaire_de_seance && !f.preside && !f.peut_preparer && !f.eleves.is_empty(), "{f:?}");
    // Rejouable : même résultat, aucun doublon.
    let l2 = ent
        .calculer_participants_a(etab, dir, DIR, cn.id, t(3, 8, 0))
        .await
        .unwrap();
    assert_eq!(l.len(), l2.len());
    // Invité pour un cas : l'élève est obligatoire (R-B6) ; les autres rôles n'en portent pas.
    let invite = |role: &str, eleve: Option<Uuid>| ParticipantSaisieDto {
        user_id: cast.psys[0].user_id,
        role: role.into(),
        eleve_cas_id: eleve,
    };
    invalide(
        ent.ajouter_participant_a(
            etab,
            dir,
            DIR,
            cn.id,
            &invite("invite_cas", None),
            t(3, 9, 0),
        )
        .await,
    );
    invalide(
        ent.ajouter_participant_a(
            etab,
            dir,
            DIR,
            cn.id,
            &invite("psyen", Some(cast.eleve_lea_id)),
            t(3, 9, 0),
        )
        .await,
    );
    invalide(
        ent.ajouter_participant_a(etab, dir, DIR, cn.id, &invite("inconnu", None), t(3, 9, 0))
            .await,
    );
    invalide(
        ent.ajouter_participant_a(
            etab,
            dir,
            DIR,
            cn.id,
            &invite("invite_cas", Some(Uuid::new_v4())),
            t(3, 9, 0),
        )
        .await,
    );
    let l3 = ent
        .ajouter_participant_a(
            etab,
            dir,
            DIR,
            cn.id,
            &invite("invite_cas", Some(cast.eleve_lea_id)),
            t(3, 9, 0),
        )
        .await
        .unwrap();
    assert!(l3
        .iter()
        .any(|p| p.role == "invite_cas" && p.eleve_cas_id == Some(cast.eleve_lea_id)));
    en_conflit(
        ent.ajouter_participant_a(
            etab,
            dir,
            DIR,
            cn.id,
            &invite("invite_cas", Some(cast.eleve_lea_id)),
            t(3, 9, 5),
        )
        .await,
    );
    // Un parent n'est pas convoqué comme personnel.
    invalide(
        ent.ajouter_participant_a(
            etab,
            dir,
            DIR,
            cn.id,
            &ParticipantSaisieDto {
                user_id: cast.parent_lea.user_id,
                role: "psyen".into(),
                eleve_cas_id: None,
            },
            t(3, 9, 6),
        )
        .await,
    );
    // Conseil annulé : plus de participants à changer.
    ent.annuler_conseil_a(
        etab,
        dir,
        DIR,
        cn.id,
        &MotifDto {
            motif: "essai".into(),
        },
        t(4, 8, 0),
    )
    .await
    .unwrap();
    en_conflit(
        ent.calculer_participants_a(etab, dir, DIR, cn.id, t(4, 9, 0))
            .await,
    );
}

#[tokio::test]
async fn droits_et_evenements() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    let c = cadre(&ent, etab).await;
    // Un professeur ne planifie, ne délègue ni ne paramètre ; un parent encore moins.
    assert!(matches!(
        ent.planifier_conseil_a(
            etab,
            prof,
            PROF,
            &conseil(&c, 0, t(10, 17, 0), dir),
            t(1, 8, 0)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.lister_conseils_a(etab, cast.parent_lea.user_id, "parent", None, None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let m = MentionTypeSaisieDto {
        code: "refus_prof".into(),
        libelle: "Compliments".into(),
        nature: "distinction".into(),
        imprimee: true,
        ordre: 0,
        regle_moyenne_min: None,
        regle_aucune_sous: None,
        regle_absences_nj_max: None,
    };
    assert!(matches!(
        ent.creer_mention_type_a(etab, prof, PROF, &m, t(1, 8, 0))
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Le secrétariat ne paramètre pas les mentions.
    assert!(matches!(
        ent.creer_mention_type_a(etab, cast.administratif.user_id, SEC, &m, t(1, 8, 0))
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Événement de planification : identifiants et date seulement.
    let cn = ent
        .planifier_conseil_a(
            etab,
            dir,
            DIR,
            &conseil(&c, 0, t(10, 17, 0), dir),
            t(1, 8, 0),
        )
        .await
        .unwrap();
    let ev = evenements(&ent, etab, "conseils.planifie").await;
    let p = ev
        .iter()
        .find(|p| p["conseil_id"] == json!(cn.id))
        .expect("événement de planification");
    let cles: std::collections::BTreeSet<&str> =
        p.as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(
        cles,
        ["classe_id", "conseil_id", "debut", "periode_id", "serie_id"]
            .into_iter()
            .collect()
    );
    // L'isolation entre établissements (RLS forcée sur les 6 tables) est vérifiée par `tests_rls` et la suite en RLS stricte.
}

#[tokio::test(flavor = "multi_thread")]
async fn convocation_et_date_prevue() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    let c = cadre(&ent, etab).await;
    let cree = ent
        .planifier_conseil_a(etab, dir, DIR, &conseil(&c, 1, t(10, 16, 0), dir), t(1, 8, 0))
        .await
        .unwrap();
    let id = cree.id;
    ent.calculer_participants_a(etab, dir, DIR, id, t(1, 8, 0))
        .await
        .unwrap();
    assert!(ent.convoquer_conseil_a(etab, prof, PROF, id).await.is_err());
    let n = ent.convoquer_conseil_a(etab, dir, DIR, id).await.unwrap();
    assert!(n >= 1, "au moins le président");
    let avis = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'conseils.convocation' AND corps LIKE '%10/12/2026%'")
            .bind(etab)
            .bind(dir)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap()
    };
    let apres = avis().await;
    assert!(apres >= 1);
    ent.convoquer_conseil_a(etab, dir, DIR, id).await.unwrap();
    assert_eq!(avis().await, apres, "relancer sans changement n'envoie rien");
}
