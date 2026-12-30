//! Socle 28, lot MS7 : comparaison avec l'outil officiel et avis aux familles confiés ailleurs (R-MSE9). Base locale (feature `labo`).

use super::*;
use crate::ntf::expedition::expedier_avis_dus;
use crate::tests_notifications_n1::{
    absence_appel, avis_de, distribuer, notifications_legacy, publier,
};
use chrono::{Duration, NaiveDate, Utc};
use ent_types::doublon::*;
use ent_types::mise_en_service::ReglerModule;
use uuid::Uuid;

const ABSENCE: &str = "vie_scolaire.absence_constatee";

fn interdit<T>(r: &Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

fn depot(
    domaine: &str,
    du: NaiveDate,
    au: NaiveDate,
    periode_id: Option<Uuid>,
    tableau: &str,
) -> (DeposerDoublon, Vec<LigneOfficielle>) {
    let l = lire_tableau(domaine, tableau).unwrap();
    (
        DeposerDoublon {
            domaine: domaine.into(),
            periode_debut: du,
            periode_fin: au,
            periode_id,
            tableau: tableau.into(),
        },
        l,
    )
}

fn traite(etat: &str, explication: Option<&str>) -> TraiterEcart {
    TraiterEcart {
        etat: etat.into(),
        explication: explication.map(Into::into),
    }
}

#[tokio::test]
async fn effectifs_compares_ecarts_decides_et_tableau_jamais_garde() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, sec) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
    );
    let jour = ent.jour_etablissement(etab).await.unwrap();

    // Un premier dépôt faux donne ce que ScolIA compte ; le second, juste, concorde.
    let (b, l) = depot(
        "effectifs",
        jour,
        jour,
        None,
        "Classe;Effectif\n4B;999\nClasse fantôme;12\n",
    );
    assert!(interdit(
        &ent.doublon_deposer(etab, cast.prof.user_id, "prof", &b, &l)
            .await
    ));
    assert!(interdit(
        &ent.doublon(etab, cast.prof.user_id, "prof").await
    ));
    let id = ent
        .doublon_deposer(etab, sec, "administratif", &b, &l)
        .await
        .unwrap();
    let e = ent
        .doublon_ecarts(etab, dir, "direction", id)
        .await
        .unwrap();
    let quatre = e
        .iter()
        .find(|x| x.valeur_officiel.as_deref() == Some("999"))
        .expect("écart sur 4B");
    assert_eq!(
        (
            quatre.indicateur.as_str(),
            quatre.nature.as_str(),
            quatre.etat.as_str()
        ),
        ("effectif", "officiel_plus", "ouvert")
    );
    let reel = quatre.valeur_scolia.clone().unwrap();
    assert_ne!(reel, "0", "les élèves de 4B sont comptés");
    let fantome = e
        .iter()
        .find(|x| x.sujet == "Classe fantôme")
        .expect("ligne sans classe ici");
    assert_eq!(
        (fantome.nature.as_str(), fantome.indicateur.as_str()),
        ("absent_scolia", "inconnu")
    );

    let (b2, l2) = depot(
        "effectifs",
        jour,
        jour,
        None,
        &format!("Classe;Effectif\n4B;{reel}\n"),
    );
    let id2 = ent
        .doublon_deposer(etab, dir, "direction", &b2, &l2)
        .await
        .unwrap();
    let v = ent.doublon(etab, dir, "direction").await.unwrap();
    let d2 = v.depots.iter().find(|d| d.id == id2).unwrap();
    assert!(d2.concordants >= 1);
    assert!(!ent
        .doublon_ecarts(etab, dir, "direction", id2)
        .await
        .unwrap()
        .iter()
        .any(|x| x.sujet == quatre.sujet));
    assert!(v.scolia_avise && v.regime_absences == "officiel");

    // Expliquer demande une phrase ; signaler part sans nom ni valeur, une seule fois ; rouvrir efface la décision.
    let t = |ecart: Uuid, b: TraiterEcart| {
        let ent = &ent;
        async move { ent.doublon_traiter(etab, dir, "direction", ecart, &b).await }
    };
    assert!(t(quatre.id, traite("explique", Some("  "))).await.is_err());
    assert!(t(quatre.id, traite("autre", None)).await.is_err());
    t(
        quatre.id,
        traite("explique", Some("dix élèves partis hier")),
    )
    .await
    .unwrap();
    t(fantome.id, traite("signale", None)).await.unwrap();
    assert!(t(fantome.id, traite("signale", None)).await.is_err());
    let textes: Vec<String> = sqlx::query_scalar(
        "SELECT texte FROM mes_retour WHERE etablissement_id = $1 AND nature = 'ecart_doublon'",
    )
    .bind(etab)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(textes.len(), 1);
    // La référence finale est tirée au hasard et peut contenir « 12 » : elle est mise de côté avant le contrôle.
    let sans_reference = textes[0].split(" Référence ").next().unwrap_or_default();
    assert!(
        !sans_reference.contains("fantôme") && !sans_reference.contains("12"),
        "{}",
        textes[0]
    );
    t(quatre.id, traite("ouvert", None)).await.unwrap();
    let e = ent
        .doublon_ecarts(etab, dir, "direction", id)
        .await
        .unwrap();
    let x = e.iter().find(|x| x.id == quatre.id).unwrap();
    assert!(x.etat == "ouvert" && x.explication.is_none());

    // La base n'a aucune colonne pour le tableau déposé.
    let colonnes: Vec<String> = sqlx::query_scalar(
        "SELECT column_name::text FROM information_schema.columns WHERE table_name IN ('rep_doublon_depot', 'rep_doublon_ecart') ORDER BY 1",
    )
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert!(
        !colonnes
            .iter()
            .any(|c| ["tableau", "contenu", "fichier", "texte", "brut"]
                .iter()
                .any(|m| c.contains(m))),
        "{colonnes:?}"
    );

    // Un autre établissement ne voit ni le dépôt ni ses écarts, et ne peut pas les traiter.
    let (_, autre) = crate::tests_d022_bis::labo().await.unwrap();
    let (e2, d2) = (autre.etablissement_id, autre.direction.user_id);
    assert!(ent
        .doublon(e2, d2, "direction")
        .await
        .unwrap()
        .depots
        .is_empty());
    assert!(ent
        .doublon_ecarts(e2, d2, "direction", id)
        .await
        .unwrap()
        .is_empty());
    assert!(ent
        .doublon_traiter(
            e2,
            d2,
            "direction",
            quatre.id,
            &traite("explique", Some("pas à moi"))
        )
        .await
        .is_err());
}

