//! Socle 17 (annonces), lot AN3 : suivi de lecture, prise de connaissance, relances et familles non touchées,
//! contre la base locale (feature `labo`).

use super::*;
use crate::publications::ConfirmationPublication;
use crate::publications_an3::{ReglagesSuivi, RELANCES_MAX};
use crate::tests_evaluations::labo;
use domain_eleve::publication::{CreerPublication, CritereAudience, SensCritere, TypeCritere};
use ent_auth::Role;
use uuid::Uuid;

fn cmd(titre: &str, criteres: Vec<CritereAudience>) -> CreerPublication {
    CreerPublication {
        etablissement_id: Uuid::nil(),
        auteur_user_id: Uuid::nil(),
        nature: "annonce".into(),
        rubrique_code: None,
        titre: titre.into(),
        chapeau: None,
        corps: "Texte de la publication.".into(),
        public_vise: "responsables".into(),
        importance: "normale".into(),
        justification_importance: None,
        criteres,
    }
}

fn classe(id: Uuid) -> CritereAudience {
    CritereAudience {
        sens: SensCritere::Inclure,
        type_: TypeCritere::Classe,
        cible_id: Some(id),
    }
}

async fn classe_4b(ent: &PgEnt, etab: Uuid) -> Uuid {
    let (id,): (Uuid,) = sqlx::query_as(
        "SELECT c.id FROM ent_classe c
          WHERE c.etablissement_id = $1 AND lower(btrim(c.libelle)) = '4b'
            AND EXISTS (SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = c.etablissement_id AND a.classe_id = c.id)
          ORDER BY c.id LIMIT 1",
    )
    .bind(etab)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    id
}

async fn solder(ent: &PgEnt, etab: Uuid) {
    sqlx::query("UPDATE ent_notification_envoi SET statut = 'annule' WHERE etablissement_id = $1 AND statut = 'en_attente'")
        .bind(etab)
        .execute(ent.pool())
        .await
        .unwrap();
}

fn suivi_demande(prise: bool, echeance: Option<chrono::NaiveDate>, due: bool) -> ReglagesSuivi {
    ReglagesSuivi {
        prise_connaissance_requise: prise,
        prise_connaissance_echeance: echeance,
        information_due: due,
    }
}

/// Crée (avec réglage du suivi), puis publie une information à la classe.
async fn publier(
    ent: &PgEnt,
    etab: Uuid,
    user: Uuid,
    role: &str,
    c: Uuid,
    titre: &str,
    suivi: Option<ReglagesSuivi>,
) -> Uuid {
    let v = ent
        .pub_creer_for_actor(etab, user, role, cmd(titre, vec![classe(c)]))
        .await
        .unwrap();
    if let Some(s) = suivi {
        ent.pub_regler_suivi_for_actor(etab, user, role, v.id, s)
            .await
            .unwrap();
    }
    let ap = ent
        .pub_apercu_for_actor(etab, user, role, v.id)
        .await
        .unwrap();
    ent.pub_publier_for_actor(
        etab,
        user,
        role,
        v.id,
        ConfirmationPublication {
            empreinte: ap.empreinte,
            nb_destinataires: ap.nb_destinataires,
        },
    )
    .await
    .unwrap();
    v.id
}

