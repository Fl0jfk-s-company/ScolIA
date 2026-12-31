//! Socle 47, lot PI4 (tranche effectifs et structure) : ports, calcul de nuit, file à recalculer, comparaison N-1. Scénarios contre la base
//! locale de test (feature `labo`) ; sans `ENT_DATABASE_URL`, ils sont ignorés.

use super::*;
use crate::pilotage_pi3::{CelluleCalculee, ValeurDiffusee};
use crate::pilotage_pi4::periode_n1;
use crate::scolarite::InscriptionAnnuelle;
use crate::tests_paie_rh1::donner;
use chrono::{Datelike, Duration, NaiveDate};
use domain_eleve::pilotage::Diffusion;
use domain_eleve::{EtatInscription, StatutApprenant};
use uuid::Uuid;

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    let (ent, cast) = crate::tests_rls_stricte::labo_selon_mode(&url, |_e| {}).await;
    Some((ent, cast))
}

async fn niveau(ent: &PgEnt, etab: Uuid, libelle: &str) -> Uuid {
    let id = Uuid::new_v4();
    let code = format!("P{}", &id.simple().to_string()[..8]);
    sqlx::query("INSERT INTO ent_niveau (id, etablissement_id, code, libelle, ordre) VALUES ($1,$2,$3,$4,900)")
        .bind(id).bind(etab).bind(code).bind(libelle).execute(ent.pool_verif()).await.unwrap();
    id
}

/// Un élève scolarisé depuis `entree`, inscrit dans `niveau` pour `annee`.
async fn eleve(
    ent: &PgEnt,
    etab: Uuid,
    acteur: Uuid,
    annee: Uuid,
    niveau: Uuid,
    naissance: NaiveDate,
    entree: NaiveDate,
    redoublant: bool,
) -> Uuid {
    let nom = Uuid::new_v4().simple().to_string()[..6].replace(char::is_numeric, "x");
    let e = ent
        .create_eleve(domain_eleve::CreateEleve {
            etablissement_id: etab,
            nom: format!("Pil{nom}"),
            prenom: "Zoé".into(),
            ine: None,
            sexe: Some("F".into()),
            date_naissance: Some(naissance),
            numero_badge: None,
            redoublant: false,
            classe: None,
            regime: None,
            mef: None,
            site: None,
            date_entree: Some(entree),
            date_sortie: None,
            motif_sortie: None,
            actor_user_id: None,
        })
        .await
        .unwrap();
    ent.enregistrer_inscription_annuelle(
        "administratif",
        InscriptionAnnuelle {
            etablissement_id: etab,
            eleve_id: e.id,
            annee_id: annee,
            niveau_id: Some(niveau),
            mef_id: None,
            statut_apprenant: StatutApprenant::Scolaire,
            etat: EtatInscription::EnCours,
            redoublement: Some(redoublant),
            source: "saisie".into(),
            acteur: Some(acteur),
        },
    )
    .await
    .unwrap();
    e.id
}

