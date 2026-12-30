//! Socle 28, lots MS2, MS3, MS6, MS12 et MS13 sur une base locale (feature `labo`).

use super::*;
use crate::contrat::{Editeur, ModifierContrat};
use chrono::{Duration, NaiveDate, Utc};
use ent_auth::Role;
use ent_types::mise_en_service::*;
use uuid::Uuid;

fn d(a: i32, m: u32, j: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, j).unwrap()
}

pub(crate) fn interdit<T>(r: &Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

fn atteste(rempli: bool, deroger: bool, r: &str) -> AttesterPrerequis {
    AttesterPrerequis {
        rempli,
        deroger,
        reference: Some(r.into()),
    }
}

/// Établissement à soi : ces essais ferment des portes et suspendent un contrat.
pub(crate) async fn etab_neuf(ent: &PgEnt, cast: &crate::seed::LaboCast) -> (Uuid, Uuid, Uuid) {
    let etab = Uuid::new_v4();
    let sfx = &etab.simple().to_string()[..10];
    sqlx::query("INSERT INTO ent_etablissement (id, slug, nom) VALUES ($1, $2, $3)")
        .bind(etab)
        .bind(format!("ms2-{sfx}"))
        .bind("École d'essai")
        .execute(ent.pool())
        .await
        .unwrap();
    for (u, r) in [
        (cast.direction.user_id, "direction"),
        (cast.administratif.user_id, "administratif"),
        (cast.prof.user_id, "prof"),
    ] {
        sqlx::query(
            "INSERT INTO ent_membership (user_id, etablissement_id, role) VALUES ($1, $2, $3)",
        )
        .bind(u)
        .bind(etab)
        .bind(r)
        .execute(ent.pool())
        .await
        .unwrap();
    }
    (etab, cast.direction.user_id, cast.administratif.user_id)
}

pub(crate) async fn compte(
    ent: &PgEnt,
    etab: Uuid,
    role: &str,
    nom: &str,
    invite_depuis: Option<i64>,
) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_user (id, email, password_hash, display_name, activation_attendue) VALUES ($1, $2, '!', $3, true)",
    )
    .bind(id)
    .bind(format!("{}@exemple.invalid", id.simple()))
    .bind(nom)
    .execute(ent.pool())
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_membership (user_id, etablissement_id, role) VALUES ($1, $2, $3)")
        .bind(id)
        .bind(etab)
        .bind(role)
        .execute(ent.pool())
        .await
        .unwrap();
    if let Some(j) = invite_depuis {
        let le = Utc::now() - Duration::days(j);
        sqlx::query("INSERT INTO ent_password_reset (id, user_id, token_hash, expires_at, created_at) VALUES ($1, $2, $3, $4, $4)")
            .bind(Uuid::new_v4())
            .bind(id)
            .bind(format!("essai-{}", id.simple()))
            .bind(le)
            .execute(ent.pool())
            .await
            .unwrap();
    }
    id
}