#[tokio::test]
async fn prise_de_connaissance_par_version() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, rd) = (cast.direction.user_id, Role::Direction.as_str());
    let (lea, rp) = (cast.parent_lea.user_id, Role::Parent.as_str());
    let c4b = classe_4b(&ent, etab).await;
    let jour = domain_eleve::horloge::jour_paris();

    // Le réglage du suivi : une échéance sans prise de connaissance, ou passée, est refusée.
    let brouillon = ent
        .pub_creer_for_actor(etab, dir, rd, cmd("Règlement intérieur", vec![classe(c4b)]))
        .await
        .unwrap();
    assert!(ent
        .pub_regler_suivi_for_actor(
            etab,
            dir,
            rd,
            brouillon.id,
            suivi_demande(false, Some(jour + chrono::Duration::days(3)), false)
        )
        .await
        .is_err());
    assert!(ent
        .pub_regler_suivi_for_actor(
            etab,
            dir,
            rd,
            brouillon.id,
            suivi_demande(true, Some(jour - chrono::Duration::days(1)), false)
        )
        .await
        .is_err());
    let v = ent
        .pub_regler_suivi_for_actor(
            etab,
            dir,
            rd,
            brouillon.id,
            suivi_demande(true, Some(jour + chrono::Duration::days(7)), true),
        )
        .await
        .unwrap();
    assert!(v.prise_connaissance_requise && v.information_due);
    let ap = ent
        .pub_apercu_for_actor(etab, dir, rd, brouillon.id)
        .await
        .unwrap();
    let id = brouillon.id;
    ent.pub_publier_for_actor(
        etab,
        dir,
        rd,
        id,
        ConfirmationPublication {
            empreinte: ap.empreinte,
            nb_destinataires: ap.nb_destinataires,
        },
    )
    .await
    .unwrap();
    // Publiée : le réglage ne bouge plus.
    assert!(ent
        .pub_regler_suivi_for_actor(etab, dir, rd, id, suivi_demande(false, None, false))
        .await
        .is_err());

    // Le parent voit que la prise est demandée, pas encore faite ; un autre parent n'est pas destinataire.
    let f = ent.pub_fil_for_actor(etab, lea, rp).await.unwrap();
    let p = f.iter().find(|p| p.id == id).unwrap();
    assert!(p.prise_requise && !p.prise_faite && p.prise_echeance.is_some());
    assert!(
        ent.pub_prendre_connaissance_for_actor(etab, cast.parent_tom.user_id, rp, id)
            .await
            .is_err(),
        "pas destinataire"
    );
    // Le geste est horodaté ; il est idempotent (la première date est gardée).
    let premiere = ent
        .pub_prendre_connaissance_for_actor(etab, lea, rp, id)
        .await
        .unwrap();
    let seconde = ent
        .pub_prendre_connaissance_for_actor(etab, lea, rp, id)
        .await
        .unwrap();
    assert_eq!(premiere.pris_le, seconde.pris_le);
    assert!(
        ent.pub_fil_for_actor(etab, lea, rp)
            .await
            .unwrap()
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .prise_faite
    );
    // Prendre connaissance vaut lecture.
    assert!(
        ent.pub_fil_for_actor(etab, lea, rp)
            .await
            .unwrap()
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .lue
    );
    // Aucune heure de lecture n'est stockée : un jour.
    let (type_,): (String,) = sqlx::query_as(
        "SELECT data_type FROM information_schema.columns WHERE table_name = 'ent_pub_lecture' AND column_name = 'lu_le'",
    )
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(type_, "date");

    // Une correction de forme (coquille) ne défait pas la prise de connaissance.
    let forme = crate::publications_an2a::CorrectionPublication {
        titre: "Règlement intérieur".into(),
        chapeau: None,
        corps: "Texte de la publication, sans coquille.".into(),
        type_correction: "forme".into(),
        motif: "Coquille".into(),
    };
    ent.pub_corriger_for_actor(etab, dir, rd, id, forme)
        .await
        .unwrap();
    assert!(
        ent.pub_fil_for_actor(etab, lea, rp)
            .await
            .unwrap()
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .prise_faite
    );
    // Une correction de fond rend la prise caduque : la personne la refait pour la nouvelle version.
    let corr = crate::publications_an2a::CorrectionPublication {
        titre: "Règlement intérieur".into(),
        chapeau: None,
        corps: "Nouveau texte, autre fond.".into(),
        type_correction: "fond".into(),
        motif: "Article modifié".into(),
    };
    // Une validée ne se corrige pas seule, mais celle-ci n'a pas besoin de validation (une classe) : jamais soumise.
    ent.pub_corriger_for_actor(etab, dir, rd, id, corr)
        .await
        .unwrap();
    assert!(
        !ent.pub_fil_for_actor(etab, lea, rp)
            .await
            .unwrap()
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .prise_faite
    );
    ent.pub_prendre_connaissance_for_actor(etab, lea, rp, id)
        .await
        .unwrap();
    assert!(
        ent.pub_fil_for_actor(etab, lea, rp)
            .await
            .unwrap()
            .iter()
            .find(|p| p.id == id)
            .unwrap()
            .prise_faite
    );

    // Une information sans prise de connaissance demandée refuse le geste.
    let simple = publier(&ent, etab, dir, rd, c4b, "Sortie piscine", None).await;
    let r = ent
        .pub_prendre_connaissance_for_actor(etab, lea, rp, simple)
        .await;
    assert!(matches!(r, Err(EntDbError::ConflitDossier(_))), "{r:?}");
    solder(&ent, etab).await;
}

