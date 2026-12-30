//! Socle 45 (CDI), lot BIB4 : séries de classe et prêt à l'internat. Tests contre la base locale (feature `labo`).
//! Sans `ENT_DATABASE_URL`, scénarios ignorés.

use super::*;
use crate::cdi::*;
use crate::cdi_pret::*;
use crate::cdi_serie::*;
use crate::tests_evaluations::labo;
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
        jeton: jeton.into(),
        personne_id: None,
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

async fn ouvrir_cdi(ent: &PgEnt, etab: Uuid, dir: Uuid) {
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

async fn pret_de(ent: &PgEnt, etab: Uuid, code: &str) -> (String, bool, Option<Uuid>) {
    sqlx::query_as(
        "SELECT p.origine, p.emprunteur_personne_id IS NOT NULL, p.serie_pret_id FROM ent_pret p
           JOIN ent_exemplaire e ON e.etablissement_id = p.etablissement_id AND e.id = p.exemplaire_id
          WHERE p.etablissement_id = $1 AND e.code_barres = $2 ORDER BY p.ouvert_le DESC LIMIT 1",
    )
    .bind(etab)
    .bind(code)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

/// Série de trois exemplaires prêtée à un professeur : un prêt par exemplaire, rattaché à la série, hors maximum personnel ;
/// refus d'un mélange de notices ; le professeur ne voit que ses séries ; le retour met fin à l'attribution et clôt la série
/// avec son dernier exemplaire ; un manquant reste rattaché au professeur et à son élève attributaire (CCD-18).
#[tokio::test]
async fn serie_preter_attribuer_et_rendre() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir, prof) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    ouvrir_cdi(&ent, etab, dir).await;
    let codes = fonds(&ent, etab, dir, 3, "livre").await;
    let autre = fonds(&ent, etab, dir, 1, "livre").await;
    let p_prof = personne_de_user(&ent, etab, prof).await;
    let carte = ent
        .cdi_carte_emettre_for_actor(etab, adm, "admin", p_prof, "personnel")
        .await
        .unwrap();
    let serie_de = |jeton: &str, c: Vec<String>| PreterSerie {
        jeton: jeton.into(),
        codes_barres: c,
        derogation_motif: None,
    };

    // Un prêt de série se fait au comptoir, sur une seule notice, avec au moins un exemplaire.
    assert!(matches!(
        ent.cdi_serie_preter_for_actor(etab, prof, "prof", serie_de(&carte.jeton, codes.clone()))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(est_refus(
        &ent.cdi_serie_preter_for_actor(etab, adm, "admin", serie_de(&carte.jeton, vec![]))
            .await,
        RefusMetier::Invalide
    ));
    let melange = vec![codes[0].clone(), autre[0].clone()];
    assert!(est_refus(
        &ent.cdi_serie_preter_for_actor(etab, adm, "admin", serie_de(&carte.jeton, melange))
            .await,
        RefusMetier::Conflit
    ));
    assert_eq!(
        statut_exemplaire(&ent, etab, &codes[0]).await,
        "disponible",
        "un refus ne laisse rien derrière lui"
    );
    // Carte d'élève interne : pas une série de classe.
    let p_cpe = personne_de_user(&ent, etab, cast.cpe.user_id).await;
    let carte_interne = ent
        .cdi_carte_emettre_for_actor(etab, adm, "admin", p_cpe, "eleve_interne")
        .await
        .unwrap();
    assert!(est_refus(
        &ent.cdi_serie_preter_for_actor(
            etab,
            adm,
            "admin",
            serie_de(&carte_interne.jeton, codes.clone())
        )
        .await,
        RefusMetier::Conflit
    ));

    let serie = ent
        .cdi_serie_preter_for_actor(etab, adm, "admin", serie_de(&carte.jeton, codes.clone()))
        .await
        .unwrap();
    assert_eq!(
        (serie.total, serie.rendus, serie.a_rendre, serie.attribues),
        (3, 0, 3, 0)
    );
    for c in &codes {
        assert_eq!(statut_exemplaire(&ent, etab, c).await, "en_pret");
        let (origine, avec_emprunteur, s) = pret_de(&ent, etab, c).await;
        assert_eq!(
            (origine.as_str(), avec_emprunteur, s),
            ("serie", true, Some(serie.id))
        );
    }
    // Ces trois prêts ne comptent pas dans le maximum personnel du professeur.
    let moi = ent
        .cdi_emprunteur_par_carte_for_actor(etab, adm, "admin", &carte.jeton)
        .await
        .unwrap();
    assert_eq!(moi.en_cours, 0);

    // Le professeur voit sa série ; le comptoir voit toutes les séries ; la vie scolaire (sans carte de professeur) rien.
    let mes = ent
        .cdi_series_pretees_for_actor(etab, prof, "prof")
        .await
        .unwrap();
    assert_eq!(mes.iter().filter(|s| s.id == serie.id).count(), 1);
    assert!(ent
        .cdi_series_pretees_for_actor(etab, adm, "admin")
        .await
        .unwrap()
        .iter()
        .any(|s| s.id == serie.id));
    assert!(matches!(
        ent.cdi_series_pretees_for_actor(etab, cast.cpe.user_id, "cpe")
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.cdi_serie_bilan_for_actor(etab, prof, "prof", Uuid::new_v4())
            .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));

    // Attribution : un élève inconnu est introuvable ; un exemplaire hors série est refusé.
    let eleve = cast.eleves[0].id;
    let attr = |c: &str, e: Uuid| AttribuerExemplaire {
        code_barres: c.into(),
        eleve_id: e,
    };
    assert!(matches!(
        ent.cdi_serie_attribuer_for_actor(
            etab,
            prof,
            "prof",
            serie.id,
            attr(&codes[0], Uuid::new_v4())
        )
        .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    assert!(est_refus(
        &ent.cdi_serie_attribuer_for_actor(etab, adm, "admin", serie.id, attr(&autre[0], eleve))
            .await,
        RefusMetier::Conflit
    ));
    let s = ent
        .cdi_serie_attribuer_for_actor(etab, adm, "admin", serie.id, attr(&codes[0], eleve))
        .await
        .unwrap();
    assert_eq!(s.attribues, 1);
    // Réattribuer le même exemplaire remplace l'attribution : une seule active.
    let eleve2 = cast.eleves[1].id;
    let s = ent
        .cdi_serie_attribuer_for_actor(etab, adm, "admin", serie.id, attr(&codes[0], eleve2))
        .await
        .unwrap();
    assert_eq!(s.attribues, 1);
    ent.cdi_serie_attribuer_for_actor(etab, adm, "admin", serie.id, attr(&codes[1], eleve))
        .await
        .unwrap();

    // Retour de deux exemplaires sur trois : le bilan montre le manquant et son attributaire.
    for c in [&codes[0], &codes[1]] {
        ent.cdi_pret_retour_for_actor(
            etab,
            adm,
            "admin",
            EnregistrerRetour {
                code_barres: c.clone(),
                etat: None,
            },
        )
        .await
        .unwrap();
    }
    let bilan = ent
        .cdi_serie_bilan_for_actor(etab, prof, "prof", serie.id)
        .await
        .unwrap();
    assert_eq!(
        (
            bilan.serie.rendus,
            bilan.serie.a_rendre,
            bilan.serie.attribues
        ),
        (2, 1, 0)
    );
    assert!(bilan.serie.close_le.is_none());
    assert_eq!(bilan.manquants.len(), 1);
    assert_eq!(bilan.manquants[0].code_barres, codes[2]);
    assert_eq!(
        bilan.manquants[0].eleve_id, None,
        "sans attribution, le manquant reste au professeur"
    );
    // CCD-18 : le professeur réattribue le manquant ; l'attribution a disparu des exemplaires rendus.
    ent.cdi_serie_attribuer_for_actor(etab, adm, "admin", serie.id, attr(&codes[2], eleve))
        .await
        .unwrap();
    let bilan = ent
        .cdi_serie_bilan_for_actor(etab, adm, "admin", serie.id)
        .await
        .unwrap();
    assert_eq!(bilan.manquants[0].eleve_id, Some(eleve));
    let nominatives: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_pret_serie_attribution WHERE etablissement_id = $1 AND serie_id = $2 AND eleve_id IS NOT NULL")
        .bind(etab)
        .bind(serie.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(nominatives, 1, "seul le manquant garde un lien nominatif");
    // Un exemplaire rendu ne s'attribue plus.
    assert!(est_refus(
        &ent.cdi_serie_attribuer_for_actor(etab, adm, "admin", serie.id, attr(&codes[0], eleve))
            .await,
        RefusMetier::Conflit
    ));

    // Dernier retour : la série se clôt et plus aucun lien nominatif ne subsiste.
    ent.cdi_pret_retour_for_actor(
        etab,
        adm,
        "admin",
        EnregistrerRetour {
            code_barres: codes[2].clone(),
            etat: None,
        },
    )
    .await
    .unwrap();
    let bilan = ent
        .cdi_serie_bilan_for_actor(etab, prof, "prof", serie.id)
        .await
        .unwrap();
    assert!(bilan.serie.close_le.is_some() && bilan.manquants.is_empty());
    assert_eq!((bilan.serie.rendus, bilan.serie.a_rendre), (3, 0));
    let nominatives: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_pret_serie_attribution WHERE etablissement_id = $1 AND serie_id = $2 AND eleve_id IS NOT NULL")
        .bind(etab)
        .bind(serie.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(nominatives, 0);
    for c in &codes {
        assert_eq!(statut_exemplaire(&ent, etab, c).await, "disponible");
    }
    // Garde en base : une attribution terminée ne change plus, une série ne se supprime pas.
    let suppr = sqlx::query("DELETE FROM ent_pret_serie WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(serie.id)
        .execute(ent.pool_verif())
        .await;
    assert!(suppr.is_err());
}

/// Prêt à l'internat : réservé aux cartes d'élèves internes, mêmes contrôles que le comptoir, origine « internat » ;
/// un droit de prêter est nécessaire.
#[tokio::test]
async fn pret_internat() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.direction.user_id,
    );
    ouvrir_cdi(&ent, etab, dir).await;
    let codes = fonds(&ent, etab, dir, 2, "livre").await;
    let p_cpe = personne_de_user(&ent, etab, cast.cpe.user_id).await;
    let p_prof = personne_de_user(&ent, etab, cast.prof.user_id).await;
    let interne = ent
        .cdi_carte_emettre_for_actor(etab, adm, "admin", p_cpe, "eleve_interne")
        .await
        .unwrap();
    let externe = ent
        .cdi_carte_emettre_for_actor(etab, adm, "admin", p_prof, "personnel")
        .await
        .unwrap();

    assert!(matches!(
        ent.cdi_pret_internat_for_actor(
            etab,
            dir,
            "direction",
            pret(&interne.jeton, &codes[0], None)
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(est_refus(
        &ent.cdi_pret_internat_for_actor(etab, adm, "admin", pret(&externe.jeton, &codes[0], None))
            .await,
        RefusMetier::Conflit
    ));
    assert_eq!(statut_exemplaire(&ent, etab, &codes[0]).await, "disponible");
    let p = ent
        .cdi_pret_internat_for_actor(etab, adm, "admin", pret(&interne.jeton, &codes[0], None))
        .await
        .unwrap();
    assert_eq!(pret_de(&ent, etab, &codes[0]).await.0, "internat");
    assert_eq!(statut_exemplaire(&ent, etab, &codes[0]).await, "en_pret");
    // Même exemplaire : déjà prêté.
    assert!(est_refus(
        &ent.cdi_pret_internat_for_actor(etab, adm, "admin", pret(&interne.jeton, &codes[0], None))
            .await,
        RefusMetier::Conflit
    ));
    // Un prêt d'internat se rend et se prolonge comme les autres.
    ent.cdi_pret_prolonger_for_actor(etab, adm, "admin", p.id)
        .await
        .unwrap();
    let r = ent
        .cdi_pret_retour_for_actor(
            etab,
            adm,
            "admin",
            EnregistrerRetour {
                code_barres: codes[0].clone(),
                etat: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(r.resultat, "rendu");
}

/// Série confiée à un autre professeur, constat de perte chiffré au barème, doublons réunis et catalogue exporté.
#[tokio::test]
async fn confier_une_serie_chiffrer_une_perte_reunir_et_exporter() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir, prof) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    ouvrir_cdi(&ent, etab, dir).await;
    let codes = fonds(&ent, etab, dir, 2, "livre").await;
    let autre = fonds(&ent, etab, dir, 1, "livre").await;
    let p_prof = personne_de_user(&ent, etab, prof).await;
    let p_cpe = personne_de_user(&ent, etab, cast.cpe.user_id).await;
    let carte = ent
        .cdi_carte_emettre_for_actor(etab, adm, "admin", p_prof, "personnel")
        .await
        .unwrap();
    let carte_cpe = ent
        .cdi_carte_emettre_for_actor(etab, adm, "admin", p_cpe, "personnel")
        .await
        .unwrap();
    let p = PreterSerie {
        jeton: carte.jeton.clone(),
        codes_barres: codes.clone(),
        derogation_motif: None,
    };
    let serie = ent
        .cdi_serie_preter_for_actor(etab, adm, "admin", p)
        .await
        .unwrap();
    assert!(est_refus(
        &ent.cdi_serie_transferer_for_actor(etab, adm, "admin", serie.id, &carte.jeton)
            .await,
        RefusMetier::Conflit
    ));
    let neuve = ent
        .cdi_serie_transferer_for_actor(etab, adm, "admin", serie.id, &carte_cpe.jeton)
        .await
        .unwrap();
    assert_eq!((neuve.total, neuve.a_rendre), (2, 2));
    assert!(est_refus(
        &ent.cdi_serie_transferer_for_actor(etab, adm, "admin", serie.id, &carte_cpe.jeton)
            .await,
        RefusMetier::Conflit
    ));

    // Barème par défaut : forfait de 15 euros, moitié pour une dégradation.
    let abime = ent_types::cdi_lieu::NouvellePerteCdi {
        code_barres: autre[0].clone(),
        nature: "degradation".into(),
        note: String::new(),
    };
    let perte = ent
        .cdi_perte_constater_for_actor(etab, adm, "admin", abime)
        .await
        .unwrap();
    assert_eq!(perte.montant_centimes, Some(750));
    let somme = ent_types::cdi_lieu::SommePerteCdiDto {
        montant_centimes: 900,
        reference_externe: "T-12".into(),
    };
    ent.cdi_perte_somme_for_actor(etab, adm, "admin", perte.id, somme)
        .await
        .unwrap();

    let export = ent
        .cdi_exporter_unimarc_for_actor(etab, adm, "admin")
        .await
        .unwrap();
    let fichier =
        base64::Engine::decode(&base64::engine::general_purpose::STANDARD, export).unwrap();
    assert!(String::from_utf8_lossy(&fichier).contains(&codes[0]));

    let notice_de = |code: String| {
        let pool = ent.pool_verif().clone();
        async move {
            sqlx::query_scalar::<_, Uuid>("SELECT notice_id FROM ent_exemplaire WHERE etablissement_id = $1 AND code_barres = $2")
                .bind(etab)
                .bind(code)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    let (a, b) = (
        notice_de(codes[0].clone()).await,
        notice_de(autre[0].clone()).await,
    );
    // Série encore dehors sur la notice en double : refus.
    assert!(est_refus(
        &ent.cdi_notices_fusionner_for_actor(etab, adm, "admin", b, a)
            .await,
        RefusMetier::Conflit
    ));
    ent.cdi_notices_fusionner_for_actor(etab, adm, "admin", a, b)
        .await
        .unwrap();
    assert_eq!(notice_de(autre[0].clone()).await, a);
    assert!(est_refus(
        &ent.cdi_notices_fusionner_for_actor(etab, adm, "admin", a, b)
            .await,
        RefusMetier::Conflit
    ));
}

/// Prêt demandé par téléphone : fermé par défaut, rien n'est prêté avant la validation du comptoir.
#[tokio::test]
async fn pret_demande_au_telephone_puis_valide() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir, prof) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    ouvrir_cdi(&ent, etab, dir).await;
    let codes = fonds(&ent, etab, dir, 1, "livre").await;
    let p_prof = personne_de_user(&ent, etab, prof).await;
    ent.cdi_carte_emettre_for_actor(etab, adm, "admin", p_prof, "personnel")
        .await
        .unwrap();
    let demande = || ent_types::cdi_demande::DemanderPretDto {
        code_barres: codes[0].clone(),
    };
    let regler = |v| {
        ent.cdi_pret_mobile_regler_for_actor(
            etab,
            dir,
            "direction",
            ent_types::cdi_demande::ReglagePretMobileDto { pret_mobile: v },
        )
    };
    regler(false).await.unwrap();
    assert!(est_refus(
        &ent.cdi_demander_pret_for_actor(etab, prof, "prof", demande())
            .await,
        RefusMetier::Conflit
    ));
    regler(true).await.unwrap();
    let d = ent
        .cdi_demander_pret_for_actor(etab, prof, "prof", demande())
        .await
        .unwrap();
    assert_eq!((d.etat.as_str(), d.emprunteur), ("en_attente", None));
    assert!(est_refus(
        &ent.cdi_demander_pret_for_actor(etab, prof, "prof", demande())
            .await,
        RefusMetier::Conflit
    ));
    assert!(matches!(
        ent.cdi_demandes_for_actor(etab, prof, "prof").await,
        Err(EntDbError::Forbidden)
    ));
    assert_eq!(statut_exemplaire(&ent, etab, &codes[0]).await, "disponible");
    assert!(ent
        .cdi_demandes_for_actor(etab, adm, "admin")
        .await
        .unwrap()
        .iter()
        .any(|x| x.id == d.id && x.emprunteur.is_some()));
    ent.cdi_demande_valider_for_actor(etab, adm, "admin", d.id)
        .await
        .unwrap();
    assert_eq!(statut_exemplaire(&ent, etab, &codes[0]).await, "en_pret");
    assert!(ent
        .cdi_demandes_for_actor(etab, adm, "admin")
        .await
        .unwrap()
        .iter()
        .all(|x| x.id != d.id));
    regler(false).await.unwrap();
}

/// Règlement et liens lus par tous et tenus par le documentaliste, bilan en nombres, contrôle de conservation.
#[tokio::test]
async fn informations_bilan_et_conservation() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir, prof, parent) = (
        cast.etablissement_id,
        cast.admin.user_id,
        cast.direction.user_id,
        cast.prof.user_id,
        cast.parent_lea.user_id,
    );
    ouvrir_cdi(&ent, etab, dir).await;
    fonds(&ent, etab, dir, 1, "livre").await;
    let lien = |adresse: &str| ent_types::cdi_vie::NouvelleRessourceCdiDto {
        titre: "Sitothèque".into(),
        adresse: adresse.into(),
        rubrique: String::new(),
    };
    assert!(matches!(
        ent.cdi_ressource_ajouter_for_actor(etab, prof, "prof", lien("https://exemple.org"))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(est_refus(
        &ent.cdi_ressource_ajouter_for_actor(etab, adm, "admin", lien("javascript:alert(1)"))
            .await,
        RefusMetier::Invalide
    ));
    ent.cdi_ressource_ajouter_for_actor(etab, adm, "admin", lien("https://exemple.org"))
        .await
        .unwrap();
    ent.cdi_reglement_poser_for_actor(etab, adm, "admin", "Silence.")
        .await
        .unwrap();
    let infos = ent.cdi_infos_for_actor(etab, prof, "prof").await.unwrap();
    assert_eq!(infos.reglement, "Silence.");
    let id = infos
        .ressources
        .iter()
        .find(|r| r.titre == "Sitothèque")
        .unwrap()
        .id;
    ent.cdi_ressource_retirer_for_actor(etab, adm, "admin", id)
        .await
        .unwrap();
    assert!(ent
        .cdi_ressource_retirer_for_actor(etab, adm, "admin", id)
        .await
        .is_err());

    assert!(
        ent.cdi_bilan_annuel_for_actor(etab, adm, "admin")
            .await
            .unwrap()
            .exemplaires_entres
            >= 1
    );
    assert!(matches!(
        ent.cdi_bilan_annuel_for_actor(etab, parent, "parent").await,
        Err(EntDbError::Forbidden)
    ));
    let c = ent
        .cdi_controle_conservation_for_actor(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(c.en_retard_de_deliement, 0);
    assert!(matches!(
        ent.cdi_appeler_adulte_for_actor(etab, prof, "prof").await,
        Err(EntDbError::Forbidden)
    ));
    ent.cdi_appeler_adulte_for_actor(etab, adm, "admin")
        .await
        .unwrap();
}
