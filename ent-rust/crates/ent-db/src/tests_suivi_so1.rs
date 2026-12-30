//! Socle 36, lot SO1 (niveaux, cercles, cellule protection, journal). Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::tests_paie_rh1::donner;
use uuid::Uuid;

pub(crate) async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

/// Agent de l'établissement pour ce compte (créé au besoin).
pub(crate) async fn agent(ent: &PgEnt, etab: Uuid, user: Uuid) -> Uuid {
    let p = ent.pool_verif();
    let personne: Uuid = sqlx::query_scalar(
        "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2",
    )
    .bind(etab)
    .bind(user)
    .fetch_one(p)
    .await
    .unwrap();
    if let Some(a) = sqlx::query_scalar::<_, Uuid>(
        "SELECT id FROM ent_agent WHERE etablissement_id = $1 AND personne_id = $2",
    )
    .bind(etab)
    .bind(personne)
    .fetch_optional(p)
    .await
    .unwrap()
    {
        return a;
    }
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_agent (id, etablissement_id, personne_id, source) VALUES ($1, $2, $3, 'saisie')")
        .bind(id)
        .bind(etab)
        .bind(personne)
        .execute(p)
        .await
        .unwrap();
    id
}

pub(crate) async fn objet(ent: &PgEnt, etab: Uuid) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_objet (id, etablissement_id, cle_objet, taille, sha256) VALUES ($1, $2, $3, 10, $4)")
        .bind(id)
        .bind(etab)
        .bind(format!("{etab}/so1/{id}"))
        .bind("a".repeat(64))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    id
}

/// Active N-1 directement en base, avec l'attestation du DPO que la contrainte `ent_sui_niveau_actif_chk` exige.
pub(crate) async fn activer_n1(ent: &PgEnt, etab: Uuid, user: Uuid) {
    let o = objet(ent, etab).await;
    sqlx::query(
        "INSERT INTO ent_sui_niveau (etablissement_id, niveau, actif, depuis, attestation_dpo_objet_id, modifie_par_user_id) \
         VALUES ($1,'n1',true,now(),$2,$3) \
         ON CONFLICT (etablissement_id, niveau) DO UPDATE SET actif = true, depuis = now(), attestation_dpo_objet_id = EXCLUDED.attestation_dpo_objet_id",
    )
    .bind(etab)
    .bind(o)
    .bind(user)
    .execute(ent.pool_verif())
    .await
    .unwrap();
}

const DROITS: [&str; 7] = [
    "suivi.niveau.lire",
    "suivi.niveau.gerer",
    "suivi.niveau.attester",
    "suivi.parametrer",
    "suivi.cellule_protection.gerer",
    "suivi.cercles.gerer",
    "suivi.journal.lire",
];

#[tokio::test]
async fn aucun_role_ne_detient_les_droits_du_suivi_par_defaut() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    assert!(matches!(
        ent.suivi_niveaux_lire(etab, dir, "direction").await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.suivi_cercle_lister(etab, dir, "direction", "protection")
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.suivi_journal_lire(etab, dir, "direction", "protection", 10)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.suivi_parametre_lire(etab, cast.prof.user_id, "prof")
            .await,
        Err(EntDbError::Forbidden)
    ));
}