#[tokio::test]
async fn suivi_par_eleve_et_relances() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, rd) = (cast.direction.user_id, Role::Direction.as_str());
    let (lea, rp) = (cast.parent_lea.user_id, Role::Parent.as_str());
    let c4b = classe_4b(&ent, etab).await;
    let id = publier(&ent, etab, dir, rd, c4b, "Photos de classe", None).await;

    // Personne n'a lu : tous les élèves sont non touchés, et rien ne permet de nommer un parent.
    let s = ent.pub_suivi_for_actor(etab, dir, rd, id).await.unwrap();
    assert_eq!(s.mode, "familles");
    assert!(
        s.nb_eleves >= 2 && s.touches == 0 && s.non_touches == s.nb_eleves,
        "{s:?}"
    );
    assert_eq!(s.non_touches_liste.len() as i64, s.non_touches);
    assert!(s.classes.iter().any(|c| c.classe.to_lowercase() == "4b"));
    assert!(s.relance_possible, "{:?}", s.relance_refus);
    // Un parent ne voit pas le suivi ; il ne relance pas non plus.
    assert!(ent.pub_suivi_for_actor(etab, lea, rp, id).await.is_err());
    assert!(ent
        .pub_relance_apercu_for_actor(etab, lea, rp, id)
        .await
        .is_err());

    // Un parent lit : l'élève devient « touché », « pleinement » (un seul responsable joignable).
    ent.pub_marquer_lue_for_actor(etab, lea, rp, id)
        .await
        .unwrap();
    let s2 = ent.pub_suivi_for_actor(etab, dir, rd, id).await.unwrap();
    assert!(
        s2.touches >= 1 && s2.touches + s2.non_touches == s2.nb_eleves,
        "{s2:?}"
    );
    assert!(s2.pleinement <= s2.touches);
    assert!(
        s2.non_touches_liste
            .iter()
            .all(|e| e.eleve_id != cast.eleve_lea_id),
        "l'élève touché n'est plus listé"
    );
    assert_eq!(s2.nb_comptes_lus, 1);

    // Aperçu de relance : les seuls non-lecteurs ; le parent qui a lu n'est pas relancé.
    let ap = ent
        .pub_relance_apercu_for_actor(etab, dir, rd, id)
        .await
        .unwrap();
    assert_eq!((ap.numero, ap.relances_max), (1, RELANCES_MAX));
    assert_eq!(ap.nb_destinataires as i64, s2.nb_comptes - 1);
    // Empreinte fausse refusée ; nombre faux refusé.
    let faux = ConfirmationPublication {
        empreinte: "0".repeat(64),
        nb_destinataires: ap.nb_destinataires,
    };
    assert!(matches!(
        ent.pub_relancer_for_actor(etab, dir, rd, id, faux).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let conf = ConfirmationPublication {
        empreinte: ap.empreinte.clone(),
        nb_destinataires: ap.nb_destinataires,
    };
    let fait = ent
        .pub_relancer_for_actor(etab, dir, rd, id, conf.clone())
        .await
        .unwrap();
    assert_eq!((fait.numero, fait.relances_restantes), (1, 1));
    let (avis_lea,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_notification_envoi WHERE source_id = $1 AND destinataire_user_id = $2 AND cle_dedup LIKE 'pubrelance:%'",
    )
    .bind(id)
    .bind(lea)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(avis_lea, 0, "le parent qui a lu n'est pas relancé");
    let (avis,): (i64,) = sqlx::query_as(
        "SELECT count(DISTINCT destinataire_user_id) FROM ent_notification_envoi WHERE source_id = $1 AND cle_dedup LIKE 'pubrelance:%'",
    )
    .bind(id)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    assert_eq!(avis as usize, fait.nb_destinataires);
    // La même confirmation ne rejoue pas, et une seconde relance le même jour est refusée.
    assert!(ent
        .pub_relancer_for_actor(etab, dir, rd, id, conf)
        .await
        .is_err());
    let r = ent.pub_relance_apercu_for_actor(etab, dir, rd, id).await;
    assert!(
        matches!(r, Err(EntDbError::ConflitDossier(m)) if m.contains("aujourd'hui")),
        "{r:?}"
    );
    let s3 = ent.pub_suivi_for_actor(etab, dir, rd, id).await.unwrap();
    assert!(!s3.relance_possible && s3.nb_relances == 1);

    // Lendemain simulé : deuxième relance ; ensuite plus aucune, et un autre canal est proposé.
    sqlx::query("UPDATE ent_pub_publication SET derniere_relance_le = now() - interval '2 days' WHERE id = $1")
        .bind(id)
        .execute(ent.pool())
        .await
        .unwrap();
    let ap2 = ent
        .pub_relance_apercu_for_actor(etab, dir, rd, id)
        .await
        .unwrap();
    assert_eq!(ap2.numero, 2);
    let f2 = ent
        .pub_relancer_for_actor(
            etab,
            dir,
            rd,
            id,
            ConfirmationPublication {
                empreinte: ap2.empreinte,
                nb_destinataires: ap2.nb_destinataires,
            },
        )
        .await
        .unwrap();
    assert_eq!(f2.relances_restantes, 0);
    sqlx::query("UPDATE ent_pub_publication SET derniere_relance_le = now() - interval '2 days' WHERE id = $1")
        .bind(id)
        .execute(ent.pool())
        .await
        .unwrap();
    let r = ent.pub_relance_apercu_for_actor(etab, dir, rd, id).await;
    assert!(
        matches!(r, Err(EntDbError::ConflitDossier(m)) if m.contains("papier")),
        "{r:?}"
    );
    let s4 = ent.pub_suivi_for_actor(etab, dir, rd, id).await.unwrap();
    assert!(s4.canal_alternatif_propose && !s4.relance_possible);
    // Le compteur ne dépasse jamais deux (contrainte en base).
    let r = sqlx::query("UPDATE ent_pub_publication SET nb_relances = 3 WHERE id = $1")
        .bind(id)
        .execute(ent.pool())
        .await;
    assert!(r.is_err());

    // Une publication retirée ne se relance plus, mais son suivi reste lisible.
    let autre = publier(&ent, etab, dir, rd, c4b, "Menu de la fête", None).await;
    ent.pub_retirer_for_actor(etab, dir, rd, autre, "Erreur d'audience")
        .await
        .unwrap();
    assert!(ent
        .pub_relance_apercu_for_actor(etab, dir, rd, autre)
        .await
        .is_err());
    assert_eq!(
        ent.pub_suivi_for_actor(etab, dir, rd, autre)
            .await
            .unwrap()
            .statut,
        "retiree"
    );
    // Un brouillon n'a pas de suivi.
    let b = ent
        .pub_creer_for_actor(etab, dir, rd, cmd("Brouillon", vec![classe(c4b)]))
        .await
        .unwrap();
    assert!(ent.pub_suivi_for_actor(etab, dir, rd, b.id).await.is_err());
    solder(&ent, etab).await;
}

#[tokio::test]
async fn familles_non_touchees_de_facon_repetee() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, rd) = (cast.direction.user_id, Role::Direction.as_str());
    let (lea, rp) = (cast.parent_lea.user_id, Role::Parent.as_str());
    let c4b = classe_4b(&ent, etab).await;
    let mut ids = vec![];
    for t in ["Information due 1", "Information due 2"] {
        ids.push(
            publier(
                &ent,
                etab,
                dir,
                rd,
                c4b,
                t,
                Some(suivi_demande(false, None, true)),
            )
            .await,
        );
    }
    // Deux informations dues non lues : sous le seuil, personne n'est signalé.
    let l = ent
        .pub_familles_non_touchees_for_actor(etab, dir, rd)
        .await
        .unwrap();
    assert!(l.iter().all(|f| f.eleve_id != cast.eleve_lea_id), "{l:?}");
    // Une information non due ne compte pas, même non lue.
    publier(&ent, etab, dir, rd, c4b, "Simple information", None).await;
    let l = ent
        .pub_familles_non_touchees_for_actor(etab, dir, rd)
        .await
        .unwrap();
    assert!(l.iter().all(|f| f.eleve_id != cast.eleve_lea_id));
    // Troisième : l'élève dont aucun responsable n'a lu est signalé, avec le nombre et sa classe.
    ids.push(
        publier(
            &ent,
            etab,
            dir,
            rd,
            c4b,
            "Information due 3",
            Some(suivi_demande(false, None, true)),
        )
        .await,
    );
    let l = ent
        .pub_familles_non_touchees_for_actor(etab, dir, rd)
        .await
        .unwrap();
    let f = l
        .iter()
        .find(|f| f.eleve_id == cast.eleve_lea_id)
        .expect("famille signalée");
    assert!(f.nb_informations_non_lues >= 3);
    assert_eq!(
        f.classe.as_deref().map(str::to_lowercase).as_deref(),
        Some("4b")
    );
    // La famille lit tout : elle n'est plus signalée (la lecture d'un seul responsable suffit).
    for id in &ids {
        ent.pub_marquer_lue_for_actor(etab, lea, rp, *id)
            .await
            .unwrap();
    }
    let l = ent
        .pub_familles_non_touchees_for_actor(etab, dir, rd)
        .await
        .unwrap();
    assert!(l.iter().all(|f| f.eleve_id != cast.eleve_lea_id), "{l:?}");
    // Un parent n'a pas ce signal.
    assert!(ent
        .pub_familles_non_touchees_for_actor(etab, lea, rp)
        .await
        .is_err());
    solder(&ent, etab).await;
}

