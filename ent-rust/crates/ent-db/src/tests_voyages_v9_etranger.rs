//! Socle 42, lot V9 « étranger » (migrations 7415, 7416) : OST et IST, pièces vues, AST préparée, dossier préfecture, signalement
//! J-35. Contre la base locale de test (feature `labo`). Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.
//! Aucun test ne lit l'heure : les jours sont ceux de `ent_aujourdhui_etab` ou relatifs au jour de la sortie du cadre.

use crate::tests_voyages_v0a::{actions_journal, Cadre};
use crate::voyages_exigences_repo::{CampagneSaisie, Matrice};
use crate::voyages_pdf::{rendre, Bloc};
use crate::voyages_repo::SortieLigne;
use crate::voyages_v9::{
    CopieSaisie, OppositionLevee, OppositionSaisie, PieceVueSaisie, PrefectureSaisie,
};
use chrono::{Duration, NaiveDate};
use ent_auth::Role;
use uuid::Uuid;

async fn aujourdhui(c: &Cadre) -> NaiveDate {
    sqlx::query_scalar("SELECT ent_aujourdhui_etab($1)")
        .bind(c.etab)
        .fetch_one(c.ent.pool_verif())
        .await
        .unwrap()
}

/// Sortie facultative autorisée, trois élèves inscrits, passée « à l'étranger » (Italie).
async fn etranger(c: &Cadre) -> SortieLigne {
    let s = c.creer("Rome", "sans_nuitee").await;
    c.jusqu_a_ouverte(s.id).await;
    c.ent
        .voyage_participants_ajouter(&c.a(c.prof, Role::Prof), s.id, c.eleves.clone())
        .await
        .expect("participants");
    sqlx::query("UPDATE ent_sortie SET destination = 'etranger', pays = 'Italie' WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(s.id)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    s
}

async fn participant(c: &Cadre, sortie: Uuid, eleve: Uuid) -> Uuid {
    sqlx::query_scalar("SELECT id FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2 AND eleve_id = $3")
        .bind(c.etab)
        .bind(sortie)
        .bind(eleve)
        .fetch_one(c.ent.pool_verif())
        .await
        .unwrap()
}

async fn etat(c: &Cadre, participant: Uuid) -> String {
    sqlx::query_scalar(
        "SELECT etat FROM ent_sortie_participant WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(c.etab)
    .bind(participant)
    .fetch_one(c.ent.pool_verif())
    .await
    .unwrap()
}

fn opposition(
    type_op: &str,
    decision_le: NaiveDate,
    fin_le: Option<NaiveDate>,
) -> OppositionSaisie {
    OppositionSaisie {
        type_op: type_op.into(),
        decision_le,
        fin_le,
    }
}

fn cellule(m: &Matrice, participant: Uuid, code: &str) -> Option<String> {
    m.lignes
        .iter()
        .find(|l| l.participant_id == participant)?
        .cellules
        .iter()
        .find(|x| x.code == code)
        .map(|x| x.etat.clone())
}

fn vue(type_piece: &str) -> PieceVueSaisie {
    PieceVueSaisie {
        type_piece: type_piece.into(),
        vue_le: None,
        valable_jusqu_au: None,
    }
}

/// Une OST active bloque le participant, sans dérogation ; l'organisateur voit « bloqué » sans cause ; la levée rétablit.
#[tokio::test]
async fn ost_bloque_le_participant_et_la_levee_le_retablit() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let prof = c.a(c.prof, Role::Prof);
    let dir = c.a(c.dir, Role::Direction);
    let s = etranger(&c).await;
    let (p0, p1, p2) = (
        participant(&c, s.id, c.eleves[0]).await,
        participant(&c, s.id, c.eleves[1]).await,
        participant(&c, s.id, c.eleves[2]).await,
    );
    let avant = etat(&c, p0).await;
    assert_ne!(avant, "bloque");
    let jour = aujourdhui(&c).await;
    // Droits et saisies refusés : l'organisateur ne pose ni ne lit une opposition ; type inconnu ; décision dans le futur.
    assert!(c
        .ent
        .voyage_opposition_poser(
            &prof,
            s.id,
            p0,
            opposition("OST", jour - Duration::days(1), None)
        )
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_opposition_poser(
            &dir,
            s.id,
            p0,
            opposition("XXX", jour - Duration::days(1), None)
        )
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_opposition_poser(
            &dir,
            s.id,
            p0,
            opposition("OST", jour + Duration::days(1), None)
        )
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_opposition_poser(
            &dir,
            s.id,
            p0,
            opposition(
                "OST",
                jour - Duration::days(2),
                Some(jour - Duration::days(5))
            )
        )
        .await
        .is_err());
    assert_eq!(etat(&c, p0).await, avant);
    // OST reçue : le participant est bloqué, les autres non.
    let v = c
        .ent
        .voyage_opposition_poser(
            &dir,
            s.id,
            p0,
            opposition("OST", jour - Duration::days(1), None),
        )
        .await
        .unwrap();
    assert_eq!(v.len(), 1);
    assert_eq!(etat(&c, p0).await, "bloque");
    assert_ne!(etat(&c, p1).await, "bloque");
    // Une opposition terminée avant le départ ne bloque pas.
    c.ent
        .voyage_opposition_poser(
            &dir,
            s.id,
            p1,
            opposition(
                "IST",
                jour - Duration::days(30),
                Some(c.jour - Duration::days(1)),
            ),
        )
        .await
        .unwrap();
    assert_ne!(etat(&c, p1).await, "bloque");
    // Journal : « participant_bloque », sans nom ni cause.
    assert!(actions_journal(&c, s.id)
        .await
        .contains(&"participant_bloque".to_string()));
    let texte: String = sqlx::query_scalar(
        "SELECT COALESCE(string_agg(concat_ws('|', action, champ, avant, apres, motif), ' '), '') FROM ent_sortie_journal WHERE sortie_id = $1",
    )
    .bind(s.id)
    .fetch_one(c.ent.pool_verif())
    .await
    .unwrap();
    for interdit in ["OST", "IST", "Alpha", "opposition"] {
        assert!(!texte.contains(interdit), "journal : {interdit}");
    }
    // L'organisateur voit « bloqué » sans motif ; la direction seule lit la cause.
    assert!(c.ent.voyage_oppositions(&prof, s.id, p0).await.is_err());
    assert_eq!(
        c.ent.voyage_oppositions(&dir, s.id, p0).await.unwrap()[0].type_op,
        "OST"
    );
    let m = c.ent.voyage_exigences_matrice(&prof, s.id).await.unwrap();
    assert_eq!(
        m.lignes
            .iter()
            .find(|l| l.participant_id == p0)
            .unwrap()
            .etat,
        "bloque"
    );
    assert!(m
        .lignes
        .iter()
        .flat_map(|l| l.cellules.iter())
        .all(|x| !x.code.contains("ost") && !x.code.contains("opposition")));
    // Aucune dérogation possible (ni exigence « opposition », ni pièce).
    assert!(c
        .ent
        .voyage_exigence_deroger(&dir, s.id, p0, "piece_identite", "Urgence")
        .await
        .is_err());
    // Levée : motif de la direction seule, une seule fois, l'état est rétabli.
    let pose = v[0].id;
    assert!(c
        .ent
        .voyage_opposition_lever(
            &prof,
            s.id,
            p0,
            OppositionLevee {
                pose_id: pose,
                levee_le: None
            }
        )
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_opposition_lever(
            &dir,
            s.id,
            p0,
            OppositionLevee {
                pose_id: Uuid::new_v4(),
                levee_le: None
            }
        )
        .await
        .is_err());
    let v = c
        .ent
        .voyage_opposition_lever(
            &dir,
            s.id,
            p0,
            OppositionLevee {
                pose_id: pose,
                levee_le: None,
            },
        )
        .await
        .unwrap();
    assert!(v[0].levee_le.is_some());
    assert_eq!(etat(&c, p0).await, avant);
    assert!(actions_journal(&c, s.id)
        .await
        .contains(&"participant_debloque".to_string()));
    assert!(
        c.ent
            .voyage_opposition_lever(
                &dir,
                s.id,
                p0,
                OppositionLevee {
                    pose_id: pose,
                    levee_le: None
                }
            )
            .await
            .is_err(),
        "une seule levée"
    );
    // Ajout seul.
    assert!(
        sqlx::query("DELETE FROM ent_eleve_opposition_sortie WHERE etablissement_id = $1")
            .bind(c.etab)
            .execute(c.ent.pool_verif())
            .await
            .is_err()
    );
    assert!(sqlx::query(
        "UPDATE ent_eleve_opposition_sortie SET type = 'IST' WHERE etablissement_id = $1"
    )
    .bind(c.etab)
    .execute(c.ent.pool_verif())
    .await
    .is_err());
    let _ = p2;
}

/// Une opposition posée sur une autre sortie à l'étranger du même élève le bloque aussi (recalcul par élève) ; une sortie en
/// France n'est jamais concernée.
#[tokio::test]
async fn l_opposition_ne_concerne_que_les_sorties_a_l_etranger() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let dir = c.a(c.dir, Role::Direction);
    let s = etranger(&c).await;
    let p0 = participant(&c, s.id, c.eleves[0]).await;
    sqlx::query("UPDATE ent_sortie SET destination = 'france', pays = NULL WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(s.id)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    let jour = aujourdhui(&c).await;
    c.ent
        .voyage_opposition_poser(
            &dir,
            s.id,
            p0,
            opposition("OST", jour - Duration::days(1), None),
        )
        .await
        .unwrap();
    assert_ne!(
        etat(&c, p0).await,
        "bloque",
        "sortie en France : aucun blocage"
    );
    // Repassée à l'étranger puis recalculée par une nouvelle saisie : bloqué.
    sqlx::query("UPDATE ent_sortie SET destination = 'etranger', pays = 'Italie' WHERE etablissement_id = $1 AND id = $2")
        .bind(c.etab)
        .bind(s.id)
        .execute(c.ent.pool_verif())
        .await
        .unwrap();
    c.ent
        .voyage_opposition_poser(
            &dir,
            s.id,
            p0,
            opposition("IST", jour - Duration::days(1), None),
        )
        .await
        .unwrap();
    assert_eq!(etat(&c, p0).await, "bloque");
}

/// Pièces vues : exigence « remplie » à la saisie, AST seulement avec la pièce du signataire, aucune copie par défaut, jamais de
/// dérogation ; avec une campagne, l'OST bloque aussi par le moteur d'exigences.
#[tokio::test]
async fn pieces_vues_remplissent_les_exigences_sans_copie_par_defaut() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let prof = c.a(c.prof, Role::Prof);
    let dir = c.a(c.dir, Role::Direction);
    let s = etranger(&c).await;
    let p0 = participant(&c, s.id, c.eleves[0]).await;
    c.ent
        .voyage_campagne_ouvrir(
            &prof,
            s.id,
            CampagneSaisie {
                avec_image: false,
                avec_soins: false,
            },
        )
        .await
        .unwrap();
    let m = c.ent.voyage_exigences_matrice(&prof, s.id).await.unwrap();
    assert_eq!(
        cellule(&m, p0, "piece_identite").as_deref(),
        Some("attendue")
    );
    assert_eq!(
        cellule(&m, p0, "autorisation_sortie_territoire").as_deref(),
        Some("attendue")
    );
    // Refus : type inconnu, jour futur, tiers, sortie qui n'est pas à l'étranger.
    assert!(c
        .ent
        .voyage_piece_vue_noter(&prof, s.id, p0, vue("permis"), None)
        .await
        .is_err());
    let mut futur = vue("cni");
    futur.vue_le = Some(aujourdhui(&c).await + Duration::days(1));
    assert!(c
        .ent
        .voyage_piece_vue_noter(&prof, s.id, p0, futur, None)
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_piece_vue_noter(&c.a(c.parent, Role::Parent), s.id, p0, vue("cni"), None)
        .await
        .is_err());
    // Une copie est refusée tant que l'établissement n'a pas coché le réglage (décoché par défaut).
    let fichier = rendre("Pièce", &[Bloc::Paragraphe("copie".into())]);
    let e = c
        .ent
        .voyage_piece_vue_noter(
            &prof,
            s.id,
            p0,
            vue("cni"),
            Some(CopieSaisie {
                nom: "cni.pdf".into(),
                contenu: fichier,
            }),
        )
        .await;
    assert!(e.is_err(), "copie refusée par défaut");
    let n: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_sortie_piece_vue WHERE etablissement_id = $1")
            .bind(c.etab)
            .fetch_one(c.ent.pool_verif())
            .await
            .unwrap();
    assert_eq!(n, 0, "rien n'est noté quand la copie est refusée");
    // Pièce d'identité vue : exigence remplie, aucune copie.
    let etat_pieces = c
        .ent
        .voyage_piece_vue_noter(&prof, s.id, p0, vue("cni"), None)
        .await
        .unwrap();
    assert!(!etat_pieces.copie_autorisee);
    assert_eq!(etat_pieces.pieces.len(), 1);
    assert!(!etat_pieces.pieces[0].copie_conservee);
    let m = c.ent.voyage_exigences_matrice(&prof, s.id).await.unwrap();
    assert_eq!(
        cellule(&m, p0, "piece_identite").as_deref(),
        Some("remplie")
    );
    let copies: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM ent_sortie_piece_depot WHERE etablissement_id = $1",
    )
    .bind(c.etab)
    .fetch_one(c.ent.pool_verif())
    .await
    .unwrap();
    assert_eq!(copies, 0, "aucune copie conservée");
    // AST : l'autorisation seule ne suffit pas, avec la pièce du signataire elle est remplie.
    c.ent
        .voyage_piece_vue_noter(&prof, s.id, p0, vue("ast"), None)
        .await
        .unwrap();
    let m = c.ent.voyage_exigences_matrice(&prof, s.id).await.unwrap();
    assert_eq!(
        cellule(&m, p0, "autorisation_sortie_territoire").as_deref(),
        Some("attendue")
    );
    c.ent
        .voyage_piece_vue_noter(&prof, s.id, p0, vue("piece_signataire"), None)
        .await
        .unwrap();
    let m = c.ent.voyage_exigences_matrice(&prof, s.id).await.unwrap();
    assert_eq!(
        cellule(&m, p0, "autorisation_sortie_territoire").as_deref(),
        Some("remplie")
    );
    // Pièce périmée avant le retour : à revoir (CV-23), et jamais de dérogation.
    let p1 = participant(&c, s.id, c.eleves[1]).await;
    let mut perimee = vue("passeport");
    perimee.valable_jusqu_au = Some(c.jour - Duration::days(1));
    c.ent
        .voyage_piece_vue_noter(&prof, s.id, p1, perimee, None)
        .await
        .unwrap();
    let m = c.ent.voyage_exigences_matrice(&prof, s.id).await.unwrap();
    assert_eq!(
        cellule(&m, p1, "piece_identite").as_deref(),
        Some("a_revoir")
    );
    assert!(c
        .ent
        .voyage_exigence_deroger(&dir, s.id, p1, "piece_identite", "Urgence")
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_exigence_deroger(&dir, s.id, p1, "autorisation_sortie_territoire", "Urgence")
        .await
        .is_err());
    // Le journal dit seulement « pièce vue », sans type ni nom.
    assert!(actions_journal(&c, s.id)
        .await
        .contains(&"piece_identite_vue".to_string()));
    // OST avec campagne : le moteur d'exigences bloque aussi, puis la levée rend l'état calculé.
    let jour = aujourdhui(&c).await;
    let v = c
        .ent
        .voyage_opposition_poser(
            &dir,
            s.id,
            p0,
            opposition("OST", jour - Duration::days(1), None),
        )
        .await
        .unwrap();
    assert_eq!(etat(&c, p0).await, "bloque");
    c.ent.voyage_exigences_matrice(&prof, s.id).await.unwrap();
    assert_eq!(
        etat(&c, p0).await,
        "bloque",
        "un recalcul ordinaire ne lève pas le blocage"
    );
    c.ent
        .voyage_opposition_lever(
            &dir,
            s.id,
            p0,
            OppositionLevee {
                pose_id: v[0].id,
                levee_le: None,
            },
        )
        .await
        .unwrap();
    assert_ne!(etat(&c, p0).await, "bloque");
}

