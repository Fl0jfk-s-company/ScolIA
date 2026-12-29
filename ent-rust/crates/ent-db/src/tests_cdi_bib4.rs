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
    let (etab, adm, dir, prof) = (cast.etablissement_id, cast.admin.user_id, cast.direction.user_id, cast.prof.user_id);
    ouvrir_cdi(&ent, etab, dir).await;
    let codes = fonds(&ent, etab, dir, 3, "livre").await;
    let autre = fonds(&ent, etab, dir, 1, "livre").await;
    let p_prof = personne_de_user(&ent, etab, prof).await;
    let carte = ent.cdi_carte_emettre_for_actor(etab, adm, "admin", p_prof, "personnel").await.unwrap();
    let serie_de = |jeton: &str, c: Vec<String>| PreterSerie { jeton: jeton.into(), codes_barres: c, derogation_motif: None };

    // Un prêt de série se fait au comptoir, sur une seule notice, avec au moins un exemplaire.
    assert!(matches!(ent.cdi_serie_preter_for_actor(etab, prof, "prof", serie_de(&carte.jeton, codes.clone())).await, Err(EntDbError::Forbidden)));
    assert!(est_refus(&ent.cdi_serie_preter_for_actor(etab, adm, "admin", serie_de(&carte.jeton, vec![])).await, RefusMetier::Invalide));
    let melange = vec![codes[0].clone(), autre[0].clone()];
    assert!(est_refus(&ent.cdi_serie_preter_for_actor(etab, adm, "admin", serie_de(&carte.jeton, melange)).await, RefusMetier::Conflit));
    assert_eq!(statut_exemplaire(&ent, etab, &codes[0]).await, "disponible", "un refus ne laisse rien derrière lui");
    // Carte d'élève interne : pas une série de classe.
    let p_cpe = personne_de_user(&ent, etab, cast.cpe.user_id).await;
    let carte_interne = ent.cdi_carte_emettre_for_actor(etab, adm, "admin", p_cpe, "eleve_interne").await.unwrap();
    assert!(est_refus(&ent.cdi_serie_preter_for_actor(etab, adm, "admin", serie_de(&carte_interne.jeton, codes.clone())).await, RefusMetier::Conflit));

    let serie = ent.cdi_serie_preter_for_actor(etab, adm, "admin", serie_de(&carte.jeton, codes.clone())).await.unwrap();
    assert_eq!((serie.total, serie.rendus, serie.a_rendre, serie.attribues), (3, 0, 3, 0));
    for c in &codes {
        assert_eq!(statut_exemplaire(&ent, etab, c).await, "en_pret");
        let (origine, avec_emprunteur, s) = pret_de(&ent, etab, c).await;
        assert_eq!((origine.as_str(), avec_emprunteur, s), ("serie", true, Some(serie.id)));
    }
    // Ces trois prêts ne comptent pas dans le maximum personnel du professeur.
    let moi = ent.cdi_emprunteur_par_carte_for_actor(etab, adm, "admin", &carte.jeton).await.unwrap();
    assert_eq!(moi.en_cours, 0);

    // Le professeur voit sa série ; le comptoir voit toutes les séries ; la vie scolaire (sans carte de professeur) rien.
    let mes = ent.cdi_series_pretees_for_actor(etab, prof, "prof").await.unwrap();
    assert_eq!(mes.iter().filter(|s| s.id == serie.id).count(), 1);
    assert!(ent.cdi_series_pretees_for_actor(etab, adm, "admin").await.unwrap().iter().any(|s| s.id == serie.id));
    assert!(matches!(ent.cdi_series_pretees_for_actor(etab, cast.cpe.user_id, "cpe").await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.cdi_serie_bilan_for_actor(etab, prof, "prof", Uuid::new_v4()).await, Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))));

    // Attribution : un élève inconnu est introuvable ; un exemplaire hors série est refusé.
    let eleve = cast.eleves[0].id;
    let attr = |c: &str, e: Uuid| AttribuerExemplaire { code_barres: c.into(), eleve_id: e };
    assert!(matches!(ent.cdi_serie_attribuer_for_actor(etab, prof, "prof", serie.id, attr(&codes[0], Uuid::new_v4())).await, Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))));
    assert!(est_refus(&ent.cdi_serie_attribuer_for_actor(etab, adm, "admin", serie.id, attr(&autre[0], eleve)).await, RefusMetier::Conflit));
    let s = ent.cdi_serie_attribuer_for_actor(etab, adm, "admin", serie.id, attr(&codes[0], eleve)).await.unwrap();
    assert_eq!(s.attribues, 1);
    // Réattribuer le même exemplaire remplace l'attribution : une seule active.
    let eleve2 = cast.eleves[1].id;
    let s = ent.cdi_serie_attribuer_for_actor(etab, adm, "admin", serie.id, attr(&codes[0], eleve2)).await.unwrap();
    assert_eq!(s.attribues, 1);
    ent.cdi_serie_attribuer_for_actor(etab, adm, "admin", serie.id, attr(&codes[1], eleve)).await.unwrap();

    // Retour de deux exemplaires sur trois : le bilan montre le manquant et son attributaire.
    for c in [&codes[0], &codes[1]] {
        ent.cdi_pret_retour_for_actor(etab, adm, "admin", EnregistrerRetour { code_barres: c.clone(), etat: None }).await.unwrap();
    }
    let bilan = ent.cdi_serie_bilan_for_actor(etab, prof, "prof", serie.id).await.unwrap();
    assert_eq!((bilan.serie.rendus, bilan.serie.a_rendre, bilan.serie.attribues), (2, 1, 0));
    assert!(bilan.serie.close_le.is_none());
    assert_eq!(bilan.manquants.len(), 1);
    assert_eq!(bilan.manquants[0].code_barres, codes[2]);
    assert_eq!(bilan.manquants[0].eleve_id, None, "sans attribution, le manquant reste au professeur");
    // CCD-18 : le professeur réattribue le manquant ; l'attribution a disparu des exemplaires rendus.
    ent.cdi_serie_attribuer_for_actor(etab, adm, "admin", serie.id, attr(&codes[2], eleve)).await.unwrap();
    let bilan = ent.cdi_serie_bilan_for_actor(etab, adm, "admin", serie.id).await.unwrap();
    assert_eq!(bilan.manquants[0].eleve_id, Some(eleve));
    let nominatives: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_pret_serie_attribution WHERE etablissement_id = $1 AND serie_id = $2 AND eleve_id IS NOT NULL")
        .bind(etab)
        .bind(serie.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(nominatives, 1, "seul le manquant garde un lien nominatif");
    // Un exemplaire rendu ne s'attribue plus.
    assert!(est_refus(&ent.cdi_serie_attribuer_for_actor(etab, adm, "admin", serie.id, attr(&codes[0], eleve)).await, RefusMetier::Conflit));

    // Dernier retour : la série se clôt et plus aucun lien nominatif ne subsiste.
    ent.cdi_pret_retour_for_actor(etab, adm, "admin", EnregistrerRetour { code_barres: codes[2].clone(), etat: None }).await.unwrap();
    let bilan = ent.cdi_serie_bilan_for_actor(etab, prof, "prof", serie.id).await.unwrap();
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
    let suppr = sqlx::query("DELETE FROM ent_pret_serie WHERE etablissement_id = $1 AND id = $2").bind(etab).bind(serie.id).execute(ent.pool_verif()).await;
    assert!(suppr.is_err());
}

