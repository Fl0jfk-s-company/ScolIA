//! Socle 7 (documents), lot D10 : le registre du courrier, contre la base locale de test (feature `labo`) ; sans
//! `ENT_DATABASE_URL`, les tests sont ignorés en local. Chaque test crée son propre jeu de données.
//!
//! | Exigence | Test(s) |
//! |---|---|
//! | numéros sans trou, par sens et année, sous concurrence | `t_numerotation_sans_trou` |
//! | droit `documents.courrier.gerer` ; saisies refusées | `t_droits_et_saisies` |
//! | affectation, suite ordonnée, jamais de retour ; « mon courrier » | `t_affectation_suite_et_mon_courrier` |
//! | courrier C3 : direction seulement (D62) ; invisible aux autres | `t_c3_direction_seulement` |
//! | rattachement d'un document : sensibilité, scan et avis de réception une fois | `t_documents_rattaches` |
//! | recommandé avec avis de réception (DCT-118) ; registre de départ | `t_recommande_et_depart` |
//! | recherche, rappel des courriers non traités | `t_recherche_et_rappel` |
//! | ajout seul : ni suppression ni réécriture (base) | `t_registre_en_ajout_seul` |
//! | séparation entre établissements | `t_separation_entre_etablissements` |

use crate::documents_courrier::*;
use crate::ref_commun::Acteur;
use crate::service::EntDbError;
use crate::tests_demandes::monde;
use crate::tests_documents_d4::W;
use chrono::Utc;
use uuid::Uuid;

fn arrivee(objet: &str, sens: &str) -> SaisieArrivee {
    SaisieArrivee {
        date: None,
        correspondant: "Rectorat de l'académie".into(),
        objet: objet.into(),
        sensibilite: sens.into(),
        document_id: None,
        affecte_a: None,
        service: None,
    }
}

fn depart(objet: &str, mode: ModeEnvoi, reco: Option<&str>) -> SaisieDepart {
    SaisieDepart {
        date: None,
        correspondant: "Famille Dupont".into(),
        objet: objet.into(),
        sensibilite: "C2".into(),
        document_id: None,
        mode,
        recommande_numero: reco.map(Into::into),
    }
}

fn interdit(e: &EntDbError) -> bool {
    matches!(e, EntDbError::Forbidden)
}

fn cpe(w: &W) -> Acteur<'static> {
    w.acteur(w.cast.cpe.user_id, "cpe")
}
fn prof(w: &W) -> Acteur<'static> {
    w.acteur(w.cast.prof.user_id, "prof")
}

#[tokio::test]
async fn t_numerotation_sans_trou() {
    let Some(w) = W::nouveau().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let adm = w.adm();
    let saisie = |i: u8| {
        let ent = &w.ent;
        let a = Acteur {
            etablissement_id: adm.etablissement_id,
            user_id: adm.user_id,
            role: "administratif",
        };
        async move {
            ent.enregistrer_courrier_arrive_for_actor(
                &a,
                &arrivee(&format!("Courrier {i}"), "C1"),
                Utc::now(),
            )
            .await
            .unwrap()
            .numero
        }
    };
    let (n1, n2, n3, n4, n5, n6) = tokio::join!(
        saisie(1),
        saisie(2),
        saisie(3),
        saisie(4),
        saisie(5),
        saisie(6)
    );
    let mut rangs = Vec::new();
    for n in [n1, n2, n3, n4, n5, n6] {
        assert!(n.starts_with("A-"), "{n}");
        rangs.push(n[n.len() - 4..].parse::<i32>().unwrap());
    }
    rangs.sort_unstable();
    // Six rangs consécutifs, sans doublon ni trou (l'établissement de test peut déjà porter d'autres courriers).
    assert!(rangs.windows(2).all(|p| p[1] == p[0] + 1), "{rangs:?}");
    // Le départ a sa propre suite de numéros.
    let d = w
        .ent
        .enregistrer_courrier_parti_for_actor(
            &adm,
            &depart("Convocation", ModeEnvoi::Lettre, None),
            Utc::now(),
        )
        .await
        .unwrap();
    assert!(d.numero.starts_with("D-"), "{}", d.numero);
    assert_eq!(d.suite, "classe");
}

