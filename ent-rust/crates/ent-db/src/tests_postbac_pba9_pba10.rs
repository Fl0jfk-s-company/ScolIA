//! Socle 51, lots PBA9 (suivi, livret, entretiens, alertes) et PBA10 (dérogations, avis d'aptitude, référents).
//! Scénarios contre la base locale de test (feature `labo`).

use super::*;
use crate::postbac_pba7::NouveauContrat;
use crate::tests_paie_rh1::donner;
use chrono::{Duration, NaiveDate, Utc};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

fn aujourdhui() -> NaiveDate {
    domain_eleve::horloge::jour_paris()
}

fn siret_valide() -> String {
    loop {
        let n = Uuid::new_v4().as_u128() % 10_000_000_000_000;
        for d in 0..10 {
            let s = format!("{n:013}{d}");
            if domain_eleve::siret_cle_valide(&s) {
                return s;
            }
        }
    }
}

async fn apprenant(ent: &PgEnt, etab: Uuid, naissance: NaiveDate) -> Uuid {
    let nom = Uuid::new_v4().simple().to_string()[..6].replace(char::is_numeric, "x");
    ent.create_eleve(domain_eleve::CreateEleve {
        etablissement_id: etab,
        nom: format!("Liv{nom}"),
        prenom: "Noa".into(),
        ine: None,
        sexe: Some("M".into()),
        date_naissance: Some(naissance),
        numero_badge: None,
        redoublant: false,
        classe: None,
        regime: None,
        mef: None,
        site: None,
        date_entree: Some(aujourdhui() - Duration::days(300)),
        date_sortie: None,
        motif_sortie: None,
        actor_user_id: None,
    })
    .await
    .unwrap()
    .id
}

async fn personne(ent: &PgEnt, etab: Uuid, nom: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_personne (id, etablissement_id, nom, prenom, email) VALUES ($1,$2,$3,'Paul','p@exemple.test')")
        .bind(id).bind(etab).bind(nom).execute(ent.pool_verif()).await.unwrap();
    id
}

async fn contrat_et_lien(ent: &PgEnt, etab: Uuid, coo: Uuid, eleve: Uuid) -> (Uuid, String, Uuid) {
    let siret = siret_valide();
    let employeur = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_entreprise (id, etablissement_id, raison_sociale, siret, created_by_user_id) VALUES ($1,$2,'Atelier Livret',$3,$4)")
        .bind(employeur).bind(etab).bind(&siret).bind(coo).execute(ent.pool_verif()).await.unwrap();
    let debut = aujourdhui() - Duration::days(30);
    let c = ent
        .contrat_enregistrer(
            etab,
            coo,
            "direction",
            &NouveauContrat {
                eleve_id: eleve,
                source: "scolia".into(),
                reference_source: None,
                employeur_entreprise_id: employeur,
                siret_execution: siret,
                diplome_code: "BTS-MCO".into(),
                rncp_code: None,
                opco_code: None,
                debut,
                fin: debut + Duration::days(364),
                debut_formation: Some(debut),
                numero_depot: None,
                etat_initial: "projet".into(),
                duree_derogatoire: false,
            },
        )
        .await
        .unwrap();
    let maitre = personne(ent, etab, "Maitre").await;
    ent.maitre_declarer(etab, coo, "direction", c, maitre, debut)
        .await
        .unwrap();
    let (lien, jeton) = ent
        .lien_ouvrir(etab, coo, "direction", c, maitre, 30)
        .await
        .unwrap();
    (c, jeton, lien)
}

