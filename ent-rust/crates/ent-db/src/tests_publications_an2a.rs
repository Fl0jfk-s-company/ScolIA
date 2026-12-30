//! Socle 17 (annonces), lot AN2a : cycle de vie contre la base locale (feature `labo`).
//! Quatre yeux, programmation et reconfirmation, expiration, épingle, corrections et historique.

use super::*;
use crate::publications::{ConfirmationPublication, ModifierPublication};
use crate::publications_an2a::{CorrectionPublication, ProgrammerPublication};
use crate::tests_evaluations::labo;
use chrono::{Duration, Utc};
use domain_eleve::publication::{CreerPublication, CritereAudience, SensCritere, TypeCritere};
use ent_auth::Role;
use uuid::Uuid;

fn cmd(titre: &str, criteres: Vec<CritereAudience>) -> CreerPublication {
    CreerPublication {
        etablissement_id: Uuid::nil(),
        auteur_user_id: Uuid::nil(),
        nature: "annonce".into(),
        rubrique_code: None,
        titre: titre.into(),
        chapeau: None,
        corps: "Texte de la publication.".into(),
        public_vise: "responsables".into(),
        importance: "normale".into(),
        justification_importance: None,
        criteres,
    }
}

fn classe(id: Uuid) -> CritereAudience {
    CritereAudience {
        sens: SensCritere::Inclure,
        type_: TypeCritere::Classe,
        cible_id: Some(id),
    }
}

fn tout() -> CritereAudience {
    CritereAudience {
        sens: SensCritere::Inclure,
        type_: TypeCritere::Etablissement,
        cible_id: None,
    }
}

async fn classe_4b(ent: &PgEnt, etab: Uuid) -> Uuid {
    let (id,): (Uuid,) = sqlx::query_as(
        "SELECT c.id FROM ent_classe c
          WHERE c.etablissement_id = $1 AND lower(btrim(c.libelle)) = '4b'
            AND EXISTS (SELECT 1 FROM ent_affectation a WHERE a.etablissement_id = c.etablissement_id AND a.classe_id = c.id)
          ORDER BY c.id LIMIT 1",
    )
    .bind(etab)
    .fetch_one(ent.pool())
    .await
    .unwrap();
    id
}

async fn solder(ent: &PgEnt, etab: Uuid) {
    sqlx::query("UPDATE ent_notification_envoi SET statut = 'annule' WHERE etablissement_id = $1 AND statut = 'en_attente'")
        .bind(etab)
        .execute(ent.pool())
        .await
        .unwrap();
}

async fn conf(
    ent: &PgEnt,
    etab: Uuid,
    user: Uuid,
    role: &str,
    id: Uuid,
) -> ConfirmationPublication {
    let ap = ent
        .pub_apercu_for_actor(etab, user, role, id)
        .await
        .unwrap();
    ConfirmationPublication {
        empreinte: ap.empreinte,
        nb_destinataires: ap.nb_destinataires,
    }
}

async fn publier_classe(
    ent: &PgEnt,
    etab: Uuid,
    user: Uuid,
    role: &str,
    c: Uuid,
    titre: &str,
) -> Uuid {
    let v = ent
        .pub_creer_for_actor(etab, user, role, cmd(titre, vec![classe(c)]))
        .await
        .unwrap();
    let cf = conf(ent, etab, user, role, v.id).await;
    ent.pub_publier_for_actor(etab, user, role, v.id, cf)
        .await
        .unwrap();
    v.id
}

