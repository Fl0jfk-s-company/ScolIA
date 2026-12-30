//! Socle 38 examens, lot EX2 : sessions, épreuves, publics, candidats, éprouvés contre PostgreSQL (feature `labo`).

use super::tests_sante_s3::{interdit, labo, refus};
use crate::examens_ex2::{
    CiblePublic, DuplicationSession, ModifEpreuve, Motif, NouvelleEpreuve, NouvelleSession, Version,
};
use crate::service::EntDbError;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use uuid::Uuid;

fn introuvable<T>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    )
}

fn conflit<T: std::fmt::Debug>(r: Result<T, EntDbError>) -> bool {
    matches!(
        r,
        Err(EntDbError::Refus(crate::service::RefusMetier::Conflit, _))
    )
}

fn session(titre: &str, du: NaiveDate, au: NaiveDate) -> NouvelleSession {
    NouvelleSession {
        annee_id: None,
        nature: "interne".into(),
        gabarit_code: Some("brevet_blanc".into()),
        titre: titre.into(),
        du,
        au,
        responsable_user_id: None,
        regle_notes: None,
    }
}

fn epreuve(libelle: &str, debut: DateTime<Utc>) -> NouvelleEpreuve {
    NouvelleEpreuve {
        matiere_id: None,
        libelle: libelle.into(),
        nature: "ecrit".into(),
        debut,
        duree_minutes: 120,
        materiel: None,
        anonymat: None,
    }
}

fn cible_eleve(e: Uuid) -> CiblePublic {
    CiblePublic {
        niveau_id: None,
        classe_id: None,
        groupe_id: None,
        eleve_id: Some(e),
    }
}

fn motif(m: &str) -> Motif {
    Motif { motif: m.into() }
}

