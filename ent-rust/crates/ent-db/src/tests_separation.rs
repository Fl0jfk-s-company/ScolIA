//! ADM-21 : séparer un foyer, contre la base locale (feature `labo`). Sans `ENT_DATABASE_URL`, les scénarios sont ignorés
//! en local et échouent en CI.

use crate::{EntDbError, PgEnt};
use chrono::Duration;
use ent_auth::Role;
use ent_types::dossier_foyers::{AdresseSaisie, CreerFoyerBody};
use ent_types::dossier_separation::*;
use uuid::Uuid;

struct Labo {
    ent: PgEnt,
    etab: Uuid,
    direction: Uuid,
    parent_compte: Uuid,
}

async fn labo() -> Option<Labo> {
    let url = crate::url_base_de_test()?;
    let ent = PgEnt::connect(&url).await.expect("connexion");
    ent.migrate().await.expect("migrations");
    let cast = ent.seed_labo_cast().await.expect("jeu de labo");
    Some(Labo {
        ent,
        etab: cast.etablissement_id,
        direction: cast.direction.user_id,
        parent_compte: cast.parent_lea.user_id,
    })
}

struct Famille {
    foyer: Uuid,
    pere: Uuid,
    eleve: Uuid,
    lien_mere: Uuid,
    lien_pere: Uuid,
}

fn adresse(voie: &str) -> AdresseSaisie {
    AdresseSaisie {
        voie: Some(voie.into()),
        code_postal: Some("69001".into()),
        commune_libelle: Some("Lyon".into()),
        ..Default::default()
    }
}

/// Deux parents (payeurs à parts égales) et un enfant dans un même foyer, entrés il y a un mois.
async fn famille(l: &Labo) -> Famille {
    let pool = l.ent.pool_verif();
    let (eleve, mere, pere) = (Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4());
    let (lien_mere, lien_pere) = (Uuid::new_v4(), Uuid::new_v4());
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, created_at, updated_at)
         VALUES ($1,$2,'Sepenfant','Ana','preinscrit', now(), now())",
    )
    .bind(eleve)
    .bind(l.etab)
    .execute(pool)
    .await
    .unwrap();
    let partage = format!("foyer-{}@example.invalid", Uuid::new_v4().simple());
    for (id, prenom) in [(mere, "Mere"), (pere, "Pere")] {
        sqlx::query(
            "INSERT INTO ent_personne (id, etablissement_id, nom, prenom, email, source) VALUES ($1,$2,'Sepfamille',$3,$4,'saisie')",
        )
        .bind(id)
        .bind(l.etab)
        .bind(prenom)
        .bind(&partage)
        .execute(pool)
        .await
        .unwrap();
    }
    let (d,): (chrono::NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1)")
        .bind(l.etab)
        .fetch_one(pool)
        .await
        .unwrap();
    let foyer = l
        .ent
        .foyer_creer_for_actor(
            l.etab,
            l.direction,
            Role::Direction.as_str(),
            &CreerFoyerBody {
                membres: vec![mere, pere],
                adresse: Some(adresse("rue Commune")),
                du: Some(d - Duration::days(30)),
                ..Default::default()
            },
        )
        .await
        .expect("foyer")
        .id;
    for (lien, personne, code) in [(lien_mere, mere, "mere"), (lien_pere, pere, "pere")] {
        sqlx::query(
            "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, personne_id, foyer_id, lien, autorite_parentale, est_payeur, part_paiement)
             VALUES ($1,$2,$3,$4,$5,$6,true,true,50)",
        )
        .bind(lien)
        .bind(l.etab)
        .bind(eleve)
        .bind(personne)
        .bind(foyer)
        .bind(code)
        .execute(pool)
        .await
        .unwrap();
    }
    Famille { foyer, pere, eleve, lien_mere, lien_pere }
}

fn saisie(f: &Famille, apercu: bool) -> SeparationBody {
    let courriel = || format!("pere-{}@example.invalid", Uuid::new_v4().simple());
    SeparationBody {
        nouveaux: vec![NouveauFoyerSepareBody {
            libelle: None,
            personnes: vec![f.pere],
            adresse: Some(adresse("rue Neuve")),
        }],
        courriels: vec![CourrielParentBody { personne_id: f.pere, courriel: courriel() }],
        residences: vec![ResidenceSepareeBody {
            eleve_id: f.eleve,
            mode: "principale".into(),
            foyer: 0,
            autre_foyer: None,
            rythme: None,
            fondement: "accord_parents".into(),
        }],
        apercu,
        ..Default::default()
    }
}

async fn foyer_du_lien(l: &Labo, lien: Uuid) -> Uuid {
    let (f,): (Uuid,) = sqlx::query_as("SELECT foyer_id FROM ent_eleve_lien WHERE id = $1")
        .bind(lien)
        .fetch_one(l.ent.pool_verif())
        .await
        .unwrap();
    f
}

