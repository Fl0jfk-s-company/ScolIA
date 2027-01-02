//! Réglages des paquets 24 à 28 : changer la valeur change ce que fait le serveur, et la valeur de départ tient.

use super::*;
use crate::tests_agenda_ag0::labo;
use chrono::{Datelike, Duration, NaiveDate, TimeZone, Utc, Weekday};
use serde_json::{json, Value};
use uuid::Uuid;

/// Règle un paramètre de la page « Réglages de l'établissement ».
pub(crate) async fn regler(ent: &PgEnt, etab: Uuid, direction: Uuid, cle: &str, valeur: Value) {
    let acteur = crate::ref_commun::Acteur { etablissement_id: etab, user_id: direction, role: "direction" };
    let p = ent.structure_parametres(&acteur).await.unwrap().into_iter().find(|p| p.definition.cle == cle).unwrap();
    ent.structure_parametre_definir(&acteur, cle, valeur, p.personnalise.then_some(p.version)).await.unwrap();
}

async fn sql(ent: &PgEnt, requete: &str, ids: &[Uuid], jour: Option<NaiveDate>) {
    let mut q = sqlx::query(requete);
    for id in ids {
        q = q.bind(*id);
    }
    if let Some(j) = jour {
        q = q.bind(j);
    }
    q.execute(ent.pool_verif()).await.unwrap();
}

/// Écrit en base en passant outre les gardes (date d'annonce, compte d'une pièce émise…) : uniquement pour
/// préparer une situation d'essai.
pub(crate) async fn forcer<'q>(ent: &PgEnt, requete: sqlx::query::Query<'q, sqlx::Postgres, sqlx::postgres::PgArguments>) {
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SET LOCAL session_replication_role = replica").execute(&mut *tx).await.unwrap();
    requete.execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
}

/// L'adulte lié à l'enfant exerce l'autorité parentale, et l'enfant est mineur.
async fn titulaire(ent: &PgEnt, etab: Uuid, eleve: Uuid, parent: Uuid) {
    forcer(ent, sqlx::query("UPDATE ent_eleve SET date_naissance = ent_aujourdhui_etab($1) - 4000 WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(eleve)).await;
    forcer(ent, sqlx::query("UPDATE ent_eleve_lien SET autorite_parentale = true WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3").bind(etab).bind(eleve).bind(parent)).await;
}

#[tokio::test]
async fn heure_de_l_alerte_visiteurs() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let arrivee = Utc.with_ymd_and_hms(2026, 3, 10, 8, 0, 0).unwrap();
    ent.enregistrer_visite_a(
        etab,
        cast.administratif.user_id,
        "administratif",
        &ent_types::accueil::VisiteSaisieDto {
            nom: "Tard".into(),
            prenom: "Alix".into(),
            organisme: None,
            motif: "rendez_vous".into(),
            visite_user_id: Some(cast.prof.user_id),
            service_visite: None,
            badge_numero: None,
            piece_verifiee: false,
            nb_accompagnants: 0,
        },
        arrivee,
    )
    .await
    .unwrap();
    regler(&ent, etab, dir, "accueil.alerte_soir_heure", json!("21:00")).await;
    let a = |h| arrivee.date_naive().and_hms_opt(h, 30, 0).unwrap();
    assert_eq!(ent.accueil_alertes(etab, a(19)).await.unwrap(), 0, "avant l'heure réglée");
    assert!(ent.accueil_alertes(etab, a(21)).await.unwrap() > 0);
}

#[tokio::test]
async fn heure_de_retour_de_midi() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let jour = NaiveDate::from_ymd_opt(2026, 3, 10).unwrap();
    sql(
        &ent,
        "INSERT INTO ent_sortie_demande (id, etablissement_id, eleve_id, jour, creneau, motif, statut, demande_par_user_id, sortie_le)
         VALUES (gen_random_uuid(), $1, $2, $4, 'midi', 'Repas', 'acceptee', $3, now())",
        &[etab, cast.eleve_lea_id, cast.parent_lea.user_id],
        Some(jour),
    )
    .await;
    let a = |h| jour.and_hms_opt(h, 30, 0).unwrap();
    regler(&ent, etab, dir, "sorties.retour_midi_heure", json!("15:00")).await;
    assert_eq!(ent.accueil_alertes(etab, a(14)).await.unwrap(), 0, "pas encore attendu");
    assert!(ent.accueil_alertes(etab, a(15)).await.unwrap() > 0);
}

#[tokio::test]
async fn delai_avant_alerte_eleve_introuvable() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let debut = Utc.with_ymd_and_hms(2026, 3, 10, 10, 0, 0).unwrap();
    regler(&ent, etab, dir, "accueil.recherche_escalade_minutes", json!(45)).await;
    ent.ouvrir_recherche_a(
        etab,
        dir,
        "direction",
        &ent_types::recherche_eleve::RechercheOuvertureDto { eleve_id: cast.eleves[1].id, origine: "appel".into() },
        debut,
    )
    .await
    .unwrap();
    assert_eq!(ent.accueil_escalader_recherches(etab, debut + Duration::minutes(20)).await.unwrap(), 0);
    assert!(ent.accueil_escalader_recherches(etab, debut + Duration::minutes(50)).await.unwrap() >= 1);
}

