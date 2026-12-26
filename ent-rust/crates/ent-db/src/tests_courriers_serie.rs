use super::*;
use crate::courriers_serie::{courrier_deposable, courrier_en_serie, courrier_sensible};
use crate::documents::{CachetEtablissement, ErreurCachet, Scelle};
use crate::documents_coffre::FiltreCoffre;
use crate::documents_pdf::RenduPdfDocuments;
use crate::documents_repo::Moteur;
use crate::ref_commun::Acteur;
use ent_courriers::{modele, MODELES};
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

const PDF: &[u8] = b"%PDF-1.4\n<< /Type /Pages /Count 1 >>\n%%EOF";

async fn connecter() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    Some(ent)
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str) -> Uuid {
    let email = format!("serie-{role}-{}@ent.local", Uuid::new_v4().simple());
    ent.register_user(
        &email,
        "MotDePasse-C0-Aa9!",
        Some("Compte Test"),
        etab,
        role,
    )
    .await
    .expect("compte")
    .id
}

async fn eleve(ent: &PgEnt, etab: Uuid, nom: &str, naissance: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, classe, date_naissance)
         VALUES ($1, $2, $3, 'Lou', 'actif', '3C', $4::text::date)",
    )
    .bind(id)
    .bind(etab)
    .bind(nom)
    .bind(naissance)
    .execute(ent.pool())
    .await
    .unwrap();
    id
}

/// (personne, compte) d'un responsable.
async fn parent(ent: &PgEnt, etab: Uuid, eleve: Uuid, nom: &str) -> (Uuid, Uuid) {
    let user = compte(ent, etab, "parent").await;
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, user_id) VALUES ($1, $2, $3, 'Camille', $4)")
        .bind(id)
        .bind(etab)
        .bind(nom)
        .bind(user)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query("INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, personne_id, lien) VALUES (gen_random_uuid(), $1, $2, $3, $4, 'mere')")
        .bind(etab)
        .bind(eleve)
        .bind(user)
        .bind(id)
        .execute(ent.pool())
        .await
        .unwrap();
    (id, user)
}

async fn ecarter(ent: &PgEnt, etab: Uuid, personne: Uuid) {
    sqlx::query("UPDATE ent_eleve_lien SET suspendu_le = now(), suspension_motif = 'décision du juge' WHERE etablissement_id = $1 AND personne_id = $2")
        .bind(etab)
        .bind(personne)
        .execute(ent.pool())
        .await
        .unwrap();
}

async fn coffre(ent: &PgEnt, etab: Uuid, user: Uuid) -> usize {
    let a = Acteur {
        etablissement_id: etab,
        user_id: user,
        role: "parent",
    };
    ent.coffre_for_actor(&a, &FiltreCoffre::default())
        .await
        .unwrap()
        .len()
}

#[tokio::test]
async fn depot_reserve_aux_responsables_de_l_enfant_sans_le_parent_ecarte() {
    let Some(ent) = connecter().await else { return };
    let a = Uuid::new_v4();
    let dir = compte(&ent, a, "direction").await;
    let d = Acteur {
        etablissement_id: a,
        user_id: dir,
        role: "direction",
    };
    let e1 = eleve(&ent, a, "Petit", "2013-05-02").await;
    let e2 = eleve(&ent, a, "Durand", "2013-06-02").await;
    let (_, mere) = parent(&ent, a, e1, "Petit").await;
    let (pere_personne, pere) = parent(&ent, a, e1, "Grand").await;
    let (_, voisin) = parent(&ent, a, e2, "Durand").await;
    ecarter(&ent, a, pere_personne).await;

    let m = modele("certificat_radiation").unwrap();
    let liste = ent
        .courrier_serie_eleves(&d, m, Some("3C"), &[])
        .await
        .unwrap();
    assert_eq!(liste.len(), 2);
    let dest = ent.courrier_destinataires_depot(&d, m, e1).await.unwrap();
    assert_eq!(dest.len(), 1, "le parent écarté n'est pas destinataire");

    let moteur = Moteur {
        rendu: &RenduPdfDocuments,
        cachet: &CachetTest,
        url_verification: "https://exemple.invalid/verifier",
    };
    let deposer = |x| {
        ent.courrier_deposer(
            &d,
            m,
            e1,
            "Certificat de radiation",
            x,
            PDF.to_vec(),
            &moteur,
        )
    };
    assert!(deposer(dest[0].clone()).await.unwrap());
    assert!(!deposer(dest[0].clone()).await.unwrap(), "pas de doublon");

    assert_eq!(coffre(&ent, a, mere).await, 1);
    assert_eq!(coffre(&ent, a, pere).await, 0);
    assert_eq!(coffre(&ent, a, voisin).await, 0, "un autre enfant");
    // Un parent écarté après le dépôt ne le lit plus.
    let (personne_mere,): (Uuid,) =
        sqlx::query_as("SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2")
            .bind(a)
            .bind(mere)
            .fetch_one(ent.pool())
            .await
            .unwrap();
    ecarter(&ent, a, personne_mere).await;
    assert_eq!(coffre(&ent, a, mere).await, 0);
}

