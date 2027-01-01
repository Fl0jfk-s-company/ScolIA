//! Socle 19, lots AG6 (sessions à places) et AG6b (programmes d'interventions), contre la base locale de
//! labo (feature `labo`). Sans `ENT_DATABASE_URL`, les scénarios sont ignorés. Aucun envoi réel.

use super::*;
use crate::tests_agenda_ag0::labo as labo_ag0;
use chrono::{Duration, NaiveTime};
use ent_auth::Role;
use ent_types::agenda::AudienceDto;
use ent_types::agenda_programmes::*;
use ent_types::agenda_sessions::*;
use uuid::Uuid;

async fn nettoyer(ent: &PgEnt, etab: Uuid) {
    for sql in [
        "DELETE FROM ent_eleve_lien_droit WHERE etablissement_id = $1 AND motif = 'ag6-test'",
        "DELETE FROM ent_eleve_interdiction WHERE etablissement_id = $1 AND consigne = 'ag0-test'",
    ] {
        sqlx::query(sql).bind(etab).execute(ent.pool_verif()).await.unwrap();
    }
    for t in [
        "ent_agenda_session_lien",
        "ent_agenda_session_voeu",
        "ent_agenda_session_inscription",
        "ent_agenda_session_creneau",
        "ent_agenda_session_public",
        "ent_agenda_session",
        "ent_agenda_positionnement_fait",
        "ent_agenda_positionnement",
        "ent_agenda_seance_type",
        "ent_agenda_programme_resp",
        "ent_agenda_programme",
    ] {
        sqlx::query(&format!("DELETE FROM {t} WHERE etablissement_id = $1"))
            .bind(etab)
            .execute(ent.pool_verif())
            .await
            .unwrap();
    }
}

async fn labo() -> Option<(PgEnt, LaboCast)> {
    let (ent, cast) = labo_ag0().await?;
    nettoyer(&ent, cast.etablissement_id).await;
    Some((ent, cast))
}

/// Une classe de l'année courante avec un niveau (le jeu de labo n'en pose pas toujours) : `(classe, niveau, code)`.
async fn classe_avec_niveau(ent: &PgEnt, etab: Uuid) -> (Uuid, Uuid, String) {
    let annee = ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let (niveau,): (Uuid,) = sqlx::query_as(
        "INSERT INTO ent_niveau (id, etablissement_id, code, libelle) VALUES ($1, $2, 'AG6B', 'Niveau AG6b')
         ON CONFLICT (etablissement_id, code) DO UPDATE SET libelle = ent_niveau.libelle RETURNING id",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let (classe, deja, code): (Uuid, Option<Uuid>, String) = sqlx::query_as(
        "SELECT id, niveau_id, code FROM ent_classe WHERE etablissement_id = $1 AND annee_id = $2
          ORDER BY (niveau_id IS NULL), code LIMIT 1",
    )
    .bind(etab)
    .bind(annee.id)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    if let Some(n) = deja {
        return (classe, n, code);
    }
    sqlx::query("UPDATE ent_classe SET niveau_id = $2 WHERE id = $1")
        .bind(classe)
        .bind(niveau)
        .execute(ent.pool_verif())
        .await
        .unwrap();
    (classe, niveau, code)
}

fn creneau(capacite: i32) -> NouveauCreneau {
    NouveauCreneau {
        jour: domain_eleve::horloge::jour_paris() + Duration::days(10),
        heure_debut: NaiveTime::from_hms_opt(17, 0, 0).unwrap(),
        heure_fin: NaiveTime::from_hms_opt(18, 0, 0).unwrap(),
        lieu: Some("Salle polyvalente".into()),
        capacite,
    }
}