#[tokio::test]
async fn ex2_session_epreuve_public_candidats() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, adm, cpe, prof, par) = (
        cast.direction.user_id,
        cast.administratif.user_id,
        cast.cpe.user_id,
        cast.prof.user_id,
        cast.parent_lea.user_id,
    );
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let pool = ent.pool_verif();
    let jour: NaiveDate = sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(etab)
        .fetch_one(pool)
        .await
        .unwrap();
    let midi = |d: NaiveDate| {
        DateTime::<Utc>::from_naive_utc_and_offset(d.and_hms_opt(11, 0, 0).unwrap(), Utc)
    };
    let (debut_an, fin_an): (NaiveDate, NaiveDate) = sqlx::query_as("SELECT date_debut, date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante").bind(etab).fetch_one(pool).await.unwrap();
    let t = format!("BB-{}", &Uuid::new_v4().simple().to_string()[..8]);
    let (du, au) = (jour.max(debut_an), (jour + Duration::days(5)).min(fin_an));

    // Droits : direction et secrétariat organisent ; les autres rôles n'ont rien.
    for (u, r) in [(cpe, "cpe"), (prof, "prof"), (par, "parent")] {
        assert!(
            interdit(
                ent.examens_session_creer_for_actor(etab, u, r, session(&t, du, au))
                    .await
            ),
            "{r}"
        );
        assert!(
            interdit(ent.examens_sessions_for_actor(etab, u, r, None).await),
            "{r}"
        );
    }
    // Session : validations, doublon.
    if du < au {
        assert!(
            refus(
                ent.examens_session_creer_for_actor(
                    etab,
                    adm,
                    "administratif",
                    session(&t, au, du)
                )
                .await
            ),
            "fin avant début"
        );
    }
    let mut mauvaise = session(&t, du, au);
    mauvaise.nature = "inconnue".into();
    assert!(refus(
        ent.examens_session_creer_for_actor(etab, adm, "administratif", mauvaise)
            .await
    ));
    assert!(
        refus(
            ent.examens_session_creer_for_actor(
                etab,
                adm,
                "administratif",
                session(&t, debut_an - Duration::days(400), au)
            )
            .await
        ),
        "hors année"
    );
    let resp = |u: Uuid, suffixe: &str| {
        let mut s = session(&format!("{t}-{suffixe}"), du, au);
        s.responsable_user_id = Some(u);
        s
    };
    assert!(
        refus(
            ent.examens_session_creer_for_actor(etab, adm, "administratif", resp(par, "P"))
                .await
        ),
        "un parent n'est pas responsable"
    );
    ent.examens_session_creer_for_actor(etab, adm, "administratif", resp(prof, "R"))
        .await
        .unwrap();
    let sid = ent
        .examens_session_creer_for_actor(etab, adm, "administratif", session(&t, du, au))
        .await
        .unwrap();
    assert!(
        conflit(
            ent.examens_session_creer_for_actor(
                etab,
                dir,
                "direction",
                session(&t.to_lowercase(), du, au)
            )
            .await
        ),
        "doublon de titre"
    );
    let d0 = ent
        .examens_session_for_actor(etab, dir, "direction", sid)
        .await
        .unwrap();
    assert_eq!(
        (
            d0.session.etat.as_str(),
            d0.session.regle_notes.as_str(),
            d0.epreuves.len()
        ),
        ("brouillon", "evaluation_commune_comptee", 0)
    );

    // Une session sans épreuve ne se planifie pas.
    assert!(conflit(
        ent.examens_session_planifier_for_actor(
            etab,
            dir,
            "direction",
            sid,
            Version {
                version: d0.session.version
            }
        )
        .await
    ));

    // Épreuve : période, durée, anonymat par défaut de l'établissement.
    assert!(
        refus(
            ent.examens_epreuve_ajouter_for_actor(
                etab,
                adm,
                "administratif",
                sid,
                epreuve("Maths", midi(au + Duration::days(30)))
            )
            .await
        ),
        "hors période"
    );
    let mut courte = epreuve("Maths", midi(du));
    courte.duree_minutes = 1;
    assert!(refus(
        ent.examens_epreuve_ajouter_for_actor(etab, adm, "administratif", sid, courte)
            .await
    ));
    let mut matiere_inconnue = epreuve("Maths", midi(du));
    matiere_inconnue.matiere_id = Some(Uuid::new_v4());
    assert!(introuvable(
        ent.examens_epreuve_ajouter_for_actor(etab, adm, "administratif", sid, matiere_inconnue)
            .await
    ));
    let ep = ent
        .examens_epreuve_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            sid,
            epreuve("Français", midi(du)),
        )
        .await
        .unwrap();
    let d1 = ent
        .examens_session_for_actor(etab, dir, "direction", sid)
        .await
        .unwrap();
    assert!(!d1.epreuves[0].anonymat && d1.epreuves[0].candidats == 0 && d1.session.epreuves == 1);

    // Public : une seule cible par ligne ; élève direct → un candidat ; doublon refusé ; élève inconnu introuvable.
    assert!(refus(
        ent.examens_public_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            CiblePublic {
                niveau_id: None,
                classe_id: None,
                groupe_id: None,
                eleve_id: None
            }
        )
        .await
    ));
    assert!(refus(
        ent.examens_public_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            CiblePublic {
                niveau_id: None,
                classe_id: Some(Uuid::new_v4()),
                groupe_id: None,
                eleve_id: Some(lea)
            }
        )
        .await
    ));
    assert!(introuvable(
        ent.examens_public_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            cible_eleve(Uuid::new_v4())
        )
        .await
    ));
    assert!(introuvable(
        ent.examens_public_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            CiblePublic {
                niveau_id: None,
                classe_id: Some(Uuid::new_v4()),
                groupe_id: None,
                eleve_id: None
            }
        )
        .await
    ));
    assert_eq!(
        ent.examens_public_ajouter_for_actor(etab, adm, "administratif", ep, cible_eleve(lea))
            .await
            .unwrap(),
        1
    );
    assert!(conflit(
        ent.examens_public_ajouter_for_actor(etab, adm, "administratif", ep, cible_eleve(lea))
            .await
    ));

    // Classe de Léa : tous ses camarades actifs deviennent candidats (calcul à la date de l'épreuve).
    let classe: Option<Uuid> = sqlx::query_scalar("SELECT classe_id FROM ent_affectation WHERE etablissement_id = $1 AND eleve_id = $2 AND classe_id IS NOT NULL
                                                    AND date_debut <= $3 AND (date_fin IS NULL OR date_fin >= $3) LIMIT 1").bind(etab).bind(lea).bind(jour).fetch_optional(pool).await.unwrap();
    if let Some(classe) = classe {
        let attendu: i64 = sqlx::query_scalar("SELECT count(DISTINCT a.eleve_id) FROM ent_affectation a JOIN ent_eleve e ON e.id = a.eleve_id AND e.etablissement_id = a.etablissement_id
             WHERE a.etablissement_id = $1 AND a.classe_id = $2 AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3) AND e.status = 'actif' AND e.fusionne_dans IS NULL
               AND (e.date_sortie IS NULL OR e.date_sortie > $3)").bind(etab).bind(classe).bind(jour).fetch_one(pool).await.unwrap();
        let n = ent
            .examens_public_ajouter_for_actor(
                etab,
                adm,
                "administratif",
                ep,
                CiblePublic {
                    niveau_id: None,
                    classe_id: Some(classe),
                    groupe_id: None,
                    eleve_id: None,
                },
            )
            .await
            .unwrap();
        assert_eq!(
            n, attendu,
            "Léa (déjà candidate) n'est pas comptée deux fois"
        );
        let pubs = ent
            .examens_public_for_actor(etab, dir, "direction", ep)
            .await
            .unwrap();
        assert_eq!(pubs.len(), 2);
        // Retirer la classe : Léa reste (cible directe), les autres sont retirés, jamais supprimés.
        let p_classe = pubs
            .iter()
            .find(|p| p.classe_id == Some(classe))
            .unwrap()
            .id;
        assert_eq!(
            ent.examens_public_retirer_for_actor(etab, adm, "administratif", ep, p_classe)
                .await
                .unwrap(),
            1
        );
        let retires: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_exa_candidat WHERE etablissement_id = $1 AND epreuve_id = $2 AND retire_le IS NOT NULL").bind(etab).bind(ep).fetch_one(pool).await.unwrap();
        assert_eq!(retires, attendu - 1);
        assert!(introuvable(
            ent.examens_public_retirer_for_actor(etab, adm, "administratif", ep, p_classe)
                .await
        ));
    }
    assert!(
        sqlx::query("DELETE FROM ent_exa_candidat WHERE epreuve_id = $1")
            .bind(ep)
            .execute(pool)
            .await
            .is_err(),
        "un candidat ne se supprime pas"
    );

    // Candidats : liste, exemption (direction seule, motif, une fois).
    let c = ent
        .examens_candidats_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    assert_eq!(c.len(), 1);
    assert_eq!((c[0].eleve_id, c[0].statut.as_str()), (lea, "inscrit"));
    assert!(interdit(
        ent.examens_candidat_exempter_for_actor(
            etab,
            adm,
            "administratif",
            c[0].id,
            motif("Dispense")
        )
        .await
    ));
    assert!(refus(
        ent.examens_candidat_exempter_for_actor(etab, dir, "direction", c[0].id, motif("  "))
            .await
    ));
    ent.examens_candidat_exempter_for_actor(
        etab,
        dir,
        "direction",
        c[0].id,
        motif("Dispense validée par la direction"),
    )
    .await
    .unwrap();
    assert!(conflit(
        ent.examens_candidat_exempter_for_actor(etab, dir, "direction", c[0].id, motif("Encore"))
            .await
    ));
    assert!(introuvable(
        ent.examens_candidat_exempter_for_actor(etab, dir, "direction", Uuid::new_v4(), motif("x"))
            .await
    ));
    let c = ent
        .examens_candidats_for_actor(etab, dir, "direction", ep)
        .await
        .unwrap();
    assert_eq!(
        (c[0].statut.as_str(), c[0].motif_exemption.is_some()),
        ("exempte", true)
    );
    assert!(sqlx::query("UPDATE ent_exa_candidat SET statut = 'inscrit', motif_exemption = NULL, exempte_par = NULL, exempte_le = NULL WHERE id = $1").bind(c[0].id).execute(pool).await.is_err(), "exemption figée");

    // Modification : version optimiste ; un report recalcule (Tom ajouté à la date) ; anonymat modifiable.
    let e0 = ent
        .examens_session_for_actor(etab, dir, "direction", sid)
        .await
        .unwrap()
        .epreuves
        .remove(0);
    let modif = |v: i32, libelle: &str| ModifEpreuve {
        version: v,
        matiere_id: None,
        libelle: libelle.into(),
        nature: "ecrit".into(),
        debut: e0.debut,
        duree_minutes: 90,
        materiel: Some("Calculatrice interdite".into()),
        anonymat: true,
    };
    let e1 = ent
        .examens_epreuve_modifier_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            modif(e0.version, "Français, épreuve écrite"),
        )
        .await
        .unwrap();
    assert_eq!(
        (e1.version, e1.duree_minutes, e1.anonymat),
        (e0.version + 1, 90, true)
    );
    assert!(conflit(
        ent.examens_epreuve_modifier_for_actor(
            etab,
            adm,
            "administratif",
            ep,
            modif(e0.version, "Périmée")
        )
        .await
    ));
    let mut hors = modif(e1.version, "Hors période");
    hors.debut = midi(au + Duration::days(60));
    assert!(refus(
        ent.examens_epreuve_modifier_for_actor(etab, adm, "administratif", ep, hors)
            .await
    ));
    assert_eq!(
        ent.examens_public_ajouter_for_actor(etab, adm, "administratif", ep, cible_eleve(tom))
            .await
            .unwrap(),
        2
    );
    let (aj, re) = ent
        .examens_candidats_recalculer_for_actor(etab, adm, "administratif", ep)
        .await
        .unwrap();
    assert_eq!((aj, re), (0, 0), "recalcul idempotent");

    // Planification, puis duplication (brouillon, dates décalées, ni public ni candidat).
    let v = ent
        .examens_session_for_actor(etab, dir, "direction", sid)
        .await
        .unwrap()
        .session
        .version;
    assert!(
        conflit(
            ent.examens_session_planifier_for_actor(
                etab,
                dir,
                "direction",
                sid,
                Version { version: v + 7 }
            )
            .await
        ),
        "version périmée"
    );
    let p = ent
        .examens_session_planifier_for_actor(
            etab,
            adm,
            "administratif",
            sid,
            Version { version: v },
        )
        .await
        .unwrap();
    assert_eq!(
        (p.etat.as_str(), p.version, p.candidats),
        ("planifiee", v + 1, 2)
    );
    assert!(
        conflit(
            ent.examens_session_planifier_for_actor(
                etab,
                dir,
                "direction",
                sid,
                Version { version: p.version }
            )
            .await
        ),
        "une fois"
    );
    let ep2 = ent
        .examens_epreuve_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            sid,
            epreuve("Histoire", midi(au)),
        )
        .await
        .unwrap();
    let copie = ent
        .examens_session_dupliquer_for_actor(
            etab,
            adm,
            "administratif",
            sid,
            DuplicationSession {
                titre: format!("{t} copie"),
                decalage_jours: Some(0),
            },
        )
        .await
        .unwrap();
    let dc = ent
        .examens_session_for_actor(etab, dir, "direction", copie)
        .await
        .unwrap();
    assert_eq!(
        (
            dc.session.etat.as_str(),
            dc.epreuves.len(),
            dc.session.candidats
        ),
        ("brouillon", 2, 0)
    );
    assert!(refus(
        ent.examens_session_dupliquer_for_actor(
            etab,
            adm,
            "administratif",
            sid,
            DuplicationSession {
                titre: "x".into(),
                decalage_jours: Some(5000)
            }
        )
        .await
    ));

    // Annulation d'une épreuve : direction seule, motif, candidats retirés ; une épreuve annulée ne change plus.
    assert!(interdit(
        ent.examens_epreuve_annuler_for_actor(etab, adm, "administratif", ep2, motif("Annulée"))
            .await
    ));
    assert!(refus(
        ent.examens_epreuve_annuler_for_actor(etab, dir, "direction", ep2, motif(" "))
            .await
    ));
    ent.examens_public_ajouter_for_actor(etab, adm, "administratif", ep2, cible_eleve(lea))
        .await
        .unwrap();
    ent.examens_epreuve_annuler_for_actor(etab, dir, "direction", ep2, motif("Salle indisponible"))
        .await
        .unwrap();
    assert!(conflit(
        ent.examens_epreuve_annuler_for_actor(etab, dir, "direction", ep2, motif("Encore"))
            .await
    ));
    assert!(conflit(
        ent.examens_public_ajouter_for_actor(etab, adm, "administratif", ep2, cible_eleve(tom))
            .await
    ));
    assert!(ent
        .examens_candidats_for_actor(etab, dir, "direction", ep2)
        .await
        .unwrap()
        .is_empty());

    // Annulation de la session : direction seule ; tout est retiré, rien n'est supprimé ; plus d'épreuve.
    assert!(interdit(
        ent.examens_session_annuler_for_actor(etab, adm, "administratif", sid, motif("Annulée"))
            .await
    ));
    ent.examens_session_annuler_for_actor(
        etab,
        dir,
        "direction",
        sid,
        motif("Brevet blanc reporté à l'an prochain"),
    )
    .await
    .unwrap();
    assert!(conflit(
        ent.examens_session_annuler_for_actor(etab, dir, "direction", sid, motif("Encore"))
            .await
    ));
    assert!(conflit(
        ent.examens_epreuve_ajouter_for_actor(
            etab,
            adm,
            "administratif",
            sid,
            epreuve("Tard", midi(du))
        )
        .await
    ));
    let da = ent
        .examens_session_for_actor(etab, dir, "direction", sid)
        .await
        .unwrap();
    assert!(
        da.session.etat == "annulee"
            && da.session.candidats == 0
            && da.epreuves.iter().all(|e| e.etat == "annulee")
    );
    assert!(sqlx::query("DELETE FROM ent_exa_session WHERE id = $1")
        .bind(sid)
        .execute(pool)
        .await
        .is_err());
    assert!(
        sqlx::query("UPDATE ent_exa_session SET titre = 'Autre' WHERE id = $1")
            .bind(sid)
            .execute(pool)
            .await
            .is_err(),
        "session annulée figée"
    );
    assert!(introuvable(
        ent.examens_session_for_actor(etab, dir, "direction", Uuid::new_v4())
            .await
    ));
    // La session annulée libère son titre.
    ent.examens_session_creer_for_actor(etab, adm, "administratif", session(&t, du, au))
        .await
        .unwrap();
}
