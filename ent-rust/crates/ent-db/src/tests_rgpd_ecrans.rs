//! Socle 27 : ce que les écrans du registre, des durées et de l'analyse d'impact ajoutent aux services de G1, G2 et G9.
//! Base exigée sous `CI` ou `ENT_EXIGER_BASE` (RG-D03).

use super::*;
use crate::conservation::CATALOGUE;
use crate::registre_rgpd::{SaisieFiche, TRAITEMENTS_BASE};
use uuid::Uuid;

const DIR: &str = "direction";

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    Some(crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await)
}

fn fiche<'a>(finalite: Option<&'a str>, base: &'a str) -> SaisieFiche<'a> {
    SaisieFiche {
        finalite,
        base_legale: base,
        motif: None,
        responsable: "etablissement",
        responsable_libelle: None,
    }
}

#[tokio::test]
async fn registre_prerempli_modifiable_et_valide_en_trois_gestes() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    // Avant tout geste, le registre propose déjà ses textes et ses bases légales.
    let r = ent.registre_genere(etab, dir, DIR).await.unwrap();
    let base = |r: &crate::registre_rgpd::Registre, c: &str| {
        let f = r.fiches.iter().find(|f| f.fiche.code == c).unwrap();
        (f.base_legale.clone(), f.etat.clone())
    };
    assert_eq!(
        base(&r, "comptabilite_etablissement").0,
        "obligation_legale"
    );
    assert_eq!(base(&r, "finances_familles").0, "contrat");

    // Une fiche s'enregistre sans initialisation préalable ; la base proposée n'exige aucun motif, une autre si.
    ent.enregistrer_fiche(etab, dir, DIR, "finances_familles", fiche(None, "contrat"))
        .await
        .unwrap();
    assert!(ent
        .enregistrer_fiche(etab, dir, DIR, "documents", fiche(None, "contrat"))
        .await
        .is_err());
    ent.enregistrer_fiche(
        etab,
        dir,
        DIR,
        "documents",
        fiche(Some("  Nos certificats.  "), "mission_interet_public"),
    )
    .await
    .unwrap();
    assert!(ent
        .enregistrer_fiche(
            etab,
            dir,
            DIR,
            "documents",
            fiche(Some(" "), "mission_interet_public")
        )
        .await
        .is_err());
    let r = ent.registre_genere(etab, dir, DIR).await.unwrap();
    let f = r
        .fiches
        .iter()
        .find(|f| f.fiche.code == "documents")
        .unwrap();
    assert_eq!(f.fiche.finalite, "Nos certificats.");
    assert!(f
        .finalite_proposee
        .as_deref()
        .unwrap()
        .starts_with("Émettre"));

    // Le reste d'un coup : les fiches déjà enregistrées ne bougent pas, un module éteint reste à compléter.
    let n = ent
        .accepter_propositions_registre(etab, dir, DIR)
        .await
        .unwrap();
    assert!(n > 0 && n < TRAITEMENTS_BASE.len());
    assert_eq!(
        ent.accepter_propositions_registre(etab, dir, DIR)
            .await
            .unwrap(),
        0
    );
    let r = ent.registre_genere(etab, dir, DIR).await.unwrap();
    assert!(r
        .fiches
        .iter()
        .filter(|f| f.fiche.actif)
        .all(|f| f.etat == "complete"));
    let f = r
        .fiches
        .iter()
        .find(|f| f.fiche.code == "documents")
        .unwrap();
    assert_eq!(f.fiche.finalite, "Nos certificats.");
    ent.valider_registre(etab, dir, DIR).await.unwrap();
    let docs = ent.documents_conformite(etab, dir, DIR).await.unwrap();
    assert!(docs.iter().any(|d| d.0 == "registre" && d.2 == "valide"));

    // Destinataire ajouté puis retiré : la fiche validée passe « à revoir », et « tout garder » ne la rouvre pas seul.
    ent.declarer_destinataire_externe(etab, dir, DIR, "documents", "Rectorat", "administration")
        .await
        .unwrap();
    assert_eq!(ent.detecter_ecarts(etab, dir, DIR).await.unwrap().len(), 1);
    assert_eq!(
        ent.accepter_propositions_registre(etab, dir, DIR)
            .await
            .unwrap(),
        0
    );
    let r = ent.registre_genere(etab, dir, DIR).await.unwrap();
    assert_eq!(base(&r, "documents").1, "a_revoir");
    ent.retirer_destinataire_externe(etab, dir, DIR, "documents", "Rectorat")
        .await
        .unwrap();
    assert!(ent
        .retirer_destinataire_externe(etab, dir, DIR, "documents", "Rectorat")
        .await
        .is_err());
}

#[tokio::test]
async fn traitement_hors_scolia_retire_seulement_avant_validation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let erreur = ent
        .ajouter_traitement_local(etab, dir, DIR, "Saisie en double", "Erreur de saisie")
        .await
        .unwrap();
    ent.retirer_traitement_local(etab, dir, DIR, &erreur)
        .await
        .unwrap();
    // Un traitement de ScolIA ne se retire jamais.
    ent.accepter_propositions_registre(etab, dir, DIR)
        .await
        .unwrap();
    assert!(ent
        .retirer_traitement_local(etab, dir, DIR, "documents")
        .await
        .is_err());
    let garde = ent
        .ajouter_traitement_local(etab, dir, DIR, "Registre papier", "Accueil des visiteurs")
        .await
        .unwrap();
    ent.accepter_propositions_registre(etab, dir, DIR)
        .await
        .unwrap();
    ent.valider_registre(etab, dir, DIR).await.unwrap();
    assert!(matches!(
        ent.retirer_traitement_local(etab, dir, DIR, &garde).await,
        Err(EntDbError::ConflitDossier(_))
    ));
    let pdf = ent.registre_pdf(etab, dir, DIR).await.unwrap();
    assert!(pdf.starts_with(b"%PDF"));
}

