//! Socle 19, lots AG7, AG9 et AG10 : essais de bout en bout contre la base de labo (feature `labo`).

use super::*;
use crate::tests_agenda_ag0::labo;
use ent_auth::Role;
use ent_types::agenda::NouvelEvenement;
use ent_types::agenda_reunion::{
    DelaiReunion, DemandeConvocation, NouvelleReunion, OrdreDuJour, SaisiePoint,
};
use uuid::Uuid;

#[tokio::test]
async fn ag10_abonnement_flux_puis_revocation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let a = Acteur {
        etablissement_id: etab,
        user_id: cast.direction.user_id,
        role: Role::Direction.as_str(),
    };
    for x in ent.agenda_abonnements(&a).await.unwrap() {
        ent.agenda_abonnement_revoquer(&a, x.id).await.unwrap();
    }
    let cree = ent.agenda_abonnement_creer(&a).await.unwrap();
    let jeton = cree
        .chemin
        .rsplit('/')
        .next()
        .unwrap()
        .trim_end_matches(".ics")
        .to_string();
    ent.agenda_flux_par_jeton(&jeton).await.unwrap();
    // Le compte d'un autre ne révoque pas le mien.
    let autre = Acteur {
        user_id: cast.prof.user_id,
        role: Role::Prof.as_str(),
        etablissement_id: etab,
    };
    assert!(ent
        .agenda_abonnement_revoquer(&autre, cree.abonnement.id)
        .await
        .is_err());
    ent.agenda_abonnement_revoquer(&a, cree.abonnement.id)
        .await
        .unwrap();
    assert!(ent.agenda_flux_par_jeton(&jeton).await.is_err());
}

#[tokio::test]
async fn ag9_liste_du_jour_reservee_a_l_accueil() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let a = Acteur {
        etablissement_id: etab,
        user_id: cast.direction.user_id,
        role: Role::Direction.as_str(),
    };
    ent.agenda_accueil_jour(&a, None).await.unwrap();
    let parent = Acteur {
        etablissement_id: etab,
        user_id: cast.parent_lea.user_id,
        role: Role::Parent.as_str(),
    };
    assert!(ent.agenda_accueil_jour(&parent, None).await.is_err());
    // Arrivée : interdite aux familles, refusée pour un rendez-vous qui n'attend personne aujourd'hui.
    assert!(ent.agenda_accueil_arrivee(&parent, Uuid::new_v4()).await.is_err());
    assert!(ent.agenda_accueil_arrivee(&a, Uuid::new_v4()).await.is_err());
}

