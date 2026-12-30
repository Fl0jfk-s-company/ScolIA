//! Socle 22, lot C0 « correctifs urgents » : tests d'attaque et de parcours contre la base locale de test
//! (feature `labo`). Sans `ENT_DATABASE_URL`, scénarios ignorés.
//!
//! CD1 journal des écrasements, CD2 bilan visible seulement avec le bulletin publié de la dernière période,
//! CD4 droit dédié aux référentiels. (CD3, route du livret fermée en 410, est testé dans `ent-api` ; CD5, la graine
//! réservée au labo, est une garde de compilation : `seed_competences_socle` n'existe pas hors feature `labo`.)

use super::*;
use crate::tests_evaluations::{devoir, labo, monde, r, statut, GrilleHistorique, Monde};
use domain_eleve::{CreerCompetenceItem, EvaluerCompetence};
use ent_types::evaluations::*;
use sqlx::Row;
use uuid::Uuid;

async fn un_item(ent: &PgEnt, etab: Uuid) -> Uuid {
    let code = format!("C{}", &Uuid::new_v4().simple().to_string()[..6]);
    ent.creer_competence_item_for_actor(
        "direction",
        CreerCompetenceItem {
            etablissement_id: etab,
            domaine: "D1".into(),
            code,
            libelle: "Comprendre et s'exprimer à l'oral".into(),
            ordre: Some(0),
        },
    )
    .await
    .unwrap()
    .id
}

fn evaluer(
    m: &Monde,
    item: Uuid,
    niveau: &str,
    commentaire: Option<&str>,
    auteur: Uuid,
) -> EvaluerCompetence {
    EvaluerCompetence {
        etablissement_id: m.etab,
        eleve_id: m.eleves[0],
        item_id: item,
        periode_id: m.periode,
        niveau: niveau.into(),
        commentaire: commentaire.map(str::to_string),
        actor_user_id: auteur,
    }
}

#[tokio::test]
async fn reevaluer_garde_l_ancienne_valeur_au_journal_en_ajout_seul() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, a, prof) = (m.etab, m.eleves[0], cast.prof.user_id);
    let item = un_item(&ent, etab).await;

    ent.evaluer_competence_for_actor(
        "prof",
        evaluer(&m, item, "fragile", Some("À consolider."), prof),
    )
    .await
    .unwrap();
    let journal = |ent: &PgEnt| {
        let (pool, ids) = (ent.pool_verif().clone(), (etab, a, item));
        async move {
            sqlx::query(
                "SELECT niveau, commentaire, auteur_user_id, remplace_par_user_id
                   FROM ent_competence_evaluation_journal
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND item_id = $3 ORDER BY remplace_le, niveau",
            )
            .bind(ids.0)
            .bind(ids.1)
            .bind(ids.2)
            .fetch_all(&pool)
            .await
            .unwrap()
        }
    };
    assert!(
        journal(&ent).await.is_empty(),
        "première saisie : rien à conserver"
    );

    // La direction ré-évalue : l'ancien niveau, son commentaire et son auteur sont conservés.
    let dir = cast.direction.user_id;
    ent.evaluer_competence_for_actor(
        "direction",
        evaluer(&m, item, "satisfaisante", Some("Progrès net."), dir),
    )
    .await
    .unwrap();
    let lignes = journal(&ent).await;
    assert_eq!(lignes.len(), 1, "un écrasement = une ligne");
    assert_eq!(lignes[0].get::<String, _>("niveau"), "fragile");
    assert_eq!(
        lignes[0].get::<Option<String>, _>("commentaire").as_deref(),
        Some("À consolider.")
    );
    assert_eq!(
        lignes[0].get::<Uuid, _>("auteur_user_id"),
        prof,
        "l'auteur d'origine est conservé"
    );
    assert_eq!(
        lignes[0].get::<Option<Uuid>, _>("remplace_par_user_id"),
        Some(dir)
    );

    // Une réécriture identique ne laisse pas de trace.
    let courant: (String, Option<String>, Uuid) = sqlx::query_as(
        "SELECT niveau, commentaire, auteur_user_id FROM ent_competence_evaluation
          WHERE etablissement_id = $1 AND eleve_id = $2 AND item_id = $3",
    )
    .bind(etab)
    .bind(a)
    .bind(item)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.evaluer_competence_for_actor(
        "direction",
        evaluer(&m, item, &courant.0, courant.1.as_deref(), courant.2),
    )
    .await
    .unwrap();
    assert_eq!(
        journal(&ent).await.len(),
        1,
        "même valeur : pas de nouvelle ligne"
    );

    // Un troisième niveau journalise le deuxième.
    ent.evaluer_competence_for_actor("direction", evaluer(&m, item, "tres_bonne", None, dir))
        .await
        .unwrap();
    let lignes = journal(&ent).await;
    assert_eq!(lignes.len(), 2);
    assert!(lignes
        .iter()
        .any(|l| l.get::<String, _>("niveau") == "satisfaisante"));

    // Ajout seul : ni modification ni suppression, même pour le propriétaire des tables.
    let modif = sqlx::query("UPDATE ent_competence_evaluation_journal SET niveau = 'insuffisante' WHERE etablissement_id = $1")
        .bind(etab)
        .execute(ent.pool_verif())
        .await;
    assert!(modif.is_err(), "le journal ne se réécrit pas");
    let suppr =
        sqlx::query("DELETE FROM ent_competence_evaluation_journal WHERE etablissement_id = $1")
            .bind(etab)
            .execute(ent.pool_verif())
            .await;
    assert!(suppr.is_err(), "le journal ne s'efface pas");
}

