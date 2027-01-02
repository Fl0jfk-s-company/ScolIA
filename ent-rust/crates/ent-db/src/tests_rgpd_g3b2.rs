//! Socle 27, **lot G3b-2** : marquage déterministe et relecture humaine, jeu fictif « parents séparés + adresse
//! protégée » (§22), Pf3 et Pf4. Aucune heure réelle (règle 33) ; base exigée sous `CI` ou `ENT_EXIGER_BASE`.

use super::*;
use crate::droits_demandes::SaisieDemande;
use crate::droits_extrait_masquage::appliquer_masques;
use uuid::Uuid;

pub(super) const DIR: &str = "direction";
pub(super) const ADF: &str = "administratif";
pub(super) const TEL_AUTRE: &str = "0611223344";
pub(super) const ADRESSE_AUTRE: &str = "12 rue Cachée 69000 Lyon";

pub(super) async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {
    })
    .await;
    Some((ent, cast))
}

pub(super) async fn personne_de(ent: &PgEnt, etab: Uuid, user: Uuid) -> Uuid {
    sqlx::query_scalar(
        "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2 AND fusionnee_dans IS NULL",
    )
    .bind(etab)
    .bind(user)
    .fetch_one(ent.pool())
    .await
    .unwrap()
}

/// Parents séparés : le parent de Tom devient **l'autre parent** de Léa (lien actif), protégé ; un dossier
/// d'inscription porte les coordonnées des deux responsables. Rend la personne de l'autre parent.
pub(super) async fn parents_separes(ent: &PgEnt, cast: &LaboCast, protege: bool) -> Uuid {
    let etab = cast.etablissement_id;
    let autre = personne_de(ent, etab, cast.parent_tom.user_id).await;
    let moi = personne_de(ent, etab, cast.parent_lea.user_id).await;
    let p = ent.pool_verif();
    sqlx::query(
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, autorite_parentale)
         VALUES ($1, $2, $3, $4, true) ON CONFLICT DO NOTHING",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(cast.eleve_lea_id)
    .bind(cast.parent_tom.user_id)
    .execute(p)
    .await
    .expect("lien de l'autre parent");
    if protege {
        sqlx::query(
            "INSERT INTO ent_adresse_protegee (id, etablissement_id, personne_id, adresse, origine)
             VALUES ($1, $2, $3, 'enc:v1:fictif', 'saisie')",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(autre)
        .execute(p)
        .await
        .expect("protection");
    }
    let campagne = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_inscription_campagne (id, etablissement_id, nature, libelle, annee_cible)
         VALUES ($1, $2, 'reinscription', 'Fictive', '2026-2027')",
    )
    .bind(campagne)
    .bind(etab)
    .execute(p)
    .await
    .expect("campagne");
    let dossier = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_inscription_dossier
             (id, etablissement_id, campagne_id, nature, eleve_id, eleve_nom, eleve_prenom)
         VALUES ($1, $2, $3, 'reinscription', $4, 'Granger', 'Léa')",
    )
    .bind(dossier)
    .bind(etab)
    .bind(campagne)
    .bind(cast.eleve_lea_id)
    .execute(p)
    .await
    .expect("dossier");
    for (rang, personne, nom, tel, adr) in [
        (1i16, moi, "Granger", "0600000001", "1 rue Publique"),
        (2i16, autre, "Dupont", TEL_AUTRE, ADRESSE_AUTRE),
    ] {
        sqlx::query(
            "INSERT INTO ent_inscription_responsable
                 (id, etablissement_id, dossier_id, rang, nom, telephone, adresse, lien, personne_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, 'autre', $8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(dossier)
        .bind(rang)
        .bind(nom)
        .bind(tel)
        .bind(adr)
        .bind(personne)
        .execute(p)
        .await
        .expect("responsable");
    }
    autre
}

pub(super) async fn demande(
    ent: &PgEnt,
    cast: &LaboCast,
    qualite: &'static str,
    compte: Option<Uuid>,
) -> crate::droits_demandes::DemandeVue {
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let v = ent
        .droits_saisir_au_guichet(
            etab,
            dir,
            DIR,
            SaisieDemande {
                canal: "courrier",
                recue_le: jour,
                demandeur_compte_id: compte,
                demandeur_personne_id: None,
                demandeur_nom_saisi: Some("Demandeur fictif"),
                demandeur_contact: Some("courrier postal"),
                qualite,
                sujet_type: "eleve",
                sujet_id: Some(cast.eleve_lea_id),
                sujet_nom_saisi: None,
                droits: &["acces"],
                perimetre_texte: None,
                perimetre_du: None,
                perimetre_au: None,
            },
        )
        .await
        .expect("saisie");
    ent.droits_verifier_identite(etab, cast.administratif.user_id, "administratif", v.id, "code_courriel", true, None, None)
        .await
        .expect("identité")
}

fn texte(c: &crate::droits_extrait::ContenuExtrait) -> String {
    format!(
        "{:?}",
        c.sections
            .iter()
            .flat_map(|s| s.tables.iter())
            .collect::<Vec<_>>()
    )
}

/// Parents séparés + adresse protégée : l'extrait **remis** du parent 1 ne contient ni les coordonnées du parent 2
/// ni son adresse protégée ; la relecture montre les éléments marqués ; aucune remise tant qu'il en reste ; la
/// levée d'une protection est refusée au secrétariat (CL27-01, CL27-02, R-RG46).
#[tokio::test]
async fn g3b2_parents_separes_adresse_protegee() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, adm) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
    );
    parents_separes(&ent, &cast, true).await;
    let d = demande(
        &ent,
        &cast,
        "titulaire_autorite",
        Some(cast.parent_lea.user_id),
    )
    .await;
    assert_eq!(
        d.etat, "en_cours",
        "Pf3 : la protection de l'autre parent ne bloque pas le titulaire"
    );
    let e = ent
        .droits_extrait_assembler(etab, dir, DIR, d.id, None)
        .await
        .unwrap();
    let e = &e[0];
    assert!(
        e.masquages_a_decider > 0 && !e.remissible_en_l_etat,
        "aucune remise tant qu'un marquage est ouvert"
    );
    // La direction voit le contenu brut et les marquages.
    let brut = ent
        .droits_extrait_lire(etab, dir, DIR, d.id, e.id)
        .await
        .unwrap();
    assert!(
        texte(&brut).contains(TEL_AUTRE),
        "le fixture atteint bien l'extrait brut"
    );
    assert!(brut
        .marquages
        .iter()
        .any(|m| m.raison == "adresse_protegee"));
    // Le secrétariat ne voit ni la valeur protégée ni le code de la raison.
    let vu = ent
        .droits_extrait_lire(etab, adm, ADF, d.id, e.id)
        .await
        .unwrap();
    assert!(!texte(&vu).contains(ADRESSE_AUTRE) && !texte(&vu).contains(TEL_AUTRE));
    assert!(!vu.marquages.iter().any(|m| m.raison == "adresse_protegee"));
    // Lever une protection : refus neutre pour le secrétariat (il ne la voit pas ; même avec son identifiant, refus
    // identique à un marquage inexistant).
    assert!(vu
        .marquages
        .iter()
        .filter(|m| m.levee_reservee_direction)
        .all(|m| m.raison == "a_arbitrer"));
    let protege = brut
        .marquages
        .iter()
        .find(|m| m.raison == "adresse_protegee")
        .expect("marquage de protection");
    assert!(matches!(
        ent.droits_masquage_decider(
            etab,
            adm,
            ADF,
            d.id,
            protege.id,
            "leve",
            Some("je veux voir")
        )
        .await,
        Err(EntDbError::Domain(domain_eleve::DomainError::NotFound))
    ));
    // Tout accepter : l'extrait devient remissible et le contenu remis est propre.
    for m in &brut.marquages {
        ent.droits_masquage_decider(
            etab,
            dir,
            DIR,
            d.id,
            m.id,
            "masque",
            Some("donnée d'un tiers"),
        )
        .await
        .unwrap();
    }
    let apres = ent.droits_extraits(etab, dir, DIR, d.id).await.unwrap();
    assert_eq!(apres[0].masquages_a_decider, 0);
    let marques = ent
        .droits_masquages(etab, dir, DIR, d.id, e.id)
        .await
        .unwrap();
    let remis = appliquer_masques(&brut, &marques);
    let t = texte(&remis);
    assert!(
        !t.contains(TEL_AUTRE),
        "téléphone de l'autre parent absent de l'extrait remis"
    );
    assert!(
        !t.contains(ADRESSE_AUTRE),
        "adresse protégée absente de l'extrait remis"
    );
    assert!(t.contains("0600000001"), "les données du demandeur restent");
}

