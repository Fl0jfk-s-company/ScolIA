//! Contrôle d'honorabilité (7930) et listes aux mairies (7931), contre PostgreSQL (labo). Chaque test travaille dans un
//! établissement supplémentaire.

use super::*;
use chrono::{Duration, NaiveDate, Utc};
use ent_types::obligations::*;
use uuid::Uuid;

async fn labo() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, _) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some(ent)
}

#[tokio::test]
async fn honorabilite_de_bout_en_bout() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, "direction");
    let prof = (cast.prof.user_id, "prof");
    let maintenant = Utc::now();
    let jour = domain_eleve::horloge::date_paris(maintenant);

    assert!(
        ent.hono_lister_for_actor(etab, prof.0, prof.1, maintenant)
            .await
            .is_err(),
        "réservé"
    );
    let liste = ent
        .hono_lister_for_actor(etab, dir.0, dir.1, maintenant)
        .await
        .expect("liste");
    let p = liste
        .iter()
        .find(|a| a.user_id == Some(prof.0))
        .expect("le personnel est listé d'office");
    assert_eq!(p.etat, "a_verifier");
    assert!(
        !liste
            .iter()
            .any(|a| a.user_id == Some(cast.parent_lea.user_id)),
        "pas les familles"
    );

    let id = ent
        .hono_ajouter_adulte_for_actor(
            etab,
            dir.0,
            dir.1,
            &NouvelAdulteBody {
                nom: "Essai".into(),
                prenom: "Benevole".into(),
                categorie: "benevole".into(),
            },
        )
        .await
        .expect("bénévole");
    let verif =
        |user: Option<Uuid>, personne: Option<Uuid>, le: NaiveDate| VerificationHonorabiliteBody {
            user_id: user,
            personne_id: personne,
            statut: "valide".into(),
            origine: "attestation".into(),
            verifie_le: le,
            echeance: None,
        };
    assert!(
        ent.hono_verifier_for_actor(
            etab,
            dir.0,
            dir.1,
            &verif(Some(dir.0), None, jour),
            maintenant
        )
        .await
        .is_err(),
        "pas soi-même"
    );
    assert!(ent
        .hono_verifier_for_actor(
            etab,
            dir.0,
            dir.1,
            &verif(Some(cast.parent_lea.user_id), None, jour),
            maintenant
        )
        .await
        .is_err());
    assert!(ent
        .hono_verifier_for_actor(etab, dir.0, dir.1, &verif(None, None, jour), maintenant)
        .await
        .is_err());
    assert!(ent
        .hono_verifier_for_actor(
            etab,
            dir.0,
            dir.1,
            &verif(Some(prof.0), None, jour + Duration::days(1)),
            maintenant
        )
        .await
        .is_err());
    ent.hono_verifier_for_actor(
        etab,
        dir.0,
        dir.1,
        &verif(Some(prof.0), None, jour),
        maintenant,
    )
    .await
    .expect("prof");
    ent.hono_verifier_for_actor(
        etab,
        dir.0,
        dir.1,
        &verif(None, Some(id), jour - Duration::days(400)),
        maintenant,
    )
    .await
    .expect("ancienne");

    let liste = ent
        .hono_lister_for_actor(etab, dir.0, dir.1, maintenant)
        .await
        .expect("liste");
    assert_eq!(
        liste
            .iter()
            .find(|a| a.user_id == Some(prof.0))
            .map(|a| a.etat.as_str()),
        Some("valide")
    );
    assert_eq!(
        liste
            .iter()
            .find(|a| a.personne_id == Some(id))
            .map(|a| a.etat.as_str()),
        Some("echue")
    );
    assert_eq!(
        liste.first().map(|a| a.etat.as_str()),
        Some("echue"),
        "les urgences d'abord"
    );

    assert!(
        ent.hono_regler_for_actor(
            etab,
            dir.0,
            dir.1,
            &ReglageHonorabiliteDto {
                validite_mois: 24,
                preavis_jours: 10
            }
        )
        .await
        .is_err(),
        "un an au plus"
    );
    ent.hono_regler_for_actor(
        etab,
        dir.0,
        dir.1,
        &ReglageHonorabiliteDto {
            validite_mois: 6,
            preavis_jours: 10,
        },
    )
    .await
    .expect("réglage");

    // Même vérification pour l'internat : la garde de nuit et sa liste lisent les deux saisies.
    assert!(ent
        .honorabilite_lister_a(etab, dir.0, dir.1, maintenant)
        .await
        .expect("internat")
        .iter()
        .any(|h| h.user_id == prof.0 && h.a_jour));
    // Une échéance de plusieurs années saisie à l'internat ne dispense pas du contrôle annuel.
    ent.honorabilite_enregistrer_a(
        etab,
        dir.0,
        dir.1,
        &ent_types::internat_pilotage::HonorabiliteSaisieDto {
            user_id: prof.0,
            statut: "valide".into(),
            verifie_le: jour - Duration::days(400),
            echeance: jour + Duration::days(400),
        },
        maintenant,
    )
    .await
    .expect("internat");
    let etat_du_prof = |l: Vec<AdulteHonorabiliteDto>| {
        l.into_iter()
            .find(|a| a.user_id == Some(prof.0))
            .map(|a| a.etat)
    };
    let l = ent
        .hono_lister_for_actor(etab, dir.0, dir.1, maintenant)
        .await
        .expect("liste");
    assert_eq!(etat_du_prof(l).as_deref(), Some("echue"));
    // Parti (accès fermé) : il n'est plus à vérifier.
    sqlx::query(
        "UPDATE ent_membership SET etat = 'ferme' WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(prof.0)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let l = ent
        .hono_lister_for_actor(etab, dir.0, dir.1, maintenant)
        .await
        .expect("liste");
    assert_eq!(etat_du_prof(l), None);

    ent.hono_retirer_adulte_for_actor(etab, dir.0, dir.1, id)
        .await
        .expect("retrait");
    assert!(!ent
        .hono_lister_for_actor(etab, dir.0, dir.1, maintenant)
        .await
        .unwrap()
        .iter()
        .any(|a| a.personne_id == Some(id)));
}

