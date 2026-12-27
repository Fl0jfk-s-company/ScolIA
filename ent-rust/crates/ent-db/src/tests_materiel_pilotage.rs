//! Socle 44, lots RM10 et RM12 : indicateurs, déclaration CFC, droit d'accès, purge, journal, refus de la conception.
//! Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use crate::materiel_m1::{BienSaisie, PretSaisie, RetourSaisie};
use crate::materiel_pilotage::cellule;
use crate::tests_voyages_v0d::cadre;
use chrono::{Duration, Months};
use ent_auth::Role;
use ent_types::materiel_pilotage::*;

fn bien(etiquette: &str) -> BienSaisie {
    BienSaisie {
        etiquette: etiquette.into(),
        categorie: "informatique".into(),
        libelle: "Bien de test".into(),
        numero_serie: None,
        acquis_le: None,
        lieu_libelle: None,
    }
}

#[test]
fn cellule_neutralise_les_formules() {
    assert_eq!(cellule("=1+1"), "'=1+1");
    assert_eq!(cellule("a;b"), "\"a;b\"");
    assert_eq!(cellule("Le Cid"), "Le Cid");
}

#[tokio::test]
async fn indicateurs_et_declaration_cfc() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    let parent = c.a(c.parent, Role::Parent);
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();

    assert!(c.ent.materiel_pilotage_indicateurs(&prof).await.is_err());
    let i = c.ent.materiel_pilotage_indicateurs(&dir).await.unwrap();
    assert_eq!((i.cles_dehors, i.controles_echus, i.copies.len()), (0, 0, 0));

    assert!(c.ent.materiel_pilotage_cfc(&prof).await.is_err());
    assert!(c.ent.materiel_pilotage_cfc_reglage(&dir, CfcReglageDto { tranche_pages: 120 }).await.is_err());
    c.ent.materiel_pilotage_cfc_reglage(&dir, CfcReglageDto { tranche_pages: 180 }).await.unwrap();

    let ligne = CfcLigneSaisieDto {
        genre: "livre".into(),
        titre: "=Manuel".into(),
        auteur: None,
        editeur: None,
        pages_copiees: 3,
        exemplaires: 30,
    };
    // Hors période : rien à compléter.
    assert!(c.ent.materiel_pilotage_cfc_ligne_ajouter(&prof, ligne.clone()).await.is_err());
    let p = c
        .ent
        .materiel_pilotage_cfc_periode_creer(&dir, CfcPeriodeSaisieDto { du: jour, effectif_declare: 400 })
        .await
        .unwrap();
    assert_eq!(p.au, jour + Duration::days(27));
    assert!(c
        .ent
        .materiel_pilotage_cfc_periode_creer(&dir, CfcPeriodeSaisieDto { du: jour + Duration::days(10), effectif_declare: 400 })
        .await
        .is_err());
    assert!(c.ent.materiel_pilotage_cfc_ligne_ajouter(&parent, ligne.clone()).await.is_err());
    let id = c.ent.materiel_pilotage_cfc_ligne_ajouter(&prof, ligne).await.unwrap();
    // Une autre personne ne voit ni ne retire la ligne.
    assert!(c.ent.materiel_pilotage_cfc_mes_oeuvres(&dir).await.unwrap().oeuvres.is_empty());
    assert!(c.ent.materiel_pilotage_cfc_ligne_retirer(&dir, id).await.is_err());
    assert_eq!(c.ent.materiel_pilotage_cfc_mes_oeuvres(&prof).await.unwrap().oeuvres.len(), 1);
    let e = c.ent.materiel_pilotage_cfc_export(&dir, p.id).await.unwrap();
    assert!(e.csv.contains("livre;'=Manuel;;;3;30;90"));
    let t = c.ent.materiel_pilotage_cfc(&dir).await.unwrap();
    assert_eq!((t.tranche_pages, t.periodes.len()), (180, 1));
    c.ent.materiel_pilotage_cfc_ligne_retirer(&prof, id).await.unwrap();
}

#[tokio::test]
async fn acces_purge_journal_et_refus() {
    let Some(c) = cadre().await else { return };
    let dir = c.a(c.dir, Role::Direction);
    let prof = c.a(c.prof, Role::Prof);
    let jour = c.ent.jour_etablissement(c.etab).await.unwrap();
    let b = c.ent.materiel_bien_creer(&dir, bien("PIL-1")).await.unwrap();
    // CRM-13 : une étiquette ne désigne qu'un bien.
    assert!(c.ent.materiel_bien_creer(&dir, bien("PIL-1")).await.is_err());

    let pret = c
        .ent
        .materiel_preter(
            &dir,
            PretSaisie {
                bien_id: b.id,
                eleve_id: None,
                user_id: Some(c.prof),
                classe_id: None,
                responsable_user_id: None,
                retour_prevu: jour + Duration::days(30),
                etat_depart: None,
            },
        )
        .await
        .unwrap();

    // Droit d'accès : soi sans droit particulier ; autrui seulement avec `droits.traiter`, et journalisé.
    let moi = c.ent.materiel_pilotage_donnees(&prof, None, None).await.unwrap();
    assert_eq!(moi.sections[0].lignes.len(), 1);
    assert!(c.ent.materiel_pilotage_donnees(&prof, Some(c.dir), None).await.is_err());
    assert!(c.ent.materiel_pilotage_consultations(&prof).await.is_err());
    assert!(c.ent.materiel_pilotage_consultations(&dir).await.unwrap().is_empty());
    c.ent.materiel_pilotage_donnees(&dir, Some(c.prof), None).await.unwrap();
    assert_eq!(c.ent.materiel_pilotage_consultations(&dir).await.unwrap().len(), 1);

    // Purge : la direction n'a pas le droit de détruire ; un prêt ouvert ou soldé depuis peu reste.
    c.ent.materiel_retour(&dir, pret.id, RetourSaisie { etat_retour: None }).await.unwrap();
    assert!(c.ent.materiel_pilotage_purger(&dir, PurgeConfirmationDto { total_attendu: 0 }).await.is_err());
    assert_eq!(c.ent.materiel_pilotage_purge_apercu(&dir).await.unwrap().total(), 0);
    let plus_tard = jour.checked_add_months(Months::new(13)).unwrap();
    // Un total qui ne correspond pas à l'aperçu n'efface rien.
    assert!(c.ent.materiel_pilotage_purger_au(&dir, plus_tard, 5).await.is_err());
    let bilan = c.ent.materiel_pilotage_purger_au(&dir, plus_tard, 1).await.unwrap();
    assert_eq!(bilan.prets, 1);
    let moi = c.ent.materiel_pilotage_donnees(&prof, None, None).await.unwrap();
    assert!(moi.sections[0].lignes.is_empty());
}
