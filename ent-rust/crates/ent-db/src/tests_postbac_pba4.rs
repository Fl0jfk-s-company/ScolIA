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
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, user_id) VALUES ($1, $2, $3, $4)")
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
    format!("{p}{}", Uuid::new_v4().simple().to_string()[..8].to_uppercase())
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
        ent.cpge_convention_enregistrer(etab, parent, "parent", &conv(unite, d0, None)).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(
        ent.cpge_convention_enregistrer(etab, dir, "direction", &conv(bts, d0, None)).await.is_err(),
        "une section de BTS n'a pas de convention CPGE"
    );
    let c1 = ent
        .cpge_convention_enregistrer(etab, dir, "direction", &conv(unite, d0, Some(d0 + Duration::days(200))))
        .await
        .unwrap();
    assert!(
        ent.cpge_convention_enregistrer(etab, dir, "direction", &conv(unite, d0 + Duration::days(10), None)).await.is_err(),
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
    let i1 = ent.cpge_inscription_declarer(etab, dir, "direction", &decl(e1, None)).await.unwrap();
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
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_cpge_inscription_journal WHERE inscription_id = $1")
        .bind(i1)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 4, "déclarée, confirmée, attestation, numéro");
    assert!(
        sqlx::query("UPDATE ent_cpge_inscription_journal SET action = 'declaree' WHERE inscription_id = $1")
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
            &DeclarationInscription { numero_etudiant: Some("!".into()), ..decl(etudiant(&ent, etab).await, None) }
        )
        .await
        .is_err(),
        "numéro étudiant mal formé"
    );
    // Alerte : deux étudiants de la CPGE, un confirmé (e1), un seulement déclaré (e2), un absent de toute déclaration (e3).
    let e2 = etudiant(&ent, etab).await;
    let e3 = etudiant(&ent, etab).await;
    ent.cpge_inscription_declarer(etab, dir, "direction", &decl(e2, None)).await.unwrap();
    let g = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_groupe (id, etablissement_id, annee_id, code, libelle) VALUES ($1,$2,$3,$4,'CPGE')")
        .bind(g)
        .bind(etab)
        .bind(annee)
        .bind(code("G"))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    ent.postbac_sous_public_rattacher(etab, dir, "direction", unite, g, "scolaires").await.unwrap();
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
    let (debut,): (NaiveDate,) = sqlx::query_as("SELECT date_debut FROM ent_annee_scolaire WHERE id = $1")
        .bind(annee)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let limite = date_limite_inscription(debut);
    assert!(
        ent.cpge_non_inscrits(etab, dir, "direction", unite, annee, limite).await.unwrap().is_empty(),
        "pas d'alerte jusqu'au 31 décembre inclus"
    );
    let alerte = ent
        .cpge_non_inscrits(etab, dir, "direction", unite, annee, limite + Duration::days(1))
        .await
        .unwrap();
    assert_eq!(alerte.len(), 2);
    assert!(alerte.iter().any(|a| a.eleve_id == e2 && a.declaree));
    assert!(alerte.iter().any(|a| a.eleve_id == e3 && !a.declaree));
    assert!(matches!(
        ent.cpge_non_inscrits(etab, parent, "parent", unite, annee, limite).await,
        Err(EntDbError::Forbidden)
    ));
    // Crédits : décision d'instance, versions, plafond de 60.
    assert!(ent.cpge_credits_attribuer(etab, dir, "direction", e1, annee, 61, "conseil de classe").await.is_err());
    assert!(ent.cpge_credits_attribuer(etab, dir, "direction", e1, annee, 30, " ").await.is_err());
    assert_eq!(ent.cpge_credits_attribuer(etab, dir, "direction", e1, annee, 54, "conseil de classe").await.unwrap(), 1);
    assert_eq!(ent.cpge_credits_attribuer(etab, dir, "direction", e1, annee, 60, "conseil de classe").await.unwrap(), 2);
    assert_eq!(ent.cpge_credits(etab, dir, "direction", e1, annee).await.unwrap(), Some(60));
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
    let (c1, c2) = (agent_de(&ent, etab, prof).await, agent_de(&ent, etab, cpe).await);
    let matiere = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_matiere (id, etablissement_id, code, libelle) VALUES ($1,$2,$3,'Maths')")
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
    assert!(ent.cpge_trinome_creer(etab, dir, "direction", unite, annee, 1, &[e1], jour).await.is_err());
    assert!(ent.cpge_trinome_creer(etab, dir, "direction", unite, annee, 1, &[e1, e1], jour).await.is_err());
    assert!(matches!(
        ent.cpge_trinome_creer(etab, prof, "prof", unite, annee, 1, &[e1, e2], jour).await,
        Err(EntDbError::Forbidden)
    ));
    let t1 = ent.cpge_trinome_creer(etab, dir, "direction", unite, annee, 1, &[e1, e2, e3], jour).await.unwrap();
    assert!(
        ent.cpge_trinome_creer(etab, dir, "direction", unite, annee, 2, &[e3, e4], jour).await.is_err(),
        "e3 est déjà dans un trinôme"
    );
    let t2 = ent.cpge_trinome_creer(etab, dir, "direction", unite, annee, 2, &[e4, e5], jour).await.unwrap();
    // Rotation proposée : un colleur, deux trinômes, deux semaines ; elle ne chevauche rien.
    let debut = Utc.with_ymd_and_hms(jour.year(), jour.month(), jour.day(), 15, 0, 0).unwrap();
    let offres = [OffreColle { matiere_id: matiere, colleur_agent_id: c1, creneau_debut: debut, duree_minutes: 60, salle_id: None }];
    let colles = proposer_rotation(&[t1, t2], &offres, 2).unwrap();
    assert!(matches!(
        ent.cpge_colloscope_proposer(etab, prof, "prof", unite, annee, (jour, jour + Duration::days(14)), "algorithme", &colles).await,
        Err(EntDbError::Forbidden)
    ));
    let mut double = colles.clone();
    double.push(NouvelleColle { trinome_id: t2, ..colles[0].clone() });
    assert!(
        ent.cpge_colloscope_proposer(etab, dir, "direction", unite, annee, (jour, jour + Duration::days(14)), "saisie", &double)
            .await
            .is_err(),
        "même colleur, même créneau"
    );
    let v1 = ent
        .cpge_colloscope_proposer(etab, dir, "direction", unite, annee, (jour, jour + Duration::days(14)), "algorithme", &colles)
        .await
        .unwrap();
    // Tant que rien n'est publié, le colleur ne voit rien.
    assert!(ent.cpge_colles_du_jour(etab, prof, "prof", jour).await.unwrap().is_empty());
    ent.cpge_colloscope_publier(etab, dir, "direction", v1).await.unwrap();
    assert!(
        ent.cpge_colloscope_publier(etab, dir, "direction", v1).await.is_err(),
        "une version déjà publiée ne se republie pas"
    );
    let du_jour = ent.cpge_colles_du_jour(etab, prof, "prof", jour).await.unwrap();
    assert_eq!(du_jour.len(), 1, "le colleur voit sa colle du jour");
    assert_eq!(du_jour[0].trinome_id, t1);
    assert!(ent.cpge_colles_du_jour(etab, cpe, "cpe", jour).await.unwrap().is_empty(), "l'autre colleur ne voit pas la colle");
    assert_eq!(ent.cpge_colles_du_jour(etab, dir, "direction", jour).await.unwrap().len(), 1, "la coordination voit tout");
    let colle = du_jour[0].id;
    // Notes : seul le colleur de la colle (ou la coordination), seulement un étudiant du trinôme, versions en ajout seul.
    assert!(matches!(
        ent.cpge_colle_noter(etab, cpe, "cpe", colle, e1, Some(12.0), false, None).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent.cpge_colle_noter(etab, prof, "prof", colle, e4, Some(12.0), false, None).await.is_err(), "e4 n'est pas du trinôme");
    assert!(ent.cpge_colle_noter(etab, prof, "prof", colle, e1, Some(21.0), false, None).await.is_err());
    assert!(ent.cpge_colle_noter(etab, prof, "prof", colle, e1, Some(10.0), true, None).await.is_err(), "absent sans note");
    assert!(ent.cpge_colle_noter(etab, prof, "prof", colle, e1, None, false, None).await.is_err());
    assert_eq!(ent.cpge_colle_noter(etab, prof, "prof", colle, e1, Some(11.5), false, Some("Correct".into())).await.unwrap(), 1);
    assert_eq!(ent.cpge_colle_noter(etab, prof, "prof", colle, e1, Some(13.0), false, Some("Après relecture".into())).await.unwrap(), 2);
    ent.cpge_colle_noter(etab, prof, "prof", colle, e2, None, true, None).await.unwrap();
    let notes = ent.cpge_colle_notes(etab, prof, "prof", colle).await.unwrap();
    assert_eq!(notes.len(), 2);
    assert_eq!(notes.iter().find(|n| n.eleve_id == e1).unwrap().note, Some(13.0), "la dernière version fait foi");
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
    let h = ent.cpge_heures_mois(etab, prof, "prof", mois).await.unwrap();
    assert_eq!(h, vec![HeuresColleur { colleur_agent_id: c1, minutes: 60, colles: 1 }]);
    assert!(ent.cpge_heures_mois(etab, cpe, "cpe", mois).await.unwrap().is_empty());
    assert_eq!(ent.cpge_heures_mois(etab, dir, "direction", mois).await.unwrap().len(), 1);
    // Report avec remplaçant : la colle de la semaine suivante est reportée chez l'autre colleur.
    let suivante = ent
        .cpge_colles_du_jour(etab, dir, "direction", jour + Duration::days(7))
        .await
        .unwrap();
    assert_eq!(suivante.len(), 1);
    assert!(ent.cpge_colle_reporter(etab, prof, "prof", suivante[0].id, " ", None).await.is_err(), "motif obligatoire");
    assert!(matches!(
        ent.cpge_colle_reporter(etab, cpe, "cpe", suivante[0].id, "grève", None).await,
        Err(EntDbError::Forbidden)
    ));
    let nouvelle = ent
        .cpge_colle_reporter(etab, prof, "prof", suivante[0].id, "absence du colleur", Some((suivante[0].creneau_debut + Duration::hours(2), c2)))
        .await
        .unwrap()
        .expect("remplacement");
    assert!(ent.cpge_colles_du_jour(etab, cpe, "cpe", jour + Duration::days(7)).await.unwrap().iter().any(|c| c.id == nouvelle));
    assert!(
        ent.cpge_colle_reporter(etab, prof, "prof", suivante[0].id, "encore", None).await.is_err(),
        "une colle reportée ne se reporte pas deux fois"
    );
    // Nouvelle version (créneau trois semaines plus tard) : la publier remplace la précédente et annule ses colles à venir ;
    // la colle déjà faite reste faite.
    let mut futur = colles[0].clone();
    futur.creneau_debut += Duration::weeks(3);
    let v2 = ent
        .cpge_colloscope_proposer(etab, dir, "direction", unite, annee, (jour, jour + Duration::days(30)), "saisie", &[futur])
        .await
        .unwrap();
    ent.cpge_colloscope_publier(etab, dir, "direction", v2).await.unwrap();
    let versions = ent.cpge_colloscopes(etab, dir, "direction", unite, annee).await.unwrap();
    assert_eq!(versions.iter().map(|c| (c.version, c.etat.as_str())).collect::<Vec<_>>(), vec![(1, "remplace"), (2, "publie")]);
    assert!(ent.cpge_colles_du_jour(etab, dir, "direction", jour + Duration::days(7)).await.unwrap().is_empty(), "colles à venir annulées");
    assert_eq!(ent.cpge_colles_du_jour(etab, dir, "direction", jour).await.unwrap()[0].etat, "faite");
}
