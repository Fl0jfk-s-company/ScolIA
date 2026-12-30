//! Socle 46, lots DEM2 à DEM6 : élection des parents au CA (corps électoral, listes, double saisie, plus fort reste,
//! proclamation, recours), puis séance, quorum, vote, délibération, transmission et registre. Base locale (feature `labo`).

use super::*;
use crate::elections_ca::{DeposerListe, OuvrirElection, SaisirElection, VoixListe};
use crate::instances_dem0::CreerInstance;
use crate::seances_instances::{AjouterPoint, CreerSeance, Presence, Voter};
use crate::tests_evaluations::labo;
use chrono::{Duration, NaiveDate, NaiveTime};
use uuid::Uuid;

#[tokio::test]
async fn election_des_parents_puis_seance_et_deliberation() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, cpe) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.cpe.user_id,
    );
    let jour = domain_eleve::horloge::jour_paris();
    let debut = NaiveDate::from_ymd_opt(2026, 9, 1).unwrap().min(jour);
    let annee = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin) VALUES ($1, $2, $3, $4, $5)")
        .bind(annee)
        .bind(etab)
        .bind(format!("L28-{annee}"))
        .bind(debut)
        .bind(jour + Duration::days(300))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let classe = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle, niveau) VALUES ($1, $2, $3, $4, '4A', '4EME')")
        .bind(classe)
        .bind(etab)
        .bind(annee)
        .bind(format!("4A{}", &classe.simple().to_string()[..6]))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    // Trois familles : la première a un compte, les deux autres non ; la deuxième a deux enfants (une seule voix).
    let mut parents = Vec::new();
    let mut eleves = Vec::new();
    for i in 0..4 {
        let e = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, created_at, updated_at) VALUES ($1, $2, $3, 'Enfant', 'actif', now(), now())")
            .bind(e)
            .bind(etab)
            .bind(format!("L28Eleve{i}"))
            .execute(ent.pool_verif())
            .await
            .unwrap();
        sqlx::query("INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, classe_id, date_debut) VALUES (gen_random_uuid(), $1, $2, $3, $4, $5)")
            .bind(etab)
            .bind(annee)
            .bind(e)
            .bind(classe)
            .bind(debut)
            .execute(ent.pool_verif())
            .await
            .unwrap();
        eleves.push(e);
    }
    for (i, nom) in ["Alpha", "Bravo", "Charlie"].iter().enumerate() {
        let p = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, user_id) VALUES ($1, $2, $3, 'Parent', $4)")
            .bind(p)
            .bind(etab)
            .bind(nom)
            .bind((i == 0).then_some(cast.parent_lea.user_id))
            .execute(ent.pool_verif())
            .await
            .or_else(|_| {
                // Le compte de Léa a déjà sa fiche personne : la reprendre.
                Ok::<_, sqlx::Error>(Default::default())
            })
            .unwrap();
        let p: Uuid = if i == 0 {
            sqlx::query_scalar(
                "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2",
            )
            .bind(etab)
            .bind(cast.parent_lea.user_id)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap()
        } else {
            p
        };
        parents.push(p);
    }
    for (p, e) in [(0, 0), (1, 1), (1, 2), (2, 3)] {
        sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, personne_id, lien, autorite_parentale) VALUES (gen_random_uuid(), $1, $2, $3, 'parent', true)")
            .bind(etab)
            .bind(eleves[e])
            .bind(parents[p])
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }

    let ca = ent
        .instance_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerInstance {
                type_code: Some("ca".into()),
                libelle: None,
                annee_id: annee,
                du: debut,
                au: None,
            },
        )
        .await
        .unwrap()
        .id;
    let ouvrir = || OuvrirElection {
        instance_id: ca,
        categorie: "parents".into(),
        libelle: "Élection des parents au CA".into(),
        college_code: Some("parents".into()),
        mode_code: None,
        sieges_titulaires: 2,
        suppleants: Some(true),
        source_instance_id: None,
        source_college_code: None,
        classes: vec![],
        date_scrutin: jour,
        liste_le: Some(jour),
        candidatures_le: Some(jour),
        correspondance: None,
        urne: None,
    };
    assert!(matches!(
        ent.election_ouvrir_for_actor(etab, cast.prof.user_id, "prof", ouvrir())
            .await,
        Err(EntDbError::Forbidden)
    ));
    let e = ent
        .election_ouvrir_for_actor(etab, dir, "direction", ouvrir())
        .await
        .unwrap();
    assert!(!e.electronique, "le vote électronique reste désactivé");
    assert!(
        sqlx::query("UPDATE ent_election SET electronique = true WHERE id = $1")
            .bind(e.id)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "refusé en base"
    );

    let corps = ent
        .election_corps_calculer_for_actor(etab, dir, "direction", e.id)
        .await
        .unwrap();
    assert_eq!(
        corps.len(),
        3,
        "une voix par parent quel que soit le nombre d'enfants : {corps:?}"
    );
    assert!(
        ent.election_liste_deposer_for_actor(
            etab,
            dir,
            "direction",
            e.id,
            DeposerListe {
                libelle: "A".into(),
                candidats: parents[..2].to_vec(),
                profession_foi: None
            }
        )
        .await
        .is_err(),
        "liste non figée"
    );
    let figee = ent
        .election_figer_for_actor(etab, dir, "direction", e.id)
        .await
        .unwrap();
    assert!(figee.empreinte.is_some());
    assert!(
        ent.election_corps_calculer_for_actor(etab, dir, "direction", e.id)
            .await
            .is_err(),
        "liste figée"
    );
    // Le parent avec compte voit l'élection, sans la liste électorale.
    let miennes = ent
        .mes_elections_for_actor(etab, cast.parent_lea.user_id)
        .await
        .unwrap();
    assert!(miennes.iter().any(|m| m.election.id == e.id));
    assert!(ent
        .mes_elections_for_actor(etab, cast.compta.user_id)
        .await
        .unwrap()
        .iter()
        .all(|m| m.election.id != e.id));
    ent.election_reclamer(
        etab,
        cast.parent_lea.user_id,
        "parent",
        e.id,
        "Vérifier mon inscription",
        None,
    )
    .await
    .unwrap();

    let liste = |nom: &str, c: &[Uuid]| DeposerListe {
        libelle: nom.into(),
        candidats: c.to_vec(),
        profession_foi: Some("Pour la cantine".into()),
    };
    assert!(
        ent.election_liste_deposer_for_actor(
            etab,
            dir,
            "direction",
            e.id,
            liste("Une", &parents[..1])
        )
        .await
        .is_err(),
        "au moins deux noms"
    );
    ent.election_liste_deposer_for_actor(etab, dir, "direction", e.id, liste("APE", &parents[..2]))
        .await
        .unwrap();
    assert!(
        ent.election_liste_deposer_for_actor(
            etab,
            dir,
            "direction",
            e.id,
            liste("Bis", &parents[1..])
        )
        .await
        .is_err(),
        "candidat déjà sur une liste"
    );
    // Le candidat avec compte accepte lui-même ; le bureau enregistre la déclaration papier de l'autre.
    let a_moi = ent
        .mes_elections_for_actor(etab, cast.parent_lea.user_id)
        .await
        .unwrap();
    assert!(a_moi
        .iter()
        .any(|m| m.election.id == e.id && m.accord_attendu));
    ent.election_accepter(etab, cast.parent_lea.user_id, e.id)
        .await
        .unwrap();
    assert!(
        ent.election_accepter(etab, cast.parent_lea.user_id, e.id)
            .await
            .is_err(),
        "accord déjà donné"
    );
    assert!(
        ent.election_accepter(etab, cast.compta.user_id, e.id)
            .await
            .is_err(),
        "pas candidat"
    );
    let materiel = ent
        .election_materiel_for_actor(etab, dir, "direction", e.id)
        .await
        .unwrap();
    assert_eq!(
        (materiel.bulletins.len(), materiel.declarations.len()),
        (1, 1),
        "{materiel:?}"
    );
    let liste_id = ent
        .election_detail_for_actor(etab, dir, "direction", e.id)
        .await
        .unwrap()
        .listes[0]
        .id;
    assert!(ent
        .election_accord_for_actor(etab, cast.prof.user_id, "prof", liste_id, parents[1])
        .await
        .is_err());
    ent.election_accord_for_actor(etab, dir, "direction", liste_id, parents[1])
        .await
        .unwrap();
    assert!(ent
        .election_materiel_for_actor(etab, dir, "direction", e.id)
        .await
        .unwrap()
        .declarations
        .is_empty());
    assert!(
        ent.election_remplacer_for_actor(etab, dir, "direction", liste_id, parents[1], parents[2])
            .await
            .is_err(),
        "moins de 8 jours francs"
    );
    assert!(
        ent.election_materiel_envoyer_for_actor(etab, dir, "direction", e.id)
            .await
            .is_err(),
        "candidatures pas arrêtées"
    );
    ent.election_etape_for_actor(etab, dir, "direction", e.id, "arreter_candidatures")
        .await
        .unwrap();
    assert_eq!(
        ent.election_materiel_envoyer_for_actor(etab, dir, "direction", e.id)
            .await
            .unwrap(),
        1
    );
    assert!(
        ent.election_materiel_envoyer_for_actor(etab, dir, "direction", e.id)
            .await
            .is_err(),
        "envoyé une seule fois"
    );
    ent.election_plis_for_actor(etab, dir, "direction", e.id, "6e A")
        .await
        .unwrap();
    assert!(
        ent.election_depot_resultats_for_actor(etab, dir, "direction", e.id, jour)
            .await
            .is_err(),
        "pas proclamée"
    );
    let electeurs = ent
        .election_electeurs_for_actor(etab, dir, "direction", e.id)
        .await
        .unwrap();
    // Vie du scrutin : incident consigné, rappel aux électeurs (une fois par jour), pas de report après la clôture.
    ent.election_incident_for_actor(etab, dir, "direction", e.id, "Urne ouverte en retard")
        .await
        .unwrap();
    if jour <= e.date_scrutin {
        ent.election_rappeler_for_actor(etab, dir, "direction", e.id)
            .await
            .unwrap();
        assert!(
            ent.election_rappeler_for_actor(etab, dir, "direction", e.id)
                .await
                .is_err(),
            "un rappel par jour"
        );
    }
    ent.election_emarger_for_actor(etab, dir, "direction", e.id, electeurs[0].id, "urne")
        .await
        .unwrap();
    assert!(
        ent.election_emarger_for_actor(
            etab,
            dir,
            "direction",
            e.id,
            electeurs[0].id,
            "correspondance"
        )
        .await
        .is_err(),
        "un seul émargement"
    );
    ent.election_etape_for_actor(etab, dir, "direction", e.id, "clore")
        .await
        .unwrap();
    assert!(
        ent.election_reporter_for_actor(
            etab,
            dir,
            "direction",
            e.id,
            jour + Duration::days(3),
            "Grève"
        )
        .await
        .is_err(),
        "vote clos"
    );
    let pv = ent
        .election_pv_for_actor(etab, dir, "direction", e.id)
        .await
        .unwrap()
        .texte;
    assert!(pv.contains("Incident : Urne ouverte en retard"));
    assert!(
        !pv.contains("Notice envoyée") && !pv.contains("Plis de vote"),
        "les envois restent au journal : {pv}"
    );

    let detail = ent
        .election_detail_for_actor(etab, dir, "direction", e.id)
        .await
        .unwrap();
    let l = detail.listes[0].id;
    let saisie = |voix: u32, blancs: u32| SaisirElection {
        inscrits: 3,
        votants: 3,
        blancs,
        nuls: 0,
        voix: vec![VoixListe { liste_id: l, voix }],
    };
    assert!(
        ent.election_saisir_for_actor(etab, dir, "direction", e.id, 1, saisie(2, 0))
            .await
            .is_err(),
        "les voix font les exprimés"
    );
    ent.election_saisir_for_actor(etab, dir, "direction", e.id, 1, saisie(3, 0))
        .await
        .unwrap();
    assert!(
        ent.election_saisir_for_actor(etab, dir, "direction", e.id, 2, saisie(3, 0))
            .await
            .is_err(),
        "deux personnes différentes"
    );
    let v = ent
        .election_saisir_for_actor(etab, cpe, "cpe", e.id, 2, saisie(2, 1))
        .await
        .unwrap();
    assert_eq!(v.etat, "ecart");
    assert!(
        ent.election_calculer_for_actor(etab, dir, "direction", e.id)
            .await
            .is_err(),
        "écart bloquant"
    );
    ent.election_saisir_for_actor(etab, cpe, "cpe", e.id, 2, saisie(3, 0))
        .await
        .unwrap();
    let calc = ent
        .election_calculer_for_actor(etab, dir, "direction", e.id)
        .await
        .unwrap();
    assert_eq!(calc.election.etat, "calculee", "{calc:?}");
    assert_eq!(
        calc.elus
            .iter()
            .filter(|s| s.qualite == "titulaire")
            .count(),
        2
    );
    let pro = ent
        .election_proclamer_for_actor(etab, dir, "direction", e.id)
        .await
        .unwrap();
    assert_eq!(pro.election.etat, "proclamee");
    assert!(pro.election.recours_jusqu_au.is_some());
    ent.election_depot_resultats_for_actor(
        etab,
        dir,
        "direction",
        e.id,
        domain_eleve::horloge::jour_paris(),
    )
    .await
    .unwrap();
    let compo = ent
        .instance_composition_for_actor(etab, dir, "direction", ca, jour)
        .await
        .unwrap();
    assert_eq!(compo.en_exercice_deliberatif, 2);
    let pv = ent
        .election_pv_for_actor(etab, dir, "direction", e.id)
        .await
        .unwrap()
        .texte;
    assert!(pv.contains("APE") && pv.contains("plus fort reste"), "{pv}");
    let miennes = ent
        .mes_elections_for_actor(etab, cast.parent_lea.user_id)
        .await
        .unwrap();
    let m = miennes.iter().find(|m| m.election.id == e.id).unwrap();
    assert!(
        !m.elus.is_empty() && m.depouillement.is_none(),
        "moins de 10 votants : pas de détail"
    );
    assert!(
        m.election.explication.is_none() && m.election.empreinte.is_none(),
        "l'explication donne les voix"
    );

    // Séance du CA : ordre du jour, convocation, quorum, vote, délibération, transmission, registre.
    let creer = |d: NaiveDate| CreerSeance {
        instance_id: ca,
        date_seance: d,
        heure: NaiveTime::from_hms_opt(18, 0, 0).unwrap(),
        lieu: None,
        urgence: false,
        motif_urgence: None,
        sans_quorum_de: None,
    };
    let proche = ent
        .seance_creer_for_actor(etab, dir, "direction", creer(jour + Duration::days(2)))
        .await
        .unwrap();
    let point = || AjouterPoint {
        intitule: "Voyage à Rome".into(),
        nature: "vote".into(),
        objet_type: Some("sortie".into()),
        objet_id: Some(Uuid::from_u128(46)),
        projet_texte: Some("Le CA autorise le voyage.".into()),
    };
    ent.seance_point_ajouter_for_actor(etab, dir, "direction", proche.id, point())
        .await
        .unwrap();
    assert!(
        ent.seance_convoquer_for_actor(etab, dir, "direction", proche.id)
            .await
            .is_err(),
        "délai de 8 jours"
    );
    let s = ent
        .seance_creer_for_actor(etab, dir, "direction", creer(jour + Duration::days(12)))
        .await
        .unwrap();
    ent.seance_point_ajouter_for_actor(etab, dir, "direction", s.id, point())
        .await
        .unwrap();
    assert_eq!(
        ent.seance_convoquer_for_actor(etab, dir, "direction", s.id)
            .await
            .unwrap(),
        1,
        "le seul élu qui a un compte"
    );
    assert!(
        ent.seance_ouvrir_for_actor(etab, dir, "direction", s.id)
            .await
            .is_err(),
        "personne de présent"
    );
    let d = ent
        .seance_detail_for_actor(etab, dir, "direction", s.id)
        .await
        .unwrap();
    assert_eq!(d.membres.len(), 2);
    let presences = d
        .membres
        .iter()
        .map(|m| Presence {
            mandat_id: m.mandat_id,
            statut: "present".into(),
            represente_par: None,
        })
        .collect();
    ent.seance_presences_for_actor(etab, dir, "direction", s.id, presences)
        .await
        .unwrap();
    ent.seance_ouvrir_for_actor(etab, dir, "direction", s.id)
        .await
        .unwrap();
    let pid = ent
        .seance_detail_for_actor(etab, dir, "direction", s.id)
        .await
        .unwrap()
        .points[0]
        .id;
    let voter = || Voter {
        secret: false,
        pour: 2,
        contre: 0,
        abstentions: 0,
        refus: 0,
        preponderante_pour: false,
        texte: None,
        nominative: false,
        portee: None,
    };
    let delib = ent
        .seance_voter_for_actor(etab, dir, "direction", pid, voter())
        .await
        .unwrap()
        .unwrap();
    assert!(
        delib.adoptee && delib.reference.starts_with("1/"),
        "{delib:?}"
    );
    assert!(
        ent.seance_voter_for_actor(etab, dir, "direction", pid, voter())
            .await
            .is_err(),
        "déjà voté"
    );
    assert!(
        sqlx::query("UPDATE ent_deliberation SET texte = 'x' WHERE id = $1")
            .bind(delib.id)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "texte intangible"
    );
    assert_eq!(
        ent.deliberation_executoire(etab, "sortie", Uuid::from_u128(46))
            .await
            .unwrap(),
        None,
        "pas transmise"
    );
    let t = ent
        .deliberation_transmettre_for_actor(
            etab,
            dir,
            "direction",
            delib.id,
            jour,
            Some("AR-1".into()),
        )
        .await
        .unwrap();
    assert_eq!(t.executoire_le, Some(jour + Duration::days(15)));
    assert!(!t.applicable);
    assert!(
        ent.deliberation_suivre_for_actor(etab, dir, "direction", delib.id, None, None, true)
            .await
            .is_err(),
        "pas encore exécutoire"
    );
    ent.actes_delai_regler_for_actor(etab, dir, "direction", "sortie", 0)
        .await
        .unwrap();
    assert_eq!(
        ent.deliberation_executoire(etab, "sortie", Uuid::from_u128(46))
            .await
            .unwrap(),
        Some(jour + Duration::days(15))
    );
    ent.seance_fin_for_actor(etab, dir, "direction", s.id, false)
        .await
        .unwrap();
    let texte = ent
        .seance_pv_for_actor(etab, dir, "direction", s.id, None)
        .await
        .unwrap();
    assert!(texte.contains("adopté"), "{texte}");
    let mes = ent
        .mes_seances_for_actor(etab, cast.parent_lea.user_id)
        .await
        .unwrap();
    assert!(mes
        .iter()
        .any(|x| x.seance.id == s.id && x.membres.is_empty()));
    assert!(ent
        .mes_seances_for_actor(etab, cast.compta.user_id)
        .await
        .unwrap()
        .iter()
        .all(|x| x.seance.id != s.id));
    assert!(matches!(
        ent.deliberations_for_actor(etab, cast.parent_lea.user_id, "parent", None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent.deliberations_publiees(etab).await.unwrap().is_empty());
    let suivante = ent
        .seance_creer_for_actor(etab, dir, "direction", creer(jour + Duration::days(40)))
        .await
        .unwrap();
    let pts = ent
        .seance_detail_for_actor(etab, dir, "direction", suivante.id)
        .await
        .unwrap()
        .points;
    assert_eq!(pts[0].nature, "approbation_pv");

    // Recours : l'annulation clôt les mandats issus de l'élection.
    ent.election_recours_enregistrer_for_actor(
        etab,
        dir,
        "direction",
        e.id,
        "Un parent",
        "Irrégularité",
        jour,
    )
    .await
    .unwrap();
    let r = ent
        .election_detail_for_actor(etab, dir, "direction", e.id)
        .await
        .unwrap()
        .recours[0]
        .id;
    ent.election_recours_decider_for_actor(etab, dir, "direction", r, true)
        .await
        .unwrap();
    let compo = ent
        .instance_composition_for_actor(etab, dir, "direction", ca, jour + Duration::days(1))
        .await
        .unwrap();
    assert_eq!(compo.en_exercice_deliberatif, 0);

    // DEM9 : instance de l'organisme de gestion. Pas de contrôle de légalité : l'acte adopté s'applique le jour même.
    let og = ent
        .instance_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerInstance {
                type_code: Some("ag_organisme".into()),
                libelle: None,
                annee_id: annee,
                du: debut,
                au: None,
            },
        )
        .await
        .unwrap()
        .id;
    let siege = ent
        .instance_siege_ajouter_for_actor(
            etab,
            dir,
            "direction",
            og,
            crate::instances_dem0::AjouterSiege {
                college_code: Some("membres".into()),
                qualite: None,
                titulaire_siege_id: None,
                voix: None,
                libelle: None,
            },
        )
        .await
        .unwrap()
        .id;
    ent.mandat_saisir_for_actor(
        etab,
        dir,
        "direction",
        crate::instances_dem0::SaisirMandat {
            siege_id: siege,
            personne_id: parents[1],
            fondement: "designation".into(),
            du: debut,
            au_prevu: None,
            designant: Some("Association de parents".into()),
            piece_id: None,
        },
    )
    .await
    .unwrap();
    let so = ent
        .seance_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerSeance {
                instance_id: og,
                ..creer(jour)
            },
        )
        .await
        .unwrap();
    ent.seance_point_ajouter_for_actor(
        etab,
        dir,
        "direction",
        so.id,
        AjouterPoint {
            objet_type: Some("tarif".into()),
            objet_id: Some(Uuid::from_u128(47)),
            ..point()
        },
    )
    .await
    .unwrap();
    ent.seance_convoquer_for_actor(etab, dir, "direction", so.id)
        .await
        .unwrap();
    let d = ent
        .seance_detail_for_actor(etab, dir, "direction", so.id)
        .await
        .unwrap();
    let presences = d
        .membres
        .iter()
        .map(|m| Presence {
            mandat_id: m.mandat_id,
            statut: "present".into(),
            represente_par: None,
        })
        .collect();
    ent.seance_presences_for_actor(etab, dir, "direction", so.id, presences)
        .await
        .unwrap();
    ent.seance_ouvrir_for_actor(etab, dir, "direction", so.id)
        .await
        .unwrap();
    let pid = ent
        .seance_detail_for_actor(etab, dir, "direction", so.id)
        .await
        .unwrap()
        .points[0]
        .id;
    let acte = ent
        .seance_voter_for_actor(etab, dir, "direction", pid, Voter { pour: 1, ..voter() })
        .await
        .unwrap()
        .unwrap();
    assert_eq!(acte.executoire_le, Some(jour), "{acte:?}");
    assert_eq!(
        ent.deliberation_executoire(etab, "tarif", Uuid::from_u128(47))
            .await
            .unwrap(),
        Some(jour)
    );
    assert!(
        ent.deliberation_transmettre_for_actor(etab, dir, "direction", acte.id, jour, None)
            .await
            .is_err(),
        "rien à transmettre"
    );

    // DEM10 : urne électronique. L'interrupteur est fermé ; le mécanisme est essayé par la porte d'essai.
    let u = ent
        .election_ouvrir_for_actor(etab, dir, "direction", ouvrir())
        .await
        .unwrap();
    ent.election_corps_calculer_for_actor(etab, dir, "direction", u.id)
        .await
        .unwrap();
    ent.election_figer_for_actor(etab, dir, "direction", u.id)
        .await
        .unwrap();
    ent.election_liste_deposer_for_actor(etab, dir, "direction", u.id, liste("APE", &parents[..2]))
        .await
        .unwrap();
    let apel = ent
        .election_detail_for_actor(etab, dir, "direction", u.id)
        .await
        .unwrap()
        .listes[0]
        .id;
    assert!(
        ent.urne_sceller(etab, u.id, 2, 3).await.is_err(),
        "vote électronique non activé"
    );
    let urne = ent.urne_sceller_avec(etab, u.id, 2, 3, true).await.unwrap();
    assert!(
        ent.urne_sceller_avec(etab, u.id, 2, 3, true).await.is_err(),
        "déjà scellée"
    );
    let jetons = ent.urne_jetons_avec(etab, u.id, true).await.unwrap();
    assert_eq!(jetons.len(), 3);
    ent.election_etape_for_actor(etab, dir, "direction", u.id, "arreter_candidatures")
        .await
        .unwrap();
    let voter = |i: usize, choix: Option<Uuid>| {
        let (electeur, secret) = jetons[i].clone();
        let chiffre = crate::elections_urne::chiffrer_bulletin(&urne.cle_publique, choix).unwrap();
        (electeur, secret, chiffre)
    };
    let (e1, s1, c1) = voter(0, Some(apel));
    assert!(ent
        .urne_voter_avec(etab, u.id, e1, "faux", &c1, dir, true)
        .await
        .is_err());
    let recu = ent
        .urne_voter_avec(etab, u.id, e1, &s1, &c1, dir, true)
        .await
        .unwrap();
    assert_eq!(recu.len(), 64);
    assert!(
        ent.urne_voter_avec(etab, u.id, e1, &s1, &c1, dir, true)
            .await
            .is_err(),
        "secret détruit"
    );
    assert!(
        ent.election_emarger_for_actor(etab, dir, "direction", u.id, e1, "urne")
            .await
            .is_err(),
        "a déjà voté"
    );
    let (e2, s2, c2) = voter(1, None);
    ent.urne_voter_avec(etab, u.id, e2, &s2, &c2, dir, true)
        .await
        .unwrap();
    assert!(
        sqlx::query("DELETE FROM ent_urne_bulletin WHERE election_id = $1")
            .bind(u.id)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "bulletins intangibles"
    );
    assert!(
        ent.urne_depouiller_avec(etab, u.id, &urne.parts[..2], true)
            .await
            .is_err(),
        "urne ouverte"
    );
    ent.urne_clore_avec(etab, u.id, true).await.unwrap();
    assert!(
        ent.urne_depouiller_avec(etab, u.id, &urne.parts[..1], true)
            .await
            .is_err(),
        "sous le seuil"
    );
    let doublee = [urne.parts[0].clone(), urne.parts[0].clone()];
    assert!(
        ent.urne_depouiller_avec(etab, u.id, &doublee, true)
            .await
            .is_err(),
        "une part comptée une fois"
    );
    let r = ent
        .urne_depouiller_avec(etab, u.id, &urne.parts[1..], true)
        .await
        .unwrap();
    assert_eq!((r.voix, r.blancs, r.nuls), (vec![(apel, 1)], 1, 0));

    // DEM7 : boîte des représentants. Parent de Tom est désigné pour la classe ; Parent de Léa lui écrit.
    let tom: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(cast.parent_tom.user_id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!(
        ent.representant_classe_designer(etab, dir, "direction", classe, tom)
            .await
            .is_err(),
        "pas d'enfant dans la classe"
    );
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, personne_id, lien, autorite_parentale) VALUES (gen_random_uuid(), $1, $2, $3, 'parent', true)")
        .bind(etab)
        .bind(eleves[3])
        .bind(tom)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    ent.representant_classe_designer(etab, dir, "direction", classe, tom)
        .await
        .unwrap();
    assert!(
        ent.representant_classe_designer(etab, dir, "direction", classe, tom)
            .await
            .is_err(),
        "déjà désigné"
    );
    let lea = cast.parent_lea.user_id;
    let lui = cast.parent_tom.user_id;
    let fil = ent
        .representants_ecrire(
            etab,
            lea,
            crate::rep_boite::NouveauFil {
                classe_id: Some(classe),
                sujet: "Cantine".into(),
                texte: "Les repas sont froids.".into(),
            },
        )
        .await
        .unwrap();
    assert!(
        ent.representants_ecrire(
            etab,
            cast.compta.user_id,
            crate::rep_boite::NouveauFil {
                classe_id: Some(classe),
                sujet: "x".into(),
                texte: "x".into()
            }
        )
        .await
        .is_err(),
        "réservé aux familles de la classe"
    );
    let recu = ent.representants_espace(etab, lui, "parent").await.unwrap();
    assert!(recu.fils.iter().any(|f| f.id == fil && f.recu), "{recu:?}");
    assert!(
        ent.representants_espace(etab, dir, "direction")
            .await
            .unwrap()
            .fils
            .is_empty(),
        "le personnel ne lit pas les fils des familles"
    );
    // Ouvert à 0 h 30 à Paris le jour de la désignation : la veille en temps universel, mais bien lisible.
    let tot = minuit_trente_paris(jour);
    sqlx::query("UPDATE ent_representant_fil SET cree_le = $2 WHERE id = $1")
        .bind(fil)
        .bind(tot)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        ent.representants_espace(etab, lui, "parent")
            .await
            .unwrap()
            .fils
            .iter()
            .any(|f| f.id == fil),
        "jour de Paris"
    );
    ent.representants_repondre(etab, lui, fil, "Je le porte au conseil.")
        .await
        .unwrap();
    assert!(ent
        .representants_repondre(etab, cast.compta.user_id, fil, "x")
        .await
        .is_err());
    assert_eq!(
        ent.representants_espace(etab, lea, "parent")
            .await
            .unwrap()
            .fils
            .iter()
            .find(|f| f.id == fil)
            .unwrap()
            .messages
            .len(),
        2
    );
    assert!(
        ent.representants_publier(
            etab,
            lea,
            crate::rep_boite::NouvellePublication {
                classe_id: Some(classe),
                titre: "t".into(),
                texte: "t".into()
            }
        )
        .await
        .is_err(),
        "pas représentante"
    );
    let pub1 = ent
        .representants_publier(
            etab,
            lui,
            crate::rep_boite::NouvellePublication {
                classe_id: Some(classe),
                titre: "Compte rendu".into(),
                texte: "Le conseil a eu lieu.".into(),
            },
        )
        .await
        .unwrap();
    assert!(ent
        .representants_espace(etab, lea, "parent")
        .await
        .unwrap()
        .publications
        .iter()
        .any(|x| x.id == pub1));
    assert!(ent
        .representants_retirer_publication(etab, lea, "parent", pub1)
        .await
        .is_err());
    let vue = |e: crate::rep_boite::EspaceRepresentants| {
        e.publications
            .into_iter()
            .find(|x| x.id == pub1)
            .map(|x| x.retirable)
    };
    assert_eq!(
        vue(ent
            .representants_espace(etab, dir, "direction")
            .await
            .unwrap()),
        Some(true),
        "la direction voit ce qu'elle peut retirer"
    );
    assert_eq!(
        vue(ent.representants_espace(etab, lea, "parent").await.unwrap()),
        Some(false)
    );
    ent.representants_retirer_publication(etab, dir, "direction", pub1)
        .await
        .unwrap();
    assert!(ent
        .representants_espace(etab, lea, "parent")
        .await
        .unwrap()
        .publications
        .is_empty());
    let d = ent
        .representants_classe_liste(etab, dir, "direction")
        .await
        .unwrap();
    ent.representant_classe_retirer(etab, dir, "direction", d[0].id)
        .await
        .unwrap();
    assert!(
        !ent.representants_espace(etab, lui, "parent")
            .await
            .unwrap()
            .fils
            .iter()
            .any(|f| f.id == fil),
        "désignation terminée, fil plus lisible"
    );

    // DEM11 : vote sur tablette, éteint par défaut ; essayé par la porte d'essai.
    let siege2 = ent
        .instance_siege_ajouter_for_actor(
            etab,
            dir,
            "direction",
            og,
            crate::instances_dem0::AjouterSiege {
                college_code: Some("membres".into()),
                qualite: None,
                titulaire_siege_id: None,
                voix: None,
                libelle: None,
            },
        )
        .await
        .unwrap()
        .id;
    ent.mandat_saisir_for_actor(
        etab,
        dir,
        "direction",
        crate::instances_dem0::SaisirMandat {
            siege_id: siege2,
            personne_id: parents[0],
            fondement: "designation".into(),
            du: debut,
            au_prevu: None,
            designant: Some("Association de parents".into()),
            piece_id: None,
        },
    )
    .await
    .unwrap();
    // Un élève élu vote avec son compte d'élève (relié par `ent_eleve_compte`, pas par la fiche personne).
    let eleve_elu = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, eleve_id) VALUES ($1, $2, 'Elu', 'Eleve', $3) ON CONFLICT DO NOTHING").bind(eleve_elu).bind(etab).bind(eleves[3]).execute(ent.pool_verif()).await.unwrap();
    let eleve_elu: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND eleve_id = $2",
    )
    .bind(etab)
    .bind(eleves[3])
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let compte_eleve = cast.compta.user_id;
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1, $2, $3)",
    )
    .bind(etab)
    .bind(eleves[3])
    .bind(compte_eleve)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let siege3 = ent
        .instance_siege_ajouter_for_actor(
            etab,
            dir,
            "direction",
            og,
            crate::instances_dem0::AjouterSiege {
                college_code: Some("membres".into()),
                qualite: None,
                titulaire_siege_id: None,
                voix: None,
                libelle: None,
            },
        )
        .await
        .unwrap()
        .id;
    ent.mandat_saisir_for_actor(
        etab,
        dir,
        "direction",
        crate::instances_dem0::SaisirMandat {
            siege_id: siege3,
            personne_id: eleve_elu,
            fondement: "designation".into(),
            du: debut,
            au_prevu: None,
            designant: Some("Conseil".into()),
            piece_id: None,
        },
    )
    .await
    .unwrap();
    let sv = ent
        .seance_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerSeance {
                instance_id: og,
                ..creer(jour)
            },
        )
        .await
        .unwrap();
    ent.seance_point_ajouter_for_actor(
        etab,
        dir,
        "direction",
        sv.id,
        AjouterPoint {
            objet_type: Some("libre".into()),
            objet_id: None,
            ..point()
        },
    )
    .await
    .unwrap();
    ent.seance_convoquer_for_actor(etab, dir, "direction", sv.id)
        .await
        .unwrap();
    let d = ent
        .seance_detail_for_actor(etab, dir, "direction", sv.id)
        .await
        .unwrap();
    assert_eq!(d.membres.len(), 3);
    // Aucun type d'instance n'admet de procuration aujourd'hui : les trois membres sont présents, deux ont un compte.
    let presences = d
        .membres
        .iter()
        .map(|m| Presence {
            mandat_id: m.mandat_id,
            statut: "present".into(),
            represente_par: None,
        })
        .collect();
    ent.seance_presences_for_actor(etab, dir, "direction", sv.id, presences)
        .await
        .unwrap();
    ent.seance_ouvrir_for_actor(etab, dir, "direction", sv.id)
        .await
        .unwrap();
    let pid = ent
        .seance_detail_for_actor(etab, dir, "direction", sv.id)
        .await
        .unwrap()
        .points
        .iter()
        .find(|p| p.nature == "vote")
        .unwrap()
        .id;
    assert!(
        ent.vote_seance_ouvrir(etab, dir, "direction", pid, true)
            .await
            .is_err(),
        "éteint par défaut"
    );
    assert!(!ent.mes_votes_seance(etab, lea).await.unwrap().actif);
    let sc = ent
        .vote_seance_ouvrir_avec(etab, dir, "direction", pid, true, true)
        .await
        .unwrap();
    let main = crate::seances_instances::Voter {
        secret: false,
        pour: 1,
        contre: 0,
        abstentions: 0,
        refus: 0,
        preponderante_pour: false,
        texte: None,
        nominative: false,
        portee: None,
    };
    assert!(
        ent.seance_voter_for_actor(etab, dir, "direction", pid, main)
            .await
            .is_err(),
        "pas de saisie à la main pendant le vote sur tablette"
    );
    ent.vote_seance_annuler(etab, dir, "direction", sc)
        .await
        .unwrap();
    assert!(ent
        .vote_seance_annuler(etab, dir, "direction", sc)
        .await
        .is_err());
    let sc = ent
        .vote_seance_ouvrir_avec(etab, dir, "direction", pid, true, true)
        .await
        .unwrap();
    assert!(
        ent.vote_seance_ouvrir_avec(etab, dir, "direction", pid, true, true)
            .await
            .is_err(),
        "un seul scrutin par point"
    );
    let mes = ent.mes_votes_seance_avec(etab, lea, true).await.unwrap();
    assert_eq!(
        mes.scrutins.iter().find(|x| x.id == sc).unwrap().mes_voix,
        1
    );
    assert!(
        ent.vote_seance_voter_avec(etab, lui, sc, "pour", true)
            .await
            .is_err(),
        "pas membre"
    );
    ent.vote_seance_voter_avec(etab, lea, sc, "pour", true)
        .await
        .unwrap();
    assert!(
        ent.vote_seance_voter_avec(etab, lea, sc, "pour", true)
            .await
            .is_err(),
        "plus de voix"
    );
    ent.vote_seance_voter_avec(etab, compte_eleve, sc, "pour", true)
        .await
        .unwrap();
    assert!(
        ent.seance_fin_for_actor(etab, dir, "direction", sv.id, false)
            .await
            .is_err(),
        "un vote est encore ouvert"
    );
    // Clôture refusée (voix prépondérante non prévue, à égalité) : rien n'est écrit, le scrutin reste ouvert.
    sqlx::query(
        "UPDATE ent_seance_scrutin_bulletin SET choix = 'abstention' WHERE scrutin_id = $1",
    )
    .bind(sc)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(ent
        .vote_seance_clore_avec(etab, dir, "direction", sc, true, true)
        .await
        .is_err());
    let etat: String = sqlx::query_scalar("SELECT etat FROM ent_seance_scrutin WHERE id = $1")
        .bind(sc)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(etat, "ouvert");
    sqlx::query("UPDATE ent_seance_scrutin_bulletin SET choix = 'pour' WHERE scrutin_id = $1")
        .bind(sc)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let (lies,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_seance_scrutin_bulletin WHERE scrutin_id = $1 AND mandat_id IS NOT NULL").bind(sc).fetch_one(ent.pool_verif()).await.unwrap();
    assert_eq!(lies, 0, "vote secret : aucun bulletin nominatif");
    // Deux clôtures en même temps : une seule passe, et le scrutin ne se rouvre pas.
    let (a, b) = tokio::join!(
        ent.vote_seance_clore_avec(etab, dir, "direction", sc, false, true),
        ent.vote_seance_clore_avec(etab, dir, "direction", sc, false, true)
    );
    assert!(a.is_ok() != b.is_ok(), "{a:?} {b:?}");
    let acte = a.or(b).unwrap().unwrap();
    assert!(acte.adoptee, "{acte:?}");
    let etat: String = sqlx::query_scalar("SELECT etat FROM ent_seance_scrutin WHERE id = $1")
        .bind(sc)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(etat, "clos");
    assert!(
        ent.vote_seance_clore_avec(etab, dir, "direction", sc, false, true)
            .await
            .is_err(),
        "déjà clos"
    );
}

