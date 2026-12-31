//! I12 : la requête des prévisions s'exécute, l'instantané se prend, un parent est refusé.

use super::*;
use crate::tests_evaluations::labo;
use ent_auth::Role;
use ent_types::inscriptions_effectifs::EffectifsDemande;

#[tokio::test]
async fn previsions_et_instantane_reserves_au_personnel() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let demande = EffectifsDemande {
        annee_cible: "2027-2028".into(),
        taux_reinscription: Some(90),
        taux_desistement: None,
    };
    let dir = cast.direction.user_id;
    let d = ent
        .prendre_instantane_effectifs_for_actor(etab, dir, Role::Direction.as_str(), &demande)
        .await
        .unwrap();
    assert!(d
        .lignes
        .iter()
        .all(|l| l.prevision <= l.attendus + l.admis_a_confirmer + l.admis_confirmes));
    assert!(matches!(
        ent.effectifs_previsionnels_for_actor(
            etab,
            cast.parent_lea.user_id,
            Role::Parent.as_str(),
            &demande
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
}

/// I8 : l'échéance passée, la campagne tacite confirme, l'explicite classe « sans réponse ».
#[tokio::test]
async fn echeance_de_reinscription_passee() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let mut ids = Vec::new();
    for (mode, annee) in [("tacite", "2061-2062"), ("explicite", "2063-2064")] {
        let (camp, id) = (uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
        sqlx::query(
            "INSERT INTO ent_inscription_campagne (id, etablissement_id, nature, libelle, annee_cible, statut,
                                                   mode_reinscription, date_limite_famille)
             VALUES ($1,$2,'reinscription','Échéance',$3,'fermee',$4, ent_aujourdhui_etab($2) - 3)",
        )
        .bind(camp)
        .bind(etab)
        .bind(annee)
        .bind(mode)
        .execute(ent.pool_verif())
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO ent_inscription_dossier
                (id, etablissement_id, campagne_id, nature, etat, eleve_nom, eleve_prenom, eleve_id)
             VALUES ($1,$2,$3,'reinscription','a_confirmer','Test','Echeance',$4)",
        )
        .bind(id)
        .bind(etab)
        .bind(camp)
        .bind(cast.eleve_lea_id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
        ids.push(id);
    }
    assert!(ent.clore_reinscriptions_echues_tache().await.unwrap() >= 2);
    for (id, attendu) in ids.into_iter().zip(["confirmee", "sans_reponse"]) {
        let etat: String =
            sqlx::query_scalar("SELECT etat FROM ent_inscription_dossier WHERE id = $1")
                .bind(id)
                .fetch_one(ent.pool_verif())
                .await
                .unwrap();
        assert_eq!(etat, attendu);
    }
}

/// I9 : pas de certificat de radiation tant qu'aucun départ n'est enregistré.
#[tokio::test]
async fn radiation_refusee_sans_depart() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let mut tx = ent.pool().begin().await.unwrap();
    let r = ent
        .donnees_attestation(
            &mut tx,
            cast.etablissement_id,
            cast.eleve_lea_id,
            domain_eleve::today_utc(),
            &crate::documents::CERTIFICAT_RADIATION,
        )
        .await;
    assert!(matches!(r, Err(EntDbError::Refus(..))));
}

/// INS-66 : un recours se saisit et reçoit une seule réponse, par qui décide.
#[tokio::test]
async fn recours_enregistre_puis_repondu_une_seule_fois() {
    use ent_types::inscriptions_recours::{RecoursBody, ReponseRecoursBody};
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (camp, doss) = (uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
    sqlx::query(
        "INSERT INTO ent_inscription_campagne (id, etablissement_id, nature, libelle, annee_cible)
         VALUES ($1,$2,'admission','Recours','2065-2066')",
    )
    .bind(camp)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_inscription_dossier (id, etablissement_id, campagne_id, nature, etat, eleve_nom, eleve_prenom)
         VALUES ($1,$2,$3,'admission','refuse','Test','Recours')",
    )
    .bind(doss)
    .bind(etab)
    .bind(camp)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let dir = cast.direction.user_id;
    let role = Role::Direction.as_str();
    let l = ent
        .enregistrer_recours_for_actor(
            etab,
            dir,
            role,
            doss,
            &RecoursBody {
                recu_le: domain_eleve::today_utc(),
                auteur: "Mme Test".into(),
                objet: "Réexamen du refus".into(),
                reponse_avant: None,
            },
        )
        .await
        .unwrap();
    let r = ReponseRecoursBody {
        reponse: "Refus maintenu, classe complète.".into(),
    };
    ent.repondre_recours_for_actor(etab, dir, role, l[0].id, &r)
        .await
        .unwrap();
    assert!(ent
        .repondre_recours_for_actor(etab, dir, role, l[0].id, &r)
        .await
        .is_err());
}

