//! Voyage de la démo (fichiers 62 et 62b) par le circuit réel du socle 42 : création par le professeur porteur,
//! encadrants, inscription des élèves, soumission, validation pédagogique et passage aux finances (direction et porteur),
//! budget saisi puis validé par la comptabilité, autorisation par la direction (le voyage devient « ouvert aux
//! inscriptions »), puis versements pointés par la comptabilité.
//!
//! Écarts assumés : le car n'est pas requis (voyage sans devis à signer) ; le budget est une seule ligne dépense égale au
//! prix du fichier par participant ; « acompte versé » et « solde dû » valent 30 % de la part versée, « payé » la part
//! entière (les services ne distinguent pas d'autre palier) ; l'autorisation parentale signée est un document remis par la
//! famille : elle n'est pas chargée. Rejouable : un voyage de même titre n'est pas recréé, ses versements non plus.

use chrono::{Duration, NaiveDate, Utc};
use ent_db::voyages::{Commande, ROLES_ENCADRANT};
use ent_db::voyages_argent_repo::VersementSaisie;
use ent_db::voyages_budget_repo::LigneSaisie;
use ent_db::voyages_repo::{FiltreVoyages, ParamsCommande, SortieSaisie};
use ent_db::{Acteur, PgEnt};
use uuid::Uuid;

use crate::charger_communication::paris_vers_utc;
use crate::{ErreurDemo, Jeu};

fn etape<E: std::fmt::Display>(nom: &'static str) -> impl FnOnce(E) -> ErreurDemo {
    move |e| ErreurDemo::Ecriture(format!("{nom} : {e}"))
}

fn euros(centimes: i64) -> String {
    let e = centimes / 100;
    let s = e.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push(' ');
        }
        out.push(c);
    }
    out.chars().rev().collect()
}