/// Liste saisie à la main, réclamations, candidatures redéposées, suppléants de la bonne liste ; puis voix d'un suppléant,
/// approbation d'un PV tardif et seconde convocation sans quorum.
#[tokio::test]
async fn suppleants_par_liste_reclamations_et_seconde_convocation() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, cpe) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.cpe.user_id,
    );
    let jour = domain_eleve::horloge::jour_paris();
    let debut = NaiveDate::from_ymd_opt(2026, 9, 1).unwrap().min(jour);
    let annee = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin) VALUES ($1, $2, $3, $4, $5)")
        .bind(annee)
        .bind(etab)
        .bind(format!("L28b-{annee}"))
        .bind(debut)
        .bind(jour + Duration::days(300))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let mut p = Vec::new();
    for nom in ["Un", "Deux", "Trois", "Quatre", "Cinq", "Six"] {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom) VALUES ($1, $2, $3, 'L28b')").bind(id).bind(etab).bind(nom).execute(ent.pool_verif()).await.unwrap();
        p.push(id);
    }
    let ca = ent
        .instance_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerInstance {
                type_code: Some("ca".into()),
                libelle: None,
                annee_id: annee,
                du: debut,
                au: None,
            },
        )
        .await
        .unwrap()
        .id;
    let ouvrir = |college: &str, scrutin: NaiveDate| OuvrirElection {
        instance_id: ca,
        categorie: "libre".into(),
        libelle: "Élection libre".into(),
        college_code: Some(college.into()),
        mode_code: Some("proportionnelle_plus_fort_reste".into()),
        sieges_titulaires: 3,
        suppleants: Some(true),
        source_instance_id: None,
        source_college_code: None,
        classes: vec![],
        date_scrutin: scrutin,
        liste_le: Some(jour),
        candidatures_le: Some(jour),
        correspondance: None,
        urne: None,
    };
    assert!(
        ent.election_ouvrir_for_actor(
            etab,
            dir,
            "direction",
            ouvrir("enseignement_education", jour)
        )
        .await
        .is_err(),
        "collège inconnu"
    );
    // Un scrutin à venir ne se clôt pas.
    let tot = ent
        .election_ouvrir_for_actor(
            etab,
            dir,
            "direction",
            ouvrir("parents", jour + Duration::days(3)),
        )
        .await
        .unwrap()
        .id;
    ent.election_electeur_ajouter_for_actor(etab, dir, "direction", tot, p[0])
        .await
        .unwrap();
    ent.election_figer_for_actor(etab, dir, "direction", tot)
        .await
        .unwrap();
    ent.election_etape_for_actor(etab, dir, "direction", tot, "arreter_candidatures")
        .await
        .unwrap();
    assert!(ent
        .election_etape_for_actor(etab, dir, "direction", tot, "clore")
        .await
        .is_err());

    let e = ent
        .election_ouvrir_for_actor(etab, dir, "direction", ouvrir("parents", jour))
        .await
        .unwrap()
        .id;
    for x in &p[..5] {
        ent.election_electeur_ajouter_for_actor(etab, dir, "direction", e, *x)
            .await
            .unwrap();
    }
    ent.election_figer_for_actor(etab, dir, "direction", e)
        .await
        .unwrap();
    let inscrits = || async {
        ent.election_electeurs_for_actor(etab, dir, "direction", e)
            .await
            .unwrap()
            .iter()
            .filter(|x| !x.retire)
            .count()
    };
    // Une réclamation acceptée n'enlève jamais son vote à un inscrit ; elle inscrit un absent ; le retrait est explicite.
    for (qui, retirer, attendu) in [(p[0], false, 5), (p[5], false, 6), (p[5], true, 5)] {
        ent.election_reclamer(etab, dir, "direction", e, "Vérifier", Some(qui))
            .await
            .unwrap();
        let rec = ent
            .election_detail_for_actor(etab, dir, "direction", e)
            .await
            .unwrap()
            .reclamations;
        let r = rec.iter().find(|r| r.decision.is_none()).unwrap().id;
        ent.election_reclamation_decider_for_actor(etab, dir, "direction", r, true, retirer, None)
            .await
            .unwrap();
        assert_eq!(inscrits().await, attendu);
    }
    let liste = |nom: &str, c: &[Uuid]| DeposerListe {
        libelle: nom.into(),
        candidats: c.to_vec(),
        profession_foi: None,
    };
    // Une liste retirée se redépose avec les mêmes noms, mais ne redevient pas recevable à côté de la nouvelle.
    ent.election_liste_deposer_for_actor(etab, dir, "direction", e, liste("A", &p[..2]))
        .await
        .unwrap();
    let a1 = ent
        .election_detail_for_actor(etab, dir, "direction", e)
        .await
        .unwrap()
        .listes[0]
        .id;
    ent.election_liste_statuer_for_actor(etab, dir, "direction", a1, "retiree", None)
        .await
        .unwrap();
    ent.election_liste_deposer_for_actor(etab, dir, "direction", e, liste("A corrigée", &p[..3]))
        .await
        .unwrap();
    assert!(ent
        .election_liste_statuer_for_actor(etab, dir, "direction", a1, "recevable", None)
        .await
        .is_err());
    ent.election_liste_deposer_for_actor(etab, dir, "direction", e, liste("B", &p[3..5]))
        .await
        .unwrap();
    ent.election_etape_for_actor(etab, dir, "direction", e, "arreter_candidatures")
        .await
        .unwrap();
    ent.election_etape_for_actor(etab, dir, "direction", e, "clore")
        .await
        .unwrap();
    let l = ent
        .election_detail_for_actor(etab, dir, "direction", e)
        .await
        .unwrap()
        .listes;
    let voix = || {
        vec![
            VoixListe {
                liste_id: l[1].id,
                voix: 3,
            },
            VoixListe {
                liste_id: l[2].id,
                voix: 2,
            },
        ]
    };
    let saisie = || SaisirElection {
        inscrits: 5,
        votants: 5,
        blancs: 0,
        nuls: 0,
        voix: voix(),
    };
    assert!(ent
        .election_saisir_for_actor(
            etab,
            dir,
            "direction",
            e,
            1,
            SaisirElection {
                blancs: u32::MAX,
                nuls: 6,
                ..saisie()
            }
        )
        .await
        .is_err());
    ent.election_saisir_for_actor(etab, dir, "direction", e, 1, saisie())
        .await
        .unwrap();
    ent.election_saisir_for_actor(etab, cpe, "cpe", e, 2, saisie())
        .await
        .unwrap();
    ent.election_calculer_for_actor(etab, dir, "direction", e)
        .await
        .unwrap();
    ent.election_proclamer_for_actor(etab, dir, "direction", e)
        .await
        .unwrap();
    // La liste A (trois noms) a deux titulaires et un suppléant ; le suppléant de B supplée le titulaire de B.
    let titulaire_de_b: Uuid = sqlx::query_scalar(
        "SELECT mt.personne_id FROM ent_mandat m JOIN ent_instance_siege g ON g.id = m.siege_id JOIN ent_mandat mt ON mt.siege_id = g.titulaire_siege_id
          WHERE m.etablissement_id = $1 AND m.instance_id = $2 AND m.personne_id = $3",
    )
    .bind(etab)
    .bind(ca)
    .bind(p[4])
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(titulaire_de_b, p[3]);

    let creer = |d: i64, sans_quorum_de: Option<Uuid>| CreerSeance {
        instance_id: ca,
        date_seance: jour + Duration::days(d),
        heure: NaiveTime::from_hms_opt(18, 0, 0).unwrap(),
        lieu: None,
        urgence: false,
        motif_urgence: None,
        sans_quorum_de,
    };
    let point = || AjouterPoint {
        intitule: "Bilan".into(),
        nature: "debat".into(),
        objet_type: None,
        objet_id: None,
        projet_texte: None,
    };
    let s1 = ent
        .seance_creer_for_actor(etab, dir, "direction", creer(9, None))
        .await
        .unwrap()
        .id;
    let s2 = ent
        .seance_creer_for_actor(etab, dir, "direction", creer(20, None))
        .await
        .unwrap()
        .id;
    for s in [s1, s2] {
        ent.seance_point_ajouter_for_actor(etab, dir, "direction", s, point())
            .await
            .unwrap();
    }
    ent.seance_convoquer_for_actor(etab, dir, "direction", s1)
        .await
        .unwrap();
    let membres = ent
        .seance_detail_for_actor(etab, dir, "direction", s1)
        .await
        .unwrap()
        .membres;
    assert_eq!(membres.len(), 5);
    let presences = membres
        .iter()
        .map(|m| Presence {
            mandat_id: m.mandat_id,
            statut: "present".into(),
            represente_par: None,
        })
        .collect();
    ent.seance_presences_for_actor(etab, dir, "direction", s1, presences)
        .await
        .unwrap();
    assert_eq!(
        ent.seance_detail_for_actor(etab, dir, "direction", s1)
            .await
            .unwrap()
            .comptes,
        3,
        "un suppléant ne vote pas à côté de son titulaire"
    );
    ent.seance_ouvrir_for_actor(etab, dir, "direction", s1)
        .await
        .unwrap();
    ent.seance_fin_for_actor(etab, dir, "direction", s1, false)
        .await
        .unwrap();
    ent.seance_pv_for_actor(etab, dir, "direction", s1, None)
        .await
        .unwrap();
    // Le PV est rédigé après la création de la séance suivante : il entre à l'ordre du jour à la convocation.
    ent.seance_convoquer_for_actor(etab, dir, "direction", s2)
        .await
        .unwrap();
    let points = ent
        .seance_detail_for_actor(etab, dir, "direction", s2)
        .await
        .unwrap()
        .points;
    assert_eq!(
        points.iter().map(|x| x.nature.as_str()).collect::<Vec<_>>(),
        vec!["debat", "approbation_pv"]
    );
    assert!(
        ent.seance_ouvrir_for_actor(etab, dir, "direction", s2)
            .await
            .is_err(),
        "quorum non atteint"
    );
    ent.seance_fin_for_actor(etab, dir, "direction", s2, true)
        .await
        .unwrap();
    let s3 = ent
        .seance_creer_for_actor(etab, dir, "direction", creer(30, Some(s2)))
        .await
        .unwrap()
        .id;
    assert!(
        ent.seance_convoquer_for_actor(etab, dir, "direction", s3)
            .await
            .is_err(),
        "5 à 8 jours après la première"
    );
    ent.seance_fin_for_actor(etab, dir, "direction", s3, true)
        .await
        .unwrap();
    assert!(
        ent.seance_creer_for_actor(etab, dir, "direction", creer(31, Some(s3)))
            .await
            .is_err(),
        "séance jamais convoquée"
    );
    let s4 = ent
        .seance_creer_for_actor(etab, dir, "direction", creer(25, Some(s2)))
        .await
        .unwrap()
        .id;
    let d = ent
        .seance_detail_for_actor(etab, dir, "direction", s4)
        .await
        .unwrap();
    assert_eq!((d.points.len(), d.quorum_atteint), (2, Some(true)));
    ent.seance_convoquer_for_actor(etab, dir, "direction", s4)
        .await
        .unwrap();
    ent.seance_ouvrir_for_actor(etab, dir, "direction", s4)
        .await
        .unwrap();

    // Dossier de séance : une pièce annoncée sans fichier bloque la convocation.
    // Un membre a un compte : il verra le procès-verbal quand on le diffusera.
    sqlx::query(
        "UPDATE ent_personne SET user_id = NULL WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(cast.prof.user_id)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("UPDATE ent_personne SET user_id = $1 WHERE id = $2")
        .bind(cast.prof.user_id)
        .bind(p[0])
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let s5 = ent
        .seance_creer_for_actor(etab, dir, "direction", creer(50, None))
        .await
        .unwrap()
        .id;
    ent.seance_point_ajouter_for_actor(
        etab,
        dir,
        "direction",
        s5,
        AjouterPoint {
            nature: "vote".into(),
            objet_type: Some("libre".into()),
            projet_texte: Some("Texte de départ".into()),
            ..point()
        },
    )
    .await
    .unwrap();
    assert!(ent
        .seance_piece_ajouter_for_actor(
            etab,
            dir,
            "direction",
            s5,
            "Budget",
            true,
            Some(("x.exe".into(), b"MZ\x90\0".to_vec()))
        )
        .await
        .is_err());
    assert!(
        ent.seance_detail_for_actor(etab, dir, "direction", s5)
            .await
            .unwrap()
            .pieces
            .is_empty(),
        "un fichier refusé n'annonce pas de pièce"
    );
    let piece = ent
        .seance_piece_ajouter_for_actor(etab, dir, "direction", s5, "Budget", true, None)
        .await
        .unwrap();
    assert!(
        ent.seance_convoquer_for_actor(etab, dir, "direction", s5)
            .await
            .is_err(),
        "pièce annoncée manquante"
    );
    assert!(
        ent.seance_piece_fournir_for_actor(
            etab,
            dir,
            "direction",
            piece,
            "x.exe",
            b"MZ\x90\0".to_vec()
        )
        .await
        .is_err(),
        "type refusé"
    );
    let pdf = b"%PDF-1.4\n1 0 obj<<>>endobj\ntrailer<<>>\n%%EOF\n".to_vec();
    ent.seance_piece_fournir_for_actor(etab, dir, "direction", piece, "budget.pdf", pdf.clone())
        .await
        .unwrap();
    assert!(
        ent.seance_piece_fournir_for_actor(etab, dir, "direction", piece, "budget.pdf", pdf)
            .await
            .is_err(),
        "déjà fournie"
    );
    ent.seance_convoquer_for_actor(etab, dir, "direction", s5)
        .await
        .unwrap();
    assert!(
        ent.seance_piece_lien_for_actor(etab, cast.compta.user_id, "compta", piece)
            .await
            .is_err(),
        "ni droit ni siège"
    );

    // Secrétaire, arrivées et départs, amendement.
    let membres = ent
        .seance_detail_for_actor(etab, dir, "direction", s5)
        .await
        .unwrap()
        .membres;
    ent.seance_secretaire_for_actor(etab, dir, "direction", s5, Some(membres[0].mandat_id))
        .await
        .unwrap();
    let presences = membres
        .iter()
        .map(|m| Presence {
            mandat_id: m.mandat_id,
            statut: "present".into(),
            represente_par: None,
        })
        .collect();
    ent.seance_presences_for_actor(etab, dir, "direction", s5, presences)
        .await
        .unwrap();
    assert!(
        ent.seance_mouvement_for_actor(etab, dir, "direction", s5, membres[0].mandat_id, true)
            .await
            .is_err(),
        "pas encore ouverte"
    );
    ent.seance_ouvrir_for_actor(etab, dir, "direction", s5)
        .await
        .unwrap();
    let avant = ent
        .seance_detail_for_actor(etab, dir, "direction", s5)
        .await
        .unwrap()
        .comptes;
    let titulaire = membres
        .iter()
        .find(|m| m.voix == "deliberative")
        .unwrap()
        .mandat_id;
    ent.seance_mouvement_for_actor(etab, dir, "direction", s5, titulaire, true)
        .await
        .unwrap();
    assert!(
        ent.seance_mouvement_for_actor(etab, dir, "direction", s5, titulaire, true)
            .await
            .is_err(),
        "déjà parti"
    );
    assert!(
        ent.seance_detail_for_actor(etab, dir, "direction", s5)
            .await
            .unwrap()
            .comptes
            <= avant
    );
    // Renvoyer la feuille de présence ne fait pas revenir un membre reparti ; le noter absent efface son départ.
    let feuille = |statut: &str| {
        vec![Presence {
            mandat_id: titulaire,
            statut: statut.into(),
            represente_par: None,
        }]
    };
    let parti = |d: crate::seances_instances::SeanceDetail| {
        d.membres
            .into_iter()
            .find(|m| m.mandat_id == titulaire)
            .unwrap()
            .parti_a
            .is_some()
    };
    ent.seance_presences_for_actor(etab, dir, "direction", s5, feuille("present"))
        .await
        .unwrap();
    assert!(parti(
        ent.seance_detail_for_actor(etab, dir, "direction", s5)
            .await
            .unwrap()
    ));
    ent.seance_presences_for_actor(etab, dir, "direction", s5, feuille("absent"))
        .await
        .unwrap();
    assert!(!parti(
        ent.seance_detail_for_actor(etab, dir, "direction", s5)
            .await
            .unwrap()
    ));
    ent.seance_mouvement_for_actor(etab, dir, "direction", s5, titulaire, false)
        .await
        .unwrap();
    let pid = ent
        .seance_detail_for_actor(etab, dir, "direction", s5)
        .await
        .unwrap()
        .points[0]
        .id;
    ent.seance_point_amender_for_actor(etab, dir, "direction", pid, "Texte amendé")
        .await
        .unwrap();
    let delib = ent
        .seance_voter_for_actor(
            etab,
            dir,
            "direction",
            pid,
            Voter {
                secret: false,
                pour: 1,
                contre: 0,
                abstentions: 0,
                refus: 0,
                preponderante_pour: false,
                texte: None,
                nominative: false,
                portee: None,
            },
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(delib.texte, "Texte amendé");
    assert!(
        ent.seance_point_amender_for_actor(etab, dir, "direction", pid, "encore")
            .await
            .is_err(),
        "déjà voté"
    );
    ent.seance_fin_for_actor(etab, dir, "direction", s5, false)
        .await
        .unwrap();

    // PV : les membres ne le voient qu'une fois diffusé.
    let pv = ent
        .seance_pv_for_actor(etab, dir, "direction", s5, None)
        .await
        .unwrap();
    assert!(
        pv.contains("Secrétaire de séance") && pv.contains("arrivée à"),
        "{pv}"
    );
    let vu = |l: Vec<crate::seances_instances::SeanceDetail>| {
        l.into_iter()
            .find(|x| x.seance.id == s5)
            .map(|x| x.pv_texte)
    };
    let avant = vu(ent
        .mes_seances_for_actor(etab, cast.prof.user_id)
        .await
        .unwrap())
    .expect("membre");
    assert!(avant.is_none());
    assert!(
        ent.seance_pv_diffuser_for_actor(etab, dir, "direction", s5)
            .await
            .unwrap()
            >= 1
    );
    assert!(
        ent.seance_pv_diffuser_for_actor(etab, dir, "direction", s5)
            .await
            .is_err(),
        "une seule fois"
    );
    assert!(vu(ent
        .mes_seances_for_actor(etab, cast.prof.user_id)
        .await
        .unwrap())
    .unwrap()
    .is_some());
}

/// 0 h 30 à Paris ce jour-là, en temps universel.
fn minuit_trente_paris(jour: NaiveDate) -> chrono::DateTime<chrono::Utc> {
    let minuit = jour.and_time(NaiveTime::MIN).and_utc();
    let decalage = if domain_eleve::horloge::date_paris(minuit - Duration::hours(2)) == jour {
        2
    } else {
        1
    };
    minuit - Duration::hours(decalage) + Duration::minutes(30)
}
