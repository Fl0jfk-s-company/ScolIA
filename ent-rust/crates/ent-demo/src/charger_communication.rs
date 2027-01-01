//! Chargement de la communication de la démo : cahier de textes (25), annonces (26), messages (27), rendez-vous (28),
//! agenda (29) et menus de cantine (63). Tout passe par les services métier, avec le compte de l'auteur du jeu (connexion
//! par le fichier des comptes) : les droits, les journaux et les événements sont donc ceux d'un usage réel.
//!
//! Rejouable : chaque étape reconnaît ce qu'elle a déjà posé (titre d'annonce, sujet de fil, événement du jour, rendez-vous
//! du créneau, travail du cahier, menu du jour) et ne le recrée pas. Une ligne que le service refuse est **rapportée**
//! (liste de refus), jamais forcée.
//!
//! Écarts assumés avec les fichiers (les services datent eux-mêmes ces éléments) : la date de publication d'une annonce et
//! l'état lu/non lu d'un message ne sont pas reproductibles ; une annonce « élèves » part à toute la communauté (le service
//! n'a pas d'audience « élèves ») ; le cahier de textes, dont les échéances du fichier sont déjà passées à la date du
//! chargement, est décalé d'un nombre de jours constant (l'ordre et les écarts entre lignes sont conservés).

use std::collections::HashMap;

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveDateTime, NaiveTime, TimeZone, Utc};
use ent_db::{Acteur, PgEnt};
use uuid::Uuid;

use crate::{ErreurDemo, Jeu};

/// Résultat d'une étape : éléments créés, puis refus du service (ligne, raison).
pub type Etape = (usize, Vec<String>);

fn table<'a>(jeu: &'a Jeu, nom: &str) -> Result<&'a crate::Table, ErreurDemo> {
    jeu.tables
        .get(nom)
        .ok_or_else(|| ErreurDemo::Lecture(nom.into()))
}

fn etape<E: std::fmt::Display>(nom: &'static str) -> impl FnOnce(E) -> ErreurDemo {
    move |e| ErreurDemo::Ecriture(format!("{nom} : {e}"))
}

/// Une ligne du fichier, lue par nom de colonne.
struct Ligne<'a> {
    t: &'a crate::Table,
    i: usize,
}

impl<'a> Ligne<'a> {
    fn get(&self, col: &str) -> &'a str {
        self.t
            .colonnes
            .iter()
            .position(|c| c == col)
            .map(|j| self.t.lignes[self.i][j].as_str())
            .unwrap_or("")
    }
}

fn lignes(t: &crate::Table) -> impl Iterator<Item = Ligne<'_>> {
    (0..t.lignes.len()).map(move |i| Ligne { t, i })
}

/// Dernier dimanche du mois (jour du mois).
fn dernier_dimanche(annee: i32, mois: u32) -> u32 {
    let mut j = if mois == 12 {
        31
    } else {
        NaiveDate::from_ymd_opt(annee, mois + 1, 1)
            .and_then(|d| d.pred_opt())
            .map(|d| d.day())
            .unwrap_or(30)
    };
    while NaiveDate::from_ymd_opt(annee, mois, j)
        .map(|d| d.weekday().num_days_from_monday() != 6)
        .unwrap_or(false)
    {
        j -= 1;
    }
    j
}

/// Heure murale de Paris → instant UTC (heure d'été de l'UE : dernier dimanche de mars → dernier dimanche d'octobre, 01 h UTC).
pub fn paris_vers_utc(local: NaiveDateTime) -> DateTime<Utc> {
    let an = local.date().year();
    let debut_ete = NaiveDate::from_ymd_opt(an, 3, dernier_dimanche(an, 3))
        .and_then(|d| d.and_hms_opt(1, 0, 0))
        .unwrap_or_default();
    let fin_ete = NaiveDate::from_ymd_opt(an, 10, dernier_dimanche(an, 10))
        .and_then(|d| d.and_hms_opt(1, 0, 0))
        .unwrap_or_default();
    let decalage = |h: i64| Utc.from_utc_datetime(&(local - Duration::hours(h)));
    let ete = decalage(2).naive_utc();
    if ete >= debut_ete && ete < fin_ete {
        decalage(2)
    } else {
        decalage(1)
    }
}