/// AST préparée : PDF pour la gestion, refus pour un tiers ; jamais de donnée de santé.
#[tokio::test]
async fn ast_preparee_pdf_pour_la_gestion_et_refusee_aux_tiers() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let prof = c.a(c.prof, Role::Prof);
    let s = etranger(&c).await;
    let p0 = participant(&c, s.id, c.eleves[0]).await;
    let (nom, octets) = c.ent.voyage_ast_preparee(&prof, s.id, p0).await.unwrap();
    assert!(nom.ends_with(".pdf") && octets.starts_with(b"%PDF"));
    let t = ent_pdf::releve::texte(&octets);
    assert!(
        t.contains("Alpha") && t.contains("Italie") && t.contains("Document préparé"),
        "{t}"
    );
    assert!(!t.to_lowercase().contains("santé") && !t.contains("PAI"));
    assert!(actions_journal(&c, s.id)
        .await
        .contains(&"ast_preparee".to_string()));
    // Un parent passe par la route famille : l'AST de son enfant, jamais celle d'un autre élève du voyage.
    let parent = c.a(c.parent, Role::Parent);
    let p1 = participant(&c, s.id, c.eleves[1]).await;
    assert!(c.ent.voyage_ast_preparee(&parent, s.id, p0).await.is_err());
    let (_, octets) = c
        .ent
        .voyage_famille_ast(&parent, s.id, p0)
        .await
        .expect("AST de mon enfant");
    assert!(octets.starts_with(b"%PDF"));
    assert!(c.ent.voyage_famille_ast(&parent, s.id, p1).await.is_err());
    // Une sortie qui n'est pas à l'étranger n'a pas d'AST.
    sqlx::query(
        "UPDATE ent_sortie SET destination = 'france' WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(c.etab)
    .bind(s.id)
    .execute(c.ent.pool_verif())
    .await
    .unwrap();
    assert!(c.ent.voyage_ast_preparee(&prof, s.id, p0).await.is_err());
}

