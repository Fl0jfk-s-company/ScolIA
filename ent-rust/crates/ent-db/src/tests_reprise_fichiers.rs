//! Reprise par fichier tableur : essai, écarts, application, doublons, annulation, droits,
//! comparaison des absences (données fictives, base locale de test, feature `labo`).

use super::tests_inscriptions::{adm, labo};
use super::*;
use ent_types::reprise_fichiers::*;
use uuid::Uuid;

async fn eleve(ent: &PgEnt, etab: Uuid, nom: &str, ine: Option<&str>, naissance: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, ine, status, date_naissance)
         VALUES ($1,$2,$3,'Zoé',$4,'actif',$5::date)",
    )
    .bind(id)
    .bind(etab)
    .bind(nom)
    .bind(ine)
    .bind(naissance)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    id
}

fn essai(domaine: &str, contenu: &str) -> EssaiBody {
    let d = ent_types::reprise_fichiers::domaine(domaine).unwrap();
    let t = crate::reprise_fichiers::lire_tableau(contenu).unwrap();
    EssaiBody {
        domaine: domaine.into(),
        source: "charlemagne".into(),
        nom_fichier: "fictif.csv".into(),
        contenu: contenu.into(),
        correspondance: Correspondance {
            colonnes: crate::reprise_fichiers::proposer_colonnes(d, &t.titres),
            valeurs: vec![ValeurTraduite {
                champ: "valeur".into(),
                valeur_source: "ABS".into(),
                valeur_cible: "Absence".into(),
            }],
        },
        nom_seul_accepte: false,
    }
}

const ABSENCES: &str = "Nom;Prénom;Date de naissance;INE;Date;Type;Motif
Martin;Zoé;02/03/2012;;06/10/2025;ABS;Maladie
Inconnu;Zoé;02/03/2012;;06/10/2025;ABS;
Autre;Zoé;;123456789AB;07/10/2025;ABS;
Martin;Zoé;02/03/2012;;06/10/2025;ABS;Maladie
Martin;Zoé;02/03/2012;;le 8;ABS;
Autre;Zoé;;;09/10/2025;ABS;
";

#[tokio::test]
async fn essai_application_doublons_historique_annulation() {
    let Some((ent, c)) = labo().await else { return };
    let (etab, prof) = (c.etablissement_id, c.prof.user_id);
    let (dir, role) = adm(&c);
    let martin = eleve(&ent, etab, "Martin", None, "2012-03-02").await;
    eleve(&ent, etab, "Autre", Some("123456789AB"), "2011-01-01").await;

    let b = essai("absences", ABSENCES);
    let r = ent
        .reprise_essai_for_actor(etab, dir, role, &b)
        .await
        .unwrap();
    assert_eq!(
        (r.lot.pretes, r.lot.ecarts, r.lot.doublons),
        (2, 3, 1),
        "{:?}",
        r.lignes
    );
    assert_eq!(r.totaux.len(), 1);
    assert_eq!(
        (r.totaux[0].mois.as_str(), r.totaux[0].personnes),
        ("2025-10", 2)
    );
    // À blanc : rien dans l'historique.
    assert!(ent
        .reprise_historique_for_actor(etab, dir, role, martin)
        .await
        .unwrap()
        .is_empty());
    assert!(
        ent.reprise_essai_for_actor(etab, prof, "prof", &b)
            .await
            .is_err(),
        "droit requis"
    );

    let r = ent
        .reprise_appliquer_for_actor(etab, dir, role, r.lot.id)
        .await
        .unwrap();
    assert_eq!(r.lot.statut, "applique");
    let lignes = ent
        .reprise_lignes_for_actor(etab, dir, role, r.lot.id, 0)
        .await
        .unwrap();
    assert_eq!(
        lignes
            .iter()
            .map(|l| (l.numero, l.personne.as_str()))
            .collect::<Vec<_>>(),
        [(2, "Martin Zoé"), (4, "Autre Zoé")]
    );
    assert!(ent
        .reprise_lignes_for_actor(etab, prof, "prof", r.lot.id, 0)
        .await
        .is_err());
    let h = ent
        .reprise_historique_for_actor(etab, dir, role, martin)
        .await
        .unwrap();
    assert_eq!(h.len(), 1);
    assert_eq!(h[0].valeur.as_deref(), Some("Absence"), "valeur traduite");
    assert!(ent
        .reprise_appliquer_for_actor(etab, dir, role, r.lot.id)
        .await
        .is_err());

    // La correspondance est mémorisée ; le même fichier ne se reprend pas deux fois.
    let lues = ent
        .reprise_colonnes_for_actor(
            etab,
            dir,
            role,
            &LireColonnesBody {
                domaine: "absences".into(),
                source: "charlemagne".into(),
                contenu: ABSENCES.into(),
            },
        )
        .await
        .unwrap();
    assert_eq!(lues.correspondance.valeurs.len(), 1);
    let bis = ent
        .reprise_essai_for_actor(etab, dir, role, &b)
        .await
        .unwrap();
    assert_eq!((bis.lot.pretes, bis.lot.doublons), (0, 3));

    // Comparaison avec l'appel de ScolIA (aucune absence saisie ici) : tout est « fichier seul ».
    let c = ent
        .reprise_comparer_absences_for_actor(etab, dir, role, r.lot.id)
        .await
        .unwrap();
    assert_eq!((c.concordantes, c.ecarts.len()), (0, 2));
    assert!(c.ecarts.iter().all(|e| e.cote == "fichier_seul"));
    assert_eq!(c.total, 2);

    let a = ent
        .reprise_annuler_for_actor(etab, dir, role, r.lot.id)
        .await
        .unwrap();
    assert_eq!(
        (a.lot.statut.as_str(), a.lot.pretes),
        ("annule", 2),
        "les comptes restent"
    );
    assert!(ent
        .reprise_historique_for_actor(etab, dir, role, martin)
        .await
        .unwrap()
        .is_empty());
    assert!(ent
        .reprise_annuler_for_actor(etab, dir, role, r.lot.id)
        .await
        .is_err());
    // Annulé : le fichier se reprend de nouveau.
    let ter = ent
        .reprise_essai_for_actor(etab, dir, role, &b)
        .await
        .unwrap();
    assert_eq!(ter.lot.pretes, 2);
}

