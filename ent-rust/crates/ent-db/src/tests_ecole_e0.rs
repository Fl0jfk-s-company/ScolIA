//! Socle 50, lot E50-0 : profil d'école et niveaux d'une classe, contre la base locale (feature `labo`).

use super::*;
use crate::tests_evaluations::labo;
use domain_eleve::JoursMasque;
use uuid::Uuid;

pub(crate) async fn site(ent: &PgEnt, etab: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_site (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, 'École E0')")
        .bind(id)
        .bind(etab)
        .bind(format!("e0-{id}"))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    id
}

async fn niveau(ent: &PgEnt, etab: Uuid, code: &str) -> Uuid {
    let id = Uuid::new_v4();
    // Un code par établissement : on réutilise la ligne existante.
    sqlx::query(
        "INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, $3)
         ON CONFLICT (etablissement_id, code) DO NOTHING",
    )
    .bind(id)
    .bind(etab)
    .bind(code)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query_scalar("SELECT id FROM ent_niveau WHERE etablissement_id = $1 AND code = $2")
        .bind(etab)
        .bind(code)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

/// Les affectations des tests d'appel et de livret débutent au 2000-01-01 : l'année de `classe` (2090) est étendue
/// vers le passé, sinon le déclencheur `ent_trg_affectation_dates` refuse l'affectation (« affectation_hors_annee »).
pub(crate) async fn annee_depuis_2000(ent: &PgEnt, annee: Uuid) {
    sqlx::query("UPDATE ent_annee_scolaire SET date_debut = '2000-01-01' WHERE id = $1")
        .bind(annee)
        .execute(ent.pool_verif())
        .await
        .unwrap();
}

pub(crate) async fn classe(ent: &PgEnt, etab: Uuid, site: Uuid) -> Uuid {
    let annee: Uuid = sqlx::query_scalar(
        "INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin)
         VALUES (gen_random_uuid(), $1, $2, '2090-09-01', '2091-06-30') RETURNING id",
    )
    .bind(etab)
    .bind(format!("E0-{}", Uuid::new_v4()))
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle, site_id) VALUES ($1, $2, $3, 'CE1-CE2', 'CE1-CE2', $4)",
    )
    .bind(id)
    .bind(etab)
    .bind(annee)
    .bind(site)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    id
}

pub(crate) fn saisie(site: Uuid, type_ecole: &str) -> EcoleProfilSaisi {
    EcoleProfilSaisi {
        site_id: site,
        type_ecole: type_ecole.into(),
        uai_ecole: Some("0761234A".into()),
        directeur_user_id: None,
        jours: JoursMasque {
            lun: true,
            mar: true,
            mer: false,
            jeu: true,
            ven: true,
            sam: false,
            dim: false,
        },
        seuil_signalement: None,
        mois_signalement: None,
        heure_limite_matin: None,
        heure_limite_apres_midi: None,
        alerte_appel_retard: None,
    }
}

