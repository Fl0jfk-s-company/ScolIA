//! Socle 29, lots P8 à P13 sur une base locale (feature `labo`) : page d'alerte branchée sur l'alerte réelle et « Mes élèves sont en
//! sécurité », composition de l'accueil, liens, postes partagés, rappels personnels, signalements, mesure sans personne.

use super::*;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use ent_types::accueil::AlerteSaisieDto;
use ent_types::portail::{ModePortail, ProfilPortail};
use ent_types::portail_perso::{
    CompterEcran, CreerPostePartage, EcrireRappel, EnregistrerModele, EnregistrerPreferences,
    EnvoyerRetour, LienEtablissement, LiensEtablissement, RaccourciPortail, ReglagePortailEtab,
    TraiterRetour,
};
use uuid::Uuid;

fn est_forbidden<T>(r: &Result<T, EntDbError>) -> bool {
    matches!(r, Err(EntDbError::Forbidden))
}

fn aujourdhui() -> NaiveDate {
    PgEnt::maintenant_local().date()
}

/// Heure de Paris d'un jour, en temps universel.
fn utc(jour: NaiveDate, h: u32, m: u32) -> DateTime<Utc> {
    let local = jour.and_hms_opt(h, m, 0).unwrap();
    let t = local.and_utc();
    t - (crate::assiduite::heure_paris(t) - local)
}

/// À La Réunion, 8 h 30 à Paris est déjà la fin de matinée : le geste suit l'heure de l'établissement.
#[tokio::test]
async fn en_securite_suit_l_heure_de_l_etablissement() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, d, p) = (cast.etablissement_id, &cast.direction, &cast.prof);
    let ici = ent.maintenant_etablissement(etab).await.unwrap();
    sqlx::query(
        "INSERT INTO ent_etablissement_parametre (etablissement_id, fuseau) VALUES ($1, 'Indian/Reunion')
         ON CONFLICT (etablissement_id) DO UPDATE SET fuseau = EXCLUDED.fuseau",
    )
    .bind(etab)
    .execute(ent.pool())
    .await
    .unwrap();
    let ecart = ent.maintenant_etablissement(etab).await.unwrap() - ici;
    assert!(
        (119..=181).contains(&ecart.num_minutes()),
        "deux ou trois heures de plus : {ecart}"
    );

    // 8 h 30 là-bas, en temps universel : la séance du matin est en cours.
    let instant = |m| aujourdhui().and_hms_opt(4, m, 0).unwrap().and_utc();
    let saisie = AlerteSaisieDto {
        kind: "incendie".into(),
        exercice: true,
    };
    ent.declencher_alerte_a(etab, d.user_id, d.role.as_str(), &saisie, instant(26))
        .await
        .unwrap();
    let (surs, _) = ent
        .portail_en_securite(etab, p.user_id, p.role.as_str(), &[], &[], instant(30))
        .await
        .unwrap();
    assert!(surs > 0, "les élèves de la séance de 8 h, heure locale");
}