#[tokio::test]
async fn une_porte_attend_ses_points_et_la_loi_ne_se_contourne_pas() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, sec) = etab_neuf(&ent, &cast).await;
    let ouvrir = ChangerPorte {
        ouvrir: true,
        motif: None,
    };
    let fermer = |m: &str| ChangerPorte {
        ouvrir: false,
        motif: Some(m.into()),
    };

    // Sans ligne, rien n'est fermé : un établissement déjà en service continue.
    let v = ent.mise_en_service(etab, dir, "direction").await.unwrap();
    assert!(v.portes.iter().all(|p| p.ouverte) && v.peut_ouvrir);
    assert!(interdit(
        &ent.mise_en_service(etab, cast.prof.user_id, "prof").await
    ));
    let v = ent
        .mise_en_service(etab, sec, "administratif")
        .await
        .unwrap();
    assert!(v.peut_gerer && !v.peut_ouvrir);

    // Fermer demande un motif, et le secrétariat ne décide pas.
    assert!(ent
        .porte_changer(etab, dir, "direction", OUVERT_FAMILLES, &fermer(" "))
        .await
        .is_err());
    assert!(interdit(
        &ent.porte_changer(
            etab,
            sec,
            "administratif",
            OUVERT_FAMILLES,
            &fermer("essai")
        )
        .await
    ));
    ent.porte_changer(
        etab,
        dir,
        "direction",
        OUVERT_FAMILLES,
        &fermer("travaux d'été"),
    )
    .await
    .unwrap();
    let o = ent.ouverture(etab).await.unwrap();
    assert!(!o.admet(Role::Parent) && o.admet(Role::Prof) && o.admet(Role::Direction));
    let (_, porte) = ent.ouverture_vue(etab, "parent").await.unwrap();
    assert_eq!(porte.unwrap().0, OUVERT_FAMILLES);
    assert!(ent.ouverture_vue(etab, "prof").await.unwrap().1.is_none());

    // Rouvrir demande tous les points.
    assert!(ent
        .porte_changer(etab, dir, "direction", OUVERT_FAMILLES, &ouvrir)
        .await
        .is_err());
    let decl = |code: &'static str, b: AttesterPrerequis| {
        let ent = &ent;
        async move {
            ent.prerequis_declarer(etab, dir, "direction", code, &b)
                .await
        }
    };
    assert!(
        decl("mentions_publiees", atteste(true, true, "on verra"))
            .await
            .is_err(),
        "obligation légale"
    );
    assert!(
        decl("mentions_publiees", atteste(true, false, ""))
            .await
            .is_err(),
        "preuve exigée"
    );
    assert!(
        decl("hebergement", atteste(true, false, "fait"))
            .await
            .is_err(),
        "réservé à la plateforme"
    );
    assert!(
        decl("referent_support", atteste(true, false, "fait"))
            .await
            .is_err(),
        "vérifié par le système"
    );
    decl(
        "mentions_publiees",
        atteste(true, false, "affichées le 3 mai"),
    )
    .await
    .unwrap();
    decl("message_familles", atteste(true, false, "relu le 4 mai"))
        .await
        .unwrap();
    let mut r = ReglageMiseEnService {
        referent_support: Some(sec),
        ..Default::default()
    };
    ent.mise_en_service_regler(etab, dir, "direction", &r)
        .await
        .unwrap();
    r.referent_support = Some(cast.parent_lea.user_id);
    assert!(
        ent.mise_en_service_regler(etab, dir, "direction", &r)
            .await
            .is_err(),
        "pas un personnel d'ici"
    );
    ent.porte_changer(etab, dir, "direction", OUVERT_FAMILLES, &ouvrir)
        .await
        .unwrap();
    assert!(ent.ouverture(etab).await.unwrap().admet(Role::Parent));

    // L'opérateur atteste l'hébergement, l'établissement ne peut pas le retirer ; tout est au journal, qui ne se réécrit pas.
    ent.plateforme_attester(etab, "hebergement", "rapport du 2 mai")
        .await
        .unwrap();
    assert!(decl("hebergement", atteste(false, false, ""))
        .await
        .is_err());
    let j = ent
        .mise_en_service_journal(etab, dir, "direction")
        .await
        .unwrap();
    assert!(j.len() >= 6 && j.iter().any(|l| l.resume.contains("travaux d'été")));
    assert!(
        sqlx::query("UPDATE mes_journal SET resume = 'x' WHERE etablissement_id = $1")
            .bind(etab)
            .execute(ent.pool())
            .await
            .is_err()
    );
    // Un autre établissement ne voit rien de tout cela.
    let ailleurs = ent
        .mise_en_service_journal(cast.etablissement_id, cast.direction.user_id, "direction")
        .await
        .unwrap();
    assert!(!ailleurs.iter().any(|l| l.resume.contains("travaux d'été")));
}

