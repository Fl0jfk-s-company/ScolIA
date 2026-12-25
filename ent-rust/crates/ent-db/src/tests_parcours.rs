use super::*;
use crate::documents::{CachetEtablissement, ErreurCachet, Scelle};
use crate::documents_pdf::RenduPdfDocuments;
use crate::documents_repo::Moteur;
use crate::parcours::NouvelleLigne;
use crate::ref_commun::Acteur;
use uuid::Uuid;

struct CachetTest;

impl CachetEtablissement for CachetTest {
    fn sceller(&self, _: Uuid, pdf: &[u8]) -> Result<Scelle, ErreurCachet> {
        Ok(Scelle {
            octets: pdf.to_vec(),
            cle_ref: "cle-test-1".into(),
        })
    }
}

async fn connecter() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    Some(ent)
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str) -> Uuid {
    let email = format!("parcours-{role}-{}@ent.local", Uuid::new_v4().simple());
    ent.register_user(
        &email,
        "MotDePasse-C0-Aa9!",
        Some("Camille Dupont"),
        etab,
        role,
    )
    .await
    .expect("compte")
    .id
}

async fn eleve(ent: &PgEnt, etab: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, classe, date_naissance)
         VALUES ($1, $2, 'Petit', 'Lou', 'actif', '3C', '2000-05-02')",
    )
    .bind(id)
    .bind(etab)
    .execute(ent.pool())
    .await
    .unwrap();
    // Élève majeur : le certificat lui est adressé.
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, eleve_id) VALUES (gen_random_uuid(), $1, 'Petit', 'Lou', $2)")
        .bind(etab)
        .bind(id)
        .execute(ent.pool())
        .await
        .unwrap();
    id
}

#[tokio::test]
async fn parcours_de_la_ligne_a_la_signature_reste_dans_son_etablissement() {
    let Some(ent) = connecter().await else {
        return;
    };
    let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
    let dir = compte(&ent, a, "direction").await;
    let dir_b = compte(&ent, b, "direction").await;
    let famille = compte(&ent, a, "parent").await;
    let e = eleve(&ent, a).await;
    let d = Acteur {
        etablissement_id: a,
        user_id: dir,
        role: "direction",
    };
    let autre = Acteur {
        etablissement_id: b,
        user_id: dir_b,
        role: "direction",
    };
    let parent = Acteur {
        etablissement_id: a,
        user_id: famille,
        role: "parent",
    };

    assert!(ent.parcours_creer(&parent, "Secourisme", "").await.is_err());
    let p = ent.parcours_creer(&d, "Secourisme", "PSC1").await.unwrap();
    let bilan = ent.parcours_inscrire(&d, p, None, &[e]).await.unwrap();
    assert_eq!(bilan.faits, 1);
    assert_eq!(
        ent.parcours_inscrire(&d, p, None, &[e])
            .await
            .unwrap()
            .ignores,
        1
    );
    assert!(ent.parcours_inscrire(&autre, p, None, &[e]).await.is_err());

    let c = ent.parcours_attributions(&d, Some(p)).await.unwrap();
    let id = c[0].id;
    // Sans ligne, rien à signer.
    assert_eq!(
        ent.parcours_soumettre(&d, &[id], &[])
            .await
            .unwrap()
            .ignores,
        1
    );
    let ligne = NouvelleLigne {
        titre: "Gestes qui sauvent".into(),
        periode: "Trimestre 1".into(),
        description: String::new(),
    };
    assert_eq!(
        ent.parcours_ajouter_ligne(&d, &[id], &ligne)
            .await
            .unwrap()
            .faits,
        1
    );
    assert_eq!(
        ent.parcours_soumettre(&d, &[id], &[]).await.unwrap().faits,
        1
    );
    // Figé : plus de ligne, plus de retrait de l'élève.
    assert_eq!(
        ent.parcours_ajouter_ligne(&d, &[id], &ligne)
            .await
            .unwrap()
            .ignores,
        1
    );
    assert!(ent.parcours_desinscrire(&d, id).await.is_err());
    assert_eq!(ent.parcours_attributions(&d, None).await.unwrap().len(), 1);
    assert!(ent
        .parcours_attributions(&autre, Some(p))
        .await
        .unwrap()
        .is_empty());
    assert_eq!(ent.parcours_signer(&autre, &[id]).await.unwrap().ignores, 1);
    assert_eq!(ent.parcours_signer(&d, &[id]).await.unwrap().faits, 1);

    let (rendu, cachet) = (RenduPdfDocuments, CachetTest);
    let moteur = Moteur {
        rendu: &rendu,
        cachet: &cachet,
        url_verification: "https://test.scolia.fr/verifier",
    };
    assert!(ent.parcours_valider(&parent, &[id], &moteur).await.is_err());
    assert_eq!(
        ent.parcours_valider(&autre, &[id], &moteur)
            .await
            .unwrap()
            .ignores,
        1
    );
    assert_eq!(
        ent.parcours_valider(&d, &[id], &moteur)
            .await
            .unwrap()
            .faits,
        1
    );
    let c = ent.parcours_attributions(&d, Some(p)).await.unwrap();
    assert_eq!(c[0].statut, "emis");
    // Rejouer n'émet pas un second certificat, et le parcours est seulement fermé.
    assert_eq!(
        ent.parcours_valider(&d, &[id], &moteur)
            .await
            .unwrap()
            .ignores,
        1
    );
    assert!(!ent.parcours_supprimer(&d, p).await.unwrap());
}
