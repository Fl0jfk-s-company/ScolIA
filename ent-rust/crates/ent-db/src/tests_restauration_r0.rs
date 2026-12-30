//! Socle 40, lot R0 « correctifs urgents de la restauration » : tests d'attaque et de parcours contre la base locale
//! (feature `labo`). Sans `ENT_DATABASE_URL`, scénarios ignorés.
//!
//! RR-01 jour du passage, RR-02 dispense famille (jour passé, heure limite), RR-03 badge contesté / élève sorti,
//! RR-04 consignes au passage, RR-06 grilles sans chevauchement, RR-07 empreinte de badge et annulation motivée,
//! RR-08 clés composites, RR-09 cause codée (jamais de texte libre).

use super::*;
use crate::sante_acc::{Audience, PublierContrainte};
use crate::tests_evaluations::labo;
use chrono::{Datelike, Duration, NaiveDate, TimeZone, Utc, Weekday};
use domain_eleve::{
    empreinte_badge, CauseDispense, CausePassage, DomainError, JoursMasque, PoserDispenseRepas,
    PoserGrilleRepas, RepasActiviteKind,
};
use ent_auth::Role;
use uuid::Uuid;

/// Midi (UTC) du jour donné : après 9 h 30 à Paris, même jour civil.
fn instant(j: NaiveDate) -> chrono::DateTime<Utc> {
    Utc.from_utc_datetime(&j.and_hms_opt(10, 0, 0).unwrap())
}

/// Premier jour ouvré (lundi à vendredi) au moins 21 jours après aujourd'hui : hors des passages semés.
fn jour_ouvre_futur() -> NaiveDate {
    let mut j = domain_eleve::horloge::jour_paris() + Duration::days(21);
    while matches!(j.weekday(), Weekday::Sat | Weekday::Sun) {
        j += Duration::days(1);
    }
    j
}

async fn badge_de(ent: &PgEnt, etab: Uuid, eleve: Uuid) -> String {
    ent.get_eleve(etab, eleve)
        .await
        .unwrap()
        .unwrap()
        .numero_badge
        .expect("badge semé")
}