#[tokio::test]
async fn absences_moyennes_et_periodes_refusees() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let jour = ent.jour_etablissement(etab).await.unwrap();
    let du = jour - Duration::days(30);
    let (mauvais, l) = depot(
        "absences",
        jour,
        du,
        None,
        "Nom;Prénom;Demi-journées\nPotter;Harry;1\n",
    );
    assert!(
        ent.doublon_deposer(etab, dir, "direction", &mauvais, &l)
            .await
            .is_err(),
        "période à l'envers"
    );
    let (futur, l) = depot(
        "absences",
        jour + Duration::days(10),
        jour + Duration::days(20),
        None,
        "Nom;Prénom;Demi-journées\nPotter;Harry;1\n",
    );
    assert!(
        ent.doublon_deposer(etab, dir, "direction", &futur, &l)
            .await
            .is_err(),
        "période à venir"
    );

    let (b, l) = depot(
        "absences",
        du,
        jour,
        None,
        "Élève;Demi-journées;Non justifiées\nPOTTER Harry;777;777\n",
    );
    let id = ent
        .doublon_deposer(etab, dir, "direction", &b, &l)
        .await
        .unwrap();
    let e = ent
        .doublon_ecarts(etab, dir, "direction", id)
        .await
        .unwrap();
    let harry: Vec<_> = e
        .iter()
        .filter(|x| x.eleve_id == Some(cast.eleve_lea_id))
        .collect();
    assert_eq!(harry.len(), 2, "demi-journées et non justifiées : {e:?}");
    let v = |i: &str| {
        harry
            .iter()
            .find(|x| x.indicateur == i)
            .unwrap()
            .valeur_scolia
            .clone()
            .unwrap()
    };
    let juste = format!(
        "Élève;Demi-journées;Non justifiées\nPOTTER Harry;{};{}\n",
        v("demi_journees"),
        v("non_justifiees")
    );
    let (b, l) = depot("absences", du, jour, None, &juste);
    let id = ent
        .doublon_deposer(etab, dir, "direction", &b, &l)
        .await
        .unwrap();
    assert!(!ent
        .doublon_ecarts(etab, dir, "direction", id)
        .await
        .unwrap()
        .iter()
        .any(|x| x.eleve_id == Some(cast.eleve_lea_id)));

    let p = ent
        .doublon(etab, dir, "direction")
        .await
        .unwrap()
        .periodes
        .into_iter()
        .find(|p| p.debut <= jour)
        .expect("période commencée");
    let (sans, l) = depot(
        "moyennes",
        p.debut,
        p.fin.min(jour),
        None,
        "Élève;Moyenne\nHarry Potter;1,23\n",
    );
    assert!(
        ent.doublon_deposer(etab, dir, "direction", &sans, &l)
            .await
            .is_err(),
        "période de notes exigée"
    );
    let (b, l) = depot(
        "moyennes",
        p.debut,
        p.fin.min(jour).max(p.debut),
        Some(p.id),
        "Élève;Moyenne\nHarry Potter;1,23\n",
    );
    let id = ent
        .doublon_deposer(etab, dir, "direction", &b, &l)
        .await
        .unwrap();
    let e = ent
        .doublon_ecarts(etab, dir, "direction", id)
        .await
        .unwrap();
    assert!(
        e.iter().all(|x| x.eleve_id == Some(cast.eleve_lea_id)),
        "seuls les élèves du tableau : {e:?}"
    );
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].valeur_officiel.as_deref(), Some("1,23"));
}

