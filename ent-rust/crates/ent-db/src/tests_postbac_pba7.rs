//! Socle 51, lot PBA7 (contrat d'apprentissage en lecture, maîtres, liens) et correctifs PBA6 (trace des exceptions,
//! appartenance au groupe). Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::postbac_pba6::rythme_en_semaines;
use crate::postbac_pba7::*;
use crate::tests_paie_rh1::donner;
use chrono::{Duration, NaiveDate};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

fn aujourdhui() -> NaiveDate {
    domain_eleve::horloge::jour_paris()
}

/// SIRET à clé valide, tiré au hasard.
fn siret_valide() -> String {
    loop {
        let n = Uuid::new_v4().as_u128() % 10_000_000_000_000;
        for d in 0..10 {
            let s = format!("{n:013}{d}");
            if domain_eleve::siret_cle_valide(&s) {
                return s;
            }
        }
    }
}

async fn apprenant(ent: &PgEnt, etab: Uuid) -> Uuid {
    let nom = Uuid::new_v4().simple().to_string()[..6].replace(char::is_numeric, "x");
    ent.create_eleve(domain_eleve::CreateEleve {
        etablissement_id: etab,
        nom: format!("Con{nom}"),
        prenom: "Léa".into(),
        ine: None,
        sexe: Some("F".into()),
        date_naissance: NaiveDate::from_ymd_opt(2006, 3, 9),
        numero_badge: None,
        redoublant: false,
        classe: None,
        regime: None,
        mef: None,
        site: None,
        date_entree: Some(aujourdhui() - Duration::days(300)),
        date_sortie: None,
        motif_sortie: None,
        actor_user_id: None,
    })
    .await
    .unwrap()
    .id
}

fn nouveau(
    eleve: Uuid,
    employeur: Uuid,
    siret: &str,
    debut: NaiveDate,
    etat: &str,
    numero: Option<&str>,
) -> NouveauContrat {
    NouveauContrat {
        eleve_id: eleve,
        source: "cfa_externe".into(),
        reference_source: Some("CFA-2026-001".into()),
        employeur_entreprise_id: employeur,
        siret_execution: siret.into(),
        diplome_code: "BTS-SIO".into(),
        rncp_code: Some("RNCP35340".into()),
        opco_code: None,
        debut,
        fin: debut + Duration::days(364),
        debut_formation: Some(debut),
        numero_depot: numero.map(String::from),
        etat_initial: etat.into(),
        duree_derogatoire: false,
    }
}

