//! Socle 49 (paie), du salarié embauché à son premier bulletin (feature `labo`) : sans profil de cotisation, le calcul le
//! nomme ; la proposition est confirmée ; il est calculé. Droits, jamais pour soi, cloisonnement.

use super::*;
use crate::tests_agenda_ag0::labo;
use crate::tests_paie_rh1::*;
use crate::tests_paie_rh12::*;
use crate::tests_paie_rh2::{cdi, droits_contrat, signature};
use chrono::NaiveDate;
use ent_types::paie_rh::*;
use uuid::Uuid;

fn jour(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

#[tokio::test]
async fn embauche_puis_profil_puis_calcul() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    referentiel_national(&ent).await;
    let c = cadre(&ent, &cast).await;
    droits_contrat(&ent, &cast).await;
    donner(&ent, c.etab, c.valid, &["rh.parametrer"]).await;
    donner(&ent, c.etab, c.gest, &["paie.calculer"]).await;
    referentiel_employeur(&ent, &c, EMP).await;

    let agent = agent_de(&ent, c.etab, cast.prof.user_id).await;
    sqlx::query("UPDATE ent_personne SET nom = 'Fontaine', prenom = 'Maud' WHERE id = (SELECT personne_id FROM ent_agent WHERE id = $1)")
        .bind(agent)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let s = salarie(&ent, &c, agent).await;
    let k = ent
        .rh_preparer_contrat_a(c.etab, c.gest, SEC, s.id, &cdi(jour(9, 1)), t(7, 9))
        .await
        .unwrap()
        .id;
    ent.rh_signer_contrat_a(
        c.etab,
        c.valid,
        COMPTA,
        k,
        &signature(),
        t(7, 10),
        jour(12, 7),
    )
    .await
    .unwrap();
    ent.rh_fixer_remuneration_a(
        c.etab,
        c.valid,
        COMPTA,
        k,
        &FixerRemunerationBody {
            du: jour(9, 1),
            salaire_base_mensuel_centimes: 250_000,
            taux_horaire_centimes: None,
        },
        t(7, 11),
    )
    .await
    .unwrap();

    // Sans profil : le pré-contrôle et le calcul nomment le salarié.
    let p = ent
        .paie_precontrole_a(c.etab, c.gest, SEC, c.employeur, 2026, 10)
        .await
        .unwrap();
    let texte = p.manques.join(" | ");
    assert!(
        texte.contains("Maud Fontaine") && texte.contains("aucun profil"),
        "{texte}"
    );
    let corps = CalculerPaieBody {
        employeur_id: c.employeur,
        annee: 2026,
        mois: 10,
        variables: vec![],
    };
    let r = ent
        .paie_calculer_a(c.etab, c.gest, SEC, &corps, t(10, 9))
        .await;
    assert!(
        matches!(&r, Err(EntDbError::ConflitDossierDetail(m)) if m.contains("Maud Fontaine")),
        "{r:?}"
    );

    // Droits, cloisonnement.
    interdit(ent.paie_profils_contrat_a(c.etab, c.valid, COMPTA, k).await);
    assert!(ent
        .paie_profils_contrat_a(Uuid::new_v4(), c.gest, SEC, k)
        .await
        .is_err());
    assert!(matches!(
        ent.paie_profils_contrat_a(c.etab, c.gest, SEC, Uuid::new_v4())
            .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    // Jamais pour soi, même habilité.
    donner(&ent, c.etab, cast.prof.user_id, &["paie.calculer"]).await;
    interdit(
        ent.paie_profils_contrat_a(c.etab, cast.prof.user_id, "prof", k)
            .await,
    );

    let vu = ent
        .paie_profils_contrat_a(c.etab, c.gest, SEC, k)
        .await
        .unwrap();
    assert!(vu.profils.is_empty());
    let prop = vu.proposition.expect("proposition");
    assert_eq!(
        (prop.population.as_str(), prop.du),
        ("non_cadre", jour(9, 1))
    );
    ent.paie_profil_affecter_a(
        c.etab,
        c.gest,
        SEC,
        k,
        &AffecterProfilBody {
            du: prop.du,
            population: prop.population,
            classification: prop.classification,
            couvert_prevoyance: prop.couvert_prevoyance,
            couvert_mutuelle: prop.couvert_mutuelle,
        },
        t(7, 12),
    )
    .await
    .unwrap();
    let vu = ent
        .paie_profils_contrat_a(c.etab, c.gest, SEC, k)
        .await
        .unwrap();
    assert_eq!(vu.profils.len(), 1);
    assert!(vu.proposition.is_none());

    let calcul = ent
        .paie_calculer_a(c.etab, c.gest, SEC, &corps, t(10, 9))
        .await
        .unwrap();
    assert_eq!(calcul.bulletins.len(), 1);
    assert_eq!(calcul.bulletins[0].brut_centimes, 250_000);

    dsn_de_bout_en_bout(&ent, &c, s.id, calcul.id).await;
}

/// Du calcul validé au fichier de la DSN : liste des manques, saisies, production, relecture scellée, régénération, droits.
async fn dsn_de_bout_en_bout(ent: &PgEnt, c: &Cadre, salarie: Uuid, calcul: Uuid) {
    use ent_types::paie_dsn::*;
    let (etab, gest, valid) = (c.etab, c.gest, c.valid);
    interdit(
        ent.dsn_preparer_a(etab, gest, SEC, c.employeur, 2026, 10)
            .await,
    );
    donner(ent, etab, gest, &["paie.dsn.generer"]).await;
    donner(ent, etab, valid, &["paie.valider", "paie.dsn.deposer"]).await;
    let corps = GenererDsnBody {
        employeur_id: c.employeur,
        annee: 2026,
        mois: 10,
        reel: false,
    };
    // Rien de validé : rien n'est produit, le salarié sous contrat est nommé.
    let r = ent
        .dsn_generer_a(etab, gest, SEC, &corps, t(11, 9))
        .await
        .unwrap();
    assert!(r.dsn.is_none());
    assert!(r
        .manques
        .iter()
        .any(|m| m.qui.contains("Fontaine") && m.quoi.contains("sans bulletin validé")));
    ent.paie_valider_a(etab, valid, COMPTA, calcul, t(11, 9))
        .await
        .unwrap();

    let p = ent
        .dsn_preparer_a(etab, gest, SEC, c.employeur, 2026, 10)
        .await
        .unwrap();
    assert!(!p.manques.is_empty() && p.salaries.len() == 1);
    // Les rubriques sans code proposé se saisissent.
    let codes: Vec<CodeDsnDto> = p
        .manques
        .iter()
        .filter_map(|m| m.quoi.split("(rubrique ").nth(1))
        .map(|x| CodeDsnDto {
            rubrique: x.trim_end_matches(')').into(),
            code: "999".into(),
            famille: "urssaf".into(),
        })
        .collect();
    let parametres = ParametresDsnDto {
        employeur_id: c.employeur,
        voie: "1 rue de l'Essai".into(),
        code_postal: "75001".into(),
        localite: "PARIS".into(),
        contact_civilite: "02".into(),
        contact_nom: "Contact Essai".into(),
        contact_courriel: "contact@example.org".into(),
        code_apen: "8531Z".into(),
        urssaf: "78861779300013".into(),
        retraite: "78861779300013".into(),
        prevoyance: "P0000".into(),
        mutuelle: "P0001".into(),
        codes,
        ..Default::default()
    };
    ent.dsn_parametrer_a(etab, gest, SEC, &parametres)
        .await
        .unwrap();
    let saisie = SalarieDsnDto {
        salarie_id: salarie,
        date_naissance: Some(NaiveDate::from_ymd_opt(1990, 1, 15).unwrap()),
        lieu_naissance: "PARIS".into(),
        voie: "2 rue de l'Essai".into(),
        code_postal: "75001".into(),
        localite: "PARIS".into(),
        statut_conventionnel: "05".into(),
        statut_retraite: "04".into(),
        pcs: "422a".into(),
        libelle_emploi: "Enseignante".into(),
        ..Default::default()
    };
    ent.dsn_salarie_saisir_a(etab, gest, SEC, &saisie)
        .await
        .unwrap();
    let relu = ent
        .dsn_preparer_a(etab, gest, SEC, c.employeur, 2026, 10)
        .await
        .unwrap();
    assert_eq!(relu.parametres.localite, "PARIS");
    assert_eq!(relu.salaries[0].pcs, "422a");

    let produite = ent
        .dsn_generer_a(etab, gest, SEC, &corps, t(11, 10))
        .await
        .unwrap();
    assert!(produite.manques.is_empty(), "{:?}", produite.manques);
    let id = produite.dsn.expect("DSN enregistrée").id;
    let vues = ent.dsn_anomalies_a(etab, gest, SEC, id).await.unwrap();
    assert_eq!(vues.len(), produite.anomalies.len());
    let (nom, octets) = ent.dsn_fichier_a(etab, gest, SEC, id).await.unwrap();
    assert_eq!(nom, "dsn-2026-10-mensuelle.dsn");
    let texte: String = octets.iter().map(|o| char::from(*o)).collect();
    assert!(
        texte.contains("S21.G00.30") && texte.contains("FONTAINE") || texte.contains("Fontaine")
    );
    // Le fichier porte l'impôt et le NIR : le dépôt seul ne l'ouvre pas ; un autre établissement non plus.
    interdit(ent.dsn_fichier_a(etab, valid, COMPTA, id).await);
    assert!(ent
        .dsn_fichier_a(Uuid::new_v4(), gest, SEC, id)
        .await
        .is_err());
    let (scelles, lectures): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM ent_dsn_fichier WHERE declaration_id = $1 AND contenu_chiffre LIKE 'enc:v1:%'), \
                (SELECT count(*) FROM ent_dsn_telechargement WHERE declaration_id = $1 AND acteur_user_id = $2)",
    )
    .bind(id)
    .bind(gest)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((scelles, lectures), (1, 1));

    // Non déposée : elle se régénère, l'ancienne est abandonnée.
    let seconde = ent
        .dsn_generer_a(etab, gest, SEC, &corps, t(11, 11))
        .await
        .unwrap();
    assert_ne!(seconde.dsn.unwrap().id, id);
    let etat: String = sqlx::query_scalar("SELECT etat FROM ent_dsn_declaration WHERE id = $1")
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(etat, "abandonnee");

    // Signalement : le motif manquant est demandé, puis la fin de contrat est produite.
    let mut signal = SignalementDsnBody {
        salarie_id: salarie,
        nature: "fin_contrat".into(),
        date_evenement: Some(jour(12, 31)),
        ..Default::default()
    };
    let r = ent
        .dsn_signaler_a(etab, gest, SEC, &signal, t(12, 9))
        .await
        .unwrap();
    assert!(
        r.dsn.is_none()
            && r.manques
                .iter()
                .any(|m| m.quoi.contains("motif de rupture"))
    );
    signal.motif = "031".into();
    let r = ent
        .dsn_signaler_a(etab, gest, SEC, &signal, t(12, 9))
        .await
        .unwrap();
    assert!(r.dsn.is_some(), "{:?}", r.manques);
}
