//! L26 : page de fin de contrat, suppression réelle d'un établissement (voisin intact), comptes inactifs.

use super::*;
use crate::conservation_suppression_ent::SuppresseurEnt;
use crate::droits_repo::{Droit, RoleSaisie};
use chrono::{Duration, Utc};
use ent_auth::{Action, Portee};
use uuid::Uuid;

const DIR: &str = "direction";

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(crate::tests_rls_stricte::labo_selon_mode(&url, |e| e.install_mail_dry_run()).await)
}

async fn approbateur(ent: &PgEnt, cast: &LaboCast, compte: Uuid) -> Uuid {
    let etab = cast.etablissement_id;
    let droit = |action| Droit {
        action,
        portee: Portee::Etablissement,
        cibles: vec![],
    };
    let role = ent
        .creer_role_for_actor(
            etab,
            cast.admin.user_id,
            "admin",
            RoleSaisie {
                nom: format!("Approbateur {}", &Uuid::new_v4().simple().to_string()[..6]),
                description: None,
                modele: None,
                droits: vec![
                    droit(Action::ConformiteLire),
                    droit(Action::ConservationFinContratApprouver),
                ],
            },
        )
        .await
        .expect("rôle");
    ent.attribuer_role_for_actor(etab, cast.admin.user_id, "admin", role.id, compte, None)
        .await
        .expect("attribution");
    compte
}

#[tokio::test]
async fn l26_page_droits_et_approbation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    assert!(ent
        .conservation_fin_page(etab, cast.prof.user_id, "prof")
        .await
        .is_err());
    let p = ent.conservation_fin_page(etab, dir, DIR).await.unwrap();
    assert!(p.en_cours.is_none() && p.blocages.is_empty(), "{p:?}");

    let a = approbateur(&ent, &cast, cast.comptas[0].user_id).await;
    ent.conservation_annoncer_fin_contrat(etab, dir, DIR, j, j)
        .await
        .unwrap();
    ent.conservation_verifier_export_final(etab, dir, DIR, "manifeste-l26")
        .await
        .unwrap();
    ent.conservation_approuver_suppression(etab, a, "personnel")
        .await
        .unwrap();
    // L'approbateur seul lit la page et s'y voit ; la direction non.
    let pa = ent
        .conservation_fin_page(etab, a, "personnel")
        .await
        .unwrap()
        .en_cours
        .unwrap();
    assert_eq!(
        (pa.approbations, pa.approuve_par_moi, pa.export_verifie),
        (1, true, true)
    );
    let pd = ent
        .conservation_fin_page(etab, dir, DIR)
        .await
        .unwrap()
        .en_cours
        .unwrap();
    assert!(!pd.approuve_par_moi && !pd.archives_remises);

    crate::tests_rgpd_g7::demande_ouverte(&ent, &cast, cast.eleve_lea_id).await;
    let p = ent.conservation_fin_page(etab, dir, DIR).await.unwrap();
    assert!(
        p.blocages.iter().any(|b| b.contains("demande")),
        "{:?}",
        p.blocages
    );

    let mes = ent
        .conformite_mes_etablissements(etab, dir, DIR)
        .await
        .unwrap();
    let ici = mes
        .iter()
        .find(|e| e.etablissement_id == etab)
        .expect("établissement courant");
    assert!(ici.courant && ici.demandes_ouvertes >= 1);
    assert!(ent
        .conformite_mes_etablissements(etab, cast.prof.user_id, "prof")
        .await
        .unwrap()
        .iter()
        .all(|e| e.etablissement_id != etab));
}

