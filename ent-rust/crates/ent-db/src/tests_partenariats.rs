//! Partenariats, contre la base locale (feature `labo`).

use chrono::{Duration, NaiveDate, Utc};
use ent_types::partenariats::*;
use uuid::Uuid;

use super::tests_inscriptions::labo;
use super::tests_periscolaire_suites::parent_de;
use crate::eleve_confidentialite::PoserConfidentialite;

fn fiche() -> PartOffreBody {
    PartOffreBody {
        titre: "Stage d'anglais".into(),
        partenaire: "Association".into(),
        engagement: "Je m'engage à régler.".into(),
        signature_requise: true,
        questions: vec!["Régime alimentaire ?".into()],
        places_max: Some(2),
        inscription_en_ligne: true,
        catalogue_public: true,
        ..Default::default()
    }
}

#[tokio::test]
async fn offre_publication_creneaux_et_inscriptions_de_l_equipe() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = (c.cpe.user_id, "cpe");
    let id = ent.part_creer(etab, a, ar, &fiche()).await.unwrap();
    // Un brouillon n'est pas au catalogue.
    assert!(ent
        .part_publiques(etab)
        .await
        .unwrap()
        .iter()
        .all(|o| o.id != id));
    ent.part_statut(etab, a, ar, id, "publie").await.unwrap();
    let publique = ent
        .part_publiques(etab)
        .await
        .unwrap()
        .into_iter()
        .find(|o| o.id == id)
        .expect("publiée");
    assert_eq!(publique.places_restantes, Some(2));

    let debut = Utc::now() + Duration::days(8);
    let creneau = ent
        .part_ajouter_date(
            etab,
            a,
            ar,
            id,
            &PartDateBody {
                nature: "creneau".into(),
                titre: "Groupe 1".into(),
                debut,
                fin: debut + Duration::hours(1),
                lieu: "Salle 3".into(),
                places: Some(1),
            },
        )
        .await
        .unwrap();
    let eleve = c.eleve_lea_id;
    let lot = PartLotBody {
        classes: vec![],
        eleves: vec![eleve],
    };
    assert_eq!(
        ent.part_inscrire_lot(etab, a, ar, id, &lot).await.unwrap(),
        1
    );
    // Rejouer n'inscrit pas deux fois.
    assert_eq!(
        ent.part_inscrire_lot(etab, a, ar, id, &lot).await.unwrap(),
        0
    );
    let inscription = ent.part_detail(etab, a, ar, id).await.unwrap().inscriptions[0].id;
    ent.part_decider(
        etab,
        a,
        ar,
        inscription,
        &PartDecisionBody {
            paiement: Some("regle".into()),
            creneau_id: Some(creneau),
            note: Some("=1+1".into()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let d = ent.part_detail(etab, a, ar, id).await.unwrap();
    assert_eq!(d.dates[0].pris, 1);
    assert_eq!(d.inscriptions[0].paiement, "regle");
    let csv = ent.part_export(etab, a, ar, id).await.unwrap();
    assert!(!csv.contains(";=1+1"), "pas de formule dans le tableur");

    // Annuler le créneau libère la place.
    ent.part_annuler_date(etab, a, ar, creneau).await.unwrap();
    let d = ent.part_detail(etab, a, ar, id).await.unwrap();
    assert_eq!(d.inscriptions[0].creneau_id, None);
    // Une offre avec inscriptions s'archive, elle ne s'efface pas ; ses questions ne changent plus.
    assert!(ent.part_supprimer(etab, a, ar, id).await.is_err());
    let mut autre = fiche();
    autre.questions = vec![];
    assert!(ent.part_modifier(etab, a, ar, id, &autre).await.is_err());

    // Ni un professeur ni un inconnu ne gèrent les offres ; un compte sans enfant n'inscrit personne.
    assert!(ent.part_liste(etab, Uuid::new_v4(), "prof").await.is_err());
    assert!(ent
        .part_inscrire_famille(
            etab,
            Uuid::new_v4(),
            "parent",
            id,
            &PartInscrireBody {
                eleve_id: eleve,
                contact_email: "x@exemple.test".into(),
                ..Default::default()
            },
        )
        .await
        .is_err());
}

#[tokio::test]
async fn un_eleve_protege_n_est_pas_nomme_a_un_tiers_dans_les_partenariats() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = (c.cpe.user_id, "cpe");
    let id = ent.part_creer(etab, a, ar, &fiche()).await.unwrap();
    let lot = PartLotBody {
        classes: vec![],
        eleves: vec![c.eleve_lea_id],
    };
    assert_eq!(
        ent.part_inscrire_lot(etab, a, ar, id, &lot).await.unwrap(),
        1
    );
    let inscription = ent.part_detail(etab, a, ar, id).await.unwrap().inscriptions[0].id;
    ent.poser_confidentialite_a(
        "direction",
        PoserConfidentialite {
            etablissement_id: etab,
            eleve_id: c.eleve_lea_id,
            motif: "Mesure de protection".into(),
            mesures: vec![],
            du: NaiveDate::from_ymd_opt(2026, 1, 1),
            au: None,
            acteur: c.direction.user_id,
        },
        Utc::now(),
    )
    .await
    .unwrap();

    let d = ent.part_detail(etab, a, ar, id).await.unwrap();
    assert!(d.masques == 1 && d.inscriptions.is_empty());
    assert!(ent
        .part_decider(etab, a, ar, inscription, &PartDecisionBody::default())
        .await
        .is_err());
    // Une autre offre : le lot ne l'inscrit pas.
    let autre = ent.part_creer(etab, a, ar, &fiche()).await.unwrap();
    assert_eq!(
        ent.part_inscrire_lot(etab, a, ar, autre, &lot)
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn parents_separes_et_parent_sous_interdiction() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = (c.cpe.user_id, "cpe");
    let id = ent.part_creer(etab, a, ar, &fiche()).await.unwrap();
    ent.part_statut(etab, a, ar, id, "publie").await.unwrap();
    let e = c.eleve_lea_id;
    let (saisit, autre) = (
        parent_de(&ent, etab, e).await,
        parent_de(&ent, etab, e).await,
    );
    let demande = PartInscrireBody {
        eleve_id: e,
        reponses: vec!["Sans porc".into()],
        engagement_accepte: true,
        signature: "Parent Un".into(),
        contact_email: "un@exemple.test".into(),
        ..Default::default()
    };
    ent.part_inscrire_famille(etab, saisit, "parent", id, &demande)
        .await
        .unwrap();

    let sienne = ent.part_famille(etab, saisit, "parent").await.unwrap();
    assert_eq!(sienne.inscriptions[0].contact_email, "un@exemple.test");
    let vue = ent.part_famille(etab, autre, "parent").await.unwrap();
    let i = &vue.inscriptions[0];
    assert!(i.contact_email.is_empty() && i.signature.is_empty() && i.reponses.is_empty());

    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         SELECT gen_random_uuid(), $1, $2, personne_id, ARRAY['remise'], 'decision_justice', 'Prévenir', ent_aujourdhui_etab($1), $4
           FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
    )
    .bind(etab)
    .bind(e)
    .bind(autre)
    .bind(c.direction.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let vue = ent.part_famille(etab, autre, "parent").await.unwrap();
    assert!(vue.inscriptions.is_empty() && vue.offres.is_empty());
    assert!(ent
        .part_annuler_famille(etab, autre, "parent", i.id)
        .await
        .is_err());
    assert!(ent
        .part_creneau_famille(etab, autre, "parent", i.id, None)
        .await
        .is_err());
    assert!(ent
        .part_inscrire_famille(etab, autre, "parent", id, &demande)
        .await
        .is_err());
}

#[tokio::test]
async fn creneaux_passes_et_information_des_familles() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = (c.cpe.user_id, "cpe");
    let id = ent.part_creer(etab, a, ar, &fiche()).await.unwrap();
    ent.part_statut(etab, a, ar, id, "publie").await.unwrap();
    let passe = ent
        .part_ajouter_date(etab, a, ar, id, &creneau(-2))
        .await
        .unwrap();
    let futur = ent
        .part_ajouter_date(etab, a, ar, id, &creneau(5))
        .await
        .unwrap();
    let e = c.eleve_lea_id;
    let parent = parent_de(&ent, etab, e).await;
    assert!(ent
        .part_inscrire_famille(
            etab,
            parent,
            "parent",
            id,
            &demande(e, passe, "p@exemple.test")
        )
        .await
        .is_err());
    let inscription = ent
        .part_inscrire_famille(
            etab,
            parent,
            "parent",
            id,
            &demande(e, futur, "p@exemple.test"),
        )
        .await
        .unwrap();
    // Ni retirer le créneau, ni en prendre un passé.
    for choix in [None, Some(passe)] {
        assert!(ent
            .part_creneau_famille(etab, parent, "parent", inscription, choix)
            .await
            .is_err());
    }
    // L'équipe place après coup.
    let place = PartDecisionBody {
        creneau_id: Some(passe),
        ..Default::default()
    };
    ent.part_decider(etab, a, ar, inscription, &place)
        .await
        .unwrap();

    // Inscription par l'équipe : le responsable est prévenu dans l'application.
    let autre = ent.part_creer(etab, a, ar, &fiche()).await.unwrap();
    let lot = PartLotBody {
        classes: vec![],
        eleves: vec![e],
    };
    assert_eq!(
        ent.part_inscrire_lot(etab, a, ar, autre, &lot)
            .await
            .unwrap(),
        1
    );
    assert_eq!(notifications(&ent, etab, parent).await, 1);
}

fn creneau(dans_jours: i64) -> PartDateBody {
    let debut = Utc::now() + Duration::days(dans_jours);
    PartDateBody {
        nature: "creneau".into(),
        titre: "Groupe".into(),
        debut,
        fin: debut + Duration::hours(1),
        lieu: "Salle".into(),
        places: None,
    }
}

fn demande(eleve: Uuid, creneau: Uuid, adresse: &str) -> PartInscrireBody {
    PartInscrireBody {
        eleve_id: eleve,
        creneau_id: Some(creneau),
        reponses: vec!["Aucun".into()],
        engagement_accepte: true,
        signature: "Parent".into(),
        contact_email: adresse.into(),
    }
}

async fn notifications(ent: &crate::PgEnt, etab: Uuid, user: Uuid) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2
            AND kind = 'partenariat.inscription'",
    )
    .bind(etab)
    .bind(user)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

