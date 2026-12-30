//! Socle 51, lot PBA12-M1 : taxe d'apprentissage et conseil de perfectionnement du CFA partenaire.
//! Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::instances_dem0::{AjouterSiege, CreerInstance, SaisirMandat};
use crate::postbac_pba12::NouveauVersement;
use crate::postbac_pba2::{NouveauCfa, NouvelleUnite};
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

fn campagne_libre() -> i16 {
    2030 + (Uuid::new_v4().as_u128() % 60) as i16
}

async fn personne(ent: &PgEnt, etab: Uuid, nom: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, email) VALUES ($1,$2,$3,'Paul','p@exemple.test')")
        .bind(id)
        .bind(etab)
        .bind(nom)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_agent (id, etablissement_id, personne_id, source) VALUES ($1, $2, $3, 'saisie')")
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    id
}

fn versement(campagne: i16, centimes: i64) -> NouveauVersement {
    NouveauVersement {
        campagne,
        verseur_libelle: "Entreprise Martin SAS".into(),
        verseur_siret: Some(siret_valide()),
        unite_id: None,
        montant_centimes: centimes,
        annonce_le: aujourdhui(),
        reference: Some(format!(
            "SOLTEA-{}",
            &Uuid::new_v4().simple().to_string()[..8]
        )),
    }
}

