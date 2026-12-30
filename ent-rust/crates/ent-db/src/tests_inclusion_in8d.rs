//! Socle 35 inclusion, IN8b suite : modèles de documents traduits (INC-237), éprouvé contre PostgreSQL (feature
//! `labo`). Sans `ENT_DATABASE_URL`, ignoré.

use super::tests_sante_s3::{interdit, labo, refus};
use crate::inclusion_in8a::NouveauCollectif;
use crate::inclusion_in8d::{FiltreModeles, NouveauModele};
use crate::service::{EntDbError, PgEnt};
use uuid::Uuid;

async fn agent_de(ent: &PgEnt, etab: Uuid, user: Uuid) -> Uuid {
    let pool = ent.pool_verif();
    let existant: Option<Uuid> = sqlx::query_scalar(
        "SELECT g.id FROM ent_agent g JOIN ent_personne p ON p.etablissement_id = g.etablissement_id AND p.id = g.personne_id
          WHERE g.etablissement_id = $1 AND p.user_id = $2")
        .bind(etab).bind(user).fetch_optional(pool).await.unwrap();
    if let Some(id) = existant {
        return id;
    }
    let personne = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_personne (id, etablissement_id, nom, user_id) VALUES ($1, $2, $3, $4)",
    )
    .bind(personne)
    .bind(etab)
    .bind(format!("Coord8d {personne}"))
    .bind(user)
    .execute(pool)
    .await
    .unwrap();
    let agent = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_agent (id, etablissement_id, personne_id, source) VALUES ($1, $2, $3, 'saisie')")
        .bind(agent).bind(etab).bind(personne).execute(pool).await.unwrap();
    agent
}

fn modele(code: &str, langue: &str, texte: &str) -> NouveauModele {
    NouveauModele {
        code: code.into(),
        langue: langue.into(),
        texte: texte.into(),
    }
}

fn filtre(code: &str, langue: &str) -> FiltreModeles {
    FiltreModeles {
        code: Some(code.into()),
        langue: Some(langue.into()),
    }
}

#[tokio::test]
async fn in8d_inc237_modeles_traduits_valides() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let etab = cast.etablissement_id;
    let (dir, cpe, compta, par) = (
        cast.direction.user_id,
        cast.cpe.user_id,
        cast.compta.user_id,
        cast.parent_lea.user_id,
    );
    let prof = cast.profs[0].user_id;
    // Une langue propre au test pour ne pas dépendre des autres passages sur la même base.
    let sel = Uuid::new_v4().simple().to_string();
    let langue: String = sel
        .chars()
        .filter(|c| c.is_ascii_lowercase())
        .take(3)
        .collect();
    let langue = if langue.len() >= 2 {
        langue
    } else {
        "zzz".to_string()
    };

    // Création : la gestion seulement ; document, langue et texte contrôlés.
    assert!(interdit(
        ent.inclusion_modele_traduit_creer_for_actor(
            etab,
            par,
            "parent",
            modele("invitation_ess", &langue, "Bonjour")
        )
        .await
    ));
    assert!(interdit(
        ent.inclusion_modele_traduit_creer_for_actor(
            etab,
            prof,
            "prof",
            modele("invitation_ess", &langue, "Bonjour")
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_modele_traduit_creer_for_actor(
            etab,
            dir,
            "direction",
            modele("inconnu", &langue, "Bonjour")
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_modele_traduit_creer_for_actor(
            etab,
            dir,
            "direction",
            modele("invitation_ess", "FR", "Bonjour")
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_modele_traduit_creer_for_actor(
            etab,
            dir,
            "direction",
            modele("invitation_ess", "f", "Bonjour")
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_modele_traduit_creer_for_actor(
            etab,
            dir,
            "direction",
            modele("invitation_ess", &langue, "   ")
        )
        .await
    ));
    assert!(refus(
        ent.inclusion_modele_traduit_creer_for_actor(
            etab,
            dir,
            "direction",
            modele("invitation_ess", &langue, &"x".repeat(8001))
        )
        .await
    ));

    // Une correction crée la version suivante ; la lecture rend la dernière.
    let v1 = ent
        .inclusion_modele_traduit_creer_for_actor(
            etab,
            dir,
            "direction",
            modele("invitation_ess", &langue, "Texte un"),
        )
        .await
        .unwrap();
    assert_eq!(v1.version, 1);
    let v2 = ent
        .inclusion_modele_traduit_creer_for_actor(
            etab,
            dir,
            "direction",
            modele("invitation_ess", &langue, "Texte deux"),
        )
        .await
        .unwrap();
    assert_eq!(v2.version, 2);
    let l = ent
        .inclusion_modeles_traduits_for_actor(
            etab,
            dir,
            "direction",
            filtre("invitation_ess", &langue),
        )
        .await
        .unwrap();
    assert_eq!(l.len(), 1);
    assert_eq!((l[0].version, l[0].texte.as_str()), (2, "Texte deux"));
    // Un autre document ou une autre langue : liste vide, pas d'erreur (la langue de l'établissement reste le défaut).
    assert!(ent
        .inclusion_modeles_traduits_for_actor(
            etab,
            dir,
            "direction",
            filtre("accord_famille", &langue)
        )
        .await
        .unwrap()
        .is_empty());

    // Ajout seul : le texte validé ne se modifie ni ne se supprime.
    assert!(
        sqlx::query("UPDATE ent_inc_modele_traduit SET texte = 'piraté' WHERE id = $1")
            .bind(v1.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_inc_modele_traduit WHERE id = $1")
            .bind(v1.id)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    // Lecture : gestion, ou coordonnateur d'un dispositif UPE2A ouvert ; pas les autres personnels, pas les familles.
    assert!(interdit(
        ent.inclusion_modeles_traduits_for_actor(etab, par, "parent", FiltreModeles::default())
            .await
    ));
    assert!(interdit(
        ent.inclusion_modeles_traduits_for_actor(etab, compta, "compta", FiltreModeles::default())
            .await
    ));
    assert!(matches!(
        ent.inclusion_modeles_traduits_for_actor(etab, cpe, "cpe", FiltreModeles::default())
            .await,
        Err(EntDbError::Forbidden)
    ));
    let agent_cpe = agent_de(&ent, etab, cpe).await;
    ent.inclusion_collectif_creer_for_actor(
        etab,
        dir,
        "direction",
        NouveauCollectif {
            nature: "upe2a".into(),
            libelle: format!("P8d-{sel}"),
            coordonnateur_agent_id: Some(agent_cpe),
        },
    )
    .await
    .unwrap();
    let l = ent
        .inclusion_modeles_traduits_for_actor(etab, cpe, "cpe", filtre("invitation_ess", &langue))
        .await
        .unwrap();
    assert_eq!(l.len(), 1, "le coordonnateur UPE2A lit");
}

/// Parité avec le web : la liste fermée des documents et la borne du texte sont celles d'`ent-types` (le web les
/// affiche et les contrôle avant l'envoi).
#[test]
fn in8d_parite_documents_et_borne_avec_ent_types() {
    assert_eq!(
        crate::inclusion_in8d::DOCUMENTS,
        ent_types::inclusion::DOCUMENTS_MODELES
    );
    assert_eq!(
        crate::inclusion_in8d::TEXTE_MAX,
        ent_types::inclusion::TEXTE_MODELE_MAX
    );
}