/// INS-64 et INS-67 : une fratrie ne se sépare pas sans le dire ; la justification rassemble tout.
#[tokio::test]
async fn fratrie_separee_confirmee_puis_justifiee() {
    use crate::tests_inscriptions_i5::corps;
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (camp, demarche) = (uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
    sqlx::query(
        "INSERT INTO ent_inscription_campagne (id, etablissement_id, nature, libelle, annee_cible)
         VALUES ($1,$2,'admission','Fratrie','2067-2068')",
    )
    .bind(camp)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_inscription_demarche (id, etablissement_id, canal) VALUES ($1,$2,'guichet')",
    )
    .bind(demarche)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let mut ids = Vec::new();
    for prenom in ["Jules", "Jade"] {
        let id = uuid::Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_inscription_dossier
                (id, etablissement_id, campagne_id, nature, etat, eleve_nom, eleve_prenom, demarche_id)
             VALUES ($1,$2,$3,'admission','en_instruction','Test',$4,$5)",
        )
        .bind(id)
        .bind(etab)
        .bind(camp)
        .bind(prenom)
        .bind(demarche)
        .execute(ent.pool_verif())
        .await
        .unwrap();
        ids.push(id);
    }
    let dir = cast.direction.user_id;
    let role = Role::Direction.as_str();
    let maintenant = chrono::Utc::now();
    ent.decider_complete_for_actor(etab, dir, role, ids[0], &corps("refuse", None, "complet"), false, maintenant)
        .await
        .unwrap();
    let autre = corps("liste_attente", None, "attente");
    // Admettre le second alors que le premier est refusé se confirme.
    let ecart = ent
        .decider_complete_for_actor(etab, dir, role, ids[1], &corps("admis", None, "place"), false, maintenant)
        .await;
    assert!(
        matches!(&ecart, Err(EntDbError::ConflitDossierDetail(m)) if m.contains("Jules")),
        "{ecart:?}"
    );
    // Liste d'attente comme refus : aucun des deux n'est pris, pas d'écart à confirmer.
    ent.decider_complete_for_actor(etab, dir, role, ids[1], &autre, false, maintenant)
        .await
        .unwrap();
    let j = ent
        .justification_dossier_for_actor(etab, dir, role, ids[0])
        .await
        .unwrap();
    assert!(j.sections.iter().any(|s| s.titre == "Décisions" && !s.lignes.is_empty()));
}

async fn remplie(ent: &PgEnt, dossier: uuid::Uuid) -> bool {
    sqlx::query_scalar(
        "SELECT remplie FROM ent_inscription_condition WHERE dossier_id = $1 AND code = 'frais_payes'",
    )
    .bind(dossier)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap()
}

