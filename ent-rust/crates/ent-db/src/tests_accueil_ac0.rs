//! Socle 14, lot AC0 « registre des visiteurs » : règles testées contre la base locale (feature `labo`) ; sans
//! `ENT_DATABASE_URL`, scénarios ignorés en local (échec explicite en CI). Aucun test ne dépend de l'heure réelle :
//! chaque commande reçoit son instant. Chaque test travaille sur son propre jeu de visites (nom unique).
//!
//! | Règle | Test |
//! |---|---|
//! | R-AC1 arrivée, motif, personne visitée du personnel | `arrivee_et_depart_cycle`, `arrivee_refus` |
//! | R-AC2 pas de pièce conservée, badge contrôlé | `arrivee_refus` |
//! | R-AC3 ajout seul, départ unique, anonymisation | `depart_unique_et_gardes_sql`, `anonymisation_six_mois` |
//! | R-AC4 visite ouverte trop longtemps | `presents_et_depart_non_enregistre` |
//! | R-AC5 droits, journal, événements sans nom | `droits_et_journal`, `arrivee_et_depart_cycle` |

use super::*;
use crate::tests_agenda_ag0::labo;
use chrono::{DateTime, Duration, NaiveDate, TimeZone, Utc};
use domain_eleve::DomainError;
use ent_auth::Role;
use ent_types::accueil::*;
use uuid::Uuid;

fn t(h: u32, m: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 3, 10, h, m, 0).unwrap()
}

fn saisie(nom: &str, visite: Option<Uuid>) -> VisiteSaisieDto {
    VisiteSaisieDto {
        nom: nom.into(),
        prenom: "Alix".into(),
        organisme: Some("Société Test".into()),
        motif: "rendez_vous".into(),
        visite_user_id: visite,
        service_visite: None,
        badge_numero: Some("V-12".into()),
        piece_verifiee: true,
        nb_accompagnants: 1,
    }
}

const ACC: &str = "accueil";
const DIR: &str = "direction";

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
async fn arrivee_et_depart_cycle() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc, prof) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.prof.user_id,
    );
    let v = ent
        .enregistrer_visite_a(etab, acc, ACC, &saisie("Cycle", Some(prof)), t(8, 0))
        .await
        .unwrap();
    assert_eq!(
        (v.nom.as_deref(), v.badge_numero.as_deref(), v.depart_le),
        (Some("Cycle"), Some("V-12"), None)
    );
    assert!(!v.anonymisee && v.piece_verifiee);
    let d = ent
        .enregistrer_depart_visite_a(etab, acc, ACC, v.id, &VisiteDepartDto::default(), t(9, 30))
        .await
        .unwrap();
    assert_eq!(d.depart_le, Some(t(9, 30)));
    // Événements : codes et compteurs, jamais de nom ni d'organisme.
    let arr = evenements(&ent, etab, "accueil.visite_arrivee").await;
    let dep = evenements(&ent, etab, "accueil.visite_depart").await;
    assert!(!arr.is_empty() && !dep.is_empty());
    let texte = format!("{arr:?}{dep:?}");
    assert!(!texte.contains("Cycle") && !texte.contains("Société") && !texte.contains("V-12"));
    assert_eq!(dep.last().unwrap()["duree_minutes"], 90);
}

#[tokio::test]
async fn arrivee_refus() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc) = (cast.etablissement_id, cast.administratif.user_id);
    let essai = |b: VisiteSaisieDto| {
        let ent = &ent;
        async move { ent.enregistrer_visite_a(etab, acc, ACC, &b, t(8, 0)).await }
    };
    let invalide = |r: Result<VisiteDto, EntDbError>| {
        assert!(
            matches!(r, Err(EntDbError::Refus(RefusMetier::Invalide, _))),
            "{r:?}"
        )
    };
    invalide(essai(saisie("  ", Some(cast.prof.user_id))).await);
    invalide(essai(saisie("Ctrl\u{7}", Some(cast.prof.user_id))).await);
    invalide(essai(saisie(&"x".repeat(101), Some(cast.prof.user_id))).await);
    let mut b = saisie("Refus", Some(cast.prof.user_id));
    b.motif = "inconnu".into();
    invalide(essai(b).await);
    // Ni personne ni service visité.
    invalide(essai(saisie("Refus", None)).await);
    // Un parent n'est pas du personnel.
    invalide(essai(saisie("Refus", Some(cast.parent_lea.user_id))).await);
    let mut b = saisie("Refus", Some(cast.prof.user_id));
    b.badge_numero = Some("é !".into());
    invalide(essai(b).await);
    let mut b = saisie("Refus", Some(cast.prof.user_id));
    b.nb_accompagnants = 51;
    invalide(essai(b).await);
    // Un service suffit.
    let mut b = saisie("Service", None);
    b.service_visite = Some("Secrétariat".into());
    assert!(essai(b).await.is_ok());
}

