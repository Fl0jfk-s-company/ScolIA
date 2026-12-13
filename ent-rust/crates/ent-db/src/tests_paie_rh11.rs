//! Socle 49 (paie), lot RH11 : référentiels datés et sourcés, double validation, versions (feature `labo`).
//!
//! | Règle | Test |
//! |---|---|
//! | R-RH52/53 catalogue, source, bornes ; double validation par une autre personne | `plateforme_catalogue_et_double_validation` |
//! | R-RH51 une version ferme la précédente ou la remplace (CRH-64) ; l'ancienne reste lisible | `versions_fermeture_et_remplacement` |
//! | une valeur validée ne se modifie ni ne se supprime (déclencheur) | `valeur_validee_intouchable` |
//! | RHP-282 paramètres de l'employeur : droit, deux comptes, versions en vigueur | `parametres_de_l_employeur` |

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use chrono::NaiveDate;
use domain_eleve::DomainError;
use ent_types::paie_rh::*;
use uuid::Uuid;

fn jour(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

/// Une dimension neuve par exécution : la base de test garde les valeurs validées d'une exécution à l'autre.
fn cle_neuve() -> String {
    format!("t{}", &Uuid::new_v4().simple().to_string()[..12])
}

fn saisie(cle: &str, valeur: i64, du: NaiveDate, au: Option<NaiveDate>) -> SaisirParametreBody {
    SaisirParametreBody {
        code: "ccn_minimum_hierarchique".into(),
        cle: cle.into(),
        idcc: Some("3218".into()),
        valeur,
        du,
        au,
        source_texte: "Avenant de salaires EPNL (test)".into(),
        source_url: Some("https://www.legifrance.gouv.fr/".into()),
    }
}

async fn publier(
    ent: &PgEnt,
    cle: &str,
    valeur: i64,
    du: NaiveDate,
    au: Option<NaiveDate>,
) -> Uuid {
    let id = ent
        .paie_parametre_saisir(&saisie(cle, valeur, du, au), "Équipe paie A", t(9, 8))
        .await
        .unwrap();
    ent.paie_parametre_valider(id, "Équipe paie B", t(9, 9))
        .await
        .unwrap();
    id
}

#[tokio::test]
async fn plateforme_catalogue_et_double_validation() {
    let Some((ent, _cast)) = labo().await else {
        return;
    };
    let cle = cle_neuve();
    let ok = saisie(&cle, 190_000, jour(1, 1), None);
    // Catalogue et cohérence.
    let mut m = ok.clone();
    m.code = "taux_inconnu".into();
    invalide(
        ent.paie_parametre_saisir(&m, "Équipe paie A", t(9, 8))
            .await,
    );
    let mut m = ok.clone();
    m.idcc = None; // paramètre conventionnel sans convention
    invalide(
        ent.paie_parametre_saisir(&m, "Équipe paie A", t(9, 8))
            .await,
    );
    let mut m = ok.clone();
    m.cle = String::new(); // dimension obligatoire
    invalide(
        ent.paie_parametre_saisir(&m, "Équipe paie A", t(9, 8))
            .await,
    );
    let mut m = ok.clone();
    m.code = "smic_horaire".into(); // règle nationale : ni convention ni dimension
    invalide(
        ent.paie_parametre_saisir(&m, "Équipe paie A", t(9, 8))
            .await,
    );
    for (nom, v) in [("valeur négative", -1_i64), ("hors borne", 20_000_000_000)] {
        let mut m = ok.clone();
        m.valeur = v;
        invalide(
            ent.paie_parametre_saisir(&m, "Équipe paie A", t(9, 8))
                .await,
        );
        let _ = nom;
    }
    let mut m = ok.clone();
    m.source_texte = "ab".into();
    invalide(
        ent.paie_parametre_saisir(&m, "Équipe paie A", t(9, 8))
            .await,
    );
    let mut m = ok.clone();
    m.source_url = Some("http://exemple.fr/".into());
    invalide(
        ent.paie_parametre_saisir(&m, "Équipe paie A", t(9, 8))
            .await,
    );
    let mut m = ok.clone();
    m.au = Some(jour(12, 31));
    m.du = jour(12, 31) + chrono::Duration::days(1);
    invalide(
        ent.paie_parametre_saisir(&m, "Équipe paie A", t(9, 8))
            .await,
    );
    invalide(ent.paie_parametre_saisir(&ok, " ", t(9, 8)).await);

    // Double validation : jamais par la même personne (casse ignorée).
    let id = ent
        .paie_parametre_saisir(&ok, "Équipe paie A", t(9, 8))
        .await
        .unwrap();
    // Saisie seulement : aucune valeur en vigueur.
    assert!(ent
        .paie_parametre_a_date("ccn_minimum_hierarchique", &cle, Some("3218"), jour(6, 1))
        .await
        .unwrap()
        .is_none());
    en_conflit(
        ent.paie_parametre_valider(id, "équipe PAIE a", t(9, 9))
            .await,
    );
    let p = ent
        .paie_parametre_valider(id, "Équipe paie B", t(9, 9))
        .await
        .unwrap();
    assert_eq!(
        (p.etat.as_str(), p.version, p.valeur, p.unite.as_str()),
        ("valide", 1, 190_000, "centimes")
    );
    assert_eq!(p.valide_par.as_deref(), Some("Équipe paie B"));
    en_conflit(
        ent.paie_parametre_valider(id, "Équipe paie C", t(9, 9))
            .await,
    );
    en_conflit(ent.paie_parametre_retirer(id).await);
    let v = ent
        .paie_parametre_a_date("ccn_minimum_hierarchique", &cle, Some("3218"), jour(6, 1))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(v.id, id);
    assert!(ent
        .paie_parametre_a_date(
            "ccn_minimum_hierarchique",
            &cle,
            Some("3218"),
            jour(1, 1) - chrono::Duration::days(1)
        )
        .await
        .unwrap()
        .is_none());
    // Une valeur saisie se retire ; une inconnue est introuvable.
    let autre = ent
        .paie_parametre_saisir(
            &saisie(&cle_neuve(), 1, jour(1, 1), None),
            "Équipe paie A",
            t(9, 8),
        )
        .await
        .unwrap();
    ent.paie_parametre_retirer(autre).await.unwrap();
    assert!(ent
        .paie_parametre_valider(autre, "Équipe paie B", t(9, 9))
        .await
        .is_err());
}

async fn a(ent: &PgEnt, cle: &str, d: NaiveDate) -> Option<ParametreDto> {
    ent.paie_parametre_a_date("ccn_minimum_hierarchique", cle, Some("3218"), d)
        .await
        .unwrap()
}

#[tokio::test]
async fn versions_fermeture_et_remplacement() {
    let Some((ent, _cast)) = labo().await else {
        return;
    };
    let cle = cle_neuve();
    let v1 = publier(&ent, &cle, 100_000, jour(1, 1), None).await;
    // v2 à partir de septembre : ferme v1 la veille.
    let v2 = publier(&ent, &cle, 110_000, jour(9, 1), None).await;
    assert_eq!(a(&ent, &cle, jour(8, 31)).await.unwrap().id, v1);
    assert_eq!(
        a(&ent, &cle, jour(8, 31)).await.unwrap().au,
        Some(jour(8, 31))
    );
    assert_eq!(a(&ent, &cle, jour(9, 1)).await.unwrap().id, v2);
    assert_eq!(a(&ent, &cle, jour(9, 1)).await.unwrap().version, 2);
    // Une période bornée qui laisserait déborder la valeur ouverte existante est refusée (pas de scission silencieuse).
    let bornee = ent
        .paie_parametre_saisir(
            &saisie(&cle, 105_000, jour(10, 1), Some(jour(10, 31))),
            "Équipe paie A",
            t(9, 8),
        )
        .await
        .unwrap();
    en_conflit(
        ent.paie_parametre_valider(bornee, "Équipe paie B", t(9, 9))
            .await,
    );
    ent.paie_parametre_retirer(bornee).await.unwrap();
    // Accord signé en mars, rétroactif au 1er mars (CRH-64) : remplace v2, ferme v1 le 28 février.
    let v3 = publier(&ent, &cle, 120_000, jour(3, 1), None).await;
    assert_eq!(a(&ent, &cle, jour(2, 28)).await.unwrap().id, v1);
    assert_eq!(
        a(&ent, &cle, jour(2, 28)).await.unwrap().au,
        Some(jour(2, 28))
    );
    assert_eq!(a(&ent, &cle, jour(9, 15)).await.unwrap().id, v3);
    // L'ancienne version reste lisible par son identifiant (rejeu d'un ancien mois, R-RH51), marquée remplacée.
    let ancien = ent.paie_parametre_version(v2).await.unwrap();
    assert_eq!(
        (ancien.etat.as_str(), ancien.valeur, ancien.version),
        ("remplace", 110_000, 2)
    );
    // Une valeur seulement saisie n'est pas une version lisible.
    let s = ent
        .paie_parametre_saisir(
            &saisie(&cle, 1, jour(12, 1), None),
            "Équipe paie A",
            t(9, 8),
        )
        .await
        .unwrap();
    assert!(ent.paie_parametre_version(s).await.is_err());
}

#[tokio::test]
async fn valeur_validee_intouchable() {
    let Some((ent, _cast)) = labo().await else {
        return;
    };
    let cle = cle_neuve();
    let id = publier(&ent, &cle, 100_000, jour(1, 1), None).await;
    let pool = ent.pool_verif();
    for sql in [
        "UPDATE ent_paie_parametre SET valeur = 1 WHERE id = $1",
        "UPDATE ent_paie_parametre SET source_texte = 'autre source' WHERE id = $1",
        "UPDATE ent_paie_parametre SET etat = 'saisi', valide_par = NULL, valide_le = NULL WHERE id = $1",
        "DELETE FROM ent_paie_parametre WHERE id = $1",
    ] {
        assert!(sqlx::query(sql).bind(id).execute(pool).await.is_err(), "{sql}");
    }
    // Une période validée ne s'allonge jamais (elle peut se raccourcir).
    let bornee = publier(&ent, &cle_neuve(), 7, jour(1, 1), Some(jour(6, 30))).await;
    assert!(
        sqlx::query("UPDATE ent_paie_parametre SET au = DATE '2030-01-01' WHERE id = $1")
            .bind(bornee)
            .execute(pool)
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_paie_parametre SET au = DATE '2026-05-31' WHERE id = $1")
            .bind(bornee)
            .execute(pool)
            .await
            .is_ok()
    );
    // La double validation tient aussi en base : validateur = saisisseur refusé.
    let s = ent
        .paie_parametre_saisir(
            &saisie(&cle_neuve(), 5, jour(1, 1), None),
            "Équipe paie A",
            t(9, 8),
        )
        .await
        .unwrap();
    assert!(sqlx::query("UPDATE ent_paie_parametre SET etat = 'valide', valide_par = 'équipe paie a', valide_le = now() WHERE id = $1")
        .bind(s)
        .execute(pool)
        .await
        .is_err());
    assert!(sqlx::query("TRUNCATE ent_paie_parametre")
        .execute(pool)
        .await
        .is_err());
}

#[tokio::test]
async fn parametres_de_l_employeur() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let c = cadre(&ent, &cast).await;
    let corps = |code: &str, valeur: i64, du: NaiveDate, cle: &str| SaisirParamEmployeurBody {
        employeur_id: c.employeur,
        code: code.into(),
        cle: cle.into(),
        valeur,
        du,
        au: None,
        source_texte: "Notification de taux CARSAT (test)".into(),
        source_url: None,
    };
    // Sans le droit : refus.
    interdit(
        ent.rh_param_employeur_saisir_a(
            c.etab,
            c.valid,
            COMPTA,
            &corps("taux_at_mp", 1, jour(1, 1), ""),
            t(9, 8),
        )
        .await,
    );
    interdit(
        ent.rh_params_employeur_a(c.etab, c.valid, COMPTA, c.employeur, None)
            .await,
    );
    donner(&ent, c.etab, c.valid, &["rh.parametrer"]).await;
    // Contrôles.
    invalide(
        ent.rh_param_employeur_saisir_a(
            c.etab,
            c.gest,
            SEC,
            &corps("taux_inconnu", 1, jour(1, 1), ""),
            t(9, 8),
        )
        .await,
    );
    invalide(
        ent.rh_param_employeur_saisir_a(
            c.etab,
            c.gest,
            SEC,
            &corps("taux_at_mp", -5, jour(1, 1), ""),
            t(9, 8),
        )
        .await,
    );
    invalide(
        ent.rh_param_employeur_saisir_a(
            c.etab,
            c.gest,
            SEC,
            &corps("effectif_moyen", 12, jour(1, 1), "A B"),
            t(9, 8),
        )
        .await,
    );
    let mut inconnu = corps("taux_at_mp", 1, jour(1, 1), "");
    inconnu.employeur_id = Uuid::new_v4();
    assert!(matches!(
        ent.rh_param_employeur_saisir_a(c.etab, c.gest, SEC, &inconnu, t(9, 8))
            .await,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));
    // Saisie, puis validation par un AUTRE compte.
    let id = ent
        .rh_param_employeur_saisir_a(
            c.etab,
            c.gest,
            SEC,
            &corps("taux_at_mp", 12_300, jour(1, 1), ""),
            t(9, 8),
        )
        .await
        .unwrap();
    let en_vigueur = ent
        .rh_params_employeur_a(c.etab, c.gest, SEC, c.employeur, Some(jour(6, 1)))
        .await
        .unwrap();
    assert!(
        en_vigueur.iter().all(|p| p.id != id),
        "une valeur saisie ne s'applique pas"
    );
    en_conflit(
        ent.rh_param_employeur_valider_a(c.etab, c.gest, SEC, id, t(9, 9))
            .await,
    );
    let p = ent
        .rh_param_employeur_valider_a(c.etab, c.valid, COMPTA, id, t(9, 9))
        .await
        .unwrap();
    assert_eq!(
        (p.etat.as_str(), p.unite.as_str(), p.version),
        ("valide", "millioniemes", 1)
    );
    en_conflit(
        ent.rh_param_employeur_valider_a(c.etab, c.valid, COMPTA, id, t(9, 9))
            .await,
    );
    en_conflit(
        ent.rh_param_employeur_retirer_a(c.etab, c.gest, SEC, id)
            .await,
    );
    // Nouvelle notification de taux en septembre : ferme la précédente.
    let id2 = ent
        .rh_param_employeur_saisir_a(
            c.etab,
            c.gest,
            SEC,
            &corps("taux_at_mp", 13_100, jour(9, 1), ""),
            t(9, 8),
        )
        .await
        .unwrap();
    ent.rh_param_employeur_valider_a(c.etab, c.valid, COMPTA, id2, t(9, 9))
        .await
        .unwrap();
    let juin = ent
        .rh_params_employeur_a(c.etab, c.gest, SEC, c.employeur, Some(jour(6, 1)))
        .await
        .unwrap();
    assert_eq!(
        juin.iter().find(|p| p.code == "taux_at_mp").unwrap().valeur,
        12_300
    );
    let oct = ent
        .rh_params_employeur_a(c.etab, c.gest, SEC, c.employeur, Some(jour(10, 1)))
        .await
        .unwrap();
    assert_eq!(
        oct.iter().find(|p| p.code == "taux_at_mp").unwrap().valeur,
        13_100
    );
    // Retrait d'une valeur saisie.
    let id3 = ent
        .rh_param_employeur_saisir_a(
            c.etab,
            c.gest,
            SEC,
            &corps("effectif_moyen", 40, jour(1, 1), ""),
            t(9, 8),
        )
        .await
        .unwrap();
    ent.rh_param_employeur_retirer_a(c.etab, c.gest, SEC, id3)
        .await
        .unwrap();
    // Versions des référentiels retenues par un calcul (R-RH51) : plateforme puis employeur.
    let cle = cle_neuve();
    let n = publier(&ent, &cle, 150_000, jour(1, 1), None).await;
    let v = ent
        .rh_versions_referentiels_a(c.etab, c.gest, SEC, c.employeur, jour(10, 1))
        .await
        .unwrap();
    assert!(v
        .iter()
        .any(|x| x.portee == "plateforme" && x.parametre_id == n && x.version == 1));
    assert!(v
        .iter()
        .any(|x| x.portee == "employeur" && x.parametre_id == id2 && x.version == 2));
    // Lecture d'un paramètre de plateforme par l'établissement.
    let l = ent
        .rh_parametre_plateforme_a(
            c.etab,
            c.gest,
            SEC,
            "ccn_minimum_hierarchique",
            &cle,
            jour(10, 1),
        )
        .await
        .unwrap();
    assert_eq!(l.unwrap().id, n);
    interdit(
        ent.rh_parametre_plateforme_a(
            c.etab,
            cast.prof.user_id,
            "prof",
            "smic_horaire",
            "",
            jour(10, 1),
        )
        .await,
    );
}