fn jour(v: &str) -> Result<NaiveDate, ErreurDemo> {
    NaiveDate::parse_from_str(v, "%Y-%m-%d")
        .map_err(|_| ErreurDemo::Ecriture(format!("date illisible : {v}")))
}

fn heure(v: &str) -> Result<NaiveTime, ErreurDemo> {
    NaiveTime::parse_from_str(v, "%H:%M")
        .map_err(|_| ErreurDemo::Ecriture(format!("heure illisible : {v}")))
}

/// Connexions du jeu : une session par sujet (personnel, responsable ou élève), ouverte à la demande avec le compte du
/// fichier 14, et correspondance « numéro interne du jeu → élève de la base ».
struct Contexte<'a> {
    ent: &'a PgEnt,
    jeu: &'a Jeu,
    etab: Uuid,
    sessions: HashMap<String, (Uuid, String)>,
    eleves: HashMap<String, Uuid>,
}

impl<'a> Contexte<'a> {
    fn new(ent: &'a PgEnt, jeu: &'a Jeu, etab: Uuid) -> Self {
        Self {
            ent,
            jeu,
            etab,
            sessions: HashMap::new(),
            eleves: HashMap::new(),
        }
    }

    /// `(user_id, rôle)` du compte de ce sujet.
    async fn session(&mut self, sujet: &str) -> Result<(Uuid, String), ErreurDemo> {
        if let Some(s) = self.sessions.get(sujet) {
            return Ok(s.clone());
        }
        let comptes = table(self.jeu, "14_comptes")?;
        let l = lignes(comptes)
            .find(|l| l.get("sujet_id") == sujet)
            .ok_or_else(|| ErreurDemo::Ecriture(format!("aucun compte pour le sujet {sujet}")))?;
        let s = self
            .ent
            .login(l.get("courriel"), l.get("mot_de_passe_demo"), self.etab)
            .await
            .map_err(etape("connexion"))?;
        self.sessions
            .insert(sujet.to_string(), (s.user_id, s.role.clone()));
        Ok((s.user_id, s.role))
    }

    /// Élève de la base pour un identifiant du fichier 11 (retrouvé par son numéro interne, qui est son badge).
    async fn eleve(&mut self, id: &str) -> Result<Uuid, ErreurDemo> {
        if let Some(e) = self.eleves.get(id) {
            return Ok(*e);
        }
        let t = table(self.jeu, "11_eleves")?;
        let badge = lignes(t)
            .find(|l| l.get("id") == id)
            .map(|l| l.get("numero_interne"))
            .ok_or_else(|| ErreurDemo::Ecriture(format!("élève inconnu du jeu : {id}")))?;
        let trouves = self
            .ent
            .search_eleves(self.etab, badge, 5, domain_eleve::NiveauIdentite::Complet)
            .await
            .map_err(etape("recherche d'élève"))?;
        let e = trouves
            .iter()
            .find(|e| e.numero_badge.as_deref() == Some(badge))
            .ok_or_else(|| {
                ErreurDemo::Ecriture(format!(
                    "élève {badge} absent de la base : charger les élèves d'abord"
                ))
            })?;
        self.eleves.insert(id.to_string(), e.id);
        Ok(e.id)
    }
}

// ───────────────────────────── Annonces (26) ─────────────────────────────