/// I7 : les frais facturés depuis le dossier remplissent la condition quand la pièce est soldée, et pas avant.
#[tokio::test]
async fn frais_regles_remplissent_la_condition() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, role) = (cast.direction.user_id, Role::Direction.as_str());
    let (camp, id) = (uuid::Uuid::new_v4(), uuid::Uuid::new_v4());
    sqlx::query(
        "INSERT INTO ent_inscription_campagne (id, etablissement_id, nature, libelle, annee_cible, statut)
         VALUES ($1,$2,'admission','Frais','2065-2066','ouverte')",
    )
    .bind(camp)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_inscription_dossier (id, etablissement_id, campagne_id, nature, etat, eleve_id, eleve_nom, eleve_prenom)
         VALUES ($1,$2,$3,'admission','admis',$4,'Test','Léa')",
    )
    .bind(id)
    .bind(etab)
    .bind(camp)
    .bind(cast.eleve_lea_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_inscription_condition (id, etablissement_id, dossier_id, code, libelle)
         VALUES ($1,$2,$3,'frais_payes','Frais d''inscription payés')",
    )
    .bind(uuid::Uuid::new_v4())
    .bind(etab)
    .bind(id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    crate::tests_finances_f3::etablissement_anterieur(&ent, etab).await;
    let article = ent
        .enregistrer_article_for_actor(
            etab,
            cast.direction.user_id,
            role,
            None,
            &ent_types::finances::ArticleBody {
                code: "FRAISINS".into(),
                libelle: "Frais d'inscription".into(),
                categorie: "frais".into(),
                compte_produit: Some("706200".into()),
                actif: None,
            },
        )
        .await
        .unwrap()
        .id;
    let corps = ent_types::inscriptions_frais::FraisInscriptionBody {
        nature: "frais".into(),
        article_id: article,
        montant_centimes: 15_000,
    };
    let r = ent
        .facturer_frais_inscription_for_actor(etab, dir, role, id, &corps)
        .await
        .unwrap();
    assert_eq!((r[0].montant_centimes, r[0].regle), (15_000, false));
    // Rejouer ne facture pas deux fois.
    let encore = ent
        .facturer_frais_inscription_for_actor(etab, dir, role, id, &corps)
        .await
        .unwrap();
    assert_eq!(encore[0].montant_centimes, 15_000);
    ent.reevaluer_conditions_for_actor(etab, dir, role, id).await.unwrap();
    assert!(!remplie(&ent, id).await, "rien n'est réglé");
    let facture: uuid::Uuid = sqlx::query_scalar(
        "SELECT DISTINCT facture_id FROM ent_fac_ligne WHERE source_cle LIKE $1",
    )
    .bind(format!("conso:inscription:{id}:frais:%"))
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("UPDATE ent_fac_facture SET statut = 'soldee', soldee_at = now() WHERE id = $1")
        .bind(facture)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab).await.unwrap();
    crate::inscriptions_frais::facture_soldee_tx(&mut tx, etab, facture)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert!(remplie(&ent, id).await);
}

/// I11 : l'aperçu n'écrit rien, l'import crée des dossiers « affectés » (jamais d'élève), un second passage n'ajoute rien.
#[tokio::test]
async fn import_des_eleves_affectes() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, role) = (cast.direction.user_id, Role::Direction.as_str());
    let camp = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_inscription_campagne (id, etablissement_id, nature, libelle, annee_cible, statut)
         VALUES ($1,$2,'affectes','Affectés','2067-2068','ouverte')",
    )
    .bind(camp)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let mut corps = ent_types::inscriptions_import::ImportAffectesBody {
        contenu: "nom;prenom;date_naissance;resp1_nom;resp1_email\nTableur;Zoé;01/03/2014;Tableur;parent.tableur@exemple.fr\n"
            .into(),
        appliquer: false,
        prevenir: false,
    };
    let apercu = ent
        .importer_affectes_for_actor(etab, dir, role, camp, &corps)
        .await
        .unwrap();
    assert_eq!((apercu.crees, apercu.lignes[0].sort.as_str()), (0, "a_creer"));
    corps.appliquer = true;
    let fait = ent
        .importer_affectes_for_actor(etab, dir, role, camp, &corps)
        .await
        .unwrap();
    assert_eq!((fait.crees, fait.lignes[0].sort.as_str()), (1, "cree"));
    let encore = ent
        .importer_affectes_for_actor(etab, dir, role, camp, &corps)
        .await
        .unwrap();
    assert_eq!((encore.crees, encore.lignes[0].sort.as_str()), (0, "deja_present"));
    corps.contenu = "nom;prenom;date_naissance;resp1_nom;resp1_email\n\
        Fratrie;Ana;02/04/2014;Fratrie;parent.fratrie@exemple.fr\n\
        Fratrie;Léo;05/06/2015;Fratrie;parent.fratrie@exemple.fr\n"
        .into();
    corps.prevenir = true;
    let prevenues = ent
        .importer_affectes_for_actor(etab, dir, role, camp, &corps)
        .await
        .unwrap();
    assert_eq!((prevenues.crees, prevenues.prevenus), (2, 1), "une famille, un message");
    let (dossiers, messages): (i64, i64) = sqlx::query_as(
        "SELECT (SELECT count(*) FROM ent_inscription_dossier
                  WHERE etablissement_id = $1 AND deposant_email = $2 AND etat = 'a_completer'),
                (SELECT count(*) FROM ent_inscription_envoi WHERE etablissement_id = $1 AND destinataire = $2)",
    )
    .bind(etab)
    .bind("parent.fratrie@exemple.fr")
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((dossiers, messages), (2, 1));
    let eleves: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_eleve WHERE etablissement_id = $1 AND nom = 'Tableur'")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(eleves, 0, "des dossiers, jamais des élèves");
    assert!(matches!(
        ent.importer_affectes_for_actor(etab, cast.parent_lea.user_id, Role::Parent.as_str(), camp, &corps)
            .await,
        Err(EntDbError::Forbidden)
    ));
}