/// Le professeur en cours voit ses élèves dans la page d'alerte et les déclare en sécurité d'un geste ; un exercice ne
/// s'affiche pas chez les familles ; la levée rend l'accueil ordinaire.
#[tokio::test]
async fn alerte_reelle_eleves_en_charge_et_pointage_d_un_geste() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, jour) = (cast.etablissement_id, aujourdhui());
    let quand = jour.and_hms_opt(8, 30, 0).unwrap();
    let page = |p: &crate::seed::LaboPersona| {
        let (u, r) = (p.user_id, p.role.as_str());
        let ent = &ent;
        async move { ent.portail_aujourdhui(etab, u, r, quand).await.unwrap() }
    };
    let (d, p) = (&cast.direction, &cast.prof);

    let sans = ent
        .portail_en_securite(etab, p.user_id, p.role.as_str(), &[], &[], utc(jour, 8, 30))
        .await;
    assert!(sans.is_err(), "aucune alerte ouverte");

    // Exercice : le personnel le voit, la famille garde son accueil.
    let saisie = |exercice| AlerteSaisieDto {
        kind: "incendie".into(),
        exercice,
    };
    let ex = ent
        .declencher_alerte_a(
            etab,
            d.user_id,
            d.role.as_str(),
            &saisie(true),
            utc(jour, 8, 20),
        )
        .await
        .unwrap();
    assert_eq!(page(p).await.mode, ModePortail::Alerte);
    assert_ne!(page(&cast.parent_lea).await.mode, ModePortail::Alerte);
    ent.lever_alerte_a(etab, d.user_id, d.role.as_str(), ex.id, utc(jour, 8, 25))
        .await
        .unwrap();
    assert_ne!(page(p).await.mode, ModePortail::Alerte);

    let al = ent
        .declencher_alerte_a(
            etab,
            d.user_id,
            d.role.as_str(),
            &saisie(false),
            utc(jour, 8, 26),
        )
        .await
        .unwrap();
    let pg = page(p).await;
    let en_charge = pg.alerte.expect("page d'alerte").eleves_en_charge;
    assert!(!en_charge.is_empty(), "les élèves de la séance en cours");
    let ids: Vec<Uuid> = en_charge.iter().filter_map(|e| e.eleve_id).collect();
    assert!(ids.contains(&cast.eleve_lea_id), "élève de la 4B");
    assert!(
        !ids.contains(&cast.eleve_tom_id),
        "élève d'une autre classe"
    );

    let fam = page(&cast.parent_lea).await;
    assert_eq!(fam.mode, ModePortail::Alerte);
    let txt = serde_json::to_string(&fam).unwrap();
    assert!(fam.alerte.unwrap().eleves_en_charge.is_empty());
    assert!(
        !txt.to_lowercase().contains("incendie"),
        "la nature n'est pas dite aux familles"
    );

    // L'établissement peut ne pas montrer l'alerte aux familles.
    ent.portail_reglage_etab_enregistrer(
        etab,
        d.user_id,
        d.role.as_str(),
        ReglagePortailEtab {
            mesure_active: true,
            alerte_familles: false,
        },
    )
    .await
    .unwrap();
    assert_ne!(page(&cast.parent_lea).await.mode, ModePortail::Alerte);

    // Un élève d'une autre classe est refusé, rien n'est écrit ; sinon, un geste pointe toute la séance.
    let r = p.role.as_str();
    let ailleurs = ent
        .portail_en_securite(
            etab,
            p.user_id,
            r,
            &[cast.eleve_tom_id],
            &[],
            utc(jour, 8, 30),
        )
        .await;
    assert!(est_forbidden(&ailleurs));
    let parent = &cast.parent_lea;
    assert!(est_forbidden(
        &ent.portail_en_securite(
            etab,
            parent.user_id,
            parent.role.as_str(),
            &[],
            &[],
            utc(jour, 8, 30)
        )
        .await
    ));
    let (surs, manquants) = ent
        .portail_en_securite(
            etab,
            p.user_id,
            r,
            &[cast.eleve_lea_id],
            &[],
            utc(jour, 8, 31),
        )
        .await
        .unwrap();
    assert_eq!((surs as usize, manquants), (ids.len() - 1, 1));
    let e = page(p).await.alerte.unwrap().eleves_en_charge;
    for x in &e {
        let attendu = if x.eleve_id == Some(cast.eleve_lea_id) {
            "signalé manquant"
        } else {
            "en sécurité"
        };
        assert_eq!(x.presence, attendu, "{}", x.libelle);
    }
    // Un second geste ne fait pas disparaître l'élève cherchée ; après la sonnerie, le professeur garde sa classe ; il dit
    // expressément qu'il l'a retrouvée.
    let (_, manquants) = ent
        .portail_en_securite(etab, p.user_id, r, &[], &[], utc(jour, 12, 30))
        .await
        .unwrap();
    assert_eq!(manquants, 1, "toujours cherchée");
    let (surs, manquants) = ent
        .portail_en_securite(
            etab,
            p.user_id,
            r,
            &[],
            &[cast.eleve_lea_id],
            utc(jour, 12, 31),
        )
        .await
        .unwrap();
    assert_eq!((surs as usize, manquants), (ids.len(), 0));
    // La consigne suit la personne sur tous les écrans ; la famille ne la voit pas ici (réglage ci-dessus).
    let a_1230 = jour.and_hms_opt(12, 30, 0).unwrap();
    assert!(ent
        .portail_alerte_consigne(etab, r, a_1230)
        .await
        .unwrap()
        .is_some());
    assert!(ent
        .portail_alerte_consigne(etab, "parent", a_1230)
        .await
        .unwrap()
        .is_none());
    ent.lever_alerte_a(etab, d.user_id, d.role.as_str(), al.id, utc(jour, 13, 0))
        .await
        .unwrap();
}

