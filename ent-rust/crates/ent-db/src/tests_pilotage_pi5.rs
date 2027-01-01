//! Socle 47, lot PI5 (commentaires et export) : droits, masquage dans le fichier, journal. Base locale de test (feature `labo`).

use super::*;
use crate::tests_paie_rh1::donner;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

#[tokio::test]
async fn commentaires_et_export_suivent_les_droits() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir, prof) = (cast.etablissement_id, cast.direction.user_id, cast.prof.user_id);
    donner(&ent, etab, dir, &["pilotage.lire", "pilotage.parametrer", "pilotage.exporter", "pilotage.commenter"]).await;
    donner(&ent, etab, prof, &["pilotage.lire"]).await;
    let jour = domain_eleve::horloge::jour_paris();
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, $2)").bind(etab).bind(jour).fetch_one(ent.pool_verif()).await.unwrap();
    let periode = ent.pilotage_periode_assurer(etab, dir, "direction", annee, "jour", jour, jour).await.unwrap();
    let code = "effectifs.au_jour";
    ent.pilotage_recalculer(etab, dir, "direction", code, periode).await.unwrap();

    assert!(matches!(ent.pilotage_commenter(etab, prof, "prof", periode, None, "grève").await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.pilotage_exporter(etab, prof, "prof", code, periode, None).await, Err(EntDbError::Forbidden)));
    assert!(ent.pilotage_commenter(etab, dir, "direction", periode, None, "   ").await.is_err());
    assert!(ent.pilotage_commenter(etab, dir, "direction", Uuid::new_v4(), None, "texte").await.is_err());

    let id = ent.pilotage_commenter(etab, dir, "direction", periode, Some(code), "Épidémie de grippe").await.unwrap();
    let lus = ent.pilotage_commentaires(etab, prof, "prof", periode).await.unwrap();
    assert!(lus.iter().any(|c| c.id == id && c.texte == "Épidémie de grippe"));
    ent.pilotage_commentaire_retirer(etab, dir, "direction", id).await.unwrap();
    assert!(!ent.pilotage_commentaires(etab, dir, "direction", periode).await.unwrap().iter().any(|c| c.id == id));

    let csv = ent.pilotage_exporter(etab, dir, "direction", code, periode, None).await.unwrap();
    assert!(csv.starts_with("indicateur;début;fin;cellule;valeur;taux;calculé le\n"), "{csv}");
    let valeurs = ent.pilotage_valeur(etab, dir, "direction", code, periode).await.unwrap();
    assert_eq!(csv.lines().count(), valeurs.len() + 1);
    let masquees = valeurs.iter().filter(|v| v.diffusion != domain_eleve::pilotage::Diffusion::Publiable).count();
    assert_eq!(csv.matches("non diffusé").count(), masquees);
    assert!(ent.pilotage_exports(etab, dir, "direction").await.unwrap().iter().any(|e| e.indicateur_code == code));
    assert!(matches!(ent.pilotage_exports(etab, prof, "prof").await, Err(EntDbError::Forbidden)));

    // Destinataires externes : liste fermée avec base légale, tracée sur l'export.
    assert!(matches!(ent.pilotage_destinataire_ajouter(etab, prof, "prof", "OGEC", "statuts").await, Err(EntDbError::Forbidden)));
    assert!(ent.pilotage_destinataire_ajouter(etab, dir, "direction", "OGEC", " ").await.is_err());
    ent.pilotage_destinataire_ajouter(etab, dir, "direction", "OGEC", "convention").await.unwrap();
    let ogec = ent.pilotage_destinataires(etab, dir, "direction").await.unwrap()[0].id;
    assert!(ent.pilotage_exporter(etab, dir, "direction", code, periode, Some(Uuid::new_v4())).await.is_err());
    ent.pilotage_exporter(etab, dir, "direction", code, periode, Some(ogec)).await.unwrap();
    assert!(ent.pilotage_exports(etab, dir, "direction").await.unwrap().iter().any(|e| e.destinataire.as_deref() == Some("OGEC")));
    ent.pilotage_destinataire_retirer(etab, dir, "direction", ogec).await.unwrap();
    assert!(ent.pilotage_exporter(etab, dir, "direction", code, periode, Some(ogec)).await.is_err());

    // Signalement : tout lecteur signale, seule la personne qui règle le pilotage lit et clôt.
    ent.pilotage_signaler(etab, prof, "prof", code, "une seule élève dans cette case").await.unwrap();
    assert!(matches!(ent.pilotage_signalements(etab, prof, "prof").await, Err(EntDbError::Forbidden)));
    let s = ent.pilotage_signalements(etab, dir, "direction").await.unwrap()[0].id;
    ent.pilotage_signalement_traiter(etab, dir, "direction", s, "seuil relevé").await.unwrap();
    assert_eq!(ent.pilotage_signalements(etab, dir, "direction").await.unwrap()[0].reponse.as_deref(), Some("seuil relevé"));
    assert!(matches!(ent.pilotage_consultations(etab, prof, "prof").await, Err(EntDbError::Forbidden)));
    ent.pilotage_consultations(etab, dir, "direction").await.unwrap();
}
