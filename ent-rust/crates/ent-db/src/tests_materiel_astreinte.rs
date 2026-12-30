//! Socle 44 (migration 7480) : astreinte technique.
//! Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::materiel_astreinte::{hors_horaires, Reglages, SemaineSaisie};
use crate::materiel_m1::InterventionSaisie;
use crate::tests_voyages_v0a::{agent_de, Cadre};
use crate::tests_voyages_v0d::cadre;
use chrono::{Duration, NaiveDate, NaiveTime, Utc};
use ent_auth::Role;
use uuid::Uuid;

#[test]
fn horaires_de_service() {
    let h = |a, b| NaiveTime::from_hms_opt(a, b, 0).unwrap();
    let le = |j, a| {
        NaiveDate::from_ymd_opt(2026, 9, j)
            .unwrap()
            .and_time(h(a, 0))
    };
    assert!(!hors_horaires(le(14, 10), h(7, 30), h(18, 0)));
    assert!(hors_horaires(le(14, 20), h(7, 30), h(18, 0)));
    assert!(hors_horaires(le(12, 10), h(7, 30), h(18, 0)), "samedi");
}

fn fuite() -> InterventionSaisie {
    InterventionSaisie {
        bien_id: None,
        lieu_libelle: Some("Gymnase".into()),
        nature: "securite".into(),
        urgence: Some("haute".into()),
        description: "Fuite d'eau près de Zébulon".into(),
    }
}

/// Astreinte active, toujours « hors horaires », agent = le professeur du cadre.
async fn astreinte(c: &Cadre) -> Uuid {
    let dir = c.a(c.dir, Role::Direction);
    c.ent
        .materiel_astreinte_reglages_definir(
            &dir,
            Reglages {
                astreinte: true,
                heure_debut: NaiveTime::MIN,
                heure_fin: NaiveTime::MIN,
                ..Reglages::default()
            },
        )
        .await
        .unwrap();
    agent_de(&c.ent, c.etab, c.prof).await
}

async fn corps_envoyes(c: &Cadre, user: Uuid) -> Vec<String> {
    sqlx::query_scalar("SELECT corps FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND kind = 'ressources.alerte_securite'")
        .bind(c.etab)
        .bind(user)
        .fetch_all(c.ent.pool_verif())
        .await
        .unwrap()
}

#[tokio::test]
async fn astreinte_relais_apres_delai_et_message_sans_nom() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    let agent = astreinte(&c).await;
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();
    c.ent
        .materiel_astreinte_declarer(
            &dir,
            SemaineSaisie {
                agent_id: agent,
                debut: jour - Duration::days(1),
                fin: jour + Duration::days(5),
                telephone_service: None,
                remplacer: false,
            },
        )
        .await
        .unwrap();
    let i = c
        .ent
        .materiel_intervention_ouvrir(&prof, fuite())
        .await
        .unwrap();
    let t0 = Utc::now();
    c.ent
        .materiel_astreinte_alerter(c.etab, i.id, t0)
        .await
        .unwrap();
    let recus = corps_envoyes(&c, c.prof).await;
    assert_eq!(recus.len(), 1);
    assert!(recus[0].contains("Gymnase") && !recus[0].contains("Zébulon"));
    assert_eq!(
        c.ent
            .materiel_astreinte_relais(c.etab, t0 + Duration::minutes(10))
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        c.ent
            .materiel_astreinte_relais(c.etab, t0 + Duration::minutes(16))
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        c.ent
            .materiel_astreinte_relais(c.etab, t0 + Duration::minutes(30))
            .await
            .unwrap(),
        0
    );
    assert!(corps_envoyes(&c, c.dir)
        .await
        .iter()
        .any(|x| x.contains("112")));
}