/// La personne range, épingle et masque ; l'essentiel ne se masque pas ; le modèle de l'établissement s'applique à qui n'a
/// rien choisi ; la langue et la discrétion suivent la personne ; seule la direction règle l'établissement.
#[tokio::test]
async fn composition_modele_liens_et_langue() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (d, p, f) = (&cast.direction, &cast.prof, &cast.parent_lea);
    let mut prefs = ent
        .portail_preferences(etab, p.user_id, p.role.as_str())
        .await
        .unwrap();
    assert!(!prefs.personnalise && !prefs.mode_discret && prefs.langue == "fr");
    assert!(prefs.tuiles.len() > 2);

    // Modèle de l'établissement : la dernière tuile passe en tête chez le professeur qui n'a rien choisi.
    let derniere = prefs.tuiles.last().unwrap().code.clone();
    let modele = EnregistrerModele {
        ordre: vec![derniere.clone()],
        raccourcis: vec![RaccourciPortail {
            libelle: "Mes classes".into(),
            chemin: "/web/classes".into(),
        }],
    };
    assert!(est_forbidden(
        &ent.portail_modele_enregistrer(
            etab,
            p.user_id,
            p.role.as_str(),
            ProfilPortail::Professeur,
            &modele
        )
        .await
    ));
    ent.portail_modele_enregistrer(
        etab,
        d.user_id,
        d.role.as_str(),
        ProfilPortail::Professeur,
        &modele,
    )
    .await
    .unwrap();
    prefs = ent
        .portail_preferences(etab, p.user_id, p.role.as_str())
        .await
        .unwrap();
    assert_eq!(prefs.tuiles[0].code, derniere);

    // Son propre choix l'emporte, et se remet au modèle en envoyant une liste vide.
    let mut choix = prefs.tuiles.clone();
    choix.reverse();
    let masquee = choix.iter().position(|t| t.masquable).unwrap();
    choix[masquee].masquee = true;
    let b = EnregistrerPreferences {
        tuiles: Some(choix.clone()),
        mode_discret: Some(true),
        ..Default::default()
    };
    let apres = ent
        .portail_preferences_enregistrer(etab, p.user_id, p.role.as_str(), &b)
        .await
        .unwrap();
    assert!(apres.personnalise && apres.mode_discret);
    assert!(apres
        .tuiles
        .iter()
        .any(|t| t.code == choix[masquee].code && t.masquee));

    // Une famille ne masque pas son « À faire ».
    let mut fam = ent
        .portail_preferences(etab, f.user_id, f.role.as_str())
        .await
        .unwrap()
        .tuiles;
    let i = fam
        .iter()
        .position(|t| t.code == "afaire.famille")
        .expect("à faire famille");
    fam[i].masquee = true;
    let b = EnregistrerPreferences {
        tuiles: Some(fam),
        ..Default::default()
    };
    assert!(ent
        .portail_preferences_enregistrer(etab, f.user_id, f.role.as_str(), &b)
        .await
        .is_err());

    // Langue : les titres et les phrases connues sont traduits.
    let b = EnregistrerPreferences {
        langue: Some("en".into()),
        ..Default::default()
    };
    ent.portail_preferences_enregistrer(etab, f.user_id, f.role.as_str(), &b)
        .await
        .unwrap();
    let quand = aujourdhui().and_hms_opt(10, 0, 0).unwrap();
    let pg = ent
        .portail_aujourdhui(etab, f.user_id, f.role.as_str(), quand)
        .await
        .unwrap();
    assert_eq!(pg.langue, "en");
    let b = EnregistrerPreferences {
        langue: Some("xx".into()),
        ..Default::default()
    };
    assert!(ent
        .portail_preferences_enregistrer(etab, f.user_id, f.role.as_str(), &b)
        .await
        .is_err());

    // Liens : réservés à leur public, https seulement.
    let lien = |url: &str, profils: Vec<ProfilPortail>| LiensEtablissement {
        liens: vec![LienEtablissement {
            libelle: "Cantine".into(),
            url: url.into(),
            profils,
        }],
    };
    for mauvais in [
        "http://exemple.fr",
        "javascript:alert(1)",
        "https://a@exemple.fr",
    ] {
        assert!(ent
            .portail_liens_enregistrer(etab, d.user_id, d.role.as_str(), &lien(mauvais, vec![]))
            .await
            .is_err());
    }
    ent.portail_liens_enregistrer(
        etab,
        d.user_id,
        d.role.as_str(),
        &lien(
            "https://cantine.exemple.fr/menu",
            vec![ProfilPortail::Famille],
        ),
    )
    .await
    .unwrap();
    let voit = |p: &crate::seed::LaboPersona| {
        let (u, r) = (p.user_id, p.role.as_str());
        let ent = &ent;
        async move {
            ent.portail_aujourdhui(etab, u, r, quand)
                .await
                .unwrap()
                .liens
                .len()
        }
    };
    assert_eq!((voit(f).await, voit(p).await), (1, 0));
    assert!(!ent
        .portail_journal(etab, d.user_id, d.role.as_str())
        .await
        .unwrap()
        .is_empty());

    // « Voir comme » : des exemples, jamais la donnée d'une famille.
    let v = ent
        .portail_voir_comme(
            etab,
            d.user_id,
            d.role.as_str(),
            ProfilPortail::Famille,
            aujourdhui(),
        )
        .await
        .unwrap();
    let txt = serde_json::to_string(&v).unwrap();
    assert!(!txt.contains("Potter") && !txt.contains("Malefoy"));
    assert!(est_forbidden(
        &ent.portail_voir_comme(
            etab,
            p.user_id,
            p.role.as_str(),
            ProfilPortail::Famille,
            aujourdhui()
        )
        .await
    ));
}