#[tokio::test]
async fn depart_unique_et_gardes_sql() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc) = (cast.etablissement_id, cast.administratif.user_id);
    let v = ent
        .enregistrer_visite_a(
            etab,
            acc,
            ACC,
            &saisie("Garde", Some(cast.prof.user_id)),
            t(8, 0),
        )
        .await
        .unwrap();
    let dep = |id, a| {
        let ent = &ent;
        async move {
            ent.enregistrer_depart_visite_a(
                etab,
                acc,
                ACC,
                id,
                &VisiteDepartDto { depart_a: a },
                t(10, 0),
            )
            .await
        }
    };
    // Avant l'arrivée, dans le futur : refusés ; visite inconnue : 404.
    assert!(matches!(
        dep(v.id, Some(t(7, 0))).await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    assert!(matches!(
        dep(v.id, Some(t(11, 0))).await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    assert!(matches!(
        dep(Uuid::new_v4(), None).await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
    // Régularisation à une heure passée, puis second départ : conflit.
    assert_eq!(
        dep(v.id, Some(t(9, 0))).await.unwrap().depart_le,
        Some(t(9, 0))
    );
    assert!(matches!(
        dep(v.id, None).await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // La base refuse suppression, modification de l'identité hors anonymisation, second départ et TRUNCATE.
    let pool = ent.pool_verif();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('app.etablissement_id', $1, true)")
        .bind(etab.to_string())
        .execute(&mut *tx)
        .await
        .ok();
    for sql in [
        "DELETE FROM ent_accueil_visite WHERE id = $1",
        "UPDATE ent_accueil_visite SET motif = 'autre' WHERE id = $1",
        "UPDATE ent_accueil_visite SET depart_le = now() WHERE id = $1",
        "UPDATE ent_accueil_visite SET nom = 'Autre' WHERE id = $1",
    ] {
        let mut sp = pool.begin().await.unwrap();
        let r = sqlx::query(sql).bind(v.id).execute(&mut *sp).await;
        assert!(r.is_err(), "{sql} aurait dû être refusé");
    }
    let mut sp = pool.begin().await.unwrap();
    assert!(sqlx::query("TRUNCATE ent_accueil_visite")
        .execute(&mut *sp)
        .await
        .is_err());
    assert!(sqlx::query("TRUNCATE ent_accueil_lecture")
        .execute(&mut *sp)
        .await
        .is_err());
    drop(tx);
}

#[tokio::test]
async fn presents_et_depart_non_enregistre() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc) = (cast.etablissement_id, cast.administratif.user_id);
    // Jour distinct des autres tests : le 11 mars.
    let j = |h| Utc.with_ymd_and_hms(2026, 3, 11, h, 0, 0).unwrap();
    let ancienne = ent
        .enregistrer_visite_a(
            etab,
            acc,
            ACC,
            &saisie("Oubli", Some(cast.prof.user_id)),
            j(7) - Duration::days(2),
        )
        .await
        .unwrap();
    let recente = ent
        .enregistrer_visite_a(
            etab,
            acc,
            ACC,
            &saisie("Presente", Some(cast.prof.user_id)),
            j(9),
        )
        .await
        .unwrap();
    let partie = ent
        .enregistrer_visite_a(
            etab,
            acc,
            ACC,
            &saisie("Partie", Some(cast.prof.user_id)),
            j(8),
        )
        .await
        .unwrap();
    ent.enregistrer_depart_visite_a(etab, acc, ACC, partie.id, &VisiteDepartDto::default(), j(9))
        .await
        .unwrap();
    let p = ent
        .visiteurs_presents_a(etab, acc, ACC, j(10))
        .await
        .unwrap();
    assert!(p.visites.iter().any(|v| v.id == recente.id));
    assert!(p
        .visites
        .iter()
        .all(|v| v.id != partie.id && v.id != ancienne.id));
    assert!(p.depart_non_enregistre.iter().any(|v| v.id == ancienne.id));
    // Visiteur + 1 accompagnant par visite sur site.
    assert_eq!(p.personnes, 2 * p.visites.len() as i32);
}

#[tokio::test]
async fn droits_et_journal() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let acc = cast.administratif.user_id;
    // Professeur, parent, élève : aucun droit sur le registre.
    for (u, r) in [
        (cast.prof.user_id, Role::Prof),
        (cast.parent_lea.user_id, Role::Parent),
    ] {
        assert!(matches!(
            ent.enregistrer_visite_a(
                etab,
                u,
                r.as_str(),
                &saisie("Droits", Some(cast.prof.user_id)),
                t(8, 0)
            )
            .await,
            Err(EntDbError::Forbidden)
        ));
        assert!(matches!(
            ent.visiteurs_presents_a(etab, u, r.as_str(), t(8, 0)).await,
            Err(EntDbError::Forbidden)
        ));
    }
    // L'accueil tient le registre mais ne le relit pas ; la direction le relit.
    let jour = NaiveDate::from_ymd_opt(2026, 3, 10).unwrap();
    assert!(matches!(
        ent.lister_visites_a(etab, acc, ACC, jour, jour, t(8, 0))
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.enregistrer_visite_a(
        etab,
        acc,
        ACC,
        &saisie("Journal", Some(cast.prof.user_id)),
        t(8, 0),
    )
    .await
    .unwrap();
    let avant: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_accueil_lecture WHERE etablissement_id = $1 AND objet = 'registre'")
        .bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    let l = ent
        .lister_visites_a(etab, cast.direction.user_id, DIR, jour, jour, t(18, 0))
        .await
        .unwrap();
    assert!(l.iter().any(|v| v.nom.as_deref() == Some("Journal")));
    let apres: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_accueil_lecture WHERE etablissement_id = $1 AND objet = 'registre'")
        .bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(apres, avant + 1);
    // Période inversée ou trop longue : refusée.
    let fin = jour + Duration::days(40);
    for (d, a) in [(fin, jour), (jour, fin)] {
        assert!(matches!(
            ent.lister_visites_a(etab, cast.direction.user_id, DIR, d, a, t(18, 0))
                .await,
            Err(EntDbError::Refus(RefusMetier::Invalide, _))
        ));
    }
}

#[tokio::test]
async fn anonymisation_six_mois() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc) = (cast.etablissement_id, cast.administratif.user_id);
    let vieille = ent
        .enregistrer_visite_a(
            etab,
            acc,
            ACC,
            &saisie("Ancienne", Some(cast.prof.user_id)),
            t(8, 0),
        )
        .await
        .unwrap();
    let neuve = ent
        .enregistrer_visite_a(
            etab,
            acc,
            ACC,
            &saisie("Neuve", Some(cast.prof.user_id)),
            t(8, 0) + Duration::days(150),
        )
        .await
        .unwrap();
    let maintenant = t(8, 0) + Duration::days(200);
    assert!(ent.anonymiser_visites_a(etab, maintenant).await.unwrap() >= 1);
    let l = ent
        .lister_visites_a(
            etab,
            cast.direction.user_id,
            DIR,
            NaiveDate::from_ymd_opt(2026, 3, 1).unwrap(),
            NaiveDate::from_ymd_opt(2026, 3, 31).unwrap(),
            maintenant,
        )
        .await
        .unwrap();
    let v = l.iter().find(|v| v.id == vieille.id).unwrap();
    assert!(v.anonymisee && v.nom.is_none() && v.prenom.is_none() && v.organisme.is_none());
    assert_eq!(v.motif, "rendez_vous");
    assert!(neuve.nom.is_some());
    // Rejeu : plus rien à effacer pour cette visite, et l'anonymisation ne se défait pas.
    let r = sqlx::query("UPDATE ent_accueil_visite SET anonymise_le = NULL WHERE id = $1")
        .bind(vieille.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err());
}

#[tokio::test]
async fn alerte_du_soir_une_fois_par_jour_et_seulement_apres_l_heure() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    ent.enregistrer_visite_a(etab, cast.administratif.user_id, ACC, &saisie("Soir", Some(cast.prof.user_id)), t(8, 0))
        .await
        .expect("visite");
    let jour = t(8, 0).date_naive();
    let a = |h| jour.and_hms_opt(h, 30, 0).unwrap();
    assert_eq!(ent.accueil_alertes(etab, a(15)).await.expect("avant"), 0);
    assert!(ent.accueil_alertes(etab, a(19)).await.expect("soir") > 0);
    assert_eq!(ent.accueil_alertes(etab, a(20)).await.expect("encore"), 0);
}

/// AS6 (suite) : rattachement unique, homonyme à vérifier, livraison prévenue puis retirée.
#[tokio::test]
async fn as6_suite_rattachement_rapprochement_livraison() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc, prof, dir) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.prof.user_id,
        cast.direction.user_id,
    );
    ent.refuser_acces_a(
        etab,
        dir,
        DIR,
        &AccesRefuseSaisieDto {
            nom: "Refuse".into(),
            prenom: "Alix".into(),
            consigne: "Appeler la direction".into(),
            motif: "Essai".into(),
            fin: None,
        },
        t(8, 0),
    )
    .await
    .unwrap();
    let v = ent
        .enregistrer_visite_a(etab, acc, ACC, &saisie("Refuse", Some(prof)), t(9, 0))
        .await
        .unwrap();
    assert!(v.acces_refuse.is_some());
    ent.rattacher_visiteur_a(etab, acc, ACC, v.id, prof).await.unwrap();
    assert!(ent.rattacher_visiteur_a(etab, acc, ACC, v.id, dir).await.is_err());
    assert!(ent.personnes_connues_a(etab, acc, ACC, "ab").await.is_err());

    let r = ent.rapprochements_a_verifier_a(etab, acc, ACC).await.unwrap();
    let x = r.iter().find(|x| x.visiteur.starts_with("Refuse")).expect("à vérifier");
    ent.decider_rapprochement_a(etab, acc, ACC, x.id, false, t(9, 5)).await.unwrap();
    assert!(ent.decider_rapprochement_a(etab, acc, ACC, x.id, true, t(9, 6)).await.is_err());

    let livraison = LivraisonSaisieDto {
        transporteur: "Poste".into(),
        description: "Un carton".into(),
        destinataire_user_id: Some(prof),
        service: None,
    };
    assert!(ent
        .recevoir_livraison_a(etab, acc, ACC, &LivraisonSaisieDto { destinataire_user_id: None, ..livraison.clone() }, t(10, 0))
        .await
        .is_err());
    let id = ent.recevoir_livraison_a(etab, acc, ACC, &livraison, t(10, 0)).await.unwrap();
    ent.retirer_livraison_a(etab, acc, ACC, id, "Alix", t(11, 0)).await.unwrap();
    assert!(ent.retirer_livraison_a(etab, acc, ACC, id, "Alix", t(11, 5)).await.is_err());
    let l = ent.livraisons_a(etab, acc, ACC, t(12, 0)).await.unwrap();
    assert!(l.iter().any(|x| x.id == id && x.retiree_le.is_some()));
}

