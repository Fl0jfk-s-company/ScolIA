//! Socle 8, lot N12 (personnels) : indisponibilité d'un personnel (absence, pause), suivi d'un élève (durée bornée, unicité,
//! natures, renouvellement) et indicateurs de charge agrégés. Les instants sont fixés dans chaque test. Sans
//! `ENT_DATABASE_URL`, les scénarios sont ignorés.

use super::*;
use crate::ntf::catalogue::{ABSENCE_CONSTATEE, RETARD_CONSTATE};
use crate::ntf::personnels::*;
use crate::tenant_tx::TenantTx;
use crate::tests_notifications_n1::labo;
use chrono::{DateTime, Duration, TimeZone, Utc};
use uuid::Uuid;

fn midi() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 14, 11, 0, 0).unwrap()
}

/// (agent, personne) du compte donné, créés au besoin.
async fn agent_de(ent: &PgEnt, etab: Uuid, compte: Uuid) -> (Uuid, Uuid) {
    let personne: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(compte)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let existant: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM ent_agent WHERE etablissement_id = $1 AND personne_id = $2",
    )
    .bind(etab)
    .bind(personne)
    .fetch_optional(ent.pool_verif())
    .await
    .unwrap();
    let agent = match existant {
        Some(a) => a,
        None => {
            let id = Uuid::new_v4();
            sqlx::query("INSERT INTO ent_agent (id, etablissement_id, personne_id, source) VALUES ($1, $2, $3, 'saisie')")
                .bind(id)
                .bind(etab)
                .bind(personne)
                .execute(ent.pool_verif())
                .await
                .unwrap();
            id
        }
    };
    (agent, personne)
}