/// Poste partagé : reconnu par son jeton dans son seul établissement, plus jamais une fois retiré.
#[tokio::test]
async fn poste_partage_reconnu_puis_retire() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, d) = (cast.etablissement_id, &cast.direction);
    let b = CreerPostePartage {
        libelle: "Accueil".into(),
        inactivite_minutes: 5,
    };
    let p = &cast.prof;
    assert!(est_forbidden(
        &ent.portail_poste_declarer(etab, p.user_id, p.role.as_str(), &b)
            .await
    ));
    let (poste, jeton) = ent
        .portail_poste_declarer(etab, d.user_id, d.role.as_str(), &b)
        .await
        .unwrap();
    let r = ent
        .portail_poste_reconnu(etab, &jeton)
        .await
        .unwrap()
        .expect("reconnu");
    assert_eq!(r.inactivite_minutes, 5);
    // La session s'éteint côté serveur au délai du poste ; un délai plus long ne la rallonge pas.
    let session = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_session (id, user_id, etablissement_id, token_hash, expires_at, created_at, client, last_seen_at,
                                  inactivite_max_secs, assurance, portee)
         VALUES ($1,$2,$3,$4, now() + interval '1 hour', now(), 'web', now(), 7200, 'mot_de_passe', 'complete')",
    )
    .bind(session)
    .bind(d.user_id)
    .bind(etab)
    .bind(session.to_string())
    .execute(ent.pool_verif())
    .await
    .unwrap();
    ent.portail_poste_borner(session, 5).await.unwrap();
    ent.portail_poste_borner(session, 60).await.unwrap();
    let delai: Option<i32> =
        sqlx::query_scalar("SELECT inactivite_max_secs FROM ent_session WHERE id = $1")
            .bind(session)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(delai, Some(300));
    assert!(ent
        .portail_poste_reconnu(Uuid::new_v4(), &jeton)
        .await
        .unwrap()
        .is_none());
    assert!(ent
        .portail_poste_reconnu(etab, "autre")
        .await
        .unwrap()
        .is_none());
    ent.portail_poste_retirer(etab, d.user_id, d.role.as_str(), poste.id)
        .await
        .unwrap();
    assert!(ent
        .portail_poste_reconnu(etab, &jeton)
        .await
        .unwrap()
        .is_none());
}

/// Rappels : lus par leur seul auteur, direction comprise ; l'élève doit être dans la portée ; effacés à la fin de l'année.
#[tokio::test]
async fn rappels_lus_par_leur_seul_auteur_et_effaces() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, jour) = (cast.etablissement_id, aujourdhui());
    let (d, f) = (&cast.direction, &cast.parent_lea);
    let r = |eleve_id| EcrireRappel {
        texte: "Rendre le livre".into(),
        echeance_le: Some(jour),
        eleve_id,
        fait: false,
    };
    let id = ent
        .rappel_creer(
            etab,
            f.user_id,
            f.role.as_str(),
            &r(Some(cast.eleve_lea_id)),
            jour,
        )
        .await
        .unwrap();
    assert!(est_forbidden(
        &ent.rappel_creer(
            etab,
            f.user_id,
            f.role.as_str(),
            &r(Some(cast.eleve_tom_id)),
            jour
        )
        .await
    ));
    let mut miens = ent
        .rappels_miens(etab, f.user_id, f.role.as_str(), jour)
        .await
        .unwrap();
    assert_eq!(miens.len(), 1);
    assert!(!miens[0].en_retard && miens[0].eleve.is_some());
    miens = ent
        .rappels_miens(etab, f.user_id, f.role.as_str(), jour + Duration::days(1))
        .await
        .unwrap();
    assert!(miens[0].en_retard);

    // La direction ne le lit, ne le corrige ni ne l'efface.
    assert!(ent
        .rappels_miens(etab, d.user_id, d.role.as_str(), jour)
        .await
        .unwrap()
        .is_empty());
    assert!(ent
        .rappel_modifier(etab, d.user_id, id, &r(None))
        .await
        .is_err());
    assert!(ent.rappel_supprimer(etab, d.user_id, id).await.is_err());

    let mut fait = r(None);
    fait.fait = true;
    ent.rappel_modifier(etab, f.user_id, id, &fait)
        .await
        .unwrap();
    assert!(
        ent.rappels_miens(etab, f.user_id, f.role.as_str(), jour)
            .await
            .unwrap()[0]
            .fait
    );

    // L'effacement de fin d'année passe sans auteur posé.
    ent.portail_nettoyer(etab, jour).await.unwrap();
    assert_eq!(
        ent.rappels_miens(etab, f.user_id, f.role.as_str(), jour)
            .await
            .unwrap()
            .len(),
        1,
        "pas avant la fin de l'année"
    );
    ent.portail_nettoyer(etab, jour + Duration::days(800))
        .await
        .unwrap();
    assert!(ent
        .rappels_miens(etab, f.user_id, f.role.as_str(), jour)
        .await
        .unwrap()
        .is_empty());
}