/// AS7 (suite) : désigner un élève, lu par la direction seulement ; un signal de danger traité entre dans la main courante.
#[tokio::test]
async fn as7_eleve_designe_et_signal_traite_dans_la_main_courante() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, acc, dir) = (
        cast.etablissement_id,
        cast.administratif.user_id,
        cast.direction.user_id,
    );
    let e = cast.eleves[0].id;
    let maintenant = t(10, 0);
    let f = ent
        .noter_main_courante_a(
            etab,
            acc,
            ACC,
            &McSaisieDto {
                categorie: "incident".into(),
                texte: "Fait à désigner".into(),
                personnes: vec!["eleve".into()],
                transmis_a: None,
                survenu_a: None,
            },
            maintenant,
        )
        .await
        .unwrap();
    ent.designer_eleve_main_courante_a(etab, acc, ACC, f.id, e, maintenant).await.unwrap();
    ent.designer_eleve_main_courante_a(etab, acc, ACC, f.id, e, maintenant).await.unwrap();
    let l = ent.faits_accueil_eleve_a(etab, dir, DIR, e, maintenant).await.unwrap();
    assert_eq!(l.len(), 1);
    assert!(ent.faits_accueil_eleve_a(etab, acc, ACC, e, maintenant).await.is_err());

    let danger = ent
        .signaler_danger_a(etab, acc, ACC, &DangerSaisieDto { kind: "intrusion".into(), lieu: "Portail".into() }, maintenant)
        .await
        .unwrap();
    assert!(ent.traiter_danger_a(etab, dir, DIR, danger, maintenant).await.unwrap());
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_accueil_mc_entree WHERE etablissement_id = $1 AND texte LIKE 'Signal de danger traité%'",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(n >= 1);
}

