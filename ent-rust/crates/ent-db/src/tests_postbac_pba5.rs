//! Socle 51, lot PBA5 : boursiers, dispenses, justificatifs, liste CROUS signée. Scénarios contre la base locale de test
//! (feature `labo`) ; sans `ENT_DATABASE_URL`, ils sont ignorés.

use super::*;
use crate::tests_paie_rh1::donner;
use chrono::{Duration, NaiveDate};
use uuid::Uuid;

const DIR: &str = "direction";

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

fn aujourdhui() -> NaiveDate {
    domain_eleve::horloge::jour_paris()
}

async fn etudiant(ent: &PgEnt, etab: Uuid) -> Uuid {
    let nom = Uuid::new_v4().simple().to_string()[..6].replace(char::is_numeric, "x");
    ent.create_eleve(domain_eleve::CreateEleve {
        etablissement_id: etab,
        nom: format!("Crous{nom}"),
        prenom: "Léa".into(),
        ine: None,
        sexe: Some("F".into()),
        date_naissance: NaiveDate::from_ymd_opt(2006, 5, 2),
        numero_badge: None,
        redoublant: false,
        classe: None,
        regime: None,
        mef: None,
        site: None,
        date_entree: Some(aujourdhui() - Duration::days(90)),
        date_sortie: None,
        motif_sortie: None,
        actor_user_id: None,
    })
    .await
    .unwrap()
    .id
}

