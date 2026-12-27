//! Socle 47, lots PI8 et PI11 (vigies et objectifs). Base locale de test (feature `labo`).

use super::*;
use crate::pilotage_pi8::NouvelObjectif;
use crate::tests_paie_rh1::donner;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

#[tokio::test]
async fn vigie_et_objectif() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir, prof) = (cast.etablissement_id, cast.direction.user_id, cast.prof.user_id);
    donner(&ent, etab, dir, &["pilotage.lire", "pilotage.parametrer", "pilotage.vigies.lire", "pilotage.vigies.gerer", "pilotage.objectifs.gerer"]).await;
    donner(&ent, etab, prof, &["pilotage.lire"]).await;
    let jour = domain_eleve::horloge::jour_paris();
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, $2)").bind(etab).bind(jour).fetch_one(ent.pool_verif()).await.unwrap();
    let periode = ent.pilotage_periode_assurer(etab, dir, "direction", annee, "jour", jour, jour).await.unwrap();
    let code = "effectifs.au_jour";
    ent.pilotage_recalculer(etab, dir, "direction", code, periode).await.unwrap();
    let mesure = ent.pilotage_mesure(etab, dir, "direction", code, periode).await.unwrap();

    assert!(matches!(ent.pilotage_vigie_regler(etab, prof, "prof", code, "en_dessous", 1.0, true).await, Err(EntDbError::Forbidden)));
    assert!(matches!(ent.pilotage_vigies_alertes(etab, prof, "prof", periode).await, Err(EntDbError::Forbidden)));
    ent.pilotage_vigie_regler(etab, dir, "direction", code, "en_dessous", 1_000_000.0, true).await.unwrap();
    let alertes = ent.pilotage_vigies_alertes(etab, dir, "direction", periode).await.unwrap();
    match mesure {
        // Cellule diffusable : une seule alerte, même relue deux fois.
        Some(v) => {
            assert_eq!(ent.pilotage_vigies_alertes(etab, dir, "direction", periode).await.unwrap().len(), alertes.len());
            let a = alertes.iter().find(|a| a.indicateur_code == code).unwrap();
            assert_eq!(a.valeur, v);
            assert!(ent.pilotage_vigie_suivre(etab, dir, "direction", a.id, "close", None).await.is_err());
            ent.pilotage_vigie_suivre(etab, dir, "direction", a.id, "close", Some("Campagne d'inscription lancée")).await.unwrap();
        }
        // Cellule sous le seuil : aucune alerte, sinon elle révélerait le chiffre protégé.
        None => assert!(!alertes.iter().any(|a| a.indicateur_code == code)),
    }

    let o = NouvelObjectif {
        intitule: "Remplir les classes".into(),
        axe: "Accueil".into(),
        responsable: "Direction".into(),
        indicateur_code: code.into(),
        valeur_depart: mesure,
        cible: 30.0,
        echeance: jour,
    };
    assert!(matches!(ent.pilotage_objectif_fixer(etab, prof, "prof", o.clone(), None).await, Err(EntDbError::Forbidden)));
    let v1 = ent.pilotage_objectif_fixer(etab, dir, "direction", o.clone(), None).await.unwrap();
    assert!(ent.pilotage_objectif_statut(etab, dir, "direction", v1, "abandonne", None, None).await.is_err());
    let v2 = ent.pilotage_objectif_fixer(etab, dir, "direction", NouvelObjectif { cible: 40.0, ..o }, Some(v1)).await.unwrap();
    ent.pilotage_objectif_statut(etab, dir, "direction", v2, "adopte", Some(jour), Some("CA du jour")).await.unwrap();
    let lus = ent.pilotage_objectifs(etab, prof, "prof").await.unwrap();
    assert!(lus.iter().any(|x| x.id == v2 && x.version == 2 && x.statut == "adopte"));
    assert!(!lus.iter().any(|x| x.id == v1));
}

#[tokio::test]
async fn concordance_compare_et_explique() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir, prof) = (cast.etablissement_id, cast.direction.user_id, cast.prof.user_id);
    donner(&ent, etab, dir, &["pilotage.lire", "pilotage.parametrer", "pilotage.concordance"]).await;
    donner(&ent, etab, prof, &["pilotage.lire"]).await;
    let jour = domain_eleve::horloge::jour_paris();
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, $2)").bind(etab).bind(jour).fetch_one(ent.pool_verif()).await.unwrap();
    let periode = ent.pilotage_periode_assurer(etab, dir, "direction", annee, "jour", jour, jour).await.unwrap();
    ent.pilotage_recalculer(etab, dir, "direction", "effectifs.au_jour", periode).await.unwrap();
    let texte = "effectifs.au_jour;Établissement;100000\neffectifs.au_jour;Niveau inconnu;3";
    assert!(matches!(ent.pilotage_concordance_importer(etab, prof, "prof", "charlemagne", periode, texte).await, Err(EntDbError::Forbidden)));
    let lot = ent.pilotage_concordance_importer(etab, dir, "direction", "charlemagne", periode, texte).await.unwrap();
    let ecarts = ent.pilotage_concordance_ecarts(etab, dir, "direction", lot).await.unwrap();
    assert_eq!(ecarts.len(), 2);
    assert_eq!(ecarts[1].valeur_scolia, None, "une cellule inconnue n'invente aucun zéro");
    ent.pilotage_concordance_expliquer(etab, dir, "direction", ecarts[0].id, "definition", Some("élèves sortis comptés")).await.unwrap();
    let lots = ent.pilotage_concordance_lots(etab, dir, "direction").await.unwrap();
    let l = lots.iter().find(|l| l.id == lot).unwrap();
    assert_eq!((l.total, l.identiques, l.a_expliquer), (2, 0, 1));
}