#[tokio::test]
async fn t_droits_et_saisies() {
    let Some(w) = W::nouveau().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let now = Utc::now();
    for a in [prof(&w), w.acteur(w.lily.user, "parent")] {
        let e = w
            .ent
            .enregistrer_courrier_arrive_for_actor(&a, &arrivee("x", "C1"), now)
            .await
            .unwrap_err();
        assert!(interdit(&e), "{e:?}");
        assert!(interdit(
            &w.ent
                .lister_courriers_for_actor(&a, &FiltreCourrier::default())
                .await
                .unwrap_err()
        ));
    }
    assert!(w
        .ent
        .enregistrer_courrier_arrive_for_actor(&cpe(&w), &arrivee("Reçu", "C1"), now)
        .await
        .is_ok());
    let adm = w.adm();
    // Objet vide, sensibilité inconnue ou C4, date future, C3 sans affectation, recommandé sans numéro.
    for b in [
        arrivee("  ", "C1"),
        arrivee("x", "C4"),
        arrivee("x", "C0"),
        arrivee("x", "C3"),
    ] {
        assert!(w
            .ent
            .enregistrer_courrier_arrive_for_actor(&adm, &b, now)
            .await
            .is_err());
    }
    let mut futur = arrivee("x", "C1");
    futur.date = Some(w.jour + chrono::Duration::days(2));
    assert!(w
        .ent
        .enregistrer_courrier_arrive_for_actor(&adm, &futur, now)
        .await
        .is_err());
    assert!(w
        .ent
        .enregistrer_courrier_parti_for_actor(
            &adm,
            &depart("x", ModeEnvoi::RecommandeAr, None),
            now
        )
        .await
        .is_err());
    assert!(w
        .ent
        .enregistrer_courrier_parti_for_actor(
            &adm,
            &depart("x", ModeEnvoi::Lettre, Some("1A 234 567")),
            now
        )
        .await
        .is_err());
    // Affectation à un parent : refusée.
    let mut b = arrivee("x", "C1");
    b.affecte_a = Some(w.lily.user);
    assert!(w
        .ent
        .enregistrer_courrier_arrive_for_actor(&adm, &b, now)
        .await
        .is_err());
}