#[tokio::test]
async fn jour_du_rappel_de_reservation_cantine() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir, lea) = (cast.etablissement_id, cast.direction.user_id, cast.eleve_lea_id);
    let mut mardi = domain_eleve::horloge::jour_paris();
    while mardi.weekday() != Weekday::Tue {
        mardi += Duration::days(1);
    }
    let activite = Uuid::new_v4();
    sql(
        &ent,
        "INSERT INTO ent_repas_activite (id, etablissement_id, code, libelle, kind) VALUES ($1, $2, 'rappel-p28', 'Service', 'soir')",
        &[activite, etab],
        None,
    )
    .await;
    titulaire(&ent, etab, lea, cast.parent_lea.user_id).await;
    // Sans forfait de demi-pension : c'est elle qui réserve.
    forcer(&ent, sqlx::query("DELETE FROM ent_eleve_grille_repas WHERE etablissement_id = $1 AND eleve_id = $2").bind(etab).bind(lea)).await;
    // Habituée : une réservation la semaine dernière, rien pour la suivante.
    sql(
        &ent,
        "INSERT INTO ent_repas_reservation (id, etablissement_id, eleve_id, activite_id, jour)
         VALUES (gen_random_uuid(), $1, $2, $3, $4)",
        &[etab, lea, activite],
        Some(mardi - Duration::days(7)),
    )
    .await;
    let a = |j: NaiveDate| Utc.from_utc_datetime(&j.and_hms_opt(10, 0, 0).unwrap());
    assert_eq!(ent.repas_rappels_reservation_a(etab, a(mardi)).await.unwrap(), 0, "jeudi par défaut");
    regler(&ent, etab, dir, "restauration.rappel_reservation_jour", json!(2)).await;
    assert!(ent.repas_rappels_reservation_a(etab, a(mardi)).await.unwrap() > 0);
}

#[tokio::test]
async fn delegation_de_lecture_que_l_etablissement_ferme() {
    use crate::inclusion_delegation::{Deleguer, ReglageDelegation};
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir, parent, lea) = (cast.etablissement_id, cast.direction.user_id, cast.parent_lea.user_id, cast.eleve_lea_id);
    // Un adulte rattaché à l'enfant, sans autorité parentale.
    let proche = cast.parent_tom.user_id;
    titulaire(&ent, etab, lea, parent).await;
    ent.link_parent(crate::foyer_repo::CreateLien {
        etablissement_id: etab,
        eleve_id: lea,
        user_id: proche,
        foyer_id: None,
        lien: "autre".into(),
        peut_voir_notes: false,
        peut_voir_vs: false,
        peut_justifier_absence: false,
        peut_autoriser_sorties: false,
        est_payeur: false,
        part_paiement: None,
    })
    .await
    .unwrap();
    sql(&ent, "UPDATE ent_eleve_lien SET autorite_parentale = false WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3", &[etab, lea, proche], None).await;
    ent.inclusion_deleguer_for_actor(etab, parent, "parent", Deleguer { eleve_id: lea, user_id: proche, fin: None, nature_visible: false })
        .await
        .unwrap();
    assert!(ent.inclusion_lecteur_delegue(etab, proche, "parent", lea).await.unwrap(), "proposé par défaut");
    ent.inclusion_delegation_regler_for_actor(etab, dir, "direction", ReglageDelegation { active: false }).await.unwrap();
    assert!(!ent.inclusion_lecteur_delegue(etab, proche, "parent", lea).await.unwrap());
}

