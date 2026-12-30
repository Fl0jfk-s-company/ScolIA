//! Socle 21, lot V16 « enseignements externes et contrôle du baccalauréat » : tests sur base (feature `labo`).
//! Aucune horloge réelle : jours fixes dans l'année 2031-2032 du monde V1 (T1 : arrêt le 2031-12-05 ; T2 : arrêt le
//! 2032-03-20, dernière période).

use super::*;
use crate::tests_evaluations::labo;
use crate::tests_evaluations_v1::{d, evaluation, monde_v1, note, DIR, PROF, W};
use chrono::NaiveDate;
use domain_eleve::evaluation_moteur::Comptage;
use domain_eleve::DomainError;
use ent_types::evaluations_v16::*;
use ent_types::evaluations_v5::{
    DeclarerEnseignementExterneBody, EnseignementExterneDto, SaisirMoyenneExterneBody,
};
use uuid::Uuid;

const ADM: &str = "administratif";

async fn enseignement(
    ent: &PgEnt,
    w: &W,
    eleve: Uuid,
    matiere: Uuid,
    compte: bool,
    referent: Option<&str>,
) -> EnseignementExterneDto {
    ent.eva_v5_declarer_enseignement_externe_for_actor(
        w.etab,
        w.direction,
        DIR,
        &DeclarerEnseignementExterneBody {
            eleve_id: eleve,
            matiere_id: matiere,
            organisme: "cned".into(),
            organisme_libelle: None,
            du: d(2031, 9, 1),
            au: None,
            referent: referent.map(str::to_string),
            compte_moyenne_generale: compte,
        },
    )
    .await
    .unwrap()
}

fn moy(
    periode: Uuid,
    statut: &str,
    valeur: Option<i64>,
    motif: Option<&str>,
) -> SaisirMoyenneExterneBody {
    SaisirMoyenneExterneBody {
        periode_id: periode,
        statut: statut.into(),
        valeur_m: valeur,
        bareme_m: None,
        appreciation_transcrite: None,
        document_id: None,
        motif: motif.map(str::to_string),
    }
}

fn relance(periode: Uuid, canal: &str, message: Option<&str>) -> TracerRelanceBody {
    TracerRelanceBody {
        periode_id: periode,
        canal: canal.into(),
        message: message.map(str::to_string),
    }
}

fn ligne(a: &MoyennesAttenduesDto, ens: Uuid) -> &MoyenneAttendueDto {
    a.attendues
        .iter()
        .find(|x| x.enseignement_externe_id == ens)
        .expect("enseignement attendu")
}