#[tokio::test]
async fn aucun_courriel_au_parent_frappe_d_une_interdiction() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (a, ar) = (c.cpe.user_id, "cpe");
    let id = ent.part_creer(etab, a, ar, &fiche()).await.unwrap();
    ent.part_statut(etab, a, ar, id, "publie").await.unwrap();
    let premier = ent
        .part_ajouter_date(etab, a, ar, id, &creneau(5))
        .await
        .unwrap();
    let second = ent
        .part_ajouter_date(etab, a, ar, id, &creneau(6))
        .await
        .unwrap();
    let e = c.eleve_lea_id;
    let (interdit, autre) = (
        parent_de(&ent, etab, e).await,
        parent_de(&ent, etab, e).await,
    );
    let adresse = format!("interdit-{}@exemple.test", Uuid::new_v4().simple());
    let inscription = ent
        .part_inscrire_famille(etab, interdit, "parent", id, &demande(e, premier, &adresse))
        .await
        .unwrap();
    assert_eq!(
        en_file(&ent, etab, &adresse, "a_envoyer").await,
        1,
        "témoin"
    );

    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         SELECT gen_random_uuid(), $1, $2, personne_id, ARRAY['remise'], 'decision_justice', 'Prévenir', ent_aujourdhui_etab($1), $4
           FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
    )
    .bind(etab)
    .bind(e)
    .bind(interdit)
    .bind(c.direction.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();

    // Le courriel déjà en file ne part pas.
    ent.expedier_envois_accueil_public(10_000).await.unwrap();
    let retenus: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_accueil_public_envoi WHERE etablissement_id = $1 AND part_inscription_id = $2
            AND statut = 'echec' AND corps = '' AND ics IS NULL",
    )
    .bind(etab)
    .bind(inscription)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(retenus, 1);
    assert_eq!(en_file(&ent, etab, &adresse, "a_envoyer").await, 0);
    // Changement de créneau par l'équipe : rien à son adresse, l'autre responsable est prévenu.
    let avant = notifications(&ent, etab, autre).await;
    let place = PartDecisionBody {
        creneau_id: Some(second),
        ..Default::default()
    };
    ent.part_decider(etab, a, ar, inscription, &place)
        .await
        .unwrap();
    assert_eq!(en_file(&ent, etab, &adresse, "a_envoyer").await, 0);
    assert_eq!(notifications(&ent, etab, autre).await, avant + 1);
    assert_eq!(notifications(&ent, etab, interdit).await, 0);
}

async fn en_file(ent: &crate::PgEnt, etab: Uuid, adresse: &str, statut: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_accueil_public_envoi WHERE etablissement_id = $1 AND destinataire = $2
            AND statut = $3",
    )
    .bind(etab)
    .bind(adresse)
    .bind(statut)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}
