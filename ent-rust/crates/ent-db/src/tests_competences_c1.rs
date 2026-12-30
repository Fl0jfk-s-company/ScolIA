//! Socle 22, lot C1 : référentiel national, référentiels versionnés de l'établissement, paramètres de l'année. Tests
//! d'attaque et de parcours contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL`, scénarios ignorés.

use super::*;
use crate::competences_c1::{AjouterElement, CreerReferentiel, ModifierElement, ReglerParametre};
use crate::tests_evaluations::labo;
use sqlx::Row;
use uuid::Uuid;

fn el(nature: &str, code: &str, composante: Option<&str>) -> AjouterElement {
    AjouterElement {
        parent_id: None,
        nature: nature.into(),
        code: code.into(),
        libelle_officiel: format!("Libellé {code}"),
        libelle_famille: Some(format!("Pour la famille {code}")),
        composante: composante.map(str::to_string),
        ordre: None,
        niveaux: vec![],
    }
}

async fn niveau(ent: &PgEnt, etab: Uuid, code: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1, $2, $3, $3)",
    )
    .bind(id)
    .bind(etab)
    .bind(format!("{code}{}", &id.simple().to_string()[..4]))
    .execute(ent.pool_verif())
    .await
    .unwrap();
    id
}

#[tokio::test]
async fn le_referentiel_national_se_lit_et_ne_se_reecrit_pas() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    for (user, role) in [(dir, "direction"), (prof, "prof")] {
        let n = ent
            .competences_national_for_actor(etab, user, role)
            .await
            .unwrap_or_else(|e| panic!("{role} : {e:?}"));
        assert_eq!(
            n.composantes.len(),
            8,
            "les 8 composantes du socle (D. 311-7)"
        );
        assert_eq!(
            n.composantes.iter().filter(|c| c.domaine == 1).count(),
            4,
            "quatre composantes au domaine 1"
        );
        let maitrise = n
            .echelles
            .iter()
            .find(|e| e.code == "maitrise_socle")
            .unwrap();
        assert_eq!(
            maitrise.niveaux.iter().map(|x| x.rang).collect::<Vec<_>>(),
            vec![1, 2, 3, 4]
        );
        assert!(!maitrise.modifiable);
        assert_eq!(
            n.echelles
                .iter()
                .find(|e| e.code == "cecrl")
                .unwrap()
                .niveaux
                .len(),
            6
        );
        assert_eq!(n.attestations.len(), 6);
    }
    // Ni famille ni élève.
    for role in ["parent", "eleve"] {
        let r = ent
            .competences_national_for_actor(etab, cast.parent_lea.user_id, role)
            .await;
        assert!(matches!(r, Err(EntDbError::Forbidden)), "{role} : {r:?}");
    }
    // Lecture seule, même pour le propriétaire des tables.
    for sql in [
        "UPDATE ref_cmp_composante SET libelle_officiel = 'x'",
        "DELETE FROM ref_cmp_echelle_niveau",
        "UPDATE ref_cmp_echelle SET modifiable = true",
        "DELETE FROM ref_cmp_attestation_type",
        "UPDATE ref_cmp_version SET libelle = 'x'",
    ] {
        assert!(
            sqlx::query(sql).execute(ent.pool_verif()).await.is_err(),
            "{sql} doit être refusé"
        );
    }
}

