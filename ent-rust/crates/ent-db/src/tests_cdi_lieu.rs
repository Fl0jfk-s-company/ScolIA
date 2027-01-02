//! Socle 45, lots BIB6 (le CDI comme lieu) et BIB7 sans facturation (pertes). Tests contre la base locale (feature `labo`).
//! Sans `ENT_DATABASE_URL`, scénarios ignorés.

use super::*;
use crate::cdi::*;
use crate::cdi_pret::*;
use crate::tests_evaluations::labo;
use chrono::{Days, NaiveDate, NaiveTime};
use ent_types::cdi_lieu::*;
use uuid::Uuid;

pub(crate) fn est_refus<T>(r: &Result<T, EntDbError>, nature: RefusMetier) -> bool {
    matches!(r, Err(EntDbError::Refus(n, _)) if *n == nature)
}

fn h(n: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(n, 0, 0).unwrap()
}

/// Un jour propre à cette exécution : la base de labo est partagée et rejouée.
fn jour_libre() -> NaiveDate {
    NaiveDate::from_ymd_opt(2090, 1, 1)
        .unwrap()
        .checked_add_days(Days::new((Uuid::new_v4().as_u128() % 3000) as u64))
        .unwrap()
}

async fn ouvrir_module(ent: &PgEnt, etab: Uuid, dir: Uuid) {
    ent.cdi_parametres_regler_for_actor(
        etab,
        dir,
        "direction",
        ReglerParametresCdi { actif: true, catalogue_public: false, delai_deliement_jours: 30, mode: "sigb".into(), version: None },
    )
    .await
    .ok();
}

/// Présences : droits, responsable présent exigé, jauge, pointage, fermeture qui retire les attendus.
#[tokio::test]
async fn presences_droits_accueil_et_fermeture() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir) = (cast.etablissement_id, cast.admin.user_id, cast.direction.user_id);
    let (parent, cpe) = (cast.parent_lea.user_id, cast.cpe.user_id);
    let (lea, tom) = (cast.eleve_lea_id, cast.eleve_tom_id);
    ouvrir_module(&ent, etab, dir).await;
    let jour = jour_libre();
    let venue = |eleves: Vec<Uuid>, debut: u32, fin: u32| NouvelleVenueCdi { eleve_ids: eleves, jour, debut: h(debut), fin: h(fin), deja_la: false };

    // Un parent ne lit rien et n'écrit rien.
    assert!(matches!(ent.cdi_journee_for_actor(etab, parent, "parent", jour).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.cdi_venues_ajouter_for_actor(etab, parent, "parent", venue(vec![lea], 9, 10)).await, Err(EntDbError::Forbidden)));
    // La vie scolaire localise, mais ne règle pas les horaires.
    let creneau = NouveauCreneauCdi { jour_semaine: chrono::Datelike::weekday(&jour).number_from_monday() as i16, debut: h(8), fin: h(18), jauge: 1, reservable: true };
    assert!(matches!(ent.cdi_creneau_ajouter_for_actor(etab, cpe, "cpe", creneau.clone()).await, Err(EntDbError::Forbidden)));
    for c in ent.cdi_creneaux_for_actor(etab, adm, "admin").await.unwrap() {
        if c.jour_semaine == creneau.jour_semaine {
            ent.cdi_creneau_retirer_for_actor(etab, dir, "direction", c.id).await.unwrap();
        }
    }
    ent.cdi_creneau_ajouter_for_actor(etab, dir, "direction", creneau.clone()).await.unwrap();
    assert!(est_refus(&ent.cdi_creneau_ajouter_for_actor(etab, dir, "direction", creneau).await, RefusMetier::Conflit), "chevauchement");

    // Sans responsable présent, aucun accueil.
    assert!(est_refus(&ent.cdi_venues_ajouter_for_actor(etab, cpe, "cpe", venue(vec![lea], 9, 10)).await, RefusMetier::Conflit));
    let presence = DeclarerResponsableCdi { jour, debut: h(8), fin: h(18) };
    ent.cdi_responsable_declarer_for_actor(etab, adm, "admin", presence.clone()).await.unwrap();
    ent.cdi_responsable_declarer_for_actor(etab, adm, "admin", presence).await.unwrap();

    ent.cdi_venues_ajouter_for_actor(etab, cpe, "cpe", venue(vec![lea], 9, 10)).await.unwrap();
    assert!(est_refus(&ent.cdi_venues_ajouter_for_actor(etab, cpe, "cpe", venue(vec![tom], 9, 10)).await, RefusMetier::Conflit), "jauge de 1");
    let j = ent.cdi_journee_for_actor(etab, cpe, "cpe", jour).await.unwrap();
    assert_eq!(j.responsables.len(), 1, "redéclarer remplace");
    assert_eq!(j.venues.len(), 1);
    let id = j.venues[0].id;
    let geste = |g: &str| PointageVenueCdi { geste: g.into(), heure: h(9) };
    assert!(est_refus(&ent.cdi_venue_pointer_for_actor(etab, cpe, "cpe", id, geste("depart")).await, RefusMetier::Conflit), "pas encore arrivé");
    ent.cdi_venue_pointer_for_actor(etab, cpe, "cpe", id, geste("arrivee")).await.unwrap();
    ent.cdi_venue_pointer_for_actor(etab, cpe, "cpe", id, geste("depart")).await.unwrap();

    // Fermer retire les élèves encore attendus sur la plage.
    ent.cdi_venues_ajouter_for_actor(etab, cpe, "cpe", venue(vec![tom], 14, 15)).await.unwrap();
    ent.cdi_fermeture_ajouter_for_actor(
        etab,
        adm,
        "admin",
        NouvelleFermetureCdi { jour, debut: None, fin: None, motif: "réunion".into() },
    )
    .await
    .unwrap();
    let j = ent.cdi_journee_for_actor(etab, adm, "admin", jour).await.unwrap();
    assert!(!j.venues.iter().any(|v| v.eleve_id == tom), "l'attendu est retiré");
    assert!(est_refus(&ent.cdi_venues_ajouter_for_actor(etab, cpe, "cpe", venue(vec![tom], 16, 17)).await, RefusMetier::Conflit));

    // Saisie par erreur : la fermeture s'annule et l'élève retiré est de nouveau attendu.
    let fermeture = j.fermetures[0].id;
    assert!(matches!(ent.cdi_fermeture_annuler_for_actor(etab, cpe, "cpe", fermeture).await, Err(EntDbError::Forbidden)));
    ent.cdi_fermeture_annuler_for_actor(etab, adm, "admin", fermeture).await.unwrap();
    assert!(ent.cdi_fermeture_annuler_for_actor(etab, adm, "admin", fermeture).await.is_err(), "déjà annulée");
    let j = ent.cdi_journee_for_actor(etab, adm, "admin", jour).await.unwrap();
    assert!(j.fermetures.is_empty());
    assert!(j.venues.iter().any(|v| v.eleve_id == tom && v.statut == "attendu"));
    // Une présence déclarée par erreur se retire, et l'accueil se ferme avec elle.
    ent.cdi_responsable_retirer_for_actor(etab, adm, "admin", j.responsables[0].id).await.unwrap();
    assert!(est_refus(&ent.cdi_venues_ajouter_for_actor(etab, cpe, "cpe", venue(vec![lea], 16, 17)).await, RefusMetier::Conflit));
}