async fn nom_prenom(ent: &PgEnt, w: &W, eleve: Uuid) -> (String, String) {
    sqlx::query_as("SELECT nom, prenom FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
        .bind(w.etab)
        .bind(eleve)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

fn est_refus(e: &EntDbError) -> bool {
    matches!(e, EntDbError::SaisieInvalide(_))
}
fn est_conflit(e: &EntDbError) -> bool {
    matches!(e, EntDbError::ConflitDossier(_))
}

/// EVA-242, CE-67 : une moyenne externe manquante devient « à relancer » à J-15 de l'arrêt de la classe ; la relance
/// est préparée (état civil, date d'arrêt, référent), tracée une fois par jour, et ne se trace plus une fois la moyenne
/// saisie ; après l'arrêt, la moyenne manquante est « en retard ». Le secrétariat ne lit jamais le statut exact.
#[tokio::test]
async fn v16_moyennes_attendues_relance_preparee_tracee_et_en_retard() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let adm = cast.administratif.user_id;
    let (a, b) = (w.eleves_a[0], w.eleves_a[1]);
    let fr = enseignement(&ent, &w, a, w.francais, true, Some("Mme Durand")).await;
    let ma = enseignement(&ent, &w, b, w.maths, false, None).await;

    // Avant J-15 (arrêt le 05/12) : attendue, manquante, pas encore à relancer.
    let v = ent
        .eva_v16_moyennes_attendues_for_actor(w.etab, adm, ADM, d(2031, 11, 10), w.t1, w.classe_a)
        .await
        .unwrap();
    assert_eq!(v.date_arret, Some(d(2031, 12, 5)));
    assert_eq!(v.jours_avant_arret, Some(25));
    assert_eq!(v.etat_classe, "ouverte");
    assert_eq!(
        v.attendues.len(),
        2,
        "un élève de la classe D n'apparaît pas ; deux enseignements en classe A"
    );
    assert_eq!(ligne(&v, fr.id).etat, "manquante");
    assert!(!ligne(&v, fr.id).a_relancer && !ligne(&v, fr.id).en_retard);
    assert_eq!((v.a_relancer, v.manquantes), (0, 2));

    // J-14 : à relancer.
    let v = ent
        .eva_v16_moyennes_attendues_for_actor(w.etab, adm, ADM, d(2031, 11, 21), w.t1, w.classe_a)
        .await
        .unwrap();
    assert!(ligne(&v, fr.id).a_relancer);
    assert_eq!(v.a_relancer, 2);

    // Message préparé : état civil, classe, date d'arrêt, référent.
    let (nom, prenom) = nom_prenom(&ent, &w, a).await;
    let p = ent
        .eva_v16_preparer_relance_for_actor(w.etab, adm, ADM, fr.id, w.t1)
        .await
        .unwrap();
    assert_eq!(p.echeance, d(2031, 12, 5));
    assert_eq!(p.classe_id, w.classe_a);
    assert_eq!(p.destinataire.as_deref(), Some("Mme Durand"));
    assert!(
        p.message.starts_with("Bonjour Mme Durand,"),
        "{}",
        p.message
    );
    assert!(
        p.message.contains(&format!("{prenom} {nom}")),
        "{}",
        p.message
    );
    assert!(
        p.message.contains("05/12/2031") && p.message.contains("auprès du CNED"),
        "{}",
        p.message
    );
    assert!(p.objet.contains("Français"), "{}", p.objet);

    // Tracer : canal fermé, une fois par jour ; à défaut de message, le message préparé est gardé.
    let e = ent
        .eva_v16_tracer_relance_for_actor(
            w.etab,
            adm,
            ADM,
            d(2031, 11, 21),
            fr.id,
            &relance(w.t1, "pigeon", None),
        )
        .await
        .unwrap_err();
    assert!(est_refus(&e), "{e:?}");
    let e = ent
        .eva_v16_tracer_relance_for_actor(
            w.etab,
            adm,
            ADM,
            d(2031, 11, 21),
            fr.id,
            &relance(w.t1, "courriel", Some("x")),
        )
        .await
        .unwrap_err();
    assert!(est_refus(&e), "message trop court : {e:?}");
    let r = ent
        .eva_v16_tracer_relance_for_actor(
            w.etab,
            adm,
            ADM,
            d(2031, 11, 21),
            fr.id,
            &relance(w.t1, "courriel", None),
        )
        .await
        .unwrap();
    assert_eq!(
        (r.canal.as_str(), r.par, r.jour, r.echeance),
        ("courriel", adm, d(2031, 11, 21), d(2031, 12, 5))
    );
    assert_eq!(r.message, p.message);
    let e = ent
        .eva_v16_tracer_relance_for_actor(
            w.etab,
            w.direction,
            DIR,
            d(2031, 11, 21),
            fr.id,
            &relance(w.t1, "telephone", None),
        )
        .await
        .unwrap_err();
    assert!(est_conflit(&e), "une relance par jour : {e:?}");
    let v = ent
        .eva_v16_moyennes_attendues_for_actor(w.etab, adm, ADM, d(2031, 11, 25), w.t1, w.classe_a)
        .await
        .unwrap();
    let l = ligne(&v, fr.id);
    assert!(!l.a_relancer, "relancée dans la fenêtre");
    assert_eq!(
        (l.relances, l.derniere_relance_canal.as_deref()),
        (1, Some("courriel"))
    );
    assert!(ligne(&v, ma.id).a_relancer);

    // « En attente » saisi par la direction : toujours attendu ; le secrétariat ne lit pas le statut, la direction si.
    ent.eva_v5_saisir_moyenne_externe_for_actor(
        w.etab,
        w.direction,
        DIR,
        fr.id,
        &moy(w.t1, "en_attente", None, None),
    )
    .await
    .unwrap();
    let v = ent
        .eva_v16_moyennes_attendues_for_actor(w.etab, adm, ADM, d(2031, 11, 25), w.t1, w.classe_a)
        .await
        .unwrap();
    assert_eq!(
        (
            ligne(&v, fr.id).etat.as_str(),
            ligne(&v, fr.id).statut.as_deref()
        ),
        ("en_attente", None)
    );
    let v = ent
        .eva_v16_moyennes_attendues_for_actor(
            w.etab,
            w.direction,
            DIR,
            d(2031, 11, 25),
            w.t1,
            w.classe_a,
        )
        .await
        .unwrap();
    assert_eq!(ligne(&v, fr.id).statut.as_deref(), Some("en_attente"));

    // Saisie : plus attendue, plus de relance possible.
    ent.eva_v5_saisir_moyenne_externe_for_actor(
        w.etab,
        w.direction,
        DIR,
        fr.id,
        &moy(w.t1, "moyenne", Some(14_000), Some("moyenne reçue du CNED")),
    )
    .await
    .unwrap();
    let e = ent
        .eva_v16_tracer_relance_for_actor(
            w.etab,
            adm,
            ADM,
            d(2031, 11, 26),
            fr.id,
            &relance(w.t1, "courriel", None),
        )
        .await
        .unwrap_err();
    assert!(est_conflit(&e), "{e:?}");

    // Après l'arrêt : la moyenne manquante est en retard et à relancer (aucune relance tracée).
    let v = ent
        .eva_v16_moyennes_attendues_for_actor(w.etab, adm, ADM, d(2031, 12, 8), w.t1, w.classe_a)
        .await
        .unwrap();
    assert_eq!(ligne(&v, fr.id).etat, "saisie");
    assert!(!ligne(&v, fr.id).a_relancer && !ligne(&v, fr.id).en_retard);
    let l = ligne(&v, ma.id);
    assert!(l.en_retard && l.a_relancer);
    assert_eq!((v.a_relancer, v.manquantes), (1, 1));

    // Relances listées, la plus récente d'abord.
    let rs = ent
        .eva_v16_relances_for_actor(w.etab, adm, ADM, fr.id)
        .await
        .unwrap();
    assert_eq!(rs.len(), 1);

    // Droits : un professeur, et la famille, sont refusés ; un enseignement inconnu n'est pas un oracle d'existence.
    for (acteur, role) in [
        (w.prof, PROF),
        (cast.parent_lea.user_id, "parent"),
        (cast.cpe.user_id, "cpe"),
    ] {
        let e = ent
            .eva_v16_moyennes_attendues_for_actor(
                w.etab,
                acteur,
                role,
                d(2031, 11, 25),
                w.t1,
                w.classe_a,
            )
            .await
            .unwrap_err();
        assert!(matches!(e, EntDbError::Forbidden), "{role} : {e:?}");
        let e = ent
            .eva_v16_preparer_relance_for_actor(w.etab, acteur, role, Uuid::new_v4(), w.t1)
            .await
            .unwrap_err();
        assert!(matches!(e, EntDbError::Forbidden), "{role} : {e:?}");
    }
    let e = ent
        .eva_v16_preparer_relance_for_actor(w.etab, adm, ADM, Uuid::new_v4(), w.t1)
        .await
        .unwrap_err();
    assert!(
        matches!(e, EntDbError::Domain(DomainError::NotFound)),
        "{e:?}"
    );

    // La période doit être celle de la classe ; une période d'un élève sans classe y est refusée.
    let e = ent
        .eva_v16_moyennes_attendues_for_actor(
            w.etab,
            adm,
            ADM,
            d(2031, 11, 25),
            Uuid::new_v4(),
            w.classe_a,
        )
        .await
        .unwrap_err();
    assert!(
        matches!(e, EntDbError::Domain(DomainError::NotFound)),
        "{e:?}"
    );

    // Ajout seul : une relance ne se modifie ni ne s'efface.
    for sql in [
        "UPDATE eva_relance_externe SET canal = 'autre' WHERE id = $1",
        "DELETE FROM eva_relance_externe WHERE id = $1",
    ] {
        let r = sqlx::query(sql).bind(r.id).execute(ent.pool_verif()).await;
        assert!(r.is_err(), "{sql}");
    }
}

/// EVA-240 : clôture, libellé et référent d'un enseignement externe évoluent avec un motif, journalisés en ajout seul ;
/// un geste sans changement n'écrit rien ; seule la direction fait évoluer, le secrétariat lit le journal.
#[tokio::test]
async fn v16_un_enseignement_externe_evolue_avec_un_motif_et_un_journal() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let adm = cast.administratif.user_id;
    let ens = enseignement(&ent, &w, w.eleves_a[0], w.francais, true, None).await;
    let corps = |au: Option<NaiveDate>, referent: Option<&str>, motif: &str| {
        ModifierEnseignementExterneBody {
            au,
            referent: referent.map(str::to_string),
            motif: motif.into(),
            ..Default::default()
        }
    };

    let e = ent
        .eva_v16_modifier_enseignement_externe_for_actor(
            w.etab,
            adm,
            ADM,
            ens.id,
            &corps(None, Some("M. X"), "nouveau contact"),
        )
        .await
        .unwrap_err();
    assert!(matches!(e, EntDbError::Forbidden), "secrétariat : {e:?}");
    let e = ent
        .eva_v16_modifier_enseignement_externe_for_actor(
            w.etab,
            w.direction,
            DIR,
            ens.id,
            &corps(None, Some("M. X"), "x"),
        )
        .await
        .unwrap_err();
    assert!(est_refus(&e), "motif court : {e:?}");
    let e = ent
        .eva_v16_modifier_enseignement_externe_for_actor(
            w.etab,
            w.direction,
            DIR,
            ens.id,
            &corps(Some(d(2031, 8, 1)), None, "fin avant le début"),
        )
        .await
        .unwrap_err();
    assert!(est_refus(&e), "{e:?}");

    let j = ent
        .eva_v16_modifier_enseignement_externe_for_actor(
            w.etab,
            w.direction,
            DIR,
            ens.id,
            &corps(
                Some(d(2032, 1, 15)),
                Some("Mme Leroy, CNED"),
                "fin de l'inscription au CNED",
            ),
        )
        .await
        .unwrap();
    assert_eq!(j.len(), 1);
    assert_eq!((j[0].au_avant, j[0].au_apres), (None, Some(d(2032, 1, 15))));
    assert_eq!(
        (
            j[0].referent_avant.as_deref(),
            j[0].referent_apres.as_deref()
        ),
        (None, Some("Mme Leroy, CNED"))
    );
    assert_eq!(j[0].par, w.direction);

    // Geste sans changement : aucune ligne.
    let j = ent
        .eva_v16_modifier_enseignement_externe_for_actor(
            w.etab,
            w.direction,
            DIR,
            ens.id,
            &corps(Some(d(2032, 1, 15)), Some("Mme Leroy, CNED"), "même chose"),
        )
        .await
        .unwrap();
    assert_eq!(j.len(), 1);

    // Rouvrir et effacer le référent.
    let j = ent
        .eva_v16_modifier_enseignement_externe_for_actor(
            w.etab,
            w.direction,
            DIR,
            ens.id,
            &ModifierEnseignementExterneBody {
                rouvrir: true,
                effacer_referent: true,
                motif: "réinscription au CNED".into(),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert_eq!(j.len(), 2);
    assert_eq!(
        (j[0].au_apres, j[0].referent_apres.as_deref()),
        (None, None)
    );

    // Le secrétariat lit le journal ; un professeur non.
    assert_eq!(
        ent.eva_v16_journal_enseignement_externe_for_actor(w.etab, adm, ADM, ens.id)
            .await
            .unwrap()
            .len(),
        2
    );
    let e = ent
        .eva_v16_journal_enseignement_externe_for_actor(w.etab, w.prof, PROF, ens.id)
        .await
        .unwrap_err();
    assert!(matches!(e, EntDbError::Forbidden), "{e:?}");

    // Une fois clos, l'enseignement n'est plus attendu sur une période postérieure.
    ent.eva_v16_modifier_enseignement_externe_for_actor(
        w.etab,
        w.direction,
        DIR,
        ens.id,
        &corps(Some(d(2031, 12, 1)), None, "arrêt du CNED en décembre"),
    )
    .await
    .unwrap();
    let v = ent
        .eva_v16_moyennes_attendues_for_actor(w.etab, adm, ADM, d(2032, 3, 10), w.t2, w.classe_a)
        .await
        .unwrap();
    assert!(v
        .attendues
        .iter()
        .all(|x| x.enseignement_externe_id != ens.id));
    let e = ent
        .eva_v16_preparer_relance_for_actor(w.etab, adm, ADM, ens.id, w.t2)
        .await
        .unwrap_err();
    assert!(est_refus(&e), "hors des dates : {e:?}");

    // Ajout seul.
    let r = sqlx::query(
        "DELETE FROM eva_enseignement_externe_journal WHERE enseignement_externe_id = $1",
    )
    .bind(ens.id)
    .execute(ent.pool_verif())
    .await;
    assert!(r.is_err());
}

async fn niveau(ent: &PgEnt, w: &W, classe: Uuid, code: &str, libelle: &str) {
    let n = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, $4)",
    )
    .bind(n)
    .bind(w.etab)
    .bind(format!("{code}{}", &n.simple().to_string()[..6]))
    .bind(libelle)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("UPDATE ent_classe SET niveau_id = $2 WHERE id = $1")
        .bind(classe)
        .bind(n)
        .execute(ent.pool_verif())
        .await
        .unwrap();
}