#[tokio::test]
async fn niveaux_attestation_du_dpo_et_ordre_n1_n2() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    let dpo = cast.administratif.user_id;
    donner(
        &ent,
        etab,
        dir,
        &["suivi.niveau.lire", "suivi.niveau.gerer"],
    )
    .await;
    donner(&ent, etab, dpo, &["suivi.niveau.attester"]).await;
    let n = ent
        .suivi_niveaux_lire(etab, dir, "direction")
        .await
        .unwrap();
    assert!(n[0].niveau == "n0" && n[0].actif && !n[1].actif && !n[2].actif);
    // Pas d'avis du DPO : refus.
    assert!(ent
        .suivi_niveau_gerer(etab, dir, "direction", "n1", true, None)
        .await
        .is_err());
    // La direction n'atteste pas.
    let o1 = objet(&ent, etab).await;
    assert!(matches!(
        ent.suivi_niveau_attester(etab, dir, "direction", "n1", o1, None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.suivi_niveau_attester(etab, dpo, "administratif", "n1", o1, None)
        .await
        .unwrap();
    ent.suivi_niveau_gerer(
        etab,
        dir,
        "direction",
        "n1",
        true,
        Some("avis du DPO du jour"),
    )
    .await
    .unwrap();
    assert!(
        ent.suivi_niveau_gerer(etab, dir, "direction", "n1", true, None)
            .await
            .is_err(),
        "déjà actif"
    );
    // N-2 : HDS obligatoire à l'attestation, puis N-1 actif.
    let o2 = objet(&ent, etab).await;
    assert!(ent
        .suivi_niveau_attester(etab, dpo, "administratif", "n2", o2, None)
        .await
        .is_err());
    ent.suivi_niveau_attester(etab, dpo, "administratif", "n2", o2, Some("HDS-2027-001"))
        .await
        .unwrap();
    ent.suivi_niveau_gerer(etab, dir, "direction", "n2", true, None)
        .await
        .unwrap();
    // N-1 ne se désactive pas sous N-2.
    assert!(ent
        .suivi_niveau_gerer(etab, dir, "direction", "n1", false, None)
        .await
        .is_err());
    ent.suivi_niveau_gerer(
        etab,
        dir,
        "direction",
        "n2",
        false,
        Some("retour au cabinet public"),
    )
    .await
    .unwrap();
    ent.suivi_niveau_gerer(etab, dir, "direction", "n1", false, None)
        .await
        .unwrap();
    // Journal des changements : ajout seul.
    let (nb,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_sui_niveau_journal WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(nb, 4);
    assert!(sqlx::query(
        "UPDATE ent_sui_niveau_journal SET motif = 'x' WHERE etablissement_id = $1"
    )
    .bind(etab)
    .execute(ent.pool_verif())
    .await
    .is_err());
}

#[tokio::test]
async fn cellule_protection_jamais_vide_au_plus_quatre_et_empechement() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &DROITS).await;
    let chef = agent(&ent, etab, dir).await;
    let cpe = agent(&ent, etab, cast.cpe.user_id).await;
    let prof = agent(&ent, etab, cast.prof.user_id).await;
    let adm = agent(&ent, etab, cast.administratif.user_id).await;
    let comp = agent(&ent, etab, cast.compta.user_id).await;

    let m_chef = ent
        .suivi_cercle_ajouter(etab, dir, "direction", "protection", chef, "titulaire")
        .await
        .unwrap();
    // Doublon actif refusé ; rôle inconnu refusé.
    assert!(ent
        .suivi_cercle_ajouter(etab, dir, "direction", "protection", chef, "titulaire")
        .await
        .is_err());
    assert!(ent
        .suivi_cercle_ajouter(etab, dir, "direction", "protection", cpe, "remplacant")
        .await
        .is_err());
    // Seul : ni retrait ni empêchement (R-SOC25, CSOC-02).
    assert!(ent
        .suivi_cercle_retirer(etab, dir, "direction", m_chef)
        .await
        .is_err());
    assert!(ent
        .suivi_empechement_declarer(etab, dir, "direction", chef, "auteur_presume", None)
        .await
        .is_err());
    let m_cpe = ent
        .suivi_cercle_ajouter(etab, dir, "direction", "protection", cpe, "delegue")
        .await
        .unwrap();
    ent.suivi_cercle_ajouter(etab, dir, "direction", "protection", prof, "membre")
        .await
        .unwrap();
    ent.suivi_cercle_ajouter(etab, dir, "direction", "protection", adm, "membre")
        .await
        .unwrap();
    // Au plus quatre membres actifs.
    assert!(ent
        .suivi_cercle_ajouter(etab, dir, "direction", "protection", comp, "membre")
        .await
        .is_err());

    // Le chef est auteur présumé : la cellule décide sans lui.
    let emp = ent
        .suivi_empechement_declarer(etab, dir, "direction", chef, "auteur_presume", None)
        .await
        .unwrap();
    let decideurs = ent
        .suivi_cellule_decideurs(etab, dir, "direction")
        .await
        .unwrap();
    assert!(decideurs.iter().all(|m| m.agent_id != chef) && decideurs.len() == 3);
    // Il ne lève pas lui-même son empêchement et ne lit plus le journal de la cellule (audit du 2026-12-22).
    assert!(matches!(
        ent.suivi_empechement_lever(etab, dir, "direction", emp)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.suivi_journal_lire(etab, dir, "direction", "protection", 50)
            .await,
        Err(EntDbError::Forbidden)
    ));
    donner(&ent, etab, cast.cpe.user_id, &DROITS).await;
    ent.suivi_empechement_lever(etab, cast.cpe.user_id, "cpe", emp)
        .await
        .unwrap();
    assert_eq!(
        ent.suivi_cellule_decideurs(etab, dir, "direction")
            .await
            .unwrap()
            .len(),
        4
    );

    // On retire jusqu'au dernier : refus pour celui-ci.
    let membres = ent
        .suivi_cercle_lister(etab, dir, "direction", "protection")
        .await
        .unwrap();
    for m in membres.iter().filter(|m| m.id != m_cpe) {
        ent.suivi_cercle_retirer(etab, dir, "direction", m.id)
            .await
            .unwrap();
    }
    assert!(ent
        .suivi_cercle_retirer(etab, dir, "direction", m_cpe)
        .await
        .is_err());
    assert_eq!(
        ent.suivi_cercle_lister(etab, dir, "direction", "protection")
            .await
            .unwrap()
            .len(),
        1
    );
    // Sorti de la cellule, on n'y revient pas soi-même : une autre personne habilitée inscrit (audit du 2026-12-22).
    let r = ent
        .suivi_cercle_ajouter(etab, dir, "direction", "protection", chef, "titulaire")
        .await;
    assert!(matches!(r, Err(EntDbError::Refus(..))), "{r:?}");
    ent.suivi_cercle_ajouter(
        etab,
        cast.cpe.user_id,
        "cpe",
        "protection",
        chef,
        "titulaire",
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn la_direction_ne_s_inscrit_pas_aux_cercles_psy_et_social() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &DROITS).await;
    let chef = agent(&ent, etab, dir).await;
    let cpe = agent(&ent, etab, cast.cpe.user_id).await;
    assert!(ent
        .suivi_cercle_ajouter(etab, dir, "direction", "psy", chef, "titulaire")
        .await
        .is_err());
    assert!(ent
        .suivi_cercle_ajouter(etab, dir, "direction", "social", chef, "titulaire")
        .await
        .is_err());
    ent.suivi_cercle_ajouter(etab, dir, "direction", "psy", cpe, "titulaire")
        .await
        .unwrap();
}

#[tokio::test]
async fn journal_titulaire_ou_dpo_trace_complete_et_ajout_seul() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    let titulaire = cast.cpe.user_id;
    let autre = cast.prof.user_id;
    donner(&ent, etab, dir, &DROITS).await;
    donner(&ent, etab, titulaire, &["suivi.journal.lire"]).await;
    donner(&ent, etab, autre, &["suivi.journal.lire"]).await;
    let a_tit = agent(&ent, etab, titulaire).await;
    ent.suivi_cercle_ajouter(etab, dir, "direction", "social", a_tit, "titulaire")
        .await
        .unwrap();
    // Le titulaire du cercle social lit son journal ; un autre porteur du droit, non.
    let j = ent
        .suivi_journal_lire(etab, titulaire, "cpe", "social", 50)
        .await
        .unwrap();
    assert!(
        j.is_empty(),
        "le journal du cercle social ne contient que ses propres accès : aucun avant cette lecture"
    );
    assert!(matches!(
        ent.suivi_journal_lire(etab, autre, "prof", "social", 50)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // La lecture précédente est tracée, sans contenu.
    let j = ent
        .suivi_journal_lire(etab, titulaire, "cpe", "social", 50)
        .await
        .unwrap();
    assert!(j
        .iter()
        .any(|e| e.categorie == "journal_lecture" && e.acteur_user_id == titulaire));
    // Les changements de cercle sont tracés dans la partie « direction ».
    ent.suivi_cercle_lister(etab, dir, "direction", "social")
        .await
        .unwrap();
    // Ajout seul, TRUNCATE compris.
    assert!(
        sqlx::query("DELETE FROM ent_sui_acces WHERE etablissement_id = $1")
            .bind(etab)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(sqlx::query("TRUNCATE ent_sui_acces")
        .execute(ent.pool_verif())
        .await
        .is_err());
}

#[tokio::test]
async fn parametres_et_adultes_de_confiance() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["suivi.parametrer"]).await;
    let mut p = ent
        .suivi_parametre_lire(etab, dir, "direction")
        .await
        .unwrap();
    assert_eq!(p.delai_prise_heures, 24);
    p.crip_canal = Some("courriel_securise".into());
    assert!(
        ent.suivi_parametre_ecrire(etab, dir, "direction", &p)
            .await
            .is_err(),
        "un canal exige une adresse"
    );
    p.crip_adresse = Some("crip@exemple.fr".into());
    p.crip_libelle = Some("CRIP du département".into());
    ent.suivi_parametre_ecrire(etab, dir, "direction", &p)
        .await
        .unwrap();
    assert_eq!(
        ent.suivi_parametre_lire(etab, dir, "direction")
            .await
            .unwrap()
            .crip_adresse
            .as_deref(),
        Some("crip@exemple.fr")
    );
    let a = agent(&ent, etab, cast.cpe.user_id).await;
    let id = ent
        .suivi_adulte_confiance_designer(etab, dir, "direction", a)
        .await
        .unwrap();
    assert!(
        ent.suivi_adulte_confiance_designer(etab, dir, "direction", a)
            .await
            .is_err(),
        "une désignation active par agent"
    );
    assert_eq!(
        ent.suivi_adulte_confiance_lister(etab, dir, "direction")
            .await
            .unwrap()
            .len(),
        1
    );
    ent.suivi_adulte_confiance_retirer(etab, dir, "direction", id)
        .await
        .unwrap();
    assert!(ent
        .suivi_adulte_confiance_lister(etab, dir, "direction")
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn le_dpo_depose_son_avis_puis_la_direction_active_le_niveau() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    let pdf = ent_pdf::rendre_lignes(
        ent_pdf::Meta {
            titre: "Avis".into(),
            auteur: "test".into(),
            creation: None,
        },
        "Avis du DPO",
        &["Favorable.".to_string()],
    );
    // Sans le droit d'attester : refus, rien n'est déposé.
    let refus = ent
        .suivi_niveau_deposer_avis(etab, dir, "direction", "n1", "avis.pdf", pdf.clone(), None)
        .await;
    assert!(matches!(refus, Err(EntDbError::Forbidden)), "{refus:?}");
    donner(
        &ent,
        etab,
        dir,
        &[
            "suivi.niveau.attester",
            "suivi.niveau.gerer",
            "suivi.niveau.lire",
        ],
    )
    .await;
    assert!(ent
        .suivi_niveau_deposer_avis(
            etab,
            dir,
            "direction",
            "n1",
            "avis.txt",
            b"texte".to_vec(),
            None
        )
        .await
        .is_err());
    ent.suivi_niveau_deposer_avis(etab, dir, "direction", "n1", "avis.pdf", pdf, None)
        .await
        .expect("dépôt");
    ent.suivi_niveau_gerer(etab, dir, "direction", "n1", true, None)
        .await
        .expect("activation");
    let n1 = ent
        .suivi_niveaux_lire(etab, dir, "direction")
        .await
        .unwrap();
    assert!(n1
        .iter()
        .any(|n| n.niveau == "n1" && n.actif && n.attestation_dpo));
}