#[tokio::test]
async fn parent_interdit_de_communication_n_est_ni_compte_ni_relance() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, rd) = (cast.direction.user_id, Role::Direction.as_str());
    let (harry, lea) = (cast.eleve_lea_id, cast.parent_lea.user_id);
    let c4b = classe_4b(&ent, etab).await;
    let id = publier(
        &ent,
        etab,
        dir,
        rd,
        c4b,
        "Photos de classe (interdit)",
        None,
    )
    .await;
    let (pid,): (Uuid,) = sqlx::query_as(
        "SELECT personne_id FROM ent_eleve_lien_actif WHERE etablissement_id = $1 AND user_id = $2 AND eleve_id = $3 LIMIT 1",
    )
    .bind(etab)
    .bind(lea)
    .bind(harry)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    let interdiction = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction
            (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         VALUES ($1,$2,$3,$4, ARRAY['communication'], 'decision_justice', 'ne pas communiquer',
                 ent_aujourdhui_etab($2) - 1, $5)",
    )
    .bind(interdiction)
    .bind(etab)
    .bind(harry)
    .bind(pid)
    .bind(dir)
    .execute(ent.pool())
    .await
    .unwrap();
    // Le parent visé ne compte pas parmi les joignables : l'élève est non touché, signalé « sans responsable
    // joignable », et la relance ne lui envoie rien.
    let s = ent.pub_suivi_for_actor(etab, dir, rd, id).await.unwrap();
    let harry_ligne = s.non_touches_liste.iter().find(|e| e.eleve_id == harry);
    let resultat = async {
        assert!(
            harry_ligne.is_some_and(|e| !e.joignable),
            "{:?}",
            s.non_touches_liste
        );
        let ap = ent
            .pub_relance_apercu_for_actor(etab, dir, rd, id)
            .await
            .unwrap();
        ent.pub_relancer_for_actor(
            etab,
            dir,
            rd,
            id,
            ConfirmationPublication {
                empreinte: ap.empreinte,
                nb_destinataires: ap.nb_destinataires,
            },
        )
        .await
        .unwrap();
        let (n,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_notification_envoi
              WHERE source_id = $1 AND destinataire_user_id = $2 AND cle_dedup LIKE 'pubrelance:%'",
        )
        .bind(id)
        .bind(lea)
        .fetch_one(ent.pool())
        .await
        .unwrap();
        assert_eq!(
            n, 0,
            "jamais de relance à un parent visé par une interdiction de communication"
        );
    };
    resultat.await;
    sqlx::query("DELETE FROM ent_eleve_interdiction WHERE id = $1")
        .bind(interdiction)
        .execute(ent.pool())
        .await
        .ok();
    solder(&ent, etab).await;
}