#[tokio::test]
async fn signalement_au_cpe_d_un_demi_pensionnaire_absent_du_self() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir, lea, tom) = (cast.etablissement_id, cast.direction.user_id, cast.eleve_lea_id, cast.eleve_tom_id);
    // Un jeudi de classe : les jours sans cantine (vacances, fin de semaine) ne comptent pas.
    let jour = NaiveDate::from_ymd_opt(2026, 3, 12).unwrap();
    let activite = Uuid::new_v4();
    sql(
        &ent,
        "INSERT INTO ent_repas_activite (id, etablissement_id, code, libelle, kind) VALUES ($1, $2, 'signal-p28', 'Service', 'soir')",
        &[activite, etab],
        None,
    )
    .await;
    sql(
        &ent,
        "INSERT INTO ent_eleve_grille_repas (id, etablissement_id, eleve_id, activite_id, lun, mar, mer, jeu, ven, sam, dim, date_debut)
         VALUES (gen_random_uuid(), $1, $2, $3, true, true, true, true, true, true, true, $4)",
        &[etab, lea, activite],
        Some(jour - Duration::days(30)),
    )
    .await;
    let passage = "INSERT INTO ent_repas_passage (id, etablissement_id, eleve_id, activite_id, jour, badge_empreinte, source)
                   VALUES (gen_random_uuid(), $1, $2, $3, $4, 'h1:' || repeat('0', 64), 'manuel')";
    // Léa passait au self, puis plus depuis deux jours où elle est pourtant présente ; le self est ouvert (Tom passe).
    sql(&ent, passage, &[etab, lea, activite], Some(jour - Duration::days(10))).await;
    for j in [jour - Duration::days(2), jour - Duration::days(1)] {
        sql(&ent, passage, &[etab, tom, activite], Some(j)).await;
        let appel = Uuid::new_v4();
        sql(
            &ent,
            "INSERT INTO ent_appel (id, etablissement_id, classe, jour, auteur_user_id) VALUES ($1, $2, 'P28', $4, $3)",
            &[appel, etab, cast.prof.user_id],
            Some(j),
        )
        .await;
        sql(
            &ent,
            "INSERT INTO ent_appel_ligne (id, etablissement_id, appel_id, eleve_id) VALUES (gen_random_uuid(), $1, $2, $3)",
            &[etab, appel, lea],
            None,
        )
        .await;
    }
    assert_eq!(ent.repas_signaler_absents_au(etab, jour).await.unwrap(), 0, "désactivé par défaut");
    let regle = |n| ent.repas_signal_reglage_for_actor(etab, "direction", dir, Some(n));
    regle(3).await.unwrap();
    assert_eq!(ent.repas_signaler_absents_au(etab, jour).await.unwrap(), 0, "moins de trois jours");
    regle(2).await.unwrap();
    assert_eq!(ent.repas_signaler_absents_au(etab, jour).await.unwrap(), 1);
}

#[tokio::test]
async fn seances_de_retenue_creees_seules_hors_vacances() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    forcer(&ent, sqlx::query(
        "INSERT INTO ent_dis_retenue_gabarit (id, etablissement_id, libelle, jour_semaine, heure_debut, heure_fin, lieu_texte, capacite, cree_par)
         VALUES ($1, $2, 'Retenue du mercredi', 3, '13:00', '14:00', 'B12', 10, $3)",
    ).bind(Uuid::new_v4()).bind(etab).bind(dir)).await;
    regler(&ent, etab, dir, "discipline.seances_retenue_auto", json!(false)).await;
    assert_eq!(ent.discipline_seances_auto(etab).await.unwrap(), 0, "réglage décoché : rien n'est créé");
    regler(&ent, etab, dir, "discipline.seances_retenue_auto", json!(true)).await;
    let creees = ent.discipline_seances_auto(etab).await.unwrap();
    assert!(creees > 0, "les séances à venir sont créées");
    assert_eq!(ent.discipline_seances_auto(etab).await.unwrap(), 0, "idempotent");
    let (en_vacances,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_dis_retenue_seance s JOIN ent_periode_vacances v
           ON v.etablissement_id = s.etablissement_id AND (s.debut AT TIME ZONE 'Europe/Paris')::date BETWEEN v.debut AND v.fin
          WHERE s.etablissement_id = $1 AND (s.debut AT TIME ZONE 'Europe/Paris')::date >= $2",
    ).bind(etab).bind(jour).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(en_vacances, 0);
}

#[tokio::test]
async fn boite_de_service_fermee_les_jours_de_fermeture() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let boite = Uuid::new_v4();
    forcer(&ent, sqlx::query(
        "INSERT INTO ent_msg_boite_horaire (etablissement_id, boite_id, jour_iso, debut, fin) VALUES ($1, $2, 5, '08:00', '17:00')",
    ).bind(etab).bind(boite)).await;
    // Vendredi 13 novembre 2026, 11 h à Paris.
    let vendredi = Utc.with_ymd_and_hms(2026, 11, 13, 10, 0, 0).unwrap();
    assert!(ent.boite_ouverte_a(etab, boite, vendredi).await.unwrap());
    forcer(&ent, sqlx::query(
        "INSERT INTO ent_periode_vacances (id, etablissement_id, libelle, kind, debut, fin, created_by_user_id)
         VALUES ($1, $2, 'Fermeture', 'fermeture', '2026-11-13', '2026-11-13', $3)",
    ).bind(Uuid::new_v4()).bind(etab).bind(dir)).await;
    assert!(!ent.boite_ouverte_a(etab, boite, vendredi).await.unwrap(), "fermée pendant les vacances");
    regler(&ent, etab, dir, "messagerie.boites_fermees_vacances", json!(false)).await;
    assert!(ent.boite_ouverte_a(etab, boite, vendredi).await.unwrap(), "réglage décoché : seuls les horaires comptent");
}