#[tokio::test]
async fn pba9_visite_livret_entretien_alerte() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let coo = cast.direction.user_id;
    donner(
        &ent,
        etab,
        coo,
        &["apprentissage.contrats", "apprentissage.livret"],
    )
    .await;
    let eleve = apprenant(&ent, etab, NaiveDate::from_ymd_opt(2005, 5, 5).unwrap()).await;
    // Le compte de l'apprenti : un compte quelconque rattaché à l'élève.
    let user_apprenti = cast.cpe.user_id;
    sqlx::query(
        "INSERT INTO ent_eleve_compte (etablissement_id, eleve_id, user_id) VALUES ($1,$2,$3)",
    )
    .bind(etab)
    .bind(eleve)
    .bind(user_apprenti)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let (c, jeton, lien) = contrat_et_lien(&ent, etab, coo, eleve).await;
    let autre_eleve = apprenant(&ent, etab, NaiveDate::from_ymd_opt(2005, 6, 6).unwrap()).await;
    let (c2, jeton2, _) = contrat_et_lien(&ent, etab, coo, autre_eleve).await;

    // Droits : un parent n'accède à rien.
    assert!(matches!(
        ent.visites_du_contrat(etab, cast.parent_lea.user_id, "parent", c)
            .await,
        Err(EntDbError::Forbidden)
    ));

    // ── Visite : planifiée, confirmée par le maître (lien), réalisée avec compte rendu ──
    let v = ent
        .visite_planifier(
            etab,
            coo,
            "direction",
            c,
            Utc::now() + Duration::days(7),
            Some("Atelier"),
            coo,
        )
        .await
        .unwrap();
    let vues = ent.lien_visites(&jeton).await.unwrap();
    assert_eq!(vues.len(), 1);
    assert!(
        ent.lien_visite_confirmer(&jeton2, v).await.is_err(),
        "le maître d'un autre contrat ne confirme pas cette visite"
    );
    ent.lien_visite_confirmer(&jeton, v).await.unwrap();
    assert!(
        ent.lien_visite_confirmer(&jeton, v).await.is_err(),
        "déjà confirmée"
    );
    assert!(ent
        .visite_realiser(etab, coo, "direction", v, aujourdhui(), "  ", false)
        .await
        .is_err());
    ent.visite_realiser(
        etab,
        coo,
        "direction",
        v,
        aujourdhui(),
        "Visite satisfaisante.",
        true,
    )
    .await
    .unwrap();
    let vs = ent
        .visites_du_contrat(etab, coo, "direction", c)
        .await
        .unwrap();
    assert_eq!((vs[0].etat.as_str(), vs[0].assiste_ia), ("realisee", true));
    assert!(
        ent.visite_annuler(etab, coo, "direction", v).await.is_err(),
        "visite close"
    );
    assert!(
        sqlx::query("DELETE FROM ent_apprentissage_visite WHERE id = $1")
            .bind(v)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    // ── Livret : versions en ajout seul, l'employeur ne voit que le livret ──
    let d = aujourdhui();
    ent.livret_saisir_formateur(
        etab,
        coo,
        "direction",
        c,
        "C1",
        "Accueillir le client",
        d,
        "En cours d'acquisition",
        Some(2),
    )
    .await
    .unwrap();
    ent.livret_saisir_formateur(
        etab,
        coo,
        "direction",
        c,
        "C1",
        "Accueillir le client",
        d,
        "Acquis",
        Some(4),
    )
    .await
    .unwrap();
    assert!(
        ent.livret_saisir_formateur(etab, coo, "direction", c, "C1", "x", d, "ok", Some(9))
            .await
            .is_err(),
        "niveau hors bornes"
    );
    ent.lien_livret_saisir(
        &jeton,
        "C1",
        "Accueillir le client",
        d,
        "Très à l'aise",
        Some(4),
    )
    .await
    .unwrap();
    ent.livret_saisir_apprenti(
        etab,
        user_apprenti,
        c,
        "C1",
        "Accueillir le client",
        d,
        "Je progresse",
        None,
    )
    .await
    .unwrap();
    assert!(
        ent.livret_saisir_apprenti(
            etab,
            user_apprenti,
            c2,
            "C1",
            "x",
            d,
            "pas mon livret",
            None
        )
        .await
        .is_err(),
        "livret d'un autre apprenti"
    );
    let courant = ent
        .livret_du_contrat(etab, coo, "direction", c, false)
        .await
        .unwrap();
    assert_eq!(courant.len(), 3, "une ligne courante par rôle");
    let f = courant.iter().find(|l| l.role == "formateur").unwrap();
    assert_eq!(f.appreciation, "Acquis");
    assert_eq!(
        ent.livret_du_contrat(etab, coo, "direction", c, true)
            .await
            .unwrap()
            .len(),
        4,
        "historique complet"
    );
    assert_eq!(ent.lien_livret(&jeton).await.unwrap().len(), 3);
    assert!(
        ent.lien_livret(&jeton2).await.unwrap().is_empty(),
        "l'autre employeur ne voit pas ce livret"
    );
    assert_eq!(
        ent.livret_de_l_apprenti(etab, user_apprenti, c)
            .await
            .unwrap()
            .len(),
        3
    );
    assert!(ent
        .livret_de_l_apprenti(etab, user_apprenti, c2)
        .await
        .is_err());
    let mes = ent
        .mes_contrats_apprenti(etab, user_apprenti)
        .await
        .unwrap();
    assert!(
        mes.iter().any(|m| m.id == c) && mes.iter().all(|m| m.id != c2),
        "l'apprenti ne voit que son contrat"
    );
    assert!(
        ent.mes_contrats_apprenti(etab, Uuid::new_v4())
            .await
            .unwrap()
            .is_empty(),
        "un compte sans contrat : liste vide"
    );
    assert!(sqlx::query(
        "UPDATE ent_apprentissage_livret_ligne SET appreciation = 'x' WHERE contrat_id = $1"
    )
    .bind(c)
    .execute(ent.pool_verif())
    .await
    .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_apprentissage_livret_ligne WHERE contrat_id = $1")
            .bind(c)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    // ── Entretien tripartite : brouillon jusqu'aux trois signatures, figé dès la première ──
    let e = ent
        .entretien_creer(etab, coo, "direction", c, d, "Point à mi-parcours")
        .await
        .unwrap();
    ent.entretien_corriger(
        etab,
        coo,
        "direction",
        e,
        "Point à mi-parcours, objectifs fixés",
    )
    .await
    .unwrap();
    ent.entretien_signer_formateur(etab, coo, "direction", e)
        .await
        .unwrap();
    assert!(
        ent.entretien_signer_formateur(etab, coo, "direction", e)
            .await
            .is_err(),
        "pas deux fois"
    );
    assert!(
        ent.entretien_corriger(etab, coo, "direction", e, "réécrit")
            .await
            .is_err(),
        "figé dès la première signature"
    );
    assert!(
        sqlx::query("UPDATE ent_apprentissage_entretien SET compte_rendu = 'x' WHERE id = $1")
            .bind(e)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(
        ent.entretien_signer_apprenti(etab, cast.parent_lea.user_id, e)
            .await
            .is_err(),
        "ce n'est pas l'apprenti"
    );
    let liste = ent
        .entretiens_du_contrat(etab, coo, "direction", c)
        .await
        .unwrap();
    assert_eq!(liste[0].etat(), "brouillon");
    assert!(
        ent.lien_entretien_signer(&jeton2, e).await.is_err(),
        "autre employeur"
    );
    ent.lien_entretien_signer(&jeton, e).await.unwrap();
    assert_eq!(
        ent.lien_entretiens(&jeton).await.unwrap()[0].etat(),
        "brouillon",
        "deux signatures sur trois"
    );
    ent.entretien_signer_apprenti(etab, user_apprenti, e)
        .await
        .unwrap();
    assert_eq!(
        ent.entretiens_du_contrat(etab, coo, "direction", c)
            .await
            .unwrap()[0]
            .etat(),
        "signe"
    );
    assert!(
        sqlx::query("DELETE FROM ent_apprentissage_entretien WHERE id = $1")
            .bind(e)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );

    // ── Alerte : visible du coordinateur, jamais de l'employeur ──
    assert!(ent
        .alerte_signaler(etab, coo, "direction", c, "inconnue", "x")
        .await
        .is_err());
    let a = ent
        .alerte_signaler(
            etab,
            coo,
            "direction",
            c,
            "risque_rupture",
            "Absences répétées en entreprise",
        )
        .await
        .unwrap();
    assert_eq!(
        ent.alertes_ouvertes(etab, coo, "direction")
            .await
            .unwrap()
            .len(),
        1
    );
    ent.alerte_traiter(etab, coo, "direction", a, "Rendez-vous tripartite fixé")
        .await
        .unwrap();
    assert!(ent
        .alerte_traiter(etab, coo, "direction", a, "encore")
        .await
        .is_err());
    assert!(ent
        .alertes_ouvertes(etab, coo, "direction")
        .await
        .unwrap()
        .is_empty());

    // ── Révocation : le lien ne donne plus rien (R-PBA16) ──
    ent.lien_revoquer(etab, coo, "direction", lien)
        .await
        .unwrap();
    assert!(ent.lien_livret(&jeton).await.is_err());
    assert!(ent.lien_visites(&jeton).await.is_err());
    assert!(ent
        .lien_livret_saisir(&jeton, "C1", "x", d, "ok", None)
        .await
        .is_err());
    assert!(ent.lien_livret("n'importe quoi").await.is_err());
    // Journal : chaque consultation est tracée.
    let (n, _) = ent
        .lien_acces_resume(etab, coo, "direction", lien)
        .await
        .unwrap();
    assert!(n >= 5, "consultations journalisées : {n}");
}

#[tokio::test]
async fn pba10_derogation_aptitude_referents() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["apprentissage.derogations"]).await;
    let preuve = Uuid::new_v4();
    let jour = aujourdhui();
    let mineur = apprenant(&ent, etab, jour - Duration::days(365 * 16)).await;
    let majeur = apprenant(&ent, etab, jour - Duration::days(365 * 20)).await;

    assert!(matches!(
        ent.derogation_declarer(
            etab,
            cast.parent_lea.user_id,
            "parent",
            "Atelier",
            &["machines".into()],
            jour,
            preuve,
            None
        )
        .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(
        ent.derogation_declarer(etab, dir, "direction", "Atelier", &[], jour, preuve, None)
            .await
            .is_err(),
        "au moins un type de travaux"
    );
    assert!(
        ent.derogation_declarer(
            etab,
            dir,
            "direction",
            "Atelier",
            &["machines".into()],
            jour,
            preuve,
            Some(jour + Duration::days(365 * 4))
        )
        .await
        .is_err(),
        "au plus 3 ans"
    );
    let der = ent
        .derogation_declarer(
            etab,
            dir,
            "direction",
            "Atelier mécanique",
            &["machines".into(), "hauteur".into()],
            jour - Duration::days(1075),
            preuve,
            None,
        )
        .await
        .unwrap();

    // Alerte d'échéance : la dérogation déclarée il y a ~3 ans arrive à échéance dans la fenêtre de 30 jours.
    let a = ent
        .derogations_a_echeance_le(etab, dir, "direction", jour, 30)
        .await
        .unwrap();
    let la = a.iter().find(|x| x.id == der).expect("alerte J-30");
    assert!(la.jours_restants >= 0 && la.jours_restants <= 30);
    assert!(
        ent.derogations_a_echeance_le(etab, dir, "direction", jour - Duration::days(200), 30)
            .await
            .unwrap()
            .iter()
            .all(|x| x.id != der),
        "trop tôt"
    );

    // ── Blocage du mineur (R-PBA25) : chaque manque est signalé, puis levé un à un ──
    let c = ent
        .atelier_conformite(etab, mineur, der, jour)
        .await
        .unwrap();
    assert!(
        c.mineur && !c.conforme() && c.manques.len() == 1,
        "avis absent : {:?}",
        c.manques
    );
    assert!(ent
        .atelier_inscription_exiger(etab, mineur, der, jour)
        .await
        .is_err());
    let apt = ent
        .aptitude_enregistrer(
            etab,
            dir,
            "direction",
            mineur,
            der,
            jour - Duration::days(10),
            jour + Duration::days(300),
        )
        .await
        .unwrap();
    assert!(
        ent.aptitude_enregistrer(etab, dir, "direction", mineur, der, jour, jour,)
            .await
            .is_err(),
        "validité après la date"
    );
    let c = ent
        .atelier_conformite(etab, mineur, der, jour)
        .await
        .unwrap();
    assert_eq!(
        c.manques.len(),
        2,
        "formation et encadrant manquent : {:?}",
        c.manques
    );
    ent.formation_securite_enregistrer(etab, dir, "direction", apt, jour - Duration::days(5))
        .await
        .unwrap();
    let encadrant = personne(&ent, etab, "Encadrant").await;
    ent.encadrant_designer(etab, dir, "direction", apt, encadrant)
        .await
        .unwrap();
    ent.atelier_inscription_exiger(etab, mineur, der, jour)
        .await
        .unwrap();
    // Avis échu à la date de la séance : bloqué de nouveau.
    assert!(!ent
        .atelier_conformite(etab, mineur, der, jour + Duration::days(400))
        .await
        .unwrap()
        .conforme());
    // Dérogation retirée : bloqué.
    ent.derogation_retirer(etab, dir, "direction", der, jour)
        .await
        .unwrap();
    assert!(
        ent.derogation_retirer(etab, dir, "direction", der, jour)
            .await
            .is_err(),
        "déjà retirée"
    );
    assert!(ent
        .atelier_inscription_exiger(etab, mineur, der, jour)
        .await
        .is_err());
    // Un majeur n'est pas concerné.
    assert!(ent
        .atelier_conformite(etab, majeur, der, jour)
        .await
        .unwrap()
        .conforme());
    // L'avis ne se réécrit ni ne se supprime ; la dérogation non plus.
    assert!(sqlx::query(
        "UPDATE ent_jeune_aptitude SET valide_jusqu_au = valide_jusqu_au + 100 WHERE id = $1"
    )
    .bind(apt)
    .execute(ent.pool_verif())
    .await
    .is_err());
    assert!(sqlx::query("DELETE FROM ent_jeune_aptitude WHERE id = $1")
        .bind(apt)
        .execute(ent.pool_verif())
        .await
        .is_err());
    assert!(
        sqlx::query("DELETE FROM ent_derogation_travaux WHERE id = $1")
            .bind(der)
            .execute(ent.pool_verif())
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "UPDATE ent_derogation_travaux SET echeance = echeance + 10 WHERE id = $1"
    )
    .bind(der)
    .execute(ent.pool_verif())
    .await
    .is_err());
    // Aucune colonne médicale sur l'avis (R-PBA26).
    let cols: Vec<(String,)> = sqlx::query_as("SELECT column_name FROM information_schema.columns WHERE table_name = 'ent_jeune_aptitude'").fetch_all(ent.pool_verif()).await.unwrap();
    assert!(cols.iter().all(|(c,)| ![
        "diagnostic",
        "pathologie",
        "restriction",
        "contenu",
        "motif_medical",
        "observation"
    ]
    .iter()
    .any(|m| c.contains(m))));

    // ── Référents : un seul par nature à une date, le précédent est clos ──
    let (p1, p2) = (
        personne(&ent, etab, "Ref1").await,
        personne(&ent, etab, "Ref2").await,
    );
    assert!(ent
        .referent_designer(etab, dir, "direction", "inconnu", p1, jour)
        .await
        .is_err());
    ent.referent_designer(
        etab,
        dir,
        "direction",
        "handicap",
        p1,
        jour - Duration::days(100),
    )
    .await
    .unwrap();
    ent.referent_designer(etab, dir, "direction", "handicap", p2, jour)
        .await
        .unwrap();
    ent.referent_designer(etab, dir, "direction", "mobilite", p1, jour)
        .await
        .unwrap();
    let refs = ent.referents(etab, dir, "direction").await.unwrap();
    let h: Vec<_> = refs.iter().filter(|r| r.nature == "handicap").collect();
    assert_eq!(h.len(), 2);
    assert_eq!(h[0].au, Some(jour - Duration::days(1)));
    assert!(h[1].au.is_none());
}

#[tokio::test]
async fn pba10_atelier_declare_bloque_l_inscription_d_un_mineur() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["apprentissage.derogations"]).await;
    let jour = ent.aujourdhui_etablissement(etab).await.unwrap();
    let der = ent
        .derogation_declarer(
            etab,
            dir,
            "direction",
            "Atelier usinage",
            &["machines".into()],
            jour - Duration::days(30),
            Uuid::new_v4(),
            None,
        )
        .await
        .unwrap();
    let act = ent
        .creer_activite_for_actor(
            etab,
            dir,
            "direction",
            &ent_types::periscolaire::CreerActiviteBody {
                code: format!("atelier_{}", &Uuid::new_v4().simple().to_string()[..8]),
                libelle: "Atelier usinage".into(),
                nature: "atelier".into(),
                site_id: None,
                responsable_agent_id: None,
                places: None,
                jours: vec![1, 2, 3, 4, 5],
                heure_debut: chrono::NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
                heure_fin: chrono::NaiveTime::from_hms_opt(18, 0, 0).unwrap(),
                du: jour - Duration::days(30),
                au: jour + Duration::days(30),
                tarif_centimes: None,
            },
        )
        .await
        .unwrap();
    ent.changer_etat_activite_for_actor(etab, dir, "direction", act.id, "ouverte")
        .await
        .unwrap();

    assert!(
        ent.atelier_reglemente_declarer(etab, dir, "direction", der, None, None)
            .await
            .is_err(),
        "une cible et une seule"
    );
    let atelier = ent
        .atelier_reglemente_declarer(etab, dir, "direction", der, None, Some(act.id))
        .await
        .unwrap();
    assert!(
        ent.atelier_reglemente_declarer(etab, dir, "direction", der, None, Some(act.id))
            .await
            .is_err(),
        "déjà déclaré"
    );

    let mineur = apprenant(&ent, etab, jour - Duration::days(365 * 16)).await;
    let inscription = ent_types::periscolaire::InscrireBody {
        eleve_id: mineur,
        autorisee_le: Some(jour),
        autorisation_source: Some("famille".into()),
    };
    let refus = ent
        .inscrire_for_actor(etab, dir, "direction", act.id, &inscription)
        .await
        .unwrap_err();
    assert!(
        refus.to_string().contains("avis d'aptitude"),
        "message clair : {refus}"
    );

    let apt = ent
        .aptitude_enregistrer(
            etab,
            dir,
            "direction",
            mineur,
            der,
            jour - Duration::days(10),
            jour + Duration::days(300),
        )
        .await
        .unwrap();
    ent.formation_securite_enregistrer(etab, dir, "direction", apt, jour - Duration::days(5))
        .await
        .unwrap();
    let encadrant = personne(&ent, etab, "Encadrant").await;
    ent.encadrant_designer(etab, dir, "direction", apt, encadrant)
        .await
        .unwrap();
    ent.inscrire_for_actor(etab, dir, "direction", act.id, &inscription)
        .await
        .unwrap();

    let l = ent
        .atelier_inscrits_conformite(etab, dir, "direction", atelier)
        .await
        .unwrap();
    assert!(
        l.len() == 1 && l[0].mineur && l[0].manques.is_empty(),
        "{l:?}"
    );
    // Déclaration retirée : plus de contrôle.
    ent.atelier_reglemente_retirer(etab, dir, "direction", atelier)
        .await
        .unwrap();
    let autre = apprenant(&ent, etab, jour - Duration::days(365 * 16)).await;
    let inscription = ent_types::periscolaire::InscrireBody {
        eleve_id: autre,
        autorisee_le: Some(jour),
        autorisation_source: Some("famille".into()),
    };
    ent.inscrire_for_actor(etab, dir, "direction", act.id, &inscription)
        .await
        .unwrap();
}
