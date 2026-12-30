//! Socle 45, lots BIB10, BIB11 et BIB13. Tests contre la base locale (feature `labo`). Sans `ENT_DATABASE_URL`, ignorés.

use super::*;
use crate::cdi::*;
use crate::tests_cdi_lieu::est_refus;
use crate::tests_evaluations::labo;
use crate::tests_formulaires_fo0::compte_eleve;
use ent_types::cdi_portail::*;
use ent_types::cdi_projets::*;
use uuid::Uuid;

async fn ouvrir_module(ent: &PgEnt, etab: Uuid, dir: Uuid) {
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
    ent.cdi_portail_regler_for_actor(
        etab,
        dir,
        "direction",
        ReglagesPortailDto {
            avis_actifs: true,
            avis_anonymes: true,
            suggestions_eleves: true,
            selections_personnels: true,
            inscriptions_projets_personnels: true,
        },
    )
    .await
    .unwrap();
}

async fn notice(ent: &PgEnt, etab: Uuid, dir: Uuid) -> Uuid {
    ent.cdi_notice_creer_for_actor(
        etab,
        dir,
        "direction",
        NoticeSaisie {
            nature: "livre".into(),
            titre: format!("Portail {}", Uuid::new_v4().simple()),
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
    .unwrap()
    .id
}

/// Un avis n'est lu par personne avant modération ; réécrit, il redevient invisible. Les listes sont privées.
#[tokio::test]
async fn avis_moderes_listes_privees_et_mes_donnees() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, prof, parent) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
        cast.parent_lea.user_id,
    );
    ouvrir_module(&ent, etab, dir).await;
    let lea = compte_eleve(&ent, etab, cast.eleve_lea_id).await;
    let n = notice(&ent, etab, dir).await;
    let depot = |t: &str| DeposerAvisDto {
        texte: t.into(),
        coup_de_coeur: true,
        anonyme: true,
    };

    assert!(
        matches!(
            ent.cdi_avis_deposer_for_actor(etab, prof, "prof", n, depot("x"))
                .await,
            Err(EntDbError::Forbidden)
        ),
        "avis d'élève"
    );
    assert!(matches!(
        ent.cdi_avis_publies_for_actor(etab, parent, "parent", n)
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.cdi_avis_deposer_for_actor(etab, lea, "eleve", n, depot("Très bon"))
        .await
        .unwrap();
    assert!(ent
        .cdi_avis_publies_for_actor(etab, prof, "prof", n)
        .await
        .unwrap()
        .is_empty());
    assert!(matches!(
        ent.cdi_avis_a_moderer_for_actor(etab, prof, "prof").await,
        Err(EntDbError::Forbidden)
    ));
    let a = ent
        .cdi_avis_a_moderer_for_actor(etab, dir, "direction")
        .await
        .unwrap()
        .into_iter()
        .find(|a| a.notice_id == n)
        .unwrap();
    assert!(a.auteur.is_some());
    let juger = |publier: bool, motif: &str, lu: &str| ModererAvisDto {
        publier,
        motif: motif.into(),
        texte_lu: lu.into(),
    };
    assert!(est_refus(
        &ent.cdi_avis_moderer_for_actor(etab, dir, "direction", a.id, juger(true, "", "autre"))
            .await,
        RefusMetier::Conflit
    ));
    ent.cdi_avis_moderer_for_actor(etab, dir, "direction", a.id, juger(true, "", "Très bon"))
        .await
        .unwrap();
    let publies = ent
        .cdi_avis_publies_for_actor(etab, prof, "prof", n)
        .await
        .unwrap();
    assert_eq!(publies.len(), 1);
    assert_eq!(publies[0].signature, "Un élève", "anonyme demandé");
    ent.cdi_avis_deposer_for_actor(etab, lea, "eleve", n, depot("Réécrit"))
        .await
        .unwrap();
    assert!(
        ent.cdi_avis_publies_for_actor(etab, prof, "prof", n)
            .await
            .unwrap()
            .is_empty(),
        "repart en modération"
    );

    let titre = format!("À lire {}", Uuid::new_v4().simple());
    ent.cdi_liste_creer_for_actor(
        etab,
        lea,
        "eleve",
        NouvelleListeDto {
            titre: titre.clone(),
        },
    )
    .await
    .unwrap();
    let liste = ent
        .cdi_listes_for_actor(etab, lea, "eleve")
        .await
        .unwrap()
        .into_iter()
        .find(|l| l.titre == titre)
        .unwrap()
        .id;
    ent.cdi_liste_document_ajouter_for_actor(etab, lea, "eleve", liste, n)
        .await
        .unwrap();
    assert!(
        ent.cdi_liste_supprimer_for_user(etab, prof, liste)
            .await
            .is_err(),
        "la liste d'un autre est introuvable"
    );
    assert!(!ent
        .cdi_listes_for_actor(etab, prof, "prof")
        .await
        .unwrap()
        .iter()
        .any(|l| l.id == liste));

    let d = ent.cdi_mes_donnees_for_user(etab, lea).await.unwrap();
    assert!(d.listes.iter().any(|l| l.id == liste));
    assert!(d
        .avis
        .iter()
        .any(|x| x.notice_id == n && x.statut == "en_attente"));
    assert!(ent
        .cdi_mes_donnees_for_user(etab, prof)
        .await
        .unwrap()
        .avis
        .iter()
        .all(|x| x.notice_id != n));
    ent.cdi_liste_supprimer_for_user(etab, lea, liste)
        .await
        .unwrap();
}

/// Sélections en brouillon invisibles ; projets : l'élève ne voit que les siens.
#[tokio::test]
async fn selections_suggestions_et_projets() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    ouvrir_module(&ent, etab, dir).await;
    let lea = compte_eleve(&ent, etab, cast.eleve_lea_id).await;
    let n = notice(&ent, etab, dir).await;
    let sel = ent
        .cdi_selection_creer_for_actor(
            etab,
            prof,
            "prof",
            NouvelleSelectionDto {
                titre: "Pour la 4e".into(),
                description: String::new(),
            },
        )
        .await
        .unwrap();
    assert!(!ent
        .cdi_selections_for_actor(etab, lea, "eleve")
        .await
        .unwrap()
        .iter()
        .any(|s| s.id == sel.id));
    assert!(
        est_refus(
            &ent.cdi_selection_publier_for_actor(etab, prof, "prof", sel.id, true)
                .await,
            RefusMetier::Conflit
        ),
        "vide"
    );
    ent.cdi_selection_document_ajouter_for_actor(
        etab,
        prof,
        "prof",
        sel.id,
        AjouterDocumentDto {
            notice_id: n,
            commentaire: String::new(),
        },
    )
    .await
    .unwrap();
    ent.cdi_selection_publier_for_actor(etab, prof, "prof", sel.id, true)
        .await
        .unwrap();
    assert!(ent
        .cdi_selections_for_actor(etab, lea, "eleve")
        .await
        .unwrap()
        .iter()
        .any(|s| s.id == sel.id && !s.modifiable));
    assert!(matches!(
        ent.cdi_selection_retirer_for_actor(etab, lea, "eleve", sel.id)
            .await,
        Err(EntDbError::Forbidden)
    ));

    let titre = format!("Achat {}", Uuid::new_v4().simple());
    // La limite de dix suggestions en attente vaut aussi sur une base de labo rejouée.
    sqlx::query("DELETE FROM ent_cdi_suggestion s WHERE s.etablissement_id = $1 AND s.auteur_user_id = $2
                   AND NOT EXISTS (SELECT 1 FROM ent_cdi_commande_ligne l WHERE l.etablissement_id = s.etablissement_id AND l.suggestion_id = s.id)")
        .bind(etab)
        .bind(lea)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    ent.cdi_suggerer_for_actor(
        etab,
        lea,
        "eleve",
        NouvelleSuggestionDto {
            titre: titre.clone(),
            auteur_ouvrage: String::new(),
            isbn: String::new(),
            motif: String::new(),
        },
    )
    .await
    .unwrap();
    assert!(!ent
        .cdi_suggestions_for_actor(etab, prof, "prof")
        .await
        .unwrap()
        .iter()
        .any(|s| s.titre == titre));
    let s = ent
        .cdi_suggestions_for_actor(etab, dir, "direction")
        .await
        .unwrap()
        .into_iter()
        .find(|s| s.titre == titre)
        .unwrap();
    let reponse = |st: &str, r: &str| RepondreSuggestionDto {
        statut: st.into(),
        reponse: r.into(),
    };
    assert!(est_refus(
        &ent.cdi_suggestion_repondre_for_actor(
            etab,
            dir,
            "direction",
            s.id,
            reponse("retenue", "")
        )
        .await,
        RefusMetier::Invalide
    ));
    ent.cdi_suggestion_repondre_for_actor(
        etab,
        dir,
        "direction",
        s.id,
        reponse("retenue", "Bonne idée"),
    )
    .await
    .unwrap();

    // Panier : la suggestion passe « commandée », la réception crée les exemplaires.
    let loc = ent
        .cdi_localisation_poser_for_actor(
            etab,
            dir,
            "direction",
            PoserLocalisationCdi {
                id: None,
                libelle: format!("Achats {}", Uuid::new_v4().simple()),
                site_id: None,
                salle_id: None,
                actif: true,
            },
        )
        .await
        .unwrap()
        .id;
    let k = ent
        .cdi_commande_creer_for_actor(
            etab,
            dir,
            "direction",
            NouvelleCommandeDto {
                fournisseur: "Librairie".into(),
                libelle: "Rentrée".into(),
            },
        )
        .await
        .unwrap();
    assert!(
        est_refus(
            &ent.cdi_commande_envoyer_for_actor(etab, dir, "direction", k.id)
                .await,
            RefusMetier::Conflit
        ),
        "panier vide"
    );
    ent.cdi_commande_ligne_ajouter_for_actor(
        etab,
        dir,
        "direction",
        k.id,
        NouvelleLigneDto {
            titre: titre.clone(),
            isbn: String::new(),
            quantite: 2,
            prix_unitaire_centimes: Some(900),
            notice_id: Some(n),
            suggestion_id: Some(s.id),
        },
    )
    .await
    .unwrap();
    ent.cdi_commande_envoyer_for_actor(etab, dir, "direction", k.id)
        .await
        .unwrap();
    let detail = ent
        .cdi_commande_detail_for_actor(etab, dir, "direction", k.id)
        .await
        .unwrap();
    assert_eq!(
        (
            detail.commande.total_centimes,
            detail.commande.statut.as_str()
        ),
        (1800, "commandee")
    );
    let ligne = detail.lignes[0].id;
    let recu = |q: i32| ReceptionnerDto {
        quantite: q,
        localisation_id: loc,
        notice_id: None,
    };
    assert_eq!(
        ent.cdi_commande_receptionner_for_actor(etab, dir, "direction", ligne, recu(1))
            .await
            .unwrap()
            .codes_barres
            .len(),
        1
    );
    assert_eq!(
        ent.cdi_commande_detail_for_actor(etab, dir, "direction", k.id)
            .await
            .unwrap()
            .commande
            .statut,
        "recue_partiellement"
    );
    assert!(est_refus(
        &ent.cdi_commande_receptionner_for_actor(etab, dir, "direction", ligne, recu(2))
            .await,
        RefusMetier::Conflit
    ));
    assert!(est_refus(
        &ent.cdi_commande_annuler_for_actor(etab, dir, "direction", k.id)
            .await,
        RefusMetier::Conflit
    ));
    ent.cdi_commande_receptionner_for_actor(etab, dir, "direction", ligne, recu(1))
        .await
        .unwrap();

    let projet = ent
        .cdi_projet_creer_for_actor(
            etab,
            dir,
            "direction",
            NouveauProjetDto {
                titre: "Prix des lecteurs".into(),
                nature: "prix_litteraire".into(),
                description: String::new(),
                debut: None,
                fin: None,
            },
        )
        .await
        .unwrap();
    assert!(!ent
        .cdi_mes_projets_for_user(etab, lea, "eleve")
        .await
        .unwrap()
        .iter()
        .any(|p| p.id == projet.id));
    assert!(matches!(
        ent.cdi_projets_for_actor(etab, lea, "eleve").await,
        Err(EntDbError::Forbidden)
    ));
    let inscription = InscrireElevesDto {
        eleve_ids: vec![cast.eleve_lea_id],
    };
    ent.cdi_projet_inscrire_for_actor(etab, prof, "prof", projet.id, inscription.clone())
        .await
        .unwrap();
    ent.cdi_projet_inscrire_for_actor(etab, prof, "prof", projet.id, inscription)
        .await
        .unwrap();
    assert!(ent
        .cdi_mes_projets_for_user(etab, lea, "eleve")
        .await
        .unwrap()
        .iter()
        .any(|p| p.id == projet.id));
    assert_eq!(
        ent.cdi_projet_detail_for_actor(etab, dir, "direction", projet.id)
            .await
            .unwrap()
            .inscrits
            .len(),
        1
    );
}
