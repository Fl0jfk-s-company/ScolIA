//! Lot C des fonctions oubliées : traduction des messages aux familles (I-015, migration 7044). Fournisseur factice,
//! **aucun appel réseau**. Établissement neuf à chaque test : les réglages de l'IA des autres tests ne s'y mêlent pas.
//! Sans `ENT_DATABASE_URL` : ignorés en local et **en échec en CI**.

use std::future::Future;
use std::pin::Pin;
use std::sync::Mutex;

use domain_eleve::{OuvrirFil, RepondreFil};
use ent_ia::fournisseur::{ErreurModele, Fournisseur, ReponseModele, RequeteModele};
use ent_types::traduction::{ReglageTraductionBody, TraductionDto};
use uuid::Uuid;

use super::*;

const MDP: &str = "MotDePasse-LotC-Aa9!";

/// Garde ce qui lui est envoyé et répond ce qu'on lui dit.
#[derive(Default)]
struct Espion {
    envois: Mutex<Vec<String>>,
    reponse: Mutex<(String, bool)>,
}

impl Espion {
    fn repond(&self, texte: &str) {
        *self.reponse.lock().unwrap() = (texte.into(), false);
    }
    fn appels(&self) -> usize {
        self.envois.lock().unwrap().len()
    }
}

impl Fournisseur for Espion {
    fn code(&self) -> &'static str {
        "essai"
    }
    fn completer<'a>(
        &'a self,
        r: &'a RequeteModele,
    ) -> Pin<Box<dyn Future<Output = Result<ReponseModele, ErreurModele>> + Send + 'a>> {
        self.envois
            .lock()
            .unwrap()
            .push(r.messages.iter().map(|m| m.contenu.as_str()).collect());
        let (texte, tronquee) = self.reponse.lock().unwrap().clone();
        Box::pin(async move {
            Ok(ReponseModele {
                texte,
                jetons_entree: 10,
                jetons_sortie: 10,
                tronquee,
            })
        })
    }
}

struct Scene {
    ent: PgEnt,
    etab: Uuid,
    direction: Uuid,
    admin: Uuid,
    parent: Uuid,
    eleve: Uuid,
    fil: Uuid,
}

async fn compte(ent: &PgEnt, etab: Uuid, role: &str) -> Uuid {
    let email = format!("lotc-{role}-{}@ent.local", Uuid::new_v4().simple());
    ent.register_user(&email, MDP, Some(&format!("Nom {role}")), etab, role)
        .await
        .expect("compte")
        .id
}