/// Un élève avec son foyer et son adresse dans la commune donnée.
async fn enfant(
    ent: &PgEnt,
    etab: Uuid,
    nom: &str,
    naissance: Option<NaiveDate>,
    entree: NaiveDate,
    commune: Option<(&str, &str)>,
) -> Uuid {
    let (eleve, personne, foyer, adresse) = (
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
    );
    sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, date_naissance, date_entree) VALUES ($1,$2,$3,'Essai','actif',$4,$5)")
        .bind(eleve).bind(etab).bind(nom).bind(naissance).bind(entree).execute(ent.pool_verif()).await.unwrap();
    let Some((cog, libelle)) = commune else {
        return eleve;
    };
    sqlx::query(
        "INSERT INTO ent_personne (id, etablissement_id, nom, eleve_id) VALUES ($1,$2,$3,$4)",
    )
    .bind(personne)
    .bind(etab)
    .bind(nom)
    .bind(eleve)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_foyer (id, etablissement_id, libelle) VALUES ($1,$2,'Essai')")
        .bind(foyer)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_foyer_membre (id, etablissement_id, foyer_id, personne_id, du) VALUES ($1,$2,$3,$4,'2020-01-01')")
        .bind(Uuid::new_v4()).bind(etab).bind(foyer).bind(personne).execute(ent.pool_verif()).await.unwrap();
    sqlx::query("INSERT INTO ent_adresse (id, etablissement_id, voie, code_postal, commune_cog, commune_libelle) VALUES ($1,$2,'1 rue des Essais','00000',$3,$4)")
        .bind(adresse).bind(etab).bind(cog).bind(libelle).execute(ent.pool_verif()).await.unwrap();
    sqlx::query("INSERT INTO ent_foyer_adresse (id, etablissement_id, foyer_id, adresse_id, du, nature) VALUES ($1,$2,$3,$4,'2020-01-01','creation')")
        .bind(Uuid::new_v4()).bind(etab).bind(foyer).bind(adresse).execute(ent.pool_verif()).await.unwrap();
    eleve
}