#[tokio::test]
async fn les_referentiels_de_competences_exigent_l_action_dediee() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let cmd = |code: &str| CreerCompetenceItem {
        etablissement_id: etab,
        domaine: "D2".into(),
        code: format!("{code}{}", &Uuid::new_v4().simple().to_string()[..5]),
        libelle: "Organiser son travail".into(),
        ordre: None,
    };
    // Le professeur (qui peut évaluer) et le personnel administratif (qui gérait les élèves) ne réécrivent pas le référentiel.
    for role in ["prof", "administratif", "cpe", "parent", "eleve"] {
        let e = ent.creer_competence_item_for_actor(role, cmd("X")).await;
        assert!(
            matches!(e, Err(EntDbError::Forbidden)),
            "{role} ne gère pas les référentiels : {e:?}"
        );
    }
    for role in ["direction", "admin"] {
        ent.creer_competence_item_for_actor(role, cmd("Y"))
            .await
            .unwrap_or_else(|e| panic!("{role} : {e:?}"));
    }
}

/// Publie le bulletin de la classe (période fermée), comme `tests_evaluations_v0::publier_bulletin`.
async fn publier(ent: &PgEnt, cast: &crate::LaboCast, m: &Monde) {
    let dir = cast.direction.user_id;
    statut(ent, cast, m, "fermee").await;
    ent.generer_bulletins_for_actor(
        m.etab,
        dir,
        "direction",
        &GenererBulletinsBody {
            classe_id: m.classe,
            periode_id: m.periode,
            motif: None,
            sans_conseil: false,
        },
    )
    .await
    .unwrap();
    ent.publier_bulletins_for_actor(
        m.etab,
        dir,
        "direction",
        &PublierBulletinsBody {
            classe_id: m.classe,
            periode_id: m.periode,
        },
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn le_bilan_de_cycle_valide_n_est_lu_de_la_famille_qu_avec_le_bulletin_publie() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, a, prof) = (m.etab, m.eleves[0], cast.prof.user_id);
    let (lea, dir) = (cast.parent_lea.user_id, cast.direction.user_id);
    // Un devoir noté pour que le bulletin ait un contenu.
    let d = ent
        .creer_devoir_grille_for_actor(
            etab,
            prof,
            "prof",
            &devoir(m.s_maths, m.periode, "Contrôle", 1.0, 20.0),
        )
        .await
        .unwrap();
    ent.saisir_grille_for_actor(
        etab,
        prof,
        "prof",
        d.id,
        &SaisieGrilleBody {
            resultats: vec![r(a, "note", Some(14.0))],
        },
    )
    .await
    .unwrap();
    ent.publier_devoir_for_actor(etab, prof, "prof", d.id)
        .await
        .unwrap();

    // Bilan de cycle 4 complet, puis validé par le professeur principal.
    let composantes = [
        "CPD_FRA", "CPD_ETR", "CPD_SCI", "CPD_ART", "MET_APP", "FRM_CIT", "SYS_NAT", "REP_MND",
    ]
    .into_iter()
    .map(|c| ComposanteNiveauDto {
        composante: c.into(),
        niveau: 3,
    })
    .collect();
    let b = ent
        .saisir_bilan_cycle_for_actor(
            etab,
            prof,
            "prof",
            &BilanCycleBody {
                eleve_id: a,
                cycle: 4,
                composantes,
                synthese: "Solide.".into(),
                non_evaluables: vec![],
            },
        )
        .await
        .unwrap();
    let valide = ent
        .valider_bilan_cycle_for_actor(etab, prof, "prof", b.id)
        .await
        .unwrap();
    assert_eq!(valide.statut, "valide");

    // Validé mais bulletin non publié : le personnel le lit, la famille non (R-V7 : rien sans publication).
    let lire = |user: Uuid, role: &'static str| {
        let ent = &ent;
        async move {
            ent.bilans_cycle_eleve_for_actor(etab, user, role, a)
                .await
                .unwrap()
                .len()
        }
    };
    assert_eq!(lire(dir, "direction").await, 1);
    assert_eq!(
        lire(lea, "parent").await,
        0,
        "bilan validé mais bulletin non publié : invisible de la famille"
    );

    // Bulletin de la dernière (ici unique) période publié : la famille lit le bilan.
    publier(&ent, &cast, &m).await;
    assert_eq!(lire(lea, "parent").await, 1);

    // Un second trimestre, plus tardif et non publié, devient la « dernière période » : le bilan se referme à la famille.
    let fin: chrono::NaiveDate = sqlx::query_scalar(
        "SELECT date_fin FROM ent_note_periode WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(m.periode)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let annee_fin: chrono::NaiveDate = sqlx::query_scalar(
        "SELECT date_fin FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(m.annee_eva)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    if fin < annee_fin {
        ent.creer_note_periode(CreerNotePeriode {
            etablissement_id: etab,
            code: format!("T2{}", &Uuid::new_v4().simple().to_string()[..5]),
            libelle: "Trimestre suivant".into(),
            date_debut: fin + chrono::Duration::days(1),
            date_fin: annee_fin,
            actor_user_id: None,
        })
        .await
        .unwrap();
        assert_eq!(
            lire(lea, "parent").await,
            0,
            "la dernière période de l'année n'est pas publiée : le bilan reste fermé"
        );
        assert_eq!(lire(dir, "direction").await, 1);
    }
}
