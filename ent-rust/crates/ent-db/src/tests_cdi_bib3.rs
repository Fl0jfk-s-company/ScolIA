//! Socle 45, lot BIB3 : mes prêts, réservations, prolongation par l'emprunteur, vue de la famille. Tests contre la base
//! locale (feature `labo`). Sans `ENT_DATABASE_URL`, scénarios ignorés.

use super::*;
use crate::cdi::*;
use crate::cdi_pret::*;
use crate::cdi_reservation::*;
use crate::tests_evaluations::labo;
use chrono::{Duration, Utc};
use uuid::Uuid;

fn est_refus<T>(r: &Result<T, EntDbError>, nature: RefusMetier) -> bool {
    matches!(r, Err(EntDbError::Refus(n, _)) if *n == nature)
}

fn isbn_unique() -> String {
    let n = (Uuid::new_v4().as_u128() % 1_000_000_000) as u64;
    let corps = format!("978{:09}", n);
    let ch: Vec<u32> = corps.chars().map(|c| c.to_digit(10).unwrap()).collect();
    let s: u32 = ch
        .iter()
        .enumerate()
        .map(|(i, d)| if i % 2 == 0 { *d } else { 3 * d })
        .sum();
    format!("{corps}{}", (10 - s % 10) % 10)
}