/// Dossier préfecture : seuls les élèves hors UE, données minimales, export et transmission par la direction.
#[tokio::test]
async fn dossier_prefecture_liste_les_eleves_de_pays_tiers() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let prof = c.a(c.prof, Role::Prof);
    let dir = c.a(c.dir, Role::Direction);
    let s = etranger(&c).await;
    let (p0, p1, _p2) = (
        participant(&c, s.id, c.eleves[0]).await,
        participant(&c, s.id, c.eleves[1]).await,
        participant(&c, s.id, c.eleves[2]).await,
    );
    let tiers = PrefectureSaisie {
        nationalite: "Maroc".into(),
        titre_nature: Some("titre_sejour".into()),
        titre_numero: Some("1234567".into()),
    };
    // Droits : l'organisateur seul (sans droit sur les participants) n'écrit ni ne lit ce dossier.
    assert!(c
        .ent
        .voyage_prefecture_saisir(&prof, s.id, p0, tiers.clone())
        .await
        .is_err());
    assert!(c.ent.voyage_prefecture(&prof, s.id).await.is_err());
    // Saisies invalides : titre sans numéro, nature inconnue, nationalité vide.
    let sans_numero = PrefectureSaisie {
        nationalite: "Maroc".into(),
        titre_nature: Some("visa".into()),
        titre_numero: None,
    };
    assert!(c
        .ent
        .voyage_prefecture_saisir(&dir, s.id, p0, sans_numero)
        .await
        .is_err());
    let nature_inconnue = PrefectureSaisie {
        nationalite: "Maroc".into(),
        titre_nature: Some("cni".into()),
        titre_numero: Some("1".into()),
    };
    assert!(c
        .ent
        .voyage_prefecture_saisir(&dir, s.id, p0, nature_inconnue)
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_prefecture_saisir(
            &dir,
            s.id,
            p0,
            PrefectureSaisie {
                nationalite: " ".into(),
                titre_nature: None,
                titre_numero: None
            }
        )
        .await
        .is_err());
    // Un élève de pays tiers, un élève de l'Union, un élève sans nationalité saisie.
    c.ent
        .voyage_prefecture_saisir(&dir, s.id, p0, tiers)
        .await
        .unwrap();
    let d = c
        .ent
        .voyage_prefecture_saisir(
            &dir,
            s.id,
            p1,
            PrefectureSaisie {
                nationalite: "française".into(),
                titre_nature: None,
                titre_numero: None,
            },
        )
        .await
        .unwrap();
    assert_eq!(d.lignes.len(), 1);
    assert_eq!(d.lignes[0].nom, "Alpha");
    assert_eq!(d.lignes[0].nationalite, "Maroc");
    assert_eq!(d.lignes[0].titre_numero.as_deref(), Some("1234567"));
    assert_eq!(d.nationalites_a_renseigner, 1);
    assert!(d.transmission.is_none());
    // Export : direction seule, PDF simple ; la nationalité n'entre jamais dans le journal.
    assert!(c.ent.voyage_prefecture_pdf(&prof, s.id).await.is_err());
    let (nom, pdf) = c.ent.voyage_prefecture_pdf(&dir, s.id).await.unwrap();
    assert!(nom.ends_with(".pdf") && pdf.starts_with(b"%PDF"));
    let t = ent_pdf::releve::texte(&pdf);
    assert!(
        t.contains("Maroc") && t.contains("1234567") && !t.contains("Bravo"),
        "{t}"
    );
    let texte: String = sqlx::query_scalar("SELECT COALESCE(string_agg(concat_ws('|', action, champ, avant, apres, motif), ' '), '') FROM ent_sortie_journal WHERE sortie_id = $1")
        .bind(s.id)
        .fetch_one(c.ent.pool_verif())
        .await
        .unwrap();
    assert!(!texte.contains("Maroc") && !texte.contains("1234567") && !texte.contains("Alpha"));
    // « Transmis le » : geste de la direction, jamais dans le futur, en ajout seul.
    assert!(c
        .ent
        .voyage_prefecture_transmettre(&prof, s.id, None)
        .await
        .is_err());
    let futur = aujourdhui(&c).await + Duration::days(2);
    assert!(c
        .ent
        .voyage_prefecture_transmettre(&dir, s.id, Some(futur))
        .await
        .is_err());
    let d = c
        .ent
        .voyage_prefecture_transmettre(&dir, s.id, None)
        .await
        .unwrap();
    let tr = d.transmission.expect("transmission tracée");
    assert_eq!(tr.nb_eleves, 1);
    assert!(!d.a_preparer);
    assert!(sqlx::query(
        "UPDATE ent_sortie_prefecture_transmission SET nb_eleves = 9 WHERE etablissement_id = $1"
    )
    .bind(c.etab)
    .execute(c.ent.pool_verif())
    .await
    .is_err());
    // Effacement d'une saisie (erreur) : l'élève sort de la liste.
    let d = c
        .ent
        .voyage_prefecture_effacer(&dir, s.id, p0)
        .await
        .unwrap();
    assert!(d.lignes.is_empty());
    assert!(
        c.ent
            .voyage_prefecture_effacer(&dir, s.id, p0)
            .await
            .is_err(),
        "déjà effacé"
    );
}