#[tokio::test]
async fn ports_effectifs_structure_nuit_et_n1() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["pilotage.lire", "pilotage.parametrer"]).await;
    let jour = domain_eleve::horloge::jour_paris();
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, $2)")
        .bind(etab)
        .bind(jour)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let (a_debut,): (NaiveDate,) =
        sqlx::query_as("SELECT date_debut FROM ent_annee_scolaire WHERE id = $1")
            .bind(annee)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();

    // Deux niveaux : six élèves majeurs dont deux redoublants (grand), trois mineurs (petit, sous le seuil).
    let grand = niveau(&ent, etab, "Terminale test").await;
    let petit = niveau(&ent, etab, "Seconde test").await;
    let moyen_niveau = niveau(&ent, etab, "Première test").await;
    let majeur = NaiveDate::from_ymd_opt(jour.year() - 20, 3, 14).unwrap();
    let mineur = NaiveDate::from_ymd_opt(jour.year() - 12, 3, 14).unwrap();
    let mut grands = Vec::new();
    for i in 0..6 {
        grands.push(eleve(&ent, etab, dir, annee, grand, majeur, a_debut, i < 2).await);
    }
    for _ in 0..3 {
        eleve(&ent, etab, dir, annee, petit, mineur, a_debut, false).await;
    }
    for _ in 0..5 {
        eleve(&ent, etab, dir, annee, moyen_niveau, mineur, a_debut, false).await;
    }
    // Deux divisions du grand niveau, trois élèves chacune.
    let mut classes = Vec::new();
    for c in ["T1", "T2"] {
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_classe (id, etablissement_id, annee_id, code, libelle, niveau, niveau_id) VALUES ($1,$2,$3,$4,$4,'TERM',$5)")
            .bind(id).bind(etab).bind(annee).bind(format!("{c}{}", &id.simple().to_string()[..4])).bind(grand).execute(ent.pool_verif()).await.unwrap();
        classes.push(id);
    }
    for (i, e) in grands.iter().enumerate() {
        sqlx::query("UPDATE ent_eleve SET classe_id = $1 WHERE id = $2")
            .bind(classes[i % 2])
            .bind(e)
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }

    // Calcul de nuit : vingt-cinq calculs (jour, mois, année), plus les repas pris (le jeu de démonstration en a autour
    // d'aujourd'hui : deux ou trois périodes selon la date), puis rien de plus le même jour.
    let ecrits = ent.pilotage_calcul_nuit_systeme(etab, jour).await.unwrap();
    let repas: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pil_calcul c JOIN ref_pil_indicateur_version v ON v.id = c.indicateur_version_id \
          WHERE c.etablissement_id = $1 AND v.indicateur_code = 'services.repas_passages'",
    )
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert!((2..=3).contains(&repas), "{repas}");
    assert_eq!(ecrits, 25 + repas as usize);
    assert_eq!(
        ent.pilotage_calcul_nuit_systeme(etab, jour).await.unwrap(),
        0,
        "déjà calculé aujourd'hui"
    );
    let periode = |nature: &'static str| {
        let ent = &ent;
        async move {
            let (id,): (Uuid,) = sqlx::query_as("SELECT id FROM pil_periode WHERE etablissement_id = $1 AND nature = $2 AND debut <= $3 AND fin >= $3 ORDER BY debut DESC LIMIT 1")
                .bind(etab).bind(nature).bind(jour).fetch_one(ent.pool_verif()).await.unwrap();
            id
        }
    };
    let (p_jour, p_mois, p_annee) = (
        periode("jour").await,
        periode("mois").await,
        periode("annee").await,
    );
    let lib = |ent: &PgEnt, id: Uuid| {
        let pool = ent.pool_verif().clone();
        async move {
            let (l,): (String,) = sqlx::query_as("SELECT libelle FROM pil_modalite WHERE id = $1")
                .bind(id)
                .fetch_one(&pool)
                .await
                .unwrap();
            l
        }
    };

    // Établissement entier le jour même : une seule cellule, aucun niveau (règle 6).
    let v = ent
        .pilotage_valeur(etab, dir, "direction", "effectifs.au_jour", p_jour)
        .await
        .unwrap();
    assert_eq!(v.len(), 1);
    assert!(v[0].modalite_1.is_none() && v[0].numerateur.unwrap() >= 14.0);

    // Au mois : le grand niveau est publié (6), le petit est masqué sans aucun nombre.
    let v = ent
        .pilotage_valeur(etab, dir, "direction", "effectifs.au_jour", p_mois)
        .await
        .unwrap();
    let mut par_niveau = std::collections::HashMap::new();
    for x in &v {
        if let Some(m) = x.modalite_1 {
            par_niveau.insert(lib(&ent, m).await, x.clone());
        }
    }
    let g = &par_niveau["Terminale test"];
    assert_eq!(
        (g.diffusion, g.numerateur, g.effectif_base),
        (Diffusion::Publiable, Some(6.0), Some(6))
    );
    let p = &par_niveau["Seconde test"];
    assert_eq!(p.diffusion, Diffusion::MasquePrimaire);
    assert!(
        p.numerateur.is_none() && p.effectif_base.is_none() && p.taux.is_none(),
        "rien d'une cellule masquée"
    );

    // Majeurs : les six du grand niveau ; moyen : six élèves tous les jours ouvrés (l'année commence au plus tard ce mois-ci).
    let majeurs = ent
        .pilotage_valeur(etab, dir, "direction", "effectifs.majeurs", p_mois)
        .await
        .unwrap();
    let mg = majeurs
        .iter()
        .find(|x| x.modalite_1.is_some() && x.numerateur == Some(6.0))
        .expect("six majeurs au grand niveau");
    assert_eq!(mg.diffusion, Diffusion::Publiable);
    let moyen = ent
        .pilotage_valeur(etab, dir, "direction", "effectifs.moyen", p_mois)
        .await
        .unwrap();
    assert!(moyen.iter().any(|x| x.modalite_1.is_some()
        && x.numerateur == Some(6.0)
        && x.effectif_base == Some(6)));

    // Redoublants : deux au grand niveau, sous le seuil, donc masqués ; nouveaux : six (entrés le premier jour de l'année).
    let red = ent
        .pilotage_valeur(etab, dir, "direction", "effectifs.redoublants", p_annee)
        .await
        .unwrap();
    assert!(red
        .iter()
        .filter(|x| x.modalite_1.is_some())
        .all(|x| x.diffusion.masquee() && x.numerateur.is_none()));
    let nouveaux = ent
        .pilotage_valeur(etab, dir, "direction", "effectifs.nouveaux", p_annee)
        .await
        .unwrap();
    assert!(nouveaux.iter().any(|x| x.modalite_1.is_some()
        && x.numerateur == Some(6.0)
        && x.diffusion == Diffusion::Publiable));

    // Structure : deux divisions de trois élèves, taille moyenne 3,0 sur un effectif de six.
    let div = ent
        .pilotage_valeur(etab, dir, "direction", "structure.divisions", p_annee)
        .await
        .unwrap();
    assert!(div.iter().any(|x| x.numerateur == Some(3.0)
        && x.effectif_base == Some(6)
        && x.diffusion == Diffusion::Publiable));

    // Les modalités sont créées une seule fois, même après un nouveau calcul (clé source unique).
    let avant: (i64,) = sqlx::query_as(
        "SELECT count(*) FROM pil_modalite WHERE etablissement_id = $1 AND cle_source = $2",
    )
    .bind(etab)
    .bind(grand)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    ent.pilotage_recalculer(etab, dir, "direction", "effectifs.au_jour", p_mois)
        .await
        .unwrap();
    let apres: (i64,) = sqlx::query_as(
        "SELECT count(*) FROM pil_modalite WHERE etablissement_id = $1 AND cle_source = $2",
    )
    .bind(etab)
    .bind(grand)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((avant.0, apres.0), (1, 1));

    // Droits : un professeur ne lit rien, ne recalcule rien ; un indicateur sans port de ce lot ne se calcule pas.
    assert!(matches!(
        ent.pilotage_valeur(etab, cast.prof.user_id, "prof", "effectifs.au_jour", p_mois)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(matches!(
        ent.pilotage_recalculer(etab, cast.prof.user_id, "prof", "effectifs.au_jour", p_mois)
            .await,
        Err(EntDbError::Forbidden)
    ));
    assert!(ent
        .pilotage_recalculer(etab, dir, "direction", "assiduite.taux_absence", p_mois)
        .await
        .is_err());
    // Isolation : une période d'un autre établissement est introuvable.
    assert!(ent
        .pilotage_calculer_systeme(Uuid::new_v4(), "effectifs.au_jour", p_mois, "demande")
        .await
        .is_err());

    // Un seuil relevé joue aussitôt : à k = 7, le grand niveau (6) est masqué sans recalcul.
    ent.pilotage_parametrer(etab, dir, "direction", "effectifs.au_jour", false, Some(7))
        .await
        .unwrap();
    let v = ent
        .pilotage_valeur(etab, dir, "direction", "effectifs.au_jour", p_mois)
        .await
        .unwrap();
    let m = v
        .iter()
        .find(|x| x.modalite_1.is_some() && x.diffusion.masquee() && x.effectif_base.is_none());
    assert!(m.is_some());
    ent.pilotage_parametrer(etab, dir, "direction", "effectifs.au_jour", false, Some(5))
        .await
        .unwrap();

    // File « à recalculer » : traitée par le worker (les indicateurs sans port de ce lot restent en file pour leur port).
    ent.pilotage_marquer_a_recalculer(etab, "effectifs.au_jour", p_mois)
        .await
        .unwrap();
    ent.pilotage_marquer_a_recalculer(etab, "assiduite.taux_absence", p_mois)
        .await
        .unwrap();
    assert_eq!(
        ent.pilotage_traiter_a_recalculer_systeme(etab, 50)
            .await
            .unwrap(),
        (1, 0)
    );
    assert_eq!(
        ent.pilotage_a_recalculer(etab, 10).await.unwrap(),
        vec![("assiduite.taux_absence".to_string(), p_mois)]
    );

    // N-1 : sans période équivalente calculée, jamais un zéro inventé ; avec elle, les deux côtés sortent par la porte unique.
    let c = ent
        .pilotage_comparaison_n1(etab, dir, "direction", "effectifs.au_jour", p_mois)
        .await
        .unwrap();
    assert!(c.periode_precedente.is_none() && c.precedente.is_empty() && !c.actuelle.is_empty());
    let (m_debut, m_fin): (NaiveDate, NaiveDate) =
        sqlx::query_as("SELECT debut, fin FROM pil_periode WHERE id = $1")
            .bind(p_mois)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let (d1, f1) = periode_n1("mois", m_debut, m_fin).unwrap();
    let p_n1 = Uuid::new_v4();
    sqlx::query("INSERT INTO pil_periode (id, etablissement_id, annee_id, nature, debut, fin) VALUES ($1,$2,$3,'mois',$4,$5)")
        .bind(p_n1).bind(etab).bind(annee).bind(d1).bind(f1).execute(ent.pool_verif()).await.unwrap();
    let cel = |base: i64| CelluleCalculee {
        modalite_1: None,
        modalite_2: None,
        numerateur: base as f64,
        denominateur: None,
        effectif_base: base,
        effectif_complement: None,
        incomplet: false,
        fiabilite_pct: Some(100),
    };
    ent.pilotage_ecrire_calcul(etab, "effectifs.au_jour", p_n1, "nuit", &[cel(120)])
        .await
        .unwrap();
    let c = ent
        .pilotage_comparaison_n1(etab, dir, "direction", "effectifs.au_jour", p_mois)
        .await
        .unwrap();
    assert_eq!(c.periode_precedente, Some(p_n1));
    assert_eq!(c.precedente[0].numerateur, Some(120.0));
    assert!(matches!(
        ent.pilotage_comparaison_n1(etab, cast.prof.user_id, "prof", "effectifs.au_jour", p_mois)
            .await,
        Err(EntDbError::Forbidden)
    ));

    // Libellés de modalités : droit de lecture exigé.
    let ids: Vec<Uuid> = c.actuelle.iter().filter_map(|x| x.modalite_1).collect();
    let l = ent
        .pilotage_modalites_libelles(etab, dir, "direction", &ids)
        .await
        .unwrap();
    assert_eq!(l.len(), ids.len());
    assert!(matches!(
        ent.pilotage_modalites_libelles(etab, cast.prof.user_id, "prof", &ids)
            .await,
        Err(EntDbError::Forbidden)
    ));
}

async fn modalite(ent: &PgEnt, etab: Uuid, code: &str) -> Uuid {
    let id = Uuid::new_v4();
    sqlx::query("INSERT INTO pil_modalite (id, etablissement_id, axe_code, code, libelle, valide_du) VALUES ($1,$2,'niv',$3,$3,'2020-01-01')")
        .bind(id).bind(etab).bind(code).execute(ent.pool_verif()).await.unwrap();
    id
}

/// Le total publié ne révèle pas un petit niveau par soustraction ; une cellule absente du nouveau calcul disparaît ; le calcul de nuit
/// d'un jour sans donnée à compter n'écrit rien et ne bloque pas la file.
#[tokio::test]
async fn total_sans_soustraction_cellules_perimees_et_file_non_bloquee() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["pilotage.lire", "pilotage.parametrer"]).await;
    let jour = domain_eleve::horloge::jour_paris();
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, $2)")
        .bind(etab)
        .bind(jour)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let (a_debut,): (NaiveDate,) =
        sqlx::query_as("SELECT date_debut FROM ent_annee_scolaire WHERE id = $1")
            .bind(annee)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let mut lundi = a_debut + chrono::Duration::days(14);
    while lundi.weekday().num_days_from_monday() != 0 {
        lundi += chrono::Duration::days(1);
    }
    let p = ent
        .pilotage_periode_assurer(
            etab,
            dir,
            "direction",
            annee,
            "semaine",
            lundi,
            lundi + chrono::Duration::days(6),
        )
        .await
        .unwrap();
    let (a, b, c, d) = (
        modalite(&ent, etab, "a").await,
        modalite(&ent, etab, "b").await,
        modalite(&ent, etab, "c").await,
        modalite(&ent, etab, "d").await,
    );
    let cel = |m: Option<Uuid>, n: i64| CelluleCalculee {
        modalite_1: m,
        modalite_2: None,
        numerateur: n as f64,
        denominateur: None,
        effectif_base: n,
        effectif_complement: None,
        incomplet: false,
        fiabilite_pct: None,
    };
    let code = "effectifs.au_jour";
    // Total 100 ; a = 3 (masqué) ; b = 40, c = 57 : sans correction, 100 − 40 − 57 = 3. Le plus petit niveau publiable (b) est caché aussi.
    ent.pilotage_ecrire_calcul(
        etab,
        code,
        p,
        "nuit",
        &[
            cel(None, 100),
            cel(Some(a), 3),
            cel(Some(b), 40),
            cel(Some(c), 57),
        ],
    )
    .await
    .unwrap();
    let v = ent
        .pilotage_valeur(etab, dir, "direction", code, p)
        .await
        .unwrap();
    let etat = |m: Option<Uuid>| v.iter().find(|x| x.modalite_1 == m).unwrap().diffusion;
    assert_eq!(
        (etat(Some(a)), etat(Some(b)), etat(Some(c)), etat(None)),
        (
            Diffusion::MasquePrimaire,
            Diffusion::MasqueSecondaire,
            Diffusion::Publiable,
            Diffusion::Publiable
        )
    );
    // Un niveau masqué et un seul autre : cet autre est caché aussi (le total reste publié, a et c pesant 100).
    ent.pilotage_ecrire_calcul(
        etab,
        code,
        p,
        "nuit",
        &[cel(None, 100), cel(Some(a), 3), cel(Some(c), 97)],
    )
    .await
    .unwrap();
    let v = ent
        .pilotage_valeur(etab, dir, "direction", code, p)
        .await
        .unwrap();
    let etat = |m: Option<Uuid>| v.iter().find(|x| x.modalite_1 == m).unwrap().diffusion;
    assert_eq!(
        (etat(Some(a)), etat(Some(c)), etat(None)),
        (
            Diffusion::MasquePrimaire,
            Diffusion::MasqueSecondaire,
            Diffusion::Publiable
        ),
        "c caché avec a : 100 personnes"
    );
    // Rien de masqué : rien à corriger. Cellule absente du nouveau calcul : retirée, jamais conservée périmée.
    ent.pilotage_ecrire_calcul(
        etab,
        code,
        p,
        "nuit",
        &[
            cel(None, 100),
            cel(Some(b), 40),
            cel(Some(c), 60),
            cel(Some(d), 0),
        ],
    )
    .await
    .unwrap();
    let v = ent
        .pilotage_valeur(etab, dir, "direction", code, p)
        .await
        .unwrap();
    assert_eq!(v.len(), 4, "la cellule de a a disparu");
    assert!(v.iter().all(|x| x.modalite_1 != Some(a)));

    // Seuil relevé **sans recalcul** : niveaux 8, 20, 30 publiés à k = 5 ; à k = 10 le 8 est masqué, et le total moins les deux autres
    // ne doit pas le redonner (le masquage secondaire est refait à la lecture).
    ent.pilotage_ecrire_calcul(
        etab,
        code,
        p,
        "nuit",
        &[
            cel(None, 58),
            cel(Some(a), 8),
            cel(Some(b), 20),
            cel(Some(c), 30),
        ],
    )
    .await
    .unwrap();
    ent.pilotage_parametrer(etab, dir, "direction", code, false, Some(10))
        .await
        .unwrap();
    let v = ent
        .pilotage_valeur(etab, dir, "direction", code, p)
        .await
        .unwrap();
    let etat = |m: Option<Uuid>| v.iter().find(|x| x.modalite_1 == m).unwrap().diffusion;
    assert_eq!(etat(Some(a)), Diffusion::MasquePrimaire);
    assert_eq!(etat(Some(b)), Diffusion::MasqueSecondaire);
    assert_eq!(etat(Some(c)), Diffusion::Publiable);

    // File : un couple sans rien à compter (mois futur) sort de la file ; un indicateur d'un autre port y reste, sans la bloquer.
    let futur = Uuid::new_v4();
    sqlx::query("INSERT INTO pil_periode (id, etablissement_id, annee_id, nature, debut, fin) VALUES ($1,$2,$3,'mois','2099-01-01','2099-01-31')")
        .bind(futur).bind(etab).bind(annee).execute(ent.pool_verif()).await.unwrap();
    ent.pilotage_marquer_a_recalculer(etab, "effectifs.moyen", futur)
        .await
        .unwrap();
    ent.pilotage_marquer_a_recalculer(etab, "assiduite.taux_absence", p)
        .await
        .unwrap();
    assert_eq!(
        ent.pilotage_traiter_a_recalculer_systeme(etab, 10)
            .await
            .unwrap(),
        (0, 0)
    );
    // Un couple impossible (effectif moyen sur un jour), laissé par une version antérieure : retiré sans échec.
    let un_jour = Uuid::new_v4();
    sqlx::query("INSERT INTO pil_periode (id, etablissement_id, annee_id, nature, debut, fin) VALUES ($1,$2,$3,'jour','2026-10-06','2026-10-06')")
        .bind(un_jour).bind(etab).bind(annee).execute(ent.pool_verif()).await.unwrap();
    ent.pilotage_marquer_a_recalculer(etab, "effectifs.moyen", un_jour)
        .await
        .unwrap();
    assert_eq!(ent.pilotage_traiter_a_recalculer_systeme(etab, 10).await.unwrap(), (0, 0));
    assert!(!ent.pilotage_a_recalculer(etab, 50).await.unwrap().iter().any(|(_, per)| *per == un_jour));
    let reste = ent.pilotage_a_recalculer(etab, 50).await.unwrap();
    assert!(
        reste.contains(&("assiduite.taux_absence".to_string(), p)),
        "l'autre port garde son entrée"
    );
    assert!(
        !reste.iter().any(|(_, per)| *per == futur),
        "rien à compter : sorti de la file"
    );
}