#[tokio::test]
async fn le_passage_n_a_lieu_qu_aujourd_hui_et_un_oubli_se_saisit_a_posteriori() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let badge = badge_de(&ent, etab, lea).await;
    let j = jour_ouvre_futur();
    let (cpe, role_cpe) = (cast.cpe.user_id, Role::Cpe.as_str());
    let (compta, role_compta) = (cast.compta.user_id, Role::Compta.as_str());
    let scan = |role: &'static str, user: Uuid, jour: NaiveDate, now, cause| {
        let (ent, badge) = (&ent, badge.clone());
        async move {
            ent.scan_badge_repas_for_actor(
                etab,
                role,
                &badge,
                RepasActiviteKind::Midi,
                jour,
                user,
                now,
                cause,
            )
            .await
        }
    };

    // Un jour à venir : jamais (RR-01), même pour la gestion.
    let futur = scan(
        role_compta,
        compta,
        j + Duration::days(1),
        instant(j),
        Some(CausePassage::OubliBadge),
    )
    .await;
    assert!(
        matches!(futur, Err(EntDbError::Refus(RefusMetier::Invalide, _))),
        "{futur:?}"
    );
    // Un jour passé sans cause : refusé.
    let passe = scan(role_cpe, cpe, j - Duration::days(1), instant(j), None).await;
    assert!(
        matches!(passe, Err(EntDbError::Refus(RefusMetier::Invalide, _))),
        "{passe:?}"
    );
    // La saisie a posteriori n'est pas pour la vie scolaire (scan seul) : 403.
    let cpe_posteriori = scan(
        role_cpe,
        cpe,
        j - Duration::days(1),
        instant(j),
        Some(CausePassage::OubliBadge),
    )
    .await;
    assert!(
        matches!(cpe_posteriori, Err(EntDbError::Forbidden)),
        "{cpe_posteriori:?}"
    );
    // Au-delà du délai : refusé même avec une cause.
    let trop_tard = scan(
        role_compta,
        compta,
        j - Duration::days(10),
        instant(j),
        Some(CausePassage::OubliBadge),
    )
    .await;
    assert!(
        matches!(trop_tard, Err(EntDbError::Refus(RefusMetier::Interdit, _))),
        "{trop_tard:?}"
    );

    // Aujourd'hui : accepté, empreinte en base (jamais le numéro), événement sans badge.
    let (p, eleve, _consignes) = scan(role_cpe, cpe, j, instant(j), None).await.unwrap();
    assert_eq!(eleve.id, lea);
    assert_eq!(p.badge_empreinte, empreinte_badge(etab, &badge));
    let (en_base,): (String,) = sqlx::query_as(
        "SELECT badge_empreinte FROM ent_repas_passage WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(p.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(en_base.starts_with("h1:") && !en_base.contains(&badge.to_lowercase()));
    let evenements: Vec<(String,)> = sqlx::query_as(
        "SELECT payload::text FROM ent_metier_event WHERE etablissement_id = $1 AND type = 'eleve.repas_passage'",
    )
    .bind(etab)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert!(!evenements.is_empty());
    for (e,) in evenements {
        assert!(
            !e.to_lowercase().contains(&badge.to_lowercase()) && !e.contains("h1:"),
            "badge dans l'événement : {e}"
        );
    }

    // Saisie a posteriori par la gestion, la veille ouvrée, avec sa cause.
    let veille = {
        let mut v = j - Duration::days(1);
        while matches!(v.weekday(), Weekday::Sat | Weekday::Sun) {
            v -= Duration::days(1);
        }
        v
    };
    let (post, _, _) = scan(
        role_compta,
        compta,
        veille,
        instant(j),
        Some(CausePassage::OubliBadge),
    )
    .await
    .unwrap();
    assert_eq!(post.a_posteriori, Some(CausePassage::OubliBadge));
    let (cause,): (Option<String>,) = sqlx::query_as(
        "SELECT a_posteriori_cause FROM ent_repas_passage WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(post.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(cause.as_deref(), Some("oubli_badge"));
}

#[tokio::test]
async fn un_badge_conteste_ou_un_eleve_sorti_n_ouvre_rien() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea, draco) = (cast.etablissement_id, cast.eleve_lea_id, cast.eleve_tom_id);
    let badge_lea = badge_de(&ent, etab, lea).await;
    let j = jour_ouvre_futur();
    let (cpe, role_cpe) = (cast.cpe.user_id, Role::Cpe.as_str());

    // Draco reçoit le même badge : la valeur déjà portée par Harry le rend CONTESTÉ (identifiants du socle 2).
    sqlx::query("UPDATE ent_eleve SET numero_badge = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(draco)
        .bind(&badge_lea)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let r = ent
        .scan_badge_repas_for_actor(
            etab,
            role_cpe,
            &badge_lea,
            RepasActiviteKind::Midi,
            j,
            cpe,
            instant(j),
            None,
        )
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Interdit, m)) if m.contains("contesté")),
        "{r:?}"
    );

    // Un badge inconnu, ou vide : refusé sans rien révéler.
    for b in ["BADGE-INCONNU", "   "] {
        let r = ent
            .scan_badge_repas_for_actor(
                etab,
                role_cpe,
                b,
                RepasActiviteKind::Midi,
                j,
                cpe,
                instant(j),
                None,
            )
            .await;
        assert!(
            matches!(r, Err(EntDbError::Domain(DomainError::BadgeRepasInconnu))),
            "{b:?}: {r:?}"
        );
    }

    // Un élève sorti avant le jour du passage n'ouvre rien (RR-03).
    let ron = cast.eleve_ron_id.unwrap_or(cast.eleves[3].id);
    let badge_ron = badge_de(&ent, etab, ron).await;
    sqlx::query("UPDATE ent_eleve SET status = 'sorti', date_sortie = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(ron)
        .bind(j - Duration::days(3))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let r = ent
        .scan_badge_repas_for_actor(
            etab,
            role_cpe,
            &badge_ron,
            RepasActiviteKind::Midi,
            j,
            cpe,
            instant(j),
            None,
        )
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Interdit, m)) if m.contains("plus scolarisé")),
        "{r:?}"
    );
}