/// I10 : un contact se saisit, passe à « dossier » quand un dossier porte sa famille, s'efface ; jamais pour un parent.
#[tokio::test]
async fn contacts_et_entonnoir() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, role) = (cast.direction.user_id, Role::Direction.as_str());
    let corps = ent_types::inscriptions_contacts::ContactInscriptionBody {
        nom: "Prospect".into(),
        email: Some("Contact.I10@exemple.fr".into()),
        origine: "porte_ouverte".into(),
        ..Default::default()
    };
    assert!(ent
        .enregistrer_contact_inscription_for_actor(etab, dir, role, None, &Default::default())
        .await
        .is_err());
    let l = ent
        .enregistrer_contact_inscription_for_actor(etab, dir, role, None, &corps)
        .await
        .unwrap();
    let c = l.iter().find(|c| c.nom == "Prospect").unwrap();
    assert_eq!((c.etape.as_str(), c.email.as_deref()), ("nouveau", Some("contact.i10@exemple.fr")));
    assert!(matches!(
        ent.contacts_inscription_for_actor(etab, cast.parent_lea.user_id, Role::Parent.as_str())
            .await,
        Err(EntDbError::Forbidden)
    ));
    let reste = ent
        .supprimer_contact_inscription_for_actor(etab, dir, role, c.id)
        .await
        .unwrap();
    assert!(reste.iter().all(|x| x.nom != "Prospect"));
    ent.clore_reinscriptions_echues_tache().await.unwrap();
}