#[tokio::test]
async fn port_assiduite_mois_arrete_depp_et_seuil() {
    let Some((ent, cast)) = labo().await else {
        return;
    };
    let etab = cast.etablissement_id;
    let dir = cast.direction.user_id;
    donner(&ent, etab, dir, &["pilotage.lire", "pilotage.parametrer"]).await;
    let jour = domain_eleve::horloge::jour_paris();
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, $2)")
        .bind(etab)
        .bind(jour)
        .fetch_one(ent.pool_verif())
        .await
        .unwrap();
    let (a_debut,): (NaiveDate,) =
        sqlx::query_as("SELECT date_debut FROM ent_annee_scolaire WHERE id = $1")
            .bind(annee)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    let mois = NaiveDate::from_ymd_opt(a_debut.year(), a_debut.month(), 1).unwrap();
    let fin = NaiveDate::from_ymd_opt(
        if mois.month() == 12 {
            mois.year() + 1
        } else {
            mois.year()
        },
        if mois.month() == 12 {
            1
        } else {
            mois.month() + 1
        },
        1,
    )
    .unwrap()
    .pred_opt()
    .unwrap();
    let periode = Uuid::new_v4();
    sqlx::query("INSERT INTO pil_periode (id, etablissement_id, annee_id, nature, debut, fin) VALUES ($1,$2,$3,'mois',$4,$5)")
        .bind(periode).bind(etab).bind(annee).bind(mois).bind(fin).execute(ent.pool_verif()).await.unwrap();

    // Un niveau de douze élèves : dix ont atteint le seuil (cinq demi-journées non justifiées, seuil 4), deux presque pas.
    let niv = niveau(&ent, etab, "Troisième test").await;
    let naissance = NaiveDate::from_ymd_opt(jour.year() - 14, 3, 14).unwrap();
    let mut eleves = Vec::new();
    for _ in 0..12 {
        eleves.push(eleve(&ent, etab, dir, annee, niv, naissance, a_debut, false).await);
    }
    // Mois non arrêté : rien à compter.
    assert!(ent
        .pilotage_calculer_systeme(etab, "assiduite.taux_absenteisme_depp", periode, "demande")
        .await
        .is_err());
    sqlx::query(
        "INSERT INTO ent_asd_mois_cloture (etablissement_id, mois, eleves) VALUES ($1,$2,12)",
    )
    .bind(etab)
    .bind(mois)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    for (i, e) in eleves.iter().enumerate() {
        let nj = if i < 10 { 5 } else { 1 };
        sqlx::query("INSERT INTO ent_asd_mois_arrete (etablissement_id, eleve_id, mois, demi_journees, non_justifiees, regle_valide_du, seuil_signalement) VALUES ($1,$2,$3,$4,$4,$5,4)")
            .bind(etab).bind(e).bind(mois).bind(nj).bind(a_debut).execute(ent.pool_verif()).await.unwrap();
    }
    // Taux DEPP : dix élèves au seuil mais seulement deux hors seuil dans le niveau (complément < 10) : rien n'est rendu, ni niveau ni total.
    assert!(ent
        .pilotage_calculer_systeme(etab, "assiduite.taux_absenteisme_depp", periode, "demande")
        .await
        .is_err());
    ent.pilotage_calculer_systeme(etab, "assiduite.eleves_seuil_r131_7", periode, "demande")
        .await
        .unwrap();
    let v = ent
        .pilotage_valeur(
            etab,
            dir,
            "direction",
            "assiduite.eleves_seuil_r131_7",
            periode,
        )
        .await
        .unwrap();
    let total = v.iter().find(|x| x.modalite_1.is_none()).unwrap();
    assert_eq!(
        (total.diffusion, total.numerateur),
        (Diffusion::Publiable, Some(10.0)),
        "dix élèves : au seuil S1"
    );
}