async fn nb_avis(ent: &PgEnt, id: Uuid) -> i64 {
    let (n,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_notification_envoi WHERE source_id = $1 AND cle_dedup LIKE 'pubcorr:%'")
            .bind(id)
            .fetch_one(ent.pool())
            .await
            .unwrap();
    n
}

#[tokio::test]
async fn quatre_yeux_etablissement_entier_renvoi_et_validation() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, rd) = (cast.direction.user_id, Role::Direction.as_str());
    let (adm, ra) = (cast.admin.user_id, Role::Admin.as_str());
    let v = ent
        .pub_creer_for_actor(etab, dir, rd, cmd("Fermeture exceptionnelle", vec![tout()]))
        .await
        .unwrap();
    let cf = conf(&ent, etab, dir, rd, v.id).await;
    // L'établissement entier ne part pas sans second regard, ni directement ni programmé.
    let r = ent
        .pub_publier_for_actor(etab, dir, rd, v.id, cf.clone())
        .await;
    assert!(
        matches!(r, Err(EntDbError::ConflitDossier(m)) if m.contains("validation")),
        "{r:?}"
    );
    let r = ent
        .pub_programmer_for_actor(
            etab,
            dir,
            rd,
            v.id,
            ProgrammerPublication {
                quand: Utc::now() + Duration::hours(2),
                empreinte: cf.empreinte.clone(),
                nb_destinataires: cf.nb_destinataires,
            },
        )
        .await;
    assert!(matches!(r, Err(EntDbError::ConflitDossier(_))), "{r:?}");
    // Soumise : plus modifiable, invisible des autres tant qu'elle n'est pas soumise, visible du valideur ensuite.
    let s = ent
        .pub_soumettre_for_actor(etab, dir, rd, v.id)
        .await
        .unwrap();
    assert_eq!(s.statut, "soumise");
    let m = ModifierPublication {
        titre: "x".into(),
        chapeau: None,
        corps: "y".into(),
        criteres: None,
    };
    assert!(
        ent.pub_modifier_for_actor(etab, dir, rd, v.id, m)
            .await
            .is_err(),
        "une soumise ne se modifie pas"
    );
    assert!(
        ent.pub_a_valider_for_actor(etab, dir, rd)
            .await
            .unwrap()
            .iter()
            .all(|p| p.id != v.id),
        "pas sa propre file"
    );
    assert!(ent
        .pub_a_valider_for_actor(etab, adm, ra)
        .await
        .unwrap()
        .iter()
        .any(|p| p.id == v.id));
    // Jamais l'auteur lui-même.
    assert!(matches!(
        ent.pub_valider_for_actor(etab, dir, rd, v.id, cf.clone())
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.pub_renvoyer_for_actor(etab, dir, rd, v.id, "ok").await,
        Err(EntDbError::Forbidden)
    ));
    // Le valideur voit l'aperçu exact ; une empreinte fausse est refusée ; le renvoi exige un commentaire.
    let cv = conf(&ent, etab, adm, ra, v.id).await;
    assert_eq!(
        cv.empreinte, cf.empreinte,
        "même aperçu pour l'auteur et le valideur"
    );
    let faux = ConfirmationPublication {
        empreinte: "0".repeat(64),
        nb_destinataires: cv.nb_destinataires,
    };
    assert!(matches!(
        ent.pub_valider_for_actor(etab, adm, ra, v.id, faux).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    assert!(ent
        .pub_renvoyer_for_actor(etab, adm, ra, v.id, "  ")
        .await
        .is_err());
    let r = ent
        .pub_renvoyer_for_actor(etab, adm, ra, v.id, "Préciser la date de réouverture")
        .await
        .unwrap();
    assert_eq!(r.statut, "renvoyee");
    // Renvoyée : privée de l'auteur, modifiable, resoumise.
    assert!(
        ent.pub_lire_une_for_actor(etab, adm, ra, v.id)
            .await
            .is_err(),
        "renvoi privé de l'auteur"
    );
    ent.pub_modifier_for_actor(
        etab,
        dir,
        rd,
        v.id,
        ModifierPublication {
            titre: "Fermeture exceptionnelle le 12".into(),
            chapeau: None,
            corps: "Réouverture le 13.".into(),
            criteres: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        ent.pub_soumettre_for_actor(etab, dir, rd, v.id)
            .await
            .unwrap()
            .statut,
        "soumise"
    );
    let cv = conf(&ent, etab, adm, ra, v.id).await;
    let ok = ent
        .pub_valider_for_actor(etab, adm, ra, v.id, cv.clone())
        .await
        .unwrap();
    assert_eq!(ok.statut, "validee");
    // Validée : seul l'auteur publie, avec confirmation recalculée.
    assert!(ent
        .pub_publier_for_actor(etab, adm, ra, v.id, cv.clone())
        .await
        .is_err());
    let p = ent
        .pub_publier_for_actor(etab, dir, rd, v.id, cv)
        .await
        .unwrap();
    assert_eq!(p.statut, "publiee");
    // Une publication validée ne se corrige pas seule.
    let c = CorrectionPublication {
        titre: "Fermeture le 12".into(),
        chapeau: None,
        corps: "Autre texte".into(),
        type_correction: "forme".into(),
        motif: "Coquille".into(),
    };
    assert!(matches!(
        ent.pub_corriger_for_actor(etab, dir, rd, v.id, c).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    // Le journal garde tous les actes, dans l'ordre.
    let h = ent
        .pub_historique_for_actor(etab, dir, rd, v.id)
        .await
        .unwrap();
    let actes: Vec<&str> = h.actes.iter().map(|a| a.acte.as_str()).collect();
    for attendu in [
        "creee", "soumise", "renvoyee", "modifiee", "validee", "publiee",
    ] {
        assert!(actes.contains(&attendu), "{attendu} absent de {actes:?}");
    }
    solder(&ent, etab).await;
}

#[tokio::test]
async fn programmation_echeance_reconfirmation_et_annulation() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, rd) = (cast.direction.user_id, Role::Direction.as_str());
    let c4b = classe_4b(&ent, etab).await;
    let jour = domain_eleve::horloge::jour_paris();
    let prog = |cf: &ConfirmationPublication, h: i64| ProgrammerPublication {
        quand: Utc::now() + Duration::hours(h),
        empreinte: cf.empreinte.clone(),
        nb_destinataires: cf.nb_destinataires,
    };
    // Heure trop proche : refusée.
    let a = ent
        .pub_creer_for_actor(etab, dir, rd, cmd("Réunion A", vec![classe(c4b)]))
        .await
        .unwrap();
    let cf = conf(&ent, etab, dir, rd, a.id).await;
    let mut trop_tot = prog(&cf, 0);
    trop_tot.quand = Utc::now() + Duration::minutes(1);
    assert!(ent
        .pub_programmer_for_actor(etab, dir, rd, a.id, trop_tot)
        .await
        .is_err());
    // Programmée : rien n'est encore écrit chez les destinataires ; avant l'heure, rien ne part.
    let p = ent
        .pub_programmer_for_actor(etab, dir, rd, a.id, prog(&cf, 2))
        .await
        .unwrap();
    assert_eq!((p.statut.as_str(), p.nb_destinataires), ("programmee", 0));
    let r = ent
        .pub_executer_echeances(etab, Utc::now(), jour)
        .await
        .unwrap();
    assert_eq!((r.publiees, r.a_reconfirmer), (0, 0));
    // Une programmée ne se publie pas à la main, ne se modifie pas.
    assert!(ent
        .pub_publier_for_actor(etab, dir, rd, a.id, cf.clone())
        .await
        .is_err());
    // À l'heure dite : publiée par l'exécution.
    let r = ent
        .pub_executer_echeances(etab, Utc::now() + Duration::hours(3), jour)
        .await
        .unwrap();
    assert_eq!((r.publiees, r.a_reconfirmer), (1, 0), "{r:?}");
    let vue = ent
        .pub_lire_une_for_actor(etab, dir, rd, a.id)
        .await
        .unwrap();
    assert_eq!(vue.statut, "publiee");
    assert!(vue.nb_destinataires > 0);
    // Audience qui a varié de plus de 5 % : reconfirmation, rien ne part.
    let b = ent
        .pub_creer_for_actor(etab, dir, rd, cmd("Réunion B", vec![classe(c4b)]))
        .await
        .unwrap();
    let cf = conf(&ent, etab, dir, rd, b.id).await;
    ent.pub_programmer_for_actor(etab, dir, rd, b.id, prog(&cf, 2))
        .await
        .unwrap();
    sqlx::query("UPDATE ent_pub_publication SET programmee_nb_destinataires = 1000 WHERE id = $1")
        .bind(b.id)
        .execute(ent.pool())
        .await
        .unwrap();
    let r = ent
        .pub_executer_echeances(etab, Utc::now() + Duration::hours(3), jour)
        .await
        .unwrap();
    assert_eq!((r.publiees, r.a_reconfirmer), (0, 1), "{r:?}");
    let vue = ent
        .pub_lire_une_for_actor(etab, dir, rd, b.id)
        .await
        .unwrap();
    assert_eq!(
        (vue.statut.as_str(), vue.nb_destinataires),
        ("programmee", 0)
    );
    // Elle n'est pas rejouée à chaque passage ; l'auteur reconfirme (aperçu neuf) et publie.
    let r = ent
        .pub_executer_echeances(etab, Utc::now() + Duration::hours(4), jour)
        .await
        .unwrap();
    assert_eq!((r.publiees, r.a_reconfirmer), (0, 0));
    let cf = conf(&ent, etab, dir, rd, b.id).await;
    assert_eq!(
        ent.pub_publier_for_actor(etab, dir, rd, b.id, cf)
            .await
            .unwrap()
            .statut,
        "publiee"
    );
    // Annulation : retour au brouillon ; elle se retire aussi depuis « programmée ».
    let c = ent
        .pub_creer_for_actor(etab, dir, rd, cmd("Réunion C", vec![classe(c4b)]))
        .await
        .unwrap();
    let cf = conf(&ent, etab, dir, rd, c.id).await;
    ent.pub_programmer_for_actor(etab, dir, rd, c.id, prog(&cf, 2))
        .await
        .unwrap();
    let ann = ent
        .pub_annuler_programmation_for_actor(etab, dir, rd, c.id)
        .await
        .unwrap();
    assert_eq!(ann.statut, "brouillon");
    ent.pub_programmer_for_actor(etab, dir, rd, c.id, prog(&cf, 2))
        .await
        .unwrap();
    assert_eq!(
        ent.pub_retirer_for_actor(etab, dir, rd, c.id, "Annulée")
            .await
            .unwrap()
            .statut,
        "retiree"
    );
    let r = ent
        .pub_executer_echeances(etab, Utc::now() + Duration::hours(5), jour)
        .await
        .unwrap();
    assert_eq!(r.publiees, 0, "une retirée ne part pas");
    solder(&ent, etab).await;
}

#[tokio::test]
async fn expiration_epingle_correction_et_historique() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, rd) = (cast.direction.user_id, Role::Direction.as_str());
    let (lily, rp) = (cast.parent_lea.user_id, Role::Parent.as_str());
    let c4b = classe_4b(&ent, etab).await;
    let jour = domain_eleve::horloge::jour_paris();
    let (a, b, c) = (
        publier_classe(&ent, etab, dir, rd, c4b, "Épingle A").await,
        publier_classe(&ent, etab, dir, rd, c4b, "Épingle B").await,
        publier_classe(&ent, etab, dir, rd, c4b, "Épingle C").await,
    );
    // Épingle : 30 jours au plus, deux au plus par destinataire.
    assert!(ent
        .pub_epingler_for_actor(etab, dir, rd, a, Some(jour + Duration::days(31)))
        .await
        .is_err());
    ent.pub_epingler_for_actor(etab, dir, rd, a, Some(jour + Duration::days(10)))
        .await
        .unwrap();
    ent.pub_epingler_for_actor(etab, dir, rd, b, Some(jour + Duration::days(10)))
        .await
        .unwrap();
    let r = ent
        .pub_epingler_for_actor(etab, dir, rd, c, Some(jour + Duration::days(10)))
        .await;
    assert!(matches!(r, Err(EntDbError::ConflitDossier(_))), "{r:?}");
    // Épinglées d'abord dans le fil du parent ; la désépingle libère la place.
    let fil = ent.pub_fil_for_actor(etab, lily, rp).await.unwrap();
    let rang = |id: Uuid| fil.iter().position(|p| p.id == id);
    assert!(rang(a).unwrap() < rang(c).unwrap() && rang(b).unwrap() < rang(c).unwrap());
    assert!(fil.iter().find(|p| p.id == a).unwrap().epinglee);
    ent.pub_epingler_for_actor(etab, dir, rd, a, None)
        .await
        .unwrap();
    ent.pub_epingler_for_actor(etab, dir, rd, c, Some(jour + Duration::days(1)))
        .await
        .unwrap();

    // Correction : la forme ne renvoie rien ; le fond prévient les seuls lecteurs et notifiés.
    ent.pub_marquer_lue_for_actor(etab, lily, rp, b)
        .await
        .unwrap();
    assert!(
        ent.pub_fil_for_actor(etab, lily, rp)
            .await
            .unwrap()
            .iter()
            .find(|p| p.id == b)
            .unwrap()
            .lue
    );
    let corr = |titre: &str, corps: &str, t: &str, m: &str| CorrectionPublication {
        titre: titre.into(),
        chapeau: None,
        corps: corps.into(),
        type_correction: t.into(),
        motif: m.into(),
    };
    assert!(
        ent.pub_corriger_for_actor(
            etab,
            dir,
            rd,
            b,
            corr("Épingle B", "Texte de la publication.", "forme", "rien")
        )
        .await
        .is_err(),
        "sans changement"
    );
    assert!(
        ent.pub_corriger_for_actor(
            etab,
            dir,
            rd,
            b,
            corr("Épingle B", "Autre texte", "forme", " ")
        )
        .await
        .is_err(),
        "motif exigé"
    );
    assert!(ent
        .pub_corriger_for_actor(
            etab,
            dir,
            rd,
            b,
            corr("Épingle B", "Autre texte", "autre", "x")
        )
        .await
        .is_err());
    let v2 = ent
        .pub_corriger_for_actor(
            etab,
            dir,
            rd,
            b,
            corr(
                "Épingle B",
                "Texte avec une coquille en moins.",
                "forme",
                "Coquille",
            ),
        )
        .await
        .unwrap();
    assert_eq!(v2.version, 2);
    assert_eq!(
        nb_avis(&ent, b).await,
        0,
        "correction de forme : rien n'est renvoyé"
    );
    assert!(
        ent.pub_fil_for_actor(etab, lily, rp)
            .await
            .unwrap()
            .iter()
            .find(|p| p.id == b)
            .unwrap()
            .lue,
        "la forme garde la lecture"
    );
    let v3 = ent
        .pub_corriger_for_actor(
            etab,
            dir,
            rd,
            b,
            corr(
                "Épingle B",
                "La réunion a lieu à 19 h.",
                "fond",
                "Heure erronée",
            ),
        )
        .await
        .unwrap();
    assert_eq!(v3.version, 3);
    assert!(
        nb_avis(&ent, b).await >= 1,
        "correction de fond : avis aux lecteurs"
    );
    assert!(
        !ent.pub_fil_for_actor(etab, lily, rp)
            .await
            .unwrap()
            .iter()
            .find(|p| p.id == b)
            .unwrap()
            .lue,
        "le fond demande une nouvelle lecture"
    );
    // Aucun avis pour une publication que personne n'a ni lue ni reçue par notification (A).
    sqlx::query("UPDATE ent_notification_envoi SET statut = 'annule' WHERE source_id = $1")
        .bind(a)
        .execute(ent.pool())
        .await
        .unwrap();
    ent.pub_corriger_for_actor(
        etab,
        dir,
        rd,
        a,
        corr("Épingle A", "Nouveau fond.", "fond", "Changement"),
    )
    .await
    .unwrap();
    assert_eq!(nb_avis(&ent, a).await, 0);
    ent.pub_marquer_lue_for_actor(etab, lily, rp, b)
        .await
        .unwrap();
    assert!(
        ent.pub_fil_for_actor(etab, lily, rp)
            .await
            .unwrap()
            .iter()
            .find(|p| p.id == b)
            .unwrap()
            .lue,
        "relue"
    );
    // Historique : les trois versions restent, la courante est marquée, le motif est gardé.
    let h = ent
        .pub_historique_for_actor(etab, dir, rd, b)
        .await
        .unwrap();
    assert_eq!(h.versions.len(), 3);
    assert!(h.versions[2].courante && !h.versions[0].courante);
    assert_eq!(h.versions[2].motif.as_deref(), Some("Heure erronée"));
    assert!(h.actes.iter().filter(|x| x.acte == "corrigee").count() == 2);
    // Un parent n'a pas l'historique.
    assert!(ent
        .pub_historique_for_actor(etab, lily, rp, b)
        .await
        .is_err());

    // Expiration : l'échéance sort du fil, pas de l'historique de la personne ; une expirée ne se retire ni ne se corrige.
    assert!(ent
        .pub_regler_affichage_for_actor(etab, dir, rd, c, Some(jour - Duration::days(1)))
        .await
        .is_err());
    ent.pub_regler_affichage_for_actor(etab, dir, rd, c, Some(jour))
        .await
        .unwrap();
    let r = ent
        .pub_executer_echeances(etab, Utc::now(), jour)
        .await
        .unwrap();
    assert_eq!(r.expirees, 0, "dernier jour d'affichage : encore en ligne");
    let r = ent
        .pub_executer_echeances(etab, Utc::now(), jour + Duration::days(1))
        .await
        .unwrap();
    assert_eq!(r.expirees, 1, "{r:?}");
    assert!(ent
        .pub_fil_for_actor(etab, lily, rp)
        .await
        .unwrap()
        .iter()
        .all(|p| p.id != c));
    assert_eq!(
        ent.pub_lire_une_for_actor(etab, dir, rd, c)
            .await
            .unwrap()
            .statut,
        "expiree"
    );
    assert!(ent
        .pub_retirer_for_actor(etab, dir, rd, c, "trop tard")
        .await
        .is_err());
    assert!(ent
        .pub_corriger_for_actor(etab, dir, rd, c, corr("Épingle C", "Autre", "fond", "x"))
        .await
        .is_err());
    let r = ent
        .pub_executer_echeances(etab, Utc::now(), jour + Duration::days(1))
        .await
        .unwrap();
    assert_eq!(r.expirees, 0, "idempotent");
    solder(&ent, etab).await;
}