/// Perte : droits, prêt « perdu », motif exigé pour une remise, emprunteur délié à la clôture (R-CDI2).
#[tokio::test]
async fn perte_constat_issue_et_deliement() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir) = (cast.etablissement_id, cast.admin.user_id, cast.direction.user_id);
    let (parent, prof) = (cast.parent_lea.user_id, cast.prof.user_id);
    ouvrir_module(&ent, etab, dir).await;
    ent.cdi_categories_amorcer_for_actor(etab, dir, "direction").await.unwrap();
    let loc = ent
        .cdi_localisation_poser_for_actor(
            etab,
            dir,
            "direction",
            PoserLocalisationCdi { id: None, libelle: format!("Pertes {}", Uuid::new_v4().simple()), site_id: None, salle_id: None, actif: true },
        )
        .await
        .unwrap()
        .id;
    let notice = ent
        .cdi_notice_creer_for_actor(
            etab,
            dir,
            "direction",
            NoticeSaisie {
                nature: "livre".into(),
                titre: format!("Égarable {}", Uuid::new_v4().simple()),
                sous_titre: None,
                serie_id: None,
                rang_serie: None,
                editeur: None,
                collection: None,
                annee: None,
                isbn: None,
                issn: None,
                langue: None,
                pages: None,
                niveau: None,
                genre_code: None,
                resume: None,
                cote: None,
                adaptation: None,
                avertissement: None,
                lien_ressource: None,
                origine: None,
                date_parution: None,
                auteurs: vec![],
                sujets: vec![],
                confirmer_doublon: true,
                version: None,
            },
        )
        .await
        .unwrap();
    let code = ent
        .cdi_exemplaires_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerExemplaires {
                notice_id: notice.id,
                nombre: 1,
                localisation_id: loc,
                etat: None,
                acquisition_mode: None,
                acquis_le: None,
                prix_centimes: None,
                cote: None,
                code_barres: None,
            },
        )
        .await
        .unwrap()[0]
        .code_barres
        .clone();
    let personne: Uuid = sqlx::query_scalar("SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2")
        .bind(etab)
        .bind(prof)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let carte = ent.cdi_carte_emettre_for_actor(etab, adm, "admin", personne, "personnel").await.unwrap();
    let pret = ent
        .cdi_pret_ouvrir_for_actor(etab, adm, "admin", OuvrirPret { jeton: carte.jeton, personne_id: None, code_barres: code.clone(), derogation_motif: None })
        .await
        .unwrap();

    let constat = || NouvellePerteCdi { code_barres: code.clone(), nature: "perte".into(), note: String::new() };
    assert!(matches!(ent.cdi_perte_constater_for_actor(etab, parent, "parent", constat()).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.cdi_pertes_for_actor(etab, prof, "prof").await, Err(EntDbError::Forbidden)));
    let p = ent.cdi_perte_constater_for_actor(etab, adm, "admin", constat()).await.unwrap();
    assert!(p.emprunteur.is_some(), "le documentaliste sait qui relancer tant que le dossier est ouvert");
    let etat: String = sqlx::query_scalar("SELECT etat FROM ent_pret WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(pret.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(etat, "perdu");
    assert!(est_refus(&ent.cdi_perte_constater_for_actor(etab, adm, "admin", constat()).await, RefusMetier::Conflit), "déjà déclaré");
    let issue = |i: &str, m: &str| IssuePerteCdi { issue: i.into(), motif: m.into() };
    assert!(est_refus(&ent.cdi_perte_clore_for_actor(etab, dir, "direction", p.id, issue("remise", "")).await, RefusMetier::Conflit), "motif exigé");
    assert!(est_refus(&ent.cdi_perte_clore_for_actor(etab, adm, "admin", p.id, issue("repare", "")).await, RefusMetier::Conflit), "issue d'une dégradation");
    ent.cdi_perte_clore_for_actor(etab, adm, "admin", p.id, issue("retrouve", "")).await.unwrap();

    let (emprunteur, statut): (Option<Uuid>, String) = sqlx::query_as(
        "SELECT p.emprunteur_personne_id, e.statut FROM ent_pret p
           JOIN ent_exemplaire e ON e.etablissement_id = p.etablissement_id AND e.id = p.exemplaire_id
          WHERE p.etablissement_id = $1 AND p.id = $2",
    )
    .bind(etab)
    .bind(pret.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((emprunteur, statut.as_str()), (None, "disponible"));
    let liste = ent.cdi_pertes_for_actor(etab, adm, "admin").await.unwrap();
    let close = liste.iter().find(|x| x.id == p.id).unwrap();
    assert_eq!((close.issue.as_deref(), close.emprunteur.as_deref()), (Some("retrouve"), None));
}

/// CDI-195, 196 : une place par jour, jauge tenue, l'annulation libère la place ; un adulte ne réserve pas.
#[tokio::test]
async fn un_eleve_reserve_et_annule_sa_place() {
    let Some((ent, cast)) = crate::tests_evaluations::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    ouvrir_module(&ent, etab, dir).await;
    let compte = cast.parent_tom.user_id;
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab).await.unwrap();
    sqlx::query("DELETE FROM ent_eleve_compte WHERE etablissement_id = $1 AND (user_id = $2 OR eleve_id = $3)")
        .bind(etab)
        .bind(compte)
        .bind(cast.eleve_lea_id)
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1, $2, $3)")
        .bind(etab)
        .bind(cast.eleve_lea_id)
        .bind(compte)
        .execute(&mut *tx)
        .await
        .unwrap();
    // La base de labo est rejouée : on part sans venue ni créneau ce soir-là.
    sqlx::query("DELETE FROM ent_cdi_venue WHERE etablissement_id = $1 AND debut >= '19:00'").bind(etab).execute(&mut *tx).await.unwrap();
    sqlx::query("UPDATE ent_cdi_creneau SET retire_le = now() WHERE etablissement_id = $1 AND debut >= '19:00'").bind(etab).execute(&mut *tx).await.unwrap();
    tx.commit().await.unwrap();
    let eleve = crate::ref_commun::Acteur { etablissement_id: etab, user_id: compte, role: "eleve" };
    let demain = domain_eleve::horloge::jour_paris() + chrono::Duration::days(2);
    let n = NouveauCreneauCdi {
        jour_semaine: chrono::Datelike::weekday(&demain).number_from_monday() as i16,
        debut: chrono::NaiveTime::from_hms_opt(19, 0, 0).unwrap(),
        fin: chrono::NaiveTime::from_hms_opt(20, 0, 0).unwrap(),
        jauge: 1,
        reservable: true,
    };
    ent.cdi_creneau_ajouter_for_actor(etab, dir, "direction", n.clone()).await.unwrap();
    // L'horizon de réservation est réglable : à un jour, la place d'après-demain n'est plus proposée.
    let direction = crate::ref_commun::Acteur { etablissement_id: etab, user_id: dir, role: "direction" };
    let regler = |jours: i64| {
        let (ent, direction) = (&ent, &direction);
        async move {
            let p = ent.structure_parametres(direction).await.unwrap().into_iter().find(|p| p.definition.cle == "cdi.reservation_horizon_jours").unwrap();
            ent.structure_parametre_definir(direction, "cdi.reservation_horizon_jours", serde_json::json!(jours), p.personnalise.then_some(p.version)).await.unwrap();
        }
    };
    regler(1).await;
    assert!(!ent.cdi_places_for_actor(&eleve).await.unwrap().iter().any(|x| x.jour == demain));
    regler(14).await;
    let d = ent_types::cdi_lieu::ReserverPlaceDto { jour: demain, debut: n.debut, fin: n.fin };
    let prof = crate::ref_commun::Acteur { etablissement_id: etab, user_id: cast.prof.user_id, role: "prof" };
    assert!(ent.cdi_place_reserver_for_actor(&prof, d.clone()).await.is_err());
    ent.cdi_place_reserver_for_actor(&eleve, d.clone()).await.unwrap();
    assert!(ent.cdi_place_reserver_for_actor(&eleve, d.clone()).await.is_err());
    let p = ent.cdi_places_for_actor(&eleve).await.unwrap().into_iter().find(|p| p.jour == demain && p.debut == n.debut).unwrap();
    assert_eq!(p.restantes, 0);
    // Créneau passé : la réservation non honorée ne s'efface pas.
    let venue = p.ma_venue.unwrap();
    let dater = |jour: chrono::NaiveDate| {
        let pool = ent.pool().clone();
        async move {
            let mut tx = crate::tenant_tx::TenantTx::begin(&pool, etab).await.unwrap();
            sqlx::query("UPDATE ent_cdi_venue SET jour = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(venue)
                .bind(jour)
                .execute(&mut *tx)
                .await
                .unwrap();
            tx.commit().await.unwrap();
        }
    };
    dater(demain - chrono::Duration::days(3)).await;
    assert!(ent.cdi_place_annuler_for_actor(&eleve, venue).await.is_err());
    dater(demain).await;
    ent.cdi_place_annuler_for_actor(&eleve, venue).await.unwrap();
    assert!(ent.cdi_places_for_actor(&eleve).await.unwrap().iter().any(|x| x.jour == demain && x.debut == n.debut && x.restantes == 1 && x.ma_venue.is_none()));
}

