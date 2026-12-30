//! Socle 22, lot C7b : éléments adaptés d'un dispositif (CMP-110, CMP-136, CMP-258). Tests contre la base locale de test
//! (feature `labo`). Sans `ENT_DATABASE_URL`, scénarios ignorés.

use crate::competences_c1::{AjouterElement, CreerReferentiel};
use crate::competences_c2::Positionner;
use crate::competences_c7b::AdapterElement;
use crate::inclusion_in8a::{EntreeCollectif, NouveauCollectif};
use crate::service::EntDbError;
use crate::tests_evaluations::{labo, monde};
use uuid::Uuid;

fn item(code: &str) -> AjouterElement {
    AjouterElement {
        parent_id: None,
        nature: "item".into(),
        code: code.into(),
        libelle_officiel: format!("Officiel {code}"),
        libelle_famille: Some(format!("Famille {code}")),
        composante: Some("d2".into()),
        ordre: None,
        niveaux: vec![],
    }
}

fn pos(eleve: Uuid, element: Uuid) -> Positionner {
    Positionner {
        eleve_id: eleve,
        element_id: element,
        date: None,
        statut: "positionne".into(),
        niveau: Some("fragile".into()),
        motif: None,
    }
}

pub(crate) async fn agent_de(ent: &crate::service::PgEnt, etab: Uuid, user: Uuid) -> Uuid {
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
    .bind(format!("Coord7b {personne}"))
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

#[tokio::test]
async fn le_coordonnateur_adapte_un_element_et_positionne_les_eleves_de_son_dispositif() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let m = monde(&ent, &cast).await;
    let (etab, dir, cpe, eleve, autre_eleve) = (
        m.etab,
        cast.direction.user_id,
        cast.cpe.user_id,
        m.eleves[0],
        m.eleves[1],
    );
    let sel = &Uuid::new_v4().simple().to_string()[..6];
    let r = ent
        .competences_referentiel_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerReferentiel {
                code: format!("A{sel}"),
                libelle: "Référentiel".into(),
                matiere_id: None,
                diplome_code: None,
            },
        )
        .await
        .unwrap();
    let v = r.versions[0].id;
    let ordinaire = ent
        .competences_element_ajouter_for_actor(etab, dir, "direction", v, item("ORD"))
        .await
        .unwrap();

    // Un personnel qui ne coordonne aucun dispositif ne crée pas d'élément adapté.
    let cmd = || AdapterElement {
        code: "ORD-ULIS".into(),
        libelle_officiel: "Lire un court texte avec aide".into(),
        libelle_famille: None,
    };
    assert!(matches!(
        ent.competences_element_adapter_for_actor(etab, cpe, "cpe", ordinaire.id, cmd())
            .await,
        Err(EntDbError::Forbidden)
    ));

    assert!(
        !ent.competences_version_for_actor(etab, cpe, "cpe", v)
            .await
            .unwrap()
            .peut_adapter
    );

    // Le coordonnateur d'un dispositif ouvert le peut, dans un brouillon seulement.
    let agent = agent_de(&ent, etab, cpe).await;
    let collectif = ent
        .inclusion_collectif_creer_for_actor(
            etab,
            dir,
            "direction",
            NouveauCollectif {
                nature: "ulis".into(),
                libelle: format!("ULIS-{sel}"),
                coordonnateur_agent_id: Some(agent),
            },
        )
        .await
        .unwrap();
    ent.inclusion_collectif_entrer_for_actor(
        etab,
        dir,
        "direction",
        collectif,
        EntreeCollectif { eleve_id: eleve },
    )
    .await
    .unwrap();
    assert!(
        ent.competences_version_for_actor(etab, cpe, "cpe", v)
            .await
            .unwrap()
            .peut_adapter
    );
    let ada = ent
        .competences_element_adapter_for_actor(etab, cpe, "cpe", ordinaire.id, cmd())
        .await
        .unwrap();
    assert_eq!(
        (ada.composante.as_deref(), ada.libelle_famille.as_deref()),
        (Some("d2"), Some("Famille ORD")),
        "même composante, libellé famille de l'ordinaire : jamais « adapté »"
    );
    // Code déjà pris, ou élément adapté pris pour ordinaire : refusé.
    assert!(ent
        .competences_element_adapter_for_actor(etab, cpe, "cpe", ordinaire.id, cmd())
        .await
        .is_err());
    assert!(ent
        .competences_element_adapter_for_actor(
            etab,
            cpe,
            "cpe",
            ada.id,
            AdapterElement {
                code: "X2".into(),
                libelle_officiel: "x".into(),
                libelle_famille: None
            }
        )
        .await
        .is_err());
    let lien: i64 = sqlx::query_scalar("SELECT count(*) FROM cmp_element_adapte_de WHERE etablissement_id = $1 AND element_id = $2 AND ordinaire_element_id = $3")
        .bind(etab)
        .bind(ada.id)
        .bind(ordinaire.id)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(lien, 1);
    ent.competences_version_publier_for_actor(etab, dir, "direction", v)
        .await
        .unwrap();
    // Version publiée : plus d'adaptation.
    assert!(ent
        .competences_element_adapter_for_actor(
            etab,
            cpe,
            "cpe",
            ordinaire.id,
            AdapterElement {
                code: "ORD-2".into(),
                libelle_officiel: "y".into(),
                libelle_famille: None
            }
        )
        .await
        .is_err());

    // CMP-136 : le coordonnateur positionne un élève de son dispositif sur l'élément adapté, pas sur l'ordinaire,
    // pas un élève hors dispositif.
    let p = ent
        .competences_positionner_for_actor(etab, cpe, "cpe", pos(eleve, ada.id))
        .await
        .unwrap();
    assert_eq!(p.niveau_code.as_deref(), Some("fragile"));
    assert!(matches!(
        ent.competences_positionner_for_actor(etab, cpe, "cpe", pos(eleve, ordinaire.id))
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.competences_positionner_for_actor(etab, cpe, "cpe", pos(autre_eleve, ada.id))
            .await,
        Err(EntDbError::Forbidden)
    ));
    // §15.2 : le coordonnateur lit les élèves de son dispositif, pas les autres.
    assert_eq!(
        ent.competences_positionnements_eleve_for_actor(etab, cpe, "cpe", eleve, None)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(matches!(
        ent.competences_positionnements_eleve_for_actor(etab, cpe, "cpe", autre_eleve, None)
            .await,
        Err(EntDbError::Forbidden)
    ));

    // Le lien suit les deux éléments dans le brouillon suivant.
    let b = ent
        .competences_brouillon_ouvrir_for_actor(etab, dir, "direction", r.id)
        .await
        .unwrap();
    let neuf_ord = b.elements.iter().find(|x| x.code == "ORD").unwrap().id;
    let neuf_ada = b.elements.iter().find(|x| x.code == "ORD-ULIS").unwrap();
    assert!(neuf_ada.adapte);
    let lien: i64 = sqlx::query_scalar("SELECT count(*) FROM cmp_element_adapte_de WHERE etablissement_id = $1 AND element_id = $2 AND ordinaire_element_id = $3")
        .bind(etab)
        .bind(neuf_ada.id)
        .bind(neuf_ord)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    assert_eq!(lien, 1);
}
