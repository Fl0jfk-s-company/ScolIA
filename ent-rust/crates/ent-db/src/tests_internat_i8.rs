//! Socle 41 (internat), palier I8 « Rentrée et installation » : règles testées contre la base locale de test (feature
//! `labo`) ; sans `ENT_DATABASE_URL`, elles sont ignorées en local (échec explicite en CI).
//!
//! **Aucun test ne dépend de l'heure réelle** (règle 33) : chaque commande reçoit son instant (juin à septembre 2026,
//! heure d'été de Paris, UTC + 2). Chaque test crée son propre établissement (banc d'I2 : six garçons logés depuis le
//! 5 janvier 2026, chambre A pleine, chambre B à moitié).
//!
//! | Règle / cas | Test(s) |
//! |---|---|
//! | INT-220 à INT-224, NI-44 à NI-48, DI-07 (POST seul, élève du 2, titulaire, capacité, déplacement, annulation, `.ics`) | `installation_*` |
//! | Configuration refusée si une réservation perdrait son créneau | `installation_reconfiguration_gardee` |
//! | INT-225, INT-108 (vœux lus du seul responsable, répartition déterministe, séparations, acceptation par chambre) | `repartition_*` |
//! | INT-226, CIT-43 (reconduction explicite), INT-229 (clôture, rejeu), INT-109 (capacité) | `reconduction_cloture_et_capacite` |
//! | Gardes SQL (suppression, ajout seul, TRUNCATE) | `gardes_sql_rentree` |
//! | Droits (professeur, famille sans qualité) | `droits_rentree` |

use super::tests_internat_i2::{alea, banc, eleve_fixe, est_interdit, refus_de, utc, Banc, CPE};
use super::tests_internat_i3::{parent, PARENT};
use super::tests_internat_i4::PROF;
use super::*;
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use domain_eleve::DomainError;
use ent_types::internat::ChambreSaisieDto;
use ent_types::internat_rentree::*;
use uuid::Uuid;

fn j(m: u32, d: u32) -> NaiveDate {
    NaiveDate::from_ymd_opt(2026, m, d).unwrap()
}

fn h(hh: u32, mm: u32) -> NaiveTime {
    NaiveTime::from_hms_opt(hh, mm, 0).unwrap()
}

/// Instant en heure d'été de Paris (UTC + 2).
fn paris(m: u32, d: u32, hh: u32) -> DateTime<Utc> {
    utc(2026, m, d, hh - 2, 0)
}

/// Retire du banc les chambres du semis de labo (chambre d'audit) : seules les chambres A et B du banc comptent.
async fn isoler(b: &Banc) {
    sqlx::query("UPDATE ent_internat_chambre SET actif = false WHERE etablissement_id = $1 AND id <> ALL($2)")
        .bind(b.etab)
        .bind(vec![b.chambre_a, b.chambre_b])
        .execute(b.ent.pool_verif())
        .await
        .unwrap();
}

/// Années 2025-2026 (fin le 4 juillet 2026) et 2026-2027 (rentrée le 1er septembre 2026).
async fn annees(b: &Banc) -> (Uuid, Uuid) {
    isoler(b).await;
    let (a, n) = (Uuid::new_v4(), Uuid::new_v4());
    for (id, debut, fin) in [
        (a, "2025-09-01", "2026-07-04"),
        (n, "2026-09-01", "2027-07-03"),
    ] {
        sqlx::query(
            "INSERT INTO ent_annee_scolaire (id, etablissement_id, libelle, date_debut, date_fin) \
             VALUES ($1,$2,$3,$4::date,$5::date)",
        )
        .bind(id)
        .bind(b.etab)
        .bind(format!("A{}", alea()))
        .bind(debut)
        .bind(fin)
        .execute(b.ent.pool_verif())
        .await
        .unwrap();
    }
    (a, n)
}

fn campagne(annee: Uuid) -> CampagneSaisieDto {
    CampagneSaisieDto {
        annee_id: annee,
        titre: "Installation à l'internat".into(),
        lieu: Some("Hall, bâtiment B".into()),
        duree_creneau_min: 30,
        familles_par_creneau: 2,
        ouverte_du: j(6, 1),
        ouverte_au: j(8, 29),
        jours: vec![InstallationJourDto {
            jour: j(8, 30),
            ouverture: h(14, 0),
            fermeture: h(16, 0),
        }],
        creneaux_fermes: vec![CreneauRefDto {
            jour: j(8, 30),
            debut: h(15, 30),
        }],
    }
}

fn resa(c: Uuid, eleve: Uuid, debut: NaiveTime) -> ReservationSaisieDto {
    ReservationSaisieDto {
        campagne_id: c,
        eleve_id: eleve,
        jour: j(8, 30),
        debut,
    }
}

async fn compte_evts(b: &Banc, t: &str) -> usize {
    b.evenements(t).await.len()
}