/// Retourne `(voyages créés, versements pointés, refus)`.
pub async fn charger_voyages(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
) -> Result<(usize, usize, Vec<String>), ErreurDemo> {
    let (Some(voyages), Some(parts)) = (jeu.tables.get("62_voyage"), jeu.tables.get("62b_voyage_participants")) else {
        return Ok((0, 0, Vec::new()));
    };
    let table = |n: &str| jeu.tables.get(n).ok_or_else(|| ErreurDemo::Lecture(n.into()));
    let (comptes, perso, eleves_jeu) = (table("14_comptes")?, table("07_personnels")?, table("11_eleves")?);
    let session = |sujet: &str| {
        let i = comptes.colonne("sujet_id").iter().position(|s| *s == sujet);
        i.map(|i| (comptes.colonne("courriel")[i].to_string(), comptes.colonne("mot_de_passe_demo")[i].to_string()))
    };
    let connecter = |sujet: String| async move {
        let (m, p) = session(&sujet).ok_or_else(|| ErreurDemo::Ecriture(format!("aucun compte pour {sujet}")))?;
        ent.login(&m, &p, etab).await.map_err(etape("connexion"))
    };
    // Acteurs : professeur d'anglais porteur (à défaut le premier professeur), direction, comptabilité.
    let profs: Vec<(String, String)> = perso
        .colonne("id")
        .into_iter()
        .zip(perso.colonne("fonction").into_iter().zip(perso.colonne("matiere")))
        .filter(|(_, (f, _))| f.starts_with("Professeur"))
        .map(|(i, (_, m))| (i.to_string(), m.to_string()))
        .collect();
    let porteur_sujet = profs
        .iter()
        .find(|(_, m)| m == "AN" || m.starts_with("AN"))
        .or(profs.first())
        .map(|(i, _)| i.clone())
        .ok_or(ErreurDemo::Manifeste)?;
    let par_profil = |profil: &str| {
        comptes
            .colonne("profil")
            .iter()
            .position(|p| *p == profil)
            .map(|i| comptes.colonne("sujet_id")[i].to_string())
    };
    let (Some(dir_sujet), Some(compta_sujet)) = (par_profil("direction"), par_profil("compta")) else {
        return Err(ErreurDemo::Manifeste);
    };
    let (porteur, direction, compta) = (
        connecter(porteur_sujet.clone()).await?,
        connecter(dir_sujet).await?,
        connecter(compta_sujet).await?,
    );
    let act = |s: &ent_db::SessionInfo| (s.user_id, s.role.clone());
    let (p_u, p_r) = act(&porteur);
    let (d_u, d_r) = act(&direction);
    let (c_u, c_r) = act(&compta);
    let a_porteur = Acteur { etablissement_id: etab, user_id: p_u, role: &p_r };
    let a_dir = Acteur { etablissement_id: etab, user_id: d_u, role: &d_r };
    let a_compta = Acteur { etablissement_id: etab, user_id: c_u, role: &c_r };
    let jour = Utc::now().date_naive();

    let annees = ent.ref_annees(&a_dir).await.map_err(etape("années"))?;
    let libelle_annee = jeu
        .tables
        .get("02_annees_periodes")
        .and_then(|t| t.colonne("annee").first().copied())
        .unwrap_or("2026-2027");
    let annee = annees.into_iter().find(|a| a.libelle == libelle_annee).ok_or(ErreurDemo::Manifeste)?;
    let classes_ref = ent
        .referentiel_classes("admin", etab, Some(annee.id), jour)
        .await
        .map_err(etape("classes"))?;

    let (mut crees, mut versements, mut refus) = (0, 0, Vec::new());
    for iv in 0..voyages.lignes.len() {
        let col = |c: &str| voyages.colonne(c)[iv];
        let (id_jeu, titre) = (col("id"), col("titre"));
        let jeu_ids: Vec<usize> = (0..parts.lignes.len()).filter(|i| parts.colonne("voyage_id")[*i] == id_jeu).collect();
        let eleve_ids: Vec<&str> = jeu_ids.iter().map(|i| parts.colonne("eleve_id")[*i]).collect();
        let debut = paris_vers_utc(
            NaiveDate::parse_from_str(col("debut"), "%Y-%m-%d")
                .map_err(etape("date de début"))?
                .and_hms_opt(8, 0, 0)
                .unwrap_or_default(),
        );
        let fin = paris_vers_utc(
            NaiveDate::parse_from_str(col("fin"), "%Y-%m-%d")
                .map_err(etape("date de fin"))?
                .and_hms_opt(18, 0, 0)
                .unwrap_or_default(),
        );
        let prix: i64 = col("prix_centimes").parse().unwrap_or(0);
        let nb_accomp: usize = col("accompagnateurs").parse().unwrap_or(1);

        // Élèves de la base et classes visées.
        let mut eleves_base = Vec::new();
        let mut classes = Vec::new();
        for e in &eleve_ids {
            let i = eleves_jeu.colonne("id").iter().position(|x| x == e).ok_or(ErreurDemo::Manifeste)?;
            let badge = eleves_jeu.colonne("numero_interne")[i];
            let code = eleves_jeu.colonne("classe")[i];
            let trouves = ent
                .search_eleves(etab, badge, 5, domain_eleve::NiveauIdentite::Complet)
                .await
                .map_err(etape("élève"))?;
            let Some(el) = trouves.iter().find(|x| x.numero_badge.as_deref() == Some(badge)) else {
                refus.push(format!("voyage « {titre} » : élève {badge} absent de la base"));
                continue;
            };
            eleves_base.push((el.id, badge.to_string()));
            if let Some(c) = classes_ref.iter().find(|c| c.code == code) {
                if !classes.contains(&c.id) {
                    classes.push(c.id);
                }
            }
        }
        // Rejeu : un voyage de même titre existe déjà.
        let existants = ent
            .voyages_liste(&a_porteur, FiltreVoyages { q: Some(titre.chars().take(40).collect()), ..Default::default() })
            .await
            .map_err(etape("voyages existants"))?;
        let sortie = match existants.iter().find(|s| s.titre == titre) {
            Some(s) => s.id,
            None => {
                let saisie = SortieSaisie {
                    titre: titre.into(),
                    objectifs: Some("Pratiquer la langue en immersion et découvrir la ville.".into()),
                    nature: "facultative".into(),
                    forme: "voyage".into(),
                    destination: "etranger".into(),
                    pays: Some("Royaume-Uni".into()),
                    destination_libelle: Some(col("destination").into()),
                    programme_libelle: None,
                    debut,
                    fin,
                    classes,
                    groupes: vec![],
                    effectif_mode: None,
                    places: None,
                    effectif_eleves_declare: Some(eleves_base.len() as i32),
                    effectif_adultes_declare: Some(nb_accomp as i32),
                    besoin_car: false,
                    car_sur_place: false,
                    point_rendez_vous: Some("Parvis de l'établissement".into()),
                    consignes_transport: None,
                    places_encadrant_a_pourvoir: 0,
                    inscription_limite: Some(debut.date_naive() - Duration::days(30)),
                    paiement_modalites: Some("Acompte à l'inscription, solde un mois avant le départ.".into()),
                };
                let s = ent.voyage_creer(&a_porteur, saisie).await.map_err(etape("voyage"))?;
                // Encadrants : le premier est responsable, les autres accompagnent.
                let mut ajoutes = 0;
                for (sujet, _) in profs.iter().filter(|(i, _)| *i != porteur_sujet) {
                    if ajoutes + 1 >= nb_accomp {
                        break;
                    }
                    let Ok(s2) = connecter(sujet.clone()).await else { continue };
                    let Ok(Some(agent)) = ent.agent_du_compte(etab, s2.user_id, jour).await else { continue };
                    let role = if ajoutes == 0 { ROLES_ENCADRANT[0] } else { ROLES_ENCADRANT[1] };
                    match ent.voyage_encadrant_ajouter(&a_porteur, s.id, agent.agent_id, role).await {
                        Ok(_) => ajoutes += 1,
                        Err(e) => refus.push(format!("voyage « {titre} » : encadrant {sujet} : {e}")),
                    }
                }
                ent.voyage_participants_ajouter(&a_porteur, s.id, eleves_base.iter().map(|e| e.0).collect())
                    .await
                    .map_err(etape("participants"))?;
                // Circuit d'autorisation.
                let cmd = |version: i32, budget: Option<(i32, i32)>| ParamsCommande {
                    version: Some(version),
                    budget_numero: budget.map(|b| b.0),
                    budget_rev: budget.map(|b| b.1),
                    ..Default::default()
                };
                let s = ent
                    .voyage_commande(&a_porteur, s.id, Commande::Soumettre, cmd(s.version, None))
                    .await
                    .map_err(etape("soumission"))?;
                let s = ent
                    .voyage_commande(&a_dir, s.id, Commande::ValiderPedagogie, cmd(s.version, None))
                    .await
                    .map_err(etape("validation pédagogique"))?;
                let s = ent
                    .voyage_commande(&a_porteur, s.id, Commande::PasserAuxFinances, cmd(s.version, None))
                    .await
                    .map_err(etape("passage aux finances"))?;
                let v = ent
                    .voyage_budget_version_creer(&a_compta, s.id, None)
                    .await
                    .map_err(etape("version de budget"))?;
                let b = v.brouillon.ok_or(ErreurDemo::Manifeste)?;
                let v = ent
                    .voyage_budget_ligne_ajouter(
                        &a_compta,
                        s.id,
                        b.numero,
                        b.rev,
                        LigneSaisie {
                            sens: "depense".into(),
                            poste: "transport".into(),
                            libelle: "Séjour : transport, hébergement et activités".into(),
                            montant: euros(prix * eleves_base.len() as i64),
                            motif: Some("Devis de l'organisme de séjour".into()),
                            affectation: None,
                        },
                    )
                    .await
                    .map_err(etape("ligne de budget"))?;
                let b = v.brouillon.ok_or(ErreurDemo::Manifeste)?;
                let s = ent
                    .voyage_commande(&a_compta, s.id, Commande::ValiderBudget, cmd(s.version, Some((b.numero, b.rev))))
                    .await
                    .map_err(etape("validation du budget"))?;
                let s = ent
                    .voyage_commande(&a_dir, s.id, Commande::Autoriser, cmd(s.version, None))
                    .await
                    .map_err(etape("autorisation"))?;
                crees += 1;
                s.id
            }
        };
        // Versements, d'après l'état de paiement du fichier (une seule fois par part : rien tant que la part a déjà du versé).
        ent.voyage_argent_synchroniser(&a_compta, sortie)
            .await
            .map_err(etape("parts des familles"))?;
        let lignes = ent
            .voyage_argent_paiements(&a_compta, sortie)
            .await
            .map_err(etape("parts"))?;
        if lignes.is_empty() {
            refus.push(format!(
                "voyage « {titre} » : aucune part de famille calculée (les comptes de facturation des foyers manquent : charger la facturation puis rejouer)"
            ));
        }
        for l in lignes.iter().filter(|l| l.verse_centimes == 0 && l.part_centimes > 0) {
            let Some(j) = jeu_ids.iter().find(|j| {
                let e = parts.colonne("eleve_id")[**j];
                eleves_jeu
                    .colonne("id")
                    .iter()
                    .position(|x| *x == e)
                    .map(|i| {
                        eleves_jeu.colonne("nom")[i] == l.eleve_nom && eleves_jeu.colonne("prenom")[i] == l.eleve_prenom
                    })
                    .unwrap_or(false)
            }) else {
                continue;
            };
            let part = if parts.colonne("etat_paiement")[*j] == "paye" {
                l.part_centimes
            } else {
                l.part_centimes * 3 / 10
            };
            let saisie = VersementSaisie {
                participant_id: l.participant_id,
                compte_id: l.compte_id,
                moyen: "virement".into(),
                montant: format!("{},{:02}", part / 100, part % 100),
                date_valeur: None,
                reference: Some("Démo".into()),
            };
            match ent.voyage_versement_pointer(&a_compta, sortie, saisie).await {
                Ok(_) => versements += 1,
                Err(e) => refus.push(format!("versement de {} {} : {e}", l.eleve_prenom, l.eleve_nom)),
            }
        }
    }
    Ok((crees, versements, refus))
}
