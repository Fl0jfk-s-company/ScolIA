//! Socle 51, lot PBA2 (unités post-bac). Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::postbac_pba1::ChangementStatut;
use crate::postbac_pba2::*;
use crate::tests_paie_rh1::donner;
use chrono::{Duration, NaiveDate};
use domain_eleve::siret_cle_valide;
use domain_eleve::StatutApprenant;
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

fn aujourdhui() -> NaiveDate {
    domain_eleve::horloge::jour_paris()
}

async fn apprenant(ent: &PgEnt, etab: Uuid) -> Uuid {
    let nom = Uuid::new_v4().simple().to_string()[..6].replace(char::is_numeric, "x");
    ent.create_eleve(domain_eleve::CreateEleve {
        etablissement_id: etab,
        nom: format!("Uni{nom}"),
        prenom: "Noé".into(),
        ine: None,
        sexe: Some("M".into()),
        date_naissance: NaiveDate::from_ymd_opt(2006, 1, 9),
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

fn siret_valide() -> String {
    loop {
        let n = Uuid::new_v4().as_u128() % 10_000_000_000_000;
        for d in 0..10 {
            let s = format!("{n:013}{d}");
            if siret_cle_valide(&s) {
                return s;
            }
        }
    }
}

fn code(prefixe: &str) -> String {
    format!(
        "{prefixe}{}",
        Uuid::new_v4().simple().to_string()[..8].to_uppercase()
    )
}

fn unite(nature: &str, modele: Option<&str>, cfa: Option<Uuid>) -> NouvelleUnite {
    NouvelleUnite {
        nature: nature.into(),
        code: code("U"),
        libelle: "BTS Management".into(),
        formation_code: Some("BTS-MCO".into()),
        modele: modele.map(Into::into),
        cfa_partenaire_id: cfa,
        numero_declaration_activite: None,
        du: aujourdhui() - Duration::days(30),
    }
}

#[tokio::test]
async fn unites_modele_par_unite_cfa_partenaire_et_journal() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["postbac.unites"]).await;
    let nv_cfa = |s: String| NouveauCfa {
        raison_sociale: "CFA des métiers".into(),
        siret: s,
        uai: Some("0761234a".into()),
        contact_nom: Some("M. Roux".into()),
        contact_courriel: Some("roux@cfa.example".into()),
    };
    // Droit : un parent ne déclare rien.
    assert!(matches!(
        ent.cfa_declarer(
            etab,
            cast.parent_lea.user_id,
            "parent",
            &nv_cfa(siret_valide())
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(
        ent.cfa_declarer(etab, dir, "direction", &nv_cfa("12345678901234".into()))
            .await
            .is_err(),
        "clé de Luhn"
    );
    let s = siret_valide();
    let cfa = ent
        .cfa_declarer(etab, dir, "direction", &nv_cfa(s.clone()))
        .await
        .unwrap();
    assert!(
        ent.cfa_declarer(etab, dir, "direction", &nv_cfa(s))
            .await
            .is_err(),
        "SIRET unique"
    );
    let liste = ent.cfa_lister(etab, dir, "direction").await.unwrap();
    assert!(liste
        .iter()
        .any(|c| c.id == cfa && c.uai.as_deref() == Some("0761234A") && !c.archive));
    // Modèle imposé par la nature.
    assert!(
        ent.unite_creer(etab, dir, "direction", &unite("ufa", None, None))
            .await
            .is_err(),
        "UFA sans CFA partenaire"
    );
    assert!(ent
        .unite_creer(
            etab,
            dir,
            "direction",
            &unite("ufa", Some("m2_cfa"), Some(cfa))
        )
        .await
        .is_err());
    assert!(ent
        .unite_creer(etab, dir, "direction", &unite("cfa", Some("m1_ufa"), None))
        .await
        .is_err());
    assert!(
        ent.unite_creer(etab, dir, "direction", &unite("cfa", None, Some(cfa)))
            .await
            .is_err(),
        "partenaire seulement en M1"
    );
    assert!(ent
        .unite_creer(etab, dir, "direction", &unite("atelier", None, None))
        .await
        .is_err());
    let ufa = ent
        .unite_creer(etab, dir, "direction", &unite("ufa", None, Some(cfa)))
        .await
        .unwrap();
    let mut c = unite("cfa", None, None);
    c.numero_declaration_activite = Some("11760123476".into());
    let cfa_unite = ent.unite_creer(etab, dir, "direction", &c).await.unwrap();
    let mut mauvais = unite("section_bts", None, None);
    mauvais.numero_declaration_activite = Some("11760123476".into());
    assert!(
        ent.unite_creer(etab, dir, "direction", &mauvais)
            .await
            .is_err(),
        "NDA réservé au M2"
    );
    let bts = ent
        .unite_creer(etab, dir, "direction", &unite("section_bts", None, None))
        .await
        .unwrap();
    // Code unique.
    let mut doublon = unite("cpge", None, None);
    doublon.code = c.code.to_lowercase();
    assert!(ent
        .unite_creer(etab, dir, "direction", &doublon)
        .await
        .is_err());
    let toutes = ent.unite_lister(etab, dir, "direction").await.unwrap();
    for id in [ufa, cfa_unite, bts] {
        assert!(toutes.iter().any(|u| u.id == id));
    }
    assert_eq!(
        toutes
            .iter()
            .find(|u| u.id == ufa)
            .unwrap()
            .modele
            .as_deref(),
        Some("m1_ufa")
    );
    // CFA partenaire : seulement pour une unité en M1.
    let autre = ent
        .cfa_declarer(etab, dir, "direction", &nv_cfa(siret_valide()))
        .await
        .unwrap();
    assert!(ent
        .unite_cfa_partenaire(etab, dir, "direction", bts, autre, None)
        .await
        .is_err());
    ent.unite_cfa_partenaire(etab, dir, "direction", ufa, autre, Some(Uuid::new_v4()))
        .await
        .unwrap();
    let u = ent
        .unite_lister(etab, dir, "direction")
        .await
        .unwrap()
        .into_iter()
        .find(|u| u.id == ufa)
        .unwrap();
    assert_eq!(u.cfa_partenaire_id, Some(autre));
    assert!(u.convention_objet_id.is_some());
    // Fermeture : date postérieure à l'ouverture, une seule fois.
    assert!(ent
        .unite_fermer(
            etab,
            dir,
            "direction",
            ufa,
            aujourdhui() - Duration::days(40)
        )
        .await
        .is_err());
    ent.unite_fermer(etab, dir, "direction", ufa, aujourdhui())
        .await
        .unwrap();
    assert!(ent
        .unite_fermer(etab, dir, "direction", ufa, aujourdhui())
        .await
        .is_err());
    assert!(
        ent.unite_cfa_partenaire(etab, dir, "direction", ufa, cfa, None)
            .await
            .is_err(),
        "unité fermée"
    );
    // Journal : création, CFA, convention, fermeture ; en ajout seul.
    let (n,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM ent_postbac_unite_journal WHERE unite_id = $1")
            .bind(ufa)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(n, 4);
    assert!(
        sqlx::query("DELETE FROM ent_postbac_unite_journal WHERE unite_id = $1")
            .bind(ufa)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        sqlx::query("UPDATE ent_postbac_unite_journal SET detail = 'x' WHERE unite_id = $1")
            .bind(ufa)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
}

#[tokio::test]
async fn sous_publics_periodisation_et_effectifs_par_statut() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let (dir, admin) = (cast.direction.user_id, cast.administratif.user_id);
    donner(&ent, etab, dir, &["postbac.unites"]).await;
    donner(&ent, etab, admin, &["eleves.scolarite.gerer"]).await;
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, ent_aujourdhui())")
        .bind(etab)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let u = ent
        .unite_creer(etab, dir, "direction", &unite("section_bts", None, None))
        .await
        .unwrap();
    let mut groupes = Vec::new();
    for lib in ["Apprentis", "Scolaires"] {
        let g = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_groupe (id, etablissement_id, annee_id, code, libelle) VALUES ($1,$2,$3,$4,$5)")
            .bind(g).bind(etab).bind(annee).bind(format!("G{}", &g.simple().to_string()[..8])).bind(lib)
            .execute(ent.pool_verif()).await.unwrap();
        groupes.push(g);
    }
    assert!(ent
        .postbac_sous_public_rattacher(etab, dir, "direction", u, groupes[0], "autre")
        .await
        .is_err());
    assert!(
        ent.postbac_sous_public_rattacher(etab, dir, "direction", u, Uuid::new_v4(), "apprentis")
            .await
            .is_err(),
        "groupe inconnu"
    );
    assert!(ent
        .postbac_sous_public_rattacher(
            etab,
            cast.parent_lea.user_id,
            "parent",
            u,
            groupes[0],
            "apprentis"
        )
        .await
        .is_err());
    let sp = ent
        .postbac_sous_public_rattacher(etab, dir, "direction", u, groupes[0], "apprentis")
        .await
        .unwrap();
    ent.postbac_sous_public_rattacher(etab, dir, "direction", u, groupes[1], "scolaires")
        .await
        .unwrap();
    let autre = ent
        .unite_creer(etab, dir, "direction", &unite("cpge", None, None))
        .await
        .unwrap();
    assert!(
        ent.postbac_sous_public_rattacher(etab, dir, "direction", autre, groupes[0], "apprentis")
            .await
            .is_err(),
        "un groupe, une unité"
    );
    assert_eq!(
        ent.postbac_sous_publics(etab, dir, "direction", u)
            .await
            .unwrap()
            .len(),
        2
    );
    // Périodisation : choix puis correction.
    assert!(ent
        .postbac_periodisation_choisir(etab, dir, "direction", u, annee, "quadrimestres")
        .await
        .is_err());
    assert_eq!(
        ent.postbac_periodisation(etab, dir, "direction", u, annee)
            .await
            .unwrap(),
        None
    );
    ent.postbac_periodisation_choisir(etab, dir, "direction", u, annee, "trimestres")
        .await
        .unwrap();
    ent.postbac_periodisation_choisir(etab, dir, "direction", u, annee, "semestres")
        .await
        .unwrap();
    assert_eq!(
        ent.postbac_periodisation(etab, dir, "direction", u, annee)
            .await
            .unwrap()
            .as_deref(),
        Some("semestres")
    );
    // Effectifs : un apprenti, un scolaire déclaré, un élève sans statut daté (compté scolaire), le même élève dans deux groupes.
    let jour = aujourdhui();
    let (e1, e2, e3) = (
        apprenant(&ent, etab).await,
        apprenant(&ent, etab).await,
        apprenant(&ent, etab).await,
    );
    for (e, g) in [
        (e1, groupes[0]),
        (e2, groupes[1]),
        (e3, groupes[1]),
        (e1, groupes[1]),
    ] {
        sqlx::query("INSERT INTO ent_affectation (id, etablissement_id, annee_id, eleve_id, groupe_id, date_debut) VALUES (gen_random_uuid(),$1,$2,$3,$4,$5)")
            .bind(etab).bind(annee).bind(e).bind(g).bind(jour - Duration::days(20)).execute(ent.pool_verif()).await.unwrap();
    }
    for (e, st) in [
        (e1, StatutApprenant::Apprenti),
        (e2, StatutApprenant::Scolaire),
    ] {
        ent.statut_ouvrir(
            admin,
            "administratif",
            ChangementStatut {
                etablissement_id: etab,
                eleve_id: e,
                statut: st,
                date_effet: jour - Duration::days(25),
                source: "inscription".into(),
                source_ref: None,
                motif: None,
            },
        )
        .await
        .unwrap();
    }
    let eff = ent
        .postbac_effectifs(etab, dir, "direction", u, jour)
        .await
        .unwrap();
    let nb = |s: &str| eff.iter().find(|x| x.statut == s).map_or(0, |x| x.effectif);
    assert_eq!((nb("apprenti"), nb("scolaire")), (1, 2));
    // Retrait du sous-public des scolaires : e2 et e3 ne comptent plus.
    let sp2 = ent
        .postbac_sous_publics(etab, dir, "direction", u)
        .await
        .unwrap()
        .into_iter()
        .find(|s| s.nature == "scolaires")
        .unwrap();
    ent.postbac_sous_public_retirer(etab, dir, "direction", sp2.id)
        .await
        .unwrap();
    assert!(ent
        .postbac_sous_public_retirer(etab, dir, "direction", sp2.id)
        .await
        .is_err());
    let eff = ent
        .postbac_effectifs(etab, dir, "direction", u, jour)
        .await
        .unwrap();
    assert_eq!(eff.iter().map(|x| x.effectif).sum::<i64>(), 1);
    let _ = sp;
}