async fn absence(
    ent: &PgEnt,
    etab: Uuid,
    agent: Uuid,
    user: Uuid,
    etat: &str,
    debut: DateTime<Utc>,
    fin: DateTime<Utc>,
) {
    sqlx::query(
        "INSERT INTO ent_absp_absence (id, etablissement_id, agent_id, cause, etat, debut, fin, saisie_par_user_id, saisie_canal)
         VALUES (gen_random_uuid(), $1, $2, 'rh', $3, $4, $5, $6, 'agent')",
    )
    .bind(etab)
    .bind(agent)
    .bind(etat)
    .bind(debut)
    .bind(fin)
    .bind(user)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

/// Une absence validée en cours rend le personnel indisponible jusqu'à sa fin ; un simple signalement, une absence passée ou
/// future, une personne qui n'est pas agent : disponible. La pause choisie par l'agent court jusqu'à la fin du jour indiqué.
#[tokio::test]
async fn n12_indisponibilite_d_un_personnel() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (agent, personne) = agent_de(&ent, etab, cast.prof.user_id).await;
    let mut tx = TenantTx::begin(ent.pool(), etab).await.unwrap();
    assert_eq!(
        indisponible_jusqua(&mut tx, etab, personne, "Europe/Paris", midi())
            .await
            .unwrap(),
        None
    );
    tx.commit().await.unwrap();

    absence(
        &ent,
        etab,
        agent,
        cast.prof.user_id,
        "signalee",
        midi() - Duration::days(1),
        midi() + Duration::days(3),
    )
    .await;
    absence(
        &ent,
        etab,
        agent,
        cast.prof.user_id,
        "validee",
        midi() - Duration::days(20),
        midi() - Duration::days(10),
    )
    .await;
    absence(
        &ent,
        etab,
        agent,
        cast.prof.user_id,
        "validee",
        midi() + Duration::days(10),
        midi() + Duration::days(12),
    )
    .await;
    let mut tx = TenantTx::begin(ent.pool(), etab).await.unwrap();
    assert_eq!(
        indisponible_jusqua(&mut tx, etab, personne, "Europe/Paris", midi())
            .await
            .unwrap(),
        None,
        "signalement, passé et futur ne comptent pas"
    );
    tx.commit().await.unwrap();

    let fin = midi() + Duration::days(2);
    absence(
        &ent,
        etab,
        agent,
        cast.prof.user_id,
        "validee",
        midi() - Duration::hours(3),
        fin,
    )
    .await;
    let mut tx = TenantTx::begin(ent.pool(), etab).await.unwrap();
    assert_eq!(
        indisponible_jusqua(&mut tx, etab, personne, "Europe/Paris", midi())
            .await
            .unwrap(),
        Some(fin)
    );
    // Un compte de famille n'est pas un agent.
    let (_, parent) = (0, {
        sqlx::query_scalar::<_, Uuid>(
            "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(cast.parent_lea.user_id)
        .fetch_one(&mut *tx)
        .await
        .unwrap()
    });
    assert_eq!(
        indisponible_jusqua(&mut tx, etab, parent, "Europe/Paris", midi())
            .await
            .unwrap(),
        None
    );
    tx.commit().await.unwrap();

    // Pause choisie par l'agent jusqu'au 20 décembre : fin à minuit locale (23 h UTC le 20 en hiver).
    sqlx::query(
        "UPDATE ent_agent SET notifications_en_pause_jusqu_au = DATE '2026-12-20' WHERE id = $1",
    )
    .bind(agent)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let mut tx = TenantTx::begin(ent.pool(), etab).await.unwrap();
    assert_eq!(
        indisponible_jusqua(&mut tx, etab, personne, "Europe/Paris", midi())
            .await
            .unwrap(),
        Some(Utc.with_ymd_and_hms(2026, 12, 20, 23, 0, 0).unwrap()),
        "la pause couvre tout le jour indiqué, en heure de l'établissement"
    );
    tx.commit().await.unwrap();
}

/// Suivi d'un élève (NTF-153) : durée bornée à trois mois, un seul suivi en cours, natures du catalogue, renouvellement qui clôt
/// le précédent, fin anticipée ; chacun ne voit que ses suivis.
#[tokio::test]
async fn n12_suivre_un_eleve() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, eleve) = (cast.etablissement_id, cast.eleve_lea_id);
    let (agent, personne) = agent_de(&ent, etab, cast.cpe.user_id).await;
    let (_, autre) = agent_de(&ent, etab, cast.prof.user_id).await;
    let mut tx = TenantTx::begin(ent.pool(), etab).await.unwrap();
    let n = [ABSENCE_CONSTATEE.code];
    assert!(matches!(
        ouvrir_suivi(&mut tx, etab, agent, eleve, &n, 94, None, midi()).await,
        Err(RefusSuivi::DureeInvalide)
    ));
    assert!(matches!(
        ouvrir_suivi(
            &mut tx,
            etab,
            agent,
            eleve,
            &["texte libre"],
            30,
            None,
            midi()
        )
        .await,
        Err(RefusSuivi::NatureInconnue)
    ));
    assert!(matches!(
        ouvrir_suivi(&mut tx, etab, Uuid::new_v4(), eleve, &n, 30, None, midi()).await,
        Err(RefusSuivi::Introuvable)
    ));
    let s = ouvrir_suivi(
        &mut tx,
        etab,
        agent,
        eleve,
        &n,
        30,
        Some(cast.cpe.user_id),
        midi(),
    )
    .await
    .expect("suivi");
    assert!(
        matches!(
            ouvrir_suivi(&mut tx, etab, agent, eleve, &n, 30, None, midi()).await,
            Err(RefusSuivi::DejaSuivi)
        ),
        "un seul suivi en cours"
    );
    // Seules les absences constatées sont suivies : un retard ne désigne personne.
    assert_eq!(
        suivis_de_l_eleve(&mut tx, etab, eleve, ABSENCE_CONSTATEE.code, midi())
            .await
            .unwrap(),
        vec![personne]
    );
    assert!(
        suivis_de_l_eleve(&mut tx, etab, eleve, RETARD_CONSTATE.code, midi())
            .await
            .unwrap()
            .is_empty()
    );
    assert!(
        suivis_de_l_eleve(
            &mut tx,
            etab,
            eleve,
            ABSENCE_CONSTATEE.code,
            midi() + Duration::days(31)
        )
        .await
        .unwrap()
        .is_empty(),
        "échu"
    );
    assert_eq!(
        mes_suivis(&mut tx, etab, personne, midi())
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        mes_suivis(&mut tx, etab, autre, midi())
            .await
            .unwrap()
            .is_empty(),
        "jamais les suivis des autres"
    );

    // Renouvellement : le précédent est clos, le nouveau garde les natures.
    let r = renouveler_suivi(&mut tx, etab, s, 60, None, midi() + Duration::days(29))
        .await
        .expect("renouvelé");
    assert_ne!(r, s);
    assert!(
        matches!(
            renouveler_suivi(&mut tx, etab, s, 60, None, midi()).await,
            Err(RefusSuivi::Introuvable)
        ),
        "le précédent est clos"
    );
    assert_eq!(
        suivis_de_l_eleve(
            &mut tx,
            etab,
            eleve,
            ABSENCE_CONSTATEE.code,
            midi() + Duration::days(40)
        )
        .await
        .unwrap(),
        vec![personne]
    );
    assert!(suivis_de_l_eleve(
        &mut tx,
        etab,
        eleve,
        RETARD_CONSTATE.code,
        midi() + Duration::days(40)
    )
    .await
    .unwrap()
    .is_empty());
    assert!(
        terminer_suivi(&mut tx, etab, r, midi() + Duration::days(41))
            .await
            .unwrap()
    );
    assert!(
        !terminer_suivi(&mut tx, etab, r, midi() + Duration::days(42))
            .await
            .unwrap()
    );
    assert!(suivis_de_l_eleve(
        &mut tx,
        etab,
        eleve,
        ABSENCE_CONSTATEE.code,
        midi() + Duration::days(43)
    )
    .await
    .unwrap()
    .is_empty());
    // Un nouveau suivi est de nouveau possible, sans nature = toutes.
    let t = ouvrir_suivi(
        &mut tx,
        etab,
        agent,
        eleve,
        &[],
        10,
        None,
        midi() + Duration::days(44),
    )
    .await
    .expect("nouveau");
    assert!(!suivis_de_l_eleve(
        &mut tx,
        etab,
        eleve,
        RETARD_CONSTATE.code,
        midi() + Duration::days(45)
    )
    .await
    .unwrap()
    .is_empty());
    let _ = t;
    tx.commit().await.unwrap();
    // Le suivi n'est visible que par l'établissement : pas de ligne chez un autre.
    let ailleurs: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_ntf_suivi_eleve WHERE etablissement_id <> $1 AND id = $2",
    )
    .bind(etab)
    .bind(s)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(ailleurs, 0);
}

/// Indicateurs de charge (NTF-155) : un groupe de moins de trois personnes n'est jamais publié.
#[tokio::test]
async fn n12_charge_agregee_jamais_nominative() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let mut tx = TenantTx::begin(ent.pool(), etab).await.unwrap();
    let v = charge_par_groupe(&mut tx, etab, midi() - Duration::days(7), midi())
        .await
        .unwrap();
    assert!(v.iter().all(|g| g.personnes >= CHARGE_GROUPE_MIN), "{v:?}");
    tx.commit().await.unwrap();
}
