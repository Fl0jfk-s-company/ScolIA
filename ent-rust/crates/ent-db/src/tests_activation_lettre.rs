//! Socle 28, lots MS6 et MS7 (suite) : lettres d'activation, séance en classe, invitations fermées, notes du professeur (feature `labo`).

use super::*;
use crate::activation_lettre::empreinte_lettre;
use crate::documents_signature::empreinte_code;
use crate::tests_evaluations_v1::{evaluation, monde_v1, note};
use crate::tests_mise_en_service_ms2::{compte, etab_neuf, interdit};
use chrono::{Duration, Utc};
use domain_eleve::evaluation_moteur::Comptage;
use ent_types::activation_lettre::*;
use ent_types::doublon::lire_tableau;
use ent_types::mise_en_service::*;
use uuid::Uuid;

const URL: &str = "https://ent.exemple.invalid";

fn un(compte: Uuid) -> ImprimerLettres {
    ImprimerLettres {
        compte_id: Some(compte),
        ..Default::default()
    }
}

fn saisir(code: &str, seance: Option<&str>) -> SaisirLettre {
    SaisirLettre {
        code: code.into(),
        seance: seance.map(Into::into),
        etablissement_id: None,
    }
}

fn confirmer(code: &str, c: &str) -> ConfirmerLettre {
    ConfirmerLettre {
        code: code.into(),
        confirmation: c.into(),
        etablissement_id: None,
    }
}