#[tokio::test]
async fn liste_mairie_par_commune() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, "direction");
    let maintenant = Utc::now();
    let jour = domain_eleve::horloge::date_paris(maintenant);
    let ne = |ans: i64| Some(jour - Duration::days(ans * 366));
    let entree = jour - Duration::days(3);

    let a = enfant(
        &ent,
        etab,
        "Mairie-A",
        ne(8),
        entree,
        Some(("75056", "Paris")),
    )
    .await;
    let grand = enfant(
        &ent,
        etab,
        "Mairie-Majeur",
        ne(19),
        entree,
        Some(("75056", "Paris")),
    )
    .await;
    let cache = enfant(
        &ent,
        etab,
        "Mairie-Confidentiel",
        ne(8),
        entree,
        Some(("75056", "PARIS")),
    )
    .await;
    sqlx::query("INSERT INTO ent_eleve_confidentialite (id, etablissement_id, eleve_id, motif_scelle, du) VALUES ($1,$2,$3,'enc:v1:essai',$4)")
        .bind(Uuid::new_v4()).bind(etab).bind(cache).bind(entree).execute(ent.pool_verif()).await.unwrap();
    let autre_graphie = enfant(
        &ent,
        etab,
        "Mairie-Z",
        ne(8),
        entree,
        Some(("75056", "PARIS")),
    )
    .await;
    enfant(&ent, etab, "Mairie-SansAdresse", ne(8), entree, None).await;
    enfant(&ent, etab, "Mairie-SansNaissance", None, entree, None).await;

    assert!(
        ent.mairie_liste_for_actor(etab, cast.prof.user_id, "prof", "rentree", jour)
            .await
            .is_err(),
        "réservé"
    );
    let l = ent
        .mairie_liste_for_actor(etab, dir.0, dir.1, "rentree", jour)
        .await
        .expect("liste");
    let paris = l
        .communes
        .iter()
        .find(|c| c.commune_cog == "75056")
        .expect("Paris");
    assert!(paris
        .enfants
        .iter()
        .any(|e| e.eleve_id == a && e.adresse.contains("rue des Essais")));
    assert!(
        !paris.enfants.iter().any(|e| e.eleve_id == grand),
        "plus soumis à l'obligation"
    );
    assert!(l
        .sans_commune
        .iter()
        .any(|n| n.starts_with("Mairie-SansAdresse")));
    assert!(l
        .sans_naissance
        .iter()
        .any(|n| n.starts_with("Mairie-SansNaissance")));
    assert!(
        l.communes
            .iter()
            .flat_map(|c| &c.enfants)
            .all(|e| e.eleve_id != cache),
        "dossier confidentiel : jamais écrit, même pour la direction"
    );
    assert_eq!(l.a_traiter_a_part, 1);
    assert_eq!(
        l.communes
            .iter()
            .filter(|c| c.commune_cog == "75056")
            .count(),
        1,
        "une commune, une liste"
    );
    assert!(paris.enfants.iter().any(|e| e.eleve_id == autre_graphie));
    assert!(paris.envoye_le.is_none());

    let envoi = EnvoiMairieBody {
        nature: "rentree".into(),
        periode: jour,
        commune_cog: "75056".into(),
        envoye_le: jour,
    };
    assert!(ent
        .mairie_noter_envoi_for_actor(
            etab,
            dir.0,
            dir.1,
            &EnvoiMairieBody {
                commune_cog: "13055".into(),
                ..envoi.clone()
            },
            maintenant
        )
        .await
        .is_err());
    ent.mairie_noter_envoi_for_actor(etab, dir.0, dir.1, &envoi, maintenant)
        .await
        .expect("envoi");
    let l = ent
        .mairie_liste_for_actor(etab, dir.0, dir.1, "rentree", jour)
        .await
        .expect("liste");
    assert_eq!(
        l.communes
            .iter()
            .find(|c| c.commune_cog == "75056")
            .and_then(|c| c.envoye_le),
        Some(jour)
    );

    // Résidence déclarée ailleurs, sans adresse connue : signalée, jamais écrite dans la commune de l'ancien foyer.
    let foyer = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_foyer (id, etablissement_id, libelle) VALUES ($1,$2,'Nouveau')")
        .bind(foyer)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_eleve_residence (id, etablissement_id, eleve_id, foyer_id, mode, du, fondement) VALUES ($1,$2,$3,$4,'principale',$5,'declaration')")
        .bind(Uuid::new_v4()).bind(etab).bind(autre_graphie).bind(foyer).bind(entree).execute(ent.pool_verif()).await.unwrap();
    let commune_de = |l: &ListeMairieDto| {
        l.communes
            .iter()
            .find(|c| c.enfants.iter().any(|e| e.eleve_id == autre_graphie))
            .map(|c| c.commune_cog.clone())
    };
    let l = ent
        .mairie_liste_for_actor(etab, dir.0, dir.1, "rentree", jour)
        .await
        .expect("liste");
    assert_eq!(commune_de(&l), None);
    assert!(l.sans_commune.iter().any(|n| n.starts_with("Mairie-Z")));
    // Son adresse saisie : la commune déclarée l'emporte sur le foyer.
    let adresse = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_adresse (id, etablissement_id, voie, code_postal, commune_cog, commune_libelle) VALUES ($1,$2,'2 rue des Essais','00000','13055','Marseille')")
        .bind(adresse).bind(etab).execute(ent.pool_verif()).await.unwrap();
    sqlx::query("INSERT INTO ent_foyer_adresse (id, etablissement_id, foyer_id, adresse_id, du, nature) VALUES ($1,$2,$3,$4,'2020-01-01','creation')")
        .bind(Uuid::new_v4()).bind(etab).bind(foyer).bind(adresse).execute(ent.pool_verif()).await.unwrap();
    let l = ent
        .mairie_liste_for_actor(etab, dir.0, dir.1, "rentree", jour)
        .await
        .expect("liste");
    assert_eq!(commune_de(&l).as_deref(), Some("13055"));
    // Une adresse à garder secrète au domicile déclaré : l'enfant est compté à part.
    let proche = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_personne (id, etablissement_id, nom) VALUES ($1,$2,'Mairie-Proche')",
    )
    .bind(proche)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_foyer_membre (id, etablissement_id, foyer_id, personne_id, du) VALUES ($1,$2,$3,$4,$5)")
        .bind(Uuid::new_v4()).bind(etab).bind(foyer).bind(proche).bind(entree).execute(ent.pool_verif()).await.unwrap();
    sqlx::query("INSERT INTO ent_adresse_protegee (id, etablissement_id, personne_id, adresse, origine) VALUES ($1,$2,$3,'enc:v1:x','saisie')")
        .bind(Uuid::new_v4()).bind(etab).bind(proche).execute(ent.pool_verif()).await.unwrap();
    let l = ent
        .mairie_liste_for_actor(etab, dir.0, dir.1, "rentree", jour)
        .await
        .expect("liste");
    assert_eq!((commune_de(&l), l.a_traiter_a_part), (None, 2));

    // Départ dans le mois : il figure aux mutations.
    sqlx::query("UPDATE ent_eleve SET status = 'sorti', date_sortie = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab).bind(a).bind(jour).execute(ent.pool_verif()).await.unwrap();
    let m = ent
        .mairie_liste_for_actor(etab, dir.0, dir.1, "mutations", jour)
        .await
        .expect("mutations");
    assert!(m
        .communes
        .iter()
        .flat_map(|c| &c.enfants)
        .any(|e| e.eleve_id == a && e.mouvement.as_deref() == Some("depart")));
}