async fn separer(l: &Labo, f: &Famille, b: &SeparationBody) -> Result<SeparationResultatDto, EntDbError> {
    l.ent
        .foyer_separer_for_actor(l.etab, l.direction, Role::Direction.as_str(), f.foyer, b)
        .await
}

#[tokio::test]
async fn apercu_puis_separation_sans_rien_perdre() {
    let Some(l) = labo().await else { return };
    let f = famille(&l).await;

    let vu = separer(&l, &f, &saisie(&f, true)).await.expect("aperçu");
    assert!(vu.apercu);
    assert_eq!(vu.foyers.len(), 2);
    assert_eq!(foyer_du_lien(&l, f.lien_pere).await, f.foyer, "l'aperçu n'écrit rien");

    let mandat = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_fac_sepa_mandat (id, etablissement_id, foyer_id, rum, iban, titulaire, statut, signe_at)
         VALUES ($1, $2, $3, 'S-' || $1::text, 'FR7630006000011234567890189', 'M. et Mme', 'actif', now())",
    )
    .bind(mandat)
    .bind(l.etab)
    .bind(f.foyer)
    .execute(l.ent.pool_verif())
    .await
    .unwrap();
    let fait = separer(&l, &f, &saisie(&f, false)).await.expect("séparation");
    let (invite,): (bool,) = sqlx::query_as("SELECT invitation_resigner_le IS NOT NULL FROM ent_fac_sepa_mandat WHERE id = $1")
        .bind(mandat)
        .fetch_one(l.ent.pool_verif())
        .await
        .unwrap();
    assert!(invite, "PAY-221 : le mandat du foyer d'origine fait l'objet d'une invitation");
    let neuf = fait.foyers[1].foyer_id;
    assert_eq!(fait.foyers[0].foyer_id, f.foyer, "le débiteur d'origine reste");
    assert_eq!(foyer_du_lien(&l, f.lien_pere).await, neuf);
    assert_eq!(foyer_du_lien(&l, f.lien_mere).await, f.foyer);
    let (membres,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_foyer_membre WHERE personne_id = $1")
        .bind(f.pere)
        .fetch_one(l.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(membres, 2, "l'ancienne appartenance est close, pas effacée");
    let (adresse_pere,): (Option<String>,) = sqlx::query_as("SELECT adresse FROM ent_personne WHERE id = $1")
        .bind(f.pere)
        .fetch_one(l.ent.pool_verif())
        .await
        .unwrap();
    assert!(adresse_pere.is_some_and(|a| a.contains("rue Neuve")));
    let charges: Vec<(String,)> = sqlx::query_as(
        "SELECT payload::text FROM ent_metier_event WHERE etablissement_id = $1 AND type = 'foyer.separe' AND aggregate_id = $2",
    )
    .bind(l.etab)
    .bind(f.foyer)
    .fetch_all(l.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(charges.len(), 1);
    assert!(!charges[0].0.contains("rue") && !charges[0].0.contains('@') && !charges[0].0.contains("Sepfamille"));
}

#[tokio::test]
async fn refus_email_partage_parent_et_date_a_venir() {
    let Some(l) = labo().await else { return };
    let f = famille(&l).await;

    let mut sans_email = saisie(&f, false);
    sans_email.courriels.clear();
    assert!(separer(&l, &f, &sans_email).await.is_err(), "un e-mail par parent (D-014)");

    let mut demain = saisie(&f, false);
    let (d,): (chrono::NaiveDate,) = sqlx::query_as("SELECT ent_aujourdhui_etab($1)")
        .bind(l.etab)
        .fetch_one(l.ent.pool_verif())
        .await
        .unwrap();
    demain.date_effet = Some(d + Duration::days(1));
    assert!(separer(&l, &f, &demain).await.is_err());

    let parent = l
        .ent
        .foyer_separer_for_actor(l.etab, l.parent_compte, Role::Parent.as_str(), f.foyer, &saisie(&f, true))
        .await;
    assert!(matches!(parent, Err(EntDbError::Forbidden)), "réservé à personnes.gerer");
    assert_eq!(foyer_du_lien(&l, f.lien_pere).await, f.foyer);
}

#[tokio::test]
async fn adresse_protegee_sans_adresse_ecrite() {
    let Some(l) = labo().await else { return };
    let f = famille(&l).await;
    sqlx::query(
        "INSERT INTO ent_adresse_protegee (id, etablissement_id, personne_id, adresse, origine) VALUES (gen_random_uuid(), $1, $2, 'enc:v1:x', 'saisie')",
    )
    .bind(l.etab)
    .bind(f.pere)
    .execute(l.ent.pool_verif())
    .await
    .unwrap();

    assert!(separer(&l, &f, &saisie(&f, false)).await.is_err(), "aucune adresse en clair");
    let mut b = saisie(&f, false);
    b.nouveaux[0].adresse = None;
    let fait = separer(&l, &f, &b).await.expect("séparation sans adresse");
    let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_foyer_adresse WHERE foyer_id = $1")
        .bind(fait.foyers[1].foyer_id)
        .fetch_one(l.ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(n, 0);
}
