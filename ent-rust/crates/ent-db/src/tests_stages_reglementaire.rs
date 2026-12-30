//! Socle 39, lot ST2 : contrôles réglementaires complets contre la base locale de labo. Sans
//! `ENT_DATABASE_URL`, les scénarios sont ignorés. Les règles elles-mêmes sont testées en table de cas
//! dans `domain-eleve::stage_reglementaire`.

use super::*;
use crate::tests_stages_st1b::*;
use ent_types::stages::*;
use ent_types::stages_reglementaire::*;

fn statut<'a>(s: &'a StageDto, code: &str) -> Option<&'a str> {
    s.exigences
        .iter()
        .find(|e| e.code == code)
        .map(|e| e.statut.as_str())
}

fn a_le_controle(s: &StageDto, code: &str) -> bool {
    s.controles.iter().any(|c| c.code == code)
}

/// Travaux réglementés : dérogations et avis exigés ; le professeur et le secrétariat ne franchissent
/// pas les droits de la direction et de l'infirmerie.
#[tokio::test]
async fn st2_travaux_reglementes_aptitude_et_roles_refuses() {
    let Some((ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (adm, dir, prof) = (
        cast.administratif.user_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    let inf = cast.infirmieres[0].user_id;
    let dec = decor(&ent, &cast, &pool, true).await;
    // Léa a 16 ans pendant le stage.
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SELECT set_config('ent.identite_projection', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_eleve SET date_naissance = DATE '2082-03-10' WHERE id = $1")
        .bind(cast.eleve_lea_id)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();

    let s = ent
        .creer_dossier_stage_for_actor(etab, adm, "administratif", corps_creation(&cast, &dec))
        .await
        .unwrap();
    let mut fiche = corps_fiche(s.version, &dec);
    fiche.travaux_reglementes = true;
    let s = ent
        .modifier_dossier_stage_for_actor(etab, adm, "administratif", s.id, fiche)
        .await
        .unwrap();
    // L'observation interdit tout travail réglementé (D331-9).
    assert!(
        a_le_controle(&s, "travaux_observation"),
        "{:?}",
        s.controles
    );
    assert!(!s.soumission_possible);

    // Hors observation : le régime complet s'applique.
    sqlx::query("UPDATE ent_stage SET dispositif_code = 'stage_individuel', periode_id = NULL WHERE id = $1")
        .bind(s.id)
        .execute(&pool)
        .await
        .unwrap();
    let s = ent
        .dossier_stage_for_actor(etab, adm, "administratif", s.id)
        .await
        .unwrap();
    for code in [
        "derogation_etablissement",
        "derogation_organisme",
        "aptitude",
    ] {
        assert!(a_le_controle(&s, code), "{code} : {:?}", s.controles);
    }
    assert_eq!(statut(&s, "aptitude"), Some("attendue"));
    assert!(!s.soumission_possible);

    // Droits : ni le professeur, ni le secrétariat ne déclarent pour l'établissement ou n'autorisent la nuit.
    let declaration = DeclarerDerogationBody {
        declaree_le: d(2026, 9, 1),
        formations: "CAP électricien".into(),
        lieux: "Atelier".into(),
        reference: None,
    };
    for (u, role) in [(prof, "prof"), (adm, "administratif")] {
        let r = ent
            .declarer_derogation_stage_for_actor(etab, u, role, declaration.clone())
            .await;
        assert!(matches!(r, Err(EntDbError::Forbidden)), "{role} : {r:?}");
        let r = ent
            .autoriser_nuit_stage_for_actor(etab, u, role, s.id, VersionBody { version: s.version })
            .await;
        assert!(matches!(r, Err(EntDbError::Forbidden)), "{role} : {r:?}");
    }
    ent.declarer_derogation_stage_for_actor(etab, dir, "direction", declaration)
        .await
        .unwrap();

    // Avis : demandé par le secrétariat, rendu par l'infirmerie seule.
    let r = ent
        .demander_aptitude_stage_for_actor(etab, adm, "administratif", s.id)
        .await
        .unwrap();
    let demande = r.aptitudes[0].id;
    for (u, role) in [(adm, "administratif"), (prof, "prof"), (dir, "direction")] {
        let r = ent
            .rendre_aptitude_stage_for_actor(
                etab,
                u,
                role,
                demande,
                RendreAptitudeBody { avis: "oui".into() },
            )
            .await;
        assert!(matches!(r, Err(EntDbError::Forbidden)), "{role} : {r:?}");
    }
    let a_rendre = ent
        .aptitudes_a_rendre_stage_for_actor(etab, inf, "infirmerie")
        .await
        .unwrap();
    assert!(a_rendre.iter().any(|a| a.id == demande));
    ent.rendre_aptitude_stage_for_actor(
        etab,
        inf,
        "infirmerie",
        demande,
        RendreAptitudeBody { avis: "oui".into() },
    )
    .await
    .unwrap();

    // Les dates du stage de labo sont lointaines : les pièces sont redatées pour le couvrir.
    sqlx::query("UPDATE ent_stage_derogation_etab SET declaree_le = DATE '2098-01-10' WHERE etablissement_id = $1")
        .bind(etab)
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE ent_stage_aptitude SET rendu_le = DATE '2098-09-01', valide_jusqu_au = DATE '2099-08-31' WHERE id = $1",
    )
    .bind(demande)
    .execute(&pool)
    .await
    .unwrap();
    let reglement = ent
        .modifier_reglement_stage_for_actor(
            etab,
            adm,
            "administratif",
            s.id,
            ModifierReglementBody {
                version: s.version,
                travaux_description: Some("Tableau électrique".into()),
                habilitation_requise: true,
                ..Default::default()
            },
        )
        .await
        .unwrap();
    sqlx::query("UPDATE ent_stage_reglement SET derogation_organisme_le = DATE '2098-02-01' WHERE stage_id = $1")
        .bind(s.id)
        .execute(&pool)
        .await
        .unwrap();
    let s = ent
        .dossier_stage_for_actor(etab, adm, "administratif", s.id)
        .await
        .unwrap();
    for code in [
        "derogation_etablissement",
        "derogation_organisme",
        "aptitude",
    ] {
        assert_eq!(
            statut(&s, code),
            Some("remplie"),
            "{code} : {:?}",
            s.controles
        );
    }
    assert_eq!(statut(&s, "habilitation_electrique"), Some("bloquante"));
    assert_eq!(reglement.version, s.version);
    ent.ajouter_habilitation_stage_for_actor(
        etab,
        adm,
        "administratif",
        s.id,
        AjouterHabilitationBody {
            titre: "B1V".into(),
            delivree_le: d(2026, 9, 1),
            valide_jusqu_au: None,
            carnet_formation: true,
            copie_reference: None,
        },
    )
    .await
    .unwrap();
    let s = ent
        .dossier_stage_for_actor(etab, adm, "administratif", s.id)
        .await
        .unwrap();
    assert_eq!(statut(&s, "habilitation_electrique"), Some("remplie"));

    // Une exigence légale ne se déroge jamais.
    let r = ent
        .deroger_exigence_stage_for_actor(
            etab,
            dir,
            "direction",
            s.id,
            DerogerExigenceBody {
                code: "aptitude".into(),
                motif: "urgence".into(),
            },
        )
        .await;
    assert!(matches!(r, Err(EntDbError::Refus(_, _))), "{r:?}");

    // Parapheur : le professeur n'y accède pas.
    let r = ent.parapheur_stage_for_actor(etab, prof, "prof").await;
    assert!(matches!(r, Err(EntDbError::Forbidden)), "{r:?}");
}

/// Gratification au-delà de 44 jours : sans clause, le dossier ne se soumet pas ; les quotas n'alertent que.
#[tokio::test]
async fn st2_gratification_plafond_et_quotas() {
    let Some((ent, cast, pool)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (adm, dir) = (cast.administratif.user_id, cast.direction.user_id);
    let dec = decor(&ent, &cast, &pool, true).await;
    ent.activer_dispositif_stage_for_actor(etab, dir, "direction", "stage_individuel", true)
        .await
        .unwrap();
    let (du, au) = (d(2098, 9, 1), d(2098, 11, 28));
    let mut corps = corps_creation(&cast, &dec);
    corps.periode_id = None;
    corps.dispositif_code = Some("stage_individuel".into());
    corps.entreprise_id = Some(dec.organisme);
    corps.referent_personne_id = Some(dec.referent);
    corps.du = Some(du);
    corps.au = Some(au);
    let s = ent
        .creer_dossier_stage_for_actor(etab, adm, "administratif", corps)
        .await
        .unwrap();
    let s = ent
        .definir_horaires_stage_for_actor(
            etab,
            adm,
            "administratif",
            s.id,
            DefinirHorairesBody {
                version: s.version,
                semaine_type: semaine(vec![plage(9, 12), plage(13, 17)]),
                exceptions: du
                    .iter_days()
                    .take_while(|j| *j <= au)
                    .filter(|j| domain_eleve::stage_dossier::est_ferie(*j))
                    .map(|jour| ExceptionHoraireDto {
                        jour,
                        plages: vec![],
                    })
                    .collect(),
            },
        )
        .await
        .unwrap();
    assert!(
        a_le_controle(&s, "gratification_sans_clause"),
        "{:?}",
        s.controles
    );
    assert_eq!(statut(&s, "gratification"), Some("bloquante"));
    assert!(!s.soumission_possible);
    assert!(!a_le_controle(&s, "quota_referent"), "aucun quota fixé");

    let r = ent
        .modifier_reglement_stage_for_actor(
            etab,
            adm,
            "administratif",
            s.id,
            ModifierReglementBody {
                version: s.version,
                gratification_horaire_centimes: Some(450),
                ..Default::default()
            },
        )
        .await
        .unwrap();
    let s = ent
        .dossier_stage_for_actor(etab, adm, "administratif", s.id)
        .await
        .unwrap();
    assert_eq!(r.version, s.version);
    assert_eq!(statut(&s, "gratification"), Some("remplie"));
    assert!(!a_le_controle(&s, "plafond_six_mois"));

    // Le minimum est daté : référence de 2027, puis version de l'établissement ; seule la direction l'ajoute.
    let mini = |depuis, montant| NouvelleGratificationBody {
        depuis,
        horaire_min_centimes: montant,
        source: "Arrêté d'essai".into(),
    };
    assert!(matches!(
        ent.ajouter_gratification_minimale_stage_for_actor(
            etab,
            adm,
            "administratif",
            mini(du, 500)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    let l = ent
        .gratifications_minimales_stage_for_actor(etab, adm, "administratif")
        .await
        .unwrap();
    let ligne = |a: i32| {
        l.iter()
            .find(|g| g.depuis == d(a, 1, 1))
            .map(|g| (g.version, g.horaire_min_centimes))
    };
    assert_eq!(
        (ligne(2024), ligne(2026), ligne(2027)),
        (Some((0, 435)), Some((0, 450)), Some((0, 450)))
    );
    assert_eq!(l.iter().filter(|g| g.en_vigueur).count(), 1);
    // Une hausse pendant le stage alerte ; un minimum supérieur dès le premier jour bloque.
    ent.ajouter_gratification_minimale_stage_for_actor(
        etab,
        dir,
        "direction",
        mini(d(2098, 11, 1), 480),
    )
    .await
    .unwrap();
    let s = ent
        .dossier_stage_for_actor(etab, adm, "administratif", s.id)
        .await
        .unwrap();
    assert!(
        a_le_controle(&s, "gratification_hausse"),
        "{:?}",
        s.controles
    );
    assert_eq!(statut(&s, "gratification"), Some("remplie"));
    ent.ajouter_gratification_minimale_stage_for_actor(etab, dir, "direction", mini(du, 460))
        .await
        .unwrap();
    let s = ent
        .dossier_stage_for_actor(etab, adm, "administratif", s.id)
        .await
        .unwrap();
    assert!(
        a_le_controle(&s, "gratification_sous_minimum"),
        "{:?}",
        s.controles
    );
    // Corrigée à la même date, la dernière version l'emporte.
    ent.ajouter_gratification_minimale_stage_for_actor(etab, dir, "direction", mini(du, 450))
        .await
        .unwrap();
    let s = ent
        .dossier_stage_for_actor(etab, adm, "administratif", s.id)
        .await
        .unwrap();
    assert_eq!(statut(&s, "gratification"), Some("remplie"));

    // Quota atteint : un second élève chez le même référent déclenche une alerte, jamais un blocage.
    ent.modifier_parametres_stage_for_actor(
        etab,
        dir,
        "direction",
        ModifierParametresStageBody {
            version: Some(
                ent.parametres_stage_for_actor(etab, dir, "direction")
                    .await
                    .unwrap()
                    .version,
            ),
            max_stagiaires_referent: Some(Some(1)),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let mut autre = corps_creation(&cast, &dec);
    autre.eleve_id = cast.eleve_tom_id;
    autre.periode_id = None;
    autre.dispositif_code = Some("stage_individuel".into());
    autre.referent_personne_id = Some(dec.referent);
    autre.du = Some(du);
    autre.au = Some(au);
    ent.creer_dossier_stage_for_actor(etab, adm, "administratif", autre)
        .await
        .unwrap();
    let s = ent
        .dossier_stage_for_actor(etab, adm, "administratif", s.id)
        .await
        .unwrap();
    let quota = s
        .controles
        .iter()
        .find(|c| c.code == "quota_referent")
        .expect("alerte de quota");
    assert_eq!(quota.niveau, "alerte");
}