#[tokio::test]
async fn session_places_attente_cloisonnement_et_confirmation() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let dir = (c.direction.user_id, Role::Direction.as_str());
    let lea = (c.parent_lea.user_id, Role::Parent.as_str());
    let tom = (c.parent_tom.user_id, Role::Parent.as_str());
    let nouvelle = NouvelleSession {
        titre: "Réunion d'orientation".into(),
        description: None,
        nature: "information".into(),
        qui: "familles".into(),
        limite_le: None,
        accompagnants_max: 0,
        audiences: vec![AudienceDto {
            kind: "etablissement".into(),
            cible_id: None,
        }],
    };
    // Un parent ne crée pas de session.
    assert!(ent.session_creer(etab, lea.0, lea.1, nouvelle.clone()).await.is_err());
    let s = ent.session_creer(etab, dir.0, dir.1, nouvelle).await.unwrap();
    let s = ent.session_creneau_ajouter(etab, dir.0, dir.1, s.id, creneau(1)).await.unwrap();
    let cr = s.creneaux[0].id;
    // Brouillon : invisible des familles.
    assert!(ent.session_lire(etab, lea.0, lea.1, s.id).await.is_err());
    // Ouverture : rien ne part sans confirmation ni avec un nombre faux.
    let apercu = ent
        .session_ouvrir(etab, dir.0, dir.1, s.id, OuvertureSession::default())
        .await
        .unwrap();
    assert!(!apercu.envoye && apercu.nb_destinataires > 0);
    let faux = OuvertureSession {
        confirmer: true,
        nb_destinataires: Some(apercu.nb_destinataires + 1),
    };
    assert!(ent.session_ouvrir(etab, dir.0, dir.1, s.id, faux).await.is_err());
    let oui = OuvertureSession {
        confirmer: true,
        nb_destinataires: Some(apercu.nb_destinataires),
    };
    assert!(ent.session_ouvrir(etab, dir.0, dir.1, s.id, oui).await.unwrap().envoye);
    // Une place : Léa l'a, Tom attend.
    let de = |eleve_id| InscrireSession {
        eleve_id,
        accompagnants: 0,
    };
    let v = ent.session_inscrire(etab, lea.0, lea.1, cr, de(c.eleve_lea_id)).await.unwrap();
    assert_eq!(v.inscriptions[0].statut, "inscrit");
    let mienne = v.inscriptions[0].id;
    // Ni double inscription, ni enfant d'un autre foyer.
    assert!(ent.session_inscrire(etab, lea.0, lea.1, cr, de(c.eleve_lea_id)).await.is_err());
    assert!(ent.session_inscrire(etab, lea.0, lea.1, cr, de(c.eleve_tom_id)).await.is_err());
    let v = ent.session_inscrire(etab, tom.0, tom.1, cr, de(c.eleve_tom_id)).await.unwrap();
    assert_eq!(v.inscriptions.len(), 1, "une famille ne voit que la sienne");
    assert_eq!(v.inscriptions[0].statut, "attente");
    assert!(ent.session_desinscrire(etab, tom.0, tom.1, mienne).await.is_err());
    // La désinscription fait monter la liste d'attente.
    ent.session_desinscrire(etab, lea.0, lea.1, mienne).await.unwrap();
    let v = ent.session_lire(etab, tom.0, tom.1, s.id).await.unwrap();
    assert_eq!(v.inscriptions[0].statut, "inscrit");
    // Pointage : pas avant le jour.
    let p = PointagesSession {
        pointages: vec![PointageSession {
            inscription_id: v.inscriptions[0].id,
            present: true,
        }],
    };
    assert!(ent.session_pointer(etab, dir.0, dir.1, cr, p).await.is_err());
    // Annulation confirmée.
    let annulation = |confirmer, nb| AnnulationSession {
        motif: "Salle indisponible".into(),
        confirmer,
        nb_destinataires: nb,
    };
    let a = ent
        .session_annuler(etab, dir.0, dir.1, s.id, None, annulation(false, None))
        .await
        .unwrap();
    assert_eq!(a.nb_destinataires, 1);
    ent.session_annuler(etab, dir.0, dir.1, s.id, None, annulation(true, Some(1)))
        .await
        .unwrap();
    assert!(ent.session_inscrire(etab, lea.0, lea.1, cr, de(c.eleve_lea_id)).await.is_err());
    nettoyer(&ent, etab).await;
}

