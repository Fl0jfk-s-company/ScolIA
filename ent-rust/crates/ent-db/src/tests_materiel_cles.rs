//! Socle 44, lot RM5 (migration 7482) : clés et casiers. Contre la base locale de test (feature `labo`).

use crate::tests_voyages_v0a::compte;
use crate::tests_voyages_v0d::cadre;
use ent_auth::Role;
use ent_types::materiel_cles::*;
use uuid::Uuid;

fn remise(cles: Vec<Uuid>, user: Uuid) -> RemiseSaisieDto {
    RemiseSaisieDto {
        cle_ids: cles,
        trousseau_id: None,
        user_id: user,
        retour_prevu: None,
        detenteur_externe: None,
        signee_papier: false,
    }
}

#[tokio::test]
async fn cles_organigramme_remise_accuse_perte() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let sec = c.a(c.sec, Role::Administratif);
    let prof = c.a(c.prof, Role::Prof);

    let serrure = c
        .ent
        .cles_serrure_creer(
            &dir,
            SerrureSaisieDto {
                code: "B12".into(),
                libelle: "Salle B12".into(),
                salle_id: None,
            },
        )
        .await
        .unwrap();
    let saisie = |e: &str, t: &str| CleSaisieDto {
        etiquette: e.into(),
        libelle: "Clé".into(),
        type_cle: t.into(),
        serrure_ids: vec![serrure],
    };
    assert!(c
        .ent
        .cles_creer(&prof, saisie("CLE-1", "salle"))
        .await
        .is_err());
    let cle = c
        .ent
        .cles_creer(&sec, saisie("CLE-1", "salle"))
        .await
        .unwrap();
    let passe = c
        .ent
        .cles_creer(&sec, saisie("PG-1", "passe_general"))
        .await
        .unwrap();

    // Passe général : direction seulement ; rien n'est remis si une clé du lot est refusée.
    assert!(c
        .ent
        .cles_remettre(&sec, remise(vec![cle, passe], c.prof))
        .await
        .is_err());
    assert!(c.ent.cles_miennes(&prof).await.unwrap().cles.is_empty());
    let prets = c
        .ent
        .cles_remettre(&dir, remise(vec![cle], c.prof))
        .await
        .unwrap();
    assert!(
        c.ent
            .cles_remettre(&dir, remise(vec![cle], c.prof2))
            .await
            .is_err(),
        "un seul détenteur"
    );

    let miennes = c.ent.cles_miennes(&prof).await.unwrap();
    assert_eq!(miennes.cles.len(), 1);
    assert_eq!(miennes.cles[0].ouvre, vec!["Salle B12".to_string()]);
    assert!(!miennes.cles[0].recue);
    assert!(c
        .ent
        .cles_accuser(&c.a(c.prof2, Role::Prof), prets[0])
        .await
        .is_err());
    c.ent.cles_accuser(&prof, prets[0]).await.unwrap();
    assert!(c.ent.cles_miennes(&prof).await.unwrap().cles[0].recue);

    // Perte : le détenteur la déclare, un tiers non ; la décision ouvre une intervention.
    let perte = || PerteSaisieDto {
        cle_id: cle,
        circonstances: None,
    };
    assert!(c
        .ent
        .cles_perte_declarer(&c.a(c.prof2, Role::Prof), perte())
        .await
        .is_err());
    let id = c.ent.cles_perte_declarer(&prof, perte()).await.unwrap();
    assert!(c.ent.cles_miennes(&prof).await.unwrap().cles.is_empty());
    assert!(c
        .ent
        .cles_perte_decider(&prof, id, "sans_suite")
        .await
        .is_err());
    c.ent
        .cles_perte_decider(&sec, id, "changer_serrures")
        .await
        .unwrap();
    assert!(c
        .ent
        .cles_perte_decider(&sec, id, "sans_suite")
        .await
        .is_err());
    assert_eq!(
        c.ent
            .materiel_interventions(&dir, true)
            .await
            .unwrap()
            .len(),
        1
    );
}

#[tokio::test]
async fn casiers_attribution_code_et_cloisonnement() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let parent = c.a(c.parent, Role::Parent);
    let serie = CasiersSaisieDto {
        prefixe: "A".into(),
        de: 1,
        a: 2,
        lieu_libelle: None,
        public: "eleve".into(),
        fermeture: "code".into(),
    };
    assert!(c.ent.casiers_creer(&parent, serie.clone()).await.is_err());
    assert_eq!(
        c.ent
            .casiers_creer(&dir, serie.clone())
            .await
            .unwrap()
            .faits,
        2
    );
    assert_eq!(c.ent.casiers_creer(&dir, serie).await.unwrap().faits, 0);

    // Campagne : trois élèves, deux casiers.
    let lot = c
        .ent
        .casiers_attribuer_classe(&dir, c.classe)
        .await
        .unwrap();
    assert_eq!((lot.faits, lot.restants), (2, 1));

    let t = c.ent.casiers_tableau(&dir).await.unwrap();
    let premier = t.casiers[0].clone();
    let attribution = premier.attribution_id.unwrap();

    let eleve_user = compte(&c.ent, c.etab, "eleve").await;
    let porteur: Uuid =
        sqlx::query_scalar("SELECT eleve_id FROM ent_materiel_cles_attribution WHERE id = $1")
            .bind(attribution)
            .fetch_one(c.ent.pool_verif())
            .await
            .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1, $2, $3)",
    )
    .bind(c.etab)
    .bind(porteur)
    .bind(eleve_user)
    .execute(c.ent.pool_verif())
    .await
    .unwrap();
    let moi = c
        .ent
        .cles_miennes(&c.a(eleve_user, Role::Eleve))
        .await
        .unwrap();
    assert_eq!(moi.casiers.len(), 1);
    assert_eq!(moi.casiers[0].numero, "A1");
    assert!(c
        .ent
        .cles_miennes(&parent)
        .await
        .unwrap()
        .casiers
        .is_empty());

    // Dégradation sans observation refusée ; après libération, le code est à changer avant de réattribuer.
    let lib = |constat: &str, obs: Option<&str>| LiberationSaisieDto {
        constat: constat.into(),
        observation: obs.map(Into::into),
    };
    assert!(c
        .ent
        .casiers_liberer(&dir, attribution, lib("degrade", None))
        .await
        .is_err());
    c.ent
        .casiers_liberer(&dir, attribution, lib("bon", None))
        .await
        .unwrap();
    let saisie = AttributionSaisieDto {
        eleve_id: Some(porteur),
        user_id: None,
        constat: None,
        observation: None,
    };
    assert!(c
        .ent
        .casiers_attribuer(&dir, premier.id, saisie.clone())
        .await
        .is_err());
    let v = c.ent.casiers_tableau(&dir).await.unwrap().casiers[0].version;
    c.ent
        .casiers_etat(
            &dir,
            premier.id,
            CasierEtatDto {
                etat: "actif".into(),
                code_change: true,
                version: v,
            },
        )
        .await
        .unwrap();
    c.ent
        .casiers_attribuer(&dir, premier.id, saisie)
        .await
        .unwrap();
}