/// Signalements : l'auteur suit le sien, l'équipe répond, un refus s'explique. Mesure : des nombres, coupée par la
/// personne ou par l'établissement, et cachée quand elle est trop petite pour rester anonyme.
#[tokio::test]
async fn signalements_et_mesure_sans_personne() {
    let Some((ent, cast)) = crate::tests_d022_bis::labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, jour) = (cast.etablissement_id, aujourdhui());
    let (d, f, p) = (&cast.direction, &cast.parent_lea, &cast.prof);
    let id = ent
        .retour_envoyer(
            etab,
            f.user_id,
            &EnvoyerRetour {
                nature: "probleme".into(),
                ecran: format!("/web/eleves/{}?x=1", cast.eleve_lea_id),
                texte: "Le bouton ne répond pas.".into(),
            },
        )
        .await
        .unwrap();
    assert!(est_forbidden(
        &ent.retours_a_traiter(etab, f.user_id, f.role.as_str())
            .await
    ));
    assert!(ent.retours_miens(etab, p.user_id).await.unwrap().is_empty());
    let l = ent
        .retours_a_traiter(etab, d.user_id, d.role.as_str())
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].ecran, "eleves", "aucun identifiant dans l'écran");
    let t = |etat: &str, rep: Option<&str>| TraiterRetour {
        etat: etat.into(),
        reponse: rep.map(String::from),
    };
    assert!(ent
        .retour_traiter(etab, d.user_id, d.role.as_str(), id, &t("ecarte", None))
        .await
        .is_err());
    ent.retour_traiter(
        etab,
        d.user_id,
        d.role.as_str(),
        id,
        &t("resolu", Some("Corrigé, merci.")),
    )
    .await
    .unwrap();
    let m = ent.retours_miens(etab, f.user_id).await.unwrap();
    assert_eq!(
        (m[0].etat.as_str(), m[0].reponse.as_deref()),
        ("resolu", Some("Corrigé, merci."))
    );

    let c = CompterEcran {
        ecran: "/web/accueil".into(),
        support: "web".into(),
    };
    for _ in 0..3 {
        ent.portail_mesurer(etab, f.user_id, f.role.as_str(), &c, jour)
            .await
            .unwrap();
    }
    let a = ent
        .portail_audience(etab, d.user_id, d.role.as_str(), 30, jour)
        .await
        .unwrap();
    assert!(a.active && a.par_ecran.len() == 1);
    assert!(a.par_ecran[0].nombre.is_none(), "trop peu pour être montré");
    for _ in 0..20 {
        ent.portail_mesurer(etab, f.user_id, f.role.as_str(), &c, jour)
            .await
            .unwrap();
    }
    let refuse = EnregistrerPreferences {
        mesure_refusee: Some(true),
        ..Default::default()
    };
    ent.portail_preferences_enregistrer(etab, f.user_id, f.role.as_str(), &refuse)
        .await
        .unwrap();
    assert!(!ent.portail_mesure_permise(etab, f.user_id).await.unwrap());
    ent.portail_mesurer(etab, f.user_id, f.role.as_str(), &c, jour)
        .await
        .unwrap();
    let a = ent
        .portail_audience(etab, d.user_id, d.role.as_str(), 30, jour)
        .await
        .unwrap();
    assert_eq!(a.par_ecran[0].nombre, Some(23));
    assert!(est_forbidden(
        &ent.portail_audience(etab, p.user_id, p.role.as_str(), 30, jour)
            .await
    ));
}