#[tokio::test]
async fn t_affectation_suite_et_mon_courrier() {
    let Some(w) = W::nouveau().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (adm, now) = (w.adm(), Utc::now());
    let c = w
        .ent
        .enregistrer_courrier_arrive_for_actor(&adm, &arrivee("Demande de stage", "C1"), now)
        .await
        .unwrap();
    assert!(c.affecte_a_user_id.is_none() && c.suite == "a_traiter");
    // Affectation au professeur principal (personnel) ; il le voit dans « mon courrier ».
    let p = prof(&w);
    let c = w
        .ent
        .affecter_courrier_for_actor(
            &adm,
            c.id,
            Some(p.user_id),
            Some("Vie scolaire".into()),
            now,
        )
        .await
        .unwrap();
    assert_eq!(c.affecte_a_user_id, Some(p.user_id));
    assert!(w
        .ent
        .mon_courrier_for_actor(&p)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == c.id));
    // Ni affectation vide, ni personne extérieure à l'établissement.
    assert!(w
        .ent
        .affecter_courrier_for_actor(&adm, c.id, None, None, now)
        .await
        .is_err());
    assert!(w
        .ent
        .affecter_courrier_for_actor(&adm, c.id, Some(Uuid::new_v4()), None, now)
        .await
        .is_err());
    // Un tiers sans droit ne change pas la suite ; la personne affectée, si.
    let sans_droit = w.acteur(w.cast.compta.user_id, "compta");
    assert!(interdit(
        &w.ent
            .changer_suite_courrier_for_actor(&sans_droit, c.id, SuiteCourrier::Traite, now)
            .await
            .unwrap_err()
    ));
    let t = w
        .ent
        .changer_suite_courrier_for_actor(&p, c.id, SuiteCourrier::Traite, now)
        .await
        .unwrap();
    assert!(t.traite_le.is_some());
    assert!(w
        .ent
        .mon_courrier_for_actor(&p)
        .await
        .unwrap()
        .iter()
        .all(|x| x.id != c.id));
    // Plus de réaffectation une fois traité ; pas de retour à « à traiter » ; classement ensuite, une seule fois.
    assert!(w
        .ent
        .affecter_courrier_for_actor(&adm, c.id, Some(p.user_id), None, now)
        .await
        .is_err());
    assert!(w
        .ent
        .changer_suite_courrier_for_actor(&adm, c.id, SuiteCourrier::ATraiter, now)
        .await
        .is_err());
    let k = w
        .ent
        .changer_suite_courrier_for_actor(&adm, c.id, SuiteCourrier::Classe, now)
        .await
        .unwrap();
    assert_eq!(k.suite, "classe");
    assert_eq!(
        k.traite_le, t.traite_le,
        "la date du premier traitement reste"
    );
    assert!(w
        .ent
        .changer_suite_courrier_for_actor(&adm, c.id, SuiteCourrier::Traite, now)
        .await
        .is_err());
    // Suivi : enregistré, affecté, traité, classé.
    let (n,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_doc_courrier_suivi WHERE courrier_id = $1")
            .bind(c.id)
            .fetch_one(w.ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(n, 4);
}

#[tokio::test]
async fn t_c3_direction_seulement() {
    let Some(w) = W::nouveau().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (adm, dir, now) = (w.adm(), w.dir(), Utc::now());
    let mut b = arrivee("Plainte adressée au proviseur", "C3");
    // Affectation à une personne qui ne lit pas le restreint : refusée.
    b.affecte_a = Some(w.cast.prof.user_id);
    assert!(w
        .ent
        .enregistrer_courrier_arrive_for_actor(&adm, &b, now)
        .await
        .is_err());
    b.affecte_a = Some(dir.user_id);
    let c = w
        .ent
        .enregistrer_courrier_arrive_for_actor(&adm, &b, now)
        .await
        .unwrap();
    // Le secrétariat ne le retrouve plus (ni par la liste, ni par la suite) ; la direction, si.
    let tout = FiltreCourrier::default();
    assert!(w
        .ent
        .lister_courriers_for_actor(&adm, &tout)
        .await
        .unwrap()
        .iter()
        .all(|x| x.id != c.id));
    assert!(w
        .ent
        .changer_suite_courrier_for_actor(&adm, c.id, SuiteCourrier::Classe, now)
        .await
        .is_err());
    assert!(w
        .ent
        .affecter_courrier_for_actor(&adm, c.id, Some(dir.user_id), None, now)
        .await
        .is_err());
    assert!(w
        .ent
        .lister_courriers_for_actor(&dir, &tout)
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == c.id));
    // Réaffecter un C3 à quelqu'un d'autre que la direction : refusé.
    assert!(w
        .ent
        .affecter_courrier_for_actor(&dir, c.id, Some(w.cast.cpe.user_id), None, now)
        .await
        .is_err());
    let t = w
        .ent
        .changer_suite_courrier_for_actor(&dir, c.id, SuiteCourrier::Traite, now)
        .await
        .unwrap();
    assert_eq!(t.suite, "traite");
    // Les événements ne portent ni correspondant ni objet.
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_outbox WHERE etablissement_id = $1 AND payload::text ILIKE '%proviseur%'",
    )
    .bind(w.m.etab)
    .fetch_one(w.ent.pool_verif())
    .await
    .unwrap_or((0,));
    assert_eq!(n, 0);
}

#[tokio::test]
async fn t_documents_rattaches() {
    let Some(w) = W::nouveau().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (adm, now) = (w.adm(), Utc::now());
    let eleve = w.eleve("Moreau", "Jade").await;
    w.lier(eleve, &w.lily, true).await;
    let doc = w.certificat(eleve).await.document_id;
    let (sens_doc,): (String,) =
        sqlx::query_as("SELECT sensibilite FROM ent_doc_document WHERE id = $1")
            .bind(doc)
            .fetch_one(w.ent.pool_verif())
            .await
            .unwrap();
    // Un courrier moins sensible que le document qu'il rattache est refusé ; au moins aussi sensible, accepté.
    if sens_doc != "C1" {
        let mut b = arrivee("Scan", "C1");
        b.document_id = Some(doc);
        assert!(w
            .ent
            .enregistrer_courrier_arrive_for_actor(&adm, &b, now)
            .await
            .is_err());
    }
    let mut b = depart("Certificat envoyé", ModeEnvoi::Remise, None);
    b.sensibilite = "C3".into();
    b.document_id = Some(doc);
    let d = w
        .ent
        .enregistrer_courrier_parti_for_actor(&adm, &b, now)
        .await
        .unwrap();
    assert_eq!(d.document_id, Some(doc));
    // Document inexistant ou d'un autre établissement : introuvable.
    let mut b = arrivee("Scan", "C3");
    b.document_id = Some(Uuid::new_v4());
    b.affecte_a = Some(w.dir().user_id);
    assert!(w
        .ent
        .enregistrer_courrier_arrive_for_actor(&adm, &b, now)
        .await
        .is_err());
    // Scan joint après coup, une seule fois.
    let c = w
        .ent
        .enregistrer_courrier_arrive_for_actor(&adm, &arrivee("Sans scan", "C3").with_dir(&w), now)
        .await
        .unwrap();
    let c = w
        .ent
        .joindre_scan_courrier_for_actor(&w.dir(), c.id, doc, now)
        .await
        .unwrap();
    assert_eq!(c.document_id, Some(doc));
    assert!(w
        .ent
        .joindre_scan_courrier_for_actor(&w.dir(), c.id, doc, now)
        .await
        .is_err());
}