#[tokio::test]
async fn contrat_essai_rupture_maitre_et_lien() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let coo = cast.direction.user_id;
    donner(
        &ent,
        etab,
        coo,
        &["apprentissage.contrats", "apprentissage.calendrier"],
    )
    .await;
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, ent_aujourdhui())")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let groupe = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_groupe (id, etablissement_id, annee_id, code, libelle) VALUES ($1,$2,$3,$4,'Apprentis BTS 1')")
        .bind(groupe).bind(etab).bind(annee).bind(format!("APC{}", &groupe.simple().to_string()[..8]))
        .execute(ent.pool_verif()).await.unwrap();
    let (e1, e2, hors) = (
        apprenant(&ent, etab).await,
        apprenant(&ent, etab).await,
        apprenant(&ent, etab).await,
    );
    // Premier lundi une semaine après le début de l'année : calendrier 1 semaine en centre, 1 semaine en entreprise, sur 52 semaines.
    let (debut_annee,): (NaiveDate,) =
        sqlx::query_as("SELECT date_debut FROM ent_annee_scolaire WHERE id = $1")
            .bind(annee)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let mut lundi = debut_annee + Duration::days(8);
    while lundi.format("%u").to_string() != "1" {
        lundi += Duration::days(1);
    }
    for e in [e1, e2] {
        sqlx::query("INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, groupe_id, date_debut) VALUES (gen_random_uuid(),$1,$2,$3,$4,$5)")
            .bind(etab).bind(annee).bind(e).bind(groupe).bind(lundi - Duration::days(7))
            .execute(ent.pool_verif()).await.unwrap();
    }
    let jours: Vec<(NaiveDate, String)> =
        rythme_en_semaines(lundi, lundi + Duration::days(363), 1, 1, true)
            .unwrap()
            .into_iter()
            .map(|(d, l)| (d, l.to_string()))
            .collect();
    let cal = ent
        .alternance_creer(etab, coo, "direction", groupe, annee, "1/1", &jours)
        .await
        .unwrap();
    ent.alternance_publier(etab, coo, "direction", cal)
        .await
        .unwrap();

    // ── Correctifs PBA6 : l'exception garde la trace de ce qu'elle remplace ; l'élève doit être dans un groupe doté d'un calendrier. ──
    let jour = lundi + Duration::days(8);
    assert!(
        ent.alternance_exception(etab, coo, "direction", hors, jour, "conge", "hors groupe")
            .await
            .is_err(),
        "élève hors du groupe"
    );
    ent.alternance_exception(
        etab,
        coo,
        "direction",
        e1,
        jour,
        "centre",
        "entreprise fermée",
    )
    .await
    .unwrap();
    ent.alternance_exception(etab, coo, "direction", e1, jour, "conge", "congé accordé")
        .await
        .unwrap();
    let trace: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT action, lieu_avant, lieu_apres FROM ent_alternance_exception_journal WHERE etablissement_id = $1 AND eleve_id = $2 AND jour = $3 ORDER BY le, action DESC",
    ).bind(etab).bind(e1).bind(jour).fetch_all(ent.pool_verif()).await.unwrap();
    assert_eq!(trace.len(), 2);
    assert!(trace.contains(&("pose".into(), None, Some("centre".into()))));
    assert!(trace.contains(&(
        "remplace".into(),
        Some("centre".into()),
        Some("conge".into())
    )));
    assert!(sqlx::query(
        "UPDATE ent_alternance_exception_journal SET lieu_apres = 'x' WHERE eleve_id = $1"
    )
    .bind(e1)
    .execute(ent.pool_verif())
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_alternance_exception_journal WHERE eleve_id = $1")
            .bind(e1)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    // ── Employeur ──
    let siret = siret_valide();
    let employeur = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_entreprise (id, etablissement_id, raison_sociale, siret, created_by_user_id) VALUES ($1,$2,'Atelier Dupont',$3,$4)")
        .bind(employeur).bind(etab).bind(&siret).bind(coo).execute(ent.pool_verif()).await.unwrap();

    // ── Enregistrement : droits, SIRET, durée, SIREN, chevauchement, numéro de dépôt ──
    let ok = nouveau(e1, employeur, &siret, lundi, "depose", Some("DEP-001"));
    assert!(matches!(
        ent.contrat_enregistrer(etab, cast.parent_lea.user_id, "parent", &ok)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let mut mauvais = ok.clone();
    mauvais.siret_execution = "12345678901234".into();
    assert!(
        ent.contrat_enregistrer(etab, coo, "direction", &mauvais)
            .await
            .is_err(),
        "clé du SIRET"
    );
    let mut mauvais = ok.clone();
    mauvais.fin = lundi + Duration::days(60);
    assert!(
        ent.contrat_enregistrer(etab, coo, "direction", &mauvais)
            .await
            .is_err(),
        "moins de 6 mois"
    );
    mauvais.fin = lundi + Duration::days(365 * 3 + 30);
    assert!(
        ent.contrat_enregistrer(etab, coo, "direction", &mauvais)
            .await
            .is_err(),
        "plus de 3 ans"
    );
    // VO45 : avec la durée dérogatoire légale, 4 ans sont admis, pas davantage (élève sans autre contrat : annulé ensuite).
    mauvais.duree_derogatoire = true;
    mauvais.fin = lundi.checked_add_months(chrono::Months::new(48)).unwrap() + Duration::days(1);
    assert!(
        ent.contrat_enregistrer(etab, coo, "direction", &mauvais)
            .await
            .is_err(),
        "plus de 4 ans"
    );
    let quatre_ans = NouveauContrat {
        eleve_id: apprenant(&ent, etab).await,
        fin: lundi.checked_add_months(chrono::Months::new(48)).unwrap(),
        numero_depot: Some("DEP-48".into()),
        ..mauvais.clone()
    };
    let c48 = ent
        .contrat_enregistrer(etab, coo, "direction", &quatre_ans)
        .await
        .unwrap();
    assert!(
        ent.contrat_lire(etab, coo, "direction", c48)
            .await
            .unwrap()
            .0
            .duree_derogatoire
    );
    let mut mauvais = ok.clone();
    mauvais.siret_execution = loop {
        let s = siret_valide();
        if s[..9] != siret[..9] {
            break s;
        }
    };
    assert!(
        ent.contrat_enregistrer(etab, coo, "direction", &mauvais)
            .await
            .is_err(),
        "autre entreprise"
    );
    let mut mauvais = ok.clone();
    mauvais.numero_depot = None;
    assert!(
        ent.contrat_enregistrer(etab, coo, "direction", &mauvais)
            .await
            .is_err(),
        "contrat déposé sans numéro"
    );
    let c1 = ent
        .contrat_enregistrer(etab, coo, "direction", &ok)
        .await
        .unwrap();
    assert!(
        ent.contrat_enregistrer(etab, coo, "direction", &ok)
            .await
            .is_err(),
        "chevauchement du même élève"
    );
    let autre = nouveau(e2, employeur, &siret, lundi, "depose", Some("DEP-001"));
    assert!(
        ent.contrat_enregistrer(etab, coo, "direction", &autre)
            .await
            .is_err(),
        "numéro de dépôt déjà attribué"
    );
    // Contrat de e2 : cycle complet depuis le projet.
    let c2 = ent
        .contrat_enregistrer(
            etab,
            coo,
            "direction",
            &nouveau(e2, employeur, &siret, lundi, "projet", None),
        )
        .await
        .unwrap();
    let piece = Uuid::new_v4();
    assert!(
        ent.contrat_avancer(etab, coo, "direction", c2, &Etape::Signature, lundi, None)
            .await
            .is_err(),
        "CERFA obligatoire"
    );
    assert!(
        ent.contrat_avancer(etab, coo, "direction", c2, &Etape::Debut, lundi, None)
            .await
            .is_err(),
        "pas de saut d'étape"
    );
    ent.contrat_avancer(
        etab,
        coo,
        "direction",
        c2,
        &Etape::Signature,
        lundi,
        Some(piece),
    )
    .await
    .unwrap();
    ent.contrat_avancer(
        etab,
        coo,
        "direction",
        c2,
        &Etape::Transmission,
        lundi,
        None,
    )
    .await
    .unwrap();
    ent.contrat_avancer(etab, coo, "direction", c2, &Etape::Refus, lundi, None)
        .await
        .unwrap();
    ent.contrat_avancer(
        etab,
        coo,
        "direction",
        c2,
        &Etape::Transmission,
        lundi,
        None,
    )
    .await
    .unwrap();
    assert!(
        ent.contrat_avancer(
            etab,
            coo,
            "direction",
            c2,
            &Etape::Depot {
                numero: "DEP-001".into()
            },
            lundi,
            None
        )
        .await
        .is_err(),
        "numéro déjà pris"
    );
    ent.contrat_avancer(
        etab,
        coo,
        "direction",
        c2,
        &Etape::Depot {
            numero: "DEP-002".into(),
        },
        lundi,
        None,
    )
    .await
    .unwrap();
    ent.contrat_avancer(etab, coo, "direction", c2, &Etape::Debut, lundi, None)
        .await
        .unwrap();
    let (cc2, faits) = ent.contrat_lire(etab, coo, "direction", c2).await.unwrap();
    assert_eq!(
        (cc2.etat.as_str(), cc2.numero_depot.as_deref()),
        ("en_cours", Some("DEP-002"))
    );
    assert_eq!(faits.len(), 7);
    assert!(faits
        .iter()
        .any(|f| f.nature == "signature" && f.objet_id == Some(piece)));
    // Avenant : nouvelle fin dans les bornes, objet obligatoire.
    assert!(ent
        .contrat_avenant(
            etab,
            coo,
            "direction",
            c2,
            lundi,
            Some(lundi + Duration::days(60)),
            "trop court",
            None,
            false
        )
        .await
        .is_err());
    assert!(ent
        .contrat_avenant(etab, coo, "direction", c2, lundi, None, " ", None, false)
        .await
        .is_err());
    ent.contrat_avenant(
        etab,
        coo,
        "direction",
        c2,
        lundi + Duration::days(200),
        Some(lundi + Duration::days(500)),
        "prolongation",
        None,
        false,
    )
    .await
    .unwrap();
    // VO45 : au-delà de 3 ans, l'avenant exige la case ; une fois posée, elle reste.
    let longue = Some(lundi.checked_add_months(chrono::Months::new(42)).unwrap());
    assert!(ent
        .contrat_avenant(
            etab,
            coo,
            "direction",
            c2,
            lundi,
            longue,
            "42 mois sans la case",
            None,
            false
        )
        .await
        .is_err());
    ent.contrat_avenant(
        etab,
        coo,
        "direction",
        c2,
        lundi,
        longue,
        "42 mois",
        None,
        true,
    )
    .await
    .unwrap();
    assert!(
        ent.contrat_lire(etab, coo, "direction", c2)
            .await
            .unwrap()
            .0
            .duree_derogatoire
    );
    ent.contrat_avenant(
        etab,
        coo,
        "direction",
        c2,
        lundi,
        Some(lundi + Duration::days(500)),
        "retour",
        None,
        false,
    )
    .await
    .unwrap();
    assert_eq!(
        ent.contrat_lire(etab, coo, "direction", c2)
            .await
            .unwrap()
            .0
            .fin,
        lundi + Duration::days(500)
    );
    // Gardes de la base : identité figée, pas de suppression, faits en ajout seul.
    assert!(
        sqlx::query("UPDATE ent_apprentissage_contrat SET eleve_id = $2 WHERE id = $1")
            .bind(c1)
            .bind(e2)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_apprentissage_contrat WHERE id = $1")
            .bind(c1)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "UPDATE ent_apprentissage_contrat_fait SET detail = 'x' WHERE contrat_id = $1"
    )
    .bind(c1)
    .execute(ent.pool_verif())
    .await
    .is_err());

    // ── Période d'essai : 45 jours d'entreprise du calendrier (exception comprise) ──
    // La 1re semaine est en centre, la 2e en entreprise : le mercredi de la 2e semaine fait 3 jours, moins le mardi posé en congé.
    let essai = ent
        .contrat_essai(etab, coo, "direction", c1, lundi + Duration::days(9))
        .await
        .unwrap();
    assert_eq!(
        (
            essai.jours_comptes,
            essai.jours_restants,
            essai.terminee,
            essai.alerte
        ),
        (2, 43, false, false),
        "3 jours d'entreprise dont un en congé (exception)"
    );
    // Avant tout jour d'entreprise : 0 jour compté.
    assert_eq!(
        ent.contrat_essai(etab, coo, "direction", c1, lundi + Duration::days(3))
            .await
            .unwrap()
            .jours_comptes,
        0
    );
    // 9 semaines d'entreprise : sans l'exception, le 45e jour serait le vendredi de la 18e semaine ; le congé le repousse au lundi suivant l'entreprise.
    let f = essai.fin_estimee.expect("calendrier assez long");
    assert_eq!(f, lundi + Duration::days(7 * 19));
    let fin_essai = ent
        .contrat_essai(etab, coo, "direction", c1, f)
        .await
        .unwrap();
    assert_eq!(
        (
            fin_essai.jours_restants,
            fin_essai.terminee,
            fin_essai.alerte
        ),
        (0, false, true),
        "le 45e jour est encore dans l'essai"
    );
    assert!(
        ent.contrat_essai(etab, coo, "direction", c1, f + Duration::days(1))
            .await
            .unwrap()
            .terminee
    );
    assert!(
        ent.contrat_essai(etab, coo, "direction", c1, f - Duration::days(14))
            .await
            .unwrap()
            .alerte,
        "moins de 10 jours restants"
    );

    // ── Maître d'apprentissage et lien ──
    let personne = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, email) VALUES ($1,$2,'Martin','Paul','paul@exemple.test')")
        .bind(personne).bind(etab).execute(ent.pool_verif()).await.unwrap();
    assert!(
        ent.lien_ouvrir(etab, coo, "direction", c1, personne, 30)
            .await
            .is_err(),
        "pas encore maître"
    );
    ent.maitre_declarer(etab, coo, "direction", c1, personne, lundi)
        .await
        .unwrap();
    assert!(ent
        .lien_ouvrir(etab, coo, "direction", c1, personne, 0)
        .await
        .is_err());
    assert!(ent
        .lien_ouvrir(etab, coo, "direction", c1, personne, 400)
        .await
        .is_err());
    assert!(matches!(
        ent.lien_ouvrir(etab, cast.parent_lea.user_id, "parent", c1, personne, 30)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let (lien, jeton) = ent
        .lien_ouvrir(etab, coo, "direction", c1, personne, 30)
        .await
        .unwrap();
    let (stocke,): (String,) =
        sqlx::query_as("SELECT empreinte_jeton FROM ent_apprentissage_lien WHERE id = $1")
            .bind(lien)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(
        !jeton.contains(&stocke) && stocke.len() == 64,
        "seule l'empreinte est conservée"
    );
    let vue = ent.lien_consulter(&jeton).await.unwrap();
    assert_eq!(
        (vue.contrat_id, vue.etat.as_str(), vue.diplome_code.as_str()),
        (c1, "depose", "BTS-SIO")
    );
    assert!(
        !vue.calendrier.is_empty(),
        "calendrier des 60 prochains jours"
    );
    assert_eq!(
        ent.lien_acces_resume(etab, coo, "direction", lien)
            .await
            .unwrap()
            .0,
        2
    );
    for faux in [
        "",
        "x",
        &jeton[..jeton.len() - 1],
        &format!("{}-{}", etab.simple(), "0".repeat(64)),
    ] {
        assert!(
            ent.lien_consulter(faux).await.is_err(),
            "jeton refusé : {faux}"
        );
    }
    // Un lien ne donne que son contrat : celui de e2 reste invisible, et un lien révoqué ne répond plus.
    ent.lien_revoquer(etab, coo, "direction", lien)
        .await
        .unwrap();
    assert!(ent.lien_consulter(&jeton).await.is_err());
    assert!(
        ent.lien_revoquer(etab, coo, "direction", lien)
            .await
            .is_err(),
        "déjà révoqué"
    );
    let (_, jeton2) = ent
        .lien_ouvrir(etab, coo, "direction", c1, personne, 30)
        .await
        .unwrap();
    assert!(ent.lien_consulter(&jeton2).await.is_ok());
    // Maître sorti : ses liens sont révoqués.
    let maitres = ent
        .maitres_du_contrat(etab, coo, "direction", c1)
        .await
        .unwrap();
    ent.maitre_terminer(
        etab,
        coo,
        "direction",
        maitres[0].id,
        aujourdhui() - Duration::days(1),
    )
    .await
    .unwrap();
    assert!(ent.lien_consulter(&jeton2).await.is_err());

    // ── Maître désigné sans identifiant : contact de l'employeur ou nom saisi ──
    let contact = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_entreprise_contact (id, etablissement_id, entreprise_id, nom, prenom, email) VALUES ($1,$2,$3,'Moreau','Claire','claire@exemple.test')")
        .bind(contact).bind(etab).bind(employeur).execute(ent.pool_verif()).await.unwrap();
    assert_eq!(
        ent.contacts_employeur(etab, coo, "direction", c1)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(ent
        .employeurs_apprentissage(etab, coo, "direction")
        .await
        .unwrap()
        .iter()
        .any(|e| e.id == employeur));
    assert!(ent
        .alternance_options(etab, coo, "direction")
        .await
        .unwrap()
        .calendriers
        .iter()
        .any(|c| c.0 == cal));
    let parent = cast.parent_lea.user_id;
    assert!(matches!(
        ent.contacts_employeur(etab, parent, "parent", c1).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.employeurs_apprentissage(etab, parent, "parent").await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.alternance_options(etab, parent, "parent").await,
        Err(EntDbError::Forbidden)
    ));
    let demain = aujourdhui() + Duration::days(2);
    let par_contact = ChoixMaitre::Contact(contact);
    assert!(matches!(
        ent.maitre_declarer_choix(etab, parent, "parent", c1, &par_contact, demain)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(
        ent.maitre_declarer_choix(
            etab,
            coo,
            "direction",
            c1,
            &ChoixMaitre::Contact(Uuid::new_v4()),
            demain
        )
        .await
        .is_err(),
        "contact inconnu"
    );
    assert!(ent
        .maitre_declarer_choix(
            etab,
            coo,
            "direction",
            c1,
            &ChoixMaitre::Saisi {
                nom: " ".into(),
                prenom: "A".into(),
                email: None
            },
            demain
        )
        .await
        .is_err());
    ent.maitre_declarer_choix(etab, coo, "direction", c1, &par_contact, demain)
        .await
        .unwrap();
    // La même personne (nom, prénom, courriel) est reprise, jamais créée deux fois.
    let saisi = ChoixMaitre::Saisi {
        nom: "moreau".into(),
        prenom: "claire".into(),
        email: Some("Claire@exemple.test".into()),
    };
    ent.maitre_declarer_choix(
        etab,
        coo,
        "direction",
        c1,
        &saisi,
        demain + Duration::days(1),
    )
    .await
    .unwrap();
    let claire: Vec<Uuid> = ent
        .maitres_du_contrat(etab, coo, "direction", c1)
        .await
        .unwrap()
        .into_iter()
        .filter(|m| m.nom == "Moreau")
        .map(|m| m.personne_id)
        .collect();
    assert_eq!(claire.len(), 2);
    assert_eq!(claire[0], claire[1]);

    // ── Rupture ──
    let (_, jeton3) = {
        ent.maitre_declarer(
            etab,
            coo,
            "direction",
            c1,
            personne,
            aujourdhui() + Duration::days(1),
        )
        .await
        .unwrap();
        // Le maître redéclaré n'est en fonction que demain : pas de lien aujourd'hui.
        assert!(ent
            .lien_ouvrir(etab, coo, "direction", c1, personne, 30)
            .await
            .is_err());
        ent.maitre_declarer(etab, coo, "direction", c2, personne, lundi)
            .await
            .unwrap();
        ent.lien_ouvrir(etab, coo, "direction", c2, personne, 30)
            .await
            .unwrap()
    };
    assert!(ent.lien_consulter(&jeton3).await.is_ok());
    // Pendant l'essai (e1) : sans motif, écrit obligatoire.
    let etat = ent
        .contrat_rompre(
            etab,
            coo,
            "direction",
            c1,
            lundi + Duration::days(10),
            None,
            Uuid::new_v4(),
        )
        .await;
    assert_eq!(etat.unwrap(), "rompu_essai");
    assert!(
        ent.contrat_rompre(
            etab,
            coo,
            "direction",
            c1,
            lundi + Duration::days(11),
            None,
            Uuid::new_v4()
        )
        .await
        .is_err(),
        "déjà rompu"
    );
    assert!(
        sqlx::query("UPDATE ent_apprentissage_contrat SET etat = 'en_cours' WHERE id = $1")
            .bind(c1)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "contrat clos figé"
    );
    // Après l'essai (e2) : motif légal obligatoire ; les liens sont révoqués.
    let apres = f + Duration::days(3);
    assert!(ent
        .contrat_rompre(etab, coo, "direction", c2, apres, None, Uuid::new_v4())
        .await
        .is_err());
    assert!(ent
        .contrat_rompre(
            etab,
            coo,
            "direction",
            c2,
            apres,
            Some("inventé"),
            Uuid::new_v4()
        )
        .await
        .is_err());
    assert_eq!(
        ent.contrat_rompre(
            etab,
            coo,
            "direction",
            c2,
            apres,
            Some("accord"),
            Uuid::new_v4()
        )
        .await
        .unwrap(),
        "rompu"
    );
    assert!(
        ent.lien_consulter(&jeton3).await.is_err(),
        "rupture : liens révoqués (R-PBA9)"
    );
    let (c2f, f2) = ent.contrat_lire(etab, coo, "direction", c2).await.unwrap();
    assert_eq!(c2f.etat, "rompu");
    assert!(f2.iter().any(|x| x.nature == "rupture"
        && x.motif_code.as_deref() == Some("accord")
        && x.objet_id.is_some()));
    assert!(
        ent.contrat_terminer(etab, coo, "direction", c2, apres)
            .await
            .is_err(),
        "un contrat rompu ne se termine pas"
    );
    assert!(
        ent.maitre_declarer(etab, coo, "direction", c2, personne, apres)
            .await
            .is_err(),
        "contrat clos"
    );
}

/// VO44 : la liquidation judiciaire de l'employeur est un motif légal de rupture (C. trav. L6222-18) : le motif saisi est gardé.
#[tokio::test]
async fn vo44_la_liquidation_judiciaire_est_un_motif_de_rupture() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let coo = cast.direction.user_id;
    donner(&ent, etab, coo, &["apprentissage.contrats"]).await;
    let siret = siret_valide();
    let employeur = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_entreprise (id, etablissement_id, raison_sociale, siret, created_by_user_id) VALUES ($1,$2,'Atelier Dupont',$3,$4)")
        .bind(employeur).bind(etab).bind(&siret).bind(coo).execute(ent.pool_verif()).await.unwrap();
    let debut = aujourdhui() - Duration::days(30);
    for (motif, attendu) in [
        ("liquidation_judiciaire", "liquidation_judiciaire"),
        ("inventé", "essai"),
    ] {
        let eleve = apprenant(&ent, etab).await;
        let numero = format!("DEP-{}", &Uuid::new_v4().simple().to_string()[..8]);
        let c = ent
            .contrat_enregistrer(
                etab,
                coo,
                "direction",
                &nouveau(eleve, employeur, &siret, debut, "depose", Some(&numero)),
            )
            .await
            .unwrap();
        ent.contrat_rompre(
            etab,
            coo,
            "direction",
            c,
            aujourdhui(),
            Some(motif),
            Uuid::new_v4(),
        )
        .await
        .unwrap();
        let (_, faits) = ent.contrat_lire(etab, coo, "direction", c).await.unwrap();
        assert!(
            faits
                .iter()
                .any(|x| x.nature == "rupture" && x.motif_code.as_deref() == Some(attendu)),
            "{motif}"
        );
    }
}