/// Le code n'existe en clair que sur le papier : l'essai en pose un connu à la place.
async fn poser_code(ent: &PgEnt, etab: Uuid, compte: Uuid, code: &str) -> Uuid {
    sqlx::query_scalar(
        "UPDATE mes_lettre_activation SET code_empreinte = $3 WHERE etablissement_id = $1 AND compte_id = $2 AND annulee_le IS NULL RETURNING id",
    )
    .bind(etab)
    .bind(compte)
    .bind(empreinte_lettre(etab, &code_lettre_propre(code).unwrap()))
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

async fn poser_confirmation(ent: &PgEnt, lettre: Uuid, code: &str) {
    sqlx::query("UPDATE mes_lettre_activation SET confirmation_empreinte = $2, confirmation_expire_le = now() + interval '5 minutes' WHERE id = $1")
        .bind(lettre)
        .bind(empreinte_code(lettre, code))
        .execute(ent.pool_verif())
        .await
        .unwrap();
}

#[tokio::test]
async fn une_lettre_ne_suffit_jamais_seule() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, sec) = etab_neuf(&ent, &cast).await;
    let parent = compte(&ent, etab, "parent", "Famille Lettre", None).await;
    let prof = compte(&ent, etab, "prof", "Prof Lettre", None).await;
    let chef = compte(&ent, etab, "direction", "Chef Lettre", None).await;

    // Droits et exclusions : ni la direction, ni un compte d'ailleurs ; le professeur n'imprime rien.
    assert!(interdit(
        &ent.lettres_vue(etab, cast.prof.user_id, "prof").await
    ));
    assert!(interdit(
        &ent.lettres_imprimer(etab, cast.prof.user_id, "prof", &un(parent), URL)
            .await
    ));
    assert!(ent
        .lettres_imprimer(etab, dir, "direction", &un(chef), URL)
        .await
        .is_err());
    assert!(ent
        .lettres_imprimer(cast.etablissement_id, dir, "direction", &un(parent), URL)
        .await
        .is_err());
    assert!(ent
        .lettres_imprimer(etab, dir, "direction", &un(parent), "")
        .await
        .is_err());
    assert_eq!(
        ent.lettres_vue(etab, dir, "direction")
            .await
            .unwrap()
            .personnels,
        Some(1)
    );
    let tous = ImprimerLettres {
        public: "personnels".into(),
        ..Default::default()
    };
    let (pdf, n) = ent
        .lettres_imprimer(etab, dir, "direction", &tous, URL)
        .await
        .unwrap();
    assert!(pdf.starts_with(b"%PDF") && n == 1);
    assert!(ent
        .lettres_imprimer(etab, dir, "direction", &ImprimerLettres::default(), URL)
        .await
        .is_err());

    let (_, n) = ent
        .lettres_imprimer(etab, sec, "administratif", &un(parent), URL)
        .await
        .unwrap();
    assert_eq!(n, 1);
    let ancien = "ABCD-ABCD-2222";
    poser_code(&ent, etab, parent, ancien).await;

    // Une nouvelle lettre annule la précédente.
    ent.lettres_imprimer(etab, sec, "administratif", &un(parent), URL)
        .await
        .unwrap();
    assert!(ent
        .lettre_saisir(etab, &saisir(ancien, None))
        .await
        .is_err());
    let code = "ABCD-EFGH-2345";
    let lettre = poser_code(&ent, etab, parent, code).await;
    assert!(ent
        .lettre_saisir(etab, &saisir("ZZZZ-ZZZZ-ZZZZ", None))
        .await
        .is_err());
    assert!(
        ent.lettre_saisir(cast.etablissement_id, &saisir(code, None))
            .await
            .is_err(),
        "autre établissement"
    );

    // Le code seul n'ouvre rien : ni jeton, ni sans second code.
    match ent.lettre_saisir(etab, &saisir(code, None)).await {
        Ok(s) => assert!(s.jeton.is_none() && s.envoye_a.is_some_and(|a| a.contains("***"))),
        Err(e) => assert!(matches!(e, EntDbError::EnvoiImpossible), "{e}"),
    }
    poser_confirmation(&ent, lettre, "123456").await;
    assert!(ent
        .lettre_confirmer(etab, &confirmer(code, "654321"))
        .await
        .is_err());
    let s = ent
        .lettre_confirmer(etab, &confirmer("abcd efgh 2345", "123 456"))
        .await
        .unwrap();
    let jeton = s.jeton.expect("jeton");
    assert!(
        ent.lettre_confirmer(etab, &confirmer(code, "123456"))
            .await
            .is_err(),
        "le second code sert une fois"
    );
    ent.reinitialiser_mot_de_passe_par_token(&jeton, "une phrase facile à retenir")
        .await
        .unwrap();
    assert!(
        ent.lettre_saisir(etab, &saisir(code, None)).await.is_err(),
        "compte activé : la lettre ne sert plus"
    );

    // Cinq essais ratés, puis plus rien, même avec le bon code. Trois envois au plus.
    ent.lettres_imprimer(etab, dir, "direction", &un(prof), URL)
        .await
        .unwrap();
    let code = "ABCD-JKLM-4567";
    let lettre = poser_code(&ent, etab, prof, code).await;
    poser_confirmation(&ent, lettre, "123456").await;
    for _ in 0..5 {
        assert!(ent
            .lettre_confirmer(etab, &confirmer(code, "000000"))
            .await
            .is_err());
    }
    assert!(ent
        .lettre_confirmer(etab, &confirmer(code, "123456"))
        .await
        .is_err());
    sqlx::query("UPDATE mes_lettre_activation SET essais = 0, envois = 3 WHERE id = $1")
        .bind(lettre)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(ent.lettre_saisir(etab, &saisir(code, None)).await.is_err());

    // Aucun code en clair en base.
    let clair: i64 = sqlx::query_scalar("SELECT count(*) FROM mes_lettre_activation l WHERE l.etablissement_id = $1 AND l::text LIKE '%ABCD%'")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(clair, 0);
}