#[tokio::test]
async fn financier_au_payeur_majeur_a_lui_meme_et_droits_du_lot() {
    let Some(ent) = connecter().await else { return };
    let a = Uuid::new_v4();
    let dir = compte(&ent, a, "direction").await;
    let famille = compte(&ent, a, "parent").await;
    let d = Acteur {
        etablissement_id: a,
        user_id: dir,
        role: "direction",
    };
    let f = Acteur {
        etablissement_id: a,
        user_id: famille,
        role: "parent",
    };
    let e = eleve(&ent, a, "Petit", "2013-05-02").await;
    let (payeur, _) = parent(&ent, a, e, "Petit").await;
    parent(&ent, a, e, "Grand").await;
    sqlx::query("UPDATE ent_eleve_lien SET est_payeur = true WHERE etablissement_id = $1 AND personne_id = $2")
        .bind(a)
        .bind(payeur)
        .execute(ent.pool())
        .await
        .unwrap();
    let finance = modele("attestation_frais_payes").unwrap();
    let dest = ent
        .courrier_destinataires_depot(&d, finance, e)
        .await
        .unwrap();
    assert_eq!(dest.len(), 1);
    assert_eq!(dest[0].personne_id, Some(payeur));

    let majeur = eleve(&ent, a, "Ancien", "2000-05-02").await;
    parent(&ent, a, majeur, "Ancien").await;
    let soi = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, eleve_id) VALUES ($1, $2, 'Ancien', 'Lou', $3)")
        .bind(soi)
        .bind(a)
        .bind(majeur)
        .execute(ent.pool())
        .await
        .unwrap();
    let dest = ent
        .courrier_destinataires_depot(&d, modele("certificat_radiation").unwrap(), majeur)
        .await
        .unwrap();
    assert_eq!(dest.len(), 1);
    assert_eq!(dest[0].personne_id, Some(soi));

    assert!(courrier_sensible(modele("relance_absences").unwrap()));
    assert!(courrier_sensible(modele("reponse_aide").unwrap()));
    assert!(!courrier_sensible(finance));
    assert!(!courrier_en_serie(modele("appel_secours").unwrap()));
    assert!(ent
        .courrier_serie_eleves(&f, finance, Some("3C"), &[])
        .await
        .is_err());
    // Un autre établissement ne voit aucun de ces élèves.
    let b = Uuid::new_v4();
    let dir_b = compte(&ent, b, "direction").await;
    let autre = Acteur {
        etablissement_id: b,
        user_id: dir_b,
        role: "direction",
    };
    assert!(ent
        .courrier_serie_eleves(&autre, finance, Some("3C"), &[e])
        .await
        .unwrap()
        .is_empty());
    assert!(ent
        .courrier_destinataires_depot(&autre, finance, e)
        .await
        .is_err());
}

/// Un document adressé à une autorité ou à un tiers ne se dépose pas aux familles : il porte par exemple les adresses
/// des deux parents. Tout nouveau modèle en série doit être classé ici.
#[tokio::test]
async fn un_document_adresse_a_un_tiers_ne_se_depose_pas() {
    let tiers = [
        "fiche_signalement_absenteisme",
        "bordereau_dossier",
        "recu_don",
    ];
    for m in MODELES
        .iter()
        .flat_map(|l| l.iter())
        .filter(|m| courrier_en_serie(m))
    {
        assert_eq!(
            courrier_deposable(m),
            !tiers.contains(&m.code),
            "{}",
            m.code
        );
    }
    let Some(ent) = connecter().await else { return };
    let a = Uuid::new_v4();
    let dir = compte(&ent, a, "direction").await;
    let d = Acteur {
        etablissement_id: a,
        user_id: dir,
        role: "direction",
    };
    let e = eleve(&ent, a, "Petit", "2013-05-02").await;
    let (personne, mere) = parent(&ent, a, e, "Petit").await;
    let moteur = Moteur {
        rendu: &RenduPdfDocuments,
        cachet: &CachetTest,
        url_verification: "https://exemple.invalid/verifier",
    };
    for code in tiers {
        let m = modele(code).unwrap();
        assert!(ent.courrier_destinataires_depot(&d, m, e).await.is_err());
        let dest = crate::documents_repo::DestinataireDoc {
            personne_id: Some(personne),
            agent_id: None,
            nom: None,
            adresse: None,
            au_coffre: true,
        };
        assert!(ent
            .courrier_deposer(&d, m, e, m.titre, dest, PDF.to_vec(), &moteur)
            .await
            .is_err());
    }
    assert_eq!(coffre(&ent, a, mere).await, 0);
}