#[tokio::test]
async fn envoi_ddfip_reserve_et_trace() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let prof = ent
        .ddfip_envoi_for_actor(etab, cast.prof.user_id, "prof", Uuid::new_v4())
        .await;
    assert!(
        matches!(prof, Err(EntDbError::Forbidden)),
        "réservé à la comptabilité"
    );
    crate::tests_paie_rh1::donner(
        &ent,
        etab,
        cast.direction.user_id,
        &["comptabilite.valider"],
    )
    .await;
    assert!(
        ent.ddfip_envoi_for_actor(etab, cast.direction.user_id, "direction", Uuid::new_v4())
            .await
            .is_err(),
        "exercice inconnu"
    );

    let (dir, entite, exercice) = (cast.direction.user_id, Uuid::new_v4(), Uuid::new_v4());
    sqlx::query("INSERT INTO ent_cg_entite (id, etablissement_id, raison_sociale, cree_par_user_id) VALUES ($1,$2,'Essai',$3)")
        .bind(entite).bind(etab).bind(dir).execute(ent.pool_verif()).await.unwrap();
    sqlx::query("INSERT INTO ent_cg_exercice (id, etablissement_id, entite_id, du, au, cree_par_user_id) VALUES ($1,$2,$3,'2025-09-01','2026-08-31',$4)")
        .bind(exercice).bind(etab).bind(entite).bind(dir).execute(ent.pool_verif()).await.unwrap();
    let j = |m, d| NaiveDate::from_ymd_opt(2026, m, d).expect("date");
    let maintenant = j(10, 15).and_hms_opt(10, 0, 0).expect("heure").and_utc();
    let lire = || ent.ddfip_envoi_for_actor(etab, dir, "direction", exercice);
    let vu = lire().await.expect("lecture");
    assert_eq!(
        (vu.concerne, vu.echeance, vu.envoye_le),
        (true, j(11, 30), None)
    );
    let noter = |envoye_le: NaiveDate, reference: &str| {
        let b = NoterEnvoiDdfipBody {
            envoye_le,
            reference: Some(reference.to_string()),
        };
        let ent = &ent;
        async move {
            ent.ddfip_noter_envoi_for_actor(etab, dir, "direction", exercice, &b, maintenant)
                .await
        }
    };
    assert!(noter(j(8, 31), "").await.is_err(), "avant la clôture");
    assert!(noter(j(10, 16), "").await.is_err(), "à venir");
    noter(j(10, 14), "Recommandé 1").await.expect("envoi");
    noter(j(10, 15), " ").await.expect("correction");
    let vu = lire().await.expect("lecture");
    assert_eq!(
        (vu.envoye_le, vu.reference),
        (Some(j(10, 15)), None),
        "la dernière saisie fait foi"
    );
    assert!(
        sqlx::query("DELETE FROM ent_cg_envoi_ddfip WHERE exercice_id = $1")
            .bind(exercice)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "ajout seul"
    );
    sqlx::query("UPDATE ent_cg_entite SET regime = 'prive_hors_contrat' WHERE id = $1")
        .bind(entite)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(!lire().await.expect("lecture").concerne);
}