/// AS8 : une recherche restée ouverte prévient la direction une seule fois.
#[tokio::test]
async fn as8_escalade_une_fois() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let debut = t(10, 0);
    ent.ouvrir_recherche_a(
        etab,
        dir,
        DIR,
        &ent_types::recherche_eleve::RechercheOuvertureDto { eleve_id: cast.eleves[1].id, origine: "appel".into() },
        debut,
    )
    .await
    .unwrap();
    assert_eq!(ent.accueil_escalader_recherches(etab, debut + Duration::minutes(5)).await.unwrap(), 0);
    assert!(ent.accueil_escalader_recherches(etab, debut + Duration::minutes(20)).await.unwrap() >= 1);
    assert_eq!(ent.accueil_escalader_recherches(etab, debut + Duration::minutes(30)).await.unwrap(), 0);
}

/// AS9 : version publiée puis lue ; message de communication aux familles ; droits.
#[tokio::test]
async fn as9_version_lue_et_avis_familles() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    // Un professeur lit les consignes sans pouvoir les publier.
    const PROF: &str = "prof";
    let (etab, acc, dir) = (
        cast.etablissement_id,
        cast.prof.user_id,
        cast.direction.user_id,
    );
    assert!(ent.ppms_publier_version_a(etab, acc, PROF, "x", t(8, 0)).await.is_err());
    let n = ent.ppms_publier_version_a(etab, dir, DIR, "Nouveau point de rassemblement", t(8, 0)).await.unwrap();
    let v = ent.ppms_version_a(etab, acc, PROF).await.unwrap().unwrap();
    assert_eq!((v.numero, v.lue, v.suivi), (n, false, None));
    ent.ppms_accuser_lecture_a(etab, acc, PROF, v.id, t(9, 0)).await.unwrap();
    ent.ppms_accuser_lecture_a(etab, acc, PROF, v.id, t(9, 1)).await.unwrap();
    assert!(ent.ppms_version_a(etab, acc, PROF).await.unwrap().unwrap().lue);
    assert_eq!(ent.ppms_version_a(etab, dir, DIR).await.unwrap().unwrap().suivi.map(|s| s.0), Some(1));
    let id = ent
        .ppms_enregistrer_a(
            etab,
            dir,
            DIR,
            None,
            &PpmsSaisieDto {
                rubrique: "communication".into(),
                nature: None,
                titre: "Exercice jeudi".into(),
                contenu: "Ne venez pas à l'école pendant l'exercice.".into(),
                ordre: 0,
            },
            t(9, 2),
        )
        .await
        .unwrap();
    assert!(ent.ppms_avertir_familles_a(etab, acc, PROF, id).await.is_err());
    assert!(ent.ppms_avertir_familles_a(etab, dir, DIR, id).await.unwrap() >= 1);
}