#[tokio::test]
async fn profil_d_ecole_regles_droits_et_idempotence() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let s = site(&ent, etab).await;

    // Une famille ne touche pas au profil.
    assert!(matches!(
        ent.ecole_profil_poser_for_actor(etab, "parent", saisie(s, "elementaire"))
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Refus de saisie.
    for mauvais in [
        EcoleProfilSaisi {
            type_ecole: "college".into(),
            ..saisie(s, "elementaire")
        },
        EcoleProfilSaisi {
            uai_ecole: Some("abc".into()),
            ..saisie(s, "elementaire")
        },
        EcoleProfilSaisi {
            seuil_signalement: Some(0),
            ..saisie(s, "elementaire")
        },
        EcoleProfilSaisi {
            mois_signalement: Some("annee".into()),
            ..saisie(s, "elementaire")
        },
        EcoleProfilSaisi {
            jours: JoursMasque {
                lun: false,
                mar: false,
                mer: false,
                jeu: false,
                ven: false,
                sam: false,
                dim: false,
            },
            ..saisie(s, "elementaire")
        },
        saisie(Uuid::new_v4(), "elementaire"), // site inconnu
    ] {
        assert!(matches!(
            ent.ecole_profil_poser_for_actor(etab, "direction", mauvais)
                .await,
            Err(EntDbError::Refus(RefusMetier::Invalide, _))
        ));
    }
    // Création puis mise à jour : une seule ligne par site.
    let p = ent
        .ecole_profil_poser_for_actor(etab, "direction", saisie(s, "elementaire"))
        .await
        .unwrap();
    assert_eq!(p.seuil_signalement, 4);
    assert_eq!(p.mois_signalement, "civil");
    assert!(!p.jours.mer && p.jours.lun);
    let p2 = ent
        .ecole_profil_poser_for_actor(
            etab,
            "direction",
            EcoleProfilSaisi {
                seuil_signalement: Some(3),
                ..saisie(s, "elementaire")
            },
        )
        .await
        .unwrap();
    assert_eq!(p2.id, p.id);
    assert_eq!(p2.seuil_signalement, 3);
    let liste = ent.ecoles_lister(etab, "direction").await.unwrap();
    assert_eq!(liste.iter().filter(|e| e.site_id == s).count(), 1);
    assert!(matches!(
        ent.ecoles_lister(etab, "parent").await,
        Err(EntDbError::Forbidden)
    ));
}

#[tokio::test]
async fn niveaux_d_une_classe_plusieurs_niveaux_et_compatibilite() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let s = site(&ent, etab).await;
    let c = classe(&ent, etab, s).await;
    let (ce1, ce2, ps, cm1, cm2, six) = (
        niveau(&ent, etab, "CE1").await,
        niveau(&ent, etab, "CE2").await,
        niveau(&ent, etab, "PS").await,
        niveau(&ent, etab, "CM1").await,
        niveau(&ent, etab, "CM2").await,
        niveau(&ent, etab, "6EME").await,
    );
    // Site sans profil d'école : refus.
    assert!(matches!(
        ent.classe_niveaux_poser_for_actor(etab, "direction", c, &[ce1])
            .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    ent.ecole_profil_poser_for_actor(etab, "direction", saisie(s, "elementaire"))
        .await
        .unwrap();

    // CE1-CE2 : deux niveaux, relus dans l'ordre.
    let v = ent
        .classe_niveaux_poser_for_actor(etab, "direction", c, &[ce2, ce1])
        .await
        .unwrap();
    assert_eq!(
        v.iter().map(|n| n.code.as_str()).collect::<Vec<_>>(),
        ["CE1", "CE2"]
    );
    // Remplacement, pas cumul.
    let v = ent
        .classe_niveaux_poser_for_actor(etab, "direction", c, &[cm1])
        .await
        .unwrap();
    assert_eq!(v.len(), 1);
    // Refus : vide, quatre niveaux, doublon, niveau du second degré, maternelle dans une élémentaire.
    for mauvais in [
        vec![],
        vec![ce1, ce2, cm1, cm2],
        vec![ce1, ce1],
        vec![six],
        vec![ps],
    ] {
        assert!(
            matches!(
                ent.classe_niveaux_poser_for_actor(etab, "direction", c, &mauvais)
                    .await,
                Err(EntDbError::Refus(RefusMetier::Invalide, _))
            ),
            "{mauvais:?}"
        );
    }
    // Un refus ne casse rien : l'état précédent reste.
    assert_eq!(
        ent.classe_niveaux_lister(etab, "direction", c)
            .await
            .unwrap()
            .len(),
        1
    );
    // Une famille ne pose rien.
    assert!(matches!(
        ent.classe_niveaux_poser_for_actor(etab, "parent", c, &[ce1])
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Le type d'école ne peut plus changer au détriment des niveaux posés.
    assert!(matches!(
        ent.ecole_profil_poser_for_actor(etab, "direction", saisie(s, "maternelle"))
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // La base refuse un quatrième niveau et un site qui n'est pas une école, même en contournant le service.
    let autre = classe(&ent, etab, site(&ent, etab).await).await;
    let r = sqlx::query("INSERT INTO ent_ecole_classe_niveau (etablissement_id, classe_id, niveau_id) VALUES ($1, $2, $3)")
        .bind(etab)
        .bind(autre)
        .bind(ce1)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err(), "le site de la classe n'est pas une école");
    // Un autre établissement ne voit rien.
    assert!(ent
        .classe_niveaux_lister(Uuid::new_v4(), "direction", c)
        .await
        .map(|v| v.is_empty())
        .unwrap_or(true));
}

#[tokio::test]
async fn les_ecrans_de_l_ecole_ne_proposent_ni_college_ni_lycee() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let s = site(&ent, etab).await;
    ent.ecole_profil_poser_for_actor(etab, "direction", saisie(s, "primaire"))
        .await
        .unwrap();
    let ecole = classe(&ent, etab, s).await;
    let autre_site = site(&ent, etab).await;
    let lycee = classe(&ent, etab, autre_site).await;
    let niveau = |code: &'static str| {
        sqlx::query_scalar::<_, Uuid>("INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES (gen_random_uuid(), $1, $2, $2) ON CONFLICT (etablissement_id, code) DO UPDATE SET code = EXCLUDED.code RETURNING id")
            .bind(etab)
            .bind(code)
            .fetch_one(ent.pool_verif())
    };
    // Une classe de sixième sur le même site n'est pas proposée ; une classe d'école pas encore réglée l'est.
    let sixieme = classe(&ent, etab, s).await;
    let n6 = niveau("6E").await.unwrap();
    sqlx::query("UPDATE ent_classe SET niveau_id = $2 WHERE id = $1")
        .bind(sixieme)
        .bind(n6)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    // Un CP sans site, et un niveau au libellé propre à l'école (« CP-CE1 ») : proposés tous les deux.
    let poser = |c: Uuid, n: Uuid, site: Option<Uuid>| {
        sqlx::query("UPDATE ent_classe SET niveau_id = $2, site_id = $3 WHERE id = $1")
            .bind(c)
            .bind(n)
            .bind(site)
            .execute(ent.pool_verif())
    };
    let (sans_site, double) = (classe(&ent, etab, s).await, classe(&ent, etab, s).await);
    poser(sans_site, niveau("CP").await.unwrap(), None)
        .await
        .unwrap();
    poser(double, niveau("CP-CE1").await.unwrap(), Some(s))
        .await
        .unwrap();
    let ids = ent.ecole_classes_ids(etab).await.unwrap();
    assert!(ids.contains(&sans_site) && ids.contains(&double), "{ids:?}");
    assert!(ids.contains(&ecole));
    assert!(!ids.contains(&lycee) && !ids.contains(&sixieme), "{ids:?}");
}
