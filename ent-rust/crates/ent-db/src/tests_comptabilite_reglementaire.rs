//! Socle 48 (comptabilité), lot CG19 : paramètres réglementaires datés et notes de version (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | R-CG33 valeur en vigueur à une date, prochain changement, initialisation idempotente, droits | `parametres_dates_et_ajout_seul` |
//! | valeur passée non réécrite, genre respecté, source obligatoire, historique, ajout seul en base | `parametres_dates_et_ajout_seul` |
//! | notes de version (CGA-362) : droits, validation, lecture | `notes_de_version` |

use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use chrono::NaiveDate;
use ent_types::comptabilite_reglementaire::*;

fn d(y: i32, m: u32, j: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(y, m, j).unwrap()
}

const SEUIL: &str = "seuil_commande_publique_fournitures_services_ht";

fn fixer(valide_du: NaiveDate, centimes: i64, source: &str) -> FixerParametreBody {
    FixerParametreBody {
        cle: SEUIL.into(),
        valide_du,
        valeur_centimes: Some(centimes),
        valeur_bp: None,
        valeur_texte: None,
        source: source.into(),
    }
}

#[tokio::test]
async fn parametres_dates_et_ajout_seul() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let sec = cast.administratif.user_id;
    donner(&ent, etab, sec, &["comptabilite.parametrer"]).await;
    // Droit : sans `comptabilite.parametrer`, refusé ; l'initialisation est idempotente.
    interdit(
        ent.cg_reglementation_initialiser_a(etab, cast.prof.user_id, "prof", t(9, 9))
            .await,
    );
    interdit(
        ent.cg_parametres_a(etab, cast.prof.user_id, "prof", d(2026, 5, 1))
            .await,
    );
    let a = ent
        .cg_reglementation_initialiser_a(etab, sec, SEC, t(9, 9))
        .await
        .unwrap()
        .ajoutes;
    assert!(a == 0 || a == 13, "premier passage {a}");
    assert_eq!(
        ent.cg_reglementation_initialiser_a(etab, sec, SEC, t(9, 10))
            .await
            .unwrap()
            .ajoutes,
        0
    );
    // Valeur en vigueur à une date, et prochain changement connu.
    let seuil = |v: Vec<ParametreDto>| v.into_iter().find(|p| p.cle == SEUIL).unwrap();
    let avant = seuil(
        ent.cg_parametres_a(etab, sec, SEC, d(2026, 3, 31))
            .await
            .unwrap(),
    );
    assert_eq!(
        (avant.valeur_centimes, avant.prochain_changement),
        (Some(4_000_000), Some(d(2026, 4, 1)))
    );
    assert_eq!(
        seuil(
            ent.cg_parametres_a(etab, sec, SEC, d(2026, 4, 1))
                .await
                .unwrap()
        )
        .valeur_centimes,
        Some(6_000_000)
    );
    // Une valeur passée ne se réécrit pas ; source obligatoire ; genre respecté.
    en_conflit(
        ent.cg_parametre_fixer_a(etab, sec, SEC, &fixer(d(2026, 1, 1), 1, "décret"), t(9, 11))
            .await,
    );
    en_conflit(
        ent.cg_parametre_fixer_a(etab, sec, SEC, &fixer(d(2026, 4, 1), 1, "décret"), t(9, 11))
            .await,
    );
    invalide(
        ent.cg_parametre_fixer_a(
            etab,
            sec,
            SEC,
            &fixer(d(2027, 1, 1), 7_000_000, " "),
            t(9, 11),
        )
        .await,
    );
    invalide(
        ent.cg_parametre_fixer_a(
            etab,
            sec,
            SEC,
            &FixerParametreBody {
                valeur_centimes: None,
                valeur_texte: Some("x".into()),
                ..fixer(d(2027, 1, 1), 0, "décret")
            },
            t(9, 11),
        )
        .await,
    );
    invalide(
        ent.cg_parametre_fixer_a(
            etab,
            sec,
            SEC,
            &FixerParametreBody {
                cle: "inconnu".into(),
                ..fixer(d(2027, 1, 1), 1, "décret")
            },
            t(9, 11),
        )
        .await,
    );
    let nouveau = ent
        .cg_parametre_fixer_a(
            etab,
            sec,
            SEC,
            &fixer(d(2027, 1, 1), 7_000_000, "décret du 1er janvier 2027"),
            t(9, 12),
        )
        .await
        .unwrap();
    assert_eq!(nouveau.valeur_centimes, Some(7_000_000));
    let h = ent
        .cg_parametre_historique_a(etab, sec, SEC, SEUIL)
        .await
        .unwrap();
    assert_eq!(h.len(), 3);
    assert_eq!(
        (h[0].valide_au, h[1].valide_au, h[2].valide_au),
        (Some(d(2026, 3, 31)), Some(d(2026, 12, 31)), None)
    );
    invalide(
        ent.cg_parametre_historique_a(etab, sec, SEC, "inconnu")
            .await,
    );
    // Ajout seul en base.
    let m = sqlx::query("UPDATE ent_cg_parametre SET source = 'autre'")
        .execute(ent.pool_verif())
        .await
        .expect_err("update")
        .to_string();
    assert!(m.contains("ajout seul"), "{m}");
    let m = sqlx::query("DELETE FROM ent_cg_parametre")
        .execute(ent.pool_verif())
        .await
        .expect_err("delete")
        .to_string();
    assert!(m.contains("ajout seul"), "{m}");
}

#[tokio::test]
async fn notes_de_version() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let sec = cast.administratif.user_id;
    donner(&ent, etab, sec, &["comptabilite.parametrer"]).await;
    let note = |titre: &str, cle: Option<&str>| PublierNoteBody {
        titre: titre.into(),
        contenu: "Le seuil passe à 60 000 € HT.".into(),
        date_effet: d(2026, 4, 1),
        cle: cle.map(str::to_string),
    };
    interdit(
        ent.cg_publier_note_a(
            etab,
            cast.prof.user_id,
            "prof",
            &note("Seuil relevé", None),
            t(9, 9),
        )
        .await,
    );
    invalide(
        ent.cg_publier_note_a(etab, sec, SEC, &note("x", None), t(9, 9))
            .await,
    );
    invalide(
        ent.cg_publier_note_a(
            etab,
            sec,
            SEC,
            &note("Seuil relevé", Some("inconnu")),
            t(9, 9),
        )
        .await,
    );
    let n = ent
        .cg_publier_note_a(etab, sec, SEC, &note("Seuil relevé", Some(SEUIL)), t(9, 10))
        .await
        .unwrap();
    let l = ent.cg_notes_version_a(etab, sec, SEC).await.unwrap();
    assert!(l
        .iter()
        .any(|x| x.id == n.id && x.cle.as_deref() == Some(SEUIL)));
}