/// Un fonds de `n` exemplaires disponibles d'une même notice ; retourne leurs codes-barres.
async fn fonds(ent: &PgEnt, etab: Uuid, dir: Uuid, n: i32, nature: &str) -> Vec<String> {
    let loc = ent
        .cdi_localisation_poser_for_actor(
            etab,
            dir,
            "direction",
            PoserLocalisationCdi {
                id: None,
                libelle: format!("Prêt {}", Uuid::new_v4().simple()),
                site_id: None,
                salle_id: None,
                actif: true,
            },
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
                nature: nature.into(),
                titre: format!("Prêtable {}", Uuid::new_v4().simple()),
                sous_titre: None,
                serie_id: None,
                rang_serie: None,
                editeur: None,
                collection: None,
                annee: None,
                isbn: Some(isbn_unique()),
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
                confirmer_doublon: false,
                version: None,
            },
        )
        .await
        .unwrap();
    ent.cdi_exemplaires_creer_for_actor(
        etab,
        dir,
        "direction",
        CreerExemplaires {
            notice_id: notice.id,
            nombre: n,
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
    .unwrap()
    .into_iter()
    .map(|e| e.code_barres)
    .collect()
}

fn pret(jeton: &str, code: &str, motif: Option<&str>) -> OuvrirPret {
    OuvrirPret {
        jeton: jeton.into(), personne_id: None,
        code_barres: code.into(),
        derogation_motif: motif.map(str::to_string),
    }
}

async fn personne_de_user(ent: &PgEnt, etab: Uuid, user: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2")
        .bind(etab)
        .bind(user)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap()
}

pub(crate) async fn ouvrir_cdi(ent: &PgEnt, etab: Uuid, dir: Uuid) {
    ent.cdi_parametres_regler_for_actor(
        etab,
        dir,
        "direction",
        ReglerParametresCdi {
            actif: true,
            catalogue_public: false,
            delai_deliement_jours: 30,
            mode: "sigb".into(),
            version: None,
        },
    )
    .await
    .ok();
    ent.cdi_categories_amorcer_for_actor(etab, dir, "direction")
        .await
        .unwrap();
}

async fn statut_exemplaire(ent: &PgEnt, etab: Uuid, code: &str) -> String {
    sqlx::query_scalar(
        "SELECT statut FROM ent_exemplaire WHERE etablissement_id = $1 AND code_barres = $2",
    )
    .bind(etab)
    .bind(code)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

async fn notice_de(ent: &PgEnt, etab: Uuid, code: &str) -> Uuid {
    sqlx::query_scalar(
        "SELECT notice_id FROM ent_exemplaire WHERE etablissement_id = $1 AND code_barres = $2",
    )
    .bind(etab)
    .bind(code)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

/// File d'attente : réserver exige une carte et un fonds entièrement sorti ; au retour l'exemplaire est mis de côté pour le
/// premier de la file et ne se prête qu'à lui ; la prolongation est refusée tant qu'une réservation attend ; le prêt d'un autre
/// reste introuvable pour qui n'en est pas titulaire.
#[tokio::test]
async fn reserver_mettre_de_cote_et_retirer() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.direction.user_id,
    );
    let (prof, cpe) = (cast.prof.user_id, cast.cpe.user_id);
    // Module fermé : rien ne se lit.
    assert!(est_refus(
        &ent.cdi_mes_prets_for_user(etab, prof).await,
        RefusMetier::Conflit
    ));
    ouvrir_cdi(&ent, etab, dir).await;
    let codes = fonds(&ent, etab, dir, 1, "livre").await;
    let code = &codes[0];
    let notice = notice_de(&ent, etab, code).await;
    let (p_prof, p_cpe) = (
        personne_de_user(&ent, etab, prof).await,
        personne_de_user(&ent, etab, cpe).await,
    );
    let carte_prof = ent
        .cdi_carte_emettre_for_actor(etab, adm, "admin", p_prof, "personnel")
        .await
        .unwrap();
    // Sans carte : pas de réservation. Avec carte mais un exemplaire disponible : on l'emprunte, on ne réserve pas.
    assert!(est_refus(
        &ent.cdi_reserver_for_user(etab, cpe, notice).await,
        RefusMetier::Conflit
    ));
    let carte_cpe = ent
        .cdi_carte_emettre_for_actor(etab, adm, "admin", p_cpe, "personnel")
        .await
        .unwrap();
    assert!(
        est_refus(
            &ent.cdi_reserver_for_user(etab, cpe, notice).await,
            RefusMetier::Conflit
        ),
        "un exemplaire est disponible"
    );
    let p = ent
        .cdi_pret_ouvrir_for_actor(etab, adm, "admin", pret(&carte_prof.jeton, code, None))
        .await
        .unwrap();

    let r = ent.cdi_reserver_for_user(etab, cpe, notice).await.unwrap();
    assert_eq!((r.etat.as_str(), r.rang), ("en_attente", Some(1)));
    assert!(
        est_refus(
            &ent.cdi_reserver_for_user(etab, cpe, notice).await,
            RefusMetier::Conflit
        ),
        "une fois seulement"
    );
    assert!(
        est_refus(
            &ent.cdi_reserver_for_user(etab, prof, notice).await,
            RefusMetier::Conflit
        ),
        "déjà en prêt"
    );
    let mes = ent.cdi_mes_prets_for_user(etab, cpe).await.unwrap();
    assert!(mes.prets.is_empty());
    assert_eq!(
        (mes.reservations.len(), mes.reservations[0].rang),
        (1, Some(1))
    );
    assert!(
        ent.cdi_mes_prets_for_user(etab, prof)
            .await
            .unwrap()
            .reservations
            .is_empty(),
        "chacun ne voit que les siennes"
    );

    // Prolonger : le prêt d'un autre est introuvable ; le sien est refusé tant qu'une réservation attend.
    assert!(
        matches!(
            ent.cdi_pret_prolonger_for_user(etab, cpe, p.id).await,
            Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
        ),
        "le prêt d'un autre est introuvable"
    );
    assert!(est_refus(
        &ent.cdi_pret_prolonger_for_user(etab, prof, p.id).await,
        RefusMetier::Conflit
    ));

    // Retour : l'exemplaire est mis de côté pour le premier de la file.
    ent.cdi_pret_retour_for_actor(
        etab,
        adm,
        "admin",
        EnregistrerRetour {
            code_barres: code.clone(),
            etat: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(statut_exemplaire(&ent, etab, code).await, "reserve");
    let mes = ent.cdi_mes_prets_for_user(etab, cpe).await.unwrap();
    assert_eq!(mes.reservations[0].etat, "disponible");
    assert!(mes.reservations[0].expire_le.is_some());
    // Le titulaire de la carte prof ne peut pas emprunter l'exemplaire mis de côté ; le réservataire le peut.
    assert!(est_refus(
        &ent.cdi_pret_ouvrir_for_actor(etab, adm, "admin", pret(&carte_prof.jeton, code, None))
            .await,
        RefusMetier::Conflit
    ));
    ent.cdi_pret_ouvrir_for_actor(etab, adm, "admin", pret(&carte_cpe.jeton, code, None))
        .await
        .unwrap();
    assert_eq!(statut_exemplaire(&ent, etab, code).await, "en_pret");
    assert!(ent
        .cdi_mes_prets_for_user(etab, cpe)
        .await
        .unwrap()
        .reservations
        .is_empty());
    // La réservation retirée n'a plus de lien nominatif (R-CDI1).
    let (nominatifs, closes): (i64, i64) = sqlx::query_as(
        "SELECT count(*) FILTER (WHERE personne_id IS NOT NULL), count(*) FILTER (WHERE etat = 'retiree') FROM ent_reservation WHERE etablissement_id = $1 AND notice_id = $2",
    )
    .bind(etab)
    .bind(notice)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((nominatifs, closes), (0, 1));
    // Une réservation close ne se modifie plus, ne se supprime pas.
    assert!(sqlx::query(
        "UPDATE ent_reservation SET etat = 'en_attente' WHERE etablissement_id = $1"
    )
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_reservation WHERE etablissement_id = $1")
            .bind(etab)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}

/// Une mise de côté non retirée expire et passe à la suivante ; annuler une mise de côté la fait passer aussi.
#[tokio::test]
async fn expiration_annulation_et_file() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.direction.user_id,
    );
    let (prof, cpe) = (cast.prof.user_id, cast.cpe.user_id);
    ouvrir_cdi(&ent, etab, dir).await;
    let codes = fonds(&ent, etab, dir, 1, "livre").await;
    let code = &codes[0];
    let notice = notice_de(&ent, etab, code).await;
    let mut cartes = vec![];
    for u in [adm, prof, cpe, dir] {
        let p = personne_de_user(&ent, etab, u).await;
        cartes.push(
            ent.cdi_carte_emettre_for_actor(etab, adm, "admin", p, "personnel")
                .await
                .unwrap(),
        );
    }
    ent.cdi_pret_ouvrir_for_actor(etab, adm, "admin", pret(&cartes[0].jeton, code, None))
        .await
        .unwrap();
    // File : prof, cpe, direction.
    for u in [prof, cpe, dir] {
        ent.cdi_reserver_for_user(etab, u, notice).await.unwrap();
    }
    let rang = |m: &MesPrets| m.reservations[0].rang;
    assert_eq!(
        rang(&ent.cdi_mes_prets_for_user(etab, dir).await.unwrap()),
        Some(3)
    );
    ent.cdi_pret_retour_for_actor(
        etab,
        adm,
        "admin",
        EnregistrerRetour {
            code_barres: code.clone(),
            etat: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(
        ent.cdi_mes_prets_for_user(etab, prof)
            .await
            .unwrap()
            .reservations[0]
            .etat,
        "disponible"
    );
    // Rien n'a expiré tout de suite ; après huit jours, la mise de côté du prof expire et passe au cpe.
    assert_eq!(
        ent.cdi_reservations_expirer(etab, Utc::now())
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        ent.cdi_reservations_expirer(etab, Utc::now() + Duration::days(8))
            .await
            .unwrap(),
        1
    );
    assert!(ent
        .cdi_mes_prets_for_user(etab, prof)
        .await
        .unwrap()
        .reservations
        .is_empty());
    assert_eq!(
        ent.cdi_mes_prets_for_user(etab, cpe)
            .await
            .unwrap()
            .reservations[0]
            .etat,
        "disponible"
    );
    assert_eq!(
        rang(&ent.cdi_mes_prets_for_user(etab, dir).await.unwrap()),
        Some(1)
    );
    // Le cpe annule : l'exemplaire passe à la direction ; le prof ne peut pas annuler la réservation d'un autre.
    let id_cpe = ent
        .cdi_mes_prets_for_user(etab, cpe)
        .await
        .unwrap()
        .reservations[0]
        .id;
    assert!(ent
        .cdi_reservation_annuler_for_user(etab, prof, id_cpe)
        .await
        .is_err());
    ent.cdi_reservation_annuler_for_user(etab, cpe, id_cpe)
        .await
        .unwrap();
    assert_eq!(
        ent.cdi_mes_prets_for_user(etab, dir)
            .await
            .unwrap()
            .reservations[0]
            .etat,
        "disponible"
    );
    assert_eq!(statut_exemplaire(&ent, etab, code).await, "reserve");
    // Expiration par le comptoir : droit du paramétrage seulement.
    assert!(matches!(
        ent.cdi_reservations_expirer_for_actor(etab, prof, "prof")
            .await,
        Err(EntDbError::Forbidden)
    ));
}

/// La famille voit un nombre et une échéance, jamais un titre ; seul un responsable lié à l'élève le voit.
#[tokio::test]
async fn la_famille_ne_voit_aucun_titre() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.direction.user_id,
    );
    ouvrir_cdi(&ent, etab, dir).await;
    let codes = fonds(&ent, etab, dir, 1, "livre").await;
    // La fiche personne de l'élève du cast n'est pas garantie par le labo : on la crée si elle manque.
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, eleve_id) VALUES ($1, $2, 'Élève', 'CDI', $3) ON CONFLICT DO NOTHING")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(cast.eleve_lea_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let p_eleve: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(cast.eleve_lea_id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let carte = ent
        .cdi_carte_emettre_for_actor(etab, adm, "admin", p_eleve, "eleve_college")
        .await
        .unwrap();
    assert_eq!(
        ent.cdi_prets_enfant_for_user(etab, cast.parent_lea.user_id, cast.eleve_lea_id)
            .await
            .unwrap()
            .en_cours,
        0
    );
    ent.cdi_pret_ouvrir_for_actor(etab, adm, "admin", pret(&carte.jeton, &codes[0], None))
        .await
        .unwrap();
    let v = ent
        .cdi_prets_enfant_for_user(etab, cast.parent_lea.user_id, cast.eleve_lea_id)
        .await
        .unwrap();
    assert_eq!((v.en_cours, v.en_retard), (1, 0));
    assert!(v.prochaine_echeance.is_some());
    let json = serde_json::to_string(&v).unwrap();
    assert!(
        !json.contains("titre") && !json.contains("Prêtable"),
        "{json}"
    );
    // Le parent d'un autre élève ne voit rien (introuvable).
    assert!(ent
        .cdi_prets_enfant_for_user(etab, cast.parent_tom.user_id, cast.eleve_lea_id)
        .await
        .is_err());

    // « Mes prêts » de l'élève lui-même : il est reconnu par son compte d'élève, sa fiche ne portant pas de user_id.
    let compte = ent
        .register_login(&format!("cdi-{}@ent.lab", Uuid::new_v4().simple()), ent_auth::Role::Eleve, "Léa", etab)
        .await
        .unwrap();
    ent.link_eleve_compte(etab, cast.eleve_lea_id, compte.user_id).await.unwrap();
    let siens = ent.cdi_mes_prets_for_user(etab, compte.user_id).await.unwrap();
    assert_eq!(siens.prets.len(), 1);
}

/// CDI-165, 242, 259, 260 : demande des titres, bilan au départ et tuiles, sans qu'un titre sorte vers la famille.
#[tokio::test]
async fn demande_de_titres_depart_et_tuiles() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir, lea) = (cast.etablissement_id, cast.admin.user_id, cast.direction.user_id, cast.eleve_lea_id);
    let parent = cast.parent_lea.user_id;
    ouvrir_cdi(&ent, etab, dir).await;
    let codes = fonds(&ent, etab, dir, 1, "livre").await;
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, eleve_id) VALUES ($1, $2, 'Élève', 'CDI', $3) ON CONFLICT DO NOTHING")
        .bind(Uuid::new_v4()).bind(etab).bind(lea).execute(ent.pool_verif()).await.unwrap();
    let personne: Uuid = sqlx::query_scalar("SELECT id FROM ent_personne WHERE etablissement_id = $1 AND eleve_id = $2")
        .bind(etab).bind(lea).fetch_one(ent.pool_verif()).await.unwrap();
    let carte = ent.cdi_carte_emettre_for_actor(etab, adm, "admin", personne, "eleve_college").await.unwrap();
    ent.cdi_pret_ouvrir_for_actor(etab, adm, "admin", pret(&carte.jeton, &codes[0], None)).await.unwrap();

    // Demande des titres : la famille de l'élève seulement ; le documentaliste (ici l'administration) est prévenu une fois.
    assert!(ent.cdi_titres_demander_for_user(etab, cast.parent_tom.user_id, lea).await.is_err());
    ent.cdi_titres_demander_for_user(etab, parent, lea).await.unwrap();
    ent.cdi_titres_demander_for_user(etab, parent, lea).await.unwrap();
    let (avis, comptes): (i64, i64) = sqlx::query_as(
        "SELECT count(*), count(DISTINCT destinataire_user_id) FROM ent_notification_envoi WHERE etablissement_id = $1 AND kind = 'cdi_titres_demande' AND canal = 'email'",
    )
    .bind(etab).fetch_one(ent.pool_verif()).await.unwrap();
    assert!(avis >= 1 && avis == comptes, "{avis} avis pour {comptes} comptes");

    // Départ : listé à moins d'un mois, sans titre ; rien tant qu'aucun départ n'est saisi.
    let departs = || ent.cdi_departs_for_actor(etab, adm, "admin");
    assert!(departs().await.unwrap().iter().all(|d| d.eleve_id != lea));
    assert!(ent.cdi_departs_for_actor(etab, parent, "parent").await.is_err());
    sqlx::query("UPDATE ent_eleve SET date_sortie = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab).bind(lea).bind(domain_eleve::horloge::jour_paris() + Duration::days(10)).execute(ent.pool_verif()).await.unwrap();
    let d = departs().await.unwrap().into_iter().find(|d| d.eleve_id == lea).expect("départ listé");
    assert_eq!(d.en_cours, 1);
    // Le délai est réglable : à sept jours, un départ dans dix jours n'est pas encore signalé.
    let regler = |n: i64| crate::tests_reglages_p28::regler(&ent, etab, cast.direction.user_id, "cdi.rappel_depart_jours", serde_json::json!(n));
    regler(7).await;
    assert!(departs().await.unwrap().iter().all(|d| d.eleve_id != lea));
    regler(30).await;

    // Tuiles : le documentaliste voit des nombres ; la famille n'a pas cette tuile.
    let t = ent.tuile_cdi_documentaliste(etab, adm, "admin").await.unwrap().expect("tuile documentaliste");
    assert!(t.lignes.iter().any(|l| l.libelle.contains("départ")));
    assert!(!serde_json::to_string(&t).unwrap().contains("Prêtable"));
    assert!(ent.tuile_cdi_documentaliste(etab, parent, "parent").await.unwrap().is_none());

    // Élève protégé : l'avis envoyé aux personnes qui tiennent le comptoir ne le nomme pas.
    ent.poser_confidentialite(
        "direction",
        crate::eleve_confidentialite::PoserConfidentialite {
            etablissement_id: etab, eleve_id: lea, motif: "Protection".into(), mesures: vec![], du: None, au: None, acteur: dir,
        },
    )
    .await
    .unwrap();
    // L'avis du jour est déjà parti : on le met de côté pour lire celui qu'un élève protégé provoque.
    sqlx::query("UPDATE ent_notification_envoi SET cle_dedup = cle_dedup || ':avant', source_id = gen_random_uuid() \
                  WHERE etablissement_id = $1 AND kind = 'cdi_titres_demande'")
        .bind(etab).execute(ent.pool_verif()).await.unwrap();
    ent.cdi_titres_demander_for_user(etab, parent, lea).await.unwrap();
    let nom: String = sqlx::query_scalar("SELECT prenom || ' ' || nom FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
        .bind(etab).bind(lea).fetch_one(ent.pool_verif()).await.unwrap();
    let corps: Vec<String> = sqlx::query_scalar("SELECT corps FROM ent_notification_envoi \
          WHERE etablissement_id = $1 AND kind = 'cdi_titres_demande' AND source_id = $2")
        .bind(etab).bind(lea).fetch_all(ent.pool_verif()).await.unwrap();
    assert!(!corps.is_empty() && corps.iter().all(|c| !c.contains(&nom)), "nom d'un élève protégé dans un avis : {corps:?}");
    ent.lever_confidentialite("direction", etab, dir, lea, "fin_de_mesure").await.unwrap();

    sqlx::query("UPDATE ent_eleve SET date_sortie = NULL WHERE etablissement_id = $1 AND id = $2")
        .bind(etab).bind(lea).execute(ent.pool_verif()).await.unwrap();
}
