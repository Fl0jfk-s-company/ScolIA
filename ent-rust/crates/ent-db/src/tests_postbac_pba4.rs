//! Socle 51, lot PBA4 (CPGE). Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::postbac_pba2::NouvelleUnite;
use crate::postbac_pba4::*;
use crate::tests_paie_rh1::donner;
use chrono::{Datelike, Duration, NaiveDate, TimeZone, Utc};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

fn aujourdhui() -> NaiveDate {
    domain_eleve::horloge::jour_paris()
}

async fn etudiant(ent: &PgEnt, etab: Uuid) -> Uuid {
    let nom = Uuid::new_v4().simple().to_string()[..6].replace(char::is_numeric, "x");
    ent.create_eleve(domain_eleve::CreateEleve {
        etablissement_id: etab,
        nom: format!("Cpge{nom}"),
        prenom: "Léa".into(),
        ine: None,
        sexe: Some("F".into()),
        date_naissance: NaiveDate::from_ymd_opt(2007, 3, 2),
        numero_badge: None,
        redoublant: false,
        classe: None,
        regime: None,
        mef: None,
        site: None,
        date_entree: Some(aujourdhui() - Duration::days(90)),
        date_sortie: None,
        motif_sortie: None,
        actor_user_id: None,
    })
    .await
    .unwrap()
    .id
}

async fn agent_de(ent: &PgEnt, etab: Uuid, user: Uuid) -> Uuid {
    let pool = ent.pool_verif();
    let existant: Option<Uuid> = sqlx::query_scalar(
        "SELECT g.id FROM ent_agent g JOIN ent_personne p ON p.etablissement_id = g.etablissement_id AND p.id = g.personne_id
          WHERE g.etablissement_id = $1 AND p.user_id = $2",
    )
    .bind(etab)
    .bind(user)
    .fetch_optional(pool)
    .await
    .unwrap();
    if let Some(id) = existant {
        return id;
    }
    let personne = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_personne (id, etablissement_id, nom, user_id) VALUES ($1, $2, $3, $4)",
    )
    .bind(personne)
    .bind(etab)
    .bind(format!("Colleur {personne}"))
    .bind(user)
    .execute(pool)
    .await
    .unwrap();
    let agent = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_agent (id, etablissement_id, personne_id, source) VALUES ($1, $2, $3, 'saisie')")
        .bind(agent)
        .bind(etab)
        .bind(personne)
        .execute(pool)
        .await
        .unwrap();
    agent
}

fn code(p: &str) -> String {
    format!(
        "{p}{}",
        Uuid::new_v4().simple().to_string()[..8].to_uppercase()
    )
}

async fn annee(ent: &PgEnt, etab: Uuid) -> Uuid {
    let (a,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, ent_aujourdhui())")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    a
}