#[tokio::test]
async fn un_referentiel_se_cree_se_publie_et_ne_change_plus() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    let code = format!("MATHS{}", &Uuid::new_v4().simple().to_string()[..5]);
    // Le professeur lit mais ne crée pas (CD4).
    let refus = ent
        .competences_referentiel_creer_for_actor(
            etab,
            prof,
            "prof",
            CreerReferentiel {
                code: code.clone(),
                libelle: "Mathématiques".into(),
                matiere_id: None,
                diplome_code: None,
            },
        )
        .await;
    assert!(matches!(refus, Err(EntDbError::Forbidden)));
    let r = ent
        .competences_referentiel_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerReferentiel {
                code: code.clone(),
                libelle: "Mathématiques".into(),
                matiere_id: None,
                diplome_code: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(r.versions.len(), 1);
    assert_eq!(r.versions[0].etat, "brouillon");
    let v1 = r.versions[0].id;
    // Code déjà pris.
    assert!(ent
        .competences_referentiel_creer_for_actor(
            etab,
            dir,
            "direction",
            CreerReferentiel {
                code,
                libelle: "Autre".into(),
                matiere_id: None,
                diplome_code: None
            }
        )
        .await
        .is_err());

    // Version vide : ne se publie pas.
    assert!(
        ent.competences_version_publier_for_actor(etab, dir, "direction", v1)
            .await
            .is_err(),
        "une version vide ne se publie pas"
    );
    let n6 = niveau(&ent, etab, "6EME").await;
    let mut a = el("item", "M1", None);
    a.niveaux = vec![n6];
    let a = ent
        .competences_element_ajouter_for_actor(etab, dir, "direction", v1, a)
        .await
        .unwrap();
    // Composante inconnue refusée ; code en double refusé.
    assert!(ent
        .competences_element_ajouter_for_actor(
            etab,
            dir,
            "direction",
            v1,
            el("item", "M2", Some("zzz"))
        )
        .await
        .is_err());
    assert!(ent
        .competences_element_ajouter_for_actor(
            etab,
            dir,
            "direction",
            v1,
            el("item", "M1", Some("msi"))
        )
        .await
        .is_err());
    // Item sans composante : publication refusée (R-C2).
    let refus = ent
        .competences_version_publier_for_actor(etab, dir, "direction", v1)
        .await;
    assert!(
        matches!(refus, Err(EntDbError::Refus(RefusMetier::Conflit, _))),
        "{refus:?}"
    );
    // Rattachement, puis un second item.
    ent.competences_element_modifier_for_actor(
        etab,
        dir,
        "direction",
        a.id,
        ModifierElement {
            libelle_officiel: "Calculer avec des fractions".into(),
            libelle_famille: None,
            composante: Some("msi".into()),
            ordre: Some(1),
            niveaux: vec![n6],
        },
    )
    .await
    .unwrap();
    let b = ent
        .competences_element_ajouter_for_actor(
            etab,
            dir,
            "direction",
            v1,
            el("item", "M2", Some("d2")),
        )
        .await
        .unwrap();
    let publiee = ent
        .competences_version_publier_for_actor(etab, dir, "direction", v1)
        .await
        .unwrap();
    assert_eq!(publiee.version.etat, "publiee");
    assert!(publiee.version.valable_du.is_some());
    assert_eq!(publiee.elements.len(), 2);
    assert_eq!(
        publiee
            .elements
            .iter()
            .find(|e| e.id == a.id)
            .unwrap()
            .composante
            .as_deref(),
        Some("msi")
    );

    // R-C3 : une version publiée ne change plus (service et base).
    assert!(ent
        .competences_element_ajouter_for_actor(
            etab,
            dir,
            "direction",
            v1,
            el("item", "M3", Some("d2"))
        )
        .await
        .is_err());
    assert!(ent
        .competences_element_modifier_for_actor(
            etab,
            dir,
            "direction",
            a.id,
            ModifierElement {
                libelle_officiel: "Réécrit".into(),
                libelle_famille: None,
                composante: Some("msi".into()),
                ordre: None,
                niveaux: vec![],
            }
        )
        .await
        .is_err());
    assert!(ent
        .competences_element_supprimer_for_actor(etab, dir, "direction", a.id)
        .await
        .is_err());
    for sql in [
        "UPDATE cmp_element SET libelle_officiel = 'x' WHERE etablissement_id = $1",
        "DELETE FROM cmp_element WHERE etablissement_id = $1",
        "UPDATE cmp_referentiel_version SET etat = 'brouillon', publie_le = NULL, publie_par = NULL WHERE etablissement_id = $1",
        "DELETE FROM cmp_referentiel_version WHERE etablissement_id = $1",
        "INSERT INTO cmp_element_niveau (etablissement_id, element_id, niveau_id) SELECT etablissement_id, id, (SELECT id FROM ent_niveau WHERE etablissement_id = $1 LIMIT 1) FROM cmp_element WHERE etablissement_id = $1 LIMIT 1",
    ] {
        assert!(sqlx::query(sql).bind(etab).execute(ent.pool_verif()).await.is_err(), "{sql} doit être refusé");
    }

    // Retirer un élément publié (R-C17) : il reste lisible, daté.
    let retire = ent
        .competences_element_retirer_for_actor(etab, dir, "direction", b.id)
        .await
        .unwrap();
    assert!(retire.retire_le.is_some());
    assert!(
        ent.competences_element_retirer_for_actor(etab, dir, "direction", b.id)
            .await
            .is_err(),
        "déjà retiré"
    );
    let lu = ent
        .competences_version_for_actor(etab, prof, "prof", v1)
        .await
        .unwrap();
    assert_eq!(lu.elements.len(), 2, "l'élément retiré reste lisible");

    // CMP-107 : nouvelle version à partir de celle en vigueur ; l'élément retiré n'est pas repris.
    let brouillon = ent
        .competences_brouillon_ouvrir_for_actor(etab, dir, "direction", r.id)
        .await
        .unwrap();
    assert_eq!(brouillon.version.numero, 2);
    assert_eq!(brouillon.version.etat, "brouillon");
    assert_eq!(brouillon.elements.len(), 1);
    assert_eq!(brouillon.elements[0].code, "M1");
    assert_eq!(
        brouillon.elements[0].niveaux,
        vec![n6],
        "les niveaux concernés sont copiés"
    );
    assert!(
        ent.competences_brouillon_ouvrir_for_actor(etab, dir, "direction", r.id)
            .await
            .is_err(),
        "un seul brouillon à la fois"
    );
    ent.competences_element_ajouter_for_actor(
        etab,
        dir,
        "direction",
        brouillon.version.id,
        el("item", "M4", Some("fra")),
    )
    .await
    .unwrap();
    let v2 = ent
        .competences_version_publier_for_actor(etab, dir, "direction", brouillon.version.id)
        .await
        .unwrap();
    assert_eq!(v2.version.etat, "publiee");
    let ref_vue = ent
        .competences_referentiel_for_actor(etab, prof, "prof", r.id)
        .await
        .unwrap();
    let etats: Vec<(i32, &str)> = ref_vue
        .versions
        .iter()
        .map(|v| (v.numero, v.etat.as_str()))
        .collect();
    assert_eq!(
        etats,
        vec![(2, "publiee"), (1, "retiree")],
        "une seule version en vigueur"
    );
    let ancienne = ref_vue.versions.iter().find(|v| v.numero == 1).unwrap();
    assert!(
        ancienne.valable_au.is_some(),
        "la version précédente est retirée la veille"
    );

    // Journal en ajout seul : création, publication (×2), brouillon ouvert, retrait d'élément.
    let gestes: Vec<String> = sqlx::query("SELECT geste FROM cmp_referentiel_journal WHERE etablissement_id = $1 AND referentiel_id = $2 ORDER BY cree_le, geste")
        .bind(etab)
        .bind(r.id)
        .fetch_all(ent.pool_verif())
        .await
        .unwrap()
        .iter()
        .map(|x| x.get::<String, _>("geste"))
        .collect();
    assert_eq!(gestes.iter().filter(|g| *g == "publie").count(), 2);
    for g in ["cree", "brouillon_ouvert", "element_retire"] {
        assert!(gestes.iter().any(|x| x == g), "{g} manque : {gestes:?}");
    }
    assert!(
        sqlx::query("DELETE FROM cmp_referentiel_journal WHERE etablissement_id = $1")
            .bind(etab)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM cmp_referentiel WHERE etablissement_id = $1")
            .bind(etab)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn les_parametres_de_l_annee_sont_bornes_journalises_et_figes() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    let annee = ent
        .referentiel_annee_courante_assuree(etab)
        .await
        .unwrap()
        .id;
    let n4 = niveau(&ent, etab, "4EME").await;
    let n3 = niveau(&ent, etab, "3EME").await;
    let cmd = |niveau: Uuid, mode: &str| ReglerParametre {
        annee_id: annee,
        niveau_id: niveau,
        mode: mode.into(),
        echelle_code: "maitrise".into(),
        methode_synthese: "plus_recent".into(),
        seuil_elements: None,
        ouverture_bilan_jours: None,
    };
    // Le professeur ne règle pas.
    assert!(matches!(
        ent.competences_parametre_regler_for_actor(etab, prof, "prof", cmd(n4, "notes"))
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Valeurs inconnues ou hors bornes.
    assert!(ent
        .competences_parametre_regler_for_actor(etab, dir, "direction", cmd(n4, "autre"))
        .await
        .is_err());
    let mut hors = cmd(n4, "notes");
    hors.seuil_elements = Some(0);
    assert!(ent
        .competences_parametre_regler_for_actor(etab, dir, "direction", hors)
        .await
        .is_err());
    // 3ᵉ : les notes restent obligatoires.
    let refus = ent
        .competences_parametre_regler_for_actor(etab, dir, "direction", cmd(n3, "positionnements"))
        .await;
    assert!(
        matches!(refus, Err(EntDbError::Refus(RefusMetier::Invalide, _))),
        "{refus:?}"
    );
    ent.competences_parametre_regler_for_actor(etab, dir, "direction", cmd(n3, "les_deux"))
        .await
        .unwrap();
    // 4ᵉ : positionnements seuls admis ; un second réglage incrémente la version.
    let p1 = ent
        .competences_parametre_regler_for_actor(etab, dir, "direction", cmd(n4, "positionnements"))
        .await
        .unwrap();
    assert_eq!(
        (p1.version, p1.mode.as_str(), p1.fige),
        (1, "positionnements", false)
    );
    let mut p = cmd(n4, "les_deux");
    p.methode_synthese = "meilleur".into();
    let p2 = ent
        .competences_parametre_regler_for_actor(etab, dir, "direction", p)
        .await
        .unwrap();
    assert_eq!((p2.version, p2.methode_synthese.as_str()), (2, "meilleur"));
    let lus = ent
        .competences_parametres_for_actor(etab, prof, "prof", annee)
        .await
        .unwrap();
    assert_eq!(lus.len(), 2);
    let (n,): (i64,) = sqlx::query_as(
        "SELECT count(*) FROM cmp_parametre_annee_journal WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n, 3, "chaque réglage est journalisé");
    // Figés (premier arrêt des notes, posé par le lot C3) : plus rien ne change, ni par le service ni par la base.
    sqlx::query("UPDATE cmp_parametre_annee SET fige_le = now() WHERE etablissement_id = $1 AND niveau_id = $2")
        .bind(etab)
        .bind(n4)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    let refus = ent
        .competences_parametre_regler_for_actor(etab, dir, "direction", cmd(n4, "notes"))
        .await;
    assert!(
        matches!(refus, Err(EntDbError::Refus(RefusMetier::Conflit, _))),
        "{refus:?}"
    );
    assert!(sqlx::query("UPDATE cmp_parametre_annee SET mode = 'notes' WHERE etablissement_id = $1 AND niveau_id = $2")
        .bind(etab)
        .bind(n4)
        .execute(ent.pool_verif())
        .await
        .is_err());
    assert!(
        sqlx::query("DELETE FROM cmp_parametre_annee_journal WHERE etablissement_id = $1")
            .bind(etab)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}

/// Parité avec le web : les listes fermées et les bornes affichées par l'écran sont celles du serveur.
#[test]
fn c1_parite_listes_et_bornes_avec_ent_types() {
    use ent_types::competences as t;
    assert_eq!(crate::competences_c1::MODES, t::MODES);
    assert_eq!(crate::competences_c1::ECHELLES, t::ECHELLES);
    assert_eq!(crate::competences_c1::METHODES, t::METHODES);
    assert_eq!(crate::competences_c1::NATURES, t::NATURES);
    assert_eq!(crate::competences_c1::CODE_MAX, t::CODE_MAX);
    assert_eq!(
        crate::competences_c1::LIBELLE_REFERENTIEL_MAX,
        t::LIBELLE_REFERENTIEL_MAX
    );
    assert_eq!(
        crate::competences_c1::LIBELLE_ELEMENT_MAX,
        t::LIBELLE_ELEMENT_MAX
    );
}

/// Parité avec le web : le JSON des vues du serveur se relit dans les types d'`ent-types`, et les commandes du web se
/// relisent dans celles du serveur (aucun champ ne se perd d'un côté ou de l'autre).
#[test]
fn c1_parite_json_avec_ent_types() {
    use crate::competences_c1::{
        ElementVue, ParametreVue, ReferentielVue, VersionDetail, VersionVue,
    };
    use ent_types::competences as t;
    let v = VersionVue {
        id: Uuid::new_v4(),
        numero: 2,
        etat: "brouillon".into(),
        valable_du: None,
        valable_au: None,
        publie_le: None,
        nb_elements: 1,
    };
    let e = ElementVue {
        id: Uuid::new_v4(),
        parent_id: None,
        nature: "item".into(),
        code: "c1".into(),
        libelle_officiel: "Lire".into(),
        libelle_famille: Some("Lire".into()),
        composante: Some("fra".into()),
        adapte: false,
        ordre: 0,
        retire_le: None,
        niveaux: vec![Uuid::new_v4()],
    };
    let r = ReferentielVue {
        id: Uuid::new_v4(),
        origine: "etablissement".into(),
        code: "FR".into(),
        libelle: "Français".into(),
        matiere_id: None,
        diplome_code: None,
        versions: vec![v.clone()],
    };
    let d = VersionDetail {
        referentiel_id: r.id,
        version: v,
        elements: vec![e],
        peut_adapter: false,
    };
    let p = ParametreVue {
        annee_id: Uuid::new_v4(),
        niveau_id: Uuid::new_v4(),
        mode: "notes".into(),
        echelle_code: "maitrise".into(),
        methode_synthese: "meilleur".into(),
        seuil_elements: 2,
        ouverture_bilan_jours: 30,
        fige: false,
        version: 1,
    };
    let r2: t::ReferentielDto = serde_json::from_value(serde_json::to_value(&r).unwrap()).unwrap();
    assert_eq!(
        serde_json::to_value(&r2).unwrap(),
        serde_json::to_value(&r).unwrap()
    );
    let d2: t::VersionDetailDto =
        serde_json::from_value(serde_json::to_value(&d).unwrap()).unwrap();
    assert_eq!(
        serde_json::to_value(&d2).unwrap(),
        serde_json::to_value(&d).unwrap()
    );
    let p2: t::ParametreDto = serde_json::from_value(serde_json::to_value(&p).unwrap()).unwrap();
    assert_eq!(
        serde_json::to_value(&p2).unwrap(),
        serde_json::to_value(&p).unwrap()
    );
    // Commandes : le web écrit, le serveur relit.
    let n = t::NouveauReferentielDto {
        code: "FR".into(),
        libelle: "Français".into(),
        matiere_id: None,
        diplome_code: None,
    };
    let _: CreerReferentiel = serde_json::from_value(serde_json::to_value(&n).unwrap()).unwrap();
    let n = t::NouvelElementDto {
        parent_id: None,
        nature: "item".into(),
        code: "c1".into(),
        libelle_officiel: "Lire".into(),
        libelle_famille: None,
        composante: Some("fra".into()),
        ordre: None,
        niveaux: vec![],
    };
    let _: AjouterElement = serde_json::from_value(serde_json::to_value(&n).unwrap()).unwrap();
    let n = t::ReglageParametreDto {
        annee_id: Uuid::new_v4(),
        niveau_id: Uuid::new_v4(),
        mode: "notes".into(),
        echelle_code: "maitrise".into(),
        methode_synthese: "meilleur".into(),
        seuil_elements: Some(2),
        ouverture_bilan_jours: Some(30),
    };
    let _: ReglerParametre = serde_json::from_value(serde_json::to_value(&n).unwrap()).unwrap();
}