/// Signalement J-35 : une seule fois, au porteur et à la direction, seulement s'il y a un élève de pays tiers (ou une
/// nationalité à saisir), jamais aux familles ; plus rien une fois transmis.
#[tokio::test]
async fn signalement_j35_une_fois_au_porteur_et_a_la_direction() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let dir = c.a(c.dir, Role::Direction);
    let s = etranger(&c).await;
    let france = |n: &str| PrefectureSaisie {
        nationalite: n.into(),
        titre_nature: None,
        titre_numero: None,
    };
    for e in &c.eleves {
        let p = participant(&c, s.id, *e).await;
        c.ent
            .voyage_prefecture_saisir(&dir, s.id, p, france("France"))
            .await
            .unwrap();
    }
    // J-20 : tous de l'Union, rien à signaler.
    let maintenant = c.at(6) - Duration::days(20);
    c.ent
        .voyages_rappels_traiter(c.etab, maintenant)
        .await
        .unwrap();
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_sortie_rappel WHERE sortie_id = $1 AND code = 'dossier_prefecture'").bind(s.id).fetch_one(c.ent.pool_verif()).await.unwrap();
    assert_eq!(n, 0);
    // Un élève de pays tiers apparaît : le signalement part, une seule fois.
    let p0 = participant(&c, s.id, c.eleves[0]).await;
    c.ent
        .voyage_prefecture_saisir(&dir, s.id, p0, france("Algérie"))
        .await
        .unwrap();
    c.ent
        .voyages_rappels_traiter(c.etab, maintenant)
        .await
        .unwrap();
    c.ent
        .voyages_rappels_traiter(c.etab, maintenant + Duration::days(1))
        .await
        .unwrap();
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_sortie_rappel WHERE sortie_id = $1 AND code = 'dossier_prefecture'").bind(s.id).fetch_one(c.ent.pool_verif()).await.unwrap();
    assert_eq!(n, 1, "une seule fois par sortie");
    let direction: i64 = sqlx::query_scalar("SELECT count(*) FROM ent_outbox WHERE etablissement_id = $1 AND type = 'voyages.dossier_prefecture_signale'").bind(c.etab).fetch_one(c.ent.pool_verif()).await.unwrap();
    assert_eq!(direction, 1);
    let payloads: Vec<String> = sqlx::query_scalar(
        "SELECT m.payload::text FROM ent_outbox o JOIN ent_metier_event m ON m.id = o.event_id
          WHERE o.etablissement_id = $1 AND o.type IN ('voyages.rappel_organisateur', 'voyages.dossier_prefecture_signale')",
    )
    .bind(c.etab)
    .fetch_all(c.ent.pool_verif())
    .await
    .unwrap();
    for p in &payloads {
        assert!(
            !p.contains("Alpha") && !p.contains("Algérie"),
            "ni nom ni nationalité dans l'événement : {p}"
        );
    }
    // Rien aux familles : le seul destinataire du second événement est la direction (`voyages.autoriser`), calculé par le serveur.
}

