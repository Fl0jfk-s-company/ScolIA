//! Socle 42, lots V11 (pièces du bilan pédagogique, migration 7419), V13 (prestataires partagés avec la comptabilité, 7420) et
//! V15 (catégories de conservation `autorisations_parentales` et `dossier`, 7418), contre la base locale de test.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**. Aucun test ne dépend de l'heure : les années scolaires sont
//! posées relativement au jour de l'établissement.

use crate::tests_voyages_v0a::{est_forbidden, est_refus, Cadre};
use crate::tests_voyages_v0d::png;
use crate::tests_voyages_v2a::suivi;
use crate::voyages_bilan_pieces::{BilanPieceSaisie, PIECES_MAX, TAILLE_MAX};
use crate::voyages_prestataires_repo::PrestataireSaisie;
use chrono::{DateTime, NaiveDate, TimeZone, Utc};
use ent_auth::Role;
use ent_types::comptabilite::{CreerEntiteBody, OuvrirExerciceBody};
use ent_types::comptabilite_achats::CreerFournisseurBody;
use uuid::Uuid;

const PDF: &[u8] =
    b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>\nendobj\ntrailer\n<< /Root 1 0 R >>\n%%EOF\n";

// ───────────────────────── Aides ─────────────────────────

fn t(j: u32, h: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, j, h, 0, 0).unwrap()
}

/// Droits fins d'établissement donnés à un compte par un rôle de test (comme les tests de la comptabilité).
async fn donner(c: &Cadre, user: Uuid, droits: &[&str]) {
    let role = Uuid::new_v4();
    let pool = c.ent.pool_verif();
    sqlx::query("INSERT INTO ent_role (id, etablissement_id, nom) VALUES ($1, $2, $3)")
        .bind(role)
        .bind(c.etab)
        .bind(format!("v13-{}", &role.simple().to_string()[..12]))
        .execute(pool)
        .await
        .unwrap();
    for d in droits {
        sqlx::query("INSERT INTO ent_role_droit (role_id, etablissement_id, action, portee) VALUES ($1, $2, $3, 'etablissement')")
            .bind(role)
            .bind(c.etab)
            .bind(*d)
            .execute(pool)
            .await
            .unwrap();
    }
    sqlx::query("INSERT INTO ent_role_attribution (role_id, etablissement_id, user_id, debut) VALUES ($1, $2, $3, '2026-01-01')")
        .bind(role)
        .bind(c.etab)
        .bind(user)
        .execute(pool)
        .await
        .unwrap();
}

/// Pose à la sortie une année scolaire terminée depuis `jours` jours (jour de l'établissement) et la déclare `close`.
async fn terminee_depuis(c: &Cadre, sortie: Uuid, jours: i32) {
    let annee = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin)
         VALUES ($1, $2, $3, ent_aujourdhui_etab($2) - $4::int - 300, ent_aujourdhui_etab($2) - $4::int)",
    )
    .bind(annee)
    .bind(c.etab)
    .bind(format!("T{}", &annee.simple().to_string()[..8]))
    .bind(jours)
    .execute(c.ent.pool_verif())
    .await
    .unwrap();
    sqlx::query("UPDATE ent_sortie SET annee_id = $3, etat = 'close' WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(sortie)
        .bind(annee)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
}

async fn objet(c: &Cadre) -> String {
    let cle = format!("{}/test/{}.pdf", c.etab, Uuid::new_v4());
    sqlx::query("INSERT INTO ent_objet (id, etablissement_id, cle_objet, taille, sha256) VALUES ($1,$2,$3,10,$4)")
        .bind(Uuid::new_v4())
        .bind(c.etab)
        .bind(&cle)
        .bind("a".repeat(64))
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    cle
}

async fn objet_supprime(c: &Cadre, cle: &str) -> bool {
    sqlx::query_scalar("SELECT supprime_le IS NOT NULL FROM ent_objet WHERE etablissement_id = $1 AND cle_objet = $2")
        .bind(c.etab)
        .bind(cle)
        .fetch_one(c.ent.pool_verif())
        .await
        .unwrap()
}