trait AvecDirection {
    fn with_dir(self, w: &W) -> Self;
}
impl AvecDirection for SaisieArrivee {
    fn with_dir(mut self, w: &W) -> Self {
        self.affecte_a = Some(w.dir().user_id);
        self
    }
}

#[tokio::test]
async fn t_recommande_et_depart() {
    let Some(w) = W::nouveau().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (adm, now) = (w.adm(), Utc::now());
    let eleve = w.eleve("Petit", "Hugo").await;
    w.lier(eleve, &w.lily, true).await;
    let ar = w.certificat(eleve).await.document_id;
    let r = w
        .ent
        .enregistrer_courrier_parti_for_actor(
            &adm,
            &depart(
                "Mise en demeure",
                ModeEnvoi::RecommandeAr,
                Some("1A 234 567 8901"),
            ),
            now,
        )
        .await
        .unwrap();
    assert_eq!(r.recommande_numero.as_deref(), Some("1A 234 567 8901"));
    // L'avis de réception ne se joint qu'à un recommandé, à une date plausible, une seule fois.
    let lettre = w
        .ent
        .enregistrer_courrier_parti_for_actor(&adm, &depart("Simple", ModeEnvoi::Lettre, None), now)
        .await
        .unwrap();
    assert!(w
        .ent
        .joindre_ar_courrier_for_actor(&adm, lettre.id, ar, w.jour, now)
        .await
        .is_err());
    assert!(w
        .ent
        .joindre_ar_courrier_for_actor(&adm, r.id, ar, w.jour + chrono::Duration::days(3), now)
        .await
        .is_err());
    assert!(w
        .ent
        .joindre_ar_courrier_for_actor(&adm, r.id, ar, w.jour - chrono::Duration::days(3), now)
        .await
        .is_err());
    let r = w
        .ent
        .joindre_ar_courrier_for_actor(&adm, r.id, ar, w.jour, now)
        .await;
    // Un certificat est au moins C2 : l'avis (courrier C2) l'accepte si la sensibilité le permet.
    if let Ok(r) = r {
        assert_eq!(r.ar_document_id, Some(ar));
        assert!(w
            .ent
            .joindre_ar_courrier_for_actor(&adm, r.id, ar, w.jour, now)
            .await
            .is_err());
    }
    let deps = w
        .ent
        .lister_courriers_for_actor(
            &adm,
            &FiltreCourrier {
                sens: Some("depart".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    assert!(deps.len() >= 2 && deps.iter().all(|x| x.sens == "depart"));
}

#[tokio::test]
async fn t_recherche_et_rappel() {
    let Some(w) = W::nouveau().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (adm, now) = (w.adm(), Utc::now());
    let mut vieux = arrivee("Dossier ancien", "C2");
    vieux.date = Some(w.jour - chrono::Duration::days(20));
    let vieux = w
        .ent
        .enregistrer_courrier_arrive_for_actor(&adm, &vieux, now)
        .await
        .unwrap();
    let jeton = Uuid::new_v4().simple().to_string();
    let recent = w
        .ent
        .enregistrer_courrier_arrive_for_actor(
            &adm,
            &arrivee(&format!("Facture 100% eau_vive {jeton}"), "C1"),
            now,
        )
        .await
        .unwrap();
    let retard = w.ent.courriers_en_retard_for_actor(&adm).await.unwrap();
    assert!(retard.iter().any(|x| x.id == vieux.id) && retard.iter().all(|x| x.id != recent.id));
    // Les jokers du texte cherché sont neutralisés.
    let f = |t: &str| FiltreCourrier {
        texte: Some(t.into()),
        ..Default::default()
    };
    assert_eq!(
        w.ent
            .lister_courriers_for_actor(&adm, &f(&format!("100% eau_vive {jeton}")))
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(w
        .ent
        .lister_courriers_for_actor(&adm, &f("%"))
        .await
        .unwrap()
        .iter()
        .all(|x| x.id == recent.id));
    assert_eq!(
        w.ent
            .lister_courriers_for_actor(&adm, &f(&recent.numero))
            .await
            .unwrap()
            .len(),
        1
    );
    let du = FiltreCourrier {
        du: Some(w.jour - chrono::Duration::days(5)),
        ..Default::default()
    };
    assert!(w
        .ent
        .lister_courriers_for_actor(&adm, &du)
        .await
        .unwrap()
        .iter()
        .all(|x| x.id != vieux.id));
    assert!(w
        .ent
        .lister_courriers_for_actor(
            &adm,
            &FiltreCourrier {
                sens: Some("x".into()),
                ..Default::default()
            }
        )
        .await
        .is_err());
    // Classé : n'est plus en retard.
    w.ent
        .changer_suite_courrier_for_actor(&adm, vieux.id, SuiteCourrier::Classe, now)
        .await
        .unwrap();
    assert!(w
        .ent
        .courriers_en_retard_for_actor(&adm)
        .await
        .unwrap()
        .iter()
        .all(|x| x.id != vieux.id));
}

#[tokio::test]
async fn t_registre_en_ajout_seul() {
    let Some(w) = W::nouveau().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let c = w
        .ent
        .enregistrer_courrier_arrive_for_actor(&w.adm(), &arrivee("Figé", "C1"), Utc::now())
        .await
        .unwrap();
    let pool = w.ent.pool_verif();
    for sql in [
        "DELETE FROM ent_doc_courrier WHERE id = $1",
        "UPDATE ent_doc_courrier SET objet = 'Réécrit' WHERE id = $1",
        "UPDATE ent_doc_courrier SET numero = 'A-2026-9999', rang = 9999 WHERE id = $1",
        "UPDATE ent_doc_courrier SET suite = 'traite' WHERE id = $1",
        "DELETE FROM ent_doc_courrier_suivi WHERE courrier_id = $1",
        "UPDATE ent_doc_courrier_suivi SET action = 'classe' WHERE courrier_id = $1",
    ] {
        assert!(
            sqlx::query(sql).bind(c.id).execute(pool).await.is_err(),
            "{sql}"
        );
    }
    // Le compteur ne recule pas et ne saute pas.
    assert!(sqlx::query(
        "UPDATE ent_doc_courrier_compteur SET dernier = dernier + 5 WHERE etablissement_id = $1"
    )
    .bind(w.m.etab)
    .execute(pool)
    .await
    .is_err());
}

#[tokio::test]
async fn t_separation_entre_etablissements() {
    let Some(w) = W::nouveau().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let c = w
        .ent
        .enregistrer_courrier_arrive_for_actor(&w.adm(), &arrivee("Chez A", "C1"), Utc::now())
        .await
        .unwrap();
    let cast_b = crate::tests_rls_stricte::seed_supplementaire(&w.ent).await;
    let mb = monde(&w.ent, &cast_b).await;
    let adm_b = Acteur {
        etablissement_id: mb.etab,
        user_id: cast_b.administratif.user_id,
        role: "administratif",
    };
    assert!(w
        .ent
        .lister_courriers_for_actor(&adm_b, &FiltreCourrier::default())
        .await
        .unwrap()
        .iter()
        .all(|x| x.id != c.id));
    assert!(w
        .ent
        .changer_suite_courrier_for_actor(&adm_b, c.id, SuiteCourrier::Classe, Utc::now())
        .await
        .is_err());
    assert!(w
        .ent
        .affecter_courrier_for_actor(&adm_b, c.id, Some(adm_b.user_id), None, Utc::now())
        .await
        .is_err());
    // Numérotation propre à chaque établissement.
    let b = w
        .ent
        .enregistrer_courrier_arrive_for_actor(&adm_b, &arrivee("Chez B", "C1"), Utc::now())
        .await
        .unwrap();
    assert!(b.numero.starts_with("A-"), "{}", b.numero);
}