#[tokio::test]
async fn seance_en_classe_du_professeur_principal() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let classes = ent
        .seances_activation(etab, dir, "direction")
        .await
        .unwrap();
    let (classe, autre_classe) = (classes[0].classe_id, classes[1].classe_id);
    let annee: Uuid = sqlx::query_scalar("SELECT annee_id FROM ent_classe WHERE id = $1")
        .bind(classe)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    // Un professeur principal de cette seule classe, et deux élèves à activer dont un d'une autre classe.
    let pp = compte(&ent, etab, "prof", "Prof Principal", None).await;
    sqlx::query(
        "INSERT INTO ent_service_enseignement (id, etablissement_id, annee_id, prof_user_id, matiere_libelle, classe_id, professeur_principal)
         VALUES ($1,$2,$3,$4,'Vie de classe',$5,true)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(annee)
    .bind(pp)
    .bind(classe)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let mut eleves = Vec::new();
    for c in [classe, autre_classe] {
        let u = compte(&ent, etab, "eleve", "Élève Séance", None).await;
        let e = crate::tests_evaluations_v1::creer_eleve(&ent, etab, "Séance").await;
        crate::tests_evaluations_v1::affecter(
            &ent,
            etab,
            annee,
            e,
            c,
            ent.jour_etablissement(etab).await.unwrap(),
        )
        .await;
        sqlx::query("INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1, $2, $3)")
            .bind(etab)
            .bind(e)
            .bind(u)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        eleves.push(u);
    }

    let v = ent.seances_activation(etab, pp, "prof").await.unwrap();
    assert_eq!(v.len(), 1);
    assert!(v[0].classe_id == classe && v[0].a_activer >= 1 && v[0].seance.is_none());
    assert!(interdit(
        &ent.seance_activation_ouvrir(etab, pp, "prof", autre_classe)
            .await
    ));
    assert!(interdit(
        &ent.seances_activation(etab, cast.cpe.user_id, "cpe").await
    ));
    let s = ent
        .seance_activation_ouvrir(etab, pp, "prof", classe)
        .await
        .unwrap();
    assert!(
        code_six_chiffres(&s.code).is_some() && s.expire_le <= Utc::now() + Duration::minutes(21)
    );

    let de_la_classe = ImprimerLettres {
        public: "eleves".into(),
        classe_id: Some(classe),
        compte_id: None,
    };
    assert!(
        ent.lettres_imprimer(etab, dir, "direction", &de_la_classe, URL)
            .await
            .unwrap()
            .1
            >= 1
    );
    ent.lettres_imprimer(etab, dir, "direction", &un(eleves[1]), URL)
        .await
        .unwrap();
    poser_code(&ent, etab, eleves[0], "AAAA-BBBB-2222").await;
    poser_code(&ent, etab, eleves[1], "CCCC-DDDD-3333").await;
    let faux = if s.code == "111111" {
        "222222"
    } else {
        "111111"
    };
    assert!(ent
        .lettre_saisir(etab, &saisir("AAAA-BBBB-2222", Some(faux)))
        .await
        .is_err());
    assert!(
        ent.lettre_saisir(etab, &saisir("CCCC-DDDD-3333", Some(&s.code)))
            .await
            .is_err(),
        "élève d'une autre classe"
    );
    let r = ent
        .lettre_saisir(etab, &saisir("AAAA-BBBB-2222", Some(&s.code)))
        .await
        .unwrap();
    ent.reinitialiser_mot_de_passe_par_token(&r.jeton.unwrap(), "une phrase facile à retenir")
        .await
        .unwrap();
    let v = ent.seances_activation(etab, pp, "prof").await.unwrap();
    assert_eq!(v[0].seance.as_ref().map(|x| x.actives), Some(1));

    // Fermée, elle ne sert plus.
    assert!(interdit(
        &ent.seance_activation_fermer(etab, cast.cpe.user_id, "cpe", s.id)
            .await
    ));
    ent.seance_activation_fermer(etab, pp, "prof", s.id)
        .await
        .unwrap();
    assert!(ent.seances_activation(etab, pp, "prof").await.unwrap()[0]
        .seance
        .is_none());
}