/// Levée d'un marquage : motif obligatoire ; réservé à la direction pour une protection ; accordée à la direction.
#[tokio::test]
async fn g3b2_levee_motivee_et_ajout_manuel() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, adm) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
    );
    parents_separes(&ent, &cast, true).await;
    let d = demande(
        &ent,
        &cast,
        "titulaire_autorite",
        Some(cast.parent_lea.user_id),
    )
    .await;
    let e = ent
        .droits_extrait_assembler(etab, dir, DIR, d.id, None)
        .await
        .unwrap();
    let c = ent
        .droits_extrait_lire(etab, dir, DIR, d.id, e[0].id)
        .await
        .unwrap();
    let m = &c.marquages[0];
    assert!(
        ent.droits_masquage_decider(etab, dir, DIR, d.id, m.id, "leve", None)
            .await
            .is_err(),
        "motif obligatoire"
    );
    let v = ent
        .droits_masquage_decider(
            etab,
            dir,
            DIR,
            d.id,
            m.id,
            "leve",
            Some("décision de la direction, pièce vue"),
        )
        .await
        .unwrap();
    assert!(v.iter().any(|x| x.id == m.id && x.decision == "leve"));
    // Ajout manuel par le secrétariat : décidé « masqué » d'emblée, avec motif.
    let section = c.sections[0].fournisseur.clone();
    let table = c
        .sections
        .iter()
        .flat_map(|s| s.tables.iter())
        .next()
        .map(|t| t.nom.clone());
    if let Some(table) = table {
        let sec = c
            .sections
            .iter()
            .find(|s| s.tables.iter().any(|t| t.nom == table))
            .map(|s| s.fournisseur.clone())
            .unwrap_or(section);
        let v = ent
            .droits_masquage_ajouter(
                etab,
                adm,
                ADF,
                d.id,
                e[0].id,
                &sec,
                &table,
                None,
                None,
                None,
                "précision de la famille",
            )
            .await
            .unwrap();
        assert!(v
            .iter()
            .any(|x| x.raison == "manuel" && x.decision == "masque"));
    }
}