/// BIB7 : le barème part à l'ordre du jour d'une séance, une seule fois, par qui règle le CDI et tient les instances.
#[tokio::test]
async fn bareme_inscrit_a_une_seance() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, parent) = (cast.etablissement_id, cast.direction.user_id, cast.parent_lea.user_id);
    ouvrir_module(&ent, etab, dir).await;
    let annee = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin) VALUES ($1, $2, $3, DATE '2026-09-01', DATE '2027-08-31')")
        .bind(annee)
        .bind(etab)
        .bind(format!("BIB7-{annee}"))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let instance = ent
        .instance_creer_for_actor(etab, dir, "direction", crate::instances_dem0::CreerInstance {
            type_code: None,
            libelle: Some("Commission CDI".into()),
            annee_id: annee,
            du: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            au: None,
        })
        .await
        .unwrap();
    let seance = ent
        .seance_creer_for_actor(etab, dir, "direction", crate::seances_instances::CreerSeance {
            instance_id: instance.id,
            date_seance: jour_libre(),
            heure: h(17),
            lieu: None,
            urgence: false,
            motif_urgence: None,
            sans_quorum_de: None,
        })
        .await
        .unwrap();
    let id = seance.id;
    assert!(matches!(ent.cdi_bareme_inscrire_seance_for_actor(etab, parent, "parent", id).await, Err(EntDbError::Forbidden)));
    ent.cdi_bareme_inscrire_seance_for_actor(etab, dir, "direction", id).await.unwrap();
    assert!(est_refus(&ent.cdi_bareme_inscrire_seance_for_actor(etab, dir, "direction", id).await, RefusMetier::Conflit));
    let texte: String = sqlx::query_scalar("SELECT projet_texte FROM ent_seance_point WHERE etablissement_id = $1 AND seance_id = $2")
        .bind(etab)
        .bind(id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert!(texte.contains("15,00 €") && texte.contains("50 %"), "{texte}");
}