#[tokio::test]
async fn une_invitation_sans_suite_se_ferme_et_se_rouvre() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, _) = etab_neuf(&ent, &cast).await;
    let vieux = compte(&ent, etab, "parent", "Famille Partie", Some(61)).await;
    let recent = compte(&ent, etab, "parent", "Famille Récente", Some(20)).await;
    let jamais = compte(&ent, etab, "parent", "Famille Jamais Invitée", None).await;
    let regler = |j: i16| {
        let ent = &ent;
        async move {
            ent.mise_en_service_regler(
                etab,
                dir,
                "direction",
                &ReglageMiseEnService {
                    invitations_jours: j,
                    ..Default::default()
                },
            )
            .await
        }
    };
    assert!(regler(3).await.is_err());
    regler(0).await.unwrap();
    assert_eq!(
        ent.activation_fermer(etab, Utc::now()).await.unwrap(),
        0,
        "jamais"
    );
    regler(60).await.unwrap();

    // Les liens périmés sont effacés chaque jour : la date d'invitation, elle, reste.
    sqlx::query("DELETE FROM ent_password_reset WHERE user_id = ANY($1)")
        .bind(vec![vieux, recent])
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let s = ent.activation_suivi(etab, dir, "direction").await.unwrap();
    assert_eq!(
        (
            s.populations.iter().map(|p| p.invites).sum::<i64>(),
            s.fermes,
            s.invitations_jours
        ),
        (2, 0, 60)
    );
    assert_eq!(ent.activation_fermer(etab, Utc::now()).await.unwrap(), 1);
    assert_eq!(
        ent.activation_fermer(etab, Utc::now()).await.unwrap(),
        0,
        "une seule fois"
    );
    assert_eq!(
        ent.activation_suivi(etab, dir, "direction")
            .await
            .unwrap()
            .fermes,
        1
    );
    assert!(ent.activation_est_fermee(vieux).await.unwrap());
    assert!(
        !ent.activation_est_fermee(recent).await.unwrap()
            && !ent.activation_est_fermee(jamais).await.unwrap()
    );
    let adresse = format!("{}@exemple.invalid", vieux.simple());
    assert!(
        !ent.demander_reinitialisation_mot_de_passe(&adresse, URL)
            .await
            .unwrap(),
        "rien ne part"
    );
    // Une lettre remise à la famille rouvre le compte d'elle-même.
    ent.lettres_imprimer(etab, dir, "direction", &un(vieux), URL)
        .await
        .unwrap();
    assert!(!ent.activation_est_fermee(vieux).await.unwrap());
    let restes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_membership WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(vieux)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(restes, 1, "le compte reste au dossier");
}

#[tokio::test]
async fn le_professeur_compare_ses_notes_et_rien_n_est_garde() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let w = monde_v1(&ent, &cast).await;
    let ev = evaluation(
        &ent,
        &w,
        w.cours_maths,
        crate::tests_evaluations_v1::d(2031, 10, 1),
        "Contrôle",
        20.0,
        1.0,
        Comptage::Normal,
        true,
    )
    .await;
    for (e, v) in [(w.eleves_a[0], 12_500), (w.eleves_a[1], 9_000)] {
        ent.eva_v1_ecrire_resultat_for_actor(w.etab, w.prof, "prof", &note(ev, e, v))
            .await
            .unwrap();
    }
    let depots = || async {
        ent.doublon(w.etab, w.direction, "direction")
            .await
            .unwrap()
            .depots
            .len()
    };
    let avant = depots().await;
    let l = lire_tableau(
        "moyennes",
        "Élève;Moyenne\nAbbott Test;12,50\nBones Test;11\n",
    )
    .unwrap();
    let r = ent
        .doublon_mes_notes(w.etab, w.prof, "prof", w.cours_maths, w.t1, &l)
        .await
        .unwrap();
    assert_eq!(
        (r.elements, r.concordants, r.ecarts.len()),
        (2, 1, 1),
        "{:?}",
        r.ecarts
    );
    assert!(r.ecarts[0].eleve.contains("Bones") || r.ecarts[0].eleve.contains("BONES"));
    assert_eq!(r.ecarts[0].valeur_officiel.as_deref(), Some("11,00"));
    assert_eq!(depots().await, avant);
    // Le cours d'un autre, une période d'ailleurs : refusés.
    assert!(interdit(
        &ent.doublon_mes_notes(w.etab, w.prof, "prof", w.cours_fr, w.t1, &l)
            .await
    ));
    assert!(interdit(
        &ent.doublon_mes_notes(w.etab, w.direction, "direction", w.cours_maths, w.t1, &l)
            .await
    ));
    assert!(ent
        .doublon_mes_notes(w.etab, w.prof, "prof", w.cours_maths, Uuid::new_v4(), &l)
        .await
        .is_err());
}

#[tokio::test]
async fn dossier_imprimable_et_modules_a_preparer() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, _) = etab_neuf(&ent, &cast).await;
    let pdf = ent
        .mise_en_service_dossier_pdf(etab, dir, "direction")
        .await
        .unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    assert!(interdit(
        &ent.mise_en_service_dossier_pdf(etab, cast.prof.user_id, "prof")
            .await
    ));
    let l = ent.modules_lister(etab, dir, "direction").await.unwrap();
    let m = |c: &str| l.iter().find(|m| m.code == c).unwrap().a_preparer.clone();
    assert_eq!(m("evaluations").len(), 3, "ni année, ni classes, ni élèves");
    assert!(m("salles").is_empty(), "un professeur suffit");
}