#[tokio::test]
async fn l26_suppression_reelle_le_voisin_reste_intact() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let voisin = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let (etab, autre, dir) = (
        cast.etablissement_id,
        voisin.etablissement_id,
        cast.direction.user_id,
    );
    let j = ent.aujourdhui_etablissement(etab).await.unwrap();
    // L'exploitation se connecte avec le rôle propriétaire.
    let mut admin = PgEnt::from_pool(ent.pool_verif().clone());
    // Stockage en mémoire : la base d'essai est partagée, son journal vit dans les stockages de plusieurs essais.
    admin.install_mail_dry_run();
    let suppresseur = SuppresseurEnt::new(&admin);
    let avant = suppresseur.essai_a_blanc(etab).await.unwrap();
    assert!(
        avant.get("ent_membership").copied().unwrap_or(0) > 0 && avant.len() > 5,
        "{avant:?}"
    );

    ent.conservation_annoncer_fin_contrat(etab, dir, DIR, j, j)
        .await
        .unwrap();
    ent.conservation_verifier_export_final(etab, dir, DIR, "manifeste-l26")
        .await
        .unwrap();
    assert!(
        admin
            .conservation_supprimer_etablissement(etab, j, &suppresseur)
            .await
            .is_err(),
        "sans approbation"
    );
    for compte in [cast.comptas[0].user_id, cast.comptas[1].user_id] {
        let a = approbateur(&ent, &cast, compte).await;
        ent.conservation_approuver_suppression(etab, a, "personnel")
            .await
            .unwrap();
    }
    ent.conservation_constater_remise_archives(etab, dir, DIR, "Archives départementales", j)
        .await
        .unwrap();
    assert_eq!(
        suppresseur
            .essai_a_blanc(etab)
            .await
            .unwrap()
            .get("ent_membership"),
        avant.get("ent_membership"),
        "le refus n'a rien supprimé"
    );
    let voisin_avant = suppresseur.essai_a_blanc(autre).await.unwrap();

    // Le voisin écrit pendant toute la suppression, dans des tables qu'elle vide : elle ne l'attend pas, il ne l'attend pas.
    let mut voisin_ecrit = ent.pool_verif().begin().await.unwrap();
    for t in ["ent_eleve", "ent_membership", "ent_journal_modif"] {
        sqlx::query(&format!("LOCK TABLE {t} IN ROW EXCLUSIVE MODE"))
            .execute(&mut *voisin_ecrit)
            .await
            .unwrap();
    }
    let att = tokio::time::timeout(
        std::time::Duration::from_secs(50),
        admin.conservation_supprimer_etablissement(etab, j, &suppresseur),
    )
    .await
    .expect("la suppression attend un autre établissement");
    voisin_ecrit.rollback().await.unwrap();
    let att = att.unwrap_or_else(|e| panic!("{e} {:?}", suppresseur.derniere_erreur()));
    assert_eq!(att.approbations, 2);
    assert!(suppresseur.bilan().lignes.values().sum::<i64>() > 0);
    let reste = suppresseur.essai_a_blanc(etab).await.unwrap();
    assert!(reste.is_empty(), "{reste:?}");
    assert_eq!(
        suppresseur.essai_a_blanc(autre).await.unwrap(),
        voisin_avant,
        "voisin intact"
    );

    // La preuve reste.
    let (etat, approbations): (String, i64) = sqlx::query_as(
        "SELECT f.etat, (SELECT count(*) FROM cons_fin_contrat_approbation a WHERE a.etablissement_id = $1)
           FROM cons_fin_contrat f WHERE f.etablissement_id = $1",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((etat.as_str(), approbations), ("supprimee", 2));
}

/// Compte « parent » sans connexion depuis quatre ans.
async fn vieux_compte(ent: &PgEnt, etab: Uuid) -> (Uuid, String) {
    let email = format!("l26-{}@labo.invalid", Uuid::new_v4().simple());
    let user = ent
        .register_user(&email, LABO_PASSWORD, Some("Compte ancien"), etab, "parent")
        .await
        .unwrap()
        .id;
    sqlx::query("UPDATE ent_user SET created_at = now() - interval '4 years', updated_at = now() - interval '4 years' WHERE id = $1")
        .bind(user)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    (user, email)
}

async fn detacher(ent: &PgEnt, user: Uuid) {
    sqlx::query("DELETE FROM ent_membership WHERE user_id = $1")
        .bind(user)
        .execute(ent.pool_verif())
        .await
        .unwrap();
}

async fn adresse(ent: &PgEnt, user: Uuid) -> String {
    sqlx::query_scalar("SELECT email FROM ent_user WHERE id = $1")
        .bind(user)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

async fn prevenu(ent: &PgEnt, user: Uuid) -> bool {
    sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_compte_inactivite WHERE user_id = $1)")
        .bind(user)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

#[tokio::test]
async fn l26_compte_inactif_prevenu_puis_anonymise() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (parti, email_parti) = vieux_compte(&ent, etab).await;
    let (rattache, email_rattache) = vieux_compte(&ent, etab).await;
    let (revenu, email_revenu) = vieux_compte(&ent, etab).await;
    detacher(&ent, parti).await;
    detacher(&ent, revenu).await;
    let maintenant = Utc::now();

    ent.comptes_inactifs_prevenir(maintenant).await.unwrap();
    assert!(prevenu(&ent, parti).await && prevenu(&ent, revenu).await);
    assert!(
        !prevenu(&ent, rattache).await,
        "un compte rattaché n'est jamais visé"
    );
    ent.comptes_inactifs_anonymiser(maintenant).await.unwrap();
    assert_eq!(
        adresse(&ent, parti).await,
        email_parti,
        "le préavis court encore"
    );

    // L'un retrouve un rattachement : il sort de la liste.
    sqlx::query(
        "INSERT INTO ent_membership (user_id, etablissement_id, role) VALUES ($1, $2, 'parent')",
    )
    .bind(revenu)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let etat = ent
        .comptes_inactifs_anonymiser(maintenant + Duration::days(31))
        .await
        .unwrap();
    assert!(etat.anonymises >= 1);
    assert!(adresse(&ent, parti).await.ends_with("@anonyme.invalid"));
    assert!(ent.login(&email_parti, LABO_PASSWORD, etab).await.is_err());
    assert_eq!(adresse(&ent, revenu).await, email_revenu);
    assert!(!prevenu(&ent, revenu).await);
    assert_eq!(adresse(&ent, rattache).await, email_rattache);
}