/// Migration 2999 : les valeurs légales du temps de travail sont au référentiel, sourcées, datées, cohérentes avec le catalogue
/// et **jamais appliquées sans validation** (aucune n'a été déposée à l'état validé par la migration).
#[tokio::test]
async fn valeurs_legales_deposees_en_attente_de_validation() {
    let Some((ent, _cast)) = labo().await else {
        return;
    };
    let l: Vec<(String, String, Option<String>, i64, String, String, String)> = sqlx::query_as(
        "SELECT code, cle, idcc, valeur, unite, etat, source_texte FROM ent_paie_parametre \
         WHERE saisi_par = 'ScolIA - reprise des valeurs légales' ORDER BY code, cle",
    )
    .fetch_all(ent.pool())
    .await
    .unwrap();
    assert!(
        l.len() >= 13,
        "les 13 valeurs légales et supplétives sont déposées"
    );
    for (code, cle, idcc, valeur, unite, etat, source) in &l {
        let Some(&(_, u, ccn, cle_requise)) = crate::paie_rh11::CATALOGUE_NATIONAL
            .iter()
            .find(|k| k.0 == code)
        else {
            panic!("{code} absent du catalogue");
        };
        assert_eq!(u, unite, "unité de {code}");
        assert_eq!(ccn, idcc.is_some(), "convention de {code}");
        assert_eq!(cle_requise, !cle.is_empty(), "dimension de {code}");
        assert!(*valeur > 0, "valeur de {code}");
        assert!(
            source.contains("art.") || source.contains("convention"),
            "source de {code}"
        );
        assert_ne!(
            etat, "valide",
            "{code} ne doit pas être validé par la migration"
        );
        if ccn {
            assert!(
                source.starts_with("À CONFIRMER"),
                "{code} conventionnel à confirmer"
            );
        }
    }
    let v = |code: &str, cle: &str| l.iter().find(|x| x.0 == code && x.1 == cle).map(|x| x.3);
    assert_eq!(v("majoration_hs", "tranche_1"), Some(250_000));
    assert_eq!(v("majoration_hs", "tranche_2"), Some(500_000));
    assert_eq!(v("majoration_hc", "tranche_1"), Some(100_000));
    assert_eq!(v("majoration_hc", "tranche_2"), Some(250_000));
    assert_eq!(v("heures_temps_plein_mensuelles", ""), Some(15_167));
    assert_eq!(v("contingent_heures_sup", ""), Some(22_000));
}