/// Une décision déjà prise est reportée sur la nouvelle version quand l'élément n'a pas changé.
#[tokio::test]
async fn g3b2_decision_reportee_a_la_nouvelle_version() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    parents_separes(&ent, &cast, true).await;
    let d = demande(
        &ent,
        &cast,
        "titulaire_autorite",
        Some(cast.parent_lea.user_id),
    )
    .await;
    let e1 = ent
        .droits_extrait_assembler(etab, dir, DIR, d.id, None)
        .await
        .unwrap();
    let c = ent
        .droits_extrait_lire(etab, dir, DIR, d.id, e1[0].id)
        .await
        .unwrap();
    for m in &c.marquages {
        ent.droits_masquage_decider(
            etab,
            dir,
            DIR,
            d.id,
            m.id,
            "masque",
            Some("donnée d'un tiers"),
        )
        .await
        .unwrap();
    }
    let e2 = ent
        .droits_extrait_assembler(etab, dir, DIR, d.id, None)
        .await
        .unwrap();
    assert_eq!(e2[0].version, 2);
    assert_eq!(
        e2[0].masquages_a_decider, 0,
        "rien à relire quand rien n'a changé"
    );
}

/// R-RG48 : pour un élève demandeur, ses parents ne sont réduits qu'à leur identité de responsables.
#[tokio::test]
async fn g3b2_eleve_demandeur_identite_des_parents_seulement() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    parents_separes(&ent, &cast, false).await;
    let d = demande(&ent, &cast, "soi_meme", None).await;
    let e = ent
        .droits_extrait_assembler(etab, dir, DIR, d.id, None)
        .await
        .unwrap();
    let c = ent
        .droits_extrait_lire(etab, dir, DIR, d.id, e[0].id)
        .await
        .unwrap();
    let marques = ent
        .droits_masquages(etab, dir, DIR, d.id, e[0].id)
        .await
        .unwrap();
    let remis = texte(&appliquer_masques(&c, &marques));
    assert!(
        !remis.contains(TEL_AUTRE) && !remis.contains("0600000001"),
        "coordonnées des parents masquées"
    );
    assert!(remis.contains("Dupont"), "l'identité du responsable reste");
}