#[tokio::test]
async fn registre_accessibilite_de_bout_en_bout() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, "direction");
    let maintenant = Utc::now();

    assert!(ent
        .acc_registres_for_actor(etab, cast.parent_lea.user_id, "parent", maintenant)
        .await
        .is_err());
    let id = ent
        .acc_creer_for_actor(
            etab,
            dir.0,
            dir.1,
            &NouveauRegistreBody {
                site: "Site essai".into(),
                categorie: 5,
            },
        )
        .await
        .expect("registre");
    let saisie = |code: &str| RubriqueAccessibiliteBody {
        code: code.into(),
        statut: "fourni".into(),
        texte: "Classeur à l'accueil".into(),
        date_piece: None,
    };
    assert!(
        ent.acc_saisir_for_actor(etab, dir.0, dir.1, id, &saisie("formation"))
            .await
            .is_err(),
        "pas d'attestation de formation en 5e catégorie"
    );
    ent.acc_saisir_for_actor(etab, dir.0, dir.1, id, &saisie("maintenance"))
        .await
        .expect("saisie");
    let l = ent
        .acc_registres_for_actor(etab, dir.0, dir.1, maintenant)
        .await
        .expect("lecture");
    assert_eq!(l[0].rubriques.len(), 10);
    assert_eq!(l[0].rubriques[0].code, "prestations");
    assert!(l[0]
        .rubriques
        .iter()
        .any(|r| r.code == "maintenance" && r.statut == "fourni"));
    let pdf = ent
        .acc_pdf_for_actor(etab, dir.0, dir.1, id, maintenant)
        .await
        .expect("pdf");
    assert!(pdf.starts_with(b"%PDF"));
    ent.acc_retirer_for_actor(etab, dir.0, dir.1, id)
        .await
        .expect("retrait");
    assert!(ent
        .acc_registres_for_actor(etab, dir.0, dir.1, maintenant)
        .await
        .expect("vide")
        .is_empty());
}