#[tokio::test]
async fn installation_cycle_reservation_deplacement_annulation_ics() {
    let Some(b) = banc().await else { return };
    let (_, annee) = annees(&b).await;
    let juin = paris(6, 15, 10);
    let c = b
        .ent
        .configurer_campagne_installation_a(b.etab, b.cpe, CPE, &campagne(annee))
        .await
        .unwrap();
    assert_eq!(c.jours.len(), 1);
    assert_eq!(c.creneaux_fermes.len(), 1);
    assert_eq!(compte_evts(&b, "internat.installation_configuree").await, 1);
    let cr = b
        .ent
        .creneaux_installation_a(b.etab, b.cpe, CPE, c.id, juin)
        .await
        .unwrap();
    // 14 h, 14 h 30, 15 h (15 h 30 fermé), deux places chacun.
    assert_eq!(
        cr.creneaux.iter().map(|x| x.debut).collect::<Vec<_>>(),
        vec![h(14, 0), h(14, 30), h(15, 0)]
    );
    assert!(cr.ouverte);

    let (p0, _) = parent(&b, b.a[0], false).await;
    let (p1, _) = parent(&b, b.a[1], false).await;
    let (p2, _) = parent(&b, b.a[2], false).await;
    let r0 = b
        .ent
        .reserver_installation_a(b.etab, p0, PARENT, &resa(c.id, b.a[0], h(14, 0)), juin)
        .await
        .unwrap();
    assert_eq!(
        (r0.statut.as_str(), r0.fin, r0.par_l_internat),
        ("confirmee", h(14, 30), false)
    );
    b.ent
        .reserver_installation_a(b.etab, p1, PARENT, &resa(c.id, b.a[1], h(14, 0)), juin)
        .await
        .unwrap();
    // Créneau complet (deux familles).
    let plein = b
        .ent
        .reserver_installation_a(b.etab, p2, PARENT, &resa(c.id, b.a[2], h(14, 0)), juin)
        .await;
    assert!(refus_de(&plein, "complet"));
    // Créneau fermé ou inventé.
    assert!(refus_de(
        &b.ent
            .reserver_installation_a(b.etab, p2, PARENT, &resa(c.id, b.a[2], h(15, 30)), juin)
            .await,
        "créneau inconnu"
    ));
    assert!(refus_de(
        &b.ent
            .reserver_installation_a(b.etab, p2, PARENT, &resa(c.id, b.a[2], h(14, 10)), juin)
            .await,
        "créneau inconnu"
    ));
    // Un parent ne réserve pas pour l'enfant d'un autre.
    assert!(est_interdit(
        &b.ent
            .reserver_installation_a(b.etab, p2, PARENT, &resa(c.id, b.a[0], h(15, 0)), juin)
            .await
    ));

    // Déplacement : l'ancienne est annulée et désigne la nouvelle, la place se libère.
    let r0b = b
        .ent
        .reserver_installation_a(b.etab, p0, PARENT, &resa(c.id, b.a[0], h(14, 30)), juin)
        .await
        .unwrap();
    assert_eq!(r0b.remplace_id, Some(r0.id));
    let (statut, remplacee): (String, Option<Uuid>) = sqlx::query_as(
        "SELECT statut, remplacee_par FROM ent_internat_installation_reservation WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(b.etab)
    .bind(r0.id)
    .fetch_one(b.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!((statut.as_str(), remplacee), ("annulee", Some(r0b.id)));
    b.ent
        .reserver_installation_a(b.etab, p2, PARENT, &resa(c.id, b.a[2], h(14, 0)), juin)
        .await
        .unwrap();

    // Vue famille : créneaux sans nom, sa réservation.
    let f = b
        .ent
        .installation_famille_a(b.etab, p0, PARENT, juin)
        .await
        .unwrap();
    assert_eq!(f.len(), 1);
    assert_eq!(f[0].eleve_id, b.a[0]);
    assert_eq!(f[0].reservation.as_ref().map(|r| r.debut), Some(h(14, 30)));
    let a14 = f[0]
        .creneaux
        .creneaux
        .iter()
        .find(|x| x.debut == h(14, 0))
        .unwrap();
    assert_eq!(a14.restantes, 0);
    let texte = serde_json::to_string(&f).unwrap();
    assert!(
        !texte.contains("Nuit"),
        "aucun nom de famille d'élève dans la vue famille : {texte}"
    );

    // .ics : heure UTC (Paris UTC + 2), rappel la veille, aucun nom.
    let ics = b
        .ent
        .ics_installation_a(b.etab, p0, PARENT, r0b.id, juin)
        .await
        .unwrap();
    assert!(
        ics.contains("DTSTART:20260830T123000Z") && ics.contains("DTEND:20260830T130000Z"),
        "{ics}"
    );
    assert!(ics.contains("TRIGGER:-P1D") && ics.contains("LOCATION:Hall\\, bâtiment B"));
    assert!(!ics.contains("Théo") && !ics.contains("Nuit"));
    // Un autre parent ne lit pas ce fichier (introuvable).
    let autre = b
        .ent
        .ics_installation_a(b.etab, p1, PARENT, r0b.id, juin)
        .await;
    assert!(matches!(
        autre,
        Err(EntDbError::Domain(DomainError::NotFound))
    ));

    // Annulation par la famille, puis refus d'une seconde annulation.
    let an = b
        .ent
        .annuler_installation_a(b.etab, p0, PARENT, r0b.id, juin)
        .await
        .unwrap();
    assert_eq!(an.statut, "annulee");
    assert!(refus_de(
        &b.ent
            .annuler_installation_a(b.etab, p0, PARENT, r0b.id, juin)
            .await,
        "déjà annulée"
    ));
    assert_eq!(compte_evts(&b, "internat.installation_annulee").await, 1);

    // Hors fenêtre : la famille ne réserve plus, l'internat peut le faire pour elle (famille sans compte).
    let tard = paris(8, 30, 9);
    assert!(refus_de(
        &b.ent
            .reserver_installation_a(b.etab, p0, PARENT, &resa(c.id, b.a[0], h(15, 0)), tard)
            .await,
        "pas ouverte"
    ));
    let pi = b
        .ent
        .reserver_installation_a(b.etab, b.cpe, CPE, &resa(c.id, b.a[0], h(15, 0)), tard)
        .await
        .unwrap();
    assert!(pi.par_l_internat);
    // Un créneau passé ne se réserve pas, même par l'internat.
    assert!(refus_de(
        &b.ent
            .reserver_installation_a(
                b.etab,
                b.cpe,
                CPE,
                &resa(c.id, b.a[3], h(15, 0)),
                paris(8, 31, 9)
            )
            .await,
        "passé"
    ));

    // Liste du responsable : noms, origine, parcours du déplacement.
    let l = b
        .ent
        .reservations_installation_a(b.etab, b.cpe, CPE, c.id)
        .await
        .unwrap();
    assert_eq!(l.len(), 5);
    assert!(l
        .iter()
        .any(|r| r.id == r0b.id && r.remplace_id == Some(r0.id)));
    assert!(l.iter().all(|r| r.nom.is_some()));
    assert_eq!(compte_evts(&b, "internat.installation_reservee").await, 5);

    // DI-07 : un élève qui n'est pas interne de l'année ne réserve pas.
    let externe = eleve_avec(&b, "Hugo", "M", "externe", "2nde A").await;
    let (pe, _) = parent(&b, externe, false).await;
    assert!(refus_de(
        &b.ent
            .reserver_installation_a(b.etab, pe, PARENT, &resa(c.id, externe, h(15, 0)), juin)
            .await,
        "pas inscrit interne"
    ));
    assert!(b
        .ent
        .installation_famille_a(b.etab, pe, PARENT, juin)
        .await
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn installation_reconfiguration_gardee() {
    let Some(b) = banc().await else { return };
    let (_, annee) = annees(&b).await;
    let juin = paris(6, 15, 10);
    let c = b
        .ent
        .configurer_campagne_installation_a(b.etab, b.cpe, CPE, &campagne(annee))
        .await
        .unwrap();
    let (p0, _) = parent(&b, b.a[0], false).await;
    let (p1, _) = parent(&b, b.a[1], false).await;
    b.ent
        .reserver_installation_a(b.etab, p0, PARENT, &resa(c.id, b.a[0], h(15, 0)), juin)
        .await
        .unwrap();
    b.ent
        .reserver_installation_a(b.etab, p1, PARENT, &resa(c.id, b.a[1], h(15, 0)), juin)
        .await
        .unwrap();
    // Fermer le créneau réservé : refusé.
    let mut s = campagne(annee);
    s.creneaux_fermes.push(CreneauRefDto {
        jour: j(8, 30),
        debut: h(15, 0),
    });
    assert!(refus_de(
        &b.ent
            .configurer_campagne_installation_a(b.etab, b.cpe, CPE, &s)
            .await,
        "créneau supprimé"
    ));
    // Capacité sous les réservations : refusée.
    let mut s = campagne(annee);
    s.familles_par_creneau = 1;
    assert!(refus_de(
        &b.ent
            .configurer_campagne_installation_a(b.etab, b.cpe, CPE, &s)
            .await,
        "nouvelle capacité"
    ));
    // Saisies incohérentes.
    let mut s = campagne(annee);
    s.ouverte_au = j(9, 15);
    assert!(refus_de(
        &b.ent
            .configurer_campagne_installation_a(b.etab, b.cpe, CPE, &s)
            .await,
        "dernier jour"
    ));
    let mut s = campagne(annee);
    s.jours[0].fermeture = h(13, 0);
    assert!(refus_de(
        &b.ent
            .configurer_campagne_installation_a(b.etab, b.cpe, CPE, &s)
            .await,
        "fermeture"
    ));
    // Changer le titre et ajouter un jour : accepté, une seule campagne par année.
    let mut s = campagne(annee);
    s.titre = "Installation de rentrée".into();
    s.jours.push(InstallationJourDto {
        jour: j(8, 31),
        ouverture: h(17, 0),
        fermeture: h(19, 0),
    });
    let c2 = b
        .ent
        .configurer_campagne_installation_a(b.etab, b.cpe, CPE, &s)
        .await
        .unwrap();
    assert_eq!(
        (c2.id, c2.jours.len(), c2.reservations_confirmees),
        (c.id, 2, 2)
    );
    assert_eq!(
        b.ent
            .campagne_installation_a(b.etab, b.cpe, CPE, annee)
            .await
            .unwrap()
            .unwrap()
            .titre,
        "Installation de rentrée"
    );
}

/// Élève créé par la commande du socle 2 (régime daté depuis le 1er septembre 2025, sans affectation).
async fn eleve_avec(b: &Banc, prenom: &str, sexe: &str, regime: &str, classe: &str) -> Uuid {
    if sexe == "M" && regime == "interne" {
        let e = eleve_fixe(&b.ent, b.etab, prenom).await;
        sqlx::query("UPDATE ent_eleve SET classe = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(b.etab)
            .bind(e)
            .bind(classe)
            .execute(b.ent.pool_verif())
            .await
            .unwrap();
        return e;
    }
    b.ent
        .create_eleve(domain_eleve::CreateEleve {
            etablissement_id: b.etab,
            nom: format!("Nuit{}", alea()),
            prenom: prenom.into(),
            ine: None,
            sexe: Some(sexe.into()),
            date_naissance: NaiveDate::from_ymd_opt(2010, 3, 14),
            numero_badge: None,
            redoublant: false,
            classe: Some(classe.into()),
            regime: Some(regime.into()),
            mef: None,
            site: None,
            date_entree: NaiveDate::from_ymd_opt(2025, 9, 1),
            date_sortie: None,
            motif_sortie: None,
            actor_user_id: None,
        })
        .await
        .unwrap()
        .id
}

/// Nouvel interne (sans affectation).
async fn nouvel_interne(b: &Banc, prenom: &str, classe: &str, sexe: &str) -> Uuid {
    if sexe == "M" {
        return eleve_avec(b, prenom, "M", "interne", classe).await;
    }
    eleve_avec(b, prenom, sexe, "interne", classe).await
}

/// Troisième chambre de garçons, deux lits, en zone A.
async fn chambre_c(b: &Banc) -> Uuid {
    b.ent
        .creer_chambre_etendue_for_actor(
            b.etab,
            b.cpe,
            CPE,
            &ChambreSaisieDto {
                zone_id: Some(b.zone_a),
                batiment: "B".into(),
                etage: 1,
                code: format!("ZC{}", alea()),
                capacite: 2,
                public: "garcons".into(),
                accessible_pmr: false,
                douche: false,
                lavabo: false,
                bureau: false,
                notes_entretien: None,
            },
        )
        .await
        .unwrap()
        .id
}

#[tokio::test]
async fn repartition_voeux_separations_et_acceptation_par_chambre() {
    let Some(b) = banc().await else { return };
    let (_, annee) = annees(&b).await;
    let ch_c = chambre_c(&b).await;
    let n1 = nouvel_interne(&b, "Lou", "2nde A", "M").await;
    let n2 = nouvel_interne(&b, "Malo", "2nde A", "M").await;
    let n3 = nouvel_interne(&b, "Sacha", "1re B", "M").await;
    let n4 = nouvel_interne(&b, "Yanis", "1re B", "M").await;
    let fille = nouvel_interne(&b, "Inès", "2nde A", "F").await;
    let juin = paris(6, 15, 10);

    // Vœux : n1 et n2 se demandent ; n3 demande n4 sans retour. Lus du seul responsable.
    for (e, avec) in [(n1, vec![n2]), (n2, vec![n1, n3]), (n3, vec![n4])] {
        b.ent
            .saisir_voeux_cohabitation_a(
                b.etab,
                b.cpe,
                CPE,
                &VoeuxSaisieDto {
                    annee_id: annee,
                    eleve_id: e,
                    avec,
                },
                juin,
            )
            .await
            .unwrap();
    }
    let v = b
        .ent
        .voeux_cohabitation_a(b.etab, b.cpe, CPE, annee)
        .await
        .unwrap();
    assert_eq!(v.len(), 4);
    assert!(v
        .iter()
        .any(|x| x.eleve_id == n1 && x.avec_eleve_id == n2 && x.mutuel));
    assert!(v.iter().any(|x| x.eleve_id == n3 && !x.mutuel));
    assert!(est_interdit(
        &b.ent
            .voeux_cohabitation_a(b.etab, b.prof, PROF, annee)
            .await
    ));
    // Garde-fous des vœux.
    let trop = VoeuxSaisieDto {
        annee_id: annee,
        eleve_id: n4,
        avec: vec![n1, n2, n3, fille],
    };
    assert!(refus_de(
        &b.ent
            .saisir_voeux_cohabitation_a(b.etab, b.cpe, CPE, &trop, juin)
            .await,
        "trois"
    ));
    let soi = VoeuxSaisieDto {
        annee_id: annee,
        eleve_id: n4,
        avec: vec![n4],
    };
    assert!(refus_de(
        &b.ent
            .saisir_voeux_cohabitation_a(b.etab, b.cpe, CPE, &soi, juin)
            .await,
        "lui-même"
    ));
    // Une nouvelle saisie remplace les vœux actifs (retrait daté, jamais supprimés).
    b.ent
        .saisir_voeux_cohabitation_a(
            b.etab,
            b.cpe,
            CPE,
            &VoeuxSaisieDto {
                annee_id: annee,
                eleve_id: n2,
                avec: vec![n1],
            },
            juin,
        )
        .await
        .unwrap();
    let retires: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_internat_voeu_cohabitation WHERE etablissement_id = $1 AND retire_le IS NOT NULL",
    )
    .bind(b.etab)
    .fetch_one(b.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(retires, 2);

    // Séparation demandée entre n3 et n4.
    let sep = b
        .ent
        .demander_separation_a(
            b.etab,
            b.cpe,
            CPE,
            &SeparationSaisieDto {
                annee_id: annee,
                eleve_a_id: n4,
                eleve_b_id: n3,
            },
        )
        .await
        .unwrap();
    assert_eq!(
        b.ent
            .separations_rentree_a(b.etab, b.cpe, CPE, annee)
            .await
            .unwrap()
            .len(),
        1
    );

    let demande = RepartitionDemandeDto {
        annee_id: annee,
        besoin_accessibilite: vec![],
    };
    let p = b
        .ent
        .repartition_proposee_a(b.etab, b.cpe, CPE, &demande)
        .await
        .unwrap();
    assert_eq!(p.rentree, j(9, 1));
    let chambre_de = |e: Uuid| {
        p.chambres
            .iter()
            .find(|c| c.places.iter().any(|x| x.eleve_id == e))
            .map(|c| c.chambre_id)
    };
    // La paire mutuelle loge ensemble, dans la chambre B déjà entamée (deux anciens).
    assert_eq!(chambre_de(n1), Some(b.chambre_b));
    assert_eq!(chambre_de(n2), Some(b.chambre_b));
    assert_eq!((p.voeux_mutuels, p.voeux_mutuels_satisfaits), (1, 1));
    // n3 et n4 ne partagent jamais de chambre : l'un en C, l'autre sans place (capacité épuisée).
    // (Même niveau : l'ordre entre eux suit l'identifiant, déterministe.)
    let (loge, sans) = if chambre_de(n3).is_some() {
        (n3, n4)
    } else {
        (n4, n3)
    };
    assert_eq!(chambre_de(loge), Some(ch_c));
    assert_eq!(chambre_de(sans), None);
    assert!(p
        .non_places
        .iter()
        .any(|x| x.eleve_id == sans && x.raison == "capacite_epuisee"));
    // Aucune chambre de filles : raison explicite.
    assert!(p
        .non_places
        .iter()
        .any(|x| x.eleve_id == fille && x.raison == "aucune_chambre_compatible"));
    // Déterministe : même entrée, même proposition.
    assert_eq!(
        b.ent
            .repartition_proposee_a(b.etab, b.cpe, CPE, &demande)
            .await
            .unwrap(),
        p
    );

    // Accepter la chambre B : deux affectations à la rentrée, motif `rentree`.
    let cb = p
        .chambres
        .iter()
        .find(|c| c.chambre_id == b.chambre_b)
        .unwrap();
    let places: Vec<PlaceAccepteeDto> = cb
        .places
        .iter()
        .map(|x| PlaceAccepteeDto {
            eleve_id: x.eleve_id,
            lit_id: x.lit_id,
            besoin_accessibilite: false,
        })
        .collect();
    let ok = b
        .ent
        .accepter_chambre_repartition_a(
            b.etab,
            b.cpe,
            CPE,
            b.chambre_b,
            &AcceptationChambreDto {
                annee_id: annee,
                places: places.clone(),
            },
            juin,
        )
        .await
        .unwrap();
    assert_eq!(ok.len(), 2);
    // Contre-revue M2 : après la rentrée, plus d'acceptation (elle daterait l'affectation du 1er septembre).
    assert!(refus_de(
        &b.ent
            .accepter_chambre_repartition_a(
                b.etab,
                b.cpe,
                CPE,
                b.chambre_b,
                &AcceptationChambreDto {
                    annee_id: annee,
                    places,
                },
                paris(9, 10, 10),
            )
            .await,
        "rentrée de cette année est passée"
    ));
    assert!(ok.iter().all(|a| a.debut == j(9, 1)));
    let motifs: Vec<String> = sqlx::query_scalar(
        "SELECT motif_code FROM ent_internat_affectation WHERE etablissement_id = $1 AND debut = '2026-09-01'",
    )
    .bind(b.etab)
    .fetch_all(b.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(motifs, vec!["rentree".to_string(), "rentree".to_string()]);

    // Séparation revérifiée à l'acceptation : n3 et n4 ensemble en C, refusé (rien n'est écrit).
    let lits = b
        .ent
        .lister_lits_internat_for_actor(b.etab, b.cpe, CPE, ch_c)
        .await
        .unwrap();
    let ensemble = AcceptationChambreDto {
        annee_id: annee,
        places: vec![
            PlaceAccepteeDto {
                eleve_id: n3,
                lit_id: lits[0].id,
                besoin_accessibilite: false,
            },
            PlaceAccepteeDto {
                eleve_id: n4,
                lit_id: lits[1].id,
                besoin_accessibilite: false,
            },
        ],
    };
    assert!(refus_de(
        &b.ent
            .accepter_chambre_repartition_a(b.etab, b.cpe, CPE, ch_c, &ensemble, juin)
            .await,
        "séparation"
    ));
    // La séparation retirée, la même acceptation passe.
    b.ent
        .retirer_separation_a(b.etab, b.cpe, CPE, sep.id, juin)
        .await
        .unwrap();
    assert_eq!(
        b.ent
            .accepter_chambre_repartition_a(b.etab, b.cpe, CPE, ch_c, &ensemble, juin)
            .await
            .unwrap()
            .len(),
        2
    );
    // Public de la chambre revérifié : la fille dans une chambre de garçons, refusée.
    let lits_a = b
        .ent
        .lister_lits_internat_for_actor(b.etab, b.cpe, CPE, b.chambre_a)
        .await
        .unwrap();
    let fille_g = AcceptationChambreDto {
        annee_id: annee,
        places: vec![PlaceAccepteeDto {
            eleve_id: fille,
            lit_id: lits_a[0].id,
            besoin_accessibilite: false,
        }],
    };
    assert!(b
        .ent
        .accepter_chambre_repartition_a(b.etab, b.cpe, CPE, b.chambre_a, &fille_g, juin)
        .await
        .is_err());

    // Tableau de rentrée : neuf internes (six anciens, quatre nouveaux garçons logés sur cinq nouveaux… moins la fille).
    let t = b
        .ent
        .tableau_rentree_a(b.etab, b.cpe, CPE, annee)
        .await
        .unwrap();
    assert_eq!(t.internes, 11);
    assert_eq!(
        (t.loges, t.a_reconduire),
        (4, 6),
        "quatre nouveaux acceptés ; six anciens encore ouverts, à reconduire (M5) ; la fille sans lit"
    );
    assert!(t
        .lignes
        .iter()
        .any(|l| l.eleve_id == b.a[0] && l.reinscrit && l.a_reconduire));
    assert!(t
        .lignes
        .iter()
        .any(|l| l.eleve_id == n1 && !l.reinscrit && l.voeux == 1));
}

#[tokio::test]
async fn reconduction_cloture_et_capacite() {
    let Some(b) = banc().await else { return };
    let (courante, annee) = annees(&b).await;
    let aout = paris(8, 20, 10);
    // Avant la clôture : les six anciens, encore ouverts, sont à reconduire, leur lit libre (le leur).
    let r = b
        .ent
        .reconductibles_a(b.etab, b.cpe, CPE, annee)
        .await
        .unwrap();
    assert_eq!(r.len(), 6);
    assert!(r.iter().all(|x| x.lit_libre && x.lit_id.is_some()));
    // CIT-43 : jamais tacite.
    let sans = ReconductionSaisieDto {
        annee_id: annee,
        eleve_id: b.a[0],
        confirmer: false,
        besoin_accessibilite: false,
    };
    assert!(refus_de(
        &b.ent
            .reconduire_affectation_a(b.etab, b.cpe, CPE, &sans, aout)
            .await,
        "confirmer"
    ));
    let avec = ReconductionSaisieDto {
        confirmer: true,
        ..sans
    };
    let a0 = b
        .ent
        .reconduire_affectation_a(b.etab, b.cpe, CPE, &avec, aout)
        .await
        .unwrap();
    assert_eq!((a0.chambre_id, a0.debut), (b.chambre_a, j(9, 1)));
    let fins: Vec<(NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
        "SELECT debut, fin FROM ent_internat_affectation WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY debut",
    )
    .bind(b.etab)
    .bind(b.a[0])
    .fetch_all(b.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        fins,
        vec![(j(1, 5), Some(j(8, 31))), (j(9, 1), None)],
        "close la veille, reconduite le jour de la rentrée"
    );
    let lit_avant = r.iter().find(|x| x.eleve_id == b.a[0]).unwrap().lit_id;
    assert_eq!(a0.lit_id, lit_avant, "même lit");
    // Plus à reconduire.
    assert_eq!(
        b.ent
            .reconductibles_a(b.etab, b.cpe, CPE, annee)
            .await
            .unwrap()
            .len(),
        5
    );

    // Clôture de 2025-2026 (dès juin) : les cinq affectations ouvertes prennent fin le 4 juillet ; celle de la rentrée
    // n'est pas touchée.
    let juin = paris(6, 20, 10);
    let sans = ClotureSaisieDto {
        annee_id: courante,
        confirmer: false,
    };
    assert!(refus_de(
        &b.ent
            .clore_annee_internat_a(b.etab, b.cpe, CPE, &sans, juin)
            .await,
        "confirmer"
    ));
    // Contre-revue E1 : ni après la rentrée suivante (elle libérerait des lits occupés), ni une année pas commencée.
    for (annee_id, quand, motif) in [
        (courante, paris(10, 15, 10), "l'année suivante a commencé"),
        (annee, juin, "n'a pas commencé"),
    ] {
        assert!(refus_de(
            &b.ent
                .clore_annee_internat_a(
                    b.etab,
                    b.cpe,
                    CPE,
                    &ClotureSaisieDto {
                        annee_id,
                        confirmer: true,
                    },
                    quand,
                )
                .await,
            motif
        ));
    }
    assert!(b.evenements("internat.annee_close").await.is_empty());
    let c = b
        .ent
        .clore_annee_internat_a(
            b.etab,
            b.cpe,
            CPE,
            &ClotureSaisieDto {
                annee_id: courante,
                confirmer: true,
            },
            juin,
        )
        .await
        .unwrap();
    assert_eq!(
        (
            c.fin,
            c.affectations_closes,
            c.sejours_resynchronises,
            c.deja_close
        ),
        (j(7, 4), 5, 5, false)
    );
    let ouvertes: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_internat_affectation WHERE etablissement_id = $1 AND fin IS NULL AND eleve_id = ANY($2)",
    )
    .bind(b.etab)
    .bind(b.a.iter().chain(b.b.iter()).copied().collect::<Vec<_>>())
    .fetch_one(b.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(
        ouvertes, 1,
        "seule l'affectation de la rentrée reste ouverte"
    );
    assert_eq!(b.evenements("internat.annee_close").await.len(), 1);
    // Rejeu : la clôture existante, sans effet.
    let bis = b
        .ent
        .clore_annee_internat_a(
            b.etab,
            b.cpe,
            CPE,
            &ClotureSaisieDto {
                annee_id: courante,
                confirmer: true,
            },
            juin,
        )
        .await
        .unwrap();
    assert!(bis.deja_close);
    assert_eq!(b.evenements("internat.annee_close").await.len(), 1);

    // Après la clôture : toujours reconductibles (lit libre à la rentrée), reconduction sans fermeture.
    let r2 = b
        .ent
        .reconductibles_a(b.etab, b.cpe, CPE, annee)
        .await
        .unwrap();
    assert_eq!(r2.len(), 5);
    assert!(r2.iter().all(|x| x.lit_libre));
    let a1 = b
        .ent
        .reconduire_affectation_a(
            b.etab,
            b.cpe,
            CPE,
            &ReconductionSaisieDto {
                annee_id: annee,
                eleve_id: b.a[1],
                confirmer: true,
                besoin_accessibilite: false,
            },
            aout,
        )
        .await
        .unwrap();
    assert_eq!(a1.debut, j(9, 1));
    // Contre-revue E2 : la séparation a[1] / a[2] (anciens voisins de la chambre A) vaut aussi pour la reconduction.
    b.ent
        .demander_separation_a(
            b.etab,
            b.cpe,
            CPE,
            &SeparationSaisieDto {
                annee_id: annee,
                eleve_a_id: b.a[1],
                eleve_b_id: b.a[2],
            },
        )
        .await
        .unwrap();
    let a2 = ReconductionSaisieDto {
        annee_id: annee,
        eleve_id: b.a[2],
        confirmer: true,
        besoin_accessibilite: false,
    };
    assert!(refus_de(
        &b.ent
            .reconduire_affectation_a(b.etab, b.cpe, CPE, &a2, aout)
            .await,
        "séparation"
    ));
    let n_a2: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_internat_affectation WHERE etablissement_id = $1 AND eleve_id = $2 AND debut >= '2026-09-01'",
    )
    .bind(b.etab)
    .bind(b.a[2])
    .fetch_one(b.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(n_a2, 0, "rien n'est écrit");
    // Contre-revue M2 : après la rentrée, plus de reconduction (elle réécrirait l'histoire des chambres).
    assert!(refus_de(
        &b.ent
            .reconduire_affectation_a(
                b.etab,
                b.cpe,
                CPE,
                &ReconductionSaisieDto {
                    eleve_id: b.a[3],
                    ..a2
                },
                paris(9, 10, 10),
            )
            .await,
        "rentrée de cette année est passée"
    ));

    // Capacité à la rentrée : huit lits de garçons (A : 4, B : 4), deux occupés.
    let cap = b
        .ent
        .capacite_internat_a(b.etab, b.cpe, CPE, j(9, 1))
        .await
        .unwrap();
    let g = cap.unites.iter().find(|u| u.unite == "garcons").unwrap();
    assert_eq!((g.lits_actifs, g.lits_occupes, g.lits_libres), (8, 2, 6));
    let f = cap.unites.iter().find(|u| u.unite == "filles").unwrap();
    assert_eq!(f.lits_actifs, 0);
    // Contre-revue M1 : une affectation héritée sans lit occupe une place, comme pour la répartition.
    let sans_lit = eleve_fixe(&b.ent, b.etab, "Sacha").await;
    sqlx::query(
        "INSERT INTO ent_internat_affectation (id, etablissement_id, eleve_id, chambre_id, debut, created_by_user_id) \
         VALUES ($1, $2, $3, $4, '2026-09-01', $5)",
    )
    .bind(Uuid::new_v4())
    .bind(b.etab)
    .bind(sans_lit)
    .bind(b.chambre_b)
    .bind(b.cpe)
    .execute(b.ent.pool_verif())
    .await
    .unwrap();
    let g2 = b
        .ent
        .capacite_internat_a(b.etab, b.cpe, CPE, j(9, 1))
        .await
        .unwrap()
        .unites
        .into_iter()
        .find(|u| u.unite == "garcons")
        .unwrap();
    assert_eq!((g2.lits_occupes, g2.lits_libres), (3, 5));
    // En juin, tout le monde est encore logé jusqu'au 4 juillet.
    let cap_juin = b
        .ent
        .capacite_internat_a(b.etab, b.cpe, CPE, j(6, 20))
        .await
        .unwrap();
    assert_eq!(
        cap_juin
            .unites
            .iter()
            .find(|u| u.unite == "garcons")
            .unwrap()
            .lits_occupes,
        6
    );
    // Un élève sans lit de l'année précédente n'a rien à reconduire.
    let nouveau = eleve_fixe(&b.ent, b.etab, "Nils").await;
    let rien = ReconductionSaisieDto {
        annee_id: annee,
        eleve_id: nouveau,
        confirmer: true,
        besoin_accessibilite: false,
    };
    assert!(refus_de(
        &b.ent
            .reconduire_affectation_a(b.etab, b.cpe, CPE, &rien, aout)
            .await,
        "aucun lit"
    ));
}

#[tokio::test]
async fn gardes_sql_rentree() {
    let Some(b) = banc().await else { return };
    let (courante, annee) = annees(&b).await;
    let juin = paris(6, 15, 10);
    let c = b
        .ent
        .configurer_campagne_installation_a(b.etab, b.cpe, CPE, &campagne(annee))
        .await
        .unwrap();
    let (p0, _) = parent(&b, b.a[0], false).await;
    let r = b
        .ent
        .reserver_installation_a(b.etab, p0, PARENT, &resa(c.id, b.a[0], h(14, 0)), juin)
        .await
        .unwrap();
    b.ent
        .clore_annee_internat_a(
            b.etab,
            b.cpe,
            CPE,
            &ClotureSaisieDto {
                annee_id: courante,
                confirmer: true,
            },
            juin,
        )
        .await
        .unwrap();
    let pool = b.ent.pool_verif();
    for sql in [
        format!("DELETE FROM ent_internat_installation_reservation WHERE id = '{}'", r.id),
        format!("DELETE FROM ent_internat_installation_campagne WHERE id = '{}'", c.id),
        format!("UPDATE ent_internat_cloture_annee SET affectations_closes = 0 WHERE etablissement_id = '{}'", b.etab),
        format!("DELETE FROM ent_internat_cloture_annee WHERE etablissement_id = '{}'", b.etab),
        "TRUNCATE ent_internat_installation_reservation".to_string(),
        "TRUNCATE ent_internat_voeu_cohabitation".to_string(),
    ] {
        assert!(sqlx::query(&sql).execute(pool).await.is_err(), "refusé : {sql}");
    }
    // Deux réservations confirmées pour le même élève : impossible en base.
    let doublon = sqlx::query(
        "INSERT INTO ent_internat_installation_reservation (id, etablissement_id, campagne_id, eleve_id, jour, debut, \
                par_user_id, par_l_internat, statut) VALUES ($1,$2,$3,$4,'2026-08-30','15:00',$5,false,'confirmee')",
    )
    .bind(Uuid::new_v4())
    .bind(b.etab)
    .bind(c.id)
    .bind(b.a[0])
    .bind(p0)
    .execute(pool)
    .await;
    assert!(doublon.is_err());
}

#[tokio::test]
async fn droits_rentree() {
    let Some(b) = banc().await else { return };
    let (courante, annee) = annees(&b).await;
    assert!(est_interdit(
        &b.ent
            .configurer_campagne_installation_a(b.etab, b.prof, PROF, &campagne(annee))
            .await
    ));
    let demande = RepartitionDemandeDto {
        annee_id: annee,
        besoin_accessibilite: vec![],
    };
    assert!(est_interdit(
        &b.ent
            .repartition_proposee_a(b.etab, b.prof, PROF, &demande)
            .await
    ));
    assert!(est_interdit(
        &b.ent
            .clore_annee_internat_a(
                b.etab,
                b.prof,
                PROF,
                &ClotureSaisieDto {
                    annee_id: courante,
                    confirmer: true
                },
                paris(6, 15, 10)
            )
            .await
    ));
    assert!(est_interdit(
        &b.ent.reconductibles_a(b.etab, b.prof, PROF, annee).await
    ));
    assert!(est_interdit(
        &b.ent
            .capacite_internat_a(b.etab, b.prof, PROF, j(9, 1))
            .await
    ));
    // Un parent n'a aucune vue du personnel.
    let (p0, _) = parent(&b, b.a[0], false).await;
    assert!(est_interdit(
        &b.ent.tableau_rentree_a(b.etab, p0, PARENT, annee).await
    ));
    assert!(est_interdit(
        &b.ent.voeux_cohabitation_a(b.etab, p0, PARENT, annee).await
    ));
    // Un professeur n'a pas de vue famille.
    assert!(est_interdit(
        &b.ent
            .installation_famille_a(b.etab, b.prof, PROF, paris(6, 15, 10))
            .await
    ));
    // Année d'un autre établissement : inconnue ici.
    assert!(refus_de(
        &b.ent
            .tableau_rentree_a(b.etab, b.cpe, CPE, Uuid::new_v4())
            .await,
        "année scolaire inconnue"
    ));
}

#[tokio::test]
async fn voeux_saisis_par_la_famille_limites_aux_camarades_de_classe() {
    let Some(b) = banc().await else { return };
    let (_, annee) = annees(&b).await;
    let n1 = nouvel_interne(&b, "Lou", "2nde A", "M").await;
    let n2 = nouvel_interne(&b, "Malo", "2nde A", "M").await;
    let n3 = nouvel_interne(&b, "Sacha", "1re B", "M").await;
    let juin = paris(6, 15, 10);
    let (p1, _) = parent(&b, n1, false).await;
    let (p3, _) = parent(&b, n3, false).await;

    // La famille voit les camarades de classe internes (prénom et nom), pas ceux d'une autre classe.
    let vue = b
        .ent
        .voeux_famille_a(b.etab, p1, PARENT, Some(annee), n1, juin)
        .await
        .unwrap();
    assert!(vue.camarades.iter().any(|c| c.eleve_id == n2));
    assert!(!vue
        .camarades
        .iter()
        .any(|c| c.eleve_id == n3 || c.eleve_id == n1));
    let saisie = |avec: Vec<Uuid>| VoeuxSaisieDto {
        annee_id: annee,
        eleve_id: n1,
        avec,
    };
    let r = b
        .ent
        .saisir_voeux_famille_a(b.etab, p1, PARENT, &saisie(vec![n2]), juin)
        .await
        .unwrap();
    assert_eq!(r.choisis, vec![n2]);
    // Un élève d'une autre classe est refusé.
    assert!(b
        .ent
        .saisir_voeux_famille_a(b.etab, p1, PARENT, &saisie(vec![n3]), juin)
        .await
        .is_err());
    // Le parent d'un autre enfant et le personnel n'écrivent pas ici.
    assert!(est_interdit(
        &b.ent
            .saisir_voeux_famille_a(b.etab, p3, PARENT, &saisie(vec![n2]), juin)
            .await
    ));
    assert!(est_interdit(
        &b.ent
            .saisir_voeux_famille_a(b.etab, b.cpe, CPE, &saisie(vec![n2]), juin)
            .await
    ));
}

#[tokio::test]
async fn annees_de_voeux_de_la_famille_par_enfant_interne() {
    let Some(b) = banc().await else { return };
    let (_, annee) = annees(&b).await;
    let n1 = nouvel_interne(&b, "Lou", "2nde A", "M").await;
    let n3 = nouvel_interne(&b, "Sacha", "1re B", "M").await;
    let juin = paris(6, 15, 10);
    let (p1, _) = parent(&b, n1, false).await;

    // Le parent voit l'année de la rentrée pour son enfant interne, et seulement lui (l'année échue est écartée).
    let l = b
        .ent
        .voeux_annees_famille_a(b.etab, p1, PARENT, juin)
        .await
        .unwrap();
    assert!(l.iter().all(|v| v.eleve_id == n1));
    let v = l
        .iter()
        .find(|v| v.annee_id == annee)
        .expect("année de la rentrée");
    assert_eq!(v.prenom, "Lou");
    assert_eq!(v.rentree.to_string(), "2026-09-01");
    assert!(!l.iter().any(|v| v.eleve_id == n3));
    // Une fois la rentrée passée, l'année commencée n'est plus proposée aux vœux.
    let apres = b
        .ent
        .voeux_annees_famille_a(b.etab, p1, PARENT, paris(10, 15, 10))
        .await
        .unwrap();
    assert!(!apres.iter().any(|v| v.annee_id == annee));
    // L'identifiant servi ouvre bien la vue des vœux.
    assert!(b
        .ent
        .voeux_famille_a(b.etab, p1, PARENT, Some(v.annee_id), v.eleve_id, juin)
        .await
        .is_ok());
    // Le personnel n'a pas de vue famille.
    assert!(est_interdit(
        &b.ent.voeux_annees_famille_a(b.etab, b.cpe, CPE, juin).await
    ));
}