#[tokio::test]
async fn un_autre_etablissement_ne_voit_ni_le_lot_ni_les_eleves() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (dir, role) = adm(&c);
    eleve(&ent, etab, "Martin", None, "2012-03-02").await;
    let r = ent
        .reprise_essai_for_actor(etab, dir, role, &essai("absences", ABSENCES))
        .await
        .unwrap();
    let Some((_, c2)) = labo().await else { return };
    let autre = c2.etablissement_id;
    let (dir2, role2) = adm(&c2);
    assert!(ent
        .reprise_rapport_for_actor(autre, dir2, role2, r.lot.id)
        .await
        .is_err());
    assert!(ent
        .reprise_appliquer_for_actor(autre, dir2, role2, r.lot.id)
        .await
        .is_err());
    let r2 = ent
        .reprise_essai_for_actor(autre, dir2, role2, &essai("absences", ABSENCES))
        .await
        .unwrap();
    assert_eq!(
        r2.lot.pretes, 0,
        "les élèves du voisin ne se rapprochent pas"
    );
}

/// Les noms d'un essai jamais repris et des lignes écartées ne restent pas ; l'historique repris, si.
#[tokio::test]
async fn les_essais_abandonnes_et_les_ecarts_s_effacent_l_historique_reste() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let (dir, role) = adm(&c);
    let martin = eleve(&ent, etab, "Martin", None, "2012-03-02").await;
    let b = essai("absences", ABSENCES);
    let repris = ent
        .reprise_essai_for_actor(etab, dir, role, &b)
        .await
        .unwrap()
        .lot
        .id;
    ent.reprise_appliquer_for_actor(etab, dir, role, repris)
        .await
        .unwrap();
    let abandonne = ent
        .reprise_essai_for_actor(etab, dir, role, &b)
        .await
        .unwrap()
        .lot
        .id;
    let maintenant = chrono::Utc::now();
    assert_eq!(
        ent.reprise_essais_purger(etab, maintenant).await.unwrap(),
        0
    );
    let plus_tard = maintenant + chrono::Duration::days(31);
    assert!(ent.reprise_essais_purger(etab, plus_tard).await.unwrap() > 0);
    let r = ent
        .reprise_rapport_for_actor(etab, dir, role, abandonne)
        .await
        .unwrap();
    assert_eq!((r.lot.statut.as_str(), r.lignes.len()), ("annule", 0));
    let r = ent
        .reprise_rapport_for_actor(etab, dir, role, repris)
        .await
        .unwrap();
    assert_eq!((r.lot.statut.as_str(), r.lignes.len()), ("applique", 0));
    assert_eq!(
        ent.reprise_historique_for_actor(etab, dir, role, martin)
            .await
            .unwrap()
            .len(),
        1
    );
}