/// EVA-280, R-V45, R-29, CE-91 : sur la dernière période de terminale, les élèves et enseignements sans moyenne
/// annuelle chiffrée sont listés, hors dispense ; un enseignement suivi au CNED et compté est attendu ; l'évaluation de
/// remplacement déjà convoquée est indiquée. Non applicable hors dernière période et hors 1ʳᵉ / terminale.
#[tokio::test]
async fn v16_controle_bac_moyennes_annuelles_manquantes_dispense_externe_remplacement() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    niveau(&ent, &w, w.classe_a, "TLE", "Terminale générale").await;
    let (a, b, c) = (w.eleves_a[0], w.eleves_a[1], w.eleves_a[2]);
    // a : maths et français notés ; b : maths seulement ; c : rien, mais dispensé de français.
    let ev_m = evaluation(
        &ent,
        &w,
        w.cours_maths,
        d(2031, 10, 10),
        "DS 1",
        20.0,
        1.0,
        Comptage::Normal,
        true,
    )
    .await;
    let ev_f = evaluation(
        &ent,
        &w,
        w.cours_fr,
        d(2031, 10, 12),
        "Dissertation",
        20.0,
        1.0,
        Comptage::Normal,
        true,
    )
    .await;
    for e in [a, b] {
        ent.eva_v1_ecrire_resultat_for_actor(w.etab, w.prof, PROF, &note(ev_m, e, 12_000))
            .await
            .unwrap();
    }
    let prof_fr: Uuid = sqlx::query_scalar(
        "SELECT prof_user_id FROM ent_service_enseignement WHERE etablissement_id = $1 AND cours_id = $2 LIMIT 1",
    )
    .bind(w.etab)
    .bind(w.cours_fr)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.eva_v1_ecrire_resultat_for_actor(w.etab, prof_fr, PROF, &note(ev_f, a, 11_000))
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO eva_dispense_port (id, etablissement_id, eleve_id, matiere_id, nature, du, au, saisi_par)
         VALUES ($1, $2, $3, $4, 'dispense', '2031-09-01', NULL, $5)",
    )
    .bind(Uuid::new_v4())
    .bind(w.etab)
    .bind(c)
    .bind(w.francais)
    .bind(w.direction)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    // b suit une LV au CNED, comptée : sa moyenne externe est attendue.
    let lv = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_matiere (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, 'Allemand')")
        .bind(lv)
        .bind(w.etab)
        .bind(format!("AL{}", &lv.simple().to_string()[..6]))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    enseignement(&ent, &w, b, lv, true, None).await;
    // c : convocation à l'évaluation de remplacement en maths.
    sqlx::query(
        "INSERT INTO eva_rattrapage (id, etablissement_id, evaluation_id, eleve_id, nature, seance_id, prevu_le, echeance,
                                     cree_par, modifie_par)
         VALUES ($1, $2, $3, $4, 'remplacement', $5, '2032-03-15', '2032-03-15', $6, $6)",
    )
    .bind(Uuid::new_v4())
    .bind(w.etab)
    .bind(ev_m)
    .bind(c)
    .bind(Uuid::new_v4())
    .bind(w.direction)
    .execute(ent.pool_verif())
    .await
    .unwrap();

    let jour = d(2032, 3, 10);
    // T1 : pas la dernière période.
    let r = ent
        .eva_v16_controle_bac_for_actor(w.etab, w.direction, DIR, jour, w.t1, w.classe_a)
        .await
        .unwrap();
    assert!(!r.applicable && !r.derniere_periode && r.niveau.as_deref() == Some("terminale"));
    assert!(r.manques.is_empty());

    let r = ent
        .eva_v16_controle_bac_for_actor(w.etab, w.direction, DIR, jour, w.t2, w.classe_a)
        .await
        .unwrap();
    assert!(r.applicable, "{r:?}");
    let mut vus: Vec<(Uuid, Uuid, bool, Option<String>)> = r
        .manques
        .iter()
        .map(|m| (m.eleve_id, m.matiere_id, m.externe, m.remplacement.clone()))
        .collect();
    vus.sort();
    let mut attendus = vec![
        (b, w.francais, false, None),
        (b, lv, true, None),
        (c, w.maths, false, Some("convoque".to_string())),
    ];
    attendus.sort();
    assert_eq!(
        vus, attendus,
        "a complet ; c dispensé de français ; b : français et l'allemand du CNED"
    );
    assert_eq!(r.sans_remplacement, 2);

    // Une moyenne externe saisie (et comptée) vaut moyenne annuelle.
    let ens = ent
        .eva_v5_enseignements_externes_for_actor(w.etab, w.direction, DIR, jour, b)
        .await
        .unwrap()
        .into_iter()
        .find(|e| e.matiere_id == lv)
        .unwrap();
    ent.eva_v5_saisir_moyenne_externe_for_actor(
        w.etab,
        w.direction,
        DIR,
        ens.id,
        &moy(w.t1, "moyenne", Some(13_000), None),
    )
    .await
    .unwrap();
    let r = ent
        .eva_v16_controle_bac_for_actor(w.etab, w.direction, DIR, jour, w.t2, w.classe_a)
        .await
        .unwrap();
    assert!(r.manques.iter().all(|m| m.matiere_id != lv), "{r:?}");

    // Hors terminale (classe D sans niveau), non applicable.
    let r = ent
        .eva_v16_controle_bac_for_actor(w.etab, w.direction, DIR, jour, w.t2, w.classe_d)
        .await
        .unwrap();
    assert!(!r.applicable && r.niveau.is_none() && r.manques.is_empty());

    // Droits : le secrétariat et un professeur non principal sont refusés ; le professeur principal lit.
    for (acteur, role) in [
        (cast.administratif.user_id, ADM),
        (w.prof, PROF),
        (cast.parent_lea.user_id, "parent"),
    ] {
        let e = ent
            .eva_v16_controle_bac_for_actor(w.etab, acteur, role, jour, w.t2, w.classe_a)
            .await
            .unwrap_err();
        assert!(matches!(e, EntDbError::Forbidden), "{role} : {e:?}");
    }
    sqlx::query(
        "UPDATE ent_service_enseignement SET professeur_principal = true
          WHERE etablissement_id = $1 AND prof_user_id = $2 AND classe_id = $3",
    )
    .bind(w.etab)
    .bind(w.prof)
    .bind(w.classe_a)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let r = ent
        .eva_v16_controle_bac_for_actor(w.etab, w.prof, PROF, jour, w.t2, w.classe_a)
        .await
        .unwrap();
    assert!(
        r.applicable && r.manques.len() == 2,
        "français de b et maths de c (l'allemand est saisi) : {r:?}"
    );
}