#[tokio::test]
async fn durees_ajustables_sans_chargement_et_proposition_visible_avant_validation() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    // Ajuster reprend le catalogue tout seul.
    let v = ent
        .ajuster_regle_conservation(
            etab,
            dir,
            DIR,
            "acc.trace",
            Some(12),
            None,
            None,
            "Choix local",
        )
        .await
        .unwrap();
    assert_eq!(
        (v.utilite_mois, v.bornes.utilite_min, v.bornes.utilite_max),
        (Some(12), Some(6), Some(36))
    );
    let p = ent.politique_conservation(etab, dir, DIR).await.unwrap();
    assert!(p.non_chargees.is_empty());
    assert_eq!(p.regles.len(), CATALOGUE.len());

    // Une règle validée puis ajustée : la durée en vigueur ne bouge pas, la nouvelle se lit à côté.
    let regle = |p: &crate::conservation_regles::Politique| {
        p.regles
            .iter()
            .find(|r| r.categorie == "acc.trace")
            .unwrap()
            .clone()
    };
    assert!(regle(&p).proposition.is_none());
    let mut tx = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    sqlx::query(
        "UPDATE cons_regle SET etat = 'validee', valide_par_compte_id = $2, valide_par_role = 'dpo', valide_le = now()
          WHERE etablissement_id = $1 AND categorie_code = 'acc.trace' AND etat = 'proposee'",
    )
    .bind(etab)
    .bind(dir)
    .execute(&mut *tx)
    .await
    .unwrap();
    tx.commit().await.unwrap();
    ent.ajuster_regle_conservation(
        etab,
        dir,
        DIR,
        "acc.trace",
        Some(24),
        None,
        None,
        "Demande du DPO",
    )
    .await
    .unwrap();
    let r = regle(&ent.politique_conservation(etab, dir, DIR).await.unwrap());
    let nouvelle = r.proposition.expect("proposition visible");
    assert_eq!(
        (r.utilite_mois, nouvelle.utilite_mois),
        (Some(12), Some(24))
    );
    assert_eq!(nouvelle.motif.as_deref(), Some("Demande du DPO"));

    // Le statut hors contrat lève le visa des archives, y compris sur les règles déjà reprises ; un autre le rétablit.
    let visas = |p: &crate::conservation_regles::Politique| {
        p.regles.iter().filter(|r| r.visa_exige).count()
    };
    let avant = visas(&ent.politique_conservation(etab, dir, DIR).await.unwrap());
    assert!(avant > 0);
    ent.definir_statut_etablissement(etab, dir, DIR, "prive_hors_contrat")
        .await
        .unwrap();
    assert_eq!(
        visas(&ent.politique_conservation(etab, dir, DIR).await.unwrap()),
        0
    );
    ent.definir_statut_etablissement(etab, dir, DIR, "public")
        .await
        .unwrap();
    assert_eq!(
        visas(&ent.politique_conservation(etab, dir, DIR).await.unwrap()),
        avant
    );
    assert!(ent
        .definir_statut_etablissement(etab, dir, DIR, "autre")
        .await
        .is_err());
}

#[tokio::test]
async fn sous_traitant_retire_et_ecritures_reservees() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    ent.declarer_soustraitant_local(
        etab,
        dir,
        DIR,
        "Photographe",
        "Photos de classe",
        None,
        false,
    )
    .await
    .unwrap();
    assert!(matches!(
        ent.retirer_soustraitant_local(etab, prof, "prof", "Photographe", "Photos de classe")
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.retirer_soustraitant_local(etab, dir, DIR, "Photographe", "Photos de classe")
        .await
        .unwrap();
    assert!(ent
        .sous_traitants(etab, dir, DIR)
        .await
        .unwrap()
        .locaux
        .is_empty());
    let f = fiche(None, "mission_interet_public");
    assert!(ent
        .enregistrer_fiche(etab, prof, "prof", "documents", f)
        .await
        .is_err());
    assert!(ent
        .accepter_propositions_registre(etab, prof, "prof")
        .await
        .is_err());
    assert!(ent
        .retirer_traitement_local(etab, prof, "prof", "local_x")
        .await
        .is_err());
    assert!(ent
        .retirer_destinataire_externe(etab, prof, "prof", "documents", "x")
        .await
        .is_err());
    assert!(ent
        .definir_statut_etablissement(etab, prof, "prof", "public")
        .await
        .is_err());
    assert!(ent.registre_pdf(etab, prof, "prof").await.is_err());
    assert!(ent.mentions_generees(etab, prof, "prof").await.is_err());
    assert_eq!(
        ent.mentions_generees(etab, dir, DIR).await.unwrap().len(),
        6
    );
}

#[test]
fn le_total_utilite_et_archive_respecte_la_loi() {
    use crate::conservation::{controler_durees, Profil};
    let prive = Profil::PriveSousContrat;
    assert!(controler_durees("acc.trace", prive, Some(36), Some(1200)).is_err());
    assert!(controler_durees("acc.trace", prive, Some(12), None).is_ok());
    assert!(controler_durees("fin.piece", prive, Some(0), Some(108)).is_err());
    assert!(controler_durees("fin.piece", prive, Some(12), Some(120)).is_ok());
}