#[tokio::test]
async fn annuler_un_passage_est_un_fait_motive_et_le_passage_ne_s_efface_pas() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let badge = badge_de(&ent, etab, lea).await;
    let j = jour_ouvre_futur() + Duration::days(7);
    let j = if matches!(j.weekday(), Weekday::Sat | Weekday::Sun) {
        j + Duration::days(2)
    } else {
        j
    };
    let (cpe, role_cpe) = (cast.cpe.user_id, Role::Cpe.as_str());
    let (compta, role_compta) = (cast.compta.user_id, Role::Compta.as_str());
    let (p, _, _) = ent
        .scan_badge_repas_for_actor(
            etab,
            role_cpe,
            &badge,
            RepasActiviteKind::Midi,
            j,
            cpe,
            instant(j),
            None,
        )
        .await
        .unwrap();

    // La vie scolaire (scan seul) n'annule pas ; une cause inconnue est refusée ; un texte libre aussi.
    assert!(matches!(
        ent.annuler_passage_repas_for_actor(etab, role_cpe, cpe, p.id, "erreur_eleve")
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.annuler_passage_repas_for_actor(
            etab,
            role_compta,
            compta,
            p.id,
            "il avait une allergie"
        )
        .await,
        Err(EntDbError::Refus(RefusMetier::Invalide, _))
    ));
    let annule = ent
        .annuler_passage_repas_for_actor(etab, role_compta, compta, p.id, "erreur_eleve")
        .await
        .unwrap();
    assert!(annule.annule && annule.annule_cause == Some(CausePassage::ErreurEleve));
    // Deuxième annulation : conflit (409).
    assert!(matches!(
        ent.annuler_passage_repas_for_actor(etab, role_compta, compta, p.id, "doublon")
            .await,
        Err(EntDbError::Refus(RefusMetier::Conflit, _))
    ));
    // En base : auteur et instant tracés ; ni suppression, ni réécriture, ni « désannulation ».
    let (par, le): (Option<Uuid>, Option<chrono::DateTime<Utc>>) = sqlx::query_as(
        "SELECT annule_par, annule_le FROM ent_repas_passage WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(p.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(par, Some(compta));
    assert!(le.is_some());
    for requete in [
        "DELETE FROM ent_repas_passage WHERE etablissement_id = $1 AND id = $2",
        "UPDATE ent_repas_passage SET annule = false WHERE etablissement_id = $1 AND id = $2",
        "UPDATE ent_repas_passage SET jour = jour + 1 WHERE etablissement_id = $1 AND id = $2",
        "UPDATE ent_repas_passage SET annule_cause = 'autre' WHERE etablissement_id = $1 AND id = $2",
    ] {
        let r = sqlx::query(requete).bind(etab).bind(p.id).execute(ent.pool_verif()).await;
        assert!(r.is_err(), "{requete} aurait dû être refusé");
    }
    // Le passage annulé libère le jour : un nouveau passage est possible.
    ent.scan_badge_repas_for_actor(
        etab,
        role_cpe,
        &badge,
        RepasActiviteKind::Midi,
        j,
        cpe,
        instant(j),
        None,
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn dispense_famille_ni_jour_passe_ni_apres_l_heure_limite_et_cause_codee() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let midi = ent
        .list_repas_activites(etab)
        .await
        .unwrap()
        .into_iter()
        .find(|a| a.kind == RepasActiviteKind::Midi)
        .unwrap();
    let j = jour_ouvre_futur();
    let (parent, role_parent) = (cast.parent_lea.user_id, Role::Parent.as_str());
    let cmd = |jour: NaiveDate, source, user: Uuid| PoserDispenseRepas {
        etablissement_id: etab,
        eleve_id: lea,
        activite_id: midi.id,
        jour,
        cause: CauseDispense::RendezVous,
        source,
        actor_user_id: Some(user.to_string()),
    };
    use domain_eleve::DispenseSource::{Parent, Staff};

    // Jour passé : refusé (RR-02). Jour même après 9 h 30 : refusé.
    let r = ent
        .poser_dispense_repas_for_actor(
            role_parent,
            cmd(j - Duration::days(1), Parent, parent),
            instant(j),
        )
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Interdit, _))),
        "{r:?}"
    );
    let r = ent
        .poser_dispense_repas_for_actor(role_parent, cmd(j, Parent, parent), instant(j))
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Interdit, _))),
        "{r:?}"
    );
    // Jour même, avant 9 h 30 (8 h 15 UTC = 9 h 15 Paris en hiver, 10 h 15 en été : on prend 6 h UTC, avant dans les deux cas).
    let tot = Utc.from_utc_datetime(&j.and_hms_opt(6, 0, 0).unwrap());
    let d = ent
        .poser_dispense_repas_for_actor(role_parent, cmd(j, Parent, parent), tot)
        .await
        .unwrap();
    assert_eq!(d.cause, CauseDispense::RendezVous);
    // Cause et motif en base : le code ; le trigger impose motif = cause même si l'écriture dit autre chose.
    let (motif, cause): (String, String) = sqlx::query_as(
        "SELECT motif, cause FROM ent_eleve_dispense_repas WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(d.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        (motif.as_str(), cause.as_str()),
        ("rendez_vous", "rendez_vous")
    );
    let libre = sqlx::query(
        "INSERT INTO ent_eleve_dispense_repas (id, etablissement_id, eleve_id, activite_id, jour, motif, source, cause)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, 'allergie aux noix', 'staff', 'autre') RETURNING motif",
    )
    .bind(etab)
    .bind(lea)
    .bind(midi.id)
    .bind(j + Duration::days(1))
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let m: String = sqlx::Row::get(&libre, "motif");
    assert_eq!(m, "autre", "un texte libre ne s'écrit plus");
    // L'événement ne porte ni texte libre ni motif.
    let (payload,): (String,) = sqlx::query_as(
        "SELECT payload::text FROM ent_metier_event WHERE etablissement_id = $1 AND aggregate_id = $2
          AND type = 'eleve.dispense_repas_posed'",
    )
    .bind(etab)
    .bind(d.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let v: serde_json::Value = serde_json::from_str(&payload).unwrap();
    assert_eq!(v["cause"], "rendez_vous", "{payload}");
    assert!(v.get("motif").is_none(), "{payload}");

    // Annulation : la famille ne rend pas un repas après l'heure limite, le personnel le peut (dans le délai).
    let r = ent
        .annuler_dispense_repas_for_actor(etab, d.id, parent, role_parent, instant(j))
        .await;
    assert!(
        matches!(r, Err(EntDbError::Refus(RefusMetier::Interdit, _))),
        "{r:?}"
    );
    let admin_role = Role::Administratif.as_str();
    let a = ent
        .annuler_dispense_repas_for_actor(
            etab,
            d.id,
            cast.administratif.user_id,
            admin_role,
            instant(j),
        )
        .await
        .unwrap();
    assert!(a.annulee);
    // Le personnel pose à l'avance (un jour d'inscription : la grille est du lundi au vendredi) ; la source doit
    // rester cohérente avec le rôle.
    let ouvre = |mut x: NaiveDate| {
        while matches!(x.weekday(), Weekday::Sat | Weekday::Sun) {
            x += Duration::days(1);
        }
        x
    };
    let j_pre = ouvre(j + Duration::days(2));
    ent.poser_dispense_repas_for_actor(
        admin_role,
        cmd(j_pre, Staff, cast.administratif.user_id),
        instant(j),
    )
    .await
    .unwrap();
    assert!(ent
        .poser_dispense_repas_for_actor(
            admin_role,
            cmd(
                ouvre(j_pre + Duration::days(1)),
                Parent,
                cast.administratif.user_id
            ),
            instant(j)
        )
        .await
        .is_err());
    // Seule l'annulation est possible sur une dispense existante.
    let r = sqlx::query("UPDATE ent_eleve_dispense_repas SET jour = jour + 1 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(d.id)
        .execute(ent.pool_verif())
        .await;
    assert!(r.is_err());
}

#[tokio::test]
async fn les_grilles_d_un_service_ne_se_chevauchent_plus() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, draco) = (cast.etablissement_id, cast.eleve_tom_id);
    let midi = ent
        .list_repas_activites(etab)
        .await
        .unwrap()
        .into_iter()
        .find(|a| a.kind == RepasActiviteKind::Midi)
        .unwrap();
    let admin = cast.administratif.user_id.to_string();
    let pose = |debut: NaiveDate, jours: JoursMasque| {
        let (ent, admin) = (&ent, admin.clone());
        async move {
            ent.poser_grille_repas(PoserGrilleRepas {
                etablissement_id: etab,
                eleve_id: draco,
                activite_id: midi.id,
                jours,
                date_debut: debut,
                actor_user_id: Some(admin),
            })
            .await
        }
    };
    let d0 = NaiveDate::from_ymd_opt(2031, 9, 1).unwrap();
    let d1 = NaiveDate::from_ymd_opt(2031, 10, 6).unwrap();
    let lun = JoursMasque {
        lun: true,
        ..Default::default()
    };

    pose(d0, JoursMasque::lun_ven()).await.unwrap();
    // Une grille posée plus tard ferme la précédente la veille.
    pose(d1, lun).await.unwrap();
    let grilles = ent
        .list_grilles_repas_eleve_for_actor(
            etab,
            cast.administratif.user_id,
            Role::Administratif.as_str(),
            draco,
        )
        .await
        .unwrap();
    let ancienne = grilles
        .iter()
        .find(|g| g.date_debut == d0)
        .expect("grille d0");
    assert_eq!(ancienne.date_fin, Some(d1 - Duration::days(1)));
    let nouvelle = grilles
        .iter()
        .find(|g| g.date_debut == d1)
        .expect("grille d1");
    assert_eq!(nouvelle.date_fin, None);
    // Une pose le même jour REMPLACE les jours (pas de doublon).
    pose(d1, JoursMasque::lun_ven()).await.unwrap();
    let grilles = ent
        .list_grilles_repas_eleve_for_actor(
            etab,
            cast.administratif.user_id,
            Role::Administratif.as_str(),
            draco,
        )
        .await
        .unwrap();
    assert_eq!(grilles.iter().filter(|g| g.date_debut == d1).count(), 1);
    assert!(
        grilles
            .iter()
            .find(|g| g.date_debut == d1)
            .unwrap()
            .jours
            .mar
    );
    // Poser AVANT une grille existante : conflit (jamais de chevauchement silencieux).
    let r = pose(d0 + Duration::days(7), lun).await;
    assert!(
        r.is_err(),
        "une grille dans le passé d'une grille ouverte doit être refusée : {r:?}"
    );
    // La base elle-même refuse le chevauchement (contrainte d'exclusion).
    let r = sqlx::query(
        "INSERT INTO ent_eleve_grille_repas (id, etablissement_id, eleve_id, activite_id, lun, date_debut)
         VALUES (gen_random_uuid(), $1, $2, $3, true, $4)",
    )
    .bind(etab)
    .bind(draco)
    .bind(midi.id)
    .bind(d1 + Duration::days(1))
    .execute(ent.pool_verif())
    .await;
    assert!(r.is_err(), "chevauchement accepté par la base");
}