/// Pf3 : la protection du **demandeur** lui-même le rend « restreint » (arbitrage) ; Pf4 : le secrétariat ne voit
/// alors que « à arbitrer », la direction voit le code.
#[tokio::test]
async fn g3b2_pf3_pf4_qualite_restreinte_opaque_pour_le_secretariat() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, adm) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
    );
    let moi = personne_de(&ent, etab, cast.parent_lea.user_id).await;
    sqlx::query(
        "INSERT INTO ent_adresse_protegee (id, etablissement_id, personne_id, adresse, origine)
         VALUES ($1, $2, $3, 'enc:v1:fictif', 'saisie')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(moi)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let d = demande(
        &ent,
        &cast,
        "titulaire_autorite",
        Some(cast.parent_lea.user_id),
    )
    .await;
    assert_eq!(
        d.etat, "identite_a_verifier",
        "la protection du demandeur impose l'arbitrage"
    );
    let vue_dir = ent.droits_demande(etab, dir, DIR, d.id).await.unwrap();
    assert!(vue_dir
        .identites
        .iter()
        .any(|i| i.qualite_constatee.as_deref() == Some("restreinte")));
    let vue_adm = ent.droits_demande(etab, adm, ADF, d.id).await.unwrap();
    let json = format!("{vue_adm:?}");
    assert!(
        !json.contains("restreinte"),
        "le code ne sort pas du périmètre de l'arbitrage"
    );
    assert!(vue_adm
        .identites
        .iter()
        .any(|i| i.qualite_constatee.as_deref() == Some("a_arbitrer")));
}

// ───────────────────────── Audit de sécurité du 2026-12-22 (sante-01, 10-01, 10-02) ─────────────────────────

async fn executer(ent: &PgEnt, sql: &str, binds: &[Uuid]) {
    let mut q = sqlx::query(sql);
    for b in binds {
        q = q.bind(*b);
    }
    q.execute(ent.pool_verif()).await.unwrap_or_else(|e| panic!("{sql} : {e}"));
}