#[tokio::test]
async fn session_inscription_par_l_etablissement_et_lien_restreint() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let dir = (c.direction.user_id, Role::Direction.as_str());
    let lea = (c.parent_lea.user_id, Role::Parent.as_str());
    let n = NouvelleSession {
        titre: "Atelier".into(),
        description: None,
        nature: "atelier".into(),
        qui: "familles".into(),
        limite_le: None,
        accompagnants_max: 0,
        audiences: vec![AudienceDto {
            kind: "etablissement".into(),
            cible_id: None,
        }],
    };
    let s = ent.session_creer(etab, dir.0, dir.1, n).await.unwrap();
    let s = ent.session_creneau_ajouter(etab, dir.0, dir.1, s.id, creneau(5)).await.unwrap();
    let cr = s.creneaux[0].id;
    let apercu = ent
        .session_ouvrir(etab, dir.0, dir.1, s.id, OuvertureSession::default())
        .await
        .unwrap();
    let oui = OuvertureSession {
        confirmer: true,
        nb_destinataires: Some(apercu.nb_destinataires),
    };
    ent.session_ouvrir(etab, dir.0, dir.1, s.id, oui).await.unwrap();
    let de = InscrireSession {
        eleve_id: c.eleve_lea_id,
        accompagnants: 0,
    };
    ent.session_inscrire(etab, dir.0, dir.1, cr, de.clone()).await.unwrap();
    // La famille inscrite par l'établissement est comptée, donc prévenue.
    let message = MessageSession {
        texte: "Rendez-vous à l'accueil".into(),
        presents_seulement: false,
        confirmer: false,
        nb_destinataires: None,
    };
    let m = ent.session_message(etab, dir.0, dir.1, s.id, message).await.unwrap();
    assert!(m.nb_destinataires >= 1);
    assert!(crate::notifications::canal_externe_neutre("session_message"));
    assert!(crate::notifications::canal_externe_neutre("session_annulee"));
    // Lien restreint (interdiction, rubrique rouverte) : lit, n'écrit pas.
    let (lien, personne): (Uuid, Uuid) = sqlx::query_as(
        "SELECT id, personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
    )
    .bind(etab)
    .bind(c.eleve_lea_id)
    .bind(lea.0)
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_interdiction (id, etablissement_id, eleve_id, personne_id, objet, fondement, consigne, du, decide_par)
         VALUES ($1,$2,$3,$4,ARRAY['visite'],'decision_justice','ag0-test', ent_aujourdhui() - 1, $5)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(c.eleve_lea_id)
    .bind(personne)
    .bind(dir.0)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_eleve_lien_droit (id, etablissement_id, lien_id, droit_code, sous_interdiction,
                sous_interdiction_le, motif, decide_par)
         VALUES ($1,$2,$3,'activites', true, clock_timestamp(), 'ag6-test', $4)
         ON CONFLICT (etablissement_id, lien_id, droit_code) DO UPDATE
            SET sous_interdiction = true, sous_interdiction_le = clock_timestamp(), motif = 'ag6-test'",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(lien)
    .bind(dir.0)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    let v = ent.session_lire(etab, lea.0, lea.1, s.id).await.unwrap();
    assert!(!v.je_peux_inscrire && v.eleves.is_empty());
    let mienne = v.inscriptions[0].id;
    assert!(ent.session_desinscrire(etab, lea.0, lea.1, mienne).await.is_err());
    assert!(ent.session_inscrire(etab, lea.0, lea.1, cr, de).await.is_err());
    nettoyer(&ent, etab).await;
}