/// Prêt à l'internat : réservé aux cartes d'élèves internes, mêmes contrôles que le comptoir, origine « internat » ;
/// un droit de prêter est nécessaire.
#[tokio::test]
async fn pret_internat() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, adm, dir) = (cast.etablissement_id, cast.admin.user_id, cast.direction.user_id);
    ouvrir_cdi(&ent, etab, dir).await;
    let codes = fonds(&ent, etab, dir, 2, "livre").await;
    let p_cpe = personne_de_user(&ent, etab, cast.cpe.user_id).await;
    let p_prof = personne_de_user(&ent, etab, cast.prof.user_id).await;
    let interne = ent.cdi_carte_emettre_for_actor(etab, adm, "admin", p_cpe, "eleve_interne").await.unwrap();
    let externe = ent.cdi_carte_emettre_for_actor(etab, adm, "admin", p_prof, "personnel").await.unwrap();

    assert!(matches!(ent.cdi_pret_internat_for_actor(etab, dir, "direction", pret(&interne.jeton, &codes[0], None)).await, Err(EntDbError::Forbidden)));
    assert!(est_refus(&ent.cdi_pret_internat_for_actor(etab, adm, "admin", pret(&externe.jeton, &codes[0], None)).await, RefusMetier::Conflit));
    assert_eq!(statut_exemplaire(&ent, etab, &codes[0]).await, "disponible");
    let p = ent.cdi_pret_internat_for_actor(etab, adm, "admin", pret(&interne.jeton, &codes[0], None)).await.unwrap();
    assert_eq!(pret_de(&ent, etab, &codes[0]).await.0, "internat");
    assert_eq!(statut_exemplaire(&ent, etab, &codes[0]).await, "en_pret");
    // Même exemplaire : déjà prêté.
    assert!(est_refus(&ent.cdi_pret_internat_for_actor(etab, adm, "admin", pret(&interne.jeton, &codes[0], None)).await, RefusMetier::Conflit));
    // Un prêt d'internat se rend et se prolonge comme les autres.
    ent.cdi_pret_prolonger_for_actor(etab, adm, "admin", p.id).await.unwrap();
    let r = ent.cdi_pret_retour_for_actor(etab, adm, "admin", EnregistrerRetour { code_barres: codes[0].clone(), etat: None }).await.unwrap();
    assert_eq!(r.resultat, "rendu");
}