async fn nb_traces(c: &Cadre, categorie: &str) -> i64 {
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_sortie_purge WHERE etablissement_id = $1 AND categorie = $2",
    )
    .bind(c.etab)
    .bind(categorie)
    .fetch_one(c.ent.pool_verif())
    .await
    .unwrap()
}

// ───────────────────────── V15 : autorisations parentales ─────────────────────────

/// Les scans de coupons signés partent `durée` jours après la fin de l'année scolaire (sortie terminée) ; les faits d'exigence,
/// en ajout seul, restent comme trace ; un second passage ne fait rien.
#[tokio::test]
async fn autorisations_parentales_scan_detruit_trace_gardee() {
    let Some(x) = suivi().await else { return };
    let c = &x.c;
    let personne = crate::tests_voyages_v0a::personne_de(&c.ent, c.etab, x.parent_a).await;
    let cle = objet(c).await;
    let exigence: Uuid = sqlx::query_scalar(
        "INSERT INTO ent_sortie_exigence (id, etablissement_id, sortie_id, participant_id, code, etat)
         VALUES ($1,$2,$3,$4,'autorisation_participation','remplie')
         ON CONFLICT (participant_id, code) DO UPDATE SET etat = ent_sortie_exigence.etat RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(c.etab)
    .bind(x.s.id)
    .bind(x.p0)
    .fetch_one(c.ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_sortie_exigence_fait
             (id, etablissement_id, exigence_id, type, decision, signataire_personne_id, signee_le, acteur_user_id,
              scan_cle_objet, scan_nom, scan_mime, scan_taille, scan_sha256)
         VALUES ($1,$2,$3,'guichet','accepte',$4, ent_aujourdhui_etab($2),$5,$6,'coupon.pdf','application/pdf',10,$7)",
    )
    .bind(Uuid::new_v4())
    .bind(c.etab)
    .bind(exigence)
    .bind(personne)
    .bind(c.sec)
    .bind(&cle)
    .bind("b".repeat(64))
    .execute(c.ent.pool_verif())
    .await
    .unwrap();
    let regles = c.ent.voyage_conservation_regles(&x.dir()).await.unwrap();
    assert!(
        regles
            .iter()
            .find(|r| r.categorie == "autorisations_parentales")
            .unwrap()
            .purge_ici
    );
    assert!(
        regles
            .iter()
            .find(|r| r.categorie == "dossier")
            .unwrap()
            .purge_ici
    );
    assert!(
        !regles
            .iter()
            .find(|r| r.categorie == "fiches_hors_ligne")
            .unwrap()
            .purge_ici,
        "aucun contenu stocké : rien à purger ici"
    );
    // Sortie non terminée : rien.
    assert_eq!(c.ent.voyages_conservation_passage(c.etab).await.unwrap(), 0);
    assert!(!objet_supprime(c, &cle).await);
    // Année terminée depuis 300 jours : la durée de 365 jours n'est pas atteinte.
    terminee_depuis(c, x.s.id, 300).await;
    assert_eq!(c.ent.voyages_conservation_passage(c.etab).await.unwrap(), 0);
    assert!(!objet_supprime(c, &cle).await);
    // Terminée depuis 400 jours : le scan part.
    terminee_depuis(c, x.s.id, 400).await;
    let ech = c.ent.voyage_conservation_echeances(&x.dir()).await.unwrap();
    assert_eq!(
        ech.iter()
            .find(|e| e.categorie == "autorisations_parentales")
            .unwrap()
            .a_purger,
        1
    );
    assert_eq!(c.ent.voyages_conservation_passage(c.etab).await.unwrap(), 1);
    assert!(objet_supprime(c, &cle).await);
    // La preuve reste : le fait signé (qui, quand, décision) est toujours là, en ajout seul.
    let faits: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_sortie_exigence_fait WHERE etablissement_id = $1 AND exigence_id = $2 AND decision = 'accepte'")
        .bind(c.etab)
        .bind(exigence)
        .fetch_one(c.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(faits, 1);
    let (nb, objets, auteur): (i32, i32, Option<Uuid>) = sqlx::query_as(
        "SELECT nb_lignes, nb_objets, fait_par_user_id FROM ent_sortie_purge WHERE etablissement_id = $1 AND categorie = 'autorisations_parentales'",
    )
    .bind(c.etab)
    .fetch_one(c.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((nb, objets, auteur), (1, 1, None));
    assert_eq!(c.ent.voyages_conservation_passage(c.etab).await.unwrap(), 0);
    assert_eq!(nb_traces(c, "autorisations_parentales").await, 1);
}

// ───────────────────────── V15 : dossier ─────────────────────────

/// 5 ans après la fin de l'année scolaire : fichiers nominatifs et pièces du bilan détruits ; les documents comptables restent.
#[tokio::test]
async fn dossier_fichiers_nominatifs_et_pieces_du_bilan_purges_pas_les_pieces_comptables() {
    let Some(x) = suivi().await else { return };
    let c = &x.c;
    let (liste, devis) = (objet(c).await, objet(c).await);
    for (type_, cle) in [("liste_nominative", &liste), ("devis", &devis)] {
        sqlx::query(
            "INSERT INTO ent_sortie_document (id, etablissement_id, sortie_id, type, cle_objet, nom, taille, sha256)
             VALUES ($1,$2,$3,$4,$5,'doc.pdf',10,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(c.etab)
        .bind(x.s.id)
        .bind(type_)
        .bind(cle)
        .bind("c".repeat(64))
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    }
    // Deux pièces du bilan : une active (marquant un élève), une déjà retirée (son fichier est déjà détruit).
    let (active, retiree) = (objet(c).await, objet(c).await);
    for (cle, retire) in [(&active, false), (&retiree, true)] {
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_sortie_bilan_piece (id, etablissement_id, sortie_id, cle_objet, nom, mime, taille, sha256, depose_par_user_id, retire_le, retire_par_user_id)
             VALUES ($1,$2,$3,$4,'p.pdf','application/pdf',10,$5,$6, CASE WHEN $7 THEN now() END, CASE WHEN $7 THEN $6 END)",
        )
        .bind(id)
        .bind(c.etab)
        .bind(x.s.id)
        .bind(cle)
        .bind("d".repeat(64))
        .bind(c.prof)
        .bind(retire)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
        if !retire {
            sqlx::query("INSERT INTO ent_sortie_bilan_piece_eleve (id, etablissement_id, piece_id, eleve_id) VALUES ($1,$2,$3,$4)")
                .bind(Uuid::new_v4())
                .bind(c.etab)
                .bind(id)
                .bind(c.eleves[0])
                .execute(c.ent.pool_verif())
                .await
                .unwrap();
        }
    }
    // Terminée depuis 1 000 jours : la durée de 1 826 jours n'est pas atteinte.
    terminee_depuis(c, x.s.id, 1000).await;
    assert_eq!(c.ent.voyages_conservation_passage(c.etab).await.unwrap(), 0);
    assert!(!objet_supprime(c, &liste).await && !objet_supprime(c, &active).await);
    // Terminée depuis 2 000 jours : liste nominative (1) et deux pièces du bilan (2).
    terminee_depuis(c, x.s.id, 2000).await;
    let ech = c.ent.voyage_conservation_echeances(&x.dir()).await.unwrap();
    assert_eq!(
        ech.iter()
            .find(|e| e.categorie == "dossier")
            .unwrap()
            .a_purger,
        3
    );
    assert_eq!(c.ent.voyages_conservation_passage(c.etab).await.unwrap(), 3);
    assert!(objet_supprime(c, &liste).await);
    assert!(objet_supprime(c, &active).await);
    assert!(
        !objet_supprime(c, &devis).await,
        "les pièces comptables ne sont jamais touchées"
    );
    let restantes: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_sortie_bilan_piece WHERE etablissement_id = $1 AND sortie_id = $2")
        .bind(c.etab)
        .bind(x.s.id)
        .fetch_one(c.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(restantes, 0);
    let marques: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_sortie_bilan_piece_eleve WHERE etablissement_id = $1",
    )
    .bind(c.etab)
    .fetch_one(c.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(marques, 0);
    assert_eq!(nb_traces(c, "dossier").await, 1);
    assert_eq!(c.ent.voyages_conservation_passage(c.etab).await.unwrap(), 0);
    assert_eq!(nb_traces(c, "dossier").await, 1);
}

// ───────────────────────── V11 : pièces du bilan ─────────────────────────

fn saisie(nom: &str, contenu: Vec<u8>, eleves: Vec<Uuid>, aucun: bool) -> BilanPieceSaisie {
    BilanPieceSaisie {
        nom: nom.into(),
        mime: None,
        contenu,
        eleves,
        aucun_eleve_identifiable: aucun,
    }
}

#[tokio::test]
async fn bilan_pieces_droit_a_l_image_plafonds_droits_et_retrait() {
    let Some(c) = crate::tests_voyages_v0d::cadre().await else {
        return;
    };
    let s = c.ouverte_avec_eleves("Voyage bilan").await;
    let (prof, dir) = (c.prof_a(), c.dir_a());
    // Avant le retour, le dépôt est fermé.
    let e = c
        .ent
        .voyage_bilan_piece_deposer(&prof, s.id, saisie("a.pdf", PDF.to_vec(), vec![], true))
        .await
        .unwrap_err();
    assert!(est_refus(&e), "{e:?}");
    sqlx::query("UPDATE ent_sortie SET etat = 'rentree' WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(s.id)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    // Porteur et direction seulement.
    for (u, r) in [
        (c.accueil, Role::Accueil),
        (c.prof2, Role::Prof),
        (c.parent, Role::Parent),
    ] {
        assert!(
            c.ent.voyage_bilan_pieces(&c.a(u, r), s.id).await.is_err(),
            "{r:?}"
        );
        assert!(
            c.ent
                .voyage_bilan_piece_deposer(
                    &c.a(u, r),
                    s.id,
                    saisie("a.pdf", PDF.to_vec(), vec![], true)
                )
                .await
                .is_err(),
            "{r:?}"
        );
    }
    // Un PDF exige la déclaration « aucune donnée d'élève » ; un fichier actif, un fichier vide et un fichier trop gros sont refusés.
    assert!(est_refus(
        &c.ent
            .voyage_bilan_piece_deposer(&prof, s.id, saisie("a.pdf", PDF.to_vec(), vec![], false))
            .await
            .unwrap_err()
    ));
    assert!(est_refus(
        &c.ent
            .voyage_bilan_piece_deposer(
                &prof,
                s.id,
                saisie("a.pdf", PDF.to_vec(), vec![c.eleves[0]], true)
            )
            .await
            .unwrap_err()
    ));
    assert!(est_refus(
        &c.ent
            .voyage_bilan_piece_deposer(
                &prof,
                s.id,
                saisie(
                    "x.svg",
                    b"<svg onload=alert(1)></svg>".to_vec(),
                    vec![],
                    true
                )
            )
            .await
            .unwrap_err()
    ));
    assert!(est_refus(
        &c.ent
            .voyage_bilan_piece_deposer(&prof, s.id, saisie("v.pdf", vec![], vec![], true))
            .await
            .unwrap_err()
    ));
    assert!(est_refus(
        &c.ent
            .voyage_bilan_piece_deposer(
                &prof,
                s.id,
                saisie("g.pdf", vec![0u8; TAILLE_MAX + 1], vec![], true)
            )
            .await
            .unwrap_err()
    ));
    let v = c
        .ent
        .voyage_bilan_piece_deposer(
            &prof,
            s.id,
            saisie("compte-rendu.pdf", PDF.to_vec(), vec![], true),
        )
        .await
        .unwrap();
    assert_eq!(v.pieces.len(), 1);
    assert!(v.pieces[0].montrable && v.peut_deposer);
    // Image : marquer les élèves ou déclarer « aucun », jamais les deux, jamais rien.
    assert!(est_refus(
        &c.ent
            .voyage_bilan_piece_deposer(&prof, s.id, saisie("p.png", png(), vec![], false))
            .await
            .unwrap_err()
    ));
    assert!(est_refus(
        &c.ent
            .voyage_bilan_piece_deposer(
                &prof,
                s.id,
                saisie("p.png", png(), vec![c.eleves[0]], true)
            )
            .await
            .unwrap_err()
    ));
    assert!(est_refus(
        &c.ent
            .voyage_bilan_piece_deposer(
                &prof,
                s.id,
                saisie("p.png", png(), vec![Uuid::new_v4()], false)
            )
            .await
            .unwrap_err()
    ));
    // Élève marqué sans droit à l'image effectif : refusé (R-SV40, l'absence de décision n'est pas un consentement).
    let e = c
        .ent
        .voyage_bilan_piece_deposer(
            &prof,
            s.id,
            saisie("p.png", png(), vec![c.eleves[0]], false),
        )
        .await
        .unwrap_err();
    assert!(est_refus(&e), "{e:?}");
    // Paysage sans élève identifiable : accepté.
    c.ent
        .voyage_bilan_piece_deposer(&prof, s.id, saisie("paysage.png", png(), vec![], true))
        .await
        .unwrap();
    // Avec le consentement du parent : l'image de l'élève 0 se joint, la direction la lit.
    let f = c.formulaire_image().await;
    c.decider_image(f, c.parent, c.eleves[0], "accepte").await;
    let v = c
        .ent
        .voyage_bilan_piece_deposer(
            &prof,
            s.id,
            saisie("groupe.png", png(), vec![c.eleves[0]], false),
        )
        .await
        .unwrap();
    let groupe = v.pieces.iter().find(|p| p.nom == "groupe.png").unwrap().id;
    let (nom, mime, octets) = c
        .ent
        .voyage_bilan_piece_lire(&dir, s.id, groupe)
        .await
        .unwrap();
    assert_eq!((nom.as_str(), mime.as_str()), ("groupe.png", "image/png"));
    assert!(octets.starts_with(&[0x89, b'P', b'N', b'G']));
    // Le consentement retiré masque l'image : listée « non montrable », jamais servie.
    c.decider_image(f, c.parent, c.eleves[0], "retire").await;
    let v = c.ent.voyage_bilan_pieces(&dir, s.id).await.unwrap();
    assert!(!v.pieces.iter().find(|p| p.id == groupe).unwrap().montrable);
    assert!(c
        .ent
        .voyage_bilan_piece_lire(&prof, s.id, groupe)
        .await
        .is_err());
    // Plafond du nombre de pièces actives.
    let mut n = v.pieces.len() as i64;
    while n < PIECES_MAX {
        c.ent
            .voyage_bilan_piece_deposer(&prof, s.id, saisie("p.pdf", PDF.to_vec(), vec![], true))
            .await
            .unwrap();
        n += 1;
    }
    assert!(est_refus(
        &c.ent
            .voyage_bilan_piece_deposer(&prof, s.id, saisie("trop.pdf", PDF.to_vec(), vec![], true))
            .await
            .unwrap_err()
    ));
    // Retrait : fichier détruit au registre, marquage effacé, ligne gardée.
    let cle: String =
        sqlx::query_scalar("SELECT cle_objet FROM ent_sortie_bilan_piece WHERE id = $1")
            .bind(groupe)
            .fetch_one(c.ent.pool_verif())
            .await
            .unwrap();
    let v = c
        .ent
        .voyage_bilan_piece_retirer(&prof, s.id, groupe)
        .await
        .unwrap();
    assert!(v.pieces.iter().all(|p| p.id != groupe));
    assert!(objet_supprime(&c, &cle).await);
    let marques: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_sortie_bilan_piece_eleve WHERE piece_id = $1")
            .bind(groupe)
            .fetch_one(c.ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(marques, 0);
    assert!(c
        .ent
        .voyage_bilan_piece_lire(&prof, s.id, groupe)
        .await
        .is_err());
    assert!(
        c.ent
            .voyage_bilan_piece_retirer(&prof, s.id, groupe)
            .await
            .is_err(),
        "déjà retirée"
    );
    // Les traces du journal ne portent aucun nom de fichier.
    let traces: Vec<(String, Option<String>)> = sqlx::query_as("SELECT action, apres FROM ent_sortie_journal WHERE sortie_id = $1 AND action LIKE 'bilan_piece%'")
        .bind(s.id)
        .fetch_all(c.ent.pool_verif())
        .await
        .unwrap();
    assert!(!traces.is_empty() && traces.iter().all(|t| t.1.is_none()));
    // Après la clôture, plus rien ne bouge.
    sqlx::query("UPDATE ent_sortie SET etat = 'close' WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(s.id)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    assert!(est_refus(
        &c.ent
            .voyage_bilan_piece_deposer(&prof, s.id, saisie("tard.pdf", PDF.to_vec(), vec![], true))
            .await
            .unwrap_err()
    ));
    let reste = v.pieces.first().unwrap().id;
    assert!(est_refus(
        &c.ent
            .voyage_bilan_piece_retirer(&prof, s.id, reste)
            .await
            .unwrap_err()
    ));
    assert!(
        !c.ent
            .voyage_bilan_pieces(&dir, s.id)
            .await
            .unwrap()
            .peut_deposer
    );
}

// ───────────────────────── V13 : prestataires et fournisseurs ─────────────────────────

fn saisie_presta(nom: &str, siren: &str) -> PrestataireSaisie {
    PrestataireSaisie {
        raison_sociale: nom.into(),
        siren: Some(siren.into()),
        telephone: Some("01 23 45 67 89".into()),
        categories: vec!["transporteur".into()],
        adresses: vec![format!(
            "contact-{}@exemple-cars.fr",
            Uuid::new_v4().simple()
        )],
        version: None,
        actif: None,
    }
}

#[tokio::test]
async fn prestataire_lie_au_fournisseur_sans_copie_dedoublonne_par_siren_historique_des_deux_cotes()
{
    let Some(c) = crate::tests_voyages_v0c::cadre().await else {
        return;
    };
    let compta = c.a(c.compta, Role::Compta);
    let role = Role::Compta.as_str();
    // La comptabilité : entité, exercice, droits fins sur les fournisseurs (D-017).
    donner(
        &c,
        c.compta,
        &["comptabilite.parametrer", "fournisseurs.gerer"],
    )
    .await;
    c.ent
        .cg_creer_entite_a(
            c.etab,
            c.compta,
            role,
            &CreerEntiteBody {
                raison_sociale: "OGEC de test".into(),
                siren: Some("123456789".into()),
                regime: None,
                seuil_double_validation_centimes: None,
            },
            t(9, 9),
        )
        .await
        .unwrap();
    c.ent
        .cg_ouvrir_exercice_a(
            c.etab,
            c.compta,
            role,
            &OuvrirExerciceBody {
                du: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
                au: NaiveDate::from_ymd_opt(2027, 8, 31).unwrap(),
            },
            t(9, 9),
        )
        .await
        .unwrap();
    // Une commande de voyage passée au prestataire « Dupont » (SIREN 732829320, saisi par le secrétariat).
    let (s, p, d) = c.voyage_a_signer("Voyage à Rome").await;
    c.signer(s.id, &d).await.unwrap();
    let fiche_p = || c.ent.voyage_prestataire_tiers(&compta, p.id);
    // Droits : un professeur ne voit rien ; le secrétariat lit sans gérer ; un lien n'existe pas encore.
    assert!(est_forbidden(
        &c.ent
            .voyage_prestataire_tiers(&c.a(c.prof, Role::Prof), p.id)
            .await
            .unwrap_err()
    ));
    let vue_sec = c
        .ent
        .voyage_prestataire_tiers(&c.a(c.sec, Role::Administratif), p.id)
        .await
        .unwrap();
    assert!(!vue_sec.peut_gerer && vue_sec.lien.is_none());
    assert!(est_forbidden(
        &c.ent
            .voyage_prestataire_rattacher(&c.a(c.sec, Role::Administratif), p.id, Uuid::new_v4())
            .await
            .unwrap_err()
    ));
    assert!(est_forbidden(
        &c.ent
            .voyage_prestataire_fournisseur_creer(&c.a(c.sec, Role::Administratif), p.id)
            .await
            .unwrap_err()
    ));
    // L'historique des commandes se lit côté voyages (montant de la commande signée : 1 500 €).
    let cmds = c
        .ent
        .voyage_prestataire_commandes(&c.a(c.sec, Role::Administratif), p.id)
        .await
        .unwrap();
    assert_eq!(cmds.len(), 1);
    assert_eq!(cmds[0].montant_centimes, 150_000);
    assert!(c
        .ent
        .voyage_prestataire_commandes(&c.a(c.prof, Role::Prof), p.id)
        .await
        .is_err());
    // Un fournisseur de même SIREN existe : il est proposé, et la création depuis le prestataire est refusée (doublon).
    let existant = c
        .ent
        .cg_creer_fournisseur_a(
            c.etab,
            c.compta,
            role,
            &CreerFournisseurBody {
                raison_sociale: "Transports Dupont SA".into(),
                siren: Some("732829320".into()),
                ..Default::default()
            },
            t(10, 9),
        )
        .await
        .unwrap()
        .fournisseur;
    let vue = fiche_p().await.unwrap();
    assert!(vue.peut_gerer && vue.lien.is_none());
    assert_eq!(vue.candidats.len(), 1);
    assert_eq!(
        (
            vue.candidats[0].fournisseur_id,
            vue.candidats[0].motif.as_str(),
            vue.candidats[0].deja_lie
        ),
        (existant.id, "siren", false)
    );
    assert!(est_refus(
        &c.ent
            .voyage_prestataire_fournisseur_creer(&compta, p.id)
            .await
            .unwrap_err()
    ));
    // Les historiques côté comptabilité sont vides tant que rien n'est relié ; lecture réservée à la comptabilité.
    assert!(c
        .ent
        .cg_fournisseur_commandes_voyages_a(c.etab, c.compta, role, existant.id)
        .await
        .unwrap()
        .is_empty());
    assert!(c
        .ent
        .cg_fournisseur_commandes_voyages_a(c.etab, c.prof, Role::Prof.as_str(), existant.id)
        .await
        .is_err());
    // Un fournisseur d'un autre SIREN ne se rattache pas.
    let autre = c
        .ent
        .cg_creer_fournisseur_a(
            c.etab,
            c.compta,
            role,
            &CreerFournisseurBody {
                raison_sociale: "Autocars Martin".into(),
                siren: Some("552032534".into()),
                ..Default::default()
            },
            t(10, 9),
        )
        .await
        .unwrap()
        .fournisseur;
    assert!(est_refus(
        &c.ent
            .voyage_prestataire_rattacher(&compta, p.id, autre.id)
            .await
            .unwrap_err()
    ));
    assert!(c
        .ent
        .voyage_prestataire_rattacher(&compta, p.id, Uuid::new_v4())
        .await
        .is_err());
    // Rattachement du même tiers : rien n'est copié (la fiche du fournisseur garde son courriel et son téléphone vides).
    let vue = c
        .ent
        .voyage_prestataire_rattacher(&compta, p.id, existant.id)
        .await
        .unwrap();
    let lien = vue.lien.unwrap();
    assert_eq!(
        (lien.fournisseur_id, lien.origine.as_str()),
        (existant.id, "rattache")
    );
    let f = c
        .ent
        .cg_fournisseur_a(c.etab, c.compta, role, existant.id)
        .await
        .unwrap()
        .fournisseur;
    assert!(f.courriel.is_none() && f.telephone.is_none());
    assert!(
        est_refus(
            &c.ent
                .voyage_prestataire_rattacher(&compta, p.id, existant.id)
                .await
                .unwrap_err()
        ),
        "déjà relié"
    );
    // Historique lisible des deux côtés ; la comptabilité retrouve le prestataire sans en recevoir les adresses.
    let cote_compta = c
        .ent
        .cg_fournisseur_commandes_voyages_a(c.etab, c.compta, role, existant.id)
        .await
        .unwrap();
    assert_eq!(cote_compta.len(), 1);
    assert_eq!(cote_compta[0].commande_id, cmds[0].commande_id);
    let lie = c
        .ent
        .cg_fournisseur_prestataire_voyages_a(c.etab, c.compta, role, existant.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(lie.0, p.id);
    // Un fournisseur ne sert qu'à un prestataire : un second prestataire de même SIREN voit son candidat « déjà lié ».
    let p2 = c
        .ent
        .prestataire_creer(
            &c.a(c.sec, Role::Administratif),
            saisie_presta("Dupont Bis", "732829320"),
        )
        .await
        .unwrap();
    let v2 = c
        .ent
        .voyage_prestataire_tiers(&compta, p2.id)
        .await
        .unwrap();
    assert!(v2
        .candidats
        .iter()
        .any(|x| x.fournisseur_id == existant.id && x.deja_lie));
    assert!(est_refus(
        &c.ent
            .voyage_prestataire_rattacher(&compta, p2.id, existant.id)
            .await
            .unwrap_err()
    ));
    // Détachement : trace gardée, historique côté comptabilité vidé, rattachement possible ailleurs.
    assert!(est_forbidden(
        &c.ent
            .voyage_prestataire_detacher(&c.a(c.sec, Role::Administratif), p.id)
            .await
            .unwrap_err()
    ));
    let vue = c
        .ent
        .voyage_prestataire_detacher(&compta, p.id)
        .await
        .unwrap();
    assert!(vue.lien.is_none());
    assert!(
        c.ent
            .voyage_prestataire_detacher(&compta, p.id)
            .await
            .is_err(),
        "plus de lien actif"
    );
    let lignes: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_prestataire_fournisseur WHERE etablissement_id = $1 AND prestataire_id = $2 AND delie_le IS NOT NULL")
        .bind(c.etab)
        .bind(p.id)
        .fetch_one(c.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(lignes, 1);
    assert!(
        sqlx::query("DELETE FROM ent_prestataire_fournisseur WHERE etablissement_id = $1")
            .bind(c.etab)
            .execute(c.ent.pool_verif())
            .await
            .is_err()
    );
    assert!(c
        .ent
        .cg_fournisseur_commandes_voyages_a(c.etab, c.compta, role, existant.id)
        .await
        .unwrap()
        .is_empty());
    // Création du fournisseur depuis un prestataire sans homologue : relié à la création, sans adresse ni téléphone copiés.
    let p3 = c
        .ent
        .prestataire_creer(
            &c.a(c.sec, Role::Administratif),
            saisie_presta("Voyages Lumière", "356000000"),
        )
        .await
        .unwrap();
    let vue = c
        .ent
        .voyage_prestataire_fournisseur_creer(&compta, p3.id)
        .await
        .unwrap();
    let lien = vue.lien.unwrap();
    assert_eq!(
        (
            lien.origine.as_str(),
            lien.raison_sociale.as_str(),
            lien.siren.as_deref()
        ),
        ("cree", "Voyages Lumière", Some("356000000"))
    );
    let f = c
        .ent
        .cg_fournisseur_a(c.etab, c.compta, role, lien.fournisseur_id)
        .await
        .unwrap()
        .fournisseur;
    assert!(f.courriel.is_none() && f.telephone.is_none());
    assert!(
        est_refus(
            &c.ent
                .voyage_prestataire_fournisseur_creer(&compta, p3.id)
                .await
                .unwrap_err()
        ),
        "déjà relié"
    );
    // Le prestataire d'un autre établissement n'existe pas pour nous.
    assert!(c
        .ent
        .voyage_prestataire_tiers(&compta, Uuid::new_v4())
        .await
        .is_err());
}