#[tokio::test]
async fn les_cles_composites_empechent_de_croiser_les_etablissements() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let midi = ent
        .list_repas_activites(etab)
        .await
        .unwrap()
        .into_iter()
        .find(|a| a.kind == RepasActiviteKind::Midi)
        .unwrap();
    // Un passage ne peut pas désigner l'élève d'un AUTRE établissement ni un service d'un autre.
    let autre = Uuid::new_v4();
    let r = sqlx::query(
        "INSERT INTO ent_repas_passage (id, etablissement_id, eleve_id, activite_id, jour, badge_empreinte, source)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, $5, 'badge')",
    )
    .bind(autre)
    .bind(lea)
    .bind(midi.id)
    .bind(jour_ouvre_futur())
    .bind(empreinte_badge(autre, "X"))
    .execute(ent.pool_verif())
    .await;
    assert!(r.is_err(), "passage inter-établissements accepté");
    // Le numéro brut n'a plus de place : l'empreinte doit avoir le bon format.
    let r = sqlx::query(
        "INSERT INTO ent_repas_passage (id, etablissement_id, eleve_id, activite_id, jour, badge_empreinte, source)
         VALUES (gen_random_uuid(), $1, $2, $3, $4, 'B0042', 'badge')",
    )
    .bind(etab)
    .bind(lea)
    .bind(midi.id)
    .bind(jour_ouvre_futur() + Duration::days(30))
    .execute(ent.pool_verif())
    .await;
    assert!(r.is_err(), "un numéro de badge brut a été accepté");
}