/// Établissement neuf : direction, un élève, un parent qui lit en arabe, un fil ouvert par la direction.
async fn scene() -> Option<Scene> {
    let url = crate::url_guard::url_labo_ou_echec()?;
    assert_local_postgres_url(&url).expect("ENT_DATABASE_URL doit être locale");
    let mut ent = PgEnt::connect(&url).await.expect("connect");
    ent.migrate().await.expect("migrate");
    ent.install_mail_dry_run();
    let etab = Uuid::new_v4();
    let direction = compte(&ent, etab, "direction").await;
    let admin = compte(&ent, etab, "admin").await;
    let parent = compte(&ent, etab, "parent").await;
    let eleve = Uuid::new_v4();
    sqlx::query(
        "INSERT INTO ent_eleve (id, etablissement_id, nom, prenom, status, classe, date_naissance, date_entree)
         VALUES ($1, $2, 'Zerbib', 'Lina', 'actif', '6A', '2015-03-01', '2020-09-01')",
    )
    .bind(eleve)
    .bind(etab)
    .execute(ent.pool())
    .await
    .expect("élève");
    let foyer = Uuid::new_v4();
    sqlx::query("INSERT INTO ent_foyer (id, etablissement_id, libelle) VALUES ($1, $2, 'Foyer')")
        .bind(foyer)
        .bind(etab)
        .execute(ent.pool())
        .await
        .expect("foyer");
    sqlx::query(
        "INSERT INTO ent_eleve_lien (id, etablissement_id, eleve_id, user_id, foyer_id, lien, autorite_parentale)
         VALUES ($1, $2, $3, $4, $5, 'pere', true)",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(eleve)
    .bind(parent)
    .bind(foyer)
    .execute(ent.pool())
    .await
    .expect("lien");
    langue(&ent, etab, eleve, parent, "ar").await;
    // La plage calme différerait la remise selon l'heure du test : coupée.
    ent.definir_reglage_plage_calme_for_actor(
        etab,
        direction,
        "direction",
        crate::messagerie_m0b::ReglagePlageCalmeSaisie {
            plage_calme: false,
            debut_heure: 20,
            fin_heure: 7,
            weekend: false,
            motif: Some("essai".into()),
        },
    )
    .await
    .expect("plage calme");
    let fil = ent
        .ouvrir_fil_for_actor(
            "direction",
            OuvrirFil {
                etablissement_id: etab,
                eleve_id: eleve,
                sujet: "Sortie au musée".into(),
                premier_message: "La sortie au musée aura lieu vendredi, prévoir un pique-nique."
                    .into(),
                actor_user_id: direction,
            },
        )
        .await
        .expect("fil")
        .0
        .id;
    Some(Scene {
        ent,
        etab,
        direction,
        admin,
        parent,
        eleve,
        fil,
    })
}

async fn langue(ent: &PgEnt, etab: Uuid, eleve: Uuid, user: Uuid, code: &str) {
    let personne: Uuid = sqlx::query_scalar(
        "SELECT personne_id FROM ent_eleve_lien WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
    )
    .bind(etab)
    .bind(eleve)
    .bind(user)
    .fetch_one(ent.pool())
    .await
    .expect("personne du parent");
    sqlx::query("UPDATE ent_personne SET user_id = $3 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(personne)
        .bind(user)
        .execute(ent.pool())
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO ent_personne_preference (personne_id, etablissement_id, langue) VALUES ($1, $2, $3)
         ON CONFLICT (personne_id) DO UPDATE SET langue = $3",
    )
    .bind(personne)
    .bind(etab)
    .bind(code)
    .execute(ent.pool())
    .await
    .unwrap();
}

impl Scene {
    async fn ecrire(&self, role: &str, user: Uuid, corps: &str) -> Uuid {
        self.ent
            .repondre_fil_for_actor(
                role,
                RepondreFil {
                    etablissement_id: self.etab,
                    fil_id: self.fil,
                    corps: corps.into(),
                    actor_user_id: user,
                },
            )
            .await
            .expect("réponse")
            .id
    }

    async fn du_personnel(&self, corps: &str) -> Uuid {
        self.ecrire("direction", self.direction, corps).await
    }

    async fn traduire(&self, message: Uuid, f: &Espion) -> Result<TraductionDto, EntDbError> {
        self.ent
            .msg_traduire(self.etab, self.parent, "parent", self.fil, message, Some(f))
            .await
    }

    async fn vues(&self, user: Uuid, role: &str) -> std::collections::HashMap<Uuid, TraductionDto> {
        self.ent
            .msg_traductions_du_fil(self.etab, user, role, self.fil, true)
            .await
            .expect("lecture")
            .0
    }

    async fn reglage(&self, actif: bool, non_latin: bool) {
        self.ent
            .msg_traduction_parametrer(
                self.etab,
                self.admin,
                "admin",
                &ReglageTraductionBody {
                    actif,
                    automatique: true,
                    non_latin,
                    langues: vec!["ar".into(), "tr".into()],
                },
                true,
            )
            .await
            .expect("réglage");
    }

    async fn fournisseur(&self, contrat: Option<&str>) {
        self.ent
            .ia_attester_aipd(self.etab, self.admin, "admin", true)
            .await
            .expect("analyse d'impact");
        self.ent
            .ia_fournisseur_regler(self.etab, self.admin, "admin", true, "mistral-small", contrat)
            .await
            .expect("fournisseur");
    }

    async fn ouvrir_tout(&self) {
        self.reglage(true, false).await;
        self.ent
            .ia_parametrer(
                self.etab,
                self.admin,
                "admin",
                &crate::ia_repo::IaReglageModif {
                    actif: Some(true),
                    ..Default::default()
                },
            )
            .await
            .expect("IA active");
        self.fournisseur(Some("contrat-test")).await;
        self.ent
            .ia_fournisseur_reference(self.etab, self.admin, "admin", "CONTRAT-ESSAI")
            .await
            .expect("contrat");
        self.ent
            .ia_attester_aipd(self.etab, self.admin, "admin", true)
            .await
            .expect("analyse d'impact");
    }
}

/// Coupée par défaut ; rien ne part tant qu'une condition manque (clé, fournisseur, contrat, attestation, réglage).
#[tokio::test]
async fn i015_rien_ne_part_tant_qu_une_condition_manque() {
    let Some(s) = scene().await else { return };
    let f = Espion::default();
    f.repond("مرحبا");
    let m = s.du_personnel("La réunion est à 18 heures.").await;
    assert!(s.traduire(m, &f).await.is_err(), "coupée par défaut");
    assert!(s.vues(s.parent, "parent").await.is_empty());

    s.ouvrir_tout().await;
    // Sans clé (aucun fournisseur branché).
    assert!(s
        .ent
        .msg_traduire(s.etab, s.parent, "parent", s.fil, m, None)
        .await
        .is_err());
    // Sans référence de contrat.
    s.ent
        .ia_fournisseur_reference(s.etab, s.admin, "admin", "")
        .await
        .unwrap();
    assert!(s.traduire(m, &f).await.is_err(), "sans contrat");
    s.ent
        .ia_fournisseur_reference(s.etab, s.admin, "admin", "CONTRAT-ESSAI")
        .await
        .unwrap();
    // Sans attestation d'analyse d'impact.
    s.ent
        .ia_attester_aipd(s.etab, s.admin, "admin", false)
        .await
        .unwrap();
    assert!(s.traduire(m, &f).await.is_err(), "sans attestation");
    s.ent
        .ia_attester_aipd(s.etab, s.admin, "admin", true)
        .await
        .unwrap();
    // Réglage coupé.
    s.reglage(false, false).await;
    assert!(s.traduire(m, &f).await.is_err(), "réglage coupé");
    assert_eq!(f.appels(), 0);
    // La référence de contrat survit à une réactivation du fournisseur.
    s.reglage(true, false).await;
    s.fournisseur(None).await;
    let r = s
        .ent
        .msg_traduction_reglage(s.etab, "direction", true)
        .await
        .unwrap();
    assert!(r.manques.is_empty(), "{:?}", r.manques);
    assert!(s
        .ent
        .msg_traduction_reglage(s.etab, "parent", true)
        .await
        .is_err());
}

#[tokio::test]
async fn i015_traduit_une_fois_et_l_original_reste() {
    let Some(s) = scene().await else { return };
    s.ouvrir_tout().await;
    let f = Espion::default();
    f.repond("الاجتماع في الساعة 18.");
    let m = s.du_personnel("La réunion est à 18 heures.").await;
    assert_eq!(s.vues(s.parent, "parent").await[&m].etat, "a_faire");
    assert_eq!(f.appels(), 0, "lire n'appelle jamais le modèle");

    let t = s.traduire(m, &f).await.expect("traduction");
    assert_eq!((t.etat.as_str(), t.langue.as_str()), ("traduite", "ar"));
    assert_eq!(t.texte.as_deref(), Some("الاجتماع في الساعة 18."));
    s.traduire(m, &f).await.expect("déjà faite");
    assert_eq!(f.appels(), 1, "un seul appel payant");
    assert_eq!(s.vues(s.parent, "parent").await[&m], t);
    // L'original n'a pas bougé.
    let (_, lus) = s
        .ent
        .list_messages_for_actor(s.etab, s.parent, "parent", s.fil)
        .await
        .unwrap();
    assert!(lus
        .iter()
        .any(|x| x.message.id == m && x.message.corps == "La réunion est à 18 heures."));

    // Un compte sans accès au fil : 404, même si la traduction existe.
    let autre = compte(&s.ent, s.etab, "parent").await;
    assert!(s
        .ent
        .msg_traduire(s.etab, autre, "parent", s.fil, m, Some(&f))
        .await
        .is_err());

    // « Cette traduction est fausse » : masquée, pas refaite.
    s.ent
        .msg_traduction_signaler(s.etab, s.parent, "parent", s.fil, m)
        .await
        .unwrap();
    assert_eq!(s.vues(s.parent, "parent").await[&m].etat, "refusee");
    assert_eq!(s.traduire(m, &f).await.unwrap().etat, "refusee");
    assert_eq!(f.appels(), 1);

    // Un message corrigé ou retiré perd ses traductions.
    let m2 = s.du_personnel("Le cours est reporté à 9 heures.").await;
    f.repond("الدرس في الساعة 9.");
    s.traduire(m2, &f).await.unwrap();
    sqlx::query(
        "UPDATE ent_msg SET corps = 'Le cours est annulé.', version = version + 1 WHERE id = $1",
    )
    .bind(m2)
    .execute(s.ent.pool())
    .await
    .unwrap();
    let restantes: i64 =
        sqlx::query_scalar("SELECT count(*) FROM ent_msg_traduction WHERE message_id = $1")
            .bind(m2)
            .fetch_one(s.ent.pool())
            .await
            .unwrap();
    assert_eq!(restantes, 0);
}

#[tokio::test]
async fn i015_ce_qui_ne_part_jamais() {
    let Some(s) = scene().await else { return };
    s.ouvrir_tout().await;
    let f = Espion::default();
    f.repond("x");
    for corps in [
        "Lina est malade, elle ne viendra pas.",
        "Merci de voir l'assistante sociale.",
        "Le PAP de votre enfant est prêt.",
        "Consultez https://exemple.test/sortie pour le détail.",
    ] {
        let m = s.du_personnel(corps).await;
        let t = s.traduire(m, &f).await.expect(corps);
        assert_eq!(
            (t.etat.as_str(), t.motif.as_deref()),
            ("refusee", Some("non_traduit")),
            "{corps}"
        );
        assert_eq!(s.vues(s.parent, "parent").await[&m], t);
    }
    // Mot à signer.
    let mot = s.du_personnel("Merci de signer l'autorisation.").await;
    sqlx::query(
        "INSERT INTO ent_msg_mot (etablissement_id, message_id, fil_id, eleve_id, type, signature_requise, auteur_user_id)
         VALUES ($1, $2, $3, $4, 'autorisation', true, $5)",
    )
    .bind(s.etab)
    .bind(mot)
    .bind(s.fil)
    .bind(s.eleve)
    .bind(s.direction)
    .execute(s.ent.pool())
    .await
    .expect("mot à signer");
    let t = s.traduire(mot, &f).await.unwrap();
    assert_eq!(
        (t.etat.as_str(), t.motif.as_deref()),
        ("refusee", Some("document"))
    );
    // Élève exclu de l'IA.
    let m = s.du_personnel("La réunion est à 18 heures.").await;
    s.ent
        .ia_exclusion_poser(
            s.etab,
            s.admin,
            "admin",
            s.eleve,
            crate::ia_exclusion::DemandePar::Responsable,
        )
        .await
        .expect("exclusion");
    assert_eq!(s.traduire(m, &f).await.unwrap().etat, "refusee");
    assert_eq!(f.appels(), 0, "{:?}", f.envois.lock().unwrap());
}

/// La réponse d'une famille : santé en turc arrêtée, écriture non latine seulement si l'option est cochée.
#[tokio::test]
async fn i015_la_reponse_de_la_famille() {
    let Some(s) = scene().await else { return };
    s.ouvrir_tout().await;
    let f = Espion::default();
    f.repond("Nous serons là à 18 heures.");
    let sante = s
        .ecrire("parent", s.parent, "Kızım hasta, yarın gelemeyecek.")
        .await;
    let arabe = s.ecrire("parent", s.parent, "سنكون هناك الساعة 18.").await;
    let lire = |m| {
        let s = &s;
        let f = &f;
        async move {
            s.ent
                .msg_traduire(s.etab, s.direction, "direction", s.fil, m, Some(f))
                .await
                .expect("traduction")
        }
    };
    assert_eq!(lire(sante).await.etat, "refusee");
    assert_eq!(
        lire(arabe).await.etat,
        "refusee",
        "écriture non latine : option décochée"
    );
    assert_eq!(f.appels(), 0);
    s.reglage(true, true).await;
    let t = lire(arabe).await;
    assert_eq!((t.etat.as_str(), t.langue.as_str()), ("traduite", "fr"));
    assert_eq!(f.appels(), 1);
    let (_, famille) = s
        .ent
        .msg_traductions_du_fil(s.etab, s.direction, "direction", s.fil, true)
        .await
        .unwrap();
    assert_eq!(famille.as_deref(), Some("ar"));
}

/// Sortie tronquée ou nombre inventé : rejetée ; message déjà dans la langue : rien à montrer.
#[tokio::test]
async fn i015_sorties_rejetees() {
    let Some(s) = scene().await else { return };
    s.ouvrir_tout().await;
    let f = Espion::default();
    let m = s.du_personnel("La réunion est à 18 heures.").await;
    *f.reponse.lock().unwrap() = ("الاجتماع".into(), true);
    assert_eq!(s.traduire(m, &f).await.unwrap().etat, "echec");
    f.repond("الاجتماع في الساعة 20.");
    assert_eq!(s.traduire(m, &f).await.unwrap().etat, "echec");
    assert_eq!(s.vues(s.parent, "parent").await[&m].texte, None);
    f.repond("DEJA");
    assert_eq!(s.traduire(m, &f).await.unwrap().etat, "inutile");
    assert!(!s.vues(s.parent, "parent").await.contains_key(&m));
    assert_eq!(f.appels(), 3);
}

/// Sans analyse d'impact attestée et contrat déclaré, le fournisseur ne se branche pas et la porte d'envoi reste fermée ;
/// retirer l'un des deux la referme.
#[tokio::test]
async fn le_fournisseur_exige_analyse_d_impact_et_contrat() {
    let Some(s) = scene().await else { return };
    let (ent, etab, admin) = (&s.ent, s.etab, s.admin);
    let brancher = |r: Option<&'static str>| ent.ia_fournisseur_regler(etab, admin, "admin", true, "mistral-small", r);
    assert!(brancher(Some("C-1")).await.is_err(), "sans analyse d'impact");
    ent.ia_attester_aipd(etab, admin, "admin", true).await.unwrap();
    assert!(brancher(None).await.is_err(), "sans contrat");
    assert!(!ent.ia_envoi_declare(etab).await.unwrap());
    brancher(Some("C-1")).await.unwrap();
    assert!(ent.ia_envoi_declare(etab).await.unwrap());
    ent.ia_attester_aipd(etab, admin, "admin", false).await.unwrap();
    assert!(!ent.ia_envoi_declare(etab).await.unwrap());
    ent.ia_attester_aipd(etab, admin, "admin", true).await.unwrap();
    ent.ia_fournisseur_reference(etab, admin, "admin", "").await.unwrap();
    assert!(!ent.ia_envoi_declare(etab).await.unwrap());
}
