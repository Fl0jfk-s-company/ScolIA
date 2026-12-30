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
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    donner(
        &ent,
        etab,
        dir,
        &[
            "pilotage.lire",
            "pilotage.parametrer",
            "pilotage.vigies.lire",
            "pilotage.vigies.gerer",
            "pilotage.objectifs.gerer",
        ],
    )
    .await;
    donner(&ent, etab, prof, &["pilotage.lire"]).await;
    let jour = domain_eleve::horloge::jour_paris();
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, $2)")
        .bind(etab)
        .bind(jour)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let periode = ent
        .pilotage_periode_assurer(etab, dir, "direction", annee, "jour", jour, jour)
        .await
        .unwrap();
    let code = "effectifs.au_jour";
    ent.pilotage_recalculer(etab, dir, "direction", code, periode)
        .await
        .unwrap();
    let mesure = ent
        .pilotage_mesure(etab, dir, "direction", code, periode)
        .await
        .unwrap();

    assert!(matches!(
        ent.pilotage_vigie_regler(etab, prof, "prof", code, "en_dessous", 1.0, true)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.pilotage_vigies_alertes(etab, prof, "prof", periode)
            .await,
        Err(EntDbError::Forbidden)
    ));
    ent.pilotage_vigie_regler(
        etab,
        dir,
        "direction",
        code,
        "en_dessous",
        1_000_000.0,
        true,
    )
    .await
    .unwrap();
    let alertes = ent
        .pilotage_vigies_alertes(etab, dir, "direction", periode)
        .await
        .unwrap();
    // Le passage quotidien ne double pas une alerte déjà posée.
    assert_eq!(
        ent.pilotage_vigies_passage_systeme(etab, domain_eleve::horloge::jour_paris())
            .await
            .unwrap(),
        0
    );
    match mesure {
        // Cellule diffusable : une seule alerte, même relue deux fois.
        Some(v) => {
            assert_eq!(
                ent.pilotage_vigies_alertes(etab, dir, "direction", periode)
                    .await
                    .unwrap()
                    .len(),
                alertes.len()
            );
            let a = alertes.iter().find(|a| a.indicateur_code == code).unwrap();
            assert_eq!(a.valeur, v);
            assert!(ent
                .pilotage_vigie_suivre(etab, dir, "direction", a.id, "close", None)
                .await
                .is_err());
            ent.pilotage_vigie_suivre(
                etab,
                dir,
                "direction",
                a.id,
                "close",
                Some("Campagne d'inscription lancée"),
            )
            .await
            .unwrap();
            // Seuil de diffusion relevé après coup : la copie gardée par l'alerte ne sort plus.
            if ent
                .pilotage_parametrer(etab, dir, "direction", code, false, Some(1000))
                .await
                .is_ok()
            {
                let masquee = ent
                    .pilotage_mesure(etab, dir, "direction", code, periode)
                    .await
                    .unwrap()
                    .is_none();
                let apres = ent
                    .pilotage_vigies_alertes(etab, dir, "direction", periode)
                    .await
                    .unwrap();
                assert_eq!(!apres.iter().any(|a| a.indicateur_code == code), masquee);
                ent.pilotage_parametrer(etab, dir, "direction", code, false, None)
                    .await
                    .unwrap();
            }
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
    assert!(matches!(
        ent.pilotage_objectif_fixer(etab, prof, "prof", o.clone(), None)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let v1 = ent
        .pilotage_objectif_fixer(etab, dir, "direction", o.clone(), None)
        .await
        .unwrap();
    assert!(ent
        .pilotage_objectif_statut(etab, dir, "direction", v1, "abandonne", None, None)
        .await
        .is_err());
    let v2 = ent
        .pilotage_objectif_fixer(
            etab,
            dir,
            "direction",
            NouvelObjectif { cible: 40.0, ..o },
            Some(v1),
        )
        .await
        .unwrap();
    ent.pilotage_objectif_statut(
        etab,
        dir,
        "direction",
        v2,
        "adopte",
        Some(jour),
        Some("CA du jour"),
    )
    .await
    .unwrap();
    let lus = ent.pilotage_objectifs(etab, prof, "prof").await.unwrap();
    assert!(lus
        .iter()
        .any(|x| x.id == v2 && x.version == 2 && x.statut == "adopte"));
    assert!(!lus.iter().any(|x| x.id == v1));
}

#[tokio::test]
async fn concordance_compare_et_explique() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    donner(
        &ent,
        etab,
        dir,
        &[
            "pilotage.lire",
            "pilotage.parametrer",
            "pilotage.concordance",
        ],
    )
    .await;
    donner(&ent, etab, prof, &["pilotage.lire"]).await;
    let jour = domain_eleve::horloge::jour_paris();
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, $2)")
        .bind(etab)
        .bind(jour)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let periode = ent
        .pilotage_periode_assurer(etab, dir, "direction", annee, "jour", jour, jour)
        .await
        .unwrap();
    ent.pilotage_recalculer(etab, dir, "direction", "effectifs.au_jour", periode)
        .await
        .unwrap();
    let texte = "effectifs.au_jour;Établissement;100000\neffectifs.au_jour;Niveau inconnu;3";
    assert!(matches!(
        ent.pilotage_concordance_importer(etab, prof, "prof", "charlemagne", periode, texte)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let lot = ent
        .pilotage_concordance_importer(etab, dir, "direction", "charlemagne", periode, texte)
        .await
        .unwrap();
    let ecarts = ent
        .pilotage_concordance_ecarts(etab, dir, "direction", lot)
        .await
        .unwrap();
    assert_eq!(ecarts.len(), 2);
    assert_eq!(
        ecarts[1].valeur_scolia, None,
        "une cellule inconnue n'invente aucun zéro"
    );
    ent.pilotage_concordance_expliquer(
        etab,
        dir,
        "direction",
        ecarts[0].id,
        "definition",
        Some("élèves sortis comptés"),
    )
    .await
    .unwrap();
    let lots = ent
        .pilotage_concordance_lots(etab, dir, "direction")
        .await
        .unwrap();
    let l = lots.iter().find(|l| l.id == lot).unwrap();
    assert_eq!((l.total, l.identiques, l.a_expliquer), (2, 0, 1));
}

#[tokio::test]
async fn rapport_fige_et_enquete_validee() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let (etab, dir, prof) = (
        cast.etablissement_id,
        cast.direction.user_id,
        cast.prof.user_id,
    );
    donner(
        &ent,
        etab,
        dir,
        &[
            "pilotage.lire",
            "pilotage.parametrer",
            "pilotage.rapports.lire",
            "pilotage.rapports.rediger",
            "pilotage.rapports.valider",
            "pilotage.enquetes.lire",
            "pilotage.enquetes.preparer",
            "pilotage.enquetes.gerer",
            "pilotage.enquetes.valider",
        ],
    )
    .await;
    donner(&ent, etab, prof, &["pilotage.lire"]).await;
    let jour = domain_eleve::horloge::jour_paris();
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, $2)")
        .bind(etab)
        .bind(jour)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let periode = ent
        .pilotage_periode_assurer(etab, dir, "direction", annee, "jour", jour, jour)
        .await
        .unwrap();
    ent.pilotage_recalculer(etab, dir, "direction", "effectifs.au_jour", periode)
        .await
        .unwrap();
    // Sans division dans la base d'essai, ce calcul peut n'avoir rien à compter : les écrans doivent le supporter.
    let _ = ent
        .pilotage_recalculer(etab, dir, "direction", "structure.divisions", periode)
        .await;

    assert!(matches!(
        ent.pilotage_rapport_creer(etab, prof, "prof", "rentree", periode)
            .await,
        Err(EntDbError::Forbidden)
    ));
    let r = ent
        .pilotage_rapport_creer(etab, dir, "direction", "rentree", periode)
        .await
        .unwrap();
    let d = ent
        .pilotage_rapport(etab, dir, "direction", r)
        .await
        .unwrap();
    assert_eq!(d.sections.len(), 3);
    let s = d.sections[2].0.id;
    ent.pilotage_rapport_section(
        etab,
        dir,
        "direction",
        r,
        Some(s),
        "Organisation",
        "<b>Rentrée calme</b>",
        None,
        false,
    )
    .await
    .unwrap();
    ent.pilotage_rapport_figer(etab, dir, "direction", r)
        .await
        .unwrap();
    assert!(ent
        .pilotage_rapport_section(etab, dir, "direction", r, Some(s), "Autre", "", None, false)
        .await
        .is_err());
    ent.pilotage_rapport_suite(
        etab,
        dir,
        "direction",
        r,
        Some("Conseil d'établissement"),
        Some(jour),
        None,
        Some("Une coquille"),
    )
    .await
    .unwrap();
    let html = ent
        .pilotage_rapport_html(etab, dir, "direction", r)
        .await
        .unwrap();
    assert!(
        html.contains("&lt;b&gt;Rentrée calme")
            && !html.contains("<b>Rentrée")
            && html.contains("Erratum"),
        "{html}"
    );

    let c = ent
        .pilotage_campagne_ouvrir(etab, dir, "direction", "EQ-12", periode, jour, None, None)
        .await
        .unwrap();
    ent.pilotage_campagne_saisir(
        etab,
        dir,
        "direction",
        c,
        None,
        Some("Nombre de postes"),
        None,
        None,
    )
    .await
    .unwrap();
    assert!(ent
        .pilotage_campagne_etape(etab, dir, "direction", c, "soumettre", None, None)
        .await
        .is_err());
    let l = ent
        .pilotage_campagne_lignes(etab, dir, "direction", c)
        .await
        .unwrap()[0]
        .id;
    ent.pilotage_campagne_saisir(etab, dir, "direction", c, Some(l), None, Some("12"), None)
        .await
        .unwrap();
    for (etape, date, texte) in [
        ("soumettre", None, None),
        ("valider", None, None),
        ("transmettre", Some(jour), Some("BEE")),
    ] {
        ent.pilotage_campagne_etape(etab, dir, "direction", c, etape, date, texte)
            .await
            .unwrap();
    }
    assert!(ent
        .pilotage_campagne_ouvrir(
            etab,
            dir,
            "direction",
            "EQ-12",
            periode,
            jour,
            Some(c),
            None
        )
        .await
        .is_err());
    let v2 = ent
        .pilotage_campagne_ouvrir(
            etab,
            dir,
            "direction",
            "EQ-12",
            periode,
            jour,
            Some(c),
            Some("Erreur de saisie"),
        )
        .await
        .unwrap();
    let toutes = ent
        .pilotage_campagnes(etab, dir, "direction")
        .await
        .unwrap();
    assert!(
        toutes.iter().any(|x| x.id == v2 && x.version == 2) && !toutes.iter().any(|x| x.id == c)
    );

    // Un chiffre calculé ne se corrige pas à la main.
    let k = ent
        .pilotage_campagne_ouvrir(etab, dir, "direction", "EQ-01", periode, jour, None, None)
        .await
        .unwrap();
    if let Some(x) = ent
        .pilotage_campagne_lignes(etab, dir, "direction", k)
        .await
        .unwrap()
        .iter()
        .find(|x| x.source == "calcul")
    {
        assert!(ent
            .pilotage_campagne_saisir(etab, dir, "direction", k, Some(x.id), None, Some("0"), None)
            .await
            .is_err());
    }
}