#[tokio::test]
async fn modules_etapes_et_essai_de_l_avis() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, sec) = etab_neuf(&ent, &cast).await;
    let r = |actif, regime: &str| ReglerModule {
        actif,
        regime: regime.into(),
        essai: false,
        avise_familles: false,
    };
    assert!(ent
        .module_regler(etab, dir, "direction", "assiduite", &r(false, "officiel"))
        .await
        .is_err());
    assert!(ent
        .module_regler(etab, dir, "direction", "inconnu", &r(true, "officiel"))
        .await
        .is_err());
    assert!(interdit(
        &ent.module_regler(etab, sec, "administratif", "cdi", &r(false, "officiel"))
            .await
    ));
    ent.module_regler(etab, dir, "direction", "cdi", &r(false, "officiel"))
        .await
        .unwrap();
    ent.module_regler(etab, dir, "direction", "evaluations", &r(true, "doublon"))
        .await
        .unwrap();
    let (m, _) = ent.ouverture_vue(etab, "prof").await.unwrap();
    assert_eq!(m.fermes, ["cdi"]);
    assert_eq!(
        (m.regimes[0].code.as_str(), m.regimes[0].regime.as_str()),
        ("evaluations", "doublon")
    );
    let l = ent.modules_lister(etab, dir, "direction").await.unwrap();
    assert_eq!(l.len(), MODULES.len());
    assert!(!l.iter().find(|x| x.code == "cdi").unwrap().actif);

    ent.etape_cocher(etab, sec, "administratif", "documents", true)
        .await
        .unwrap();
    assert!(
        ent.etape_cocher(etab, sec, "administratif", "classes", true)
            .await
            .is_err(),
        "constatée par le système"
    );
    let v = ent.mise_en_service(etab, dir, "direction").await.unwrap();
    assert!(
        v.etapes
            .iter()
            .find(|e| e.code == "documents")
            .unwrap()
            .faite
    );
    assert!(!v.etapes.iter().find(|e| e.code == "classes").unwrap().faite);

    let t = ent.test_avis_envoyer(etab, dir, "direction").await.unwrap();
    if t.resultat == "envoye" {
        assert!(
            ent.test_avis_confirmer(etab, sec, t.id, true)
                .await
                .is_err(),
            "seule la personne qui l'a reçu"
        );
        ent.test_avis_confirmer(etab, dir, t.id, true)
            .await
            .unwrap();
        let v = ent.mise_en_service(etab, dir, "direction").await.unwrap();
        let p = v.portes[1]
            .prerequis
            .iter()
            .find(|p| p.code == "avis_absence_teste")
            .unwrap();
        assert_eq!(p.etat, "verifie");
    }
}