#[tokio::test]
async fn professions_et_constat_de_bout_en_bout() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    let dir = (cast.direction.user_id, "direction");
    let prof = (cast.prof.user_id, "prof");
    let maintenant = Utc::now();
    let jour = domain_eleve::horloge::date_paris(maintenant);

    assert!(ent
        .pcs_liste_for_actor(etab, prof.0, prof.1, "")
        .await
        .is_err());
    let l = ent
        .pcs_liste_for_actor(etab, dir.0, dir.1, "")
        .await
        .expect("responsables");
    assert_eq!(l.renseignes, 0);
    let saisie = |personne_id: Uuid, code: Option<i16>| SaisiePcsBody {
        personne_id,
        code,
        profession: Some("Essai".into()),
    };
    assert!(
        ent.pcs_saisir_for_actor(etab, dir.0, dir.1, &saisie(Uuid::new_v4(), Some(47)))
            .await
            .is_err(),
        "pas un responsable"
    );
    if let Some(r) = l.responsables.first() {
        assert!(ent
            .pcs_saisir_for_actor(etab, dir.0, dir.1, &saisie(r.personne_id, Some(99)))
            .await
            .is_err());
        ent.pcs_saisir_for_actor(etab, dir.0, dir.1, &saisie(r.personne_id, Some(47)))
            .await
            .expect("saisie");
        assert_eq!(
            ent.pcs_liste_for_actor(etab, dir.0, dir.1, "")
                .await
                .expect("après")
                .renseignes,
            1
        );
        assert!(
            ent.pcs_saisir_for_actor(etab, dir.0, dir.1, &saisie(r.personne_id, None))
                .await
                .is_err(),
            "une profession sans catégorie ne s'efface pas en silence"
        );
        let vide = SaisiePcsBody {
            profession: None,
            ..saisie(r.personne_id, None)
        };
        ent.pcs_saisir_for_actor(etab, dir.0, dir.1, &vide)
            .await
            .expect("effacement");
    }
    let csv = ent
        .pcs_csv_for_actor(etab, dir.0, dir.1)
        .await
        .expect("export");
    assert!(String::from_utf8_lossy(&csv).contains("Code PCS"));

    assert!(ent
        .constat_figer_for_actor(etab, prof.0, prof.1, jour, maintenant)
        .await
        .is_err());
    assert!(ent
        .constat_figer_for_actor(etab, dir.0, dir.1, jour + Duration::days(1), maintenant)
        .await
        .is_err());
    let id = ent
        .constat_figer_for_actor(etab, dir.0, dir.1, jour, maintenant)
        .await
        .expect("figé");
    let c = ent
        .constat_for_actor(etab, dir.0, dir.1, id)
        .await
        .expect("lecture");
    let detail = c.communes.iter().map(|x| x.eleves.len()).sum::<usize>()
        + c.alternance.len()
        + c.sans_commune.len()
        + usize::try_from(c.a_traiter_a_part).expect("nombre");
    assert_eq!(
        usize::try_from(c.resume.effectif).expect("effectif"),
        detail
    );

    // Une adresse protégée après coup retire l'élève des listes nominatives du constat déjà figé.
    let personne: Uuid = sqlx::query_scalar(
        "INSERT INTO ent_personne (id, etablissement_id, nom, eleve_id, source)
         SELECT gen_random_uuid(), l.etablissement_id, 'Fictif', l.eleve_id, 'saisie' FROM ent_eff_ligne l
          WHERE l.constat_id = $1 AND l.situation <> 'a_part'
            AND NOT EXISTS (SELECT 1 FROM ent_personne p WHERE p.eleve_id = l.eleve_id)
          ORDER BY l.eleve_id LIMIT 1 RETURNING id",
    )
    .bind(id)
    .fetch_one(ent.pool_verif())
    .await
    .expect("élève nommé");
    sqlx::query("INSERT INTO ent_adresse_protegee (id, etablissement_id, personne_id, adresse, origine) VALUES (gen_random_uuid(), $1, $2, 'enc:v1:x', 'saisie')")
        .bind(etab)
        .bind(personne)
        .execute(ent.pool_verif())
        .await
        .expect("adresse protégée");
    let apres = ent
        .constat_for_actor(etab, dir.0, dir.1, id)
        .await
        .expect("relecture");
    assert_eq!(apres.a_traiter_a_part, c.a_traiter_a_part + 1);
}