async fn unite_cpge(ent: &PgEnt, etab: Uuid, dir: Uuid) -> Uuid {
    ent.unite_creer(
        etab,
        dir,
        "direction",
        &NouvelleUnite {
            nature: "cpge".into(),
            code: code("CP"),
            libelle: "MPSI".into(),
            formation_code: None,
            modele: None,
            cfa_partenaire_id: None,
            numero_declaration_activite: None,
            du: aujourdhui() - Duration::days(60),
        },
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn cpge_convention_inscription_parallele_et_alerte_de_fin_decembre() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (dir, parent) = (cast.direction.user_id, cast.parent_lea.user_id);
    donner(&ent, etab, dir, &["postbac.unites", "postbac.cpge"]).await;
    let annee = annee(&ent, etab).await;
    let unite = unite_cpge(&ent, etab, dir).await;
    let bts = ent
        .unite_creer(
            etab,
            dir,
            "direction",
            &NouvelleUnite {
                nature: "section_bts".into(),
                code: code("BT"),
                libelle: "BTS".into(),
                formation_code: None,
                modele: None,
                cfa_partenaire_id: None,
                numero_declaration_activite: None,
                du: aujourdhui() - Duration::days(60),
            },
        )
        .await
        .unwrap();
    let conv = |u: Uuid, du: NaiveDate, au: Option<NaiveDate>| NouvelleConvention {
        unite_id: u,
        universite_libelle: "Université de Rouen".into(),
        universite_uai: Some("0761904a".into()),
        du,
        au,
        objet_id: None,
    };
    let d0 = aujourdhui() - Duration::days(30);
    // Droit, nature d'unité, chevauchement.
    assert!(matches!(
        ent.cpge_convention_enregistrer(etab, parent, "parent", &conv(unite, d0, None))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(
        ent.cpge_convention_enregistrer(etab, dir, "direction", &conv(bts, d0, None))
            .await
            .is_err(),
        "une section de BTS n'a pas de convention CPGE"
    );
    let c1 = ent
        .cpge_convention_enregistrer(
            etab,
            dir,
            "direction",
            &conv(unite, d0, Some(d0 + Duration::days(200))),
        )
        .await
        .unwrap();
    assert!(
        ent.cpge_convention_enregistrer(
            etab,
            dir,
            "direction",
            &conv(unite, d0 + Duration::days(10), None)
        )
        .await
        .is_err(),
        "deux conventions ne se chevauchent pas"
    );
    // Inscription parallèle : déclarée, puis confirmée avec numéro et attestation (journal).
    let e1 = etudiant(&ent, etab).await;
    let decl = |e: Uuid, inscrit: Option<NaiveDate>| DeclarationInscription {
        eleve_id: e,
        annee_id: annee,
        convention_id: c1,
        inscrit_le: inscrit,
        numero_etudiant: None,
        attestation_cvec_objet_id: None,
    };
    let i1 = ent
        .cpge_inscription_declarer(etab, dir, "direction", &decl(e1, None))
        .await
        .unwrap();
    let i1b = ent
        .cpge_inscription_declarer(
            etab,
            dir,
            "direction",
            &DeclarationInscription {
                numero_etudiant: Some("21A12345".into()),
                attestation_cvec_objet_id: Some(Uuid::new_v4()),
                ..decl(e1, Some(aujourdhui()))
            },
        )
        .await
        .unwrap();
    assert_eq!(i1, i1b, "une seule inscription par étudiant et par année");
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM ent_cpge_inscription_journal WHERE inscription_id = $1",
    )
    .bind(i1)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 4, "déclarée, confirmée, attestation, numéro");
    assert!(
        sqlx::query(
            "UPDATE ent_cpge_inscription_journal SET action = 'declaree' WHERE inscription_id = $1"
        )
        .bind(i1)
        .execute(ent.pool_verif())
        .await
        .is_err(),
        "journal en ajout seul"
    );
    assert!(
        ent.cpge_inscription_declarer(
            etab,
            dir,
            "direction",
            &DeclarationInscription {
                numero_etudiant: Some("!".into()),
                ..decl(etudiant(&ent, etab).await, None)
            }
        )
        .await
        .is_err(),
        "numéro étudiant mal formé"
    );
    // Alerte : deux étudiants de la CPGE, un confirmé (e1), un seulement déclaré (e2), un absent de toute déclaration (e3).
    let e2 = etudiant(&ent, etab).await;
    let e3 = etudiant(&ent, etab).await;
    ent.cpge_inscription_declarer(etab, dir, "direction", &decl(e2, None))
        .await
        .unwrap();
    let g = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_groupe (id, etablissement_id, annee_id, code, libelle) VALUES ($1,$2,$3,$4,'CPGE')")
        .bind(g)
        .bind(etab)
        .bind(annee)
        .bind(code("G"))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    ent.postbac_sous_public_rattacher(etab, dir, "direction", unite, g, "scolaires")
        .await
        .unwrap();
    for e in [e1, e2, e3] {
        sqlx::query("INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, groupe_id, date_debut) VALUES (gen_random_uuid(),$1,$2,$3,$4,$5)")
            .bind(etab)
            .bind(annee)
            .bind(e)
            .bind(g)
            .bind(aujourdhui() - Duration::days(20))
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }
    let (debut,): (NaiveDate,) =
        sqlx::query_as("SELECT date_debut FROM ent_annee_scolaire WHERE id = $1")
            .bind(annee)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let limite = date_limite_inscription(debut);
    assert!(
        ent.cpge_non_inscrits(etab, dir, "direction", unite, annee, limite)
            .await
            .unwrap()
            .is_empty(),
        "pas d'alerte jusqu'au 31 décembre inclus"
    );
    let alerte = ent
        .cpge_non_inscrits(
            etab,
            dir,
            "direction",
            unite,
            annee,
            limite + Duration::days(1),
        )
        .await
        .unwrap();
    assert_eq!(alerte.len(), 2);
    assert!(alerte.iter().any(|a| a.eleve_id == e2 && a.declaree));
    assert!(alerte.iter().any(|a| a.eleve_id == e3 && !a.declaree));
    assert!(matches!(
        ent.cpge_non_inscrits(etab, parent, "parent", unite, annee, limite)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Crédits : décision d'instance, versions, plafond de 60.
    assert!(ent
        .cpge_credits_attribuer(etab, dir, "direction", e1, annee, 61, "conseil de classe")
        .await
        .is_err());
    assert!(ent
        .cpge_credits_attribuer(etab, dir, "direction", e1, annee, 30, " ")
        .await
        .is_err());
    assert_eq!(
        ent.cpge_credits_attribuer(etab, dir, "direction", e1, annee, 54, "conseil de classe")
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        ent.cpge_credits_attribuer(etab, dir, "direction", e1, annee, 60, "conseil de classe")
            .await
            .unwrap(),
        2
    );
    assert_eq!(
        ent.cpge_credits(etab, dir, "direction", e1, annee)
            .await
            .unwrap(),
        Some(60)
    );
    assert!(
        sqlx::query("UPDATE ent_cpge_credit_annuel SET credits = 0 WHERE eleve_id = $1")
            .bind(e1)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "décisions en ajout seul"
    );
}

#[tokio::test]
async fn cpge_trinomes_colloscope_colles_notes_report_et_heures() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (dir, prof, cpe) = (cast.direction.user_id, cast.prof.user_id, cast.cpe.user_id);
    donner(&ent, etab, dir, &["postbac.unites", "postbac.cpge"]).await;
    donner(&ent, etab, prof, &["cpge.colles"]).await;
    donner(&ent, etab, cpe, &["cpge.colles"]).await;
    let annee = annee(&ent, etab).await;
    let unite = unite_cpge(&ent, etab, dir).await;
    let (c1, c2) = (
        agent_de(&ent, etab, prof).await,
        agent_de(&ent, etab, cpe).await,
    );
    let matiere = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_matiere (id, etablissement_id, code, libelle) VALUES ($1,$2,$3,'Maths')",
    )
    .bind(matiere)
    .bind(etab)
    .bind(code("MC"))
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let jour = aujourdhui();
    let (e1, e2, e3, e4, e5) = (
        etudiant(&ent, etab).await,
        etudiant(&ent, etab).await,
        etudiant(&ent, etab).await,
        etudiant(&ent, etab).await,
        etudiant(&ent, etab).await,
    );
    // Trinômes : taille, doublons, un étudiant n'est jamais dans deux trinômes.
    assert!(ent
        .cpge_trinome_creer(etab, dir, "direction", unite, annee, 1, &[e1], jour)
        .await
        .is_err());
    assert!(ent
        .cpge_trinome_creer(etab, dir, "direction", unite, annee, 1, &[e1, e1], jour)
        .await
        .is_err());
    assert!(matches!(
        ent.cpge_trinome_creer(etab, prof, "prof", unite, annee, 1, &[e1, e2], jour)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let t1 = ent
        .cpge_trinome_creer(etab, dir, "direction", unite, annee, 1, &[e1, e2, e3], jour)
        .await
        .unwrap();
    assert!(
        ent.cpge_trinome_creer(etab, dir, "direction", unite, annee, 2, &[e3, e4], jour)
            .await
            .is_err(),
        "e3 est déjà dans un trinôme"
    );
    let t2 = ent
        .cpge_trinome_creer(etab, dir, "direction", unite, annee, 2, &[e4, e5], jour)
        .await
        .unwrap();
    // Rotation proposée : un colleur, deux trinômes, deux semaines ; elle ne chevauche rien.
    let debut = Utc
        .with_ymd_and_hms(jour.year(), jour.month(), jour.day(), 15, 0, 0)
        .unwrap();
    let offres = [OffreColle {
        matiere_id: matiere,
        colleur_agent_id: c1,
        creneau_debut: debut,
        duree_minutes: 60,
        salle_id: None,
    }];
    let colles = proposer_rotation(&[t1, t2], &offres, 2).unwrap();
    assert!(matches!(
        ent.cpge_colloscope_proposer(
            etab,
            prof,
            "prof",
            unite,
            annee,
            (jour, jour + Duration::days(14)),
            "algorithme",
            &colles
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    let mut double = colles.clone();
    double.push(NouvelleColle {
        trinome_id: t2,
        ..colles[0].clone()
    });
    assert!(
        ent.cpge_colloscope_proposer(
            etab,
            dir,
            "direction",
            unite,
            annee,
            (jour, jour + Duration::days(14)),
            "saisie",
            &double
        )
        .await
        .is_err(),
        "même colleur, même créneau"
    );
    let v1 = ent
        .cpge_colloscope_proposer(
            etab,
            dir,
            "direction",
            unite,
            annee,
            (jour, jour + Duration::days(14)),
            "algorithme",
            &colles,
        )
        .await
        .unwrap();
    // Tant que rien n'est publié, le colleur ne voit rien.
    assert!(ent
        .cpge_colles_du_jour(etab, prof, "prof", jour)
        .await
        .unwrap()
        .is_empty());
    ent.cpge_colloscope_publier(etab, dir, "direction", v1)
        .await
        .unwrap();
    assert!(
        ent.cpge_colloscope_publier(etab, dir, "direction", v1)
            .await
            .is_err(),
        "une version déjà publiée ne se republie pas"
    );
    let du_jour = ent
        .cpge_colles_du_jour(etab, prof, "prof", jour)
        .await
        .unwrap();
    assert_eq!(du_jour.len(), 1, "le colleur voit sa colle du jour");
    assert_eq!(du_jour[0].trinome_id, t1);
    assert!(
        ent.cpge_colles_du_jour(etab, cpe, "cpe", jour)
            .await
            .unwrap()
            .is_empty(),
        "l'autre colleur ne voit pas la colle"
    );
    assert_eq!(
        ent.cpge_colles_du_jour(etab, dir, "direction", jour)
            .await
            .unwrap()
            .len(),
        1,
        "la coordination voit tout"
    );
    let colle = du_jour[0].id;
    // Notes : seul le colleur de la colle (ou la coordination), seulement un étudiant du trinôme, versions en ajout seul.
    assert!(matches!(
        ent.cpge_colle_noter(etab, cpe, "cpe", colle, e1, Some(12.0), false, None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(
        ent.cpge_colle_noter(etab, prof, "prof", colle, e4, Some(12.0), false, None)
            .await
            .is_err(),
        "e4 n'est pas du trinôme"
    );
    assert!(ent
        .cpge_colle_noter(etab, prof, "prof", colle, e1, Some(21.0), false, None)
        .await
        .is_err());
    assert!(
        ent.cpge_colle_noter(etab, prof, "prof", colle, e1, Some(10.0), true, None)
            .await
            .is_err(),
        "absent sans note"
    );
    assert!(ent
        .cpge_colle_noter(etab, prof, "prof", colle, e1, None, false, None)
        .await
        .is_err());
    assert_eq!(
        ent.cpge_colle_noter(
            etab,
            prof,
            "prof",
            colle,
            e1,
            Some(11.5),
            false,
            Some("Correct".into())
        )
        .await
        .unwrap(),
        1
    );
    assert_eq!(
        ent.cpge_colle_noter(
            etab,
            prof,
            "prof",
            colle,
            e1,
            Some(13.0),
            false,
            Some("Après relecture".into())
        )
        .await
        .unwrap(),
        2
    );
    ent.cpge_colle_noter(etab, prof, "prof", colle, e2, None, true, None)
        .await
        .unwrap();
    let notes = ent
        .cpge_colle_notes(etab, prof, "prof", colle)
        .await
        .unwrap();
    assert_eq!(notes.len(), 2);
    assert_eq!(
        notes.iter().find(|n| n.eleve_id == e1).unwrap().note,
        Some(13.0),
        "la dernière version fait foi"
    );
    assert!(
        sqlx::query("DELETE FROM ent_cpge_colle_note WHERE colle_id = $1")
            .bind(colle)
            .execute(ent.pool_verif())
            .await
            .is_err(),
        "historique des notes en ajout seul"
    );
    // Heures : une seule ligne par colle, visibles du colleur concerné et de la coordination seulement.
    let mois = jour;
    let h = ent
        .cpge_heures_mois(etab, prof, "prof", mois)
        .await
        .unwrap();
    assert_eq!(
        h,
        vec![HeuresColleur {
            colleur_agent_id: c1,
            minutes: 60,
            colles: 1
        }]
    );
    assert!(ent
        .cpge_heures_mois(etab, cpe, "cpe", mois)
        .await
        .unwrap()
        .is_empty());
    assert_eq!(
        ent.cpge_heures_mois(etab, dir, "direction", mois)
            .await
            .unwrap()
            .len(),
        1
    );
    // Report avec remplaçant : la colle de la semaine suivante est reportée chez l'autre colleur.
    let suivante = ent
        .cpge_colles_du_jour(etab, dir, "direction", jour + Duration::days(7))
        .await
        .unwrap();
    assert_eq!(suivante.len(), 1);
    assert!(
        ent.cpge_colle_reporter(etab, prof, "prof", suivante[0].id, " ", None)
            .await
            .is_err(),
        "motif obligatoire"
    );
    assert!(matches!(
        ent.cpge_colle_reporter(etab, cpe, "cpe", suivante[0].id, "grève", None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let nouvelle = ent
        .cpge_colle_reporter(
            etab,
            prof,
            "prof",
            suivante[0].id,
            "absence du colleur",
            Some((suivante[0].creneau_debut + Duration::hours(2), c2)),
        )
        .await
        .unwrap()
        .expect("remplacement");
    assert!(ent
        .cpge_colles_du_jour(etab, cpe, "cpe", jour + Duration::days(7))
        .await
        .unwrap()
        .iter()
        .any(|c| c.id == nouvelle));
    assert!(
        ent.cpge_colle_reporter(etab, prof, "prof", suivante[0].id, "encore", None)
            .await
            .is_err(),
        "une colle reportée ne se reporte pas deux fois"
    );
    // Nouvelle version (créneau trois semaines plus tard) : la publier remplace la précédente et annule ses colles à venir ;
    // la colle déjà faite reste faite.
    let mut futur = colles[0].clone();
    futur.creneau_debut += Duration::weeks(3);
    let v2 = ent
        .cpge_colloscope_proposer(
            etab,
            dir,
            "direction",
            unite,
            annee,
            (jour, jour + Duration::days(30)),
            "saisie",
            &[futur],
        )
        .await
        .unwrap();
    ent.cpge_colloscope_publier(etab, dir, "direction", v2)
        .await
        .unwrap();
    let versions = ent
        .cpge_colloscopes(etab, dir, "direction", unite, annee)
        .await
        .unwrap();
    assert_eq!(
        versions
            .iter()
            .map(|c| (c.version, c.etat.as_str()))
            .collect::<Vec<_>>(),
        vec![(1, "remplace"), (2, "publie")]
    );
    assert!(
        ent.cpge_colles_du_jour(etab, dir, "direction", jour + Duration::days(7))
            .await
            .unwrap()
            .is_empty(),
        "colles à venir annulées"
    );
    assert_eq!(
        ent.cpge_colles_du_jour(etab, dir, "direction", jour)
            .await
            .unwrap()[0]
            .etat,
        "faite"
    );
}

/// Compte face élève (rôle `eleve`) rattaché à l'étudiant par `ent_eleve_compte`.
async fn compte_etudiant(ent: &PgEnt, etab: Uuid, eleve: Uuid) -> Uuid {
    let user = Uuid::new_v4();
    let pool = ent.pool_verif();
    sqlx::query("INSERT INTO ent_user (id, email, password_hash, display_name, created_at, updated_at) VALUES ($1, $2, 'x', 'Étudiant', now(), now())")
        .bind(user)
        .bind(format!("cpge-{}@ent.lab", user.simple()))
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_membership (user_id, etablissement_id, role, created_at) VALUES ($1, $2, 'eleve', now())")
        .bind(user)
        .bind(etab)
        .execute(pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id, created_at) VALUES ($1, $2, $3, now())")
        .bind(etab)
        .bind(eleve)
        .bind(user)
        .execute(pool)
        .await
        .unwrap();
    user
}

#[tokio::test]
async fn cpge_mon_colloscope_etudiant_voit_ses_colles_sa_note_et_ses_credits_jamais_ceux_des_autres(
) {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (dir, prof) = (cast.direction.user_id, cast.prof.user_id);
    donner(&ent, etab, dir, &["postbac.unites", "postbac.cpge"]).await;
    donner(&ent, etab, prof, &["cpge.colles"]).await;
    let annee = annee(&ent, etab).await;
    let unite = unite_cpge(&ent, etab, dir).await;
    let colleur = agent_de(&ent, etab, prof).await;
    let matiere = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_matiere (id, etablissement_id, code, libelle) VALUES ($1,$2,$3,'Physique')")
        .bind(matiere)
        .bind(etab)
        .bind(code("MP"))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let jour = aujourdhui();
    let (e1, e2, e3, autre) = (
        etudiant(&ent, etab).await,
        etudiant(&ent, etab).await,
        etudiant(&ent, etab).await,
        etudiant(&ent, etab).await,
    );
    let (u1, u2) = (
        compte_etudiant(&ent, etab, e1).await,
        compte_etudiant(&ent, etab, e2).await,
    );
    let sans_trinome = compte_etudiant(&ent, etab, autre).await;
    let t1 = ent
        .cpge_trinome_creer(etab, dir, "direction", unite, annee, 1, &[e1, e2, e3], jour)
        .await
        .unwrap();
    let debut = Utc
        .with_ymd_and_hms(jour.year(), jour.month(), jour.day(), 15, 0, 0)
        .unwrap();
    let offres = [OffreColle {
        matiere_id: matiere,
        colleur_agent_id: colleur,
        creneau_debut: debut,
        duree_minutes: 60,
        salle_id: None,
    }];
    let colles = proposer_rotation(&[t1], &offres, 2).unwrap();
    let v1 = ent
        .cpge_colloscope_proposer(
            etab,
            dir,
            "direction",
            unite,
            annee,
            (jour, jour + Duration::days(14)),
            "algorithme",
            &colles,
        )
        .await
        .unwrap();
    // Tant que rien n'est publié, l'étudiant ne voit aucune colle.
    let avant = ent
        .cpge_mon_colloscope(etab, u1, jour - Duration::days(14), jour)
        .await
        .unwrap();
    assert!(
        avant.colles.is_empty(),
        "un colloscope proposé reste invisible de l'étudiant"
    );
    ent.cpge_colloscope_publier(etab, dir, "direction", v1)
        .await
        .unwrap();
    let m1 = ent
        .cpge_mon_colloscope(etab, u1, jour - Duration::days(14), jour)
        .await
        .unwrap();
    assert_eq!(
        m1.colles.len(),
        2,
        "deux semaines de colles pour son trinôme"
    );
    assert!(m1
        .colles
        .iter()
        .all(|c| c.trinome_numero == 1 && c.matiere_libelle.as_deref() == Some("Physique")));
    assert!(
        m1.colles[0].colleur_libelle.is_some(),
        "le nom du colleur est rendu"
    );
    assert_eq!(m1.camarades.len(), 2, "ses deux camarades, pas lui-même");
    assert_eq!(m1.credits, None);
    // Le colleur note : chacun ne voit que SA note.
    let faite = ent
        .cpge_colles_du_jour(etab, prof, "prof", jour)
        .await
        .unwrap()[0]
        .id;
    ent.cpge_colle_noter(
        etab,
        prof,
        "prof",
        faite,
        e1,
        Some(14.5),
        false,
        Some("Bon raisonnement".into()),
    )
    .await
    .unwrap();
    ent.cpge_colle_noter(
        etab,
        prof,
        "prof",
        faite,
        e2,
        Some(9.0),
        false,
        Some("Confidentiel".into()),
    )
    .await
    .unwrap();
    let m1 = ent
        .cpge_mon_colloscope(etab, u1, jour - Duration::days(14), jour)
        .await
        .unwrap();
    let la_mienne = m1.colles.iter().find(|c| c.id == faite).unwrap();
    assert_eq!(
        (
            la_mienne.etat.as_str(),
            la_mienne.note,
            la_mienne.appreciation.as_deref()
        ),
        ("faite", Some(14.5), Some("Bon raisonnement"))
    );
    let m2 = ent
        .cpge_mon_colloscope(etab, u2, jour - Duration::days(14), jour)
        .await
        .unwrap();
    assert_eq!(
        m2.colles.iter().find(|c| c.id == faite).unwrap().note,
        Some(9.0)
    );
    assert!(
        m1.colles
            .iter()
            .all(|c| c.appreciation.as_deref() != Some("Confidentiel")),
        "jamais l'appréciation d'un camarade"
    );
    assert!(
        m1.colles
            .iter()
            .find(|c| c.id != faite)
            .unwrap()
            .note
            .is_none(),
        "pas de note avant la colle"
    );
    // Relevé de notes post-bac (PDF) : sa note de colle y figure ; un camarade ou un compte sans élève reçoit « introuvable ».
    let periode = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_note_periode (id, etablissement_id, code, libelle, date_debut, date_fin) VALUES ($1, $2, $3, 'Semestre', $4, $5)")
        .bind(periode)
        .bind(etab)
        .bind(code("S"))
        .bind(jour - Duration::days(1))
        .bind(jour + Duration::days(1))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let (_, pdf) = ent
        .postbac_releve_pdf(etab, u1, "eleve", e1, periode)
        .await
        .unwrap();
    let texte = ent_pdf::releve::texte(&pdf);
    assert!(
        texte.contains("Physique") && texte.contains("14,50 / 20"),
        "sa colle : {texte}"
    );
    assert!(!texte.contains("9,00"), "jamais la note d'un camarade");
    for tiers in [u2, sans_trinome] {
        assert!(matches!(
            ent.postbac_releve_pdf(etab, tiers, "eleve", e1, periode)
                .await,
            Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
        ));
    }
    // `depuis` filtre le passé ; crédits attribués par une instance.
    let futur = ent
        .cpge_mon_colloscope(etab, u1, jour + Duration::days(1), jour)
        .await
        .unwrap();
    assert_eq!(futur.colles.len(), 1);
    ent.cpge_credits_attribuer(etab, dir, "direction", e1, annee, 60, "Conseil de classe")
        .await
        .unwrap();
    assert_eq!(
        ent.cpge_mon_colloscope(etab, u1, jour, jour)
            .await
            .unwrap()
            .credits,
        Some(60)
    );
    assert_eq!(
        ent.cpge_mon_colloscope(etab, u2, jour, jour)
            .await
            .unwrap()
            .credits,
        None,
        "les crédits d'un autre ne se voient pas"
    );
    // Un compte sans trinôme, ou sans élève (le colleur), obtient un colloscope vide.
    assert!(ent
        .cpge_mon_colloscope(etab, sans_trinome, jour - Duration::days(14), jour)
        .await
        .unwrap()
        .colles
        .is_empty());
    assert!(ent
        .cpge_mon_colloscope(etab, prof, jour - Duration::days(14), jour)
        .await
        .unwrap()
        .colles
        .is_empty());
}