#[tokio::test]
async fn programmes_droits_contrainte_et_positionnement_unique() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let dir = (c.direction.user_id, Role::Direction.as_str());
    let prof = (c.prof.user_id, Role::Prof.as_str());
    let parent = (c.parent_lea.user_id, Role::Parent.as_str());
    assert!(ent.programmes_lister(etab, parent.0, parent.1).await.is_err());
    let n = NouveauProgramme {
        intitule: "EVARS collège".into(),
    };
    assert!(ent.programme_creer(etab, prof.0, prof.1, n.clone()).await.is_err());
    let p = ent.programme_creer(etab, dir.0, dir.1, n).await.unwrap();
    let (classe_id, niveau_id, _) = classe_avec_niveau(&ent, etab).await;
    let seance = NouvelleSeanceType {
        niveau_id,
        rang: 1,
        theme: "Consentement".into(),
        contrainte: "libre".into(),
    };
    let p = ent.programme_seance_ajouter(etab, dir.0, dir.1, p.id, seance.clone()).await.unwrap();
    assert!(ent.programme_seance_ajouter(etab, dir.0, dir.1, p.id, seance).await.is_err());
    let sid = p.seances[0].id;
    let saisie = SaisiePositionnement {
        classe_id: Some(classe_id),
        idee: Some("Débat".into()),
        ..Default::default()
    };
    let v = ent.programme_positionner(etab, prof.0, prof.1, sid, saisie.clone()).await.unwrap();
    assert_eq!(v.positionnements[0].statut, "propose");
    let id = v.positionnements[0].id;
    assert!(ent.programme_positionner(etab, dir.0, dir.1, sid, saisie.clone()).await.is_err());
    let refus = |commentaire: Option<&str>| DecisionPositionnement {
        decision: "refuse".into(),
        commentaire: commentaire.map(str::to_string),
    };
    assert!(ent.programme_decider(etab, prof.0, prof.1, id, refus(Some("x"))).await.is_err());
    assert!(ent.programme_decider(etab, dir.0, dir.1, id, refus(None)).await.is_err());
    ent.programme_decider(etab, dir.0, dir.1, id, refus(Some("Pas ce créneau")))
        .await
        .unwrap();
    // Un refus libère la classe ; le responsable positionne et c'est validé d'emblée.
    let v = ent.programme_positionner(etab, dir.0, dir.1, sid, saisie).await.unwrap();
    assert_eq!(v.couverture.iter().find(|x| x.classe_id == classe_id).unwrap().validees, 1);
    // Exports : réservés à qui gère le programme.
    assert!(ent.programme_couverture_csv(etab, prof.0, prof.1, p.id).await.is_err());
    assert!(ent.programme_bilan_pdf(etab, parent.0, parent.1, p.id).await.is_err());
    let csv = ent.programme_couverture_csv(etab, dir.0, dir.1, p.id).await.unwrap();
    assert!(csv.contains("Consentement") && !csv.contains("Débat"), "{csv}");
    let pdf = ent.programme_bilan_pdf(etab, dir.0, dir.1, p.id).await.unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    // Séance type : correction, puis suppression refusée tant qu'une intervention est active.
    let corrigee = NouvelleSeanceType {
        niveau_id,
        rang: 2,
        theme: "Consentement et respect".into(),
        contrainte: "libre".into(),
    };
    assert!(ent.programme_seance_modifier(etab, prof.0, prof.1, sid, corrigee.clone()).await.is_err());
    let exterieur = NouvelleSeanceType { contrainte: "exterieur".into(), ..corrigee.clone() };
    assert!(ent.programme_seance_modifier(etab, dir.0, dir.1, sid, exterieur).await.is_err());
    let v = ent.programme_seance_modifier(etab, dir.0, dir.1, sid, corrigee).await.unwrap();
    assert_eq!(v.seances[0].rang, 2);
    assert!(ent.programme_seance_supprimer(etab, dir.0, dir.1, sid).await.is_err());
    let actif = v.positionnements.iter().find(|x| x.statut == "valide").unwrap().id;
    ent.programme_retirer(etab, dir.0, dir.1, actif, RetraitPositionnement { motif: "Annulée".into() })
        .await
        .unwrap();
    let v = ent.programme_seance_supprimer(etab, dir.0, dir.1, sid).await.unwrap();
    assert!(v.seances.is_empty() && v.positionnements.is_empty());
    nettoyer(&ent, etab).await;
}