/// Migration 3066 : valeurs publiques 2026 (SMIC, plafond, taux), sourcées, cohérentes avec le catalogue, jamais validées par la migration.
#[tokio::test]
async fn valeurs_publiques_2026_deposees_en_attente_de_validation() {
    let Some((ent, _cast)) = labo().await else {
        return;
    };
    let l: Vec<(String, String, i64, String, String, String)> = sqlx::query_as(
        "SELECT code, cle, valeur, unite, etat, source_texte FROM ent_paie_parametre \
         WHERE saisi_par = 'ScolIA - reprise des valeurs publiques 2026' ORDER BY code, cle",
    )
    .fetch_all(ent.pool())
    .await
    .unwrap();
    assert!(l.len() >= 42, "les 42 valeurs publiques sont déposées");
    for (code, cle, valeur, unite, etat, source) in &l {
        let Some(&(_, u, ccn, cle_requise)) = crate::paie_rh11::CATALOGUE_NATIONAL
            .iter()
            .find(|k| k.0 == code)
        else {
            panic!("{code} absent du catalogue");
        };
        assert_eq!(u, unite, "unité de {code}");
        assert!(!ccn, "{code} est national");
        assert_eq!(cle_requise, !cle.is_empty(), "dimension de {code}");
        assert!(*valeur > 0, "valeur de {code}");
        assert!(source.chars().count() >= 5, "source de {code}");
        assert_ne!(
            etat, "valide",
            "{code} ne doit pas être validé par la migration"
        );
    }
    let v = |code: &str, cle: &str| l.iter().find(|x| x.0 == code && x.1 == cle).map(|x| x.2);
    assert_eq!(v("plafond_ss_mensuel", ""), Some(400_500));
    assert_eq!(v("plafond_ss_annuel", ""), Some(4_806_000));
    assert_eq!(v("smic_horaire", ""), Some(1_202));
    assert_eq!(v("taux_vieillesse_plafonnee_sal", ""), Some(69_000));
    assert_eq!(v("taux_retraite_compl_pat", "t2"), Some(129_500));
}