#[tokio::test]
async fn crous_procedure_complete_et_liste_figee() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (vs, dir) = (cast.cpe.user_id, cast.direction.user_id);
    donner(&ent, etab, vs, &["postbac.crous"]).await;
    donner(&ent, etab, dir, &["postbac.crous", "postbac.crous.signer"]).await;
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, ent_aujourdhui())")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let e = etudiant(&ent, etab).await;
    let ancien = aujourdhui() - Duration::days(45);
    // Sans déclaration de boursier : refus.
    assert!(ent
        .postbac_justificatif_demander(etab, vs, "cpe", e, annee, None)
        .await
        .is_err());
    ent.postbac_boursier_declarer(etab, vs, "cpe", e, annee, "secretariat")
        .await
        .unwrap();
    assert!(ent
        .postbac_boursier_declarer(etab, vs, "cpe", e, annee, "inconnue")
        .await
        .is_err());
    // Droit : la vie scolaire ne signe pas, ne dispense pas.
    let liste = ent
        .postbac_liste_preparer(etab, vs, "cpe", annee)
        .await
        .unwrap();
    assert_eq!(
        liste,
        ent.postbac_liste_preparer(etab, vs, "cpe", annee)
            .await
            .unwrap(),
        "une seule liste en préparation"
    );
    assert!(matches!(
        ent.postbac_liste_signer(etab, vs, "cpe", liste).await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.postbac_dispense_enregistrer(etab, vs, "cpe", e, ancien, ancien, "autre", None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    // Défaut d'assiduité sans procédure : refus ; procédure en cours : refus.
    assert!(ent
        .postbac_liste_ajouter(etab, vs, "cpe", liste, e, "defaut_assiduite", ancien, None)
        .await
        .is_err());
    let d = ent
        .postbac_justificatif_demander(etab, vs, "cpe", e, annee, Some(5))
        .await
        .unwrap();
    assert_eq!(d.echeance, aujourdhui() + Duration::days(5));
    assert!(
        ent.postbac_justificatif_demander(etab, vs, "cpe", e, annee, None)
            .await
            .is_err(),
        "une seule demande ouverte"
    );
    assert!(ent
        .postbac_liste_ajouter(
            etab,
            vs,
            "cpe",
            liste,
            e,
            "defaut_assiduite",
            ancien,
            Some(d.id)
        )
        .await
        .is_err());
    // La demande se retrouve sans que personne ait noté son identifiant, avec le nom de l'étudiant.
    let suivies = ent
        .postbac_justificatif_lister(etab, vs, "cpe", annee)
        .await
        .unwrap();
    let s = suivies
        .iter()
        .find(|s| s.id == d.id)
        .expect("demande en cours listée");
    assert!(s.nom.starts_with("Crous") && !s.repondue && !s.echue && s.issue.is_none());
    // Ni « sans réponse » ni « non justifié » avant l'échéance et sans réponse.
    assert!(ent
        .postbac_justificatif_conclure(etab, vs, "cpe", d.id, "sans_reponse")
        .await
        .is_err());
    assert!(ent
        .postbac_justificatif_conclure(etab, vs, "cpe", d.id, "non_justifie")
        .await
        .is_err());
    // Échéance passée (la demande se réécrit seulement par la base d'essai) : sans réponse.
    sqlx::query("ALTER TABLE ent_postbac_justificatif_demande DISABLE TRIGGER ent_postbac_justificatif_conclusion").execute(ent.pool_verif()).await.unwrap();
    sqlx::query("UPDATE ent_postbac_justificatif_demande SET echeance = $2 WHERE id = $1")
        .bind(d.id)
        .bind(aujourdhui() - Duration::days(1))
        .execute(ent.pool_verif())
        .await
        .unwrap();
    sqlx::query("ALTER TABLE ent_postbac_justificatif_demande ENABLE TRIGGER ent_postbac_justificatif_conclusion").execute(ent.pool_verif()).await.unwrap();
    ent.postbac_justificatif_conclure(etab, vs, "cpe", d.id, "sans_reponse")
        .await
        .unwrap();
    assert!(
        ent.postbac_justificatif_conclure(etab, vs, "cpe", d.id, "non_justifie")
            .await
            .is_err(),
        "conclusion non modifiable"
    );
    // Moins d'un mois : refus (R-PBA19) ; un mois et plus : accepté.
    assert!(ent
        .postbac_liste_ajouter(
            etab,
            vs,
            "cpe",
            liste,
            e,
            "defaut_assiduite",
            aujourdhui() - Duration::days(10),
            Some(d.id)
        )
        .await
        .is_err());
    let ligne = ent
        .postbac_liste_ajouter(
            etab,
            vs,
            "cpe",
            liste,
            e,
            "defaut_assiduite",
            ancien,
            Some(d.id),
        )
        .await
        .unwrap();
    assert!(
        ent.postbac_liste_ajouter(
            etab,
            vs,
            "cpe",
            liste,
            e,
            "defaut_assiduite",
            ancien,
            Some(d.id)
        )
        .await
        .is_err(),
        "doublon"
    );
    // Autre étudiant : la demande ne vaut pas pour lui ; non boursier refusé.
    let autre = etudiant(&ent, etab).await;
    assert!(
        ent.postbac_liste_ajouter(etab, vs, "cpe", liste, autre, "abandon", ancien, None)
            .await
            .is_err(),
        "non boursier"
    );
    ent.postbac_boursier_declarer(etab, vs, "cpe", autre, annee, "crous")
        .await
        .unwrap();
    assert!(ent
        .postbac_liste_ajouter(
            etab,
            vs,
            "cpe",
            liste,
            autre,
            "defaut_assiduite",
            ancien,
            Some(d.id)
        )
        .await
        .is_err());
    // Une dispense qui couvre la date exclut le signalement (R-PBA21), même à la signature.
    let ab = ent
        .postbac_liste_ajouter(etab, vs, "cpe", liste, autre, "abandon", ancien, None)
        .await
        .unwrap();
    ent.postbac_dispense_enregistrer(
        etab,
        dir,
        "direction",
        autre,
        ancien - Duration::days(2),
        ancien + Duration::days(2),
        "stage_etranger",
        None,
    )
    .await
    .unwrap();
    assert!(
        ent.postbac_liste_signer(etab, dir, "direction", liste)
            .await
            .is_err(),
        "dispense accordée depuis : la signature revérifie"
    );
    ent.postbac_liste_retirer(etab, vs, "cpe", ab)
        .await
        .unwrap();
    // R-PBA42 : pas de signature sans information préalable ; le délai réglé doit être écoulé.
    assert!(
        ent.postbac_liste_signer(etab, dir, DIR, liste)
            .await
            .is_err(),
        "étudiant non informé"
    );
    let zero = crate::postbac_pba5_suite::ReglageBourse {
        delai_information_jours: 0,
        ..crate::postbac_pba5_suite::REGLAGE_DEFAUT
    };
    assert!(matches!(
        ent.postbac_bourse_reglage_ecrire(etab, vs, "cpe", zero)
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.postbac_bourse_reglage_ecrire(etab, dir, DIR, zero)
        .await
        .unwrap();
    assert!(ent
        .postbac_liste_informer(etab, vs, "cpe", ligne, "pigeon")
        .await
        .is_err());
    ent.postbac_liste_informer(etab, vs, "cpe", ligne, "main_propre")
        .await
        .unwrap();
    assert!(
        ent.postbac_liste_informer(etab, vs, "cpe", ligne, "courrier")
            .await
            .is_err(),
        "déjà informé"
    );
    // Signature par la direction, puis figée.
    ent.postbac_liste_signer(etab, dir, DIR, liste)
        .await
        .unwrap();
    assert!(ent
        .postbac_liste_signer(etab, dir, DIR, liste)
        .await
        .is_err());
    assert!(
        ent.postbac_liste_retirer(etab, vs, "cpe", ligne)
            .await
            .is_err(),
        "liste signée figée"
    );
    assert!(ent
        .postbac_liste_ajouter(etab, vs, "cpe", liste, autre, "alternance", ancien, None)
        .await
        .is_err());
    assert!(
        sqlx::query("UPDATE ent_postbac_liste_crous SET signe_le = NULL WHERE id = $1")
            .bind(liste)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("DELETE FROM ent_postbac_liste_crous_ligne WHERE id = $1")
            .bind(ligne)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    // Transmission : après signature seulement, une fois.
    // La pièce jointe est un fichier déposé pour le CROUS : le document d'un autre domaine est refusé.
    let (bulletin, cle_bulletin) = deposer(&ent, etab, "documents").await;
    assert!(ent
        .postbac_liste_transmettre(etab, dir, DIR, liste, Some(bulletin))
        .await
        .is_err());
    let (piece, cle_piece) = deposer(&ent, etab, "postbac-crous").await;
    ent.postbac_liste_transmettre(etab, dir, DIR, liste, Some(piece))
        .await
        .unwrap();
    // Le passage quotidien ne touche pas un fichier que la liste désigne.
    ent.passages_quotidiens_etablissement(etab, Some(aujourdhui() + Duration::days(3)))
        .await;
    assert!(ent.objet_existe(&cle_piece).await.unwrap());
    assert!(ent
        .postbac_liste_transmettre(etab, dir, DIR, liste, None)
        .await
        .is_err());
    let (l, lignes) = ent
        .postbac_liste_lire(etab, vs, "cpe", liste)
        .await
        .unwrap();
    assert!(l.signee && l.transmise);
    assert_eq!(lignes.len(), 1);
    assert!(lignes[0].informe_le.is_some() && lignes[0].delai_ecoule);
    // La liste signée se retrouve après un rechargement ; le boursier apparaît au suivi.
    let listes = ent.postbac_listes(etab, vs, "cpe", annee).await.unwrap();
    assert!(listes
        .iter()
        .any(|x| x.id == liste && x.signee && x.transmise && x.lignes == 1));
    let suivi = ent
        .postbac_boursiers_suivi(etab, vs, "cpe", annee)
        .await
        .unwrap();
    assert!(suivi
        .iter()
        .any(|b| b.eleve_id == e && !b.sous_seuil && b.presence_pct.is_none()));
    // Libre-service : un compte sans élève n'a rien et ne désigne personne.
    let mien = ent.postbac_mon_dossier_bourse(etab, vs).await.unwrap();
    assert!(!mien.boursier && mien.demandes.is_empty());
    assert!(ent.postbac_designer(etab, vs, dir).await.is_err());
    assert!(ent
        .postbac_mon_justificatif_repondre(etab, vs, d.id, "réponse")
        .await
        .is_err());
    // Après signature, une nouvelle liste en préparation peut s'ouvrir.
    assert_ne!(
        ent.postbac_liste_preparer(etab, vs, "cpe", annee)
            .await
            .unwrap(),
        liste
    );
    // Une liste vide ne se signe pas.
    let vide = ent
        .postbac_liste_preparer(etab, vs, "cpe", annee)
        .await
        .unwrap();
    assert!(ent
        .postbac_liste_signer(etab, dir, DIR, vide)
        .await
        .is_err());
    // Conservation : rien avant l'échéance (3 ans par défaut), tout ensuite ; hors purge, la liste reste figée.
    assert_eq!(
        ent.purger_listes_crous_etablissement(etab, aujourdhui())
            .await
            .unwrap(),
        0
    );
    let plus_tard = aujourdhui() + Duration::days(4 * 366);
    // Un étudiant sous gel : la liste qui le nomme reste.
    sqlx::query(
        "INSERT INTO cons_gel (id, etablissement_id, objet_type, objet_id, motif, pose_origine, reference_id, revue_le)
         VALUES ($1, $2, 'eleve', $3, 'demande_droit', 'systeme', $1, ent_aujourdhui_etab($2) + 30)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(e)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    // Seule la liste vide en préparation part ; celle qui nomme l'étudiant reste.
    assert_eq!(
        ent.purger_listes_crous_etablissement(etab, plus_tard)
            .await
            .unwrap(),
        1
    );
    assert!(ent.postbac_liste_lire(etab, vs, "cpe", liste).await.is_ok());
    sqlx::query(
        "UPDATE cons_gel SET leve_le = now(), leve_origine = 'systeme', leve_motif = 'essai', modifie_le = now()
          WHERE etablissement_id = $1 AND objet_id = $2",
    )
        .bind(etab)
        .bind(e)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    assert!(
        ent.purger_listes_crous_etablissement(etab, plus_tard)
            .await
            .unwrap()
            >= 1
    );
    assert!(ent
        .postbac_liste_lire(etab, vs, "cpe", liste)
        .await
        .is_err());
    // Le fichier joint est détruit avec la liste ; le document de l'autre domaine reste.
    assert!(!ent.objet_existe(&cle_piece).await.unwrap());
    assert!(ent.objet_existe(&cle_bulletin).await.unwrap());
    assert!(supprime(&ent, etab, &cle_piece).await && !supprime(&ent, etab, &cle_bulletin).await);
    // Destruction manquée (fichier resté sans ligne, registre non marqué) : le passage quotidien la reprend.
    let (_, reste) = deposer(&ent, etab, "postbac-crous").await;
    let b = ent
        .passages_quotidiens_etablissement(etab, Some(aujourdhui() + Duration::days(3)))
        .await;
    assert!(b.fichiers_crous >= 1);
    assert!(!ent.objet_existe(&reste).await.unwrap() && supprime(&ent, etab, &reste).await);
}

async fn deposer(ent: &PgEnt, etab: Uuid, dossier: &str) -> (Uuid, String) {
    let cle = ent_object::ObjectStore::key_for(etab, dossier, Uuid::new_v4(), "pdf");
    ent.stocker_objet(etab, &cle, Some("application/pdf"), b"%PDF-1.4 essai")
        .await
        .unwrap();
    let mut t = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    let id = sqlx::query_scalar(
        "SELECT id FROM ent_objet WHERE etablissement_id = $1 AND cle_objet = $2",
    )
    .bind(etab)
    .bind(&cle)
    .fetch_one(&mut *t)
    .await
    .unwrap();
    (id, cle)
}

async fn supprime(ent: &PgEnt, etab: Uuid, cle: &str) -> bool {
    let mut t = crate::tenant_tx::TenantTx::begin(ent.pool(), etab)
        .await
        .unwrap();
    sqlx::query_scalar("SELECT supprime_le IS NOT NULL FROM ent_objet WHERE etablissement_id = $1 AND cle_objet = $2")
        .bind(etab)
        .bind(cle)
        .fetch_one(&mut *t)
        .await
        .unwrap()
}