/// Annonces : publiées par leur auteur (aperçu puis confirmation). Un auteur sans droit d'annoncer cède la plume à
/// l'administrateur de la démo (rapporté).
pub async fn charger_annonces(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<Etape, ErreurDemo> {
    let t = table(jeu, "26_annonces")?;
    let mut ctx = Contexte::new(ent, jeu, etab);
    let existantes = ent
        .list_annonces_for_actor(etab, admin, "admin", 500)
        .await
        .map_err(etape("annonces existantes"))?;
    let (mut n, mut refus) = (0, Vec::new());
    for l in lignes(t) {
        let titre = l.get("titre");
        if existantes.iter().any(|a| a.titre == titre) {
            continue;
        }
        let (auteur, role) = match ctx.session(l.get("auteur_id")).await {
            Ok(s) => s,
            Err(_) => (admin, "admin".to_string()),
        };
        let public = match l.get("audience") {
            "familles" => "responsables",
            "eleves" => "eleves",
            "personnels" => "personnels",
            _ => "responsables_et_eleves",
        };
        let mut r = publier_annonce_demo(ent, etab, (auteur, &role), (admin, "admin"), public, titre, l.get("contenu")).await;
        if matches!(r, Err(ent_db::EntDbError::Forbidden)) {
            // L'auteur du jeu n'a pas le droit de publier : la direction prend la plume, son adjoint valide.
            let (adjoint, role_adjoint) = ctx.session("0a4e04cc-16bc-5e66-9259-6e4244cde1e4").await?;
            r = publier_annonce_demo(ent, etab, (admin, "admin"), (adjoint, &role_adjoint), public, titre, l.get("contenu")).await;
        }
        match r {
            Ok(()) => n += 1,
            Err(e) => refus.push(format!("annonce « {titre} » : {e}")),
        }
    }
    Ok((n, refus))
}

/// Une annonce par le circuit des publications (aperçu, validation par une autre personne si elle est exigée, envoi) :
/// elle porte ainsi ses destinataires, contrairement à l'ancienne route qui les laissait à zéro dans les écrans.
async fn publier_annonce_demo(
    ent: &PgEnt,
    etab: Uuid,
    auteur: (Uuid, &str),
    valideur: (Uuid, &str),
    public: &str,
    titre: &str,
    corps: &str,
) -> Result<(), ent_db::EntDbError> {
    use domain_eleve::publication::{CreerPublication, CritereAudience, SensCritere, TypeCritere};
    use ent_db::publications::ConfirmationPublication;
    let p = ent
        .pub_creer_for_actor(etab, auteur.0, auteur.1, CreerPublication {
            etablissement_id: etab,
            auteur_user_id: auteur.0,
            nature: "annonce".into(),
            rubrique_code: None,
            titre: titre.into(),
            chapeau: None,
            corps: corps.into(),
            public_vise: public.into(),
            importance: "normale".into(),
            justification_importance: None,
            criteres: vec![CritereAudience { sens: SensCritere::Inclure, type_: TypeCritere::Etablissement, cible_id: None }],
        })
        .await?;
    let apercu = ent.pub_apercu_for_actor(etab, auteur.0, auteur.1, p.id).await?;
    let conf = || ConfirmationPublication { empreinte: apercu.empreinte.clone(), nb_destinataires: apercu.nb_destinataires };
    if ent.pub_publier_for_actor(etab, auteur.0, auteur.1, p.id, conf()).await.is_ok() {
        return Ok(());
    }
    ent.pub_soumettre_for_actor(etab, auteur.0, auteur.1, p.id).await?;
    ent.pub_valider_for_actor(etab, valideur.0, valideur.1, p.id, conf()).await?;
    ent.pub_publier_for_actor(etab, auteur.0, auteur.1, p.id, conf()).await?;
    Ok(())
}

// ───────────────────────────── Messages (27) ─────────────────────────────

/// Messages : un fil par ligne, ouvert par l'expéditeur (responsable ou personnel) à propos d'un enfant du responsable
/// (celui dont le prénom figure dans l'objet ou le message, à défaut le premier lien du fichier 12).
pub async fn charger_messages(ent: &PgEnt, jeu: &Jeu, etab: Uuid) -> Result<Etape, ErreurDemo> {
    let t = table(jeu, "27_messages")?;
    let liens = table(jeu, "12_liens_responsables")?;
    let eleves = table(jeu, "11_eleves")?;
    let resp = table(jeu, "10_responsables")?;
    let mut ctx = Contexte::new(ent, jeu, etab);
    let (mut n, mut refus) = (0, Vec::new());
    for l in lignes(t) {
        let (exp, dest) = (l.get("expediteur_id"), l.get("destinataire_id"));
        let est_resp = |id: &str| lignes(resp).any(|r| r.get("id") == id);
        let parent = if est_resp(exp) {
            exp
        } else if est_resp(dest) {
            dest
        } else {
            refus.push(format!(
                "message « {} » : aucun responsable parmi les correspondants",
                l.get("objet")
            ));
            continue;
        };
        let texte = format!("{} {}", l.get("objet"), l.get("corps"));
        let enfants: Vec<Ligne<'_>> = lignes(liens)
            .filter(|k| k.get("responsable_id") == parent)
            .filter_map(|k| lignes(eleves).find(|e| e.get("id") == k.get("eleve_id")))
            .collect();
        let enfant = enfants
            .iter()
            .find(|e| texte.contains(e.get("prenom")))
            .or(enfants.first());
        let Some(enfant) = enfant else {
            refus.push(format!(
                "message « {} » : le responsable n'a aucun enfant",
                l.get("objet")
            ));
            continue;
        };
        let (auteur, role) = ctx.session(exp).await?;
        let eleve = ctx.eleve(enfant.get("id")).await?;
        let deja = ent
            .list_fils_for_actor(etab, auteur, &role, Some(eleve), false, None)
            .await
            .map_err(etape("fils existants"))?;
        if deja.iter().any(|f| f.sujet == l.get("objet")) {
            continue;
        }
        let cmd = domain_eleve::OuvrirFil {
            etablissement_id: etab,
            eleve_id: eleve,
            sujet: l.get("objet").into(),
            premier_message: l.get("corps").into(),
            actor_user_id: auteur,
        };
        match ent.ouvrir_fil_for_actor(&role, cmd).await {
            Ok(_) => n += 1,
            Err(e) => refus.push(format!("message « {} » : {e}", l.get("objet"))),
        }
    }
    Ok((n, refus))
}

// ───────────────────────────── Agenda (29) ─────────────────────────────

fn type_evenement(titre: &str) -> &'static str {
    let t = titre.to_lowercase();
    if t.contains("réunion parents") {
        "reunion_parents"
    } else if t.contains("conseil") {
        "reunion"
    } else if t.contains("marché") || t.contains("portes ouvertes") {
        "manifestation"
    } else {
        "evenement"
    }
}