/// 10-01 : une ligne d'import porte l'e-mail et le téléphone des deux parents ; un dossier porte l'e-mail de celui qui
/// l'a déposé. Tout est marqué, donc masqué dans l'extrait remis tant que la direction n'a pas tranché.
#[tokio::test]
async fn l_extrait_marque_l_autre_parent_dans_les_imports_et_les_depots() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    parents_separes(&ent, &cast, false).await;
    let lot = Uuid::new_v4();
    executer(&ent, "INSERT INTO ent_import_lot (id, etablissement_id, format, nom_fichier) VALUES ($1, $2, 'scolia_eleves_v1', 'eleves.csv')", &[lot, etab]).await;
    executer(
        &ent,
        "INSERT INTO ent_import_ligne (id, etablissement_id, lot_id, numero, statut, eleve_id, nom, prenom, resp2_nom, resp2_email, resp2_telephone)
         VALUES ($1, $2, $3, 1, 'existant', $4, 'Granger', 'Léa', 'Dupont', 'autre.parent@exemple.test', '0699999991')",
        &[Uuid::new_v4(), etab, lot, cast.eleve_lea_id],
    )
    .await;
    executer(
        &ent,
        "UPDATE ent_inscription_dossier SET deposant_user_id = $3, deposant_email = 'depot.autre@exemple.test' WHERE etablissement_id = $1 AND eleve_id = $2",
        &[etab, cast.eleve_lea_id, cast.parent_tom.user_id],
    )
    .await;
    let d = demande(&ent, &cast, "titulaire_autorite", Some(cast.parent_lea.user_id)).await;
    let e = &ent.droits_extrait_assembler(etab, dir, DIR, d.id, None).await.unwrap()[0];
    let brut = ent.droits_extrait_lire(etab, dir, DIR, d.id, e.id).await.unwrap();
    let marques = ent.droits_masquages(etab, dir, DIR, d.id, e.id).await.unwrap();
    let (b, t) = (texte(&brut), texte(&appliquer_masques(&brut, &marques)));
    let fuites: Vec<&str> = ["autre.parent@exemple.test", "0699999991", "depot.autre@exemple.test"]
        .into_iter()
        .filter(|v| {
            assert!(b.contains(v), "le fixture atteint bien l'extrait brut : {v}");
            t.contains(v)
        })
        .collect();
    assert!(fuites.is_empty(), "données de l'autre parent non masquées : {fuites:?}");
}

/// 10-02 : le parent visé ne lit ni l'interdiction ni son fondement, et sa demande passe par la direction.
#[tokio::test]
async fn l_extrait_ne_revele_pas_l_interdiction_a_qui_elle_vise() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let moi = personne_de(&ent, etab, cast.parent_lea.user_id).await;
    let d = demande(&ent, &cast, "titulaire_autorite", Some(cast.parent_lea.user_id)).await;
    executer(
        &ent,
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         VALUES ($1, $2, $3, $4, ARRAY['remise'], 'ordonnance_protection', 'Ne jamais remettre au père', '2026-01-01', $5)",
        &[Uuid::new_v4(), etab, cast.eleve_lea_id, moi, dir],
    )
    .await;
    let e = &ent.droits_extrait_assembler(etab, dir, DIR, d.id, None).await.unwrap()[0];
    let t = texte(&ent.droits_extrait_lire(etab, dir, DIR, d.id, e.id).await.unwrap());
    let apres = demande(&ent, &cast, "titulaire_autorite", Some(cast.parent_lea.user_id)).await;
    assert_eq!(
        (t.contains("ordonnance_protection"), t.contains("Ne jamais remettre"), apres.etat == "en_cours"),
        (false, false, false),
        "(fondement lu, consigne lue, demande suivante instruite sans arbitrage)"
    );
}