/// Chaque droit écrit au catalogue est compris : sinon l'indicateur serait fermé à tous sans qu'on s'en aperçoive.
#[tokio::test]
async fn les_droits_du_catalogue_sont_tous_connus() {
    let Some((ent, _)) = labo().await else { return };
    let lignes: Vec<(String, String)> = sqlx::query_as("SELECT code, lecteurs_action FROM ref_pil_indicateur")
        .fetch_all(ent.pool_verif())
        .await
        .unwrap();
    for (code, lecteurs) in lignes {
        assert!(crate::pilotage_pi1::actions_requises(&lecteurs).is_some(), "{code} : « {lecteurs} »");
    }
}

/// Entrées et départs en cours d'année : la rentrée et la fin de scolarité de juillet n'en sont pas.
#[tokio::test]
async fn entrees_et_sorties_en_cours_d_annee() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    donner(&ent, etab, dir, &["pilotage.lire", "pilotage.parametrer"]).await;
    let jour = domain_eleve::horloge::jour_paris();
    let (annee,): (Uuid,) = sqlx::query_as("SELECT ent_assurer_annee($1, $2)")
        .bind(etab).bind(jour).fetch_one(ent.pool_verif()).await.unwrap();
    let (a_debut,): (NaiveDate,) = sqlx::query_as("SELECT date_debut FROM ent_annee_scolaire WHERE id = $1")
        .bind(annee).fetch_one(ent.pool_verif()).await.unwrap();
    let n = niveau(&ent, etab, "Entrées test").await;
    let naissance = NaiveDate::from_ymd_opt(jour.year() - 12, 3, 14).unwrap();
    let compter = |v: Vec<ValeurDiffusee>| v.iter().find(|x| x.modalite_1.is_none()).and_then(|x| x.numerateur).unwrap_or(0.0);
    let periode = ent.pilotage_periode_assurer(etab, dir, "direction", annee, "annee", a_debut, a_debut.with_year(a_debut.year() + 1).unwrap() - Duration::days(1)).await.unwrap();
    let lire = |code: &'static str| async {
        match ent.pilotage_recalculer(etab, dir, "direction", code, periode).await {
            Ok(_) => compter(ent.pilotage_valeur(etab, dir, "direction", code, periode).await.unwrap()),
            Err(_) => 0.0,
        }
    };
    let rentree = eleve(&ent, etab, dir, annee, n, naissance, a_debut, false).await;
    let avant = (lire("effectifs.entrees").await, lire("effectifs.sorties").await);
    // Six arrivées après la rentrée (si elle est passée de plus de quinze jours) et six départs avant le 30 juin.
    let arrivee = a_debut + Duration::days(20);
    if arrivee <= jour {
        for _ in 0..6 {
            let e = eleve(&ent, etab, dir, annee, n, naissance, arrivee, false).await;
            sqlx::query("UPDATE ent_eleve_scolarisation SET date_sortie = $2 WHERE eleve_id = $1")
                .bind(e).bind(jour).execute(ent.pool_verif()).await.unwrap();
        }
        let apres = (lire("effectifs.entrees").await, lire("effectifs.sorties").await);
        assert_eq!(apres.0 - avant.0, 6.0, "la rentrée ({rentree}) n'est pas une arrivée");
        if jour.month() != 7 && jour.month() != 8 {
            assert_eq!(apres.1 - avant.1, 6.0);
        }
    }
}