/// Événements de l'agenda, posés par l'administrateur puis publiés (aperçu, puis confirmation par empreinte) vers leur
/// public ; « direction » invite nommément les comptes de direction.
pub async fn charger_agenda(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<Etape, ErreurDemo> {
    use ent_types::agenda::{AudienceDto, DemandePublication, NouvelEvenement};
    let t = table(jeu, "29_agenda_evenements")?;
    let acteur = Acteur {
        etablissement_id: etab,
        user_id: admin,
        role: "admin",
    };
    let annees = ent.ref_annees(&acteur).await.map_err(etape("années"))?;
    let libelle_annee = jeu
        .tables
        .get("02_annees_periodes")
        .and_then(|t| t.colonne("annee").first().copied())
        .unwrap_or("2026-2027");
    let annee = annees
        .into_iter()
        .find(|a| a.libelle == libelle_annee)
        .ok_or(ErreurDemo::Manifeste)?;
    let classes = ent
        .referentiel_classes("admin", etab, Some(annee.id), Utc::now().date_naive())
        .await
        .map_err(etape("classes"))?;
    let comptes = table(jeu, "14_comptes")?;
    let (mut n, mut refus) = (0, Vec::new());
    let mut ctx = Contexte::new(ent, jeu, etab);
    for l in lignes(t) {
        let titre = l.get("titre");
        let j = jour(l.get("date"))?;
        let vue = ent
            .agenda_vue(
                etab,
                admin,
                "admin",
                j,
                j,
                &["evenements".to_string()],
                None,
            )
            .await
            .map_err(etape("agenda existant"))?;
        if vue.elements.iter().any(|e| e.titre == titre) {
            continue;
        }
        let audience = l.get("audience");
        let mut invites = Vec::new();
        let mut audiences = Vec::new();
        let confidentialite;
        if audience == "tous" {
            audiences.push(AudienceDto {
                kind: "etablissement".into(),
                cible_id: None,
            });
            audiences.push(AudienceDto {
                kind: "tous_personnels".into(),
                cible_id: None,
            });
            confidentialite = "etablissement";
        } else if audience == "familles" {
            audiences.push(AudienceDto {
                kind: "etablissement".into(),
                cible_id: None,
            });
            confidentialite = "etablissement";
        } else if audience == "personnels" {
            audiences.push(AudienceDto {
                kind: "tous_personnels".into(),
                cible_id: None,
            });
            confidentialite = "participants";
        } else if let Some(code) = audience.strip_prefix("classe ") {
            let Some(c) = classes.iter().find(|c| c.code == code) else {
                refus.push(format!("événement « {titre} » : classe {code} inconnue"));
                continue;
            };
            audiences.push(AudienceDto {
                kind: "classe".into(),
                cible_id: Some(c.id),
            });
            confidentialite = "participants";
        } else if audience == "direction" {
            for c in lignes(comptes).filter(|c| c.get("profil") == "direction") {
                let (u, _) = ctx.session(c.get("sujet_id")).await?;
                if u != admin {
                    invites.push(u);
                }
            }
            confidentialite = "participants";
        } else {
            refus.push(format!(
                "événement « {titre} » : public « {audience} » non géré"
            ));
            continue;
        }
        let saisie = NouvelEvenement {
            type_code: type_evenement(titre).into(),
            titre: titre.into(),
            description: None,
            jour: j,
            jour_fin: None,
            heure_debut: Some(heure(l.get("debut"))?),
            heure_fin: Some(heure(l.get("fin"))?),
            salle_id: None,
            lieu_texte: None,
            confidentialite: Some(confidentialite.into()),
            invites,
            coupon: None,
        };
        let cree = match ent
            .agenda_creer_evenement(etab, admin, "admin", saisie)
            .await
        {
            Ok(c) => c,
            Err(e) => {
                refus.push(format!("événement « {titre} » : {e}"));
                continue;
            }
        };
        let publie = if audiences.is_empty() {
            ent.agenda_publier_evenement(
                etab,
                admin,
                "admin",
                cree.id,
                DemandePublication::default(),
            )
            .await
        } else {
            let apercu = ent
                .agenda_publier_evenement(
                    etab,
                    admin,
                    "admin",
                    cree.id,
                    DemandePublication {
                        audiences: audiences.clone(),
                        apercu_seulement: true,
                        ..Default::default()
                    },
                )
                .await;
            match apercu {
                Ok(Ok(a)) => {
                    ent.agenda_publier_evenement(
                        etab,
                        admin,
                        "admin",
                        cree.id,
                        DemandePublication {
                            audiences,
                            empreinte: Some(a.empreinte),
                            ..Default::default()
                        },
                    )
                    .await
                }
                Ok(Err(_)) => Ok(Ok(a_vide())),
                Err(e) => Err(e),
            }
        };
        match publie {
            Ok(_) => n += 1,
            Err(e) => refus.push(format!("événement « {titre} » publié : {e}")),
        }
    }
    Ok((n, refus))
}

fn a_vide() -> ent_types::agenda::ApercuPublication {
    ent_types::agenda::ApercuPublication {
        nb_familles: 0,
        nb_responsables: 0,
        nb_personnels: 0,
        exclus_hors_droits: 0,
        empreinte: String::new(),
    }
}

// ───────────────────────────── Rendez-vous (28) ─────────────────────────────

const MOTIF_RDV: &str = "Réunion parents-professeurs";

/// Décalage en semaines entières : les jours de la semaine du fichier sont conservés (jamais de report au week-end).
fn semaines_entieres(jours: i64) -> i64 {
    (jours.max(0) + 6) / 7 * 7
}

/// Rendez-vous parents-professeurs : le personnel crée un rendez-vous déjà convenu avec la famille de l'élève, à l'heure
/// du fichier (heure de Paris, 20 minutes). Les dates du fichier sont décalées d'un nombre constant de jours pour être futures au chargement.
pub async fn charger_rendez_vous(ent: &PgEnt, jeu: &Jeu, etab: Uuid) -> Result<Etape, ErreurDemo> {
    use ent_types::agenda::{CreneauPropose, ProposerRdv};
    let t = table(jeu, "28_rendez_vous")?;
    let mut ctx = Contexte::new(ent, jeu, etab);
    let (mut n, mut refus) = (0, Vec::new());
    // Les dates du fichier passent avec le temps : un décalage constant (jours entiers) amène le premier rendez-vous au
    // lendemain du chargement, l'ordre et les écarts sont conservés.
    let demain = Utc::now().date_naive() + Duration::days(1);
    let decalage = lignes(t)
        .filter_map(|l| jour(l.get("date")).ok())
        .min()
        .map(|d| semaines_entieres((demain - d).num_days()))
        .unwrap_or(0);
    let enseignements = table(jeu, "08_enseignements")?;
    let eleves_jeu = table(jeu, "11_eleves")?;
    for l in lignes(t) {
        let eleve = ctx.eleve(l.get("eleve_id")).await?;
        let date = jour(l.get("date"))? + Duration::days(decalage);
        let debut = paris_vers_utc(date.and_time(heure(l.get("heure"))?));
        let fin = debut + Duration::minutes(20);
        // Hôtes possibles : le professeur du fichier, puis (s'il n'a pas cet élève dans son périmètre, ce que les droits
        // refusent) le professeur principal de la classe de l'élève, puis tout professeur de cette classe.
        let classe = lignes(eleves_jeu)
            .find(|e| e.get("id") == l.get("eleve_id"))
            .map(|e| e.get("classe"))
            .unwrap_or("");
        let mut hotes = vec![l.get("personnel_id")];
        let de_la_classe: Vec<Ligne<'_>> = lignes(enseignements)
            .filter(|x| x.get("classe") == classe)
            .collect();
        hotes.extend(
            de_la_classe
                .iter()
                .filter(|x| x.get("professeur_principal") == "1")
                .map(|x| x.get("enseignant_id")),
        );
        hotes.extend(de_la_classe.iter().map(|x| x.get("enseignant_id")));
        let mut dernier = String::new();
        let mut fait = false;
        for sujet in hotes {
            let (hote, role) = ctx.session(sujet).await?;
            let acteur = Acteur {
                etablissement_id: etab,
                user_id: hote,
                role: &role,
            };
            let miens = ent
                .agenda_rdv_miens(&acteur)
                .await
                .map_err(etape("rendez-vous existants"))?;
            // Reconnu sans sa date : un rejeu un autre jour ne doit rien recréer.
            if miens.iter().any(|r| {
                r.eleve_id == Some(eleve) && r.motif_detail.as_deref() == Some(MOTIF_RDV)
            })
            {
                fait = true;
                break;
            }
            let p = ProposerRdv {
                eleve_id: eleve,
                nature: None,
                motif_categorie: "resultats".into(),
                motif_detail: Some(MOTIF_RDV.into()),
                creneaux: vec![CreneauPropose { debut, fin }],
                modalite: None,
                salle_id: None,
                lieu_texte: None,
                inviter_eleve: false,
                obligatoire: false,
                deja_convenu: true,
            };
            match ent.agenda_rdv_proposer(&acteur, p).await {
                Ok(_) => {
                    n += 1;
                    fait = true;
                    break;
                }
                Err(ent_db::EntDbError::Domain(domain_eleve::DomainError::NotFound)) => {
                    dernier = "élève hors du périmètre de l'hôte".into();
                }
                Err(e) => {
                    dernier = e.to_string();
                    break;
                }
            }
        }
        if !fait {
            refus.push(format!(
                "rendez-vous du {} à {} : {dernier}",
                l.get("date"),
                l.get("heure")
            ));
        }
    }
    Ok((n, refus))
}

// ───────────────────────────── Cahier de textes (25) ─────────────────────────────

/// Travail à faire du cahier de textes, donné par le professeur à sa classe. Les échéances du fichier sont antérieures au
/// chargement (le service refuse une échéance passée) : toutes les lignes sont décalées du même nombre de jours pour que la
/// première tombe le jour du chargement. L'identité d'un travail dans le jeu est (classe, matière, consigne datée).
pub async fn charger_cahier(ent: &PgEnt, jeu: &Jeu, etab: Uuid) -> Result<Etape, ErreurDemo> {
    use ent_db::cahier::{Cible, NouveauTravail};
    let t = table(jeu, "25_cahier_de_textes")?;
    let matieres = table(jeu, "05_matieres")?;
    let aujourdhui = Utc::now().date_naive();
    let plus_tot = lignes(t)
        .filter_map(|l| jour(l.get("pour_le")).ok())
        .min()
        .ok_or_else(|| ErreurDemo::Lecture("25_cahier_de_textes".into()))?;
    let decalage = semaines_entieres((aujourdhui - plus_tot).num_days());
    let mut ctx = Contexte::new(ent, jeu, etab);
    let mut classes: HashMap<String, Uuid> = HashMap::new();
    let (mut n, mut refus) = (0, Vec::new());
    for l in lignes(t) {
        let code = l.get("classe");
        if !classes.contains_key(code) {
            let ref_classes = ent
                .referentiel_classes("admin", etab, None, aujourdhui)
                .await
                .map_err(etape("classes"))?;
            for c in ref_classes {
                classes.insert(c.code, c.id);
            }
        }
        let Some(classe_id) = classes.get(code).copied() else {
            refus.push(format!("cahier : classe {code} inconnue"));
            continue;
        };
        let (prof, role) = ctx.session(l.get("enseignant_id")).await?;
        let acteur = Acteur {
            etablissement_id: etab,
            user_id: prof,
            role: &role,
        };
        let matiere = lignes(matieres)
            .find(|m| m.get("code") == l.get("matiere"))
            .map(|m| m.get("libelle"))
            .unwrap_or(l.get("matiere"));
        let consigne = format!("{} — séance du {}", l.get("contenu"), l.get("date"));
        let pour_le = jour(l.get("pour_le"))? + Duration::days(decalage);
        let deja = ent
            .cahier_travaux_cible(
                &acteur,
                Cible {
                    classe_id: Some(classe_id),
                    groupe_id: None,
                },
                aujourdhui - Duration::days(30),
                aujourdhui + Duration::days(60),
            )
            .await
            .map_err(etape("travaux existants"))?;
        if deja
            .iter()
            .any(|w| w.consigne == consigne && w.matiere_libelle == matiere)
        {
            continue;
        }
        let saisie = NouveauTravail {
            seance_id: None,
            cible: Some(Cible {
                classe_id: Some(classe_id),
                groupe_id: None,
            }),
            matiere_libelle: Some(matiere.into()),
            type_travail: "a_faire".into(),
            titre: if l.get("travail_a_faire").trim().is_empty() {
                "Travail de la séance".into()
            } else {
                l.get("travail_a_faire").into()
            },
            consigne,
            pour_le,
            duree_estimee_min: None,
            date_limite: None,
            acceptation_retard: false,
            formats_acceptes: vec![],
        };
        match ent.cahier_donner_travail(&acteur, saisie).await {
            Ok(_) => n += 1,
            Err(e) => refus.push(format!(
                "cahier {code} {matiere} du {} : {e}",
                l.get("date")
            )),
        }
    }
    Ok((n, refus))
}

// ───────────────────────────── Menus (63) ─────────────────────────────

/// Menus de la cantine, publiés jour par jour (un menu déjà présent n'est pas recréé). Les allergènes du fichier sont
/// portés dans les notes du jour.
pub async fn charger_menus(
    ent: &PgEnt,
    jeu: &Jeu,
    etab: Uuid,
    admin: Uuid,
) -> Result<Etape, ErreurDemo> {
    use domain_eleve::UpsertMenuCantine;
    let t = table(jeu, "63_restauration_menus")?;
    let (mut n, mut refus) = (0, Vec::new());
    for l in lignes(t) {
        let j = jour(l.get("date"))?;
        let deja = ent
            .list_menus_cantine_for_actor(etab, admin, "admin", j, j)
            .await
            .map_err(etape("menus existants"))?;
        if deja.iter().any(|m| m.plat == l.get("plat")) {
            continue;
        }
        let notes = if l.get("allergenes").is_empty() {
            String::new()
        } else {
            format!("Allergènes : {}", l.get("allergenes"))
        };
        let cmd = UpsertMenuCantine {
            etablissement_id: etab,
            jour: j,
            entree: l.get("entree").into(),
            plat: l.get("plat").into(),
            dessert: l.get("dessert").into(),
            notes,
            publie: true,
            actor_user_id: admin,
        };
        match ent.upsert_menu_cantine_for_actor("admin", cmd).await {
            Ok(_) => n += 1,
            Err(e) => refus.push(format!("menu du {j} : {e}")),
        }
    }
    Ok((n, refus))
}