#[tokio::test]
async fn un_seul_outil_previent_les_familles() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let desactivee = || {
        let ent = &ent;
        async move {
            let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
                .await
                .unwrap();
            let r = crate::ntf::service::reglage_nature(&mut tx, etab, ABSENCE)
                .await
                .unwrap();
            assert!(r.via_brique, "l'ancien chemin n'avise jamais en double");
            r.desactivee
        }
    };
    let regler = |regime: &'static str, avise| {
        let ent = &ent;
        async move {
            let b = ReglerModule {
                actif: true,
                regime: regime.into(),
                essai: false,
                avise_familles: avise,
            };
            ent.module_regler(etab, dir, "direction", "assiduite", &b)
                .await
                .unwrap();
        }
    };
    assert!(!desactivee().await, "sans réglage, ScolIA prévient");
    for (regime, avise, muet) in [
        ("doublon", false, true),
        ("doublon", true, false),
        ("officiel", false, false),
    ] {
        regler(regime, avise).await;
        assert_eq!(desactivee().await, muet, "{regime} {avise}");
        assert_eq!(
            ent.doublon(etab, dir, "direction")
                .await
                .unwrap()
                .scolia_avise,
            !muet,
            "{regime} {avise}"
        );
    }

    // De bout en bout : en doublon, une absence constatée ne prévient pas la famille, par aucun des deux chemins.
    let parent = cast.parent_lea.user_id;
    for (avise, prevenue) in [(false, false), (true, true)] {
        regler("doublon", avise).await;
        let avant = notifications_legacy(&ent, etab, parent, "absence_constatee").await;
        let evt = publier(&ent, absence_appel(etab, cast.eleve_lea_id)).await;
        distribuer(&ent, etab).await;
        let actifs = avis_de(&ent, etab, evt.id)
            .await
            .iter()
            .filter(|a| a.statut == "planifie")
            .count();
        assert_eq!(actifs == 1, prevenue, "avis par la brique : {avise}");
        expedier_avis_dus(ent.pool(), etab, Utc::now() + Duration::minutes(30))
            .await
            .unwrap();
        let apres = notifications_legacy(&ent, etab, parent, "absence_constatee").await;
        assert_eq!(
            apres > avant,
            prevenue,
            "notification à la famille : {avise}"
        );
    }
}