/// Page publique : seules les campagnes montrées apparaissent ; une demande par adresse et par jour ; le piège ignoré.
#[tokio::test]
async fn page_publique_et_demande_d_information() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, role) = (cast.direction.user_id, Role::Direction.as_str());
    let camp = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_inscription_campagne (id, etablissement_id, nature, libelle, annee_cible, statut)
         VALUES ($1,$2,'admission','Vitrine','2068-2069','ouverte')",
    )
    .bind(camp)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let montree = |l: Vec<ent_types::inscriptions_contacts::CampagnePubliqueDto>| l.iter().any(|c| c.libelle == "Vitrine");
    assert!(!montree(ent.inscriptions_publiques(etab).await.unwrap()));
    assert!(matches!(
        ent.publier_campagne_sur_le_site_for_actor(etab, cast.parent_lea.user_id, Role::Parent.as_str(), camp, true)
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.publier_campagne_sur_le_site_for_actor(etab, dir, role, camp, true)
        .await
        .unwrap();
    assert!(montree(ent.inscriptions_publiques(etab).await.unwrap()));
    let mut b = ent_types::inscriptions_contacts::DemandeInformationBody {
        nom: "Site".into(),
        email: "Site.Public@exemple.fr".into(),
        ..Default::default()
    };
    ent.demander_information_publique(etab, &b).await.unwrap();
    ent.demander_information_publique(etab, &b).await.unwrap();
    b.email = "robot@exemple.fr".into();
    b.site_web = "http://spam".into();
    ent.demander_information_publique(etab, &b).await.unwrap();
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_inscription_contact WHERE etablissement_id = $1 AND email IN ('site.public@exemple.fr','robot@exemple.fr')",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 1);
}

/// INS-54 : le tiers répond une fois par son lien ; la famille n'a jamais l'avis.
#[tokio::test]
async fn avis_externe_par_lien_unique() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, role) = (cast.direction.user_id, Role::Direction.as_str());
    let camp = uuid::Uuid::new_v4();
    let dossier = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_inscription_campagne (id, etablissement_id, nature, libelle, annee_cible, statut)
         VALUES ($1,$2,'admission','Avis','2069-2070','ouverte')",
    )
    .bind(camp)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_inscription_dossier
            (id, etablissement_id, campagne_id, nature, etat, statut, eleve_nom, eleve_prenom, niveau_demande, deposant_email)
         VALUES ($1,$2,$3,'admission','en_instruction','en_instruction','Violon','Ana','6EME','famille.avis@exemple.fr')",
    )
    .bind(dossier)
    .bind(etab)
    .bind(camp)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let b = ent_types::inscriptions_avis_externe::DemandeAvisExterneBody {
        organisme: "Conservatoire".into(),
        email: "prof@conservatoire.example".into(),
        question: "Niveau instrumental ?".into(),
    };
    assert!(matches!(
        ent.demander_avis_externe_for_actor(etab, cast.parent_lea.user_id, Role::Parent.as_str(), dossier, &b)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let l = ent
        .demander_avis_externe_for_actor(etab, dir, role, dossier, &b)
        .await
        .unwrap();
    let id = l[0].id;
    let messages: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_inscription_envoi WHERE etablissement_id = $1 AND dossier_id = $2",
    )
    .bind(etab)
    .bind(dossier)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(messages, 2, "le tiers et la famille");
    let jeton = crate::inscriptions_avis_externe::jeton_avis_externe(id).unwrap();
    assert!(ent.consulter_avis_externe(etab, id, "faux").await.is_err());
    let vu = ent.consulter_avis_externe(etab, id, &jeton).await.unwrap();
    assert_eq!((vu.eleve_prenom.as_str(), vu.niveau_vise.as_deref()), ("Ana", Some("6EME")));
    let r = ent_types::inscriptions_avis_externe::ReponseAvisExterneBody {
        id,
        jeton: jeton.clone(),
        sens: "favorable".into(),
        texte: "Très bon niveau.".into(),
    };
    ent.repondre_avis_externe(etab, &r).await.unwrap();
    assert!(ent.repondre_avis_externe(etab, &r).await.is_err(), "lien à usage unique");
    assert!(ent.consulter_avis_externe(etab, id, &jeton).await.is_err());
    let apres = ent
        .avis_externes_for_actor(etab, dir, role, dossier)
        .await
        .unwrap();
    assert_eq!(apres[0].sens.as_deref(), Some("favorable"));
}