#[tokio::test]
async fn consignes_au_passage_codees_journalisees_et_bandeau_si_sante_desactivee() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let badge = badge_de(&ent, etab, lea).await;
    let j = jour_ouvre_futur() + Duration::days(14);
    let j = if matches!(j.weekday(), Weekday::Sat | Weekday::Sun) {
        j + Duration::days(2)
    } else {
        j
    };
    let (cpe, role_cpe) = (cast.cpe.user_id, Role::Cpe.as_str());

    // Santé désactivée : bandeau, jamais une liste de remplacement (R-RS15).
    let (_, _, c) = ent
        .scan_badge_repas_for_actor(
            etab,
            role_cpe,
            &badge,
            RepasActiviteKind::Midi,
            j,
            cpe,
            instant(j),
            None,
        )
        .await
        .unwrap();
    assert_eq!(c, ConsignesPassage::SanteDesactivee);
    let liste = ent
        .consignes_du_jour_repas_for_actor(etab, role_cpe, cpe)
        .await
        .unwrap();
    assert!(liste.is_err(), "santé désactivée : pas de liste");

    // Santé active : la consigne codée publiée pour la restauration apparaît avec son libellé, sans source.
    ent.activer_module_sante_test(etab).await;
    let (inf, role_inf) = (cast.infirmieres[0].user_id, Role::Infirmerie.as_str());
    ent.publier_contrainte_for_actor(
        inf,
        role_inf,
        PublierContrainte {
            etablissement_id: etab,
            eleve_id: lea,
            code: "repas_sans_arachide".into(),
            audiences: vec![Audience::Restauration],
            date_fin: None,
        },
    )
    .await
    .unwrap();
    let j2 = j + Duration::days(1);
    let j2 = if matches!(j2.weekday(), Weekday::Sat | Weekday::Sun) {
        j2 + Duration::days(2)
    } else {
        j2
    };
    let (_, _, c) = ent
        .scan_badge_repas_for_actor(
            etab,
            role_cpe,
            &badge,
            RepasActiviteKind::Midi,
            j2,
            cpe,
            instant(j2),
            None,
        )
        .await
        .unwrap();
    match c {
        ConsignesPassage::Disponibles { consignes } => {
            assert_eq!(consignes.len(), 1);
            assert_eq!(consignes[0].code, "repas_sans_arachide");
            assert_eq!(consignes[0].libelle, "Repas sans arachide");
        }
        autre => panic!("consignes attendues, reçu {autre:?}"),
    }
    let liste = ent
        .consignes_du_jour_repas_for_actor(etab, role_cpe, cpe)
        .await
        .unwrap()
        .unwrap();
    assert!(liste.iter().any(|e| e.eleve_id == lea));
    // Seul le personnel de restauration lit la liste : un professeur non.
    assert!(matches!(
        ent.consignes_du_jour_repas_for_actor(etab, Role::Prof.as_str(), cast.prof.user_id)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Chaque lecture est au journal (qui, quand, quel élève), en ajout seul.
    let lignes: Vec<(Option<Uuid>, Uuid, String)> = sqlx::query_as(
        "SELECT eleve_id, lecteur_user_id, contexte FROM ent_repas_consigne_lecture
          WHERE etablissement_id = $1 ORDER BY lu_le",
    )
    .bind(etab)
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    assert!(lignes
        .iter()
        .any(|(e, l, c)| *e == Some(lea) && *l == cpe && c == "passage"));
    assert!(lignes
        .iter()
        .any(|(e, l, c)| e.is_none() && *l == cpe && c == "liste_jour"));
    for requete in [
        "UPDATE ent_repas_consigne_lecture SET contexte = 'passage' WHERE etablissement_id = $1",
        "DELETE FROM ent_repas_consigne_lecture WHERE etablissement_id = $1",
    ] {
        assert!(sqlx::query(requete)
            .bind(etab)
            .execute(ent.pool_verif())
            .await
            .is_err());
    }
}

#[tokio::test]
async fn l_evenement_du_menu_porte_l_identifiant_de_la_ligne_en_base() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let jour = NaiveDate::from_ymd_opt(2033, 5, 17).unwrap();
    let cmd = |plat: &str| domain_eleve::UpsertMenuCantine {
        etablissement_id: etab,
        jour,
        entree: "Salade".into(),
        plat: plat.into(),
        dessert: "Fruit".into(),
        notes: String::new(),
        publie: true,
        actor_user_id: cast.administratif.user_id,
    };
    let role = Role::Administratif.as_str();
    let m1 = ent
        .upsert_menu_cantine_for_actor(role, cmd("Poulet"))
        .await
        .unwrap();
    let m2 = ent
        .upsert_menu_cantine_for_actor(role, cmd("Poisson"))
        .await
        .unwrap();
    assert_eq!(
        m1.id, m2.id,
        "la mise à jour garde l'identifiant de la ligne"
    );
    let (en_base,): (Uuid,) =
        sqlx::query_as("SELECT id FROM ent_menu_cantine WHERE etablissement_id = $1 AND jour = $2")
            .bind(etab)
            .bind(jour)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(m2.id, en_base);
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_metier_event WHERE etablissement_id = $1 AND type = 'repas.menu' AND aggregate_id = $2",
    )
    .bind(etab)
    .bind(en_base)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        n, 2,
        "les deux événements portent l'identifiant de la ligne"
    );
}