// ───────────────────────── Correctifs de la contre-revue (C1 à C3) ─────────────────────────

async fn prof_du_cours(ent: &PgEnt, w: &W, cours: Uuid) -> Uuid {
    sqlx::query_scalar(
        "SELECT prof_user_id FROM ent_service_enseignement WHERE etablissement_id = $1 AND cours_id = $2 LIMIT 1",
    )
    .bind(w.etab)
    .bind(cours)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

async fn dispense(
    ent: &PgEnt,
    w: &W,
    eleve: Uuid,
    matiere: Option<Uuid>,
    nature: &str,
    du: NaiveDate,
    au: Option<NaiveDate>,
) {
    sqlx::query(
        "INSERT INTO eva_dispense_port (id, etablissement_id, eleve_id, matiere_id, nature, du, au, saisi_par)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
    )
    .bind(Uuid::new_v4())
    .bind(w.etab)
    .bind(eleve)
    .bind(matiere)
    .bind(nature)
    .bind(du)
    .bind(au)
    .bind(w.direction)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

/// Couples (élève, matière) listés par le contrôle, triés.
fn paires(r: &ControleBacDto) -> Vec<(Uuid, Uuid)> {
    let mut v: Vec<(Uuid, Uuid)> = r
        .manques
        .iter()
        .map(|m| (m.eleve_id, m.matiere_id))
        .collect();
    v.sort();
    v
}

fn tries(mut v: Vec<(Uuid, Uuid)>) -> Vec<(Uuid, Uuid)> {
    v.sort();
    v
}

/// C1 (E1) : une dispense de quelques jours, avec ou sans matière, ne retire ni la matière ni l'élève du contrôle ;
/// seule une dispense (ou une inaptitude totale) couvrant de la première à la dernière période retire la matière.
#[tokio::test]
async fn v16_controle_bac_dispense_courte_ne_retire_pas_la_matiere() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    niveau(&ent, &w, w.classe_a, "TLE", "Terminale générale").await;
    let (a, b, c) = (w.eleves_a[0], w.eleves_a[1], w.eleves_a[2]);
    // a : maths et français notés ; b : maths seulement ; c : rien.
    let ev_m = evaluation(
        &ent,
        &w,
        w.cours_maths,
        d(2031, 10, 10),
        "DS 1",
        20.0,
        1.0,
        Comptage::Normal,
        true,
    )
    .await;
    let ev_f = evaluation(
        &ent,
        &w,
        w.cours_fr,
        d(2031, 10, 12),
        "Dissertation",
        20.0,
        1.0,
        Comptage::Normal,
        true,
    )
    .await;
    for e in [a, b] {
        ent.eva_v1_ecrire_resultat_for_actor(w.etab, w.prof, PROF, &note(ev_m, e, 12_000))
            .await
            .unwrap();
    }
    let prof_fr = prof_du_cours(&ent, &w, w.cours_fr).await;
    ent.eva_v1_ecrire_resultat_for_actor(w.etab, prof_fr, PROF, &note(ev_f, a, 11_000))
        .await
        .unwrap();
    // c : hospitalisé du 6 au 17 octobre, dispense « tous enseignements » ; b : dispense de français de quinze jours.
    dispense(
        &ent,
        &w,
        c,
        None,
        "dispense",
        d(2031, 10, 6),
        Some(d(2031, 10, 17)),
    )
    .await;
    dispense(
        &ent,
        &w,
        b,
        Some(w.francais),
        "dispense",
        d(2031, 10, 6),
        Some(d(2031, 10, 20)),
    )
    .await;

    let jour = d(2032, 3, 10);
    let r = ent
        .eva_v16_controle_bac_for_actor(w.etab, w.direction, DIR, jour, w.t2, w.classe_a)
        .await
        .unwrap();
    assert!(r.applicable, "{r:?}");
    assert_eq!(
        paires(&r),
        tries(vec![(b, w.francais), (c, w.maths), (c, w.francais)]),
        "les dispenses courtes ne retirent rien : {r:?}"
    );

    // Dispense de français couvrant toute l'année (sans fin) et inaptitude totale de maths jusqu'à la fin de la
    // dernière période : les deux matières de c sortent du contrôle ; b reste listé en français.
    dispense(
        &ent,
        &w,
        c,
        Some(w.francais),
        "dispense",
        d(2031, 9, 1),
        None,
    )
    .await;
    dispense(
        &ent,
        &w,
        c,
        Some(w.maths),
        "inaptitude_totale",
        d(2031, 9, 1),
        Some(d(2032, 3, 31)),
    )
    .await;
    let r = ent
        .eva_v16_controle_bac_for_actor(w.etab, w.direction, DIR, jour, w.t2, w.classe_a)
        .await
        .unwrap();
    assert_eq!(paires(&r), vec![(b, w.francais)], "{r:?}");

    // Une dispense qui commence après le début de la première période ne couvre pas l'année.
    dispense(
        &ent,
        &w,
        b,
        Some(w.francais),
        "dispense",
        d(2031, 9, 15),
        None,
    )
    .await;
    let r = ent
        .eva_v16_controle_bac_for_actor(w.etab, w.direction, DIR, jour, w.t2, w.classe_a)
        .await
        .unwrap();
    assert_eq!(paires(&r), vec![(b, w.francais)], "{r:?}");
}

/// C2 (M2) : un élève exclu du cours de la classe, ou un cours de classe fermé avant la fin de la dernière période,
/// ne fait plus attendre de moyenne annuelle.
#[tokio::test]
async fn v16_controle_bac_cours_exclu_ou_ferme_non_compte() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    niveau(&ent, &w, w.classe_a, "TLE", "Terminale générale").await;
    let (a, b, c) = (w.eleves_a[0], w.eleves_a[1], w.eleves_a[2]);
    // Tous notés en maths ; seul a l'est en français.
    let ev_m = evaluation(
        &ent,
        &w,
        w.cours_maths,
        d(2031, 10, 10),
        "DS 1",
        20.0,
        1.0,
        Comptage::Normal,
        true,
    )
    .await;
    let ev_f = evaluation(
        &ent,
        &w,
        w.cours_fr,
        d(2031, 10, 12),
        "Dissertation",
        20.0,
        1.0,
        Comptage::Normal,
        true,
    )
    .await;
    for e in [a, b, c] {
        ent.eva_v1_ecrire_resultat_for_actor(w.etab, w.prof, PROF, &note(ev_m, e, 12_000))
            .await
            .unwrap();
    }
    let prof_fr = prof_du_cours(&ent, &w, w.cours_fr).await;
    ent.eva_v1_ecrire_resultat_for_actor(w.etab, prof_fr, PROF, &note(ev_f, a, 11_000))
        .await
        .unwrap();

    let jour = d(2032, 3, 10);
    let r = ent
        .eva_v16_controle_bac_for_actor(w.etab, w.direction, DIR, jour, w.t2, w.classe_a)
        .await
        .unwrap();
    assert!(r.applicable, "{r:?}");
    assert_eq!(
        paires(&r),
        tries(vec![(b, w.francais), (c, w.francais)]),
        "{r:?}"
    );

    // b est exclu du cours de français de la classe (il le suit ailleurs) : plus attendu.
    sqlx::query(
        "INSERT INTO ent_cours_membre (id, etablissement_id, cours_id, eleve_id, nature, motif_code, du)
         VALUES ($1, $2, $3, $4, 'exclusion', 'scolarite_partagee', '2031-09-01')",
    )
    .bind(Uuid::new_v4())
    .bind(w.etab)
    .bind(w.cours_fr)
    .bind(b)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let r = ent
        .eva_v16_controle_bac_for_actor(w.etab, w.direction, DIR, jour, w.t2, w.classe_a)
        .await
        .unwrap();
    assert_eq!(
        paires(&r),
        vec![(c, w.francais)],
        "b exclu du cours : {r:?}"
    );

    // Le cours de français de la classe est fermé fin janvier : il n'est plus attendu de personne.
    sqlx::query(
        "UPDATE ent_cours SET ferme_le = '2032-01-31' WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(w.etab)
    .bind(w.cours_fr)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let r = ent
        .eva_v16_controle_bac_for_actor(w.etab, w.direction, DIR, jour, w.t2, w.classe_a)
        .await
        .unwrap();
    assert!(r.manques.is_empty(), "cours fermé : {r:?}");
    assert_eq!(r.sans_remplacement, 0);
}

/// Met à jour le service de `w.prof` dans la classe A (`$1` établissement, `$2` professeur, `$3` classe).
async fn maj_service_pp(ent: &PgEnt, w: &W, sql: &str) {
    sqlx::query(sql)
        .bind(w.etab)
        .bind(w.prof)
        .bind(w.classe_a)
        .execute(ent.pool_verif())
        .await
        .unwrap_or_else(|e| panic!("{sql} : {e}"));
}

/// C3 (M3) : le professeur principal n'accède au contrôle que si son service est ouvert ce jour-là : un service échu
/// (`au` passé), pas encore commencé (`du` à venir) ou annulé est refusé.
#[tokio::test]
async fn v16_controle_bac_pp_service_annule_ou_echu_refuse() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    niveau(&ent, &w, w.classe_a, "TLE", "Terminale générale").await;
    let jour = d(2032, 3, 10);
    maj_service_pp(
        &ent,
        &w,
        "UPDATE ent_service_enseignement SET professeur_principal = true
          WHERE etablissement_id = $1 AND prof_user_id = $2 AND classe_id = $3",
    )
    .await;
    assert!(ent
        .eva_v16_controle_bac_for_actor(w.etab, w.prof, PROF, jour, w.t2, w.classe_a)
        .await
        .is_ok());

    // Service échu la veille : refusé.
    maj_service_pp(
        &ent,
        &w,
        "UPDATE ent_service_enseignement SET au = '2032-03-09'
          WHERE etablissement_id = $1 AND prof_user_id = $2 AND classe_id = $3",
    )
    .await;
    let e = ent
        .eva_v16_controle_bac_for_actor(w.etab, w.prof, PROF, jour, w.t2, w.classe_a)
        .await
        .unwrap_err();
    assert!(matches!(e, EntDbError::Forbidden), "service échu : {e:?}");

    // Service qui ne commence que le lendemain : refusé.
    maj_service_pp(
        &ent,
        &w,
        "UPDATE ent_service_enseignement SET au = NULL, du = '2032-03-11'
          WHERE etablissement_id = $1 AND prof_user_id = $2 AND classe_id = $3",
    )
    .await;
    let e = ent
        .eva_v16_controle_bac_for_actor(w.etab, w.prof, PROF, jour, w.t2, w.classe_a)
        .await
        .unwrap_err();
    assert!(
        matches!(e, EntDbError::Forbidden),
        "service à venir : {e:?}"
    );

    // Dates rétablies : le professeur principal lit de nouveau ; puis service annulé : refusé.
    maj_service_pp(
        &ent,
        &w,
        "UPDATE ent_service_enseignement SET du = NULL
          WHERE etablissement_id = $1 AND prof_user_id = $2 AND classe_id = $3",
    )
    .await;
    assert!(ent
        .eva_v16_controle_bac_for_actor(w.etab, w.prof, PROF, jour, w.t2, w.classe_a)
        .await
        .is_ok());
    maj_service_pp(
        &ent,
        &w,
        "UPDATE ent_service_enseignement SET etat = 'annule'
          WHERE etablissement_id = $1 AND prof_user_id = $2 AND classe_id = $3",
    )
    .await;
    let e = ent
        .eva_v16_controle_bac_for_actor(w.etab, w.prof, PROF, jour, w.t2, w.classe_a)
        .await
        .unwrap_err();
    assert!(matches!(e, EntDbError::Forbidden), "service annulé : {e:?}");
}