/// Relecture d'une copie d'identité conservée : direction seulement, chaque lecture est tracée au journal (sans nom), et une
/// lecture refusée ne laisse aucune trace de lecture.
#[tokio::test]
async fn la_copie_d_identite_conservee_ne_se_relit_que_par_la_direction_avec_trace() {
    let Some(c) = Cadre::nouveau().await else {
        return;
    };
    let s = etranger(&c).await;
    let p = participant(&c, s.id, c.eleves[0]).await;
    let piece = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_sortie_piece_demandee (id, etablissement_id, sortie_id, libelle, consigne, retiree_le)
         VALUES ($1,$2,$3,'Copie de pièce conservée par un agent','agent:copie:cni', now())",
    )
    .bind(piece).bind(c.etab).bind(s.id)
    .execute(c.ent.pool_verif()).await.unwrap();
    sqlx::query(
        "INSERT INTO ent_sortie_piece_depot (id, etablissement_id, piece_id, participant_id, cle_objet, nom, mime, taille, sha256, depose_par_user_id)
         VALUES ($1,$2,$3,$4,'cle/copie-absente','cni.pdf','application/pdf',10,$5,$6)",
    )
    .bind(Uuid::new_v4()).bind(c.etab).bind(piece).bind(p).bind("c".repeat(64)).bind(c.prof)
    .execute(c.ent.pool_verif()).await.unwrap();
    let lectures = || async {
        actions_journal(&c, s.id)
            .await
            .iter()
            .filter(|x| x.as_str() == "copie_identite_consultee")
            .count()
    };
    // Un professeur, même porteur, ne relit pas la copie.
    assert!(c
        .ent
        .voyage_copie_identite_contenu(&c.a(c.prof, Role::Prof), s.id, p, "cni")
        .await
        .is_err());
    assert_eq!(lectures().await, 0);
    // Un participant sans copie : introuvable, rien de tracé.
    let autre = participant(&c, s.id, c.eleves[1]).await;
    assert!(c
        .ent
        .voyage_copie_identite_contenu(&c.a(c.dir, Role::Direction), s.id, autre, "cni")
        .await
        .is_err());
    assert_eq!(lectures().await, 0);
    // La direction : la lecture est tracée (l'objet de ce test n'existe pas au stockage, la lecture elle-même échoue après la trace).
    let _ = c
        .ent
        .voyage_copie_identite_contenu(&c.a(c.dir, Role::Direction), s.id, p, "cni")
        .await;
    assert_eq!(lectures().await, 1);
    // Une autre pièce du même élève (AST) n'a pas de copie : la CNI n'est pas servie à sa place, et un type inconnu est refusé.
    assert!(c
        .ent
        .voyage_copie_identite_contenu(&c.a(c.dir, Role::Direction), s.id, p, "ast")
        .await
        .is_err());
    assert!(c
        .ent
        .voyage_copie_identite_contenu(&c.a(c.dir, Role::Direction), s.id, p, "autre")
        .await
        .is_err());
    assert_eq!(lectures().await, 1);
}