#[tokio::test]
async fn ag7_reunion_creee_convoquee_et_fermee_aux_familles() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    let role = Role::Direction.as_str();
    let n = NouvelleReunion {
        evenement: Some(NouvelEvenement {
            type_code: "reunion".into(),
            titre: "Essai L12".into(),
            description: None,
            jour: domain_eleve::horloge::jour_paris() + chrono::Duration::days(9),
            jour_fin: None,
            heure_debut: chrono::NaiveTime::from_hms_opt(17, 0, 0),
            heure_fin: chrono::NaiveTime::from_hms_opt(18, 0, 0),
            salle_id: None,
            lieu_texte: Some("Salle 1".into()),
            confidentialite: None,
            invites: vec![prof],
            coupon: None,
        }),
        evenement_id: None,
        type_reunion: "equipe".into(),
        secretaire_user_id: None,
    };
    assert!(ent
        .reunion_creer(etab, cast.parent_lea.user_id, "parent", n.clone())
        .await
        .is_err());
    let r = ent.reunion_creer(etab, dir, role, n).await.unwrap();
    let point = SaisiePoint {
        intitule: "Rentrée".into(),
        nature: "information".into(),
        rapporteur_user_id: None,
        duree_min: None,
    };
    let odj = OrdreDuJour {
        version: r.version,
        points: vec![point],
    };
    let r = ent
        .reunion_ordre_du_jour(etab, dir, role, r.id, odj)
        .await
        .unwrap();
    // La confirmation porte le nombre lu à l'écran : un nombre faux est refusé.
    let faux = DemandeConvocation {
        nb_destinataires: r.nb_destinataires + 1,
        urgence_motif: None,
    };
    assert!(ent
        .reunion_convoquer(etab, dir, role, r.id, faux)
        .await
        .is_err());
    let juste = DemandeConvocation {
        nb_destinataires: r.nb_destinataires,
        urgence_motif: None,
    };
    // R-AG10 : un délai réglé à 30 jours, avec urgence à 3, exige un motif pour une réunion dans 9 jours.
    ent.reunion_delai_regler(
        etab,
        dir,
        role,
        DelaiReunion {
            type_reunion: "equipe".into(),
            delai_jours: 30,
            urgence_jours: Some(3),
        },
    )
    .await
    .unwrap();
    assert!(ent
        .reunion_delai_regler(
            etab,
            prof,
            "prof",
            DelaiReunion {
                type_reunion: "equipe".into(),
                delai_jours: 0,
                urgence_jours: None,
            },
        )
        .await
        .is_err());
    assert!(ent
        .reunion_convoquer(etab, dir, role, r.id, juste.clone())
        .await
        .is_err());
    let juste = DemandeConvocation {
        urgence_motif: Some("Situation de la classe".into()),
        ..juste
    };
    let c = ent
        .reunion_convoquer(etab, dir, role, r.id, juste)
        .await
        .unwrap();
    assert!(c.convoquee_le.is_some());
    let delai = c.delai.clone().expect("délai réglé");
    assert!(!delai.respecte);
    assert_eq!(delai.urgence_motif.as_deref(), Some("Situation de la classe"));
    // Relance des sans réponse : une fois, pas deux le même jour.
    assert_eq!(c.sans_reponse, 1);
    ent.reunion_relancer(etab, dir, role, r.id).await.unwrap();
    assert!(ent.reunion_relancer(etab, dir, role, r.id).await.is_err());
    assert!(ent
        .reunion_lire(etab, cast.parent_lea.user_id, "parent", r.id)
        .await
        .is_err());
    assert!(ent.reunion_lire(etab, prof, "prof", r.id).await.is_ok());
    assert!(ent
        .reunion_lire(etab, prof, "prof", Uuid::new_v4())
        .await
        .is_err());
    // Une suite apparaît dans « à faire » de son responsable, se ferme quand elle est faite, revient si on la décoche.
    let r = ent
        .reunion_suite_ajouter(etab, dir, role, r.id, ent_types::agenda_reunion::NouvelleSuite {
            texte: "Envoyer le relevé".into(),
            responsable_user_id: prof,
            echeance: None,
        })
        .await
        .unwrap();
    let suite = r.suites[0].id;
    let ouvertes = || async {
        sqlx::query_scalar::<_, i64>(
            "SELECT count(*) FROM ent_afaire WHERE etablissement_id = $1 AND nature_code = 'agenda.suite_reunion' AND objet_id = $2
                AND etat NOT IN ('faite', 'sans_objet', 'annulee', 'expiree')",
        )
        .bind(etab)
        .bind(suite)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
    };
    assert_eq!(ouvertes().await, 1);
    ent.reunion_suite_marquer(etab, prof, suite, true).await.unwrap();
    assert_eq!(ouvertes().await, 0);
    ent.reunion_suite_marquer(etab, prof, suite, false).await.unwrap();
    assert_eq!(ouvertes().await, 1);
}