#[tokio::test]
async fn un_repas_se_pointe_par_le_nom_avec_les_memes_controles_que_par_badge() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, lea) = (cast.etablissement_id, cast.eleve_lea_id);
    let badge = badge_de(&ent, etab, lea).await;
    // Un autre jour que les autres scénarios, pour ne pas croiser leurs passages.
    let mut j = jour_ouvre_futur() + Duration::days(28);
    while matches!(j.weekday(), Weekday::Sat | Weekday::Sun) {
        j += Duration::days(1);
    }
    let (cpe, role) = (cast.cpe.user_id, Role::Cpe.as_str());
    let midi = RepasActiviteKind::Midi;

    let prof = ent
        .passage_repas_nominatif_for_actor(
            etab,
            Role::Prof.as_str(),
            lea,
            midi,
            j,
            cast.prof.user_id,
            instant(j),
            None,
        )
        .await;
    assert!(matches!(prof, Err(EntDbError::Forbidden)), "{prof:?}");

    let (p, eleve, _) = ent
        .passage_repas_nominatif_for_actor(etab, role, lea, midi, j, cpe, instant(j), None)
        .await
        .unwrap();
    assert_eq!(eleve.id, lea);
    assert_eq!(p.source.as_str(), "manuel");

    let doublon = ent
        .scan_badge_repas_for_actor(etab, role, &badge, midi, j, cpe, instant(j), None)
        .await;
    assert!(
        doublon.is_err(),
        "déjà passé : le badge ne compte pas un second repas"
    );
}
