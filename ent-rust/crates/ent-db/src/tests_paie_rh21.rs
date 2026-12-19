//! Socle 49 (paie), lot RH21 : veille annuelle, campagne de fin d'année et notes de version (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | droit `rh.parametrer` pour tout le lot | `droits` |
//! | RK-RH3 alerte dès le 1er décembre si des paramètres manquent ; l'étape ne se clôt pas tant qu'il en manque | `alerte_et_parametres_manquants` |
//! | étape faite : preuve obligatoire, définitive, jamais deux fois | `etapes_preuve_et_unicite` |
//! | RHP-300 note rédigée par une personne, signée par une autre, texte figé ; l'étape exige une note signée | `notes_double_regard` |
//! | K-RH9 une année nouvelle n'altère pas les valeurs d'une année passée | `rejeu_annee_passee_intacte` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use chrono::NaiveDate;
use ent_types::paie_rh::*;
use ent_types::paie_rh21::*;
use uuid::Uuid;

fn jour(a: i32, m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, d).unwrap()
}

/// Une année de campagne par exécution : la base de test garde les étapes faites d'une exécution à l'autre.
fn annee_neuve() -> i32 {
    2030 + (Uuid::new_v4().as_u128() % 60) as i32
}

async fn preparer(ent: &PgEnt, cast: &crate::seed::LaboCast) -> Cadre {
    let c = cadre(ent, cast).await;
    donner(ent, c.etab, c.valid, &["rh.parametrer"]).await;
    c
}

fn preuve() -> EtapeFaiteBody {
    EtapeFaiteBody {
        preuve_note: "Contrôle fait, compte rendu au dossier".into(),
    }
}

#[tokio::test]
async fn droits() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    // Un compte sans `rh.parametrer` ne voit ni ne modifie rien.
    interdit(
        ent.rh_campagne_a(c.etab, cast.prof.user_id, "prof", 2031, jour(2030, 12, 5))
            .await,
    );
    interdit(
        ent.rh_campagne_etape_faite_a(
            c.etab,
            cast.prof.user_id,
            "prof",
            2031,
            "norme_dsn",
            &preuve(),
            jour(2030, 12, 5),
            t(9, 9),
        )
        .await,
    );
    interdit(
        ent.rh_notes_version_a(c.etab, cast.prof.user_id, "prof", 2031)
            .await,
    );
    // Le secrétariat paramètre.
    let camp = ent
        .rh_campagne_a(c.etab, c.gest, SEC, 2031, jour(2030, 12, 5))
        .await
        .unwrap();
    assert_eq!(camp.etapes.len(), 6);
    assert_eq!(camp.etapes[0].code, "parametres_nationaux");
    assert_eq!(camp.etapes[0].echeance, jour(2030, 12, 1));
    assert_eq!(camp.etapes[0].niveau, "depassee");
    assert_eq!(camp.etapes[5].niveau, "proche");
    // Hors bornes.
    invalide(
        ent.rh_campagne_a(c.etab, c.gest, SEC, 1999, jour(2030, 12, 5))
            .await,
    );
}