/// INS-53 : session, candidats, une seule convocation, présence ; refusé aux familles.
#[tokio::test]
async fn session_de_tests_d_admission() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, role) = (cast.direction.user_id, Role::Direction.as_str());
    let camp = uuid::Uuid::new_v4();
    let dossier = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_inscription_campagne (id, etablissement_id, nature, libelle, annee_cible, statut)
         VALUES ($1,$2,'admission','Tests','2070-2071','ouverte')",
    )
    .bind(camp)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_inscription_dossier
            (id, etablissement_id, campagne_id, nature, etat, statut, eleve_nom, eleve_prenom, deposant_email)
         VALUES ($1,$2,$3,'admission','en_instruction','en_instruction','Test','Lou','famille.test@exemple.fr')",
    )
    .bind(dossier)
    .bind(etab)
    .bind(camp)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let b = ent_types::inscriptions_tests::SessionTestBody {
        libelle: "Maths".into(),
        debut: chrono::Utc::now() + chrono::Duration::days(10),
        lieu: "Salle 12".into(),
        surveillants: None,
        consignes: None,
        dossiers: vec![dossier],
    };
    assert!(matches!(
        ent.creer_session_test_for_actor(etab, cast.parent_lea.user_id, Role::Parent.as_str(), camp, &b)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let l = ent.creer_session_test_for_actor(etab, dir, role, camp, &b).await.unwrap();
    let session = l[0].id;
    assert_eq!(l[0].candidats.len(), 1);
    assert_eq!(ent.convoquer_session_test_for_actor(etab, dir, role, session).await.unwrap(), 1);
    assert_eq!(ent.convoquer_session_test_for_actor(etab, dir, role, session).await.unwrap(), 0);
    ent.noter_presence_test_for_actor(etab, dir, role, session, dossier, Some("present"))
        .await
        .unwrap();
    let apres = ent.sessions_tests_for_actor(etab, dir, role, camp).await.unwrap();
    assert_eq!(apres[0].candidats[0].presence.as_deref(), Some("present"));
    assert!(apres[0].candidats[0].convoque_le.is_some());
}

/// INS-09 : la décision de passage pose le niveau de la réinscription ; les autres décisions n'y touchent pas.
#[tokio::test]
async fn niveau_de_reinscription_apres_le_conseil() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let eleve = cast.eleve_lea_id;
    let niveau = |code: &'static str, ordre: i16| {
        let pool = ent.pool_verif().clone();
        async move {
            sqlx::query(
                "INSERT INTO ent_niveau (id, etablissement_id, code, libelle, ordre) VALUES ($1,$2,$3,$3,$4)
                 ON CONFLICT (etablissement_id, code) DO UPDATE SET ordre = $4",
            )
            .bind(uuid::Uuid::new_v4())
            .bind(etab)
            .bind(code)
            .bind(ordre)
            .execute(&pool)
            .await
            .unwrap();
        }
    };
    niveau("T-N1", 900).await;
    niveau("T-N2", 901).await;
    let n = sqlx::query(
        "UPDATE ent_eleve_inscription SET niveau_id = (SELECT id FROM ent_niveau WHERE etablissement_id = $1 AND code = 'T-N1')
          WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .execute(ent.pool_verif())
    .await
    .unwrap()
    .rows_affected();
    assert!(n > 0, "le labo inscrit Léa");
    let camp = uuid::Uuid::new_v4();
    let dossier = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_inscription_campagne (id, etablissement_id, nature, libelle, annee_cible, statut)
         VALUES ($1,$2,'reinscription','Passage','2071-2072','brouillon')",
    )
    .bind(camp)
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_inscription_dossier
            (id, etablissement_id, campagne_id, nature, statut, eleve_id, eleve_nom, eleve_prenom)
         VALUES ($1,$2,$3,'reinscription','brouillon',$4,'Passage','Lea')",
    )
    .bind(dossier)
    .bind(etab)
    .bind(camp)
    .bind(eleve)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let lire = || {
        let pool = ent.pool_verif().clone();
        async move {
            sqlx::query_scalar::<_, Option<String>>("SELECT niveau_demande FROM ent_inscription_dossier WHERE id = $1")
                .bind(dossier)
                .fetch_one(&pool)
                .await
                .unwrap()
        }
    };
    for (decision, attendu) in [("aucune", None), ("passage", Some("T-N2")), ("redoublement", Some("T-N1"))] {
        let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool_verif(), etab).await.unwrap();
        crate::inscriptions_reactions::niveau_apres_conseil_tx(&mut tx, etab, eleve, decision)
            .await
            .unwrap();
        tx.commit().await.unwrap();
        assert_eq!(lire().await.as_deref(), attendu, "{decision}");
    }
}