#[tokio::test]
async fn taxe_habilitation_versements_et_ecart() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["postbac.unites"]).await;
    let c = campagne_libre();

    // Droits : sans droit de catalogue, rien.
    assert!(matches!(
        ent.taxe_habilitations(etab, cast.parent_lea.user_id, "parent")
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.taxe_habilitation_ouvrir(etab, cast.parent_lea.user_id, "parent", c)
            .await,
        Err(EntDbError::Forbidden)
    ));

    // Pas de versement sans campagne ouverte ; campagne hors bornes refusée ; ouverture une seule fois.
    assert!(ent
        .taxe_versement_annoncer(etab, dir, "direction", &versement(c, 100_000))
        .await
        .is_err());
    assert!(ent
        .taxe_habilitation_ouvrir(etab, dir, "direction", 1999)
        .await
        .is_err());
    ent.taxe_habilitation_ouvrir(etab, dir, "direction", c)
        .await
        .unwrap();
    assert!(
        ent.taxe_habilitation_ouvrir(etab, dir, "direction", c)
            .await
            .is_err(),
        "campagne déjà ouverte"
    );

    // Une décision exige un dépôt ; un dépôt ne se refait pas ; une décision est définitive.
    assert!(
        ent.taxe_habilitation_decider(etab, dir, "direction", c, true, aujourdhui())
            .await
            .is_err(),
        "pas de décision sans dépôt"
    );
    let d = aujourdhui() - Duration::days(10);
    ent.taxe_habilitation_deposer(
        etab,
        dir,
        "direction",
        c,
        d,
        Some("SOLTEA-2030".into()),
        None,
    )
    .await
    .unwrap();
    assert!(
        ent.taxe_habilitation_deposer(etab, dir, "direction", c, d, None, None)
            .await
            .is_err(),
        "dépôt déjà enregistré"
    );
    assert!(
        ent.taxe_habilitation_decider(etab, dir, "direction", c, true, d - Duration::days(1))
            .await
            .is_err(),
        "décision avant le dépôt"
    );
    ent.taxe_habilitation_decider(etab, dir, "direction", c, true, aujourdhui())
        .await
        .unwrap();
    assert!(
        ent.taxe_habilitation_decider(etab, dir, "direction", c, false, aujourdhui())
            .await
            .is_err(),
        "décision définitive"
    );
    let h = ent
        .taxe_habilitations(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(
        h.iter().find(|x| x.campagne == c).unwrap().statut,
        "habilitee"
    );
    assert!(sqlx::query("DELETE FROM ent_taxe_apprentissage_habilitation WHERE etablissement_id = $1 AND campagne = $2")
        .bind(etab)
        .bind(c)
        .execute(ent.pool_verif())
        .await
        .is_err());

    // Versements : validations de la saisie.
    let mut v = versement(c, 0);
    assert!(
        ent.taxe_versement_annoncer(etab, dir, "direction", &v)
            .await
            .is_err(),
        "montant nul"
    );
    v.montant_centimes = 100_000;
    v.verseur_siret = Some("12345678901234".into());
    assert!(
        ent.taxe_versement_annoncer(etab, dir, "direction", &v)
            .await
            .is_err(),
        "SIRET à clé invalide"
    );
    v.verseur_siret = None;
    v.verseur_libelle = "  ".into();
    assert!(
        ent.taxe_versement_annoncer(etab, dir, "direction", &v)
            .await
            .is_err(),
        "verseur vide"
    );

    // Deux versements, un reçu avec écart, un en attente.
    let a = ent
        .taxe_versement_annoncer(etab, dir, "direction", &versement(c, 100_000))
        .await
        .unwrap();
    let b = ent
        .taxe_versement_annoncer(etab, dir, "direction", &versement(c, 50_000))
        .await
        .unwrap();
    assert!(
        ent.taxe_versement_recevoir(
            etab,
            dir,
            "direction",
            a,
            aujourdhui() - Duration::days(400),
            90_000
        )
        .await
        .is_err(),
        "réception avant l'annonce"
    );
    assert!(ent
        .taxe_versement_recevoir(etab, dir, "direction", a, aujourdhui(), 0)
        .await
        .is_err());
    ent.taxe_versement_recevoir(etab, dir, "direction", a, aujourdhui(), 90_000)
        .await
        .unwrap();
    assert!(
        ent.taxe_versement_recevoir(etab, dir, "direction", a, aujourdhui(), 100_000)
            .await
            .is_err(),
        "réception posée une seule fois"
    );
    assert!(ent
        .taxe_versement_recevoir(etab, dir, "direction", Uuid::new_v4(), aujourdhui(), 1)
        .await
        .is_err());
    let liste = ent
        .taxe_versements(etab, dir, "direction", c)
        .await
        .unwrap();
    assert_eq!(liste.len(), 2);
    assert_eq!(
        liste.iter().find(|x| x.id == a).unwrap().ecart_centimes(),
        Some(-10_000)
    );
    assert_eq!(
        liste.iter().find(|x| x.id == b).unwrap().ecart_centimes(),
        None
    );
    let bilan = ent.taxe_bilan(etab, dir, "direction", c).await.unwrap();
    assert_eq!(
        (
            bilan.annonce_centimes,
            bilan.annonce_recus_centimes,
            bilan.recu_centimes
        ),
        (150_000, 100_000, 90_000)
    );
    assert_eq!((bilan.en_attente, bilan.en_attente_centimes), (1, 50_000));

    // Un même versement (verseur et référence) ne s'annonce pas deux fois.
    let mut doublon = versement(c, 50_000);
    doublon.reference = liste.iter().find(|x| x.id == a).unwrap().reference.clone();
    doublon.verseur_libelle = "entreprise martin sas".into();
    assert!(
        ent.taxe_versement_annoncer(etab, dir, "direction", &doublon)
            .await
            .is_err(),
        "doublon refusé"
    );

    // Le versement annoncé ne se réécrit pas et ne se supprime pas.
    assert!(sqlx::query(
        "UPDATE ent_taxe_apprentissage_versement SET montant_annonce_centimes = 1 WHERE id = $1"
    )
    .bind(b)
    .execute(ent.pool_verif())
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_taxe_apprentissage_versement WHERE id = $1")
            .bind(b)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    // Campagne refusée : plus de versement à annoncer.
    let c2 = c + 1;
    ent.taxe_habilitation_ouvrir(etab, dir, "direction", c2)
        .await
        .unwrap();
    ent.taxe_habilitation_deposer(etab, dir, "direction", c2, d, None, None)
        .await
        .unwrap();
    ent.taxe_habilitation_decider(etab, dir, "direction", c2, false, aujourdhui())
        .await
        .unwrap();
    assert!(ent
        .taxe_versement_annoncer(etab, dir, "direction", &versement(c2, 1_000))
        .await
        .is_err());
}

#[tokio::test]
async fn conseil_de_perfectionnement_du_cfa_partenaire() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["postbac.unites"]).await;
    let cfa = ent
        .cfa_declarer(
            etab,
            dir,
            "direction",
            &NouveauCfa {
                raison_sociale: "CFA du Nord".into(),
                siret: siret_valide(),
                uai: None,
                contact_nom: None,
                contact_courriel: None,
            },
        )
        .await
        .unwrap();
    let cfa_sans_ufa = ent
        .cfa_declarer(
            etab,
            dir,
            "direction",
            &NouveauCfa {
                raison_sociale: "CFA isolé".into(),
                siret: siret_valide(),
                uai: None,
                contact_nom: None,
                contact_courriel: None,
            },
        )
        .await
        .unwrap();
    ent.unite_creer(
        etab,
        dir,
        "direction",
        &NouvelleUnite {
            nature: "ufa".into(),
            code: format!(
                "U{}",
                Uuid::new_v4().simple().to_string()[..8].to_uppercase()
            ),
            libelle: "UFA BTS".into(),
            formation_code: None,
            modele: None,
            cfa_partenaire_id: Some(cfa),
            numero_declaration_activite: None,
            du: aujourdhui() - Duration::days(30),
        },
    )
    .await
    .unwrap();

    assert!(matches!(
        ent.perfectionnement_reunions(etab, cast.parent_lea.user_id, "parent", None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let le = aujourdhui() + Duration::days(20);
    assert!(
        ent.perfectionnement_reunion_creer(etab, dir, "direction", cfa_sans_ufa, le, "Bilan", None)
            .await
            .is_err(),
        "CFA sans UFA partenaire"
    );
    assert!(ent
        .perfectionnement_reunion_creer(etab, dir, "direction", Uuid::new_v4(), le, "Bilan", None)
        .await
        .is_err());
    assert!(
        ent.perfectionnement_reunion_creer(etab, dir, "direction", cfa, le, "   ", None)
            .await
            .is_err(),
        "objet vide"
    );
    let r = ent
        .perfectionnement_reunion_creer(etab, dir, "direction", cfa, le, "Bilan de l'année", None)
        .await
        .unwrap();

    let p1 = personne(&ent, etab, "Durand").await;
    let p2 = personne(&ent, etab, "Bernard").await;
    assert!(
        ent.perfectionnement_convoquer_instance(etab, dir, "direction", r, "autre")
            .await
            .is_err(),
        "réunion sans instance"
    );
    assert!(
        ent.perfectionnement_reunion_creer(
            etab,
            dir,
            "direction",
            cfa,
            le,
            "Avec instance",
            Some(Uuid::new_v4())
        )
        .await
        .is_err(),
        "instance inconnue"
    );
    assert!(
        ent.perfectionnement_convoquer(etab, dir, "direction", r, p1, "invité")
            .await
            .is_err(),
        "qualité inconnue"
    );
    assert!(
        ent.perfectionnement_convoquer(etab, dir, "direction", r, Uuid::new_v4(), "enseignant")
            .await
            .is_err(),
        "personne inconnue"
    );
    // R-PBA38 : la personne qui représente un élève n'est pas convocable.
    let eleve = ent
        .create_eleve(domain_eleve::CreateEleve {
            etablissement_id: etab,
            nom: "Eleve".into(),
            prenom: "Test".into(),
            ine: None,
            sexe: Some("M".into()),
            date_naissance: Some(aujourdhui() - Duration::days(365 * 19)),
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
        .id;
    let p_eleve = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_personne (id, etablissement_id, nom, eleve_id) VALUES ($1,$2,'Majeur',$3)",
    )
    .bind(p_eleve)
    .bind(etab)
    .bind(eleve)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(
        ent.perfectionnement_convoquer(etab, dir, "direction", r, p_eleve, "autre")
            .await
            .is_err(),
        "un apprenant n'est pas convocable"
    );
    ent.perfectionnement_convoquer(etab, dir, "direction", r, p1, "representant_ufa")
        .await
        .unwrap();
    ent.perfectionnement_convoquer(etab, dir, "direction", r, p2, "enseignant")
        .await
        .unwrap();
    assert!(
        ent.perfectionnement_convoquer(etab, dir, "direction", r, p1, "enseignant")
            .await
            .is_err(),
        "déjà convoquée"
    );
    assert!(
        ent.perfectionnement_presence(etab, dir, "direction", r, p1, "convoque")
            .await
            .is_err(),
        "valeur de présence inconnue"
    );
    ent.perfectionnement_presence(etab, dir, "direction", r, p1, "present")
        .await
        .unwrap();
    ent.perfectionnement_presence(etab, dir, "direction", r, p2, "excuse")
        .await
        .unwrap();
    assert!(ent
        .perfectionnement_presence(etab, dir, "direction", r, Uuid::new_v4(), "present")
        .await
        .is_err());

    ent.perfectionnement_reunion_completer(
        etab,
        dir,
        "direction",
        r,
        "Bilan et orientations",
        Some(Uuid::new_v4()),
    )
    .await
    .unwrap();
    let l = ent
        .perfectionnement_reunions(etab, dir, "direction", Some(cfa))
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!((l[0].participants, l[0].presents), (2, 1));
    assert!(l[0].compte_rendu_objet_id.is_some());
    assert_eq!(l[0].objet, "Bilan et orientations");
    let ps = ent
        .perfectionnement_participants(etab, dir, "direction", r)
        .await
        .unwrap();
    assert_eq!(
        ps.iter().map(|p| p.nom.as_str()).collect::<Vec<_>>(),
        ["Bernard", "Durand"]
    );

    // Annulation : une fois, puis plus rien ne change ; la date et le CFA ne se réécrivent pas ; rien ne se supprime.
    ent.perfectionnement_reunion_annuler(etab, dir, "direction", r, aujourdhui())
        .await
        .unwrap();
    assert!(ent
        .perfectionnement_reunion_annuler(etab, dir, "direction", r, aujourdhui())
        .await
        .is_err());
    assert!(ent
        .perfectionnement_convoquer(
            etab,
            dir,
            "direction",
            r,
            personne(&ent, etab, "Petit").await,
            "autre"
        )
        .await
        .is_err());
    assert!(ent
        .perfectionnement_presence(etab, dir, "direction", r, p1, "absent")
        .await
        .is_err());
    assert!(ent
        .perfectionnement_reunion_completer(etab, dir, "direction", r, "x", None)
        .await
        .is_err());
    assert!(sqlx::query(
        "UPDATE ent_perfectionnement_reunion SET reunion_le = reunion_le + 1 WHERE id = $1"
    )
    .bind(r)
    .execute(ent.pool_verif())
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_perfectionnement_reunion WHERE id = $1")
            .bind(r)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn reunion_rattachee_a_une_instance_du_socle_46() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["postbac.unites"]).await;
    let annee = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin) VALUES ($1, $2, $3, DATE '2026-09-01', DATE '2027-08-31')")
        .bind(annee)
        .bind(etab)
        .bind(format!("PBA12-{annee}"))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let instance = ent
        .instance_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerInstance {
                type_code: None,
                libelle: Some("Conseil de perfectionnement".into()),
                annee_id: annee,
                du: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
                au: None,
            },
        )
        .await
        .unwrap();
    let mut sieges = Vec::new();
    for _ in 0..3 {
        sieges.push(
            ent.instance_siege_ajouter_for_actor(
                etab,
                dir,
                "direction",
                instance.id,
                AjouterSiege {
                    college_code: None,
                    qualite: None,
                    titulaire_siege_id: None,
                    voix: None,
                    libelle: None,
                },
            )
            .await
            .unwrap(),
        );
    }
    let membre_a = personne(&ent, etab, "Membre A").await;
    let membre_b = personne(&ent, etab, "Membre B").await;
    // Une personne qui représente un élève siège à l'instance mais n'est jamais convoquée ici (R-PBA38).
    let eleve = cast.eleve_lea_id;
    let p_eleve = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, eleve_id) VALUES ($1,$2,'Delegue',$3) ON CONFLICT DO NOTHING")
        .bind(p_eleve)
        .bind(etab)
        .bind(eleve)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let (p_eleve,): (Uuid,) =
        sqlx::query_as("SELECT id FROM ent_personne WHERE etablissement_id = $1 AND eleve_id = $2")
            .bind(etab)
            .bind(eleve)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    for (siege, p) in sieges.iter().zip([membre_a, membre_b, p_eleve]) {
        ent.mandat_saisir_for_actor(
            etab,
            dir,
            "direction",
            SaisirMandat {
                siege_id: siege.id,
                personne_id: p,
                fondement: "designation".into(),
                du: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
                au_prevu: None,
                designant: Some("Direction".into()),
                piece_id: None,
            },
        )
        .await
        .unwrap();
    }

    let cfa = ent
        .cfa_declarer(
            etab,
            dir,
            "direction",
            &NouveauCfa {
                raison_sociale: "CFA Est".into(),
                siret: siret_valide(),
                uai: None,
                contact_nom: None,
                contact_courriel: None,
            },
        )
        .await
        .unwrap();
    ent.unite_creer(
        etab,
        dir,
        "direction",
        &NouvelleUnite {
            nature: "ufa".into(),
            code: format!(
                "U{}",
                Uuid::new_v4().simple().to_string()[..8].to_uppercase()
            ),
            libelle: "UFA".into(),
            formation_code: None,
            modele: None,
            cfa_partenaire_id: Some(cfa),
            numero_declaration_activite: None,
            du: aujourdhui() - Duration::days(30),
        },
    )
    .await
    .unwrap();
    let r = ent
        .perfectionnement_reunion_creer(
            etab,
            dir,
            "direction",
            cfa,
            aujourdhui() + Duration::days(15),
            "Bilan",
            Some(instance.id),
        )
        .await
        .unwrap();
    assert!(matches!(
        ent.perfectionnement_convoquer_instance(
            etab,
            cast.parent_lea.user_id,
            "parent",
            r,
            "autre"
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .perfectionnement_convoquer_instance(etab, dir, "direction", r, "invité")
        .await
        .is_err());
    assert_eq!(
        ent.perfectionnement_convoquer_instance(etab, dir, "direction", r, "autre")
            .await
            .unwrap(),
        (2, 1),
        "deux membres convoqués, le délégué élève ignoré"
    );
    assert_eq!(
        ent.perfectionnement_convoquer_instance(etab, dir, "direction", r, "autre")
            .await
            .unwrap(),
        (0, 3),
        "rejeu : plus rien à convoquer"
    );
    let ps = ent
        .perfectionnement_participants(etab, dir, "direction", r)
        .await
        .unwrap();
    assert_eq!(ps.len(), 2);
    assert!(ps.iter().all(|p| p.presence == "convoque"));
    let l = ent
        .perfectionnement_reunions(etab, dir, "direction", Some(cfa))
        .await
        .unwrap();
    assert_eq!(l[0].instance_id, Some(instance.id));
    // Le rattachement ne se réécrit pas.
    assert!(sqlx::query(
        "UPDATE ent_perfectionnement_reunion SET instance_id = NULL WHERE id = $1"
    )
    .bind(r)
    .execute(ent.pool_verif())
    .await
    .is_err());
}