#[tokio::test]
async fn paquet_de_reversibilite_reserve_et_lisible() {
    let Some(ent) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let cast = crate::tests_rls_stricte::seed_supplementaire(&ent).await;
    let etab = cast.etablissement_id;
    for (u, role) in [
        (cast.prof.user_id, "prof"),
        (cast.parent_lea.user_id, "parent"),
    ] {
        assert!(ent
            .reversibilite_zip_for_actor(etab, u, role, "eleves", Uuid::new_v4(), Utc::now())
            .await
            .is_err());
    }
    // ★ : sans session ouverte par passkey, rien ne sort.
    let dir = cast.direction.user_id;
    let sans = ent
        .reversibilite_zip_for_actor(etab, dir, "direction", "eleves", Uuid::new_v4(), Utc::now())
        .await;
    assert!(matches!(
        sans,
        Err(crate::EntDbError::Refus(
            crate::service::RefusMetier::Interdit,
            _
        ))
    ));
    let session = session_passkey(&ent, etab, dir).await;
    // Chaque partie doit sortir : une table ou une colonne renommée se voit ici.
    for (partie, _) in ent_types::echanges_ecrans::PARTIES_REVERSIBILITE {
        let zip = ent
            .reversibilite_zip_for_actor(
                etab,
                cast.direction.user_id,
                "direction",
                partie,
                session,
                Utc::now(),
            )
            .await
            .unwrap_or_else(|e| panic!("{partie} : {e:?}"));
        // Chiffrée (méthode AES), jamais lisible sans le mot de passe.
        assert_eq!(
            u16::from_le_bytes([zip.octets[8], zip.octets[9]]),
            99,
            "{partie}"
        );
        assert!(zip.mot_de_passe.len() >= 30);
        let texte = String::from_utf8_lossy(&zip.octets);
        assert!(
            texte.contains("manifeste.json") && !texte.contains("colonnes_retirees"),
            "{partie}"
        );
    }
    // Trace par personne : l'élève la voit dans son dossier, sa famille aussi ; un professeur non.
    let traces = ent
        .exports_traces_eleve_a(etab, dir, "direction", cast.eleve_lea_id)
        .await
        .expect("traces");
    assert!(traces
        .iter()
        .any(|t| t.type_export == "reversibilite" && t.par.is_some()));
    let famille = ent
        .exports_mes_transmissions_a(etab, cast.parent_lea.user_id, "parent")
        .await
        .expect("famille");
    assert!(famille
        .iter()
        .any(|t| t.type_export == "reversibilite" && t.par.is_none()));
    assert!(ent
        .exports_traces_eleve_a(etab, cast.prof.user_id, "prof", cast.eleve_lea_id)
        .await
        .is_err());
}

async fn session_passkey(ent: &crate::PgEnt, etab: Uuid, user: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_session (id, user_id, etablissement_id, token_hash, expires_at, assurance) \
         VALUES ($1, $2, $3, $4, now() + interval '1 hour', 'passkey')",
    )
    .bind(id)
    .bind(user)
    .bind(etab)
    .bind(id.to_string())
    .execute(ent.pool())
    .await
    .expect("session");
    id
}