/// INS-74 : seuls les documents de scolarité partent ; le départ doit être confirmé ; la fiche se coche ; le lien est
/// faux pour un mauvais jeton et expire.
#[tokio::test]
async fn transmission_du_dossier_scolaire() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let eleve = cast.eleve_lea_id;
    let (dir, role) = (cast.direction.user_id, Role::Direction.as_str());
    let depart = uuid::Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_depart (id, etablissement_id, eleve_id, statut, source, date_depart)
         VALUES ($1,$2,$3,'confirme','secretariat', ent_aujourdhui_etab($2))",
    )
    .bind(depart)
    .bind(etab)
    .bind(eleve)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let entite = uuid::Uuid::new_v4();
    sqlx::query("INSERT INTO ent_doc_entite (id, etablissement_id, type, raison_sociale) VALUES ($1, $2, 'ensemble', 'Entité d''essai')")
        .bind(entite)
        .bind(etab)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let doc = |nature: &'static str, domaine: &'static str, sensibilite: &'static str, numero: i32| {
        let pool = ent.pool_verif().clone();
        let ent = &ent;
        async move {
            let id = uuid::Uuid::new_v4();
            let cle = format!("{etab}/essai/{id}");
            let objet = ent.stocker_objet(etab, &cle, Some("application/pdf"), b"%PDF-1.4 essai").await.unwrap();
            sqlx::query(
                "INSERT INTO ent_doc_document (id, etablissement_id, nature_code, entite_id, sujet_type, sujet_id, eleve_id,
                        origine, sensibilite, domaine, titre, titre_neutre, etat, verification_publique, categorie_conservation,
                        serie_code, numero_annee, numero, version_courante)
                 VALUES ($1,$2,$3,$8,'eleve',$4,$4,'depose',$5,$6,$3,'Document au dossier','depose','aucune','dossier_scolaire',
                        'PED', 2099, $7, 1)",
            )
            .bind(id)
            .bind(etab)
            .bind(nature)
            .bind(eleve)
            .bind(sensibilite)
            .bind(domaine)
            .bind(numero)
            .bind(entite)
            .execute(&pool)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO ent_doc_version (id, etablissement_id, document_id, numero_version, cle_objet, empreinte_sha256,
                        nb_pages, emise_par)
                 VALUES ($1,$2,$3,1,$5,$6,1,$4)",
            )
            .bind(uuid::Uuid::new_v4())
            .bind(etab)
            .bind(id)
            .bind(eleve)
            .bind(&objet.key)
            .bind(&objet.sha256)
            .execute(&pool)
            .await
            .unwrap();
            id
        }
    };
    let bulletin = doc("evaluations.bulletin", "scolarite", "C1", 9001).await;
    let sante = doc("sante.certificat", "sante", "C3", 9002).await;
    let possibles = ent.documents_transmissibles_for_actor(etab, dir, role, depart).await.unwrap();
    assert!(possibles.iter().any(|d| d.id == bulletin));
    assert!(!possibles.iter().any(|d| d.id == sante), "jamais la santé");
    let mut b = ent_types::departs_transmission::TransmissionBody {
        destinataire: "Collège voisin".into(),
        email: Some("accueil@voisin.example".into()),
        mode: "lien".into(),
        documents: vec![sante],
    };
    assert!(ent.transmettre_dossier_for_actor(etab, dir, role, depart, &b).await.is_err());
    b.documents = vec![bulletin];
    assert!(matches!(
        ent.transmettre_dossier_for_actor(etab, cast.parent_lea.user_id, Role::Parent.as_str(), depart, &b)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let l = ent.transmettre_dossier_for_actor(etab, dir, role, depart, &b).await.unwrap();
    let id = l[0].id;
    let coche: String = sqlx::query_scalar(
        "SELECT statut FROM ent_depart_ligne WHERE depart_id = $1 AND code = 'dossier_transmis'",
    )
    .bind(depart)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(coche, "fait");
    let jeton = crate::departs_transmission::jeton_transmission(id).unwrap();
    assert!(ent.consulter_transmission(etab, id, "faux").await.is_err());
    let vu = ent.consulter_transmission(etab, id, &jeton).await.unwrap();
    assert_eq!(vu.titres, vec!["evaluations.bulletin".to_string()]);
    assert!(ent.archive_transmission(etab, id, &jeton).await.unwrap().len() > 20);
    let ferme = ent.fermer_transmission_for_actor(etab, dir, role, depart, id).await.unwrap();
    assert!(!ferme[0].ouvert);
    assert!(ent.consulter_transmission(etab, id, &jeton).await.is_err());
    assert!(ent.fermer_transmission_for_actor(etab, dir, role, depart, id).await.is_err());
    // Majeur : prévenu lui-même, pas ses parents.
    // Projection de l'identité (comme les autres tests) : l'écriture directe est sinon refusée.
    let mut tx = ent.pool_verif().begin().await.unwrap();
    sqlx::query("SELECT set_config('ent.identite_projection', 'on', true)")
        .execute(&mut *tx)
        .await
        .unwrap();
    sqlx::query("UPDATE ent_eleve SET date_naissance = DATE '2000-01-01' WHERE id = $1")
        .bind(eleve)
        .execute(&mut *tx)
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let l = ent.transmettre_dossier_for_actor(etab, dir, role, depart, &b).await.unwrap();
    let nouveau = l.iter().find(|t| t.ouvert).unwrap().id;
    let prevenus: Vec<String> = sqlx::query_scalar(
        "SELECT destinataire FROM ent_inscription_envoi WHERE etablissement_id = $1 AND cle LIKE $2",
    )
    .bind(etab)
    .bind(format!("transmission-famille:{nouveau}:%"))
    .fetch_all(ent.pool_verif())
    .await
    .unwrap();
    let compte: String = sqlx::query_scalar(
        "SELECT lower(u.email) FROM ent_eleve_compte c JOIN ent_user u ON u.id = c.user_id
          WHERE c.etablissement_id = $1 AND c.eleve_id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(prevenus, vec![compte]);
    sqlx::query("UPDATE ent_depart_transmission SET expire_le = now() - interval '1 minute' WHERE id = $1")
        .bind(nouveau)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(ent
        .consulter_transmission(etab, nouveau, &crate::departs_transmission::jeton_transmission(nouveau).unwrap())
        .await
        .is_err());
}

/// I7 : le contrat se propose à un admis, la famille signe ce texte-là, la condition « contrat signé » est remplie,
/// et un contrat signé ne se remplace plus.
#[tokio::test]
async fn contrat_propose_puis_signe() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, role) = (cast.direction.user_id, Role::Direction.as_str());
    let jeton = ent
        .jeton_preinscription_depuis_session(etab, cast.parent_lea.user_id, Role::Parent.as_str())
        .await
        .unwrap()
        .jeton;
    let email: String = sqlx::query_scalar("SELECT lower(email) FROM ent_user WHERE id = $1")
        .bind(cast.parent_lea.user_id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let campagne = crate::tests_inscriptions::campagne_ouverte(&ent, &cast, "admission", None).await;
    let dossier = ent
        .deposer_preinscription(
            etab,
            &jeton,
            &crate::tests_inscriptions::formulaire(campagne, "Essai", None),
        )
        .await
        .unwrap()
        .id;
    let b = ent_types::inscriptions_contrat::PropositionContratBody::default();
    assert!(
        ent.proposer_contrat_for_actor(etab, dir, role, dossier, &b).await.is_err(),
        "pas avant l'admission"
    );
    sqlx::query("UPDATE ent_inscription_dossier SET etat = 'admis' WHERE id = $1")
        .bind(dossier)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let c = ent.proposer_contrat_for_actor(etab, dir, role, dossier, &b).await.unwrap();
    assert!(c.texte.contains("Essai Lovegood"), "{}", c.texte);
    let lu = ent.contrat_famille(etab, &jeton, dossier).await.unwrap().unwrap();
    assert_eq!(lu.empreinte, c.empreinte, "{email}");
    let mut s = ent_types::inscriptions_contrat::SignatureContratBody {
        nom: "Parent Essai".into(),
        empreinte: "0".repeat(64),
        accepte: true,
    };
    assert!(ent.signer_contrat_famille(etab, &jeton, dossier, &s).await.is_err());
    s.empreinte = c.empreinte.clone();
    sqlx::query(
        "INSERT INTO ent_inscription_condition (id, etablissement_id, dossier_id, code, libelle)
         VALUES ($1,$2,$3,'contrat_signe','Contrat de scolarisation signé')",
    )
    .bind(uuid::Uuid::new_v4())
    .bind(etab)
    .bind(dossier)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let signe = ent.signer_contrat_famille(etab, &jeton, dossier, &s).await.unwrap();
    assert!(signe.signe_le.is_some());
    let remplie: bool = sqlx::query_scalar(
        "SELECT remplie FROM ent_inscription_condition WHERE dossier_id = $1 AND code = 'contrat_signe'",
    )
    .bind(dossier)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(remplie);
    assert!(ent.proposer_contrat_for_actor(etab, dir, role, dossier, &b).await.is_err());
}
