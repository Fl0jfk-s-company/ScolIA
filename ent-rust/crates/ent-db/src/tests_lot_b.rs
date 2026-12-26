//! Lot B des fonctions oubliées (`docs/socles/OUBLIS_FLORIAN_CONCEPTION.md` §3, §4) : échéances du bâtiment
//! (migration 7041) et calendrier de l'année (7042). Dates fixes, très passées ou très lointaines : aucune attente
//! ne dépend du jour où le test tourne. Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use super::*;
use chrono::{NaiveDate, Utc};
use ent_types::annee_jalons::*;
use ent_types::batiment::*;
use uuid::Uuid;

const MDP: &str = "MotDePasse-LotB-Aa9!";

async fn connecter() -> Option<PgEnt> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    Some(ent)
}

fn d(a: i32, m: u32, j: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(a, m, j).unwrap()
}

/// Compte du personnel, avec une fiche agent présente depuis 2020.
async fn compte(ent: &PgEnt, etab: Uuid, role: &str) -> Uuid {
    let email = format!("lotb-{role}-{}@ent.local", Uuid::new_v4().simple());
    let id = ent
        .register_user(&email, MDP, Some(&format!("Nom {role}")), etab, role)
        .await
        .expect("compte")
        .id;
    let agent: Option<Uuid> = sqlx::query_scalar(
        "SELECT a.id FROM ent_agent a JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
          WHERE a.etablissement_id = $1 AND p.user_id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(ent.pool())
    .await
    .unwrap();
    if let Some(agent) = agent {
        sqlx::query(
            "DELETE FROM ent_agent_engagement WHERE etablissement_id = $1 AND agent_id = $2",
        )
        .bind(etab)
        .bind(agent)
        .execute(ent.pool())
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO ent_agent_engagement (id, etablissement_id, agent_id, du, nature, employeur_type)
             VALUES ($1, $2, $3, '2020-09-01', 'aed', 'etat')",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(agent)
        .execute(ent.pool())
        .await
        .unwrap();
    }
    id
}

fn acteur(etab: Uuid, user: Uuid, role: &str) -> Acteur<'_> {
    Acteur {
        etablissement_id: etab,
        user_id: user,
        role,
    }
}

async fn taches_ouvertes(ent: &PgEnt, etab: Uuid, nature: &str) -> i64 {
    ent.rapprocher_afaire(etab, Utc::now())
        .await
        .expect("rapprochement");
    sqlx::query_scalar(
        "SELECT count(*) FROM ent_afaire WHERE etablissement_id = $1 AND nature_code = $2
           AND etat IN ('ouverte', 'prise', 'en_attente')",
    )
    .bind(etab)
    .bind(nature)
    .fetch_one(ent.pool())
    .await
    .unwrap()
}

/// Clés des destinataires actifs des tâches ouvertes d'une nature.
async fn destinataires(ent: &PgEnt, etab: Uuid, nature: &str) -> Vec<String> {
    sqlx::query_scalar(
        "SELECT x.destinataire_cle FROM ent_afaire_destinataire x
           JOIN ent_afaire a ON a.etablissement_id = x.etablissement_id AND a.id = x.afaire_id
          WHERE a.etablissement_id = $1 AND a.nature_code = $2 AND x.retire_le IS NULL
            AND a.etat IN ('ouverte', 'prise', 'en_attente') ORDER BY 1",
    )
    .bind(etab)
    .bind(nature)
    .fetch_all(ent.pool())
    .await
    .unwrap()
}

fn controle(libelle: &str, prochaine: Option<NaiveDate>) -> ControleBody {
    ControleBody {
        batiment_id: None,
        famille: "incendie".into(),
        libelle: libelle.into(),
        periodicite_mois: Some(600),
        prochaine_le: prochaine,
        rappel_jours: 60,
        responsable_user_id: None,
        prestataire: None,
        reference_texte: None,
        cg_contrat_id: None,
        actif: true,
        version: None,
    }
}

fn passage(fait_le: NaiveDate) -> PassageBody {
    PassageBody {
        fait_le,
        resultat: "reserves".into(),
        intervenant: Some("Bureau de contrôle".into()),
        observations: None,
        prochaine_le: None,
        alerte_id: None,
        corrige_passage_id: None,
        reserves: vec![],
    }
}