#[tokio::test]
async fn activation_relances_et_guichet() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, sec) = etab_neuf(&ent, &cast).await;
    let ancien = compte(&ent, etab, "parent", "Zoé Ancienne", Some(4)).await;
    let _recent = compte(&ent, etab, "parent", "Paul Récent", Some(1)).await;
    let prof = compte(&ent, etab, "prof", "Ancienne Prof", None).await;
    let chef = compte(&ent, etab, "direction", "Ancienne Chef", None).await;

    // Les délais de relance se règlent ; la seconde part toujours après la première.
    let inverses = ReglageMiseEnService {
        relance_premiere_jours: 10,
        relance_seconde_jours: 3,
        ..Default::default()
    };
    assert!(ent
        .mise_en_service_regler(etab, dir, "direction", &inverses)
        .await
        .is_err());
    let tard = ReglageMiseEnService {
        relance_premiere_jours: 6,
        relance_seconde_jours: 20,
        ..Default::default()
    };
    ent.mise_en_service_regler(etab, dir, "direction", &tard)
        .await
        .unwrap();
    let s = ent.activation_suivi(etab, dir, "direction").await.unwrap();
    assert_eq!((s.relance_premiere_jours, s.relance_seconde_jours), (6, 20));
    if ent.mailer().is_ready() {
        // Invitée depuis quatre jours : rien avant le sixième.
        let url = "https://ent.exemple.invalid";
        assert_eq!(
            ent.activation_relancer(etab, url, Utc::now())
                .await
                .unwrap(),
            0
        );
    }
    ent.mise_en_service_regler(etab, dir, "direction", &ReglageMiseEnService::default())
        .await
        .unwrap();

    let s = ent.activation_suivi(etab, dir, "direction").await.unwrap();
    let f = s
        .populations
        .iter()
        .find(|p| p.libelle == "Familles")
        .unwrap();
    assert_eq!((f.comptes, f.invites, f.actives), (2, 2, 0));
    assert!(interdit(
        &ent.activation_suivi(etab, cast.prof.user_id, "prof").await
    ));

    if ent.mailer().is_ready() {
        // Trois jours après l'invitation : une fois, pas deux ; puis dix jours ; puis plus rien.
        let url = "https://ent.exemple.invalid";
        let t0 = Utc::now();
        assert_eq!(ent.activation_relancer(etab, url, t0).await.unwrap(), 1);
        assert_eq!(
            ent.activation_relancer(etab, url, t0 + Duration::hours(25))
                .await
                .unwrap(),
            0
        );
        assert!(
            ent.activation_relancer(etab, url, t0 + Duration::days(7))
                .await
                .unwrap()
                >= 1
        );
        ent.activation_relancer(etab, url, t0 + Duration::days(20))
            .await
            .unwrap();
        assert_eq!(
            ent.activation_relancer(etab, url, t0 + Duration::days(60))
                .await
                .unwrap(),
            0
        );
        let n: i64 = sqlx::query_scalar("SELECT count(*) FROM mes_relance WHERE compte_id = $1")
            .bind(ancien)
            .fetch_one(ent.pool())
            .await
            .unwrap();
        assert_eq!(n, 2);
    }

    // Guichet : le secrétariat ne peut ni voir ni activer la direction ; un compte activé n'y paraît plus.
    let vus = ent
        .guichet_chercher(etab, dir, "direction", "ancienne")
        .await
        .unwrap();
    assert!(vus.iter().any(|c| c.id == ancien) && vus.iter().any(|c| c.id == prof));
    assert!(!vus.iter().any(|c| c.id == chef));
    assert!(ent
        .guichet_chercher(etab, sec, "administratif", "zo")
        .await
        .is_err());
    let b = |p: &str| ActiverGuichet { piece: p.into() };
    let url = "https://ent.exemple.invalid/";
    assert!(ent
        .guichet_activer(etab, sec, "administratif", ancien, &b("aucune"), url)
        .await
        .is_err());
    assert!(ent
        .guichet_activer(etab, sec, "administratif", chef, &b("connu"), url)
        .await
        .is_err());
    assert!(ent
        .guichet_activer(
            cast.etablissement_id,
            dir,
            "direction",
            ancien,
            &b("connu"),
            url
        )
        .await
        .is_err());
    let l = ent
        .guichet_activer(
            etab,
            sec,
            "administratif",
            ancien,
            &b("carte_identite"),
            url,
        )
        .await
        .unwrap();
    assert!(
        l.lien
            .starts_with("https://ent.exemple.invalid/reset-mot-de-passe?token=")
            && !l.code.is_empty()
    );
    assert!(l.expire_le <= Utc::now() + Duration::minutes(15));
    sqlx::query("UPDATE ent_user SET activation_attendue = false WHERE id = $1")
        .bind(ancien)
        .execute(ent.pool())
        .await
        .unwrap();
    assert!(ent
        .guichet_activer(etab, sec, "administratif", ancien, &b("connu"), url)
        .await
        .is_err());
}