#[tokio::test]
async fn lien_public_voeux_et_export() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let dir = (c.direction.user_id, Role::Direction.as_str());
    let lea = (c.parent_lea.user_id, Role::Parent.as_str());
    let n = NouvelleSession {
        titre: "Forum".into(),
        description: None,
        nature: "forum".into(),
        qui: "familles".into(),
        limite_le: None,
        accompagnants_max: 0,
        audiences: vec![AudienceDto {
            kind: "etablissement".into(),
            cible_id: None,
        }],
    };
    let s = ent.session_creer(etab, dir.0, dir.1, n).await.unwrap();
    ent.session_voeux_regler(etab, dir.0, dir.1, s.id, ReglageVoeux { par_voeux: true })
        .await
        .unwrap();
    let s = ent.session_creneau_ajouter(etab, dir.0, dir.1, s.id, creneau(1)).await.unwrap();
    let cr = s.creneaux[0].id;
    // Éteint par défaut ; réservé à l'organisateur.
    assert!(ent.session_lien_etat(etab, dir.0, dir.1, s.id).await.unwrap().expire_le.is_none());
    let trente = ActivationLien { jours: 30 };
    assert!(ent.session_lien_activer(etab, lea.0, lea.1, s.id, trente.clone()).await.is_err());
    let lien = ent.session_lien_activer(etab, dir.0, dir.1, s.id, trente).await.unwrap();
    let jeton = lien.chemin.split_once('#').unwrap().1.to_string();
    // Un brouillon ne se montre pas.
    assert!(ent.session_publique(None, &jeton).await.is_err());
    let apercu = ent
        .session_ouvrir(etab, dir.0, dir.1, s.id, OuvertureSession::default())
        .await
        .unwrap();
    let oui = OuvertureSession {
        confirmer: true,
        nb_destinataires: Some(apercu.nb_destinataires),
    };
    ent.session_ouvrir(etab, dir.0, dir.1, s.id, oui).await.unwrap();
    let vue = ent.session_publique(Some(etab), &jeton).await.unwrap();
    assert_eq!(vue.creneaux[0].places_restantes, 1);
    assert!(ent.session_publique(Some(Uuid::new_v4()), &jeton).await.is_err());
    // Vœux : pas d'inscription directe, pas de répartition avant la clôture.
    let direct = InscrireSession {
        eleve_id: c.eleve_lea_id,
        accompagnants: 0,
    };
    assert!(ent.session_inscrire(etab, lea.0, lea.1, cr, direct).await.is_err());
    let voeux = |eleve_id| SaisieVoeux {
        eleve_id,
        creneaux: vec![cr],
        accompagnants: 0,
    };
    assert!(ent.session_voeux_deposer(etab, lea.0, lea.1, s.id, voeux(c.eleve_tom_id)).await.is_err());
    let v = ent.session_voeux_deposer(etab, lea.0, lea.1, s.id, voeux(c.eleve_lea_id)).await.unwrap();
    assert_eq!(v.voeux.mes_voeux.len(), 1);
    // Un second responsable classe autrement : le premier est prévenu, l'organisateur voit les deux versions.
    let autre = (c.parent_tom.user_id, Role::Parent.as_str());
    let (second,): (Uuid,) = sqlx::query_as(
        "INSERT INTO ent_eleve_lien
         SELECT (jsonb_populate_record(NULL::ent_eleve_lien,
                     to_jsonb(l) || jsonb_build_object('id', $4::uuid, 'eleve_id', $3::uuid))).*
           FROM ent_eleve_lien l WHERE l.etablissement_id = $1 AND l.user_id = $2 LIMIT 1
         RETURNING id",
    )
    .bind(etab)
    .bind(autre.0)
    .bind(c.eleve_lea_id)
    .bind(Uuid::new_v4())
    .fetch_one(ent.pool_verif())
    .await
    .unwrap();
    let s = ent.session_creneau_ajouter(etab, dir.0, dir.1, s.id, creneau(1)).await.unwrap();
    let second_creneau = s.creneaux.iter().map(|x| x.id).find(|x| *x != cr).unwrap();
    let autrement = SaisieVoeux {
        eleve_id: c.eleve_lea_id,
        creneaux: vec![second_creneau, cr],
        accompagnants: 0,
    };
    let prevenu = "SELECT count(*) FROM ent_notification WHERE etablissement_id = $1 AND destinataire_user_id = $2 AND titre = 'Vœux remplacés'";
    let compter = || sqlx::query_as::<_, (i64,)>(prevenu).bind(etab).bind(lea.0).fetch_one(ent.pool_verif());
    let avant = compter().await.unwrap().0;
    ent.session_voeux_deposer(etab, autre.0, autre.1, s.id, autrement).await.unwrap();
    assert_eq!(compter().await.unwrap().0, avant + 1);
    let d = ent.session_lire(etab, dir.0, dir.1, s.id).await.unwrap().voeux.desaccords;
    assert!(d.len() == 1 && d[0].versions.len() == 2 && d[0].versions[0].creneaux.len() == 2, "{d:?}");
    assert!(ent.session_lire(etab, lea.0, lea.1, s.id).await.unwrap().voeux.desaccords.is_empty());
    // Le second modifie encore : le premier, déjà écarté, n'est pas prévenu une deuxième fois.
    let encore = SaisieVoeux { eleve_id: c.eleve_lea_id, creneaux: vec![second_creneau], accompagnants: 0 };
    ent.session_voeux_deposer(etab, autre.0, autre.1, s.id, encore).await.unwrap();
    assert_eq!(compter().await.unwrap().0, avant + 1);
    // Le premier redépose les mêmes vœux : il reprend la main, et le second l'apprend.
    let au_second = || sqlx::query_as::<_, (i64,)>(prevenu).bind(etab).bind(autre.0).fetch_one(ent.pool_verif());
    let n = au_second().await.unwrap().0;
    ent.session_voeux_deposer(etab, lea.0, lea.1, s.id, voeux(c.eleve_lea_id)).await.unwrap();
    assert_eq!(au_second().await.unwrap().0, n + 1);
    // Vœux retirés par le second : plus de désaccord.
    let retrait = SaisieVoeux {
        eleve_id: c.eleve_lea_id,
        creneaux: vec![],
        accompagnants: 0,
    };
    ent.session_voeux_deposer(etab, autre.0, autre.1, s.id, retrait).await.unwrap();
    sqlx::query("DELETE FROM ent_eleve_lien WHERE id = $1").bind(second).execute(ent.pool_verif()).await.unwrap();
    // Annuler la séance prévient aussi les familles qui n'ont encore que des vœux.
    let essai = AnnulationSession {
        motif: "Salle prise".into(),
        confirmer: false,
        nb_destinataires: None,
    };
    let r = ent.session_annuler(etab, dir.0, dir.1, s.id, None, essai).await.unwrap();
    assert!(!r.envoye && r.nb_destinataires == 1);
    assert!(ent
        .session_repartir(etab, dir.0, dir.1, s.id, DemandeRepartition::default())
        .await
        .is_err());
    ent.session_fermer(etab, dir.0, dir.1, s.id).await.unwrap();
    let a = ent
        .session_repartir(etab, dir.0, dir.1, s.id, DemandeRepartition::default())
        .await
        .unwrap();
    assert!(!a.envoye && a.nb_places == 1);
    let faux = DemandeRepartition {
        confirmer: true,
        empreinte: Some("autre".into()),
    };
    assert!(ent.session_repartir(etab, dir.0, dir.1, s.id, faux).await.is_err());
    let oui = DemandeRepartition {
        confirmer: true,
        empreinte: Some(a.empreinte),
    };
    assert!(ent.session_repartir(etab, dir.0, dir.1, s.id, oui).await.unwrap().envoye);
    assert!(ent.session_inscrits_csv(etab, lea.0, lea.1, s.id).await.is_err());
    let csv = ent.session_inscrits_csv(etab, dir.0, dir.1, s.id).await.unwrap();
    assert_eq!(csv.lines().count(), 2);
    // Place perdue ensuite : l'élève ressort « sans place », et sa famille lit que ses vœux n'ont rien donné.
    let lu = ent.session_lire(etab, dir.0, dir.1, s.id).await.unwrap();
    ent.session_desinscrire(etab, dir.0, dir.1, lu.inscriptions[0].id).await.unwrap();
    let csv = ent.session_inscrits_csv(etab, dir.0, dir.1, s.id).await.unwrap();
    assert!(csv.lines().count() == 2 && csv.contains(";sans place;0;"), "{csv}");
    let v = ent.session_lire(etab, lea.0, lea.1, s.id).await.unwrap();
    assert!(v.voeux.repartie && v.voeux.mes_voeux.len() == 1 && v.inscriptions.is_empty());
    ent.session_lien_revoquer(etab, dir.0, dir.1, s.id).await.unwrap();
    assert!(ent.session_publique(Some(etab), &jeton).await.is_err());
    nettoyer(&ent, etab).await;
}