#[tokio::test]
async fn batiment_modeles_passage_tache_reserves_pieces_et_cloisonnement() {
    let Some(ent) = connecter().await else { return };
    let etab = Uuid::new_v4();
    let dir = compte(&ent, etab, "direction").await;
    let prof = compte(&ent, etab, "prof").await;
    let a = acteur(etab, dir, "direction");
    // Refus : un professeur ne lit ni n'écrit.
    let p = acteur(etab, prof, "prof");
    assert!(matches!(
        ent.batiment_tableau_for_actor(&p, None, None)
            .await
            .unwrap_err(),
        EntDbError::Forbidden
    ));
    assert!(matches!(
        ent.batiment_creer_for_actor(&p, &controle("x", None))
            .await
            .unwrap_err(),
        EntDbError::Forbidden
    ));
    // Modèles appliqués deux fois : aucun doublon, tous « à dater ».
    let codes = vec!["extincteurs".to_string(), "commission_securite".to_string()];
    ent.batiment_appliquer_modeles_for_actor(&a, &codes)
        .await
        .unwrap();
    let m = ent
        .batiment_appliquer_modeles_for_actor(&a, &codes)
        .await
        .unwrap();
    assert_eq!(m.iter().filter(|m| m.deja).count(), 2);
    let t = ent
        .batiment_tableau_for_actor(&a, None, None)
        .await
        .unwrap();
    assert_eq!(t.controles.len(), 2);
    assert!(t.controles.iter().all(|c| c.etat == "a_dater"));
    assert_eq!(taches_ouvertes(&ent, etab, "bat.controle_a_faire").await, 0);

    // Contrôle en retard, avec un responsable : la tâche est à lui.
    let mut corps = controle("Alarme", Some(d(2000, 1, 1)));
    corps.responsable_user_id = Some(prof);
    let c = ent.batiment_creer_for_actor(&a, &corps).await.unwrap();
    assert_eq!(c.etat, "en_retard");
    assert_eq!(taches_ouvertes(&ent, etab, "bat.controle_a_faire").await, 1);
    assert!(destinataires(&ent, etab, "bat.controle_a_faire").await[0].contains(&prof.to_string()));
    // Le responsable part : la file reprend.
    sqlx::query("UPDATE ent_agent_engagement SET au = '2021-01-31' WHERE etablissement_id = $1 AND agent_id IN
                  (SELECT a.id FROM ent_agent a JOIN ent_personne p ON p.id = a.personne_id WHERE p.user_id = $2)")
        .bind(etab)
        .bind(prof)
        .execute(ent.pool())
        .await
        .unwrap();
    assert_eq!(taches_ouvertes(&ent, etab, "bat.controle_a_faire").await, 1);
    assert!(destinataires(&ent, etab, "bat.controle_a_faire")
        .await
        .iter()
        .any(|c| c.contains("bat.echeances")));

    // Version périmée refusée.
    let mut modif = corps.clone();
    modif.responsable_user_id = None;
    modif.version = Some(c.version + 7);
    assert!(ent
        .batiment_modifier_for_actor(&a, c.id, &modif)
        .await
        .is_err());

    // « C'est fait » : prochaine date lointaine, la tâche se ferme ; une réserve à échéance passée en ouvre une.
    let mut fait = passage(d(2020, 1, 15));
    fait.reserves = vec![ReserveSaisie {
        libelle: "Remplacer le détecteur".into(),
        a_lever_le: Some(d(2000, 1, 1)),
    }];
    let det = ent
        .batiment_passage_for_actor(&a, c.id, &fait)
        .await
        .unwrap();
    assert_eq!(det.controle.prochaine_le, Some(d(2070, 1, 15)));
    assert_eq!(det.controle.etat, "a_jour");
    assert_eq!(det.controle.reserves_ouvertes, 1);
    assert_eq!(
        taches_ouvertes(&ent, etab, "bat.controle_a_faire").await,
        1,
        "la réserve"
    );
    let reserve = det.passages[0].reserves[0].id;
    let det = ent
        .batiment_intervention_for_actor(&a, reserve)
        .await
        .unwrap();
    assert!(det.passages[0].reserves[0].intervention_id.is_some());
    assert!(ent
        .batiment_intervention_for_actor(&a, reserve)
        .await
        .is_err());
    let det = ent.batiment_lever_for_actor(&a, reserve).await.unwrap();
    assert_eq!(det.controle.reserves_ouvertes, 0);
    assert_eq!(taches_ouvertes(&ent, etab, "bat.controle_a_faire").await, 0);

    // Ajout seul : un passage ne se modifie pas en base.
    let err =
        sqlx::query("UPDATE ent_bat_passage SET resultat = 'conforme' WHERE etablissement_id = $1")
            .bind(etab)
            .execute(ent.pool())
            .await;
    assert!(err.is_err());
    // Un passage futur est refusé.
    assert!(ent
        .batiment_passage_for_actor(&a, c.id, &passage(d(2090, 1, 1)))
        .await
        .is_err());

    // Pièce : PDF accepté, lisible, invisible d'un autre établissement, retirée sans être effacée.
    let pdf = ent_pdf::rendre_lignes(ent_pdf::Meta::default(), "essai", &["Rapport".into()]);
    let det = ent
        .batiment_piece_ajouter_for_actor(
            &a,
            c.id,
            None,
            "rapport.pdf",
            Some("application/pdf"),
            &pdf,
        )
        .await
        .unwrap();
    let piece = det.pieces[0].id;
    assert_eq!(
        ent.batiment_piece_lire_for_actor(&a, piece)
            .await
            .unwrap()
            .2,
        pdf
    );
    let ailleurs = Uuid::new_v4();
    let dir_b = compte(&ent, ailleurs, "direction").await;
    let b = acteur(ailleurs, dir_b, "direction");
    for e in [
        ent.batiment_piece_lire_for_actor(&b, piece)
            .await
            .map(|_| ()),
        ent.batiment_controle_for_actor(&b, c.id).await.map(|_| ()),
        ent.batiment_lever_for_actor(&b, reserve).await.map(|_| ()),
    ] {
        assert!(matches!(
            e.unwrap_err(),
            EntDbError::Domain(domain_eleve::DomainError::NotFound)
        ));
    }
    assert!(ent
        .batiment_piece_retirer_for_actor(&a, piece)
        .await
        .unwrap()
        .pieces
        .is_empty());
    assert!(ent.batiment_piece_lire_for_actor(&a, piece).await.is_err());

    let registre = ent
        .batiment_registre_pdf_for_actor(&a, Some(d(2020, 1, 1)), Some(d(2020, 12, 31)))
        .await
        .unwrap();
    assert!(registre.starts_with(b"%PDF"));
}

#[tokio::test]
async fn batiment_corriger_un_passage_reprend_la_date_et_les_reserves_ouvertes() {
    let Some(ent) = connecter().await else { return };
    let etab = Uuid::new_v4();
    let dir = compte(&ent, etab, "direction").await;
    let a = acteur(etab, dir, "direction");
    let mut corps = controle("Ascenseur", None);
    corps.periodicite_mois = Some(12);
    let c = ent.batiment_creer_for_actor(&a, &corps).await.unwrap();
    ent.batiment_passage_for_actor(&a, c.id, &passage(d(2020, 1, 15)))
        .await
        .unwrap();
    // Année mal tapée : 2023 au lieu de 2021.
    let mut faux = passage(d(2023, 1, 15));
    faux.reserves = vec![ReserveSaisie {
        libelle: "Porte palière".into(),
        a_lever_le: None,
    }];
    let det = ent
        .batiment_passage_for_actor(&a, c.id, &faux)
        .await
        .unwrap();
    assert_eq!(det.controle.prochaine_le, Some(d(2024, 1, 15)));
    let errone = det.passages[0].id;
    let mut bon = passage(d(2021, 1, 15));
    bon.corrige_passage_id = Some(errone);
    let det = ent
        .batiment_passage_for_actor(&a, c.id, &bon)
        .await
        .unwrap();
    assert_eq!(det.controle.prochaine_le, Some(d(2022, 1, 15)));
    assert_eq!(
        det.controle.reserves_ouvertes, 1,
        "ni perdue, ni comptée deux fois"
    );
    let vu = |id: Uuid| det.passages.iter().find(|p| p.id == id).unwrap();
    assert!(vu(errone).corrige && vu(errone).reserves.is_empty());
    let nouveau = det
        .passages
        .iter()
        .find(|p| p.corrige_passage_id == Some(errone))
        .unwrap();
    assert!(!nouveau.corrige);
    assert_eq!(nouveau.reserves[0].libelle, "Porte palière");
    // Un passage ne se corrige qu'une fois ; ensuite, on corrige la correction.
    assert!(ent
        .batiment_passage_for_actor(&a, c.id, &bon)
        .await
        .is_err());
    // Une correction plus ancienne que le dernier passage valable rend la main à celui-ci.
    let mut encore = passage(d(2019, 1, 15));
    encore.corrige_passage_id = Some(nouveau.id);
    let det = ent
        .batiment_passage_for_actor(&a, c.id, &encore)
        .await
        .unwrap();
    assert_eq!(det.controle.prochaine_le, Some(d(2021, 1, 15)));
}

#[tokio::test]
async fn batiment_exercice_reporte_une_seule_fois_et_batiment_ferme_signale() {
    let Some(ent) = connecter().await else { return };
    let etab = Uuid::new_v4();
    let dir = compte(&ent, etab, "direction").await;
    let a = acteur(etab, dir, "direction");
    ent.batiment_appliquer_modeles_for_actor(
        &a,
        &["exercice_evacuation".to_string(), "extincteurs".to_string()],
    )
    .await
    .unwrap();
    let alerte = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_accueil_alerte (id, etablissement_id, kind, exercice, declenchee_par, declenchee_le, levee_par, levee_le)
         VALUES ($1,$2,'incendie',true,$3,'2024-03-04 10:00+01',$3,'2024-03-04 10:20+01')",
    )
    .bind(alerte)
    .bind(etab)
    .bind(dir)
    .execute(ent.pool())
    .await
    .unwrap();
    let t = ent
        .batiment_tableau_for_actor(&a, None, None)
        .await
        .unwrap();
    let exercice = t
        .controles
        .iter()
        .find(|c| c.famille == "exercice")
        .unwrap()
        .id;
    let autre = t
        .controles
        .iter()
        .find(|c| c.famille == "incendie")
        .unwrap()
        .id;
    let mut fait = passage(d(2024, 3, 4));
    fait.alerte_id = Some(alerte);
    assert!(ent
        .batiment_passage_for_actor(&a, autre, &fait)
        .await
        .is_err());
    ent.batiment_passage_for_actor(&a, exercice, &fait)
        .await
        .unwrap();
    assert!(ent
        .batiment_passage_for_actor(&a, exercice, &fait)
        .await
        .is_err());

    let (site, batiment) = (Uuid::new_v4(), Uuid::new_v4());
    sqlx::query(
        "INSERT INTO ent_site (id, etablissement_id, code, libelle) VALUES ($1,$2,'S1','Site')",
    )
    .bind(site)
    .bind(etab)
    .execute(ent.pool())
    .await
    .unwrap();
    sqlx::query("INSERT INTO ent_batiment (id, etablissement_id, site_id, code, libelle, ferme_le) VALUES ($1,$2,$3,'B1','Aile nord','2020-01-01')")
        .bind(batiment)
        .bind(etab)
        .bind(site)
        .execute(ent.pool())
        .await
        .unwrap();
    let mut corps = controle("Toiture", None);
    corps.batiment_id = Some(batiment);
    let c = ent.batiment_creer_for_actor(&a, &corps).await.unwrap();
    assert!(c.batiment_ferme);
}