#[tokio::test]
async fn accuse_arrete_le_relais() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    let agent = astreinte(&c).await;
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();
    c.ent
        .materiel_astreinte_declarer(
            &dir,
            SemaineSaisie {
                agent_id: agent,
                debut: jour - Duration::days(1),
                fin: jour + Duration::days(5),
                telephone_service: None,
                remplacer: false,
            },
        )
        .await
        .unwrap();
    let i = c
        .ent
        .materiel_intervention_ouvrir(&prof, fuite())
        .await
        .unwrap();
    let t0 = Utc::now();
    c.ent
        .materiel_astreinte_alerter(c.etab, i.id, t0)
        .await
        .unwrap();
    assert!(c
        .ent
        .materiel_astreinte_accuser(&c.a(c.prof2, Role::Prof), i.id)
        .await
        .is_err());
    c.ent.materiel_astreinte_accuser(&prof, i.id).await.unwrap();
    assert_eq!(
        c.ent
            .materiel_astreinte_relais(c.etab, t0 + Duration::minutes(30))
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn numero_d_astreinte_visible_la_semaine_seulement() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let agent = astreinte(&c).await;
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();
    let semaine = |debut: i64| SemaineSaisie {
        agent_id: agent,
        debut: jour + Duration::days(debut),
        fin: jour + Duration::days(debut + 6),
        telephone_service: Some("0600000000".into()),
        remplacer: false,
    };
    c.ent
        .materiel_astreinte_declarer(&dir, semaine(0))
        .await
        .unwrap();
    c.ent
        .materiel_astreinte_declarer(&dir, semaine(14))
        .await
        .unwrap();
    assert!(
        c.ent
            .materiel_astreinte_declarer(&dir, semaine(3))
            .await
            .is_err(),
        "chevauchement"
    );
    let l = c.ent.materiel_astreintes(&dir).await.unwrap();
    assert_eq!(l[0].telephone.as_deref(), Some("0600000000"));
    assert!(l[1].telephone.is_none() && !l[1].sans_numero);
    // Le SMS d'alerte part au numéro de service de la semaine en cours ; les autres messages au numéro du compte.
    let mut t = c.ent.pool().acquire().await.unwrap();
    let alerte = crate::notifications::contacts_envoi(
        &mut t,
        c.etab,
        c.prof,
        crate::materiel_astreinte::KIND_ALERTE,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(alerte.telephone.as_deref(), Some("0600000000"));
    let autre = crate::notifications::contacts_envoi(&mut t, c.etab, c.prof, "autre")
        .await
        .unwrap()
        .unwrap();
    assert_ne!(autre.telephone.as_deref(), Some("0600000000"));
}

#[tokio::test]
async fn reglages_la_direction_seule_sauf_numeros_utiles() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let sec = c.a(c.sec, Role::Administratif);
    let ouvert = Reglages {
        astreinte: true,
        ..Reglages::default()
    };
    assert!(c
        .ent
        .materiel_astreinte_reglages_definir(&sec, ouvert.clone())
        .await
        .is_err());
    let numeros = Reglages {
        numeros_utiles: Some("Plombier 0100000000".into()),
        ..Reglages::default()
    };
    c.ent
        .materiel_astreinte_reglages_definir(&sec, numeros)
        .await
        .unwrap();
    let r = c
        .ent
        .materiel_astreinte_reglages_definir(&dir, ouvert)
        .await
        .unwrap();
    assert!(r.astreinte);
    assert!(c
        .ent
        .materiel_astreinte_reglages(&c.a(c.prof, Role::Prof))
        .await
        .is_err());
}

#[tokio::test]
async fn accuse_introuvable_hors_etablissement() {
    let Some(c) = cadre().await else { return };
    let Some(autre) = cadre().await else { return };
    let i = c
        .ent
        .materiel_intervention_ouvrir(&c.a(c.prof, Role::Prof), fuite())
        .await
        .unwrap();
    assert!(autre
        .ent
        .materiel_astreinte_accuser(&autre.a(autre.dir, Role::Direction), i.id)
        .await
        .is_err());
}