#[tokio::test]
async fn alerte_et_parametres_manquants() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = preparer(&ent, &cast).await;
    // Année très lointaine : le catalogue n'y a pas toutes ses valeurs validées.
    let avant = ent
        .rh_campagne_a(c.etab, c.gest, SEC, 2100, jour(2099, 11, 30))
        .await
        .unwrap();
    assert!(!avant.parametres_manquants.is_empty());
    assert!(
        !avant.alerte_parametres,
        "pas d'alerte avant le 1er décembre"
    );
    let apres = ent
        .rh_campagne_a(c.etab, c.gest, SEC, 2100, jour(2099, 12, 1))
        .await
        .unwrap();
    assert!(apres.alerte_parametres, "alerte dès le 1er décembre");
    assert_eq!(apres.parametres_manquants, avant.parametres_manquants);
    // L'étape « paramètres nationaux » ne se clôt pas tant qu'il en manque.
    en_conflit(
        ent.rh_campagne_etape_faite_a(
            c.etab,
            c.gest,
            SEC,
            2100,
            "parametres_nationaux",
            &preuve(),
            jour(2099, 12, 1),
            t(9, 9),
        )
        .await,
    );
    // Une valeur validée fait sortir son code de la liste.
    let code = "plafond_ss_annuel";
    let id = ent
        .paie_parametre_saisir(
            &SaisirParametreBody {
                code: code.into(),
                cle: String::new(),
                idcc: None,
                valeur: 1,
                du: jour(2100, 1, 1),
                au: Some(jour(2100, 12, 31)),
                source_texte: "Arrêté de test".into(),
                source_url: None,
            },
            "Équipe paie A",
            t(9, 8),
        )
        .await;
    if let Ok(id) = id {
        ent.paie_parametre_valider(id, "Équipe paie B", t(9, 9))
            .await
            .unwrap();
        let apres = ent
            .rh_campagne_a(c.etab, c.gest, SEC, 2100, jour(2099, 12, 1))
            .await
            .unwrap();
        assert!(!apres.parametres_manquants.iter().any(|m| m == code));
        // La base de test garde les valeurs d'une exécution à l'autre : le code était peut-être déjà couvert.
        let en_moins = usize::from(avant.parametres_manquants.iter().any(|m| m == code));
        assert_eq!(
            apres.parametres_manquants.len() + en_moins,
            avant.parametres_manquants.len()
        );
    }
}

#[tokio::test]
async fn etapes_preuve_et_unicite() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = preparer(&ent, &cast).await;
    let a = annee_neuve();
    let j = jour(a - 1, 12, 2);
    // Preuve obligatoire.
    for p in ["", "  ab ", "x"] {
        invalide(
            ent.rh_campagne_etape_faite_a(
                c.etab,
                c.gest,
                SEC,
                a,
                "norme_dsn",
                &EtapeFaiteBody {
                    preuve_note: p.into(),
                },
                j,
                t(9, 9),
            )
            .await,
        );
    }
    // Étape inconnue.
    invalide(
        ent.rh_campagne_etape_faite_a(c.etab, c.gest, SEC, a, "inconnue", &preuve(), j, t(9, 9))
            .await,
    );
    ent.rh_campagne_etape_faite_a(c.etab, c.gest, SEC, a, "norme_dsn", &preuve(), j, t(9, 9))
        .await
        .unwrap();
    // Jamais deux fois.
    en_conflit(
        ent.rh_campagne_etape_faite_a(c.etab, c.valid, SEC, a, "norme_dsn", &preuve(), j, t(9, 10))
            .await,
    );
    let camp = ent.rh_campagne_a(c.etab, c.gest, SEC, a, j).await.unwrap();
    let e = camp.etapes.iter().find(|e| e.code == "norme_dsn").unwrap();
    assert_eq!(e.niveau, "faite");
    assert_eq!(e.faite_le, Some(j));
    // Définitif en base : ni modification ni suppression.
    let pool = ent.pool_verif();
    assert!(sqlx::query(
        "UPDATE ent_paie_campagne_etape SET preuve_note = 'autre chose' WHERE annee = $1"
    )
    .bind(a)
    .execute(pool)
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_paie_campagne_etape WHERE annee = $1")
            .bind(a)
            .execute(pool)
            .await
            .is_err()
    );
}