#[tokio::test]
async fn contrat_factures_avoir_suspension_et_fin() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, sec) = etab_neuf(&ent, &cast).await;
    let ed = Editeur {
        nom: "Éditeur".into(),
        adresse: "1 rue de l'Essai".into(),
        siret: "12345678901234".into(),
        tva: None,
    };
    assert!(
        ent.contrat_plateforme_lire(etab, dir, "direction")
            .await
            .is_err(),
        "aucun contrat"
    );
    ent.plateforme_contrat_modifier(
        etab,
        &ModifierContrat {
            etat: Some("actif".into()),
            offre: Some("complete".into()),
            debut_le: Some(d(2027, 9, 1)),
            prix_centimes: Some(120_000),
            periodicite: Some("trimestrielle".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(interdit(
        &ent.contrat_plateforme_lire(etab, sec, "administratif")
            .await
    ));
    assert_eq!(
        ent.plateforme_facturer(etab, d(2027, 8, 31), &ed)
            .await
            .unwrap(),
        None,
        "pas commencé"
    );
    let f1 = ent
        .plateforme_facturer(etab, d(2027, 9, 1), &ed)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        ent.plateforme_facturer(etab, d(2027, 9, 1), &ed)
            .await
            .unwrap(),
        None,
        "déjà facturé"
    );
    // Un avoir libère la période ; la suite des numéros est continue.
    let a = ent
        .plateforme_facture_avoir(etab, &f1, d(2027, 9, 2))
        .await
        .unwrap();
    assert!(ent
        .plateforme_facture_avoir(etab, &f1, d(2027, 9, 2))
        .await
        .is_err());
    let f2 = ent
        .plateforme_facturer(etab, d(2027, 9, 3), &ed)
        .await
        .unwrap()
        .unwrap();
    let rang = |n: &str| n.rsplit('-').next().unwrap().parse::<i32>().unwrap();
    assert!(rang(&f1) < rang(&a) && rang(&a) < rang(&f2));
    ent.plateforme_facture_payee(etab, &f2, d(2027, 9, 20))
        .await
        .unwrap();
    let c = ent
        .contrat_plateforme_lire(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(c.factures.len(), 3);
    let x = c.factures.iter().find(|f| f.numero == f2).unwrap();
    assert_eq!(
        (x.ttc_centimes, x.payee_le),
        (144_000, Some(d(2027, 9, 20)))
    );
    assert!(c.factures.iter().find(|f| f.numero == f1).unwrap().annulee);
    let (nom, pdf) = ent
        .facture_abonnement_pdf(etab, dir, "direction", x.id)
        .await
        .unwrap();
    assert!(nom == format!("{f2}.pdf") && pdf.starts_with(b"%PDF"));
    // La facture d'un établissement n'existe pas pour un autre ; émise, elle ne se modifie ni ne s'efface.
    let voisin = ent
        .facture_abonnement_pdf(cast.etablissement_id, dir, "direction", x.id)
        .await;
    assert!(voisin.is_err());
    for sql in [
        "UPDATE plt_facture_abonnement SET ht_centimes = 1 WHERE id = $1",
        "DELETE FROM plt_facture_abonnement WHERE id = $1",
    ] {
        assert!(sqlx::query(sql)
            .bind(x.id)
            .execute(ent.pool())
            .await
            .is_err());
    }

    ent.plateforme_contrat_suspendre(etab, "facture impayée")
        .await
        .unwrap();
    assert!(ent.ouverture(etab).await.unwrap().suspendu);
    assert!(ent
        .plateforme_contrat_suspendre(etab, "encore")
        .await
        .is_err());
    ent.plateforme_contrat_reactiver(etab).await.unwrap();
    assert!(!ent.ouverture(etab).await.unwrap().suspendu);
    ent.plateforme_contrat_preavis(etab, d(2027, 10, 1))
        .await
        .unwrap();
    let c = ent.contrat_vue(etab).await.unwrap();
    assert_eq!(
        (c.etat.as_str(), c.fin_le),
        ("preavis", Some(d(2027, 12, 30)))
    );
    // Dernière facture au prorata, de la fin de la période payée à la fin du contrat.
    let f3 = ent
        .plateforme_facturer(etab, d(2027, 12, 1), &ed)
        .await
        .unwrap()
        .unwrap();
    let c = ent.contrat_vue(etab).await.unwrap();
    assert!(
        c.factures
            .iter()
            .find(|f| f.numero == f3)
            .unwrap()
            .ttc_centimes
            < 144_000
    );
    ent.plateforme_contrat_terminer(etab, d(2027, 12, 30))
        .await
        .unwrap();
    let o = ent.ouverture(etab).await.unwrap();
    assert!(o.personnels_ferme && o.familles_ferme && o.admet(Role::Direction));

    // Même organisme : le lien se partage, jamais les données.
    sqlx::query("INSERT INTO ent_etablissement (id, slug, nom) VALUES ($1, $2, 'Lycée voisin') ON CONFLICT DO NOTHING")
        .bind(cast.etablissement_id)
        .bind(format!("ms2v-{}", &cast.etablissement_id.simple().to_string()[..10]))
        .execute(ent.pool())
        .await
        .unwrap();
    let org = ent
        .plateforme_organisme_lier(etab, cast.etablissement_id)
        .await
        .unwrap();
    assert_eq!(
        ent.plateforme_organisme_lier(cast.etablissement_id, etab)
            .await
            .unwrap(),
        org
    );
}