#[tokio::test]
async fn ag2_plage_occupee_declaree_rend_indisponible_sans_motif() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let direction = Acteur { etablissement_id: etab, user_id: cast.direction.user_id, role: Role::Direction.as_str() };
    let prof = Acteur { etablissement_id: etab, user_id: cast.prof.user_id, role: Role::Prof.as_str() };
    let parent = Acteur { etablissement_id: etab, user_id: cast.parent_lea.user_id, role: Role::Parent.as_str() };
    for p in ent.agenda_occupe_miennes(&prof).await.unwrap() {
        ent.agenda_occupe_retirer(&prof, p.id.unwrap()).await.unwrap();
    }
    let h = |x| chrono::NaiveTime::from_hms_opt(x, 0, 0).unwrap();
    let plage = ent_types::agenda::PlageOccupee { id: None, jour_semaine: Some(2), jour: None, debut: h(8), fin: h(18) };
    assert!(ent.agenda_occupe_ajouter(&parent, &plage).await.is_err());
    assert!(ent
        .agenda_occupe_ajouter(&prof, &ent_types::agenda::PlageOccupee { fin: h(7), ..plage.clone() })
        .await
        .is_err());
    ent.agenda_occupe_ajouter(&prof, &plage).await.unwrap();
    // Un mardi à venir.
    let aujourdhui = ent.aujourdhui_etablissement(etab).await.unwrap();
    let mardi = aujourdhui + chrono::Duration::days(i64::from(8 - chrono::Datelike::weekday(&aujourdhui).number_from_monday()) + 1);
    let r = ent.agenda_libre_occupe(&direction, &[cast.prof.user_id], mardi, h(9), h(10)).await.unwrap();
    assert_eq!(r[0].etat, "occupe");
    // Chacun ne retire que les siennes.
    let id = ent.agenda_occupe_miennes(&prof).await.unwrap()[0].id.unwrap();
    ent.agenda_occupe_retirer(&direction, id).await.unwrap();
    assert_eq!(ent.agenda_occupe_miennes(&prof).await.unwrap().len(), 1);
    ent.agenda_occupe_retirer(&prof, id).await.unwrap();
}

#[tokio::test]
async fn ag9_alerte_d_interdiction_sur_la_liste_du_jour() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (dir, parent) = (cast.direction.user_id, cast.parent_lea.user_id);
    let a = Acteur {
        etablissement_id: etab,
        user_id: dir,
        role: Role::Direction.as_str(),
    };
    let rdv = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_agenda_rdv (id, etablissement_id, eleve_id, hote_user_id, initiative, demande_par_user_id, statut, debut, fin) \
         VALUES ($1, $2, $3, $4, 'personnel', $4, 'confirme', (ent_aujourdhui_etab($2) + time '12:00') AT TIME ZONE 'Europe/Paris', \
                 (ent_aujourdhui_etab($2) + time '12:30') AT TIME ZONE 'Europe/Paris')",
    )
    .bind(rdv)
    .bind(etab)
    .bind(cast.eleve_lea_id)
    .bind(dir)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_agenda_rdv_participant (id, etablissement_id, rdv_id, user_id, role) VALUES ($1, $2, $3, $4, 'responsable')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(rdv)
    .bind(parent)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let alerte = async || {
        let liste = ent.agenda_accueil_jour(&a, None).await.unwrap();
        liste.elements.into_iter().find(|e| e.rdv_id == Some(rdv)).expect("rendez-vous du jour").alerte
    };
    assert_eq!(alerte().await, None);
    let interdiction = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par) \
         SELECT $1, $2, $3, p.id, ARRAY['remise'], 'decision_justice', 'Appeler la direction', ent_aujourdhui_etab($2) - 1, $5 \
           FROM ent_personne p WHERE p.etablissement_id = $2 AND p.user_id = $4",
    )
    .bind(interdiction)
    .bind(etab)
    .bind(cast.eleve_lea_id)
    .bind(parent)
    .bind(dir)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let vu = alerte().await.expect("alerte pour la personne visée");
    assert!(vu.contains("Appeler la direction") && !vu.contains("justice"), "{vu}");
    // Un autre visiteur prend sa place : le rendez-vous reste sur la liste, sans alerte.
    sqlx::query("UPDATE ent_agenda_rdv_participant SET user_id = $2 WHERE rdv_id = $1")
        .bind(rdv)
        .bind(cast.prof.user_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(alerte().await, None, "la personne visée n'est pas attendue");
}