/// Note de service (AN9) : adressée à un profil du personnel, sans second regard, prise de connaissance nominative pour
/// l'auteur et la direction seulement, preuve exportable. Ni une famille ni un autre profil ne la reçoivent.
#[tokio::test]
async fn note_de_service_aux_personnels() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, rd) = (cast.direction.user_id, Role::Direction.as_str());
    let (lea, rp) = (cast.parent_lea.user_id, Role::Parent.as_str());
    let c4b = classe_4b(&ent, etab).await;
    let vise = |t: TypeCritere| CritereAudience {
        sens: SensCritere::Inclure,
        type_: t,
        cible_id: None,
    };
    let note = |public: &str, criteres| CreerPublication {
        nature: "note_service".into(),
        public_vise: public.into(),
        ..cmd("Protocole d'évacuation", criteres)
    };

    // Formes refusées : note aux familles, profil pour des familles, classe pour des personnels.
    for (public, criteres) in [
        ("responsables", vec![classe(c4b)]),
        ("personnels", vec![classe(c4b)]),
    ] {
        assert!(ent
            .pub_creer_for_actor(etab, dir, rd, note(public, criteres))
            .await
            .is_err());
    }
    assert!(ent
        .pub_creer_for_actor(etab, dir, rd, cmd("x", vec![vise(TypeCritere::Enseignants)]))
        .await
        .is_err());

    let v = ent
        .pub_creer_for_actor(
            etab,
            dir,
            rd,
            note("personnels", vec![vise(TypeCritere::Etablissement)]),
        )
        .await
        .unwrap();
    ent.pub_regler_suivi_for_actor(etab, dir, rd, v.id, suivi_demande(true, None, false))
        .await
        .unwrap();
    let ap = ent
        .pub_apercu_for_actor(etab, dir, rd, v.id)
        .await
        .unwrap();
    assert!(ap.nb_destinataires > 0 && ap.nb_eleves == 0);
    // Tout le personnel, et pourtant aucun second regard exigé.
    ent.pub_publier_for_actor(
        etab,
        dir,
        rd,
        v.id,
        ConfirmationPublication {
            empreinte: ap.empreinte,
            nb_destinataires: ap.nb_destinataires,
        },
    )
    .await
    .unwrap();

    let (familles,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_pub_destinataire d JOIN ent_membership m
            ON m.user_id = d.user_id AND m.etablissement_id = d.etablissement_id
          WHERE d.etablissement_id = $1 AND d.publication_id = $2 AND m.role IN ('parent', 'eleve')",
    )
    .bind(etab)
    .bind(v.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(familles, 0);
    assert!(ent
        .pub_prendre_connaissance_for_actor(etab, lea, rp, v.id)
        .await
        .is_err());
    ent.pub_prendre_connaissance_for_actor(etab, dir, rd, v.id)
        .await
        .unwrap();

    let s = ent.pub_suivi_for_actor(etab, dir, rd, v.id).await.unwrap();
    assert_eq!(s.mode, "personnels");
    assert_eq!(s.nb_comptes_prise, 1);
    assert_eq!(s.sans_prise.len() as i64, s.nb_comptes - 1);
    let csv = ent
        .pub_preuve_csv_for_actor(etab, dir, rd, v.id)
        .await
        .unwrap();
    assert_eq!(
        csv.lines().count() as i64,
        s.nb_comptes + 4,
        "titre, date, version, en-tête puis une ligne par compte : {csv}"
    );
    assert!(s.preuve_disponible);
    // Un accès fermé ne fait plus partie des personnes attendues ; la preuve garde sa ligne.
    let (parti,): (Uuid,) = sqlx::query_as(
        "SELECT d.user_id FROM ent_pub_destinataire d JOIN ent_membership m
            ON m.user_id = d.user_id AND m.etablissement_id = d.etablissement_id
          WHERE d.etablissement_id = $1 AND d.publication_id = $2 AND m.role = 'prof' LIMIT 1",
    )
    .bind(etab)
    .bind(v.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let etat = |e: &'static str| {
        sqlx::query("UPDATE ent_membership SET etat = $3 WHERE etablissement_id = $1 AND user_id = $2")
            .bind(etab)
            .bind(parti)
            .bind(e)
            .execute(ent.pool_verif())
    };
    etat("ferme").await.unwrap();
    let apres = ent.pub_suivi_for_actor(etab, dir, rd, v.id).await.unwrap();
    let csv2 = ent
        .pub_preuve_csv_for_actor(etab, dir, rd, v.id)
        .await
        .unwrap();
    let suivante = ent
        .pub_creer_for_actor(
            etab,
            dir,
            rd,
            note("personnels", vec![vise(TypeCritere::Etablissement)]),
        )
        .await
        .unwrap();
    let ap2 = ent
        .pub_apercu_for_actor(etab, dir, rd, suivante.id)
        .await
        .unwrap();
    etat("ouvert").await.unwrap();
    assert_eq!(apres.nb_comptes, s.nb_comptes - 1);
    assert!(apres.sans_prise.iter().all(|x| x.user_id != parti));
    assert_eq!(csv2.lines().count(), csv.lines().count());
    assert!(csv2.contains(";fermé;"));
    assert_eq!(ap2.nb_destinataires, ap.nb_destinataires - 1);
    // Sans prise de connaissance demandée, aucun suivi nominatif des personnels, pas même pour l'auteur.
    ent.pub_publier_for_actor(
        etab,
        dir,
        rd,
        suivante.id,
        {
            let a = ent
                .pub_apercu_for_actor(etab, dir, rd, suivante.id)
                .await
                .unwrap();
            ConfirmationPublication {
                empreinte: a.empreinte,
                nb_destinataires: a.nb_destinataires,
            }
        },
    )
    .await
    .unwrap();
    let s2 = ent
        .pub_suivi_for_actor(etab, dir, rd, suivante.id)
        .await
        .unwrap();
    assert!(!s2.preuve_disponible && s2.sans_prise.is_empty());
    assert!(ent
        .pub_preuve_csv_for_actor(etab, dir, rd, suivante.id)
        .await
        .is_err());
    assert!(ent
        .pub_preuve_csv_for_actor(etab, lea, rp, v.id)
        .await
        .is_err());
}