/// AG6b : une intervention validée et datée s'inscrit au cahier de textes par qui peut renseigner la séance.
#[tokio::test]
async fn intervention_inscrite_au_cahier_de_textes() {
    let Some((ent, c)) = labo().await else { return };
    let etab = c.etablissement_id;
    let dir = (c.direction.user_id, Role::Direction.as_str());
    let prof = (c.prof.user_id, Role::Prof.as_str());
    let parent = (c.parent_lea.user_id, Role::Parent.as_str());
    let annee = ent.referentiel_annee_courante_assuree(etab).await.unwrap();
    let (classe_id, niveau_id, code) = classe_avec_niveau(&ent, etab).await;
    let p = ent
        .programme_creer(etab, dir.0, dir.1, NouveauProgramme { intitule: "Prévention".into() })
        .await
        .unwrap();
    let p = ent
        .programme_seance_ajouter(
            etab,
            dir.0,
            dir.1,
            p.id,
            NouvelleSeanceType { niveau_id, rang: 1, theme: "Écrans".into(), contrainte: "libre".into() },
        )
        .await
        .unwrap();
    let jour = domain_eleve::horloge::jour_paris() + Duration::days(12);
    let (h8, h9) = (NaiveTime::from_hms_opt(8, 0, 0).unwrap(), NaiveTime::from_hms_opt(9, 0, 0).unwrap());
    let v = ent
        .programme_positionner(
            etab,
            dir.0,
            dir.1,
            p.seances[0].id,
            SaisiePositionnement { classe_id: Some(classe_id), ..Default::default() },
        )
        .await
        .unwrap();
    let id = v.positionnements[0].id;
    // Sans date : rien à inscrire.
    assert!(ent.programme_cahier_seances(etab, prof.0, prof.1, id).await.is_err());
    ent.programme_reviser(
        etab,
        dir.0,
        dir.1,
        id,
        SaisiePositionnement {
            classe_id: Some(classe_id),
            jour: Some(jour),
            heure_debut: Some(h8),
            heure_fin: Some(h9),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let (creneau, seance) = (Uuid::new_v4(), Uuid::new_v4());
    sqlx::query(
        "INSERT INTO ent_edt_creneau (id, etablissement_id, classe, matiere_libelle, prof_user_id, jour_semaine, heure_debut, heure_fin)
         VALUES ($1,$2,$3,'Maths',$4,1,$5,$6)",
    )
    .bind(creneau)
    .bind(etab)
    .bind(&code)
    .bind(prof.0)
    .bind(h8)
    .bind(h9)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO ent_edt_seance (id, etablissement_id, annee_id, creneau_id, jour, classe_id, classe,
                prof_user_id, matiere_libelle, heure_debut, heure_fin)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,'Maths',$9,$10)",
    )
    .bind(seance)
    .bind(etab)
    .bind(annee.id)
    .bind(creneau)
    .bind(jour)
    .bind(classe_id)
    .bind(&code)
    .bind(prof.0)
    .bind(h8)
    .bind(h9)
    .execute(ent.pool_verif())
    .await
    .unwrap();
    assert!(ent.programme_cahier_seances(etab, parent.0, parent.1, id).await.is_err());
    let l = ent.programme_cahier_seances(etab, prof.0, prof.1, id).await.unwrap();
    assert!(l.iter().any(|s| s.seance_id == seance), "{l:?}");
    ent.programme_cahier_inscrire(etab, prof.0, prof.1, id, seance).await.unwrap();
    ent.programme_cahier_inscrire(etab, prof.0, prof.1, id, seance).await.unwrap();
    assert!(ent.programme_cahier_inscrire(etab, prof.0, prof.1, id, Uuid::new_v4()).await.is_err());
    let (contenu, version): (String, i32) =
        sqlx::query_as("SELECT contenu, version FROM ent_seance_contenu WHERE etablissement_id = $1 AND seance_id = $2")
            .bind(etab)
            .bind(seance)
            .fetch_one(ent.pool_verif())
            .await
            .unwrap();
    assert!(contenu.contains("Intervention : Écrans") && version == 1, "{contenu} v{version}");
    for sql in ["DELETE FROM ent_seance_contenu WHERE seance_id = $1", "DELETE FROM ent_edt_seance WHERE id = $1"] {
        sqlx::query(sql).bind(seance).execute(ent.pool_verif()).await.unwrap();
    }
    sqlx::query("DELETE FROM ent_edt_creneau WHERE id = $1").bind(creneau).execute(ent.pool_verif()).await.unwrap();
    nettoyer(&ent, etab).await;
}