async fn annee(ent: &PgEnt, etab: Uuid, libelle: &str, debut: NaiveDate, fin: NaiveDate) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin) VALUES ($1,$2,$3,$4,$5)",
    )
    .bind(id)
    .bind(etab)
    .bind(libelle)
    .bind(debut)
    .bind(fin)
    .execute(ent.pool())
    .await
    .unwrap();
    id
}

fn jalon_de<'a>(c: &'a CalendrierAnneeDto, code: &str) -> &'a JalonDto {
    c.jalons
        .iter()
        .find(|j| j.modele_code.as_deref() == Some(code))
        .unwrap_or_else(|| panic!("jalon {code}"))
}

fn saisie(j: &JalonDto) -> JalonBody {
    JalonBody {
        annee_id: None,
        libelle: j.libelle.clone(),
        consigne: j.consigne.clone(),
        lien: j.lien.clone(),
        date_echeance: j.date_echeance,
        avance_jours: j.avance_jours,
        fonction: j.fonction.clone(),
        responsable_user_id: j.responsable_user_id,
        actif: j.actif,
        etapes: vec![],
        version: Some(j.version),
        reprendre_calculee: false,
    }
}

#[tokio::test]
async fn calendrier_dates_calculees_saisies_fenetre_automatisme_et_reconduction() {
    let Some(ent) = connecter().await else { return };
    let etab = Uuid::new_v4();
    let dir = compte(&ent, etab, "direction").await;
    let prof = compte(&ent, etab, "prof").await;
    let a = acteur(etab, dir, "direction");
    let an1 = annee(&ent, etab, "2090-2091", d(2090, 9, 1), d(2091, 7, 5)).await;
    let an2 = annee(&ent, etab, "2091-2092", d(2091, 9, 1), d(2092, 7, 5)).await;
    let codes = vec!["rentree_preparer".to_string(), "affelnet".to_string()];
    let corps = AppliquerJalonsBody {
        annee_id: an1,
        codes: codes.clone(),
    };
    // Professeur : lecture permise, écriture refusée.
    let p = acteur(etab, prof, "prof");
    assert!(ent.jalons_for_actor(&p, Some(an1)).await.is_ok());
    assert!(matches!(
        ent.jalons_appliquer_for_actor(&p, &corps)
            .await
            .unwrap_err(),
        EntDbError::Forbidden
    ));
    ent.jalons_appliquer_for_actor(&a, &corps).await.unwrap();
    let c = ent.jalons_appliquer_for_actor(&a, &corps).await.unwrap();
    assert_eq!(c.jalons.len(), 2, "aucun doublon");
    assert_eq!(
        jalon_de(&c, "rentree_preparer").date_echeance,
        Some(d(2090, 7, 18))
    );
    assert_eq!(jalon_de(&c, "affelnet").date_echeance, None);
    // Une seule tâche « dates à compléter », et rien pour le jalon encore lointain.
    assert_eq!(
        taches_ouvertes(&ent, etab, "annee.dates_a_completer").await,
        1
    );
    assert_eq!(taches_ouvertes(&ent, etab, "annee.jalon").await, 0);

    // La date calculée suit sa source ; la date saisie ne bouge jamais.
    let mut m = saisie(jalon_de(&c, "affelnet"));
    m.date_echeance = Some(d(2000, 5, 2));
    ent.jalon_modifier_for_actor(&a, jalon_de(&c, "affelnet").id, &m)
        .await
        .unwrap();
    assert!(
        ent.jalon_modifier_for_actor(&a, jalon_de(&c, "affelnet").id, &m)
            .await
            .is_err(),
        "version périmée"
    );
    sqlx::query("UPDATE ent_annee_scolaire SET date_debut = '2090-09-05' WHERE id = $1")
        .bind(an1)
        .execute(ent.pool())
        .await
        .unwrap();
    assert_eq!(ent.jalons_recalculer(etab).await.unwrap(), 1);
    let c = ent.jalons_for_actor(&a, Some(an1)).await.unwrap();
    assert_eq!(
        jalon_de(&c, "rentree_preparer").date_echeance,
        Some(d(2090, 7, 22))
    );
    assert_eq!(jalon_de(&c, "affelnet").date_echeance, Some(d(2000, 5, 2)));
    assert!(jalon_de(&c, "affelnet").en_retard);
    // Dans la fenêtre : une tâche ; dates complètes : l'autre tâche se ferme.
    assert_eq!(taches_ouvertes(&ent, etab, "annee.jalon").await, 1);
    assert_eq!(
        taches_ouvertes(&ent, etab, "annee.dates_a_completer").await,
        0
    );

    // Une année terminée depuis longtemps ne relance plus personne.
    let an0 = annee(&ent, etab, "2018-2019", d(2018, 9, 1), d(2019, 7, 5)).await;
    let mut vieux = saisie(jalon_de(&c, "affelnet"));
    vieux.annee_id = Some(an0);
    vieux.date_echeance = Some(d(2019, 5, 2));
    ent.jalon_creer_for_actor(&a, &vieux).await.unwrap();
    assert_eq!(taches_ouvertes(&ent, etab, "annee.jalon").await, 1);

    // Automatisme coupé : le calendrier reste, plus aucune tâche.
    let regler = |actif: bool| {
        sqlx::query(
            "INSERT INTO ent_auto_reglage (id, etablissement_id, automatisme_code, actif, modifie_par) VALUES ($1,$2,'annee.jalons',$3,$4)
             ON CONFLICT (etablissement_id, automatisme_code) DO UPDATE SET actif = $3",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(actif)
        .bind(dir)
    };
    regler(false).execute(ent.pool()).await.unwrap();
    assert_eq!(taches_ouvertes(&ent, etab, "annee.jalon").await, 0);
    assert_eq!(
        ent.jalons_for_actor(&a, Some(an1))
            .await
            .unwrap()
            .jalons
            .len(),
        2
    );
    regler(true).execute(ent.pool()).await.unwrap();
    assert_eq!(taches_ouvertes(&ent, etab, "annee.jalon").await, 1);

    // Cocher « Fait » : ni un professeur sans rôle ni un autre établissement ; le responsable oui.
    let id = jalon_de(&c, "affelnet").id;
    assert!(matches!(
        ent.jalon_fait_for_actor(&p, id, None, true)
            .await
            .unwrap_err(),
        EntDbError::Forbidden
    ));
    let ailleurs = Uuid::new_v4();
    let dir_b = compte(&ent, ailleurs, "direction").await;
    assert!(ent
        .jalon_fait_for_actor(&acteur(ailleurs, dir_b, "direction"), id, None, true)
        .await
        .is_err());
    let c = ent.jalons_for_actor(&a, Some(an1)).await.unwrap();
    let mut m = saisie(jalon_de(&c, "affelnet"));
    m.responsable_user_id = Some(prof);
    ent.jalon_modifier_for_actor(&a, id, &m).await.unwrap();
    ent.jalon_fait_for_actor(&p, id, None, true).await.unwrap();
    assert_eq!(taches_ouvertes(&ent, etab, "annee.jalon").await, 0);

    // Reconduction : réglages gardés, date saisie remise « à dater » avec l'ancienne, calculée recalculée.
    let corps = ReconduireBody { de: an1, vers: an2 };
    ent.jalons_reconduire_for_actor(&a, &corps).await.unwrap();
    let c = ent.jalons_reconduire_for_actor(&a, &corps).await.unwrap();
    assert_eq!(c.jalons.len(), 2);
    let affelnet = jalon_de(&c, "affelnet");
    assert_eq!(
        (
            affelnet.date_echeance,
            affelnet.ancienne_date,
            affelnet.responsable_user_id,
            affelnet.fait_le
        ),
        (None, Some(d(2000, 5, 2)), Some(prof), None)
    );
    assert_eq!(
        jalon_de(&c, "rentree_preparer").date_echeance,
        Some(d(2091, 7, 18))
    );
}

#[tokio::test]
async fn calendrier_modeles_selon_le_profil_et_les_periodes() {
    let Some(ent) = connecter().await else { return };
    let etab = Uuid::new_v4();
    let dir = compte(&ent, etab, "direction").await;
    let a = acteur(etab, dir, "direction");
    let an = annee(&ent, etab, "2092-2093", d(2092, 9, 1), d(2093, 7, 5)).await;
    let codes = |m: Vec<ModeleJalonDto>| m.into_iter().map(|m| m.code).collect::<Vec<_>>();
    // Sans profil : rien de réservé au privé.
    let l = codes(ent.jalons_modeles_for_actor(&a, an).await.unwrap());
    assert!(!l.iter().any(|c| c == "tarifs_annee_suivante"));
    sqlx::query(
        "INSERT INTO ent_etablissement_profil (etablissement_id, nom_officiel, secteur, degres)
         VALUES ($1, 'École privée', 'prive_sous_contrat', ARRAY['premier'])",
    )
    .bind(etab)
    .execute(ent.pool())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_periode (id, etablissement_id, annee_id, code, libelle, kind, date_debut, date_fin)
         VALUES ($1,$2,$3,'T1','Trimestre 1','trimestre','2092-09-01','2092-12-18')",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(an)
    .execute(ent.pool())
    .await
    .unwrap();
    let l = codes(ent.jalons_modeles_for_actor(&a, an).await.unwrap());
    assert!(l.iter().any(|c| c == "tarifs_annee_suivante"));
    assert!(
        !l.iter()
            .any(|c| c == "affelnet" || c.starts_with("conseils_planifier")),
        "école : pas de second degré"
    );
    sqlx::query(
        "UPDATE ent_etablissement_profil SET degres = ARRAY['second'] WHERE etablissement_id = $1",
    )
    .bind(etab)
    .execute(ent.pool())
    .await
    .unwrap();
    let m = ent.jalons_modeles_for_actor(&a, an).await.unwrap();
    let conseils = m
        .iter()
        .find(|m| m.code == "conseils_planifier:T1")
        .expect("un jalon par période");
    assert_eq!(conseils.date_proposee, Some(d(2092, 11, 27)));
    assert!(conseils.libelle.contains("Trimestre 1"));
}