/// Sans le droit sur les absences, les indicateurs d'assiduité disparaissent du catalogue et la porte refuse leurs valeurs.
#[tokio::test]
async fn l_assiduite_exige_aussi_le_droit_sur_les_absences() {
    let Some((ent, cast)) = labo().await else { return };
    let (etab, prof) = (cast.etablissement_id, cast.prof.user_id);
    donner(&ent, etab, prof, &["pilotage.lire"]).await;
    let catalogue = ent.pilotage_catalogue(etab, prof, "prof").await.unwrap();
    assert!(catalogue.iter().any(|i| i.code == "effectifs.au_jour"));
    assert!(!catalogue.iter().any(|i| i.code.starts_with("assiduite.")));
    assert!(matches!(
        ent.pilotage_valeur(etab, prof, "prof", "assiduite.taux_absenteisme_depp", Uuid::new_v4()).await,
        Err(EntDbError::Forbidden)
    ));
}

/// PI0 : un événement ne dépose dans la file que des couples calculables (l'effectif moyen d'un jour échouait).
#[tokio::test]
async fn un_evenement_ne_marque_que_les_natures_calculables() {
    let Some((ent, cast)) = labo().await else {
        return eprintln!("skip: ENT_DATABASE_URL");
    };
    let (etab, dir) = (cast.etablissement_id, cast.direction.user_id);
    let annee = Uuid::new_v4();
    let jour = domain_eleve::horloge::date_paris(chrono::Utc::now());
    let debut = jour.with_day(1).unwrap();
    let fin = (debut + Duration::days(32)).with_day(1).unwrap() - Duration::days(1);
    sqlx::query("INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin) VALUES ($1,$2,$3,$4,$5)")
        .bind(annee).bind(etab).bind(format!("PI0-{annee}")).bind(debut).bind(fin)
        .execute(ent.pool_verif()).await.unwrap();
    let mut periodes = Vec::new();
    for (nature, d, f) in [("jour", jour, jour), ("mois", debut, fin)] {
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO pil_periode (id, etablissement_id, annee_id, nature, debut, fin) VALUES ($1,$2,$3,$4,$5,$6) \
             ON CONFLICT (etablissement_id, nature, debut, fin) DO UPDATE SET annee_id = pil_periode.annee_id RETURNING id",
        )
        .bind(Uuid::new_v4()).bind(etab).bind(annee).bind(nature).bind(d).bind(f)
        .fetch_one(ent.pool_verif()).await.unwrap();
        periodes.push(id);
    }
    let n = niveau(&ent, etab, "PI0").await;
    eleve(&ent, etab, dir, annee, n, NaiveDate::from_ymd_opt(2012, 3, 1).unwrap(), debut, false).await;
    let config = crate::outbox::ConfigDistribution {
        taille_lot: 100,
        max_tentatives: 3,
        delai_base: std::time::Duration::ZERO,
        delai_max: std::time::Duration::ZERO,
        intervalle: std::time::Duration::from_millis(20),
        etablissement: Some(etab),
    };
    ent.distributeur(config).distribuer_tout().await.unwrap();
    let file = ent.pilotage_a_recalculer(etab, 1000).await.unwrap();
    let marque = |code: &str, p: Uuid| file.iter().any(|(c, per)| c == code && *per == p);
    assert!(marque("effectifs.au_jour", periodes[0]) && marque("effectifs.moyen", periodes[1]));
    assert!(!marque("effectifs.moyen", periodes[0]), "pas d'effectif moyen sur un jour");
    assert!(!marque("structure.divisions", periodes[1]), "les divisions se comptent à l'année");
}