#[tokio::test]
async fn notes_double_regard() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = preparer(&ent, &cast).await;
    let a = annee_neuve();
    let j = jour(a - 1, 12, 10);
    // Sans note signée, l'étape ne se clôt pas.
    en_conflit(
        ent.rh_campagne_etape_faite_a(
            c.etab,
            c.gest,
            SEC,
            a,
            "notes_version",
            &preuve(),
            j,
            t(9, 9),
        )
        .await,
    );
    // Contrôle de la forme.
    invalide(
        ent.rh_note_version_rediger_a(
            c.etab,
            c.gest,
            SEC,
            &RedigerNoteBody {
                annee: a,
                titre: "abc".into(),
                contenu: "Un contenu assez long".into(),
            },
            t(9, 9),
        )
        .await,
    );
    let n = ent
        .rh_note_version_rediger_a(
            c.etab,
            c.gest,
            SEC,
            &RedigerNoteBody {
                annee: a,
                titre: "Évolutions du 1er janvier".into(),
                contenu: "Plafond de la sécurité sociale et taux mis à jour.".into(),
            },
            t(9, 9),
        )
        .await
        .unwrap();
    assert!(n.signe_le.is_none());
    // Le rédacteur ne signe pas sa propre note.
    invalide(
        ent.rh_note_version_signer_a(c.etab, c.gest, SEC, n.id, t(9, 10))
            .await,
    );
    // Une note non signée ne suffit pas.
    en_conflit(
        ent.rh_campagne_etape_faite_a(
            c.etab,
            c.gest,
            SEC,
            a,
            "notes_version",
            &preuve(),
            j,
            t(9, 11),
        )
        .await,
    );
    ent.rh_note_version_signer_a(c.etab, c.valid, SEC, n.id, t(9, 12))
        .await
        .unwrap();
    // Une seule signature.
    en_conflit(
        ent.rh_note_version_signer_a(c.etab, c.valid, SEC, n.id, t(9, 13))
            .await,
    );
    let l = ent
        .rh_notes_version_a(c.etab, c.gest, SEC, a)
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    assert!(l[0].signe_le.is_some());
    // Texte figé et sans suppression, en base.
    let pool = ent.pool_verif();
    assert!(sqlx::query(
        "UPDATE ent_paie_note_version SET contenu = 'Texte réécrit après signature' WHERE id = $1"
    )
    .bind(n.id)
    .execute(pool)
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_paie_note_version WHERE id = $1")
            .bind(n.id)
            .execute(pool)
            .await
            .is_err()
    );
    ent.rh_campagne_etape_faite_a(
        c.etab,
        c.gest,
        SEC,
        a,
        "notes_version",
        &preuve(),
        j,
        t(9, 14),
    )
    .await
    .unwrap();
    // Une autre année reste vide.
    assert!(ent
        .rh_notes_version_a(c.etab, c.gest, SEC, a + 1)
        .await
        .unwrap()
        .is_empty());
}

/// K-RH9 : ajouter les valeurs de l'année suivante laisse intactes celles d'une année déjà passée.
#[tokio::test]
async fn rejeu_annee_passee_intacte() {
    let Some((ent, _cast)) = labo().await else {
        return;
    };
    let cle = format!("t{}", &Uuid::new_v4().simple().to_string()[..12]);
    let saisie = |valeur: i64, du: NaiveDate, au: Option<NaiveDate>| SaisirParametreBody {
        code: "ccn_minimum_hierarchique".into(),
        cle: cle.clone(),
        idcc: Some("3218".into()),
        valeur,
        du,
        au,
        source_texte: "Avenant de salaires EPNL (test)".into(),
        source_url: None,
    };
    let id = ent
        .paie_parametre_saisir(
            &saisie(190_000, jour(2026, 1, 1), Some(jour(2026, 12, 31))),
            "Équipe paie A",
            t(9, 8),
        )
        .await
        .unwrap();
    ent.paie_parametre_valider(id, "Équipe paie B", t(9, 9))
        .await
        .unwrap();
    let rejeu = || async {
        ent.paie_parametre_a_date(
            "ccn_minimum_hierarchique",
            &cle,
            Some("3218"),
            jour(2026, 6, 15),
        )
        .await
        .unwrap()
        .unwrap()
    };
    let avant = rejeu().await;
    assert_eq!(avant.valeur, 190_000);
    let id = ent
        .paie_parametre_saisir(
            &saisie(195_000, jour(2027, 1, 1), None),
            "Équipe paie A",
            t(9, 10),
        )
        .await
        .unwrap();
    ent.paie_parametre_valider(id, "Équipe paie B", t(9, 11))
        .await
        .unwrap();
    let apres = rejeu().await;
    assert_eq!(
        (apres.id, apres.valeur, apres.version),
        (avant.id, avant.valeur, avant.version)
    );
    let nouvelle = ent
        .paie_parametre_a_date(
            "ccn_minimum_hierarchique",
            &cle,
            Some("3218"),
            jour(2027, 3, 1),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(nouvelle.valeur, 195_000);
}