/// sante-01 : qui instruit sans droit de santé sait que la section existe, sans la lire ; un passage confidentiel ne
/// sort jamais pour un parent (R-S50).
#[tokio::test]
async fn l_extrait_ne_donne_la_sante_qu_a_l_infirmerie() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, adm) = (cast.etablissement_id, cast.direction.user_id, cast.administratif.user_id);
    ent.activer_module_sante_test(etab).await;
    let (ordinaire, confidentiel) = (Uuid::new_v4(), Uuid::new_v4());
    for (id, c) in [(ordinaire, "false"), (confidentiel, "true")] {
        executer(
            &ent,
            &format!("INSERT INTO ent_san_mouvement (id, etablissement_id, eleve_id, origine, confidentiel, arrivee_le, arrivee_saisie_le, arrivee_par, issue, issue_le, issue_saisie_le, issue_par) VALUES ($1, $2, $3, 'venu_seul', {c}, now(), now(), $4, 'retour_classe', now(), now(), $4)"),
            &[id, etab, cast.eleve_lea_id, cast.infirmieres[0].user_id],
        )
        .await;
    }
    let d = demande(&ent, &cast, "titulaire_autorite", Some(cast.parent_lea.user_id)).await;
    let e = &ent.droits_extrait_assembler(etab, dir, DIR, d.id, None).await.unwrap()[0];
    let mut vus = Vec::new();
    for (qui, role) in [(dir, DIR), (adm, ADF)] {
        let t = texte(&ent.droits_extrait_lire(etab, qui, role, d.id, e.id).await.unwrap());
        vus.push((t.contains(&ordinaire.to_string()), t.contains(&confidentiel.to_string())));
    }
    assert_eq!(vus, [(false, false), (false, false)], "(passage ordinaire, passage confidentiel) lus par la direction puis le secrétariat");
    // Le contenu à remettre au parent garde le passage ordinaire, jamais le confidentiel.
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab).await.unwrap();
    let remis = texte(&ent.droits_contenu_reconstruit(&mut tx, etab, d.id, e.id).await.unwrap());
    assert!(remis.contains(&ordinaire.to_string()) && !remis.contains(&confidentiel.to_string()));
}

/// Masquer comme lever demande un motif ; la file du délégué aux données est réservée à `droits.arbitrer`, ne montre que
/// les extraits soumis sans avis, et se vide une fois l'avis rendu.
#[tokio::test]
async fn g3b2_motif_pour_masquer_et_file_des_avis() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, adm) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.administratif.user_id,
    );
    parents_separes(&ent, &cast, true).await;
    let d = demande(
        &ent,
        &cast,
        "titulaire_autorite",
        Some(cast.parent_lea.user_id),
    )
    .await;
    let e = ent
        .droits_extrait_assembler(etab, dir, DIR, d.id, None)
        .await
        .unwrap();
    let c = ent
        .droits_extrait_lire(etab, dir, DIR, d.id, e[0].id)
        .await
        .unwrap();
    assert!(
        ent.droits_masquage_decider(etab, dir, DIR, d.id, c.marquages[0].id, "masque", None)
            .await
            .is_err(),
        "ce qui est retiré de l'extrait se justifie"
    );
    assert!(ent
        .droits_extraits_a_relire(etab, dir, DIR)
        .await
        .unwrap()
        .is_empty());
    assert!(matches!(
        ent.droits_extraits_a_relire(etab, adm, ADF).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.droits_extrait_avis_dpo(etab, adm, ADF, d.id, e[0].id, "favorable", "Relu.")
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.droits_extrait_arbitrer_incomplet(
            etab,
            adm,
            ADF,
            d.id,
            e[0].id,
            &[("sante", "Module inactif.")]
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    ent.droits_extrait_soumettre_dpo(etab, adm, ADF, d.id, e[0].id)
        .await
        .unwrap();
    let file = ent.droits_extraits_a_relire(etab, dir, DIR).await.unwrap();
    assert_eq!(file.len(), 1);
    assert_eq!(file[0].demande_id, d.id);
    assert_eq!(file[0].echeance, d.echeance_effective);
    assert_eq!(file[0].jours_restants, d.jours_restants);
    ent.droits_extrait_avis_dpo(
        etab,
        dir,
        DIR,
        d.id,
        e[0].id,
        "reserves",
        "Un passage à revoir.",
    )
    .await
    .unwrap();
    assert!(ent
        .droits_extraits_a_relire(etab, dir, DIR)
        .await
        .unwrap()
        .is_empty());
}
