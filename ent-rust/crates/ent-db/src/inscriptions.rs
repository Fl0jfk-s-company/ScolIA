//! Admissions, préinscriptions, inscriptions et réinscriptions (socle 2, lot S2-3 ;
//! D-013, D-014, D-017 ; INS-01 → INS-15).
//!
//! * **Campagnes** (admission, réinscription) paramétrées par l'établissement :
//!   année cible, dates, niveaux (capacité), pièces.
//! * **Préinscription par la famille** : e-mail **vérifié** (code à 6 chiffres ou
//!   session existante, passkey comprise) **avant tout affichage** ; la réponse
//!   au démarrage est identique que le compte existe ou non (anti-énumération) ;
//!   « Utiliser mes informations ? » ; l'établissement reçoit **sa propre copie**
//!   du formulaire, rien d'autre.
//! * **Instruction** (pièces, étapes, commentaires, relances), **décision** ★,
//!   **validation** ★ : création de l'élève, des personnes, foyers et liens (S2-1)
//!   et publication de `inscription.validee` dans l'outbox (S2-0), dans la même
//!   transaction. Les effets inter-domaines (affectation, invitations, accueil)
//!   sont des **consommateurs** (`inscriptions_reactions.rs`).
//! * **Coordonnées bancaires** à la validation seulement : IBAN d'un autre
//!   établissement reproposé **masqué** si l'identité a été réutilisée ; un
//!   **nouveau mandat SEPA** est toujours signé.
//! * **Réinscription** : dossiers préparés à l'ouverture de la campagne, confirmés
//!   (ou départ annoncé) par les responsables, validés par l'administration.
//!
//! Droits : moteur D-017 (`inscriptions.gerer`, `inscriptions.decider`, `inscriptions.valider`) ; familles
//! par le jeton de préinscription (e-mail vérifié) ou par le lien actif (S2-1).
//! Toute requête est bornée à l'établissement ; une référence d'un autre
//! établissement répond « introuvable ».

// Lignes SQL lues en tuples (requêtes ponctuelles) : types longs assumés.
#![allow(clippy::type_complexity)]

use chrono::{DateTime, Datelike, Duration, NaiveDate, Utc};
use domain_eleve::{normalize_iban, plan_creer_mandat_sepa, CreerMandatSepa, DomainError};
use ent_auth::{generate_reset_token, hash_token, Action, Role};
use ent_events::{types, AggregateKind, MetierEventDraft};
use ent_mail::OutgoingMail;
use ent_types::inscriptions::*;
use ent_types::inscriptions_decisions::DecisionCompleteBody;
use serde_json::{json, Value};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::champs_chiffres::ChampsSensibles;
use crate::dossier_personnes::{self, PersonneSaisie};
use crate::eleve_ports;
use crate::inscriptions_etats::{self, verifier_transition, Cause};
use crate::inscriptions_modele;
use crate::outbox::Publier;
use crate::pg_err::map_sqlx;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Message affiché à la famille dans tous les cas (D-014).
pub const MESSAGE_CONFIDENTIALITE: &str = "Les informations saisies ici ne sont transmises qu'à cet établissement. Aucune donnée n'est partagée avec un autre établissement sans votre accord.";
/// Réponse au démarrage : identique que le compte existe ou non.
pub const MESSAGE_DEMARRER: &str = "Un code de vérification a été envoyé à cette adresse s'il est possible d'y écrire. Saisissez-le pour continuer.";
pub const CODE_TTL_MINUTES: i64 = 15;
pub const CODE_ESSAIS_MAX: i16 = 5;
pub const JETON_TTL_MINUTES: i64 = 120;
/// Délai minimal entre deux relances de pièces manquantes (INS-15).
pub const RELANCE_DELAI_JOURS: i64 = 3;
/// Dossiers déposés au plus par e-mail et par campagne (anti-abus).
pub const DOSSIERS_MAX_PAR_DEPOSANT: i64 = 10;

const T_DEMANDE: &str = "ent_mandat_sepa_demande";
const T_MANDAT: &str = "ent_fac_sepa_mandat";

pub const STATUTS_DOSSIER: [&str; 9] = [
    "brouillon",
    "deposee",
    "en_instruction",
    "incomplet",
    "liste_attente",
    "admis",
    "refuse",
    "validee",
    "desistement",
];

/// Message **neutre** : celui d'une modification concurrente. Il sert aussi à refuser une action de la famille
/// tant qu'une décision non publiée est en cours sur son dossier : il ne dit rien de cette décision (D-069 règle 1).
pub(crate) const EN_COURS_DE_MODIFICATION: &str =
    "le dossier est en cours de modification : réessayez dans quelques instants";

pub(crate) fn db(err: sqlx::Error) -> EntDbError {
    // Concurrence : un échec de sérialisation (40001) et un verrou refusé (55P03) sont un **conflit** à rejouer. Un
    // **interblocage (40P01)** n'en est plus un (passe 4, F5) : l'ordre des verrous étant unique, il signale un défaut
    // technique ; il garde sa classe SQLSTATE (`DomainError::Reessayer`, 503), distincte d'un conflit métier, et aucun test
    // ne l'accepte. Décision concurrente sur la même chaîne (violation d'unicité sur `ent_inscription_decision_*_uq`) :
    // conflit à rejouer, jamais une erreur technique (D-069 F1).
    if let sqlx::Error::Database(d) = &err {
        let code = d.code();
        let code = code.as_deref().unwrap_or("");
        if code == "40001" || code == "55P03" {
            return EntDbError::ConflitDossier(EN_COURS_DE_MODIFICATION);
        }
        if code == "23505"
            && d.constraint().is_some_and(|c| {
                c == "ent_inscription_decision_racine_uq"
                    || c == "ent_inscription_decision_successeur_uq"
            })
        {
            return EntDbError::ConflitDossier(
                "une autre décision vient d'être prise sur ce dossier : relisez-le",
            );
        }
    }
    EntDbError::Domain(map_sqlx("inscriptions", err))
}

pub(crate) fn invalide(msg: &'static str) -> EntDbError {
    EntDbError::SaisieInvalide(msg)
}

pub(crate) fn conflit(msg: &'static str) -> EntDbError {
    EntDbError::ConflitDossier(msg)
}

pub(crate) fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

/// Jeton de préinscription absent, inconnu, expiré ou d'un autre établissement.
fn jeton_invalide() -> EntDbError {
    EntDbError::Auth(ent_auth::AuthError::InvalidSession)
}

pub(crate) fn opt(v: &Option<String>) -> Option<String> {
    v.as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
}

fn borne(v: Option<String>, max: usize, msg: &'static str) -> Result<Option<String>, EntDbError> {
    match v {
        Some(s) if s.chars().count() > max => Err(invalide(msg)),
        o => Ok(o),
    }
}

/// E-mail normalisé (minuscules) ou erreur de format.
pub fn normaliser_email(e: &str) -> Result<String, EntDbError> {
    let e = e.trim().to_lowercase();
    let ok = e.len() <= 254
        && e.split_once('@')
            .map(|(a, d)| {
                !a.is_empty() && d.contains('.') && !d.starts_with('.') && !d.ends_with('.')
            })
            .unwrap_or(false)
        && !e.chars().any(char::is_whitespace);
    if ok {
        Ok(e)
    } else {
        Err(invalide("adresse e-mail mal formée"))
    }
}

/// `FR76 •••• 1234` : quatre premiers et quatre derniers caractères seulement.
pub fn masquer_iban(iban: &str) -> String {
    let c: Vec<char> = iban.chars().filter(|c| !c.is_whitespace()).collect();
    if c.len() < 8 {
        return "••••".into();
    }
    let debut: String = c[..4].iter().collect();
    let fin: String = c[c.len() - 4..].iter().collect();
    format!("{debut} •••• {fin}")
}

fn initiales(nom: &str) -> String {
    nom.split_whitespace()
        .filter_map(|m| m.chars().next())
        .map(|c| format!("{}.", c.to_uppercase()))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Code à 6 chiffres (aléatoire du système, via un UUID v4).
fn code_six_chiffres() -> String {
    let b = Uuid::new_v4().into_bytes();
    let n = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) % 1_000_000;
    format!("{n:06}")
}

/// Empreinte d'un code de vérification : HMAC-SHA-256 sous un secret serveur
/// (`ENT_SECRETS_KEY`, usage dédié). Un code à 6 chiffres n'a que 10⁶ valeurs : sans
/// secret, une base volée permettrait de le retrouver par force brute (I0, §2.2 pt 20).
fn empreinte_code_avec(
    secret: &ent_auth::SecretBox,
    demande_id: Uuid,
    code: &str,
) -> Result<String, EntDbError> {
    Ok(secret.hmac_hex(
        "preinscription-code-v1",
        format!("{demande_id}:{}", code.trim()).as_bytes(),
    )?)
}

/// Fail-closed hors labo/test si le secret serveur manque.
fn empreinte_code(demande_id: Uuid, code: &str) -> Result<String, EntDbError> {
    empreinte_code_avec(&ent_auth::SecretBox::from_env()?, demande_id, code)
}

/// `"2027-2028"` (années consécutives).
pub fn annee_cible_valide(a: &str) -> bool {
    let Some((d, f)) = a.split_once('-') else {
        return false;
    };
    match (d.parse::<i32>(), f.parse::<i32>()) {
        (Ok(d), Ok(f)) => d.to_string().len() == 4 && f == d + 1,
        _ => false,
    }
}

pub(crate) fn bornee(
    v: Option<String>,
    max: usize,
    msg: &'static str,
) -> Result<Option<String>, EntDbError> {
    match v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(s) if s.chars().count() <= max => Ok(Some(s)),
        Some(_) => Err(invalide(msg)),
    }
}

fn regime_valide(r: &Option<String>) -> Result<Option<String>, EntDbError> {
    match opt(r) {
        None => Ok(None),
        Some(r) if ["externe", "demi_pension", "interne"].contains(&r.as_str()) => Ok(Some(r)),
        Some(_) => Err(invalide("régime inconnu (externe, demi_pension, interne)")),
    }
}

fn lien_valide(l: &Option<String>) -> Result<String, EntDbError> {
    match opt(l) {
        None => Ok("autre".into()),
        Some(l) if ["mere", "pere", "tuteur", "autre"].contains(&l.as_str()) => Ok(l),
        Some(_) => Err(invalide("lien inconnu (mere, pere, tuteur, autre)")),
    }
}

/// Élève du formulaire, normalisé.
pub fn normaliser_eleve(e: &EleveFormulaireDto) -> Result<EleveFormulaireDto, EntDbError> {
    let nom = e.nom.trim().to_string();
    let prenom = e.prenom.trim().to_string();
    if nom.is_empty()
        || nom.chars().count() > 120
        || prenom.is_empty()
        || prenom.chars().count() > 120
    {
        return Err(invalide(
            "nom et prénom de l'élève obligatoires (120 caractères au plus)",
        ));
    }
    let sexe = match opt(&e.sexe).map(|s| s.to_uppercase()) {
        None => None,
        Some(s) if s == "F" || s == "M" => Some(s),
        Some(_) => return Err(invalide("sexe : F ou M")),
    };
    if let Some(d) = e.date_naissance {
        let annee = Utc::now().year();
        if d.year() < annee - 30 || d.year() > annee {
            return Err(invalide("date de naissance invraisemblable"));
        }
    }
    let ine = match opt(&e.ine) {
        None => None,
        Some(i) => Some(domain_eleve::normalize_ine(&i).map_err(|_| invalide("INE invalide"))?),
    };
    Ok(EleveFormulaireDto {
        nom,
        prenom,
        date_naissance: e.date_naissance,
        sexe,
        ine,
        niveau_demande: borne(opt(&e.niveau_demande), 40, "niveau trop long")?,
        regime_demande: regime_valide(&e.regime_demande)?,
        etablissement_origine: borne(
            opt(&e.etablissement_origine),
            200,
            "établissement d'origine trop long",
        )?,
        lieu_naissance: borne(opt(&e.lieu_naissance), 120, "lieu de naissance trop long")?,
        parcours_demande: borne(opt(&e.parcours_demande), 40, "filière trop longue")?,
    })
}

/// Responsable du formulaire, normalisé (mêmes règles que les personnes, S2-1).
pub fn normaliser_responsable(
    r: &ResponsableFormulaireDto,
) -> Result<ResponsableFormulaireDto, EntDbError> {
    let s = PersonneSaisie {
        nom: r.nom.clone(),
        prenom: r.prenom.clone(),
        civilite: r.civilite.clone(),
        email: r.email.clone(),
        telephone: r.telephone.clone(),
        telephone_2: None,
        adresse: r.adresse.clone(),
    }
    .normaliser()?;
    // D-014 : parents séparés → un e-mail par parent obligatoire.
    if !r.meme_foyer && s.email.is_none() {
        return Err(invalide(
            "parents séparés : un e-mail par parent est obligatoire",
        ));
    }
    Ok(ResponsableFormulaireDto {
        nom: s.nom,
        prenom: s.prenom,
        civilite: s.civilite,
        email: s.email,
        telephone: s.telephone,
        adresse: s.adresse,
        lien: Some(lien_valide(&r.lien)?),
        meme_foyer: r.meme_foyer,
        autorite_parentale: r.autorite_parentale,
        reserve: match &r.reserve {
            None => None,
            Some(d) => {
                let n = reserve_depuis_dto(d).normaliser()?;
                Some(ReserveResponsableDto {
                    adresse_a_proteger: n.adresse_a_proteger,
                    ne_pas_solliciter: n.ne_pas_solliciter,
                    ne_pas_solliciter_ref: n.ne_pas_solliciter_ref,
                    langue: n.langue,
                    besoin_interprete: n.besoin_interprete,
                    organisme: n.organisme,
                    nature_code: n.nature_code,
                })
            }
        },
    })
}

pub(crate) fn reserve_depuis_dto(d: &ReserveResponsableDto) -> dossier_personnes::ReserveDeclaree {
    dossier_personnes::ReserveDeclaree {
        adresse_a_proteger: d.adresse_a_proteger,
        ne_pas_solliciter: d.ne_pas_solliciter,
        ne_pas_solliciter_ref: d.ne_pas_solliciter_ref.clone(),
        langue: d.langue.clone(),
        besoin_interprete: d.besoin_interprete,
        organisme: d.organisme.clone(),
        nature_code: d.nature_code.clone(),
    }
}

/// Transitions d'instruction admises (personnel, `inscriptions.gerer`).
pub fn transition_instruction_admise(de: &str, vers: &str) -> bool {
    matches!(
        (de, vers),
        ("deposee", "en_instruction")
            | ("deposee", "incomplet")
            | ("en_instruction", "incomplet")
            | ("incomplet", "en_instruction")
            | ("liste_attente", "en_instruction")
    )
}

/// Décision possible depuis cet état (admission seulement).
pub fn decision_admise(de: &str) -> bool {
    matches!(
        de,
        "deposee" | "en_instruction" | "incomplet" | "liste_attente"
    )
}

/// Blocage, levée et annulation d'une validation : poser un blocage relève de la gestion, le
/// lever ou annuler une validation d'une décision.
pub fn actions_blocage(etat: &str, statut: &str, gerer: bool, decider: bool) -> Vec<String> {
    let mut a = Vec::new();
    if etat == "bloque_desaccord" {
        if decider {
            a.push("debloquer".to_string());
        }
    } else if gerer && !matches!(statut, "validee" | "refuse" | "desistement" | "brouillon") {
        a.push("bloquer".to_string());
    }
    if decider && etat == "validee" {
        a.push("annuler_validation".to_string());
    }
    a
}

/// Actions proposées au personnel pour un dossier (le serveur revérifie tout).
pub fn actions_personnel(
    nature: &str,
    statut: &str,
    gerer: bool,
    decider: bool,
    valider: bool,
) -> Vec<String> {
    let mut a = Vec::new();
    let ouvert = !matches!(statut, "validee" | "refuse" | "desistement" | "brouillon");
    if gerer && ouvert {
        a.push("commenter".into());
        a.push("pieces".into());
        a.push("relancer".into());
        for vers in ["en_instruction", "incomplet"] {
            if transition_instruction_admise(statut, vers) {
                a.push(format!("statut:{vers}"));
            }
        }
    }
    if decider && nature == "admission" && decision_admise(statut) {
        a.push("decider".into());
    }
    if valider {
        let validable = match nature {
            "admission" => statut == "admis",
            _ => matches!(statut, "deposee" | "en_instruction"),
        };
        if validable {
            a.push("valider".into());
        }
    }
    a
}

// ---------------------------------------------------------------------------
// Lignes SQL
// ---------------------------------------------------------------------------

#[derive(sqlx::FromRow, Clone)]
pub(crate) struct CampagneRow {
    pub(crate) id: Uuid,
    pub(crate) nature: String,
    pub(crate) libelle: String,
    pub(crate) annee_cible: String,
    pub(crate) statut: String,
    pub(crate) date_ouverture: Option<NaiveDate>,
    pub(crate) date_cloture: Option<NaiveDate>,
    pub(crate) message_famille: Option<String>,
    pub(crate) annee_id: Option<Uuid>,
    pub(crate) version: i32,
    pub(crate) accord_responsables: String,
    pub(crate) decision_requise: bool,
    pub(crate) motif_communique: String,
    pub(crate) mode_reinscription: Option<String>,
    pub(crate) date_limite_famille: Option<NaiveDate>,
    pub(crate) date_cloture_depot: Option<NaiveDate>,
    pub(crate) delai_reponse_jours: Option<i16>,
    pub(crate) delai_annulation_validation_h: i16,
    pub(crate) page_publique: bool,
    pub(crate) au_fil_de_l_eau: bool,
    pub(crate) demande_lieu_naissance: bool,
    pub(crate) demande_filiere: bool,
    // Colonne renvoyée par la requête (FromRow) mais non exploitée pour l'instant.
    #[allow(dead_code)]
    pub(crate) site_id: Option<Uuid>,
}

pub(crate) const COLS_CAMPAGNE: &str =
    "id, nature, libelle, annee_cible, statut, date_ouverture, date_cloture, message_famille,
     annee_id, version, accord_responsables, decision_requise, motif_communique,
     mode_reinscription, date_limite_famille, date_cloture_depot, delai_reponse_jours,
     delai_annulation_validation_h, page_publique, au_fil_de_l_eau, site_id,
     demande_lieu_naissance, demande_filiere";

#[derive(sqlx::FromRow, Clone)]
pub(crate) struct DossierRow {
    pub(crate) id: Uuid,
    pub(crate) campagne_id: Uuid,
    pub(crate) nature: String,
    pub(crate) statut: String,
    pub(crate) eleve_id: Option<Uuid>,
    pub(crate) eleve_nom: String,
    pub(crate) eleve_prenom: String,
    pub(crate) eleve_date_naissance: Option<NaiveDate>,
    pub(crate) eleve_sexe: Option<String>,
    pub(crate) eleve_ine: Option<String>,
    pub(crate) niveau_demande: Option<String>,
    pub(crate) regime_demande: Option<String>,
    pub(crate) parcours_demande: Option<String>,
    pub(crate) etablissement_origine: Option<String>,
    pub(crate) eleve_lieu_naissance: Option<String>,
    pub(crate) classe_cible_id: Option<Uuid>,
    pub(crate) deposant_email: Option<String>,
    pub(crate) reutilise_identite: bool,
    pub(crate) decision_motif: Option<String>,
    pub(crate) depose_le: Option<DateTime<Utc>>,
    pub(crate) valide_le: Option<DateTime<Utc>>,
    pub(crate) derniere_relance_le: Option<DateTime<Utc>>,
    pub(crate) etat: String,
    pub(crate) etat_avant_blocage: Option<String>,
    pub(crate) reference: String,
    pub(crate) demarche_id: Uuid,
    pub(crate) echeance_famille: Option<NaiveDate>,
    pub(crate) rang_attente: Option<i32>,
}

pub(crate) const COLS_DOSSIER: &str =
    "id, campagne_id, nature, statut, eleve_id, eleve_nom, eleve_prenom,
    eleve_date_naissance, eleve_sexe, eleve_ine, niveau_demande, regime_demande,
    parcours_demande, etablissement_origine, eleve_lieu_naissance, classe_cible_id, deposant_email,
    reutilise_identite, decision_motif, depose_le, valide_le, derniere_relance_le,
    etat, etat_avant_blocage, reference, demarche_id, echeance_famille, NULL::int AS rang_attente";

#[derive(sqlx::FromRow, Clone)]
pub(crate) struct ResponsableRow {
    id: Uuid,
    rang: i16,
    nom: String,
    prenom: Option<String>,
    civilite: Option<String>,
    email: Option<String>,
    telephone: Option<String>,
    adresse: Option<String>,
    lien: String,
    meme_foyer: bool,
    autorite_parentale: bool,
    personne_id: Option<Uuid>,
    ne_pas_solliciter: bool,
    ne_pas_solliciter_ref: Option<String>,
    adresse_a_proteger: bool,
    adresse_protegee: Option<String>,
    langue: Option<String>,
    besoin_interprete: bool,
    organisme: Option<String>,
    nature_code: Option<String>,
}

const COLS_RESPONSABLE: &str = "id, rang, nom, prenom, civilite, email, telephone, adresse, lien,
    meme_foyer, autorite_parentale, personne_id, ne_pas_solliciter, ne_pas_solliciter_ref,
    adresse_a_proteger, adresse_protegee, langue, besoin_interprete, organisme, nature_code";

/// Qui lit un dossier d'inscription.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum LecteurDossier {
    Personnel,
    /// Compte de la famille ; `None` : adresse vérifiée par un code, sans compte.
    Famille(Option<Uuid>),
}

impl ResponsableRow {
    /// Ce qu'un responsable voit de l'autre : son nom et sa qualité, rien qui permette de le joindre ou de le trouver.
    fn masquer_coordonnees(&mut self) {
        self.civilite = None;
        self.email = None;
        self.telephone = None;
        self.adresse = None;
        // Valeur neutre : « même foyer » ou non renseigne déjà sur l'adresse.
        self.meme_foyer = false;
    }

    /// Déclaration remise au socle 4 (le premier responsable est payeur à 100 %, comme avant).
    /// Une adresse à protéger est descellée ici pour le seul port, qui la reparque scellée.
    fn declaration(&self) -> Result<dossier_personnes::DeclarationResponsable, EntDbError> {
        let adresse = if self.adresse_a_proteger {
            ChampsSensibles::depuis_env()
                .ouvrir_opt(
                    "ent_inscription_responsable",
                    "adresse_protegee",
                    self.id,
                    self.adresse_protegee.clone(),
                )
                .map_err(EntDbError::Domain)?
        } else {
            self.adresse.clone()
        };
        let reference = ChampsSensibles::depuis_env()
            .ouvrir_opt(
                "ent_inscription_responsable",
                "ne_pas_solliciter_ref",
                self.id,
                self.ne_pas_solliciter_ref.clone(),
            )
            .map_err(EntDbError::Domain)?;
        Ok(dossier_personnes::DeclarationResponsable {
            cle: self.id,
            rang: self.rang,
            nom: self.nom.clone(),
            prenom: self.prenom.clone(),
            civilite: self.civilite.clone(),
            email: self.email.clone(),
            telephone: self.telephone.clone(),
            adresse,
            lien: self.lien.clone(),
            meme_foyer: self.meme_foyer,
            autorite_parentale: self.autorite_parentale,
            droits: dossier_personnes::DroitsDeclares {
                notes: false,
                vs: false,
                justifier: false,
                sorties: false,
            },
            payeur: self.rang == 1,
            part_paiement: if self.rang == 1 { Some(100) } else { None },
            reserve: dossier_personnes::ReserveDeclaree {
                adresse_a_proteger: self.adresse_a_proteger,
                ne_pas_solliciter: self.ne_pas_solliciter,
                ne_pas_solliciter_ref: reference,
                langue: self.langue.clone(),
                besoin_interprete: self.besoin_interprete,
                organisme: self.organisme.clone(),
                nature_code: self.nature_code.clone(),
            },
        })
    }
}

#[derive(Default)]
struct PlanRapprochement {
    eleve_existant: Option<Uuid>,
    /// Choix humains, transmis tels quels au port `integrer_declaration` du socle 4.
    resolutions: Vec<dossier_personnes::Resolution>,
}

struct DroitsLien {
    notes: bool,
    vs: bool,
    justifier: bool,
    sorties: bool,
}

/// Contexte d'un jeton de préinscription valide.
#[derive(Debug, Clone)]
pub struct Verifie {
    pub email: String,
    pub user_id: Option<Uuid>,
    /// Jeton issu d'une **session authentifiée** (passkey / mot de passe), non d'un simple
    /// code reçu par e-mail. Seul ce cas ouvre les données d'un autre établissement (B-03).
    pub par_session: bool,
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn publier(
    conn: &mut PgConnection,
    etab: Uuid,
    type_name: &str,
    aggregate: AggregateKind,
    aggregate_id: Uuid,
    eleve_id: Option<Uuid>,
    payload: Value,
    actor: Option<Uuid>,
) -> Result<ent_events::MetierEvent, EntDbError> {
    Ok(conn
        .publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: type_name.to_string(),
            aggregate,
            aggregate_id,
            eleve_id,
            payload,
            actor_user_id: actor.map(|a| a.to_string()),
        })
        .await?)
}

#[allow(clippy::too_many_arguments)]
pub(crate) async fn suivi_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    dossier_id: Uuid,
    kind: &str,
    statut: Option<(&str, &str)>,
    texte: Option<&str>,
    visible_famille: bool,
    auteur: Option<Uuid>,
) -> Result<(), EntDbError> {
    // Décision en cours d'écriture sur ce dossier (posée par `decider_tx`) : la ligne lui est rattachée, et la
    // famille ne la lit qu'une fois cette décision publiée (D-069 règle 1).
    sqlx::query(
        "INSERT INTO ent_inscription_suivi_dossier
            (id, etablissement_id, dossier_id, kind, statut_avant, statut_apres, texte,
             visible_famille, auteur_user_id, decision_id)
         VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,
                 COALESCE(
                    CASE WHEN split_part(COALESCE(current_setting('ent.suivi_decision', true), ''), '|', 1) = $3::text
                         THEN NULLIF(split_part(current_setting('ent.suivi_decision', true), '|', 2), '')::uuid
                    END,
                    -- Hors écriture d'une décision : la ligne se rattache à la décision **non publiée qui termine la
                    -- chaîne** (s'il y en a une) et ne se lit qu'avec elle (D-069 F4).
                    (SELECT x.id FROM ent_inscription_decision x
                      WHERE x.etablissement_id = $2 AND x.dossier_id = $3 AND x.publiee_le IS NULL
                        AND x.caduque_le IS NULL
                        AND NOT EXISTS (SELECT 1 FROM ent_inscription_decision y WHERE y.remplace_decision_id = x.id))))",
    )
    .bind(Uuid::new_v4())
    .bind(etab)
    .bind(dossier_id)
    .bind(kind)
    .bind(statut.map(|s| s.0))
    .bind(statut.map(|s| s.1))
    .bind(texte)
    .bind(visible_famille)
    .bind(auteur)
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

pub(crate) async fn dossier_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<DossierRow, EntDbError> {
    // Passe 4 : les offres du dossier d'abord (verrou consultatif), puis le dossier (`FOR NO KEY UPDATE`) — l'ordre unique
    // est posé en **un seul point** (`verrouiller_dans_l_ordre_tx`). Un dossier qui n'existe pas ne verrouille rien.
    crate::inscriptions_attente::verrouiller_dossiers_tx(conn, etab, None, &[id], &[]).await?;
    sqlx::query_as::<_, DossierRow>(&format!(
        "SELECT {COLS_DOSSIER} FROM ent_inscription_dossier
          WHERE etablissement_id = $1 AND id = $2"
    ))
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .ok_or_else(introuvable)
}

/// **Seul point d'écriture de l'état d'un dossier** (§7.1 à §7.3) : vérifie la transition dans la
/// table de [`inscriptions_etats`], pose l'état (le déclencheur de la migration 304 tient la
/// colonne historique `statut` d'accord), recalcule l'échéance de la famille (en tenant compte
/// des fermetures du secrétariat), clôt le dossier s'il est terminal et écrit le suivi.
/// Renvoie la ligne à jour pour enchaîner deux transitions dans la même transaction.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn transitionner_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    d: &DossierRow,
    vers: &str,
    cause: Cause,
    texte: Option<&str>,
    auteur: Option<Uuid>,
) -> Result<DossierRow, EntDbError> {
    verifier_transition(&d.nature, &d.etat, vers, cause).map_err(conflit)?;
    if d.etat == "bloque_desaccord"
        && !inscriptions_etats::retour_de_blocage_admis(d.etat_avant_blocage.as_deref(), vers)
    {
        return Err(conflit(
            "le dossier ne revient qu'à l'état d'avant le blocage, ou se clôt",
        ));
    }
    let avant_blocage = (vers == "bloque_desaccord").then(|| d.etat.clone());
    let delai: Option<i16> = sqlx::query_scalar(
        "SELECT delai_reponse_jours FROM ent_inscription_campagne WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(d.campagne_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    let garde_echeance = vers == "bloque_desaccord";
    let echeance = match inscriptions_etats::delai_famille_jours(vers, delai) {
        Some(n) => {
            let jour: NaiveDate = sqlx::query_scalar("SELECT (ent_aujourdhui_etab($2) + $1::int)")
                .bind(i32::try_from(n).unwrap_or(8))
                .bind(etab)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
            Some(inscriptions_modele::echeance_effective_tx(conn, etab, jour).await?)
        }
        None => None,
    };
    let clos = inscriptions_etats::est_terminal(&d.nature, vers) || vers == "sans_suite";
    sqlx::query(
        "UPDATE ent_inscription_dossier
            SET etat = $3, etat_avant_blocage = $4,
                echeance_famille = CASE WHEN $5 THEN echeance_famille ELSE $6 END,
                clos_le = CASE WHEN $7 THEN now() ELSE NULL END,
                motif_cloture = CASE WHEN $7 THEN left($8, 1000) ELSE NULL END,
                updated_at = now()
          WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(d.id)
    .bind(vers)
    .bind(&avant_blocage)
    .bind(garde_echeance)
    .bind(echeance)
    .bind(clos)
    .bind(texte)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    suivi_tx(
        &mut *conn,
        etab,
        d.id,
        "statut",
        Some((&d.etat, vers)),
        texte,
        true,
        auteur,
    )
    .await?;
    let mut n = d.clone();
    n.etat = vers.to_string();
    n.etat_avant_blocage = avant_blocage;
    if !garde_echeance {
        n.echeance_famille = echeance;
    }
    n.statut = match sqlx::query_scalar::<_, String>(
        "SELECT statut FROM ent_inscription_dossier WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(d.id)
    .fetch_one(&mut *conn)
    .await
    {
        Ok(s) => s,
        Err(e) => return Err(db(e)),
    };
    // I5 : propositions devenues sans objet, rangs en suite, suivant de la liste désigné (jamais décidé).
    crate::inscriptions_attente::apres_transition_tx(&mut *conn, etab, d, vers).await?;
    Ok(n)
}

pub(crate) async fn commit(tx: impl crate::tenant_tx::Validable) -> Result<(), EntDbError> {
    tx.valider().await.map_err(db)
}

// ---------------------------------------------------------------------------
// Service
// ---------------------------------------------------------------------------

/// La famille ne confirme plus après la date limite de la campagne. Une échéance propre au dossier (prolongation)
/// l'emporte si elle est plus tardive ; sans date réglée, rien n'est bloqué.
async fn date_limite_depassee_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    dossier: Uuid,
) -> Result<bool, EntDbError> {
    let depassee: Option<bool> = sqlx::query_scalar(
        "SELECT ent_aujourdhui_etab($1) > GREATEST(d.echeance_famille, c.date_limite_famille)
           FROM ent_inscription_dossier d
           JOIN ent_inscription_campagne c ON c.etablissement_id = d.etablissement_id AND c.id = d.campagne_id
          WHERE d.etablissement_id = $1 AND d.id = $2 AND c.date_limite_famille IS NOT NULL",
    )
    .bind(etab)
    .bind(dossier)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    Ok(depassee.unwrap_or(false))
}

impl PgEnt {
    pub(crate) async fn ins_exiger(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        a: Action,
    ) -> Result<(), EntDbError> {
        if self.a_action_etablissement(etab, actor, role, a).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    pub(crate) async fn ins_peut(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        a: Action,
    ) -> Result<bool, EntDbError> {
        self.a_action_etablissement(etab, actor, role, a).await
    }

    pub(crate) async fn ins_personnel(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(bool, bool, bool), EntDbError> {
        let g = self
            .ins_peut(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let d = self
            .ins_peut(etab, actor, role, Action::InscriptionsDecider)
            .await?;
        let v = self
            .ins_peut(etab, actor, role, Action::InscriptionsValider)
            .await?;
        if !g && !d && !v {
            return Err(EntDbError::Forbidden);
        }
        Ok((g, d, v))
    }

    // -- Campagnes -----------------------------------------------------------

    pub(crate) async fn campagne_dto(
        &self,
        etab: Uuid,
        r: CampagneRow,
        compteurs: bool,
    ) -> Result<CampagneDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let niveaux: Vec<(String, Option<i32>)> = sqlx::query_as(
            "SELECT code, capacite FROM ent_inscription_campagne_niveau
              WHERE etablissement_id = $1 AND campagne_id = $2 ORDER BY code",
        )
        .bind(etab)
        .bind(r.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let pieces: Vec<(String, String, bool)> = sqlx::query_as(
            "SELECT code_type, libelle, bloquante FROM ent_inscription_piece_regle
              WHERE etablissement_id = $1 AND campagne_id = $2 ORDER BY ordre, code_type",
        )
        .bind(etab)
        .bind(r.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let offres = if compteurs {
            self.offres_dto(etab, r.id).await?
        } else {
            Vec::new()
        };
        let parcours: Vec<(String, String)> = if r.demande_filiere {
            sqlx::query_as(
                "SELECT DISTINCT niveau_code, parcours_code FROM ent_inscription_offre
                  WHERE etablissement_id = $1 AND campagne_id = $2 AND parcours_code <> ''
                    AND archivee_le IS NULL AND ouverte_candidature ORDER BY 1, 2",
            )
            .bind(etab)
            .bind(r.id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        } else {
            Vec::new()
        };
        let formulaire = FormulaireCampagneDto {
            lieu_naissance: r.demande_lieu_naissance,
            filiere: r.demande_filiere,
            parcours: parcours
                .into_iter()
                .map(|(niveau, code)| ParcoursNiveauDto { niveau, code })
                .collect(),
        };
        let compteurs = if compteurs {
            let c: Vec<(String, i64)> = sqlx::query_as(
                "SELECT statut, count(*) FROM ent_inscription_dossier
                  WHERE etablissement_id = $1 AND campagne_id = $2 GROUP BY statut ORDER BY statut",
            )
            .bind(etab)
            .bind(r.id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            c.into_iter()
                .map(|(statut, nombre)| CompteurStatutDto { statut, nombre })
                .collect()
        } else {
            Vec::new()
        };
        Ok(CampagneDto {
            id: r.id,
            nature: r.nature,
            libelle: r.libelle,
            annee_cible: r.annee_cible,
            statut: r.statut,
            date_ouverture: r.date_ouverture,
            date_cloture: r.date_cloture,
            message_famille: r.message_famille,
            niveaux: niveaux
                .into_iter()
                .map(|(code, capacite)| NiveauCampagneDto { code, capacite })
                .collect(),
            pieces: pieces
                .into_iter()
                .map(|(code, libelle, obligatoire)| PieceCampagneDto {
                    code,
                    libelle,
                    obligatoire,
                })
                .collect(),
            compteurs,
            annee_id: r.annee_id,
            version: r.version,
            regles: ReglesCampagneDto {
                accord_responsables: r.accord_responsables,
                decision_requise: r.decision_requise,
                motif_communique: r.motif_communique,
                mode_reinscription: r.mode_reinscription,
                date_limite_famille: r.date_limite_famille,
                date_cloture_depot: r.date_cloture_depot,
                delai_reponse_jours: r.delai_reponse_jours,
                delai_annulation_validation_h: r.delai_annulation_validation_h,
                page_publique: r.page_publique,
                au_fil_de_l_eau: r.au_fil_de_l_eau,
            },
            offres,
            formulaire,
        })
    }

    pub(crate) async fn campagne_row(
        &self,
        etab: Uuid,
        id: Uuid,
    ) -> Result<CampagneRow, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        Self::campagne_row_tx(&mut tx, etab, id).await
    }

    /// Campagne lue sur la connexion de l'appelant (lecture cohérente : aucune autre connexion n'est ouverte).
    pub(crate) async fn campagne_row_tx(
        conn: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
    ) -> Result<CampagneRow, EntDbError> {
        sqlx::query_as::<_, CampagneRow>(&format!(
            "SELECT {COLS_CAMPAGNE} FROM ent_inscription_campagne WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(conn)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
    }

    fn valider_campagne(b: &CampagneBody) -> Result<(), EntDbError> {
        if !inscriptions_etats::NATURES.contains(&b.nature.as_str()) {
            return Err(invalide(
                "nature de campagne : admission, affectes, reinscription ou en_cours_annee",
            ));
        }
        if let Some(r) = &b.regles {
            inscriptions_modele::valider_regles(r, &b.nature)?;
        }
        if b.motif_modification
            .as_deref()
            .is_some_and(|m| m.chars().count() > 500)
        {
            return Err(invalide("motif de modification : 500 caractères au plus"));
        }
        let l = b.libelle.trim();
        if l.is_empty() || l.chars().count() > 160 {
            return Err(invalide(
                "libellé de campagne obligatoire (160 caractères au plus)",
            ));
        }
        if !annee_cible_valide(b.annee_cible.trim()) {
            return Err(invalide("année cible au format 2027-2028"));
        }
        if let (Some(o), Some(c)) = (b.date_ouverture, b.date_cloture) {
            if c < o {
                return Err(invalide("la clôture précède l'ouverture"));
            }
        }
        if b.message_famille
            .as_deref()
            .is_some_and(|m| m.chars().count() > 2000)
        {
            return Err(invalide("message aux familles trop long"));
        }
        let mut codes = std::collections::HashSet::new();
        for p in &b.pieces {
            let ok = !p.code.is_empty()
                && p.code.len() <= 40
                && p.code
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            if !ok || p.libelle.trim().is_empty() || p.libelle.chars().count() > 160 {
                return Err(invalide(
                    "pièce : code (a-z, 0-9, _) et libellé obligatoires",
                ));
            }
            if !codes.insert(p.code.clone()) {
                return Err(invalide("code de pièce en double"));
            }
        }
        let mut niv = std::collections::HashSet::new();
        for n in &b.niveaux {
            if n.code.trim().is_empty() || n.code.len() > 40 || n.capacite.is_some_and(|c| c < 0) {
                return Err(invalide("niveau : code obligatoire, capacité positive"));
            }
            if !niv.insert(n.code.trim().to_string()) {
                return Err(invalide("niveau en double"));
            }
        }
        Ok(())
    }

    async fn ecrire_details_campagne(
        conn: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
        b: &CampagneBody,
        actor: Uuid,
    ) -> Result<(), EntDbError> {
        sqlx::query("DELETE FROM ent_inscription_campagne_niveau WHERE etablissement_id = $1 AND campagne_id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        for n in &b.niveaux {
            sqlx::query(
                "INSERT INTO ent_inscription_campagne_niveau (campagne_id, etablissement_id, code, capacite)
                 VALUES ($1,$2,$3,$4)",
            )
            .bind(id)
            .bind(etab)
            .bind(n.code.trim())
            .bind(n.capacite)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        }
        // Pièces : le formulaire de campagne exprime code, libellé et caractère obligatoire ; ce sont des règles
        // « au dépôt, sans condition » (lot I3). Les règles à condition, de moment ou de portée particuliers,
        // posées par l'API des règles, ne sont jamais supprimées par ce formulaire.
        let regles: Vec<ent_types::inscriptions_pieces::ReglePieceDto> = b
            .pieces
            .iter()
            .map(|p| ent_types::inscriptions_pieces::ReglePieceDto {
                code_type: p.code.clone(),
                libelle: p.libelle.clone(),
                consigne: None,
                moment: "depot".into(),
                bloquante: p.obligatoire,
                portee: "dossier".into(),
                conditions: Vec::new(),
            })
            .collect();
        crate::inscriptions_pieces::ecrire_regles_tx(conn, etab, id, &regles, true).await?;
        // Les niveaux sont aussi des offres sans parcours : la capacité est tenue par l'offre.
        inscriptions_modele::synchroniser_offres_niveaux_tx(conn, etab, id, &b.niveaux, actor)
            .await?;
        Ok(())
    }

    /// INS-01 / INS-06 : créer une campagne (brouillon).
    pub async fn creer_campagne_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &CampagneBody,
    ) -> Result<CampagneDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        Self::valider_campagne(b)?;
        let id = Uuid::new_v4();
        let regles = b
            .regles
            .clone()
            .unwrap_or_else(|| inscriptions_modele::regles_par_defaut(&b.nature));
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee_id =
            inscriptions_modele::resoudre_annee_tx(&mut tx, etab, b.annee_cible.trim()).await?;
        sqlx::query(
            "INSERT INTO ent_inscription_campagne
                (id, etablissement_id, nature, libelle, annee_cible, date_ouverture, date_cloture,
                 message_famille, created_by_user_id, annee_id, accord_responsables, decision_requise,
                 motif_communique, mode_reinscription, date_limite_famille, date_cloture_depot,
                 delai_reponse_jours, delai_annulation_validation_h, page_publique, au_fil_de_l_eau)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20)",
        )
        .bind(id)
        .bind(etab)
        .bind(&b.nature)
        .bind(b.libelle.trim())
        .bind(b.annee_cible.trim())
        .bind(b.date_ouverture)
        .bind(b.date_cloture)
        .bind(opt(&b.message_famille))
        .bind(actor)
        .bind(annee_id)
        .bind(&regles.accord_responsables)
        .bind(regles.decision_requise)
        .bind(&regles.motif_communique)
        .bind(&regles.mode_reinscription)
        .bind(regles.date_limite_famille)
        .bind(regles.date_cloture_depot)
        .bind(regles.delai_reponse_jours)
        .bind(regles.delai_annulation_validation_h)
        .bind(regles.page_publique)
        .bind(regles.au_fil_de_l_eau)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        Self::ecrire_details_campagne(&mut tx, etab, id, b, actor).await?;
        inscriptions_modele::ecrire_version_tx(&mut tx, etab, id, Some("Création"), actor).await?;
        commit(tx).await?;
        let r = self.campagne_row(etab, id).await?;
        self.campagne_dto(etab, r, true).await
    }

    /// Modifier une campagne non fermée (niveaux et pièces : dossiers futurs seulement).
    pub async fn modifier_campagne_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &CampagneBody,
    ) -> Result<CampagneDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        Self::valider_campagne(b)?;
        let r = self.campagne_row(etab, id).await?;
        if r.statut == "fermee" {
            return Err(conflit("campagne fermée"));
        }
        if r.nature != b.nature {
            return Err(conflit("la nature d'une campagne ne change pas"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let annee_id =
            inscriptions_modele::resoudre_annee_tx(&mut tx, etab, b.annee_cible.trim()).await?;
        sqlx::query(
            "UPDATE ent_inscription_campagne SET libelle = $3, annee_cible = $4, date_ouverture = $5,
                    date_cloture = $6, message_famille = $7, annee_id = $8, updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(b.libelle.trim())
        .bind(b.annee_cible.trim())
        .bind(b.date_ouverture)
        .bind(b.date_cloture)
        .bind(opt(&b.message_famille))
        .bind(annee_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(g) = &b.regles {
            sqlx::query(
                "UPDATE ent_inscription_campagne SET accord_responsables = $3, decision_requise = $4,
                        motif_communique = $5, mode_reinscription = $6, date_limite_famille = $7,
                        date_cloture_depot = $8, delai_reponse_jours = $9,
                        delai_annulation_validation_h = $10, page_publique = $11, au_fil_de_l_eau = $12
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(&g.accord_responsables)
            .bind(g.decision_requise)
            .bind(&g.motif_communique)
            .bind(&g.mode_reinscription)
            .bind(g.date_limite_famille)
            .bind(g.date_cloture_depot)
            .bind(g.delai_reponse_jours)
            .bind(g.delai_annulation_validation_h)
            .bind(g.page_publique)
            .bind(g.au_fil_de_l_eau)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        Self::ecrire_details_campagne(&mut tx, etab, id, b, actor).await?;
        // Toute modification après la création crée une version (journal), avec son motif.
        if r.statut != "brouillon" {
            inscriptions_modele::nouvelle_version_tx(
                &mut tx,
                etab,
                id,
                b.motif_modification.as_deref(),
                actor,
            )
            .await?;
            publier(
                &mut tx,
                etab,
                types::INSCRIPTION_CAMPAGNE_MODIFIEE,
                AggregateKind::Admission,
                id,
                None,
                json!({ "campagne_id": id }),
                Some(actor),
            )
            .await?;
        }
        commit(tx).await?;
        let r = self.campagne_row(etab, id).await?;
        self.campagne_dto(etab, r, true).await
    }

    /// Ouvrir une campagne. Réinscription : un dossier « brouillon » est préparé
    /// pour chaque élève actif (pré-rempli : identité, responsables ayant
    /// l'autorité parentale) ; rouvrir ne duplique rien.
    pub async fn ouvrir_campagne_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<OuvertureCampagneDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        self.ouvrir_campagne(etab, actor, id).await
    }

    /// Ouverture, droits déjà vérifiés (geste direct ou programmation validée par une personne).
    pub(crate) async fn ouvrir_campagne(
        &self,
        etab: Uuid,
        actor: Uuid,
        id: Uuid,
    ) -> Result<OuvertureCampagneDto, EntDbError> {
        let r = self.campagne_row(etab, id).await?;
        // Une campagne fermée ou archivée ne se rouvre pas (une nouvelle campagne se crée) ; une
        // campagne suspendue reprend sans republier l'ouverture.
        if !inscriptions_modele::transition_campagne_admise(&r.statut, "ouverte") {
            return Err(conflit(
                "cette campagne ne peut pas être ouverte depuis son état actuel (une campagne fermée se remplace par une nouvelle)",
            ));
        }
        let reprise = r.statut == "suspendue";
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let maj = sqlx::query(
            "UPDATE ent_inscription_campagne SET statut = 'ouverte', updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await;
        if let Err(e) = maj {
            return Err(match map_sqlx("inscriptions", e) {
                DomainError::Conflit => {
                    conflit("une campagne de même nature est déjà ouverte pour cette année")
                }
                d => EntDbError::Domain(d),
            });
        }
        let mut prepares = 0_i64;
        if r.nature == "reinscription" && !reprise {
            prepares = Self::preparer_reinscriptions_tx(&mut tx, etab, id).await?;
        }
        if reprise {
            inscriptions_modele::nouvelle_version_tx(&mut tx, etab, id, Some("Reprise"), actor)
                .await?;
        } else {
            inscriptions_modele::nouvelle_version_tx(&mut tx, etab, id, Some("Ouverture"), actor)
                .await?;
        }
        if !reprise {
            publier(
            &mut tx,
            etab,
            if r.nature == "reinscription" {
                types::REINSCRIPTION_CAMPAGNE_OUVERTE
            } else {
                types::ADMISSION_CAMPAGNE_OUVERTE
            },
            AggregateKind::Admission,
            id,
            None,
            json!({ "campagne_id": id, "nature": r.nature, "annee_cible": r.annee_cible, "dossiers_prepares": prepares }),
            Some(actor),
        )
        .await?;
        }
        commit(tx).await?;
        let r = self.campagne_row(etab, id).await?;
        Ok(OuvertureCampagneDto {
            campagne: self.campagne_dto(etab, r, true).await?,
            dossiers_prepares: prepares,
        })
    }

    async fn preparer_reinscriptions_tx(
        conn: &mut PgConnection,
        etab: Uuid,
        campagne_id: Uuid,
    ) -> Result<i64, EntDbError> {
        let eleves: Vec<(
            Uuid,
            String,
            String,
            Option<NaiveDate>,
            Option<String>,
            Option<String>,
        )> = sqlx::query_as(
            "SELECT id, nom, prenom, date_naissance, sexe, ine FROM ent_eleve
                  WHERE etablissement_id = $1 AND status = 'actif' ORDER BY nom, prenom",
        )
        .bind(etab)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        let mut n = 0_i64;
        for (eleve_id, nom, prenom, naissance, sexe, ine) in eleves {
            let dossier_id = Uuid::new_v4();
            let sexe = sexe
                .map(|s| s.to_uppercase())
                .filter(|s| s == "F" || s == "M");
            let ins = sqlx::query(
                "INSERT INTO ent_inscription_dossier
                    (id, etablissement_id, campagne_id, nature, statut, eleve_id, eleve_nom,
                     eleve_prenom, eleve_date_naissance, eleve_sexe, eleve_ine)
                 VALUES ($1,$2,$3,'reinscription','brouillon',$4,$5,$6,$7,$8,$9)
                 ON CONFLICT (campagne_id, eleve_id) WHERE eleve_id IS NOT NULL AND etat <> 'annule' DO NOTHING",
            )
            .bind(dossier_id)
            .bind(etab)
            .bind(campagne_id)
            .bind(eleve_id)
            .bind(nom.trim())
            .bind(prenom.trim())
            .bind(naissance)
            .bind(sexe)
            .bind(ine.filter(|i| i.len() <= 20))
            .execute(&mut *conn)
            .await
            .map_err(db)?;
            if ins.rows_affected() == 0 {
                continue;
            }
            n += 1;
            // Responsables : autorité parentale, liens actifs, deux au plus.
            let resp: Vec<(Uuid, String, Option<String>, Option<String>, Option<String>, Option<String>, String)> =
                sqlx::query_as(
                    "SELECT p.id, p.nom, p.prenom, p.civilite, p.email, p.telephone, l.lien
                       FROM ent_eleve_lien_actif l
                       JOIN ent_personne p ON p.id = l.personne_id AND p.etablissement_id = l.etablissement_id
                      WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.autorite_parentale
                      ORDER BY l.est_payeur DESC, l.created_at, l.id
                      LIMIT 2",
                )
                .bind(etab)
                .bind(eleve_id)
                .fetch_all(&mut *conn)
                .await
                .map_err(db)?;
            for (i, (pid, pnom, pprenom, civ, email, tel, lien)) in resp.into_iter().enumerate() {
                let lien = if ["mere", "pere", "tuteur"].contains(&lien.as_str()) {
                    lien
                } else {
                    "autre".into()
                };
                sqlx::query(
                    "INSERT INTO ent_inscription_responsable
                        (id, etablissement_id, dossier_id, rang, nom, prenom, civilite, email,
                         telephone, lien, meme_foyer, autorite_parentale, personne_id)
                     VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,true,true,$11)",
                )
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(dossier_id)
                .bind(i16::try_from(i + 1).unwrap_or(2))
                .bind(pnom)
                .bind(pprenom)
                .bind(civ)
                .bind(email)
                .bind(tel)
                .bind(lien)
                .bind(pid)
                .execute(&mut *conn)
                .await
                .map_err(db)?;
            }
            Self::copier_pieces_tx(conn, etab, campagne_id, dossier_id).await?;
        }
        Ok(n)
    }

    /// Pièces attendues d'un dossier : calculées depuis les règles de sa campagne (lot I3).
    pub(crate) async fn copier_pieces_tx(
        conn: &mut PgConnection,
        etab: Uuid,
        _campagne_id: Uuid,
        dossier_id: Uuid,
    ) -> Result<(), EntDbError> {
        crate::inscriptions_pieces::appliquer_regles_tx(conn, etab, dossier_id).await?;
        Ok(())
    }

    pub async fn fermer_campagne_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<CampagneDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        self.fermer_campagne(etab, actor, id).await
    }

    /// Fermeture, droits déjà vérifiés.
    pub(crate) async fn fermer_campagne(
        &self,
        etab: Uuid,
        actor: Uuid,
        id: Uuid,
    ) -> Result<CampagneDto, EntDbError> {
        let r = self.campagne_row(etab, id).await?;
        if !inscriptions_modele::transition_campagne_admise(&r.statut, "fermee") {
            return Err(conflit(
                "seule une campagne ouverte ou suspendue peut être fermée",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "UPDATE ent_inscription_campagne SET statut = 'fermee', updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        inscriptions_modele::nouvelle_version_tx(&mut tx, etab, id, Some("Fermeture"), actor)
            .await?;
        publier(
            &mut tx,
            etab,
            types::ADMISSION_CAMPAGNE_FERMEE,
            AggregateKind::Admission,
            id,
            None,
            json!({ "campagne_id": id }),
            Some(actor),
        )
        .await?;
        commit(tx).await?;
        let r = self.campagne_row(etab, id).await?;
        self.campagne_dto(etab, r, true).await
    }

    pub async fn list_campagnes_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<CampagneDto>, EntDbError> {
        self.ins_personnel(etab, actor, role).await?;
        let rows = sqlx::query_as::<_, CampagneRow>(&format!(
            "SELECT {COLS_CAMPAGNE} FROM ent_inscription_campagne WHERE etablissement_id = $1
              ORDER BY annee_cible DESC, created_at DESC"
        ))
        .bind(etab)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(rows.len());
        for r in rows {
            out.push(self.campagne_dto(etab, r, true).await?);
        }
        Ok(out)
    }

    // -- Lecture des dossiers -----------------------------------------------

    pub(crate) async fn dossier_row(&self, etab: Uuid, id: Uuid) -> Result<DossierRow, EntDbError> {
        sqlx::query_as::<_, DossierRow>(&format!(
            "SELECT {COLS_DOSSIER} FROM ent_inscription_dossier WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)
    }

    async fn responsables_dossier_tx(
        conn: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
    ) -> Result<Vec<ResponsableRow>, EntDbError> {
        sqlx::query_as::<_, ResponsableRow>(&format!(
            "SELECT {COLS_RESPONSABLE}
               FROM ent_inscription_responsable
              WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY rang"
        ))
        .bind(etab)
        .bind(id)
        .fetch_all(conn)
        .await
        .map_err(db)
    }

    /// Dossier complet. Pour une famille : commentaires internes retirés et, à la réinscription, coordonnées de l'autre
    /// responsable retirées (audit du 2026-12-22, 02-01).
    pub(crate) async fn dossier_dto(
        &self,
        etab: Uuid,
        d: DossierRow,
        lecteur: LecteurDossier,
        actions: Vec<String>,
    ) -> Result<DossierDto, EntDbError> {
        let famille = lecteur != LecteurDossier::Personnel;
        // Une seule transaction, un seul instant, **une seule connexion** (passe 4, F1) : l'état du dossier (relu ici, dans le
        // snapshot), la campagne, les responsables, les invitations, les pièces, le suivi, le rang et la fermeture se lisent
        // ensemble. Aucune lecture n'ouvre une autre connexion pendant que celle-ci est tenue.
        let mut tx = TenantTx::begin_lecture_coherente(self.pool(), etab)
            .await
            .map_err(db)?;
        let d = sqlx::query_as::<_, DossierRow>(&format!(
            "SELECT {COLS_DOSSIER} FROM ent_inscription_dossier WHERE etablissement_id = $1 AND id = $2"
        ))
        .bind(etab)
        .bind(d.id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let campagne = Self::campagne_row_tx(&mut tx, etab, d.campagne_id).await?;
        let invitations: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT responsable_id, statut FROM ent_inscription_invitation
              WHERE etablissement_id = $1 AND dossier_id = $2",
        )
        .bind(etab)
        .bind(d.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut lignes = Self::responsables_dossier_tx(&mut tx, etab, d.id).await?;
        if d.nature == "reinscription" {
            // Le dossier est préparé par l'établissement : chaque responsable y retrouve ses coordonnées, jamais celles de
            // l'autre. L'adresse n'est pas recopiée dans le dossier : elle se lit sur la fiche, à jour et protégée.
            let ids: Vec<Uuid> = lignes.iter().filter_map(|r| r.personne_id).collect();
            let fiches: Vec<(Uuid, Option<Uuid>, Option<String>)> = sqlx::query_as(
                "SELECT id, user_id, adresse FROM ent_personne WHERE etablissement_id = $1 AND id = ANY($2)",
            )
            .bind(etab)
            .bind(&ids)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for r in &mut lignes {
                let fiche = fiches.iter().find(|f| Some(f.0) == r.personne_id);
                r.adresse = fiche.and_then(|f| f.2.clone());
                if let LecteurDossier::Famille(lecteur) = lecteur {
                    if lecteur.is_none() || fiche.and_then(|f| f.1) != lecteur {
                        r.masquer_coordonnees();
                    }
                }
            }
        }
        let responsables = lignes
            .into_iter()
            .map(|r| ResponsableDossierDto {
                rang: r.rang,
                invitation: invitations
                    .iter()
                    .find(|(id, _)| *id == r.id)
                    .map(|(_, s)| s.clone()),
                formulaire: ResponsableFormulaireDto {
                    nom: r.nom,
                    prenom: r.prenom,
                    civilite: r.civilite,
                    email: r.email,
                    telephone: r.telephone,
                    adresse: r.adresse,
                    lien: Some(r.lien),
                    meme_foyer: r.meme_foyer,
                    autorite_parentale: r.autorite_parentale,
                    // Jamais rendu à la famille (le second parent pourrait lire le dossier) ;
                    // au personnel : les indicateurs, jamais l'adresse ni la référence.
                    reserve: (!famille).then_some(ReserveResponsableDto {
                        adresse_a_proteger: r.adresse_a_proteger,
                        ne_pas_solliciter: r.ne_pas_solliciter,
                        ne_pas_solliciter_ref: None,
                        langue: r.langue,
                        besoin_interprete: r.besoin_interprete,
                        organisme: r.organisme,
                        nature_code: r.nature_code,
                    }),
                },
            })
            .collect();
        let pieces: Vec<(String, String, bool, String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT code, libelle, obligatoire, statut, nom_fichier, motif_refus FROM ent_inscription_piece
              WHERE etablissement_id = $1 AND dossier_id = $2 AND applicable ORDER BY obligatoire DESC, code",
        )
        .bind(etab)
        .bind(d.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let motif_famille: Option<String> = sqlx::query_scalar(&format!(
            "{} SELECT motif_communique FROM chaine WHERE publiee_le IS NOT NULL
                  ORDER BY rang_chaine DESC LIMIT 1",
            crate::inscriptions_decisions::CHAINE
        ))
        .bind(etab)
        .bind(d.id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .flatten();
        let suivi: Vec<(DateTime<Utc>, String, Option<String>, Option<String>, bool)> = sqlx::query_as(
            "SELECT s.created_at, s.kind, s.statut_apres, s.texte, s.visible_famille
               FROM ent_inscription_suivi_dossier s
              WHERE s.etablissement_id = $1 AND s.dossier_id = $2 AND (s.visible_famille OR NOT $3)
                -- Une ligne rattachée à une décision ne se lit qu'une fois cette décision publiée (règle 1),
                -- aujourd'hui comme après une décision ultérieure.
                AND (NOT $3 OR s.decision_id IS NULL
                     OR EXISTS (SELECT 1 FROM ent_inscription_decision x
                                 WHERE x.etablissement_id = s.etablissement_id AND x.id = s.decision_id
                                   AND x.publiee_le IS NOT NULL))
              ORDER BY s.created_at, s.id",
        )
        .bind(etab)
        .bind(d.id)
        .bind(famille)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Lot I5 : une décision prise mais **pas encore publiée** (publication programmée, INS-62) ne se lit pas :
        // la famille voit le dernier état publié (ou l'instruction), ni rang, ni échéance, ni suivi du changement.
        let mut d = d;
        let mut actions = actions;
        if famille {
            let masque =
                crate::inscriptions_decisions::visibilite_famille_tx(&mut tx, etab, d.id).await?;
            if let Some(visible) = masque {
                d.etat = visible.clone();
                d.statut = visible;
                d.rang_attente = None;
                d.echeance_famille = None;
                // Le suivi n'est pas filtré par date : chaque ligne écrite pendant une décision non publiée lui est
                // rattachée (`suivi_tx`) et la requête ci-dessus ne la lit qu'avec cette décision (D-069 F4).
                actions.clear();
            } else {
                // Rang lu par la famille : **une seule règle**, celle de `decision_famille` (règle 1, M-A).
                d.rang_attente = crate::inscriptions_attente::rang_lu_par_la_famille_tx(
                    &mut tx, etab, d.id, &d.etat,
                )
                .await?
                .and_then(|p| i32::try_from(p).ok());
            }
        } else if d.etat == "liste_attente" {
            // Rang du personnel : calculé en lecture (passe 4), jamais lu d'une colonne.
            d.rang_attente = crate::inscriptions_attente::position_attente_tx(&mut tx, etab, d.id)
                .await?
                .and_then(|p| i32::try_from(p).ok());
        }
        Ok(DossierDto {
            id: d.id,
            campagne_id: d.campagne_id,
            campagne_libelle: campagne.libelle,
            nature: d.nature,
            statut: d.statut,
            eleve: EleveFormulaireDto {
                nom: d.eleve_nom,
                prenom: d.eleve_prenom,
                date_naissance: d.eleve_date_naissance,
                sexe: d.eleve_sexe,
                ine: d.eleve_ine,
                niveau_demande: d.niveau_demande,
                regime_demande: d.regime_demande,
                etablissement_origine: d.etablissement_origine,
                lieu_naissance: d.eleve_lieu_naissance,
                parcours_demande: d.parcours_demande,
            },
            eleve_id: d.eleve_id,
            classe_cible_id: d.classe_cible_id,
            responsables,
            pieces: pieces
                .into_iter()
                .map(
                    |(code, libelle, obligatoire, statut, nom_fichier, motif_refus)| {
                        PieceDossierDto {
                            code,
                            libelle,
                            obligatoire,
                            statut,
                            nom_fichier,
                            motif_refus,
                        }
                    },
                )
                .collect(),
            suivi: suivi
                .into_iter()
                .map(
                    |(quand, kind, statut_apres, texte, visible_famille)| SuiviDossierDto {
                        quand,
                        kind,
                        statut_apres,
                        texte,
                        visible_famille,
                    },
                )
                .collect(),
            // La famille ne lit que le motif **communiqué** de la dernière décision ; le motif
            // interne reste au personnel (§15.3).
            decision_motif: if famille {
                motif_famille
            } else {
                d.decision_motif
            },
            depose_le: d.depose_le,
            valide_le: d.valide_le,
            reutilise_identite: d.reutilise_identite,
            actions,
            etat: d.etat,
            reference: d.reference,
            demarche_id: Some(d.demarche_id),
            echeance_famille: d.echeance_famille,
            rang_attente: d.rang_attente,
            fermeture: inscriptions_modele::fermeture_en_cours_tx(&mut tx, etab).await?,
        })
    }

    async fn resumes(
        &self,
        etab: Uuid,
        filtre_sql: &str,
        binds: (Option<Uuid>, Option<String>),
    ) -> Result<Vec<DossierResumeDto>, EntDbError> {
        let sql = format!(
            "SELECT d.id, d.campagne_id, d.nature, d.statut, d.eleve_nom, d.eleve_prenom, d.niveau_demande,
                    d.eleve_id, d.depose_le, d.etat, d.reference,
                    (SELECT count(*) FROM ent_inscription_piece p
                      WHERE p.etablissement_id = d.etablissement_id AND p.dossier_id = d.id
                        AND p.applicable AND p.bloquante AND p.moment <> 'rentree'
                        AND p.statut NOT IN ('acceptee', 'dispensee')) AS manquantes
               FROM ent_inscription_dossier d
              WHERE d.etablissement_id = $1 {filtre_sql}
              ORDER BY d.depose_le DESC NULLS LAST, d.eleve_nom, d.eleve_prenom
              LIMIT 2000"
        );
        let rows: Vec<(
            Uuid,
            Uuid,
            String,
            String,
            String,
            String,
            Option<String>,
            Option<Uuid>,
            Option<DateTime<Utc>>,
            String,
            String,
            i64,
        )> = sqlx::query_as(&sql)
            .bind(etab)
            .bind(binds.0)
            .bind(binds.1)
            .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
            .await
            .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(|r| DossierResumeDto {
                id: r.0,
                campagne_id: r.1,
                nature: r.2,
                statut: r.3,
                eleve_nom: r.4,
                eleve_prenom: r.5,
                niveau_demande: r.6,
                eleve_id: r.7,
                depose_le: r.8,
                etat: r.9,
                reference: r.10,
                pieces_manquantes: r.11,
            })
            .collect())
    }

    pub async fn list_dossiers_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        campagne_id: Option<Uuid>,
        statut: Option<String>,
    ) -> Result<Vec<DossierResumeDto>, EntDbError> {
        self.ins_personnel(etab, actor, role).await?;
        if let Some(s) = &statut {
            if !STATUTS_DOSSIER.contains(&s.as_str()) {
                return Err(invalide("statut de dossier inconnu"));
            }
        }
        let mut liste = self
            .resumes(
                etab,
                "AND ($2::uuid IS NULL OR d.campagne_id = $2) AND ($3::text IS NULL OR d.statut = $3)",
                (campagne_id, statut),
            )
            .await?;
        let ids: Vec<Uuid> = liste.iter().map(|r| r.id).collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ecartes =
            crate::inscriptions_decisions::ecartes_parmi(&mut tx, etab, actor, &ids).await?;
        let caches = self
            .dossiers_caches_tx(&mut tx, etab, actor, role, &ids)
            .await?;
        liste.retain(|r| !ecartes.contains(&r.id) && !caches.contains(&r.id));
        Ok(liste)
    }

    pub async fn dossier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<DossierDto, EntDbError> {
        let (g, dec, val) = self.ins_personnel(etab, actor, role).await?;
        let d = self.dossier_row(etab, id).await?;
        self.refuser_si_ecarte(etab, actor, role, id).await?;
        let mut actions = actions_personnel(&d.nature, &d.statut, g, dec, val);
        actions.extend(actions_blocage(&d.etat, &d.statut, g, dec));
        actions.extend(crate::inscriptions_modele::actions_transition(
            &d.nature, &d.etat, g, dec,
        ));
        let mut dto = self
            .dossier_dto(etab, d, LecteurDossier::Personnel, actions)
            .await?;
        // Le motif interne de la décision est réservé à `inscriptions.decider` (D-069 M8).
        if !dec {
            dto.decision_motif = None;
        }
        Ok(dto)
    }

    // -- Instruction (INS-03, INS-15) ----------------------------------------

    pub async fn changer_statut_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &StatutBody,
    ) -> Result<DossierDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        self.refuser_si_ecarte(etab, actor, role, id).await?;
        let motif = opt(&b.motif);
        if motif.as_deref().is_some_and(|m| m.chars().count() > 1000) {
            return Err(invalide("motif trop long"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = dossier_tx(&mut tx, etab, id).await?;
        if !transition_instruction_admise(&d.statut, &b.statut) {
            return Err(conflit(
                "changement d'étape impossible depuis l'état actuel",
            ));
        }
        if b.statut == "incomplet" && motif.is_none() {
            return Err(invalide("motif obligatoire pour un dossier incomplet"));
        }
        let vers = inscriptions_etats::etat_depuis_statut(&d.nature, &b.statut)
            .ok_or_else(|| conflit("changement d'étape impossible depuis l'état actuel"))?;
        // « Incomplet » depuis le dépôt : la prise en charge est implicite (§7.1).
        let mut cur = d.clone();
        if cur.etat == "deposee" && vers == "attente_famille" {
            cur = transitionner_tx(
                &mut tx,
                etab,
                &cur,
                "en_instruction",
                Cause::Etape,
                Some("Prise en charge"),
                Some(actor),
            )
            .await?;
        }
        transitionner_tx(
            &mut tx,
            etab,
            &cur,
            vers,
            Cause::Etape,
            motif.as_deref(),
            Some(actor),
        )
        .await?;
        publier(
            &mut tx,
            etab,
            types::ADMISSION_ETAPE_CHANGEE,
            AggregateKind::Admission,
            id,
            d.eleve_id,
            json!({ "dossier_id": id, "de": d.etat, "vers": vers }),
            Some(actor),
        )
        .await?;
        commit(tx).await?;
        self.dossier_for_actor(etab, actor, role, id).await
    }

    /// Accepter ou refuser une pièce (route historique). Depuis le lot I3, passe par le contrôle des pièces
    /// réelles : seul un fichier reçu (sain) s'accepte ; le motif d'un refus est rendu à la famille.
    pub async fn decider_piece_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        code: &str,
        b: &PieceDecisionBody,
    ) -> Result<DossierDto, EntDbError> {
        // Règle 2 : le droit d'abord, puis l'existence (garde d'écart), puis la forme de la demande.
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        self.refuser_si_ecarte(etab, actor, role, id).await?;
        let motif = opt(&b.motif);
        let controle = match b.statut.as_str() {
            "acceptee" => ent_types::inscriptions_pieces::ControlePieceBody {
                decision: "accepter".into(),
                ..Default::default()
            },
            "refusee" => ent_types::inscriptions_pieces::ControlePieceBody {
                decision: "refuser".into(),
                motif: Some("autre".into()),
                commentaire: Some(
                    motif.ok_or_else(|| invalide("motif obligatoire pour refuser une pièce"))?,
                ),
                ..Default::default()
            },
            _ => return Err(invalide("statut de pièce : acceptee ou refusee")),
        };
        self.controler_piece_inscription_for_actor(etab, actor, role, id, code, &controle)
            .await?;
        self.dossier_for_actor(etab, actor, role, id).await
    }

    pub async fn commenter_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &CommentaireBody,
    ) -> Result<DossierDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        self.refuser_si_ecarte(etab, actor, role, id).await?;
        let t = b.texte.trim();
        if t.is_empty() || t.chars().count() > 2000 {
            return Err(invalide("commentaire vide ou trop long (2000 caractères)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        dossier_tx(&mut tx, etab, id).await?;
        suivi_tx(
            &mut tx,
            etab,
            id,
            "commentaire",
            None,
            Some(t),
            b.visible_famille,
            Some(actor),
        )
        .await?;
        commit(tx).await?;
        self.dossier_for_actor(etab, actor, role, id).await
    }

    /// INS-15 : relancer les pièces obligatoires manquantes (une relance tous
    /// les [`RELANCE_DELAI_JOURS`] jours au plus). Renvoie le nombre de pièces relancées.
    pub async fn relancer_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<i64, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        self.refuser_si_ecarte(etab, actor, role, id).await?;
        // Fermeture du secrétariat : les délais des familles sont suspendus, donc les relances aussi.
        self.exiger_secretariat_ouvert(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = dossier_tx(&mut tx, etab, id).await?;
        if d.etat == "bloque_desaccord" {
            return Err(conflit("dossier bloqué pour désaccord : aucune relance"));
        }
        if !matches!(
            d.statut.as_str(),
            "deposee" | "en_instruction" | "incomplet" | "admis" | "brouillon"
        ) {
            return Err(conflit("dossier sans relance possible dans cet état"));
        }
        if d.derniere_relance_le
            .is_some_and(|r| Utc::now() - r < Duration::days(RELANCE_DELAI_JOURS))
        {
            return Err(conflit("relance trop récente"));
        }
        let manquantes: Vec<(String,)> = sqlx::query_as(
            "SELECT libelle FROM ent_inscription_piece
              WHERE etablissement_id = $1 AND dossier_id = $2 AND applicable AND bloquante
                AND statut IN ('attendue', 'refusee') ORDER BY code",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if manquantes.is_empty() {
            return Err(conflit("aucune pièce obligatoire manquante"));
        }
        // A0-c : aucune relance vers une personne « ne pas solliciter » (le destinataire d'une
        // relance est l'adresse du déposant) : rien n'est tracé ni envoyé, le personnel agit à la main.
        if let Some(to) = d.deposant_email.as_deref() {
            let (protege,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_personne_reserve nps
                                  JOIN ent_personne p ON p.id = nps.personne_id
                                   AND p.etablissement_id = nps.etablissement_id
                                 WHERE nps.etablissement_id = $1 AND nps.ne_pas_solliciter
                                   AND lower(p.email) = lower($2))
                    OR EXISTS (SELECT 1 FROM ent_inscription_responsable r
                                WHERE r.etablissement_id = $1 AND r.dossier_id = $3
                                  AND r.ne_pas_solliciter AND lower(r.email) = lower($2))",
            )
            .bind(etab)
            .bind(to)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let lie: bool = sqlx::query_scalar(&format!(
                "SELECT {SQL_DEPOSANT_LIE} FROM ent_inscription_dossier d
                  WHERE d.etablissement_id = $1 AND d.id = $2"
            ))
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !lie {
                return Err(conflit(
                    "relance impossible : le déposant n'a pas de lien autorisé avec l'enfant",
                ));
            }
            if protege {
                return Err(conflit(
                    "relance impossible : le destinataire est marqué « ne pas solliciter »",
                ));
            }
            // Élève connu : un responsable au lien suspendu ou interdit ne reçoit plus rien.
            if crate::inscriptions_accords::lien_ferme_tx(&mut tx, etab, d.eleve_id, to).await? {
                return Err(conflit(
                    "relance impossible : le destinataire n'est plus habilité pour cet élève",
                ));
            }
        }
        sqlx::query(
            "UPDATE ent_inscription_dossier SET derniere_relance_le = now(), updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let liste = manquantes
            .iter()
            .map(|(l,)| format!("- {l}"))
            .collect::<Vec<_>>()
            .join("\n");
        suivi_tx(
            &mut tx,
            etab,
            id,
            "relance",
            None,
            Some("Relance des pièces manquantes"),
            true,
            Some(actor),
        )
        .await?;
        publier(
            &mut tx,
            etab,
            types::ADMISSION_RELANCE_ENVOYEE,
            AggregateKind::Admission,
            id,
            d.eleve_id,
            json!({ "dossier_id": id, "pieces": manquantes.len() }),
            Some(actor),
        )
        .await?;
        // Les autres titulaires de l'autorité parentale, si l'établissement le veut ; jamais une personne
        // « ne pas solliciter », ni un parent dont le lien est suspendu ou frappé d'une interdiction de communiquer.
        let mut destinataires: Vec<String> =
            d.deposant_email.iter().map(|e| e.to_lowercase()).collect();
        if crate::structure_etab::structure::booleen(
            &mut tx,
            etab,
            "inscriptions.messages_tous_responsables",
        )
        .await?
        {
            let autres: Vec<String> = sqlx::query_scalar(
                "SELECT DISTINCT lower(r.email) FROM ent_inscription_responsable r
                   JOIN ent_inscription_dossier d ON d.etablissement_id = r.etablissement_id AND d.id = r.dossier_id
                  WHERE r.etablissement_id = $1 AND r.dossier_id = $2 AND r.autorite_parentale
                    AND r.email IS NOT NULL
                    AND NOT EXISTS (
                        SELECT 1 FROM ent_eleve_lien l
                         WHERE l.etablissement_id = d.etablissement_id AND l.eleve_id = d.eleve_id AND l.personne_id = r.personne_id
                           AND (l.suspendu_le IS NOT NULL OR EXISTS (
                                 SELECT 1 FROM ent_lien_interdictions(l.etablissement_id, l.eleve_id, l.id, l.personne_id, l.created_at) i
                                  WHERE 'communication' = ANY (i.objet) OR i.fondement = 'ordonnance_protection')))
                    AND NOT EXISTS (SELECT 1 FROM ent_inscription_responsable x
                                     WHERE x.etablissement_id = $1 AND x.dossier_id = $2 AND x.ne_pas_solliciter
                                       AND lower(x.email) = lower(r.email))
                    AND NOT EXISTS (SELECT 1 FROM ent_personne_reserve nps
                                      JOIN ent_personne p ON p.id = nps.personne_id
                                       AND p.etablissement_id = nps.etablissement_id
                                     WHERE nps.etablissement_id = $1 AND nps.ne_pas_solliciter
                                       AND (p.id = r.personne_id OR lower(p.email) = lower(r.email)))
                  ORDER BY 1",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for e in autres {
                if !destinataires.contains(&e) {
                    destinataires.push(e);
                }
            }
        }
        commit(tx).await?;
        // Envoi après validation : la relance reste tracée même si le mail échoue.
        let relance_id = Uuid::new_v4();
        for to in destinataires {
            let sujet = "Pièces manquantes de votre dossier d'inscription";
            let corps_ent = format!(
                "Le dossier d'inscription de {} {} attend encore des pièces. Ouvrez votre espace de préinscription.",
                d.eleve_prenom, d.eleve_nom
            );
            if !self
                .courriel_voulu(
                    etab,
                    &to,
                    "inscriptions.relance",
                    None,
                    sujet,
                    &corps_ent,
                    relance_id,
                )
                .await?
            {
                continue;
            }
            let res = self
                .mailer()
                .send(OutgoingMail {
                    to,
                    subject: "Pièces manquantes de votre dossier d'inscription".into(),
                    body_text: format!(
                        "Bonjour,\n\nLe dossier d'inscription de {} {} attend encore les pièces suivantes :\n{liste}\n\n\
Vous pouvez les déposer depuis l'espace de préinscription de l'établissement.\n",
                        d.eleve_prenom, d.eleve_nom
                    ),
                    attachments: vec![],
                })
                .await;
            // I0 pt 17 : un échec d'envoi est tracé dans l'historique du dossier (jamais avalé).
            let parti = matches!(&res, Ok(r) if matches!(r.status, ent_mail::MailSendStatus::Sent | ent_mail::MailSendStatus::DryRun));
            if !parti {
                tracing::warn!(dossier = %id, "relance : message non envoyé");
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                suivi_tx(
                    &mut tx,
                    etab,
                    id,
                    "relance",
                    None,
                    Some("Relance enregistrée mais e-mail non envoyé"),
                    false,
                    Some(actor),
                )
                .await?;
                commit(tx).await?;
            }
        }
        Ok(i64::try_from(manquantes.len()).unwrap_or(i64::MAX))
    }

    // -- Décision et validation (INS-04, INS-05) ------------------------------

    pub async fn decider_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DecisionBody,
    ) -> Result<DossierDto, EntDbError> {
        self.decider_avance_for_actor(
            etab,
            actor,
            role,
            id,
            &DecisionAvanceeBody {
                decision: b.decision.clone(),
                motif: b.motif.clone(),
                // Comportement historique : le motif est aussi communiqué (si la campagne le permet).
                motif_communique: None,
                ..Default::default()
            },
        )
        .await
    }

    /// INS-04 ★ : décider (admis, liste d'attente, refus) — ancienne forme de la route. Depuis le lot I5 elle passe
    /// par la même fonction que les décisions complètes (`inscriptions_decisions::decider_tx`) : une décision est
    /// **une ligne en ajout seul**, la capacité est tenue sous verrou, un dépassement se confirme et se trace.
    pub async fn decider_avance_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DecisionAvanceeBody,
    ) -> Result<DossierDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsDecider)
            .await?;
        self.refuser_si_ecarte(etab, actor, role, id).await?;
        if !["admis", "liste_attente", "refuse"].contains(&b.decision.as_str()) {
            return Err(invalide("décision : admis, liste_attente ou refuse"));
        }
        let motif = opt(&b.motif);
        if b.decision != "admis" && motif.is_none() {
            return Err(invalide(
                "motif obligatoire pour un refus ou une liste d'attente",
            ));
        }
        // Absent = comportement historique (le motif est communiqué) ; chaîne vide = motif interne seulement.
        let interne_seulement = b
            .motif_communique
            .as_deref()
            .is_some_and(|m| m.trim().is_empty());
        let corps = DecisionCompleteBody {
            sens: b.decision.clone(),
            offre_id: b.offre_id,
            reserve: None,
            motif_interne: motif.unwrap_or_default(),
            motif_communique: b.motif_communique.clone(),
            confirmer_depassement: b.confirmer_depassement,
            alternative: false,
            publier_le: None,
            confirmer_plage_calme: false,
            ..Default::default()
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        crate::inscriptions_decisions::decider_tx(
            &mut tx,
            etab,
            id,
            &crate::inscriptions_decisions::ContexteDecision {
                actor,
                body: &corps,
                revoir: false,
                origine: "direction",
                commission_id: None,
                maintenant: Utc::now(),
                motif_obligatoire: false,
                publier_tout_de_suite: false,
                publier_par_defaut: true,
                communiquer_par_defaut: !interne_seulement,
            },
        )
        .await?;
        commit(tx).await?;
        self.dossier_for_actor(etab, actor, role, id).await
    }

    /// INS-05 ★ : valider l'inscription. Une seule transaction : élève (admission),
    /// personnes, foyers, liens (S2-1), statut du dossier et `inscription.validee`.
    pub async fn valider_inscription_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ValidationBody,
    ) -> Result<ValidationDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsValider)
            .await?;
        self.refuser_si_ecarte(etab, actor, role, id).await?;
        let regime = regime_valide(&b.regime)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = dossier_tx(&mut tx, etab, id).await?;
        let pret = match d.nature.as_str() {
            // `admis` : la confirmation (conditions : lot I5) est franchie avant la validation.
            "admission" => matches!(d.etat.as_str(), "admis" | "confirme"),
            "en_cours_annee" => matches!(d.etat.as_str(), "en_instruction" | "confirme"),
            "affectes" => d.etat == "complete",
            _ => matches!(d.etat.as_str(), "confirmee" | "en_attente_passage"),
        };
        if !pret {
            return Err(conflit(match d.nature.as_str() {
                "admission" => "seul un dossier admis peut être validé",
                "reinscription" => "la réinscription doit être confirmée par la famille",
                "affectes" => "le dossier de l'élève affecté doit être complété par la famille",
                _ => "le dossier doit être instruit avant la validation",
            }));
        }
        if d.nature == "admission" {
            // D-069 règle 3 : une inscription définitive suit une décision **publiée** et, si une place a été
            // proposée, **acceptée** par la famille.
            let derniere: Option<(String, bool)> = sqlx::query_as(&format!(
                "{} SELECT sens, publiee_le IS NOT NULL FROM chaine WHERE caduque_le IS NULL
                 ORDER BY rang_chaine DESC LIMIT 1",
                crate::inscriptions_decisions::CHAINE
            ))
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            match derniere {
                Some((sens, true)) if matches!(sens.as_str(), "admis" | "admis_sous_reserve") => {}
                _ => {
                    return Err(conflit(
                        "la validation suit une décision d'admission publiée : publiez la décision d'abord",
                    ))
                }
            }
            let sans_reponse: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_inscription_proposition_place
                                 WHERE etablissement_id = $1 AND dossier_id = $2
                                   AND statut IN ('designee', 'envoyee'))",
            )
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if sans_reponse {
                return Err(conflit(
                    "la famille n'a pas encore accepté la place proposée : la validation attend sa réponse",
                ));
            }
        }
        crate::inscriptions_accords::exiger_accords_tx(&mut tx, etab, &d).await?;
        // Conditions de confirmation de la campagne (lot I5) : remplies, ou levées avec motif par la direction.
        let restantes =
            crate::inscriptions_attente::conditions_saisies_manquantes_tx(&mut tx, etab, id)
                .await?;
        if !restantes.is_empty() {
            return Err(EntDbError::ConflitDossierDetail(format!(
                "conditions de confirmation non remplies ({})",
                restantes.join(", ")
            )));
        }
        let mut cur = d.clone();
        if (d.nature == "admission" && cur.etat == "admis")
            || (d.nature == "en_cours_annee" && cur.etat == "en_instruction")
        {
            cur = transitionner_tx(
                &mut tx,
                etab,
                &cur,
                "confirme",
                Cause::Etape,
                Some("Conditions remplies"),
                Some(actor),
            )
            .await?;
        }
        // Pièces bloquantes (lot I3) : acceptées ou dispensées, jamais seulement « déposées ».
        let manquantes =
            crate::inscriptions_pieces::bloquantes_manquantes_tx(&mut tx, etab, id).await?;
        if !manquantes.is_empty() {
            return Err(EntDbError::ConflitDossierDetail(format!(
                "dossier incomplet : pièces obligatoires non acceptées ({})",
                manquantes.join(", ")
            )));
        }
        let classe = match b.classe_id.or(d.classe_cible_id) {
            None => None,
            Some(c) => {
                let r: Option<(Uuid, Option<String>)> = sqlx::query_as(
                    "SELECT c.id, c.niveau FROM ent_classe c WHERE c.etablissement_id = $1 AND c.id = $2
                       AND c.archivee_le IS NULL",
                )
                .bind(etab)
                .bind(c)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
                Some(
                    r.ok_or(EntDbError::Domain(DomainError::ReferenceInconnue))?
                        .0,
                )
            }
        };
        let regime = regime.or(d.regime_demande.clone());
        let niveau = bornee(
            b.niveau.clone().or(d.niveau_demande.clone()),
            40,
            "niveau trop long",
        )?;
        let parcours = bornee(
            b.parcours.clone().or(d.parcours_demande.clone()),
            120,
            "parcours trop long",
        )?;
        // Arrivée en cours d'année = classe choisie ET classe de l'année courante. Sinon aucune
        // affectation : la constitution des classes relève du socle 5 (M10, §2.2 n° 6).
        let classe_affectation = match classe {
            Some(c) if eleve_ports::classe_de_l_annee_courante_tx(&mut tx, etab, c).await? => {
                Some(c)
            }
            _ => None,
        };
        let responsables = Self::responsables_tx(&mut tx, etab, id).await?;

        let mut payeurs = Vec::new();
        let eleve_id = match (d.nature.as_str(), d.eleve_id) {
            ("reinscription", Some(e)) => {
                payeurs.extend(responsables.iter().filter_map(|r| r.personne_id));
                Self::ecrire_resolutions_tx(&mut tx, etab, id, None).await?;
                e
            }
            _ => {
                // Rien n'est rapproché ni créé sans décision humaine explicite.
                let plan = Self::planifier_tx(&mut tx, etab, &d, &responsables, b).await?;
                Self::ecrire_resolutions_tx(&mut tx, etab, id, Some(b)).await?;
                let eleve_id = match plan.eleve_existant {
                    Some(e) => e,
                    None => {
                        Self::creer_eleve_tx(&mut tx, etab, &d, regime.as_deref(), actor).await?
                    }
                };
                payeurs = Self::rattacher_responsables_tx(
                    &mut tx,
                    etab,
                    eleve_id,
                    &responsables,
                    &plan,
                    actor,
                )
                .await?;
                eleve_id
            }
        };
        let campagne: (String,) =
            sqlx::query_as("SELECT annee_cible FROM ent_inscription_campagne WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(d.campagne_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        // Inscription annuelle PRÉVUE (socle 2) : année, niveau, parcours, régime.
        let inscription_annuelle_id = eleve_ports::enregistrer_inscription_annuelle_tx(
            &mut tx,
            etab,
            &eleve_ports::InscriptionAnnuellePrevue {
                eleve_id,
                annee_scolaire: &campagne.0,
                niveau: niveau.as_deref(),
                parcours: parcours.as_deref(),
                regime: regime.as_deref(),
                source: if d.nature == "reinscription" {
                    eleve_ports::SourceInscription::Reinscription
                } else {
                    eleve_ports::SourceInscription::Admission
                },
                source_ref: Some(id),
            },
            actor,
        )
        .await?;
        // Réinscription : les options de l'année sont proposées pour la suivante, à valider.
        if d.nature == "reinscription" {
            let cible: Option<(Uuid, Option<Uuid>)> = sqlx::query_as(
                "SELECT an.id, (SELECT n.id FROM ent_niveau n WHERE n.etablissement_id = $1 AND n.code = $3)
                   FROM ent_annee_scolaire an WHERE an.etablissement_id = $1 AND an.libelle = $2",
            )
            .bind(etab)
            .bind(&campagne.0)
            .bind(niveau.as_deref())
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            if let Some((annee_id, niveau_id)) = cible {
                crate::options_reconduites::reconduire_enseignements_tx(
                    &mut tx,
                    etab,
                    eleve_id,
                    annee_id,
                    niveau_id,
                    Some(actor),
                )
                .await?;
            }
        }
        // Régime demandé différent : programmé au premier jour de l'année visée, avant la
        // facturation (qui lit l'historique daté).
        crate::bascule_regime::programmer_tx(
            &mut tx,
            etab,
            eleve_id,
            &campagne.0,
            regime.as_deref(),
            id,
            Some(actor),
        )
        .await?;
        // Arrivée en cours d'année : affectation initiale par la commande du référentiel.
        let affecte_en_classe = match classe_affectation {
            Some(c) => {
                eleve_ports::affecter_arrivee_en_cours_d_annee_tx(
                    &mut tx, etab, eleve_id, c, "saisie",
                )
                .await?
            }
            None => false,
        };
        verifier_transition(&cur.nature, &cur.etat, "validee", Cause::Validation)
            .map_err(conflit)?;
        sqlx::query(
            "UPDATE ent_inscription_dossier SET etat = 'validee', eleve_id = $3, classe_cible_id = $4,
                    regime_demande = $5, valide_par = $6, valide_le = now(), updated_at = now(),
                    niveau_demande = $7, parcours_demande = $8,
                    inscription_annuelle_id = $9, echeance_famille = NULL,
                    validation_annulee_le = NULL
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(eleve_id)
        .bind(classe)
        .bind(&regime)
        .bind(actor)
        .bind(&niveau)
        .bind(&parcours)
        .bind(inscription_annuelle_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // Les pièces acceptées deviennent des pièces de l'élève (socle 7), sans copie d'octets (lot I3).
        crate::inscriptions_pieces::rattacher_pieces_tx(&mut tx, etab, id, eleve_id, actor).await?;
        suivi_tx(
            &mut tx,
            etab,
            id,
            "statut",
            Some((&cur.etat, "validee")),
            Some("Inscription validée"),
            true,
            Some(actor),
        )
        .await?;
        // Charge utile minimale (§4.2) : identifiants, pas de coordonnées ni d'IBAN.
        let evt = publier(
            &mut tx,
            etab,
            types::INSCRIPTION_VALIDEE,
            AggregateKind::Eleve,
            eleve_id,
            Some(eleve_id),
            json!({
                "dossier_id": id,
                "eleve_id": eleve_id,
                "nature": d.nature,
                "annee_cible": campagne.0,
                "classe_id": classe_affectation,
                "inscription_annuelle_id": inscription_annuelle_id,
                "niveau": niveau,
                "parcours": parcours,
                "regime": regime,
                "payeurs": payeurs,
            }),
            Some(actor),
        )
        .await?;
        commit(tx).await?;
        Ok(ValidationDto {
            dossier_id: id,
            eleve_id,
            evenement_id: evt.id,
            inscription_annuelle_id: Some(inscription_annuelle_id),
            affecte_en_classe,
        })
    }

    // -- Rapprochement humain (I0, §2.2 pts 1-3) ------------------------------

    /// Fiches élève qui pourraient être la même personne (homonyme exact ou INE).
    async fn candidats_eleve_tx(
        conn: &mut PgConnection,
        etab: Uuid,
        d: &DossierRow,
    ) -> Result<Vec<EleveCandidatDto>, EntDbError> {
        let rows: Vec<(Uuid, String, String, Option<NaiveDate>, String, bool, i64)> =
            sqlx::query_as(
                "SELECT id, nom, prenom, date_naissance, status,
                    ($5::text IS NOT NULL AND ine = $5) AS ine_identique,
                    (SELECT count(*) FROM ent_eleve_lien_actif l
                      WHERE l.etablissement_id = $1 AND l.eleve_id = ent_eleve.id) AS nb_liens
               FROM ent_eleve
              WHERE etablissement_id = $1
                AND ((lower(nom) = lower($2) AND lower(prenom) = lower($3)
                      AND date_naissance IS NOT DISTINCT FROM $4)
                     OR ($5::text IS NOT NULL AND ine = $5))
              ORDER BY created_at LIMIT 10",
            )
            .bind(etab)
            .bind(&d.eleve_nom)
            .bind(&d.eleve_prenom)
            .bind(d.eleve_date_naissance)
            .bind(&d.eleve_ine)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
        Ok(rows
            .into_iter()
            .map(
                |(
                    eleve_id,
                    nom,
                    prenom,
                    date_naissance,
                    statut,
                    ine_identique,
                    responsables_lies,
                )| {
                    EleveCandidatDto {
                        eleve_id,
                        nom,
                        prenom,
                        date_naissance,
                        statut,
                        ine_identique,
                        responsables_lies,
                    }
                },
            )
            .collect())
    }

    /// Personnes de l'établissement qui pourraient être ce responsable : lecture du port
    /// `correspondances` du socle 4 (jamais de lien implicite).
    async fn candidats_personne_tx(
        conn: &mut PgConnection,
        etab: Uuid,
        r: &ResponsableRow,
    ) -> Result<Vec<PersonneCandidateDto>, EntDbError> {
        let cands = dossier_personnes::correspondances_tx(conn, etab, &r.declaration()?).await?;
        Ok(cands
            .into_iter()
            .map(|c| PersonneCandidateDto {
                personne_id: c.personne_id,
                nom: c.nom,
                prenom: c.prenom,
                email_masque: c.email_masque,
                raison: c.raison.into(),
                a_un_compte: c.a_un_compte,
                foyers: c
                    .foyers
                    .into_iter()
                    .map(|f| FoyerCandidatDto {
                        foyer_id: f.foyer_id,
                        libelle: f.libelle,
                    })
                    .collect(),
            })
            .collect())
    }

    /// Correspondances possibles d'un dossier (écran de validation) — droit `valider`.
    pub async fn correspondances_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<CorrespondancesDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsValider)
            .await?;
        self.refuser_si_ecarte(etab, actor, role, id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = dossier_tx(&mut tx, etab, id).await?;
        let responsables = Self::responsables_tx(&mut tx, etab, id).await?;
        let mut out = CorrespondancesDto {
            eleves: vec![],
            responsables: vec![],
        };
        if d.nature == "admission" && d.eleve_id.is_none() {
            out.eleves = Self::candidats_eleve_tx(&mut tx, etab, &d).await?;
            for r in &responsables {
                out.responsables.push(ResponsableCorrespondancesDto {
                    responsable_id: r.id,
                    rang: r.rang,
                    candidats: Self::candidats_personne_tx(&mut tx, etab, r).await?,
                });
            }
        }
        tx.rollback().await.map_err(db)?;
        Ok(out)
    }

    /// Choix humains de la validation (D-036) : une ligne `ent_inscription_resolution` pour
    /// l'élève, une par responsable. Remplace celles d'une validation précédente (annulée).
    async fn ecrire_resolutions_tx(
        tx: &mut PgConnection,
        etab: Uuid,
        dossier: Uuid,
        b: Option<&ValidationBody>,
    ) -> Result<(), EntDbError> {
        sqlx::query(
            "DELETE FROM ent_inscription_resolution WHERE etablissement_id = $1 AND dossier_id = $2",
        )
        .bind(etab)
        .bind(dossier)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let Some(b) = b else { return Ok(()) };
        if let Some(choix) = &b.eleve {
            let (nom, eleve_id, confirme) = match choix {
                ChoixEleve::Nouveau => ("nouveau", None, None),
                ChoixEleve::Existant {
                    eleve_id,
                    confirme_responsables_existants,
                } => (
                    "existant",
                    Some(*eleve_id),
                    Some(*confirme_responsables_existants),
                ),
            };
            sqlx::query(
                "INSERT INTO ent_inscription_resolution
                   (id, etablissement_id, dossier_id, cible, choix, eleve_id, confirme_responsables_existants)
                 VALUES ($6,$1,$2,'eleve',$3,$4,$5)",
            )
            .bind(etab)
            .bind(dossier)
            .bind(nom)
            .bind(eleve_id)
            .bind(confirme)
            .bind(Uuid::new_v4())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        for r in &b.responsables {
            let (choix, personne_id) = match &r.personne {
                ChoixPersonne::Nouvelle => ("nouveau", None),
                ChoixPersonne::Existante { personne_id } => ("existant", Some(*personne_id)),
            };
            let (foyer_choix, foyer_id) = match &r.foyer {
                None => (None, None),
                Some(ChoixFoyer::Nouveau) => (Some("nouveau"), None),
                Some(ChoixFoyer::Existant { foyer_id }) => (Some("existant"), Some(*foyer_id)),
            };
            sqlx::query(
                "INSERT INTO ent_inscription_resolution
                   (id, etablissement_id, dossier_id, cible, responsable_id, choix, personne_id,
                    foyer_choix, foyer_id)
                 VALUES ($8,$1,$2,'responsable',$3,$4,$5,$6,$7)",
            )
            .bind(etab)
            .bind(dossier)
            .bind(r.responsable_id)
            .bind(choix)
            .bind(personne_id)
            .bind(foyer_choix)
            .bind(foyer_id)
            .bind(Uuid::new_v4())
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        Ok(())
    }

    pub(crate) async fn responsables_tx(
        conn: &mut PgConnection,
        etab: Uuid,
        dossier_id: Uuid,
    ) -> Result<Vec<ResponsableRow>, EntDbError> {
        sqlx::query_as(&format!(
            "SELECT {COLS_RESPONSABLE}
               FROM ent_inscription_responsable WHERE etablissement_id = $1 AND dossier_id = $2
              ORDER BY rang"
        ))
        .bind(etab)
        .bind(dossier_id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)
    }

    /// Contrôle les choix humains contre les correspondances : un responsable ou un
    /// élève qui a des correspondances possibles ne passe pas sans décision explicite.
    async fn planifier_tx(
        conn: &mut PgConnection,
        etab: Uuid,
        d: &DossierRow,
        responsables: &[ResponsableRow],
        b: &ValidationBody,
    ) -> Result<PlanRapprochement, EntDbError> {
        let mut plan = PlanRapprochement::default();
        // Élève : rattachement à la fiche existante (ancien élève) ou création confirmée.
        let cands = Self::candidats_eleve_tx(conn, etab, d).await?;
        match &b.eleve {
            None if !cands.is_empty() => {
                return Err(conflit(
                    "une fiche élève correspond déjà : choisissez le rattachement ou la création",
                ))
            }
            None | Some(ChoixEleve::Nouveau) => {
                if cands.iter().any(|c| c.ine_identique) {
                    return Err(conflit(
                        "INE identique à une fiche existante : le rattachement est obligatoire",
                    ));
                }
            }
            Some(ChoixEleve::Existant {
                eleve_id,
                confirme_responsables_existants,
            }) => {
                let ok: Option<(Uuid,)> = sqlx::query_as(
                    "SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(eleve_id)
                .fetch_optional(&mut *conn)
                .await
                .map_err(db)?;
                ok.ok_or(EntDbError::Domain(DomainError::ReferenceInconnue))?;
                let (liens,): (i64,) = sqlx::query_as(
                    "SELECT count(*) FROM ent_eleve_lien_actif WHERE etablissement_id = $1 AND eleve_id = $2",
                )
                .bind(etab)
                .bind(eleve_id)
                .fetch_one(&mut *conn)
                .await
                .map_err(db)?;
                if liens > 0 && !confirme_responsables_existants {
                    return Err(conflit(
                        "cet élève a déjà des responsables : confirmation explicite requise avant tout rattachement",
                    ));
                }
                plan.eleve_existant = Some(*eleve_id);
            }
        }
        for res in &b.responsables {
            if !responsables.iter().any(|r| r.id == res.responsable_id) {
                return Err(invalide("responsable inconnu dans ce dossier"));
            }
        }
        // Les contrôles de rapprochement (correspondance sans choix, foyer à confirmer, personne
        // choisie deux fois…) sont ceux du port `integrer_declaration` : ils tournent dans la même
        // transaction que l'écriture, donc tout échoue ensemble.
        for res in &b.responsables {
            plan.resolutions.push(dossier_personnes::Resolution {
                cle: res.responsable_id,
                personne: Some(match &res.personne {
                    ChoixPersonne::Nouvelle => {
                        dossier_personnes::ResolutionPersonne::NouvellePersonne
                    }
                    ChoixPersonne::Existante { personne_id } => {
                        dossier_personnes::ResolutionPersonne::MemePersonne(*personne_id)
                    }
                }),
                foyer: res.foyer.as_ref().map(|f| match f {
                    ChoixFoyer::Nouveau => dossier_personnes::ResolutionFoyer::NouveauFoyer,
                    ChoixFoyer::Existant { foyer_id } => {
                        dossier_personnes::ResolutionFoyer::MemeFoyer(*foyer_id)
                    }
                }),
            });
        }
        Ok(plan)
    }

    /// Droits d'un lien selon le paramétrage de l'établissement ; à défaut, seul un
    /// titulaire de l'autorité parentale voit notes et vie scolaire (jamais codé en dur à « tout »).
    async fn droits_lien_tx(
        conn: &mut PgConnection,
        etab: Uuid,
        lien: &str,
        autorite: bool,
    ) -> Result<DroitsLien, EntDbError> {
        let p: Option<(bool, bool, bool, bool)> = sqlx::query_as(
            "SELECT peut_voir_notes, peut_voir_vs, peut_justifier_absence, peut_autoriser_sorties
               FROM ent_inscription_parametre_lien WHERE etablissement_id = $1 AND lien = $2",
        )
        .bind(etab)
        .bind(lien)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        Ok(match p {
            Some((n, v, j, s)) => DroitsLien {
                notes: n,
                vs: v,
                justifier: j,
                sorties: s,
            },
            None => DroitsLien {
                notes: autorite,
                vs: autorite,
                justifier: autorite,
                sorties: false,
            },
        })
    }

    /// Fiche élève : création par la **commande du socle 2** (`eleve_ports::creer_eleve_tx`) ;
    /// ce module n'écrit jamais lui-même dans `ent_eleve`. Élève « préinscrit » tant qu'aucune
    /// classe de l'année courante ne lui est affectée (arrivée en cours d'année seulement).
    async fn creer_eleve_tx(
        conn: &mut PgConnection,
        etab: Uuid,
        d: &DossierRow,
        regime: Option<&str>,
        actor: Uuid,
    ) -> Result<Uuid, EntDbError> {
        eleve_ports::creer_eleve_tx(
            conn,
            etab,
            &eleve_ports::NouvelEleve {
                nom: &d.eleve_nom,
                prenom: &d.eleve_prenom,
                ine: d.eleve_ine.as_deref(),
                sexe: d.eleve_sexe.as_deref(),
                date_naissance: d.eleve_date_naissance,
                naissance_commune: d.eleve_lieu_naissance.as_deref(),
                regime,
                statut: eleve_ports::StatutInitial::Preinscrit,
            },
            eleve_ports::OrigineFait {
                source: eleve_ports::SourceEleve::Admission,
                source_ref: Some(d.id),
            },
            actor,
        )
        .await
    }

    /// Personnes, foyers et liens : **une seule commande du socle 4**
    /// (`integrer_declaration_tx`), dans la transaction de la validation. Un lien vers une
    /// personne qui a déjà un compte reste en attente de sa confirmation. Renvoie les personnes
    /// payeuses.
    async fn rattacher_responsables_tx(
        conn: &mut PgConnection,
        etab: Uuid,
        eleve_id: Uuid,
        responsables: &[ResponsableRow],
        plan: &PlanRapprochement,
        actor: Uuid,
    ) -> Result<Vec<Uuid>, EntDbError> {
        let mut declarations = Vec::new();
        for r in responsables {
            let mut d = r.declaration()?;
            let droits = Self::droits_lien_tx(conn, etab, &r.lien, r.autorite_parentale).await?;
            d.droits = dossier_personnes::DroitsDeclares {
                notes: droits.notes,
                vs: droits.vs,
                justifier: droits.justifier,
                sorties: droits.sorties,
            };
            declarations.push(d);
        }
        let resultat = dossier_personnes::integrer_declaration_tx(
            conn,
            etab,
            eleve_id,
            &declarations,
            &plan.resolutions,
            dossier_personnes::SourceLien::Inscription,
            actor,
        )
        .await?;
        for r in &resultat.responsables {
            sqlx::query(
                "UPDATE ent_inscription_responsable SET personne_id = $3 WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(r.cle)
            .bind(r.personne_id)
            .execute(&mut *conn)
            .await
            .map_err(db)?;
        }
        Ok(resultat.personnes_payeuses())
    }

    // -- Préinscription : vérification (anti-énumération) --------------------

    /// INS-02, étape 1 — public. Même traitement et même réponse que le compte
    /// existe ou non : une demande est créée et un code envoyé dans tous les cas.
    pub async fn demarrer_preinscription(
        &self,
        etab: Uuid,
        email: &str,
    ) -> Result<DemarrerDto, EntDbError> {
        let email = normaliser_email(email)?;
        let id = Uuid::new_v4();
        let code = code_six_chiffres();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_preinscription_verification (id, etablissement_id, email, code_hash, expire_le)
             VALUES ($1,$2,$3,$4, now() + make_interval(mins => $5::int))",
        )
        .bind(id)
        .bind(etab)
        .bind(&email)
        .bind(empreinte_code(id, &code)?)
        .bind(i32::try_from(CODE_TTL_MINUTES).unwrap_or(15))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        let envoi = self
            .mailer()
            .send(OutgoingMail {
                to: email,
                subject: "Votre code de vérification (préinscription)".into(),
                body_text: format!(
                    "Bonjour,\n\nVotre code de vérification pour la préinscription est : {code}\n\
Il est valable {CODE_TTL_MINUTES} minutes.\n\n\
Si vous n'êtes pas à l'origine de cette demande, ignorez ce message.\n"
                ),
                attachments: vec![],
            })
            .await;
        if !matches!(envoi, Ok(ref r) if self.envoi_reussi(r)) {
            tracing::warn!("préinscription : code non envoyé (messagerie)");
        }
        Ok(DemarrerDto {
            demande_id: id,
            message: MESSAGE_DEMARRER.into(),
        })
    }

    fn nouveau_jeton() -> (String, String, DateTime<Utc>) {
        let (raw, hashed) = generate_reset_token();
        (
            raw,
            hashed,
            Utc::now() + Duration::minutes(JETON_TTL_MINUTES),
        )
    }

    /// INS-02, étape 2 — code reçu par e-mail. Erreur unique (« code invalide ou
    /// expiré ») quelle que soit la cause ; cinq essais au plus.
    pub async fn verifier_preinscription(
        &self,
        etab: Uuid,
        demande_id: Uuid,
        code: &str,
    ) -> Result<JetonPreinscriptionDto, EntDbError> {
        let generique = || invalide("code invalide ou expiré");
        let code = code.trim();
        if code.len() != 6 || !code.chars().all(|c| c.is_ascii_digit()) {
            return Err(generique());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let row: Option<(String, i16, DateTime<Utc>, Option<DateTime<Utc>>)> = sqlx::query_as(
            "SELECT code_hash, tentatives, expire_le, verifie_le FROM ent_preinscription_verification
              WHERE etablissement_id = $1 AND id = $2 AND methode = 'code' FOR UPDATE",
        )
        .bind(etab)
        .bind(demande_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((h, tentatives, expire, verifie)) = row else {
            return Err(generique());
        };
        if verifie.is_some() || expire < Utc::now() || tentatives >= CODE_ESSAIS_MAX {
            return Err(generique());
        }
        if !ent_auth::ct_eq(&h, &empreinte_code(demande_id, code)?) {
            sqlx::query("UPDATE ent_preinscription_verification SET tentatives = tentatives + 1 WHERE id = $1 AND etablissement_id = $2")
                .bind(demande_id)
                .bind(etab)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            commit(tx).await?;
            return Err(generique());
        }
        let (raw, hashed, fin) = Self::nouveau_jeton();
        sqlx::query(
            "UPDATE ent_preinscription_verification
                SET verifie_le = now(), jeton_hash = $2, jeton_expire_le = $3 WHERE id = $1 AND etablissement_id = $4",
        )
        .bind(demande_id)
        .bind(hashed)
        .bind(fin)
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        Ok(JetonPreinscriptionDto {
            jeton: raw,
            expire_le: fin,
        })
    }

    /// Variante « passkey / session » : une session ouverte dans cet
    /// établissement (passkey ou mot de passe + passkey) vaut vérification.
    pub async fn jeton_preinscription_depuis_session(
        &self,
        etab: Uuid,
        user_id: Uuid,
        role: &str,
    ) -> Result<JetonPreinscriptionDto, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // I0 pt 12 : seuls les responsables (profil parent) et les élèves majeurs reçoivent
        // un jeton famille — pas un professeur, un agent ni un élève mineur.
        match Role::parse(role) {
            Some(Role::Parent) => {}
            Some(Role::Eleve) => {
                let (majeur,): (bool,) = sqlx::query_as(
                    "SELECT EXISTS (
                        SELECT 1 FROM ent_eleve_compte c
                          JOIN ent_eleve e ON e.etablissement_id = c.etablissement_id AND e.id = c.eleve_id
                         WHERE c.etablissement_id = $1 AND c.user_id = $2
                           AND e.date_naissance IS NOT NULL
                           AND ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1)))",
                )
                .bind(etab)
                .bind(user_id)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
                if !majeur {
                    return Err(EntDbError::Forbidden);
                }
            }
            _ => return Err(EntDbError::Forbidden),
        }
        let (email,): (String,) = sqlx::query_as("SELECT lower(email) FROM ent_user WHERE id = $1")
            .bind(user_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or(EntDbError::Forbidden)?;
        let (raw, hashed, fin) = Self::nouveau_jeton();
        sqlx::query(
            "INSERT INTO ent_preinscription_verification
                (id, etablissement_id, email, code_hash, expire_le, verifie_le, methode, jeton_hash, jeton_expire_le)
             VALUES ($1,$2,$3,'-',now(),now(),'session',$4,$5)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(&email)
        .bind(hashed)
        .bind(fin)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(JetonPreinscriptionDto {
            jeton: raw,
            expire_le: fin,
        })
    }

    /// Jeton → e-mail vérifié (et compte s'il existe), dans CET établissement.
    pub async fn resoudre_jeton_preinscription(
        &self,
        etab: Uuid,
        jeton: &str,
    ) -> Result<Verifie, EntDbError> {
        if jeton.trim().is_empty() || jeton.len() > 256 {
            return Err(jeton_invalide());
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let row: Option<(String, String)> = sqlx::query_as(
            "SELECT email, methode FROM ent_preinscription_verification
              WHERE jeton_hash = $1 AND etablissement_id = $2 AND verifie_le IS NOT NULL
                AND jeton_expire_le > now()",
        )
        .bind(hash_token(jeton.trim()))
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((email, methode)) = row else {
            return Err(jeton_invalide());
        };
        let user: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM ent_user WHERE lower(email) = $1")
                .bind(&email)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        Ok(Verifie {
            email,
            user_id: user.map(|u| u.0),
            par_session: methode == "session",
        })
    }

    /// Établissement auquel un jeton de préinscription est lié (adresse sans
    /// établissement connu, mode souple) ; `None` si le jeton est inconnu.
    pub async fn etablissement_du_jeton_preinscription(
        &self,
        jeton: &str,
    ) -> Result<Option<Uuid>, EntDbError> {
        if jeton.trim().is_empty() || jeton.len() > 256 {
            return Ok(None);
        }
        let r: Option<(Uuid,)> = sqlx::query_as(
            "SELECT etablissement_id FROM ent_preinscription_verification WHERE jeton_hash = $1",
        )
        .bind(hash_token(jeton.trim()))
        .fetch_optional(self.pool())
        .await
        .map_err(db)?;
        Ok(r.map(|r| r.0))
    }

    /// Établissement d'une demande de vérification (mode souple ; le code reste exigé).
    pub async fn etablissement_de_demande_preinscription(
        &self,
        demande_id: Uuid,
    ) -> Result<Option<Uuid>, EntDbError> {
        let r: Option<(Uuid,)> = sqlx::query_as(
            "SELECT etablissement_id FROM ent_preinscription_verification WHERE id = $1",
        )
        .bind(demande_id)
        .fetch_optional(self.pool())
        .await
        .map_err(db)?;
        Ok(r.map(|r| r.0))
    }

    /// Établissement d'une invitation (même usage que ci-dessus).
    pub async fn etablissement_de_invitation(
        &self,
        jeton: &str,
    ) -> Result<Option<Uuid>, EntDbError> {
        if jeton.trim().is_empty() || jeton.len() > 256 {
            return Ok(None);
        }
        let r: Option<(Uuid,)> = sqlx::query_as(
            "SELECT etablissement_id FROM ent_inscription_invitation WHERE jeton_hash = $1",
        )
        .bind(hash_token(jeton.trim()))
        .fetch_optional(self.pool())
        .await
        .map_err(db)?;
        Ok(r.map(|r| r.0))
    }

    async fn campagnes_ouvertes(
        &self,
        etab: Uuid,
        nature: &str,
    ) -> Result<Vec<CampagneDto>, EntDbError> {
        let rows = sqlx::query_as::<_, CampagneRow>(&format!(
            "SELECT {COLS_CAMPAGNE} FROM ent_inscription_campagne
              WHERE etablissement_id = $1 AND nature = $2 AND statut = 'ouverte'
                AND (date_ouverture IS NULL OR date_ouverture <= ent_aujourdhui_etab($1))
                AND (date_cloture IS NULL OR date_cloture >= ent_aujourdhui_etab($1))
              ORDER BY annee_cible, libelle"
        ))
        .bind(etab)
        .bind(nature)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for r in rows {
            out.push(self.campagne_dto(etab, r, false).await?);
        }
        Ok(out)
    }

    /// Espace famille (après vérification) : « Nous avons déjà vos informations ? »,
    /// campagnes ouvertes, dossiers déposés avec cette adresse dans CET établissement.
    pub async fn espace_preinscription(
        &self,
        etab: Uuid,
        jeton: &str,
    ) -> Result<EspacePreinscriptionDto, EntDbError> {
        let v = self.resoudre_jeton_preinscription(etab, jeton).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let profil = match v.user_id {
            None => None,
            Some(u) => {
                let p: Option<(Option<String>, Option<String>, Option<String>, Option<String>, Option<String>)> =
                    sqlx::query_as(
                        "SELECT nom, prenom, civilite, telephone, adresse FROM ent_profil_personnel WHERE user_id = $1",
                    )
                    .bind(u)
                    .fetch_optional(&mut *tx)
                    .await
                    .map_err(db)?;
                match p {
                    Some((nom, prenom, civilite, telephone, adresse)) => Some(ProfilDto {
                        nom,
                        prenom,
                        civilite,
                        telephone,
                        adresse,
                    }),
                    None => {
                        let (nom,): (Option<String>,) =
                            sqlx::query_as("SELECT display_name FROM ent_user WHERE id = $1")
                                .bind(u)
                                .fetch_one(&mut *tx)
                                .await
                                .map_err(db)?;
                        Some(ProfilDto {
                            nom,
                            ..Default::default()
                        })
                    }
                }
            }
        };
        Ok(EspacePreinscriptionDto {
            email: v.email.clone(),
            connu: v.user_id.is_some(),
            profil,
            campagnes: self.campagnes_ouvertes(etab, "admission").await?,
            dossiers: {
                let mut l = self
                    .resumes(
                        etab,
                        "AND d.deposant_email = $3 AND ($2::uuid IS NULL)",
                        (None, Some(v.email.clone())),
                    )
                    .await?;
                self.masquer_resumes_famille(etab, &mut l).await?;
                let mut gardes = Vec::with_capacity(l.len());
                for r in l {
                    if !self.deposant_ecarte(etab, r.eleve_id, &v.email).await? {
                        gardes.push(r);
                    }
                }
                gardes
            },
            message_confidentialite: MESSAGE_CONFIDENTIALITE.into(),
        })
    }

    /// Élève connu : la personne de cette adresse est-elle écartée (lien suspendu ou interdit) ?
    pub(crate) async fn deposant_ecarte(
        &self,
        etab: Uuid,
        eleve: Option<Uuid>,
        email: &str,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        crate::inscriptions_accords::lien_ferme_tx(&mut tx, etab, eleve, email).await
    }

    /// INS-02 : dépôt d'une préinscription. Le déposant est l'adresse vérifiée.
    /// Dépôt d'un seul enfant : une démarche d'un enfant (le dépôt de fratrie est
    /// [`PgEnt::deposer_demarche`]).
    pub async fn deposer_preinscription(
        &self,
        etab: Uuid,
        jeton: &str,
        b: &PreinscriptionBody,
    ) -> Result<DossierDto, EntDbError> {
        let demarche = self
            .deposer_demarche(
                etab,
                jeton,
                &DemarcheBody {
                    campagne_id: b.campagne_id,
                    utiliser_mes_infos: b.utiliser_mes_infos,
                    enregistrer_profil: b.enregistrer_profil,
                    enfants: vec![EnfantDemarcheBody {
                        eleve: b.eleve.clone(),
                        voeux: Vec::new(),
                    }],
                    responsable: b.responsable.clone(),
                    second_parent: b.second_parent.clone(),
                    autres_responsables: Vec::new(),
                },
            )
            .await?;
        let id = demarche
            .dossiers
            .first()
            .map(|d| d.id)
            .ok_or_else(introuvable)?;
        self.dossier_famille(etab, jeton, id).await
    }

    pub(crate) async fn journal_identite_tx(
        conn: &mut PgConnection,
        user_id: Uuid,
        action: &str,
        etab: Uuid,
    ) -> Result<(), EntDbError> {
        sqlx::query(
            "INSERT INTO ent_identite_journal (id, user_id, action, etablissement_id) VALUES ($1,$2,$3,$4)",
        )
        .bind(Uuid::new_v4())
        .bind(user_id)
        .bind(action)
        .bind(etab)
        .execute(conn)
        .await
        .map_err(db)?;
        Ok(())
    }

    /// Dossier déposé avec l'adresse vérifiée (sinon « introuvable »).
    pub(crate) async fn dossier_du_deposant(
        &self,
        etab: Uuid,
        jeton: &str,
        id: Uuid,
    ) -> Result<(Verifie, DossierRow), EntDbError> {
        let v = self.resoudre_jeton_preinscription(etab, jeton).await?;
        let d = self.dossier_row(etab, id).await?;
        if d.deposant_email.as_deref() != Some(v.email.as_str()) {
            return Err(introuvable());
        }
        // Réinscription : l'élève est connu, l'adresse vérifiée ne suffit plus. Un lien suspendu, terminé, sans autorité
        // parentale ou visé par une interdiction ferme le dossier (audit du 2026-12-22, 02-03).
        if d.nature == "reinscription" {
            let ouvert = match (v.user_id, d.eleve_id) {
                (Some(u), Some(e)) => self.est_titulaire_autorise(etab, u, e).await?,
                _ => false,
            };
            if !ouvert {
                return Err(introuvable());
            }
        }
        // Élève connu, toute démarche : un lien suspendu ou interdit après le dépôt ferme aussi le dossier.
        if self.deposant_ecarte(etab, d.eleve_id, &v.email).await? {
            return Err(introuvable());
        }
        Ok((v, d))
    }

    pub async fn dossier_famille(
        &self,
        etab: Uuid,
        jeton: &str,
        id: Uuid,
    ) -> Result<DossierDto, EntDbError> {
        let (v, d) = self.dossier_du_deposant(etab, jeton, id).await?;
        let mut actions = Vec::new();
        if matches!(
            d.statut.as_str(),
            "deposee" | "en_instruction" | "incomplet" | "liste_attente" | "admis"
        ) {
            actions.push("deposer_piece".to_string());
        }
        if d.statut == "validee" {
            actions.push("coordonnees_bancaires".to_string());
        }
        self.dossier_dto(etab, d, LecteurDossier::Famille(v.user_id), actions)
            .await
    }

    /// La famille déclare une pièce déposée (nom du fichier ; le stockage du
    /// fichier passera par le service documentaire, voir limites).
    pub async fn deposer_piece_famille(
        &self,
        etab: Uuid,
        jeton: &str,
        id: Uuid,
        code: &str,
        nom_fichier: &str,
    ) -> Result<DossierDto, EntDbError> {
        let (_, d) = self.dossier_du_deposant(etab, jeton, id).await?;
        let nom = nom_fichier.trim();
        if nom.is_empty() || nom.chars().count() > 200 || nom.contains(['/', '\\']) {
            return Err(invalide("nom de fichier invalide"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Action de la famille : l'état visible décide (règle 1), jamais un état non publié ; sous le verrou du dossier
        // (D-069 F12), pas avant.
        dossier_tx(&mut tx, etab, id).await?;
        crate::inscriptions_decisions::exiger_dossier_stable_famille_tx(&mut tx, etab, id).await?;
        if !matches!(
            d.statut.as_str(),
            "deposee" | "en_instruction" | "incomplet" | "liste_attente" | "admis"
        ) {
            return Err(conflit("dossier clos"));
        }
        let n = sqlx::query(
            "UPDATE ent_inscription_piece SET statut = 'deposee', nom_fichier = $4, motif_refus = NULL,
                    maj_par = NULL, maj_le = now()
              WHERE etablissement_id = $1 AND dossier_id = $2 AND code = $3
                AND statut IN ('attendue', 'refusee', 'deposee')",
        )
        .bind(etab)
        .bind(id)
        .bind(code)
        .bind(nom)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if n.rows_affected() == 0 {
            return Err(introuvable());
        }
        suivi_tx(
            &mut tx,
            etab,
            id,
            "piece",
            None,
            Some(&format!("Pièce « {code} » déposée")),
            true,
            None,
        )
        .await?;
        commit(tx).await?;
        self.dossier_famille(etab, jeton, id).await
    }

    // -- Coordonnées bancaires (D-014, INS-14) --------------------------------

    /// IBAN connus de la personne dans d'AUTRES établissements (mandats actifs
    /// des foyers où elle est payeuse), déchiffrés pour être masqués.
    /// Les IBAN que la personne peut reprendre d'un autre établissement : les siens seulement (07-02). Un mandat ancien, sans
    /// payeur enregistré, n'est proposé que si elle est l'unique payeur que ce foyer ait connu.
    async fn ibans_reprenables(
        &self,
        etab: Uuid,
        user_id: Uuid,
    ) -> Result<Vec<(Uuid, String, Option<String>, String)>, EntDbError> {
        let rows: Vec<(Uuid, String, Option<String>, String)> = sqlx::query_as(
            "SELECT DISTINCT m.id, m.iban, m.bic, m.titulaire
               FROM ent_eleve_lien_actif l
               JOIN ent_fac_sepa_mandat m
                 ON m.foyer_id = ent_lien_debiteur(l.etablissement_id, l.id, l.foyer_id) AND m.etablissement_id = l.etablissement_id
              WHERE l.user_id = $1 AND l.est_payeur AND l.etablissement_id <> $2 AND m.statut = 'actif'
                AND (m.payeur_user_id = $1
                     OR (m.payeur_user_id IS NULL
                         AND NOT EXISTS (SELECT 1 FROM ent_eleve_lien o
                                          WHERE o.etablissement_id = m.etablissement_id
                                            AND ent_lien_debiteur(o.etablissement_id, o.id, o.foyer_id) = m.foyer_id
                                            AND o.est_payeur AND o.user_id IS DISTINCT FROM $1)))",
        )
        .bind(user_id)
        .bind(etab)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        let champs = ChampsSensibles::depuis_env();
        let mut out: Vec<(Uuid, String, Option<String>, String)> = Vec::new();
        for (id, iban, bic, tit) in rows {
            let iban = champs.ouvrir(T_MANDAT, "iban", id, &iban)?;
            let bic = champs.ouvrir_opt(T_MANDAT, "bic", id, bic)?;
            let tit = champs.ouvrir(T_MANDAT, "titulaire", id, &tit)?;
            if !out.iter().any(|o| o.1 == iban) {
                out.push((id, iban, bic, tit));
            }
        }
        Ok(out)
    }

    async fn demande_mandat_dto(
        &self,
        etab: Uuid,
        dossier_id: Uuid,
    ) -> Result<Option<MandatDemandeDto>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let r: Option<(Uuid, String, String, String, Option<Uuid>)> = sqlx::query_as(
            "SELECT id, iban, source, statut, mandat_id FROM ent_mandat_sepa_demande
              WHERE etablissement_id = $1 AND dossier_id = $2 AND statut IN ('a_signer', 'signe')",
        )
        .bind(etab)
        .bind(dossier_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((id, iban, source, statut, mandat_id)) = r else {
            return Ok(None);
        };
        let iban = ChampsSensibles::depuis_env().ouvrir(T_DEMANDE, "iban", id, &iban)?;
        let rum = match mandat_id {
            Some(m) => sqlx::query_as::<_, (String,)>(
                "SELECT rum FROM ent_fac_sepa_mandat WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(m)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .map(|r| r.0),
            None => None,
        };
        Ok(Some(MandatDemandeDto {
            id,
            iban_masque: masquer_iban(&iban),
            source,
            statut,
            rum,
        }))
    }

    async fn dossier_valide_du_deposant(
        &self,
        etab: Uuid,
        jeton: &str,
        id: Uuid,
    ) -> Result<(Verifie, DossierRow), EntDbError> {
        let (v, d) = self.dossier_du_deposant(etab, jeton, id).await?;
        if d.statut != "validee" {
            return Err(conflit(
                "coordonnées bancaires demandées à la validation de l'inscription",
            ));
        }
        Ok((v, d))
    }

    pub async fn coordonnees_bancaires_famille(
        &self,
        etab: Uuid,
        jeton: &str,
        id: Uuid,
    ) -> Result<CoordonneesBancairesDto, EntDbError> {
        let (v, d) = self.dossier_valide_du_deposant(etab, jeton, id).await?;
        // B-03 : un IBAN d'un autre établissement n'est proposé qu'à une session
        // authentifiée ; un simple code reçu par e-mail ne suffit jamais.
        let propositions = match (d.reutilise_identite && v.par_session, v.user_id) {
            (true, Some(u)) => self
                .ibans_reprenables(etab, u)
                .await?
                .into_iter()
                .map(|(pid, iban, _, tit)| IbanProposeDto {
                    proposition_id: pid,
                    iban_masque: masquer_iban(&iban),
                    titulaire_initiales: initiales(&tit),
                })
                .collect(),
            _ => Vec::new(),
        };
        Ok(CoordonneesBancairesDto {
            propositions,
            mandat: self.demande_mandat_dto(etab, id).await?,
        })
    }

    /// Reprendre un IBAN proposé (masqué) ou en saisir un : crée un mandat **à signer**.
    pub async fn demander_mandat_famille(
        &self,
        etab: Uuid,
        jeton: &str,
        id: Uuid,
        b: &MandatBody,
    ) -> Result<MandatDemandeDto, EntDbError> {
        let (v, d) = self.dossier_valide_du_deposant(etab, jeton, id).await?;
        let (iban, bic, titulaire, source) = match b.proposition_id {
            Some(pid) => {
                if !v.par_session {
                    return Err(invalide(
                        "reprise d'un IBAN : connectez-vous à votre compte pour la demander",
                    ));
                }
                let (true, Some(u)) = (d.reutilise_identite, v.user_id) else {
                    return Err(introuvable());
                };
                let p = self
                    .ibans_reprenables(etab, u)
                    .await?
                    .into_iter()
                    .find(|p| p.0 == pid)
                    .ok_or_else(introuvable)?;
                (p.1, p.2, p.3, "reprise")
            }
            None => {
                let iban = normalize_iban(b.iban.as_deref().unwrap_or_default())
                    .map_err(|_| invalide("IBAN invalide"))?;
                let tit = opt(&b.titulaire).ok_or(invalide("titulaire du compte obligatoire"))?;
                if tit.chars().count() > 70 {
                    return Err(invalide("titulaire trop long (70 caractères)"));
                }
                (iban, opt(&b.bic), tit, "saisie")
            }
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        // Foyer payeur : celui du lien du déposant (rang 1) avec l'élève.
        let foyer: Option<(Uuid,)> = sqlx::query_as(
            "SELECT ent_lien_debiteur(l.etablissement_id, l.id, l.foyer_id) FROM ent_inscription_responsable r
               JOIN ent_eleve_lien l ON l.personne_id = r.personne_id AND l.etablissement_id = r.etablissement_id
              WHERE r.etablissement_id = $1 AND r.dossier_id = $2 AND r.rang = 1
                AND l.eleve_id = $3 AND l.foyer_id IS NOT NULL
                -- Le mandat engage un payeur : dès qu'un payeur est désigné pour l'enfant, seul l'un d'eux peut signer.
                AND (l.est_payeur OR NOT EXISTS (SELECT 1 FROM ent_eleve_lien p
                      WHERE p.etablissement_id = l.etablissement_id AND p.eleve_id = l.eleve_id AND p.est_payeur
                        AND p.suspendu_le IS NULL))",
        )
        .bind(etab)
        .bind(id)
        .bind(d.eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let foyer = foyer
            .ok_or(conflit(
                "aucun foyer payeur pour ce dossier : le mandat se signe par un payeur de l'enfant",
            ))?
            .0;
        let demande_id = Uuid::new_v4();
        let champs = ChampsSensibles::depuis_env();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "UPDATE ent_mandat_sepa_demande SET statut = 'annule'
              WHERE etablissement_id = $1 AND dossier_id = $2 AND statut = 'a_signer'",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let ins = sqlx::query(
            "INSERT INTO ent_mandat_sepa_demande
                (id, etablissement_id, dossier_id, foyer_id, iban, bic, titulaire, source, demande_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(demande_id)
        .bind(etab)
        .bind(id)
        .bind(foyer)
        .bind(champs.sceller(T_DEMANDE, "iban", demande_id, &iban)?)
        .bind(champs.sceller_opt(T_DEMANDE, "bic", demande_id, bic.as_deref())?)
        .bind(champs.sceller(T_DEMANDE, "titulaire", demande_id, &titulaire)?)
        .bind(source)
        .bind(v.user_id)
        .execute(&mut *tx)
        .await;
        if let Err(e) = ins {
            return Err(match map_sqlx("inscriptions", e) {
                DomainError::Conflit => conflit("mandat déjà signé pour ce dossier"),
                d => EntDbError::Domain(d),
            });
        }
        if source == "reprise" {
            if let Some(u) = v.user_id {
                Self::journal_identite_tx(&mut tx, u, "iban_repris", etab).await?;
            }
        }
        publier(
            &mut tx,
            etab,
            types::MANDAT_SEPA_A_SIGNER,
            AggregateKind::Admission,
            id,
            d.eleve_id,
            json!({ "dossier_id": id, "demande_id": demande_id, "source": source }),
            v.user_id,
        )
        .await?;
        commit(tx).await?;
        self.demande_mandat_dto(etab, id)
            .await?
            .ok_or_else(introuvable)
    }

    /// Signature du nouveau mandat (consentement explicite horodaté) : le mandat
    /// actif est créé dans l'établissement (domaine facturation, chiffré D3).
    pub async fn signer_mandat_famille(
        &self,
        etab: Uuid,
        jeton: &str,
        id: Uuid,
    ) -> Result<MandatDemandeDto, EntDbError> {
        let (v, _d) = self.dossier_valide_du_deposant(etab, jeton, id).await?;
        let champs = ChampsSensibles::depuis_env();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Uuid, Uuid, String, Option<String>, String)> = sqlx::query_as(
            "SELECT id, foyer_id, iban, bic, titulaire FROM ent_mandat_sepa_demande
              WHERE etablissement_id = $1 AND dossier_id = $2 AND statut = 'a_signer' FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (demande_id, foyer, iban, bic, tit) = r.ok_or(conflit("aucun mandat à signer"))?;
        let iban = champs.ouvrir(T_DEMANDE, "iban", demande_id, &iban)?;
        let bic = champs.ouvrir_opt(T_DEMANDE, "bic", demande_id, bic)?;
        let tit = champs.ouvrir(T_DEMANDE, "titulaire", demande_id, &tit)?;
        let (actif,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_fac_sepa_mandat WHERE etablissement_id = $1 AND foyer_id = $2 AND statut = 'actif'",
        )
        .bind(etab)
        .bind(foyer)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if actif > 0 {
            return Err(conflit("un mandat actif existe déjà pour ce foyer"));
        }
        let rum = format!(
            "INS-{}",
            demande_id.simple().to_string()[..16].to_uppercase()
        );
        let mut m = plan_creer_mandat_sepa(CreerMandatSepa {
            etablissement_id: etab,
            foyer_id: foyer,
            rum,
            iban,
            bic,
            titulaire: tit,
            signe_at: Utc::now(),
            actor_user_id: v.user_id.unwrap_or_default(),
        })
        .map_err(|_| invalide("coordonnées bancaires invalides"))?;
        m.created_by_user_id = v.user_id;
        // F1 (R-F1) : le mandat et l'historique d'IBAN sont écrits par le service de facturation
        // (commande), plus par ce module ; événement et journal inclus, dans cette transaction.
        crate::facturation_mandats::creer_mandat_signe_tx(&mut tx, &champs, &m, "inscription")
            .await?;
        sqlx::query(
            "UPDATE ent_mandat_sepa_demande SET statut = 'signe', mandat_id = $2, signe_le = now() WHERE id = $1 AND etablissement_id = $3",
        )
        .bind(demande_id)
        .bind(m.id)
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        self.demande_mandat_dto(etab, id)
            .await?
            .ok_or_else(introuvable)
    }

    // -- Invitations (INS-13, D-014 second parent) ---------------------------

    /// Accepter une invitation (lien reçu par e-mail = adresse confirmée), **en une seule
    /// transaction** : compte (créé ou existant), appartenance, rattachement de la fiche
    /// et activation des liens en attente. Une fiche déjà rattachée à un compte n'est
    /// jamais réassignée : seul son titulaire peut confirmer.
    pub async fn accepter_invitation(
        &self,
        etab: Uuid,
        jeton: &str,
    ) -> Result<InvitationAccepteeDto, EntDbError> {
        if jeton.trim().is_empty() || jeton.len() > 256 {
            return Err(invalide("invitation invalide ou expirée"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let inv: Option<(Uuid, Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT i.id, i.personne_id, i.responsable_id, i.email FROM ent_inscription_invitation i
              WHERE i.jeton_hash = $1 AND i.etablissement_id = $2
                AND i.statut IN ('a_envoyer', 'envoyee', 'non_envoyee')
                AND i.expire_le > now()
              FOR UPDATE",
        )
        .bind(hash_token(jeton.trim()))
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (inv_id, personne_id, responsable_id, email) =
            inv.ok_or(invalide("invitation invalide ou expirée"))?;
        let (nom, prenom, user_fiche, email_fiche): (String, Option<String>, Option<Uuid>, Option<String>) = sqlx::query_as(
            "SELECT nom, prenom, user_id, email FROM ent_personne WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(personne_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        // Une fiche déjà connue de l'établissement (rapprochée sur choix humain) ne peut être
        // rattachée qu'à un compte de SON adresse : une adresse saisie par un tiers dans un
        // dossier ne suffit jamais à s'approprier une fiche existante.
        if user_fiche.is_none()
            && !email_fiche
                .as_deref()
                .is_some_and(|e| e.trim().eq_ignore_ascii_case(email.trim()))
        {
            return Err(conflit(
                "l'adresse de l'invitation ne correspond pas à la fiche : contactez l'établissement",
            ));
        }
        let existant: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM ent_user WHERE lower(email) = lower($1)")
                .bind(&email)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let (user_id, cree) = match (user_fiche, existant) {
            // Confirmation par le titulaire du compte déjà rattaché à la fiche.
            (Some(pu), Some((u,))) if pu == u => (u, false),
            (Some(_), _) => {
                return Err(conflit(
                    "cette fiche est déjà rattachée à un autre compte : contactez l'établissement",
                ))
            }
            (None, Some((u,))) => (u, false),
            (None, None) => {
                let mdp = format!("{}Aa9!", ent_auth::generate_temp_password());
                let libelle = match &prenom {
                    Some(p) => format!("{p} {nom}"),
                    None => nom.clone(),
                };
                let hash = ent_auth::hash_password(&mdp).map_err(ent_auth::AuthError::from)?;
                let u = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_user (id, email, password_hash, display_name, activation_attendue, created_at, updated_at)
                     VALUES ($1,$2,$3,$4,true,now(),now())",
                )
                .bind(u)
                .bind(&email)
                .bind(hash)
                .bind(libelle)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                (u, true)
            }
        };
        // Rattachement à l'établissement (confirmé par la personne).
        sqlx::query(
            "INSERT INTO ent_membership (user_id, etablissement_id, role, created_at)
             VALUES ($1,$2,'parent',now()) ON CONFLICT DO NOTHING",
        )
        .bind(user_id)
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if user_fiche.is_none() {
            // Commande du socle 4 : garde « personne sans compte » et « compte déjà rattaché ».
            dossier_personnes::rattacher_compte_tx(&mut tx, etab, personne_id, user_id).await?;
        }
        // Liens en attente de CETTE invitation : actifs seulement maintenant, par la commande
        // de confirmation du socle 4.
        dossier_personnes::confirmer_liens_attente_tx(
            &mut tx,
            etab,
            personne_id,
            &dossier_personnes::FiltreAttente {
                source: Some(dossier_personnes::SourceLien::Inscription),
                source_ref: Some(responsable_id),
                ..Default::default()
            },
            user_id,
        )
        .await?;
        sqlx::query(
            "UPDATE ent_inscription_invitation SET statut = 'acceptee', accepte_le = now(), user_id = $2 WHERE id = $1 AND etablissement_id = $3",
        )
        .bind(inv_id)
        .bind(user_id)
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        Self::journal_identite_tx(
            &mut tx,
            user_id,
            if cree {
                "compte_cree"
            } else {
                "compte_rattache"
            },
            etab,
        )
        .await?;
        publier(
            &mut tx,
            etab,
            types::PERSONNE_COMPTE_RATTACHE,
            AggregateKind::Personne,
            personne_id,
            None,
            json!({ "personne_id": personne_id, "source": "invitation" }),
            Some(user_id),
        )
        .await?;
        publier(
            &mut tx,
            etab,
            types::INVITATION_ACCEPTEE,
            AggregateKind::Personne,
            personne_id,
            None,
            json!({ "invitation_id": inv_id }),
            Some(user_id),
        )
        .await?;
        commit(tx).await?;
        if cree {
            let base = std::env::var("ENT_PUBLIC_BASE_URL").unwrap_or_default();
            if let Err(e) = self
                .envoyer_lien_reinitialisation(
                    user_id,
                    &base,
                    60,
                    "Activez votre compte ENT",
                    "Votre compte a été créé. Pour choisir votre mot de passe puis enregistrer une passkey, ouvrez ce lien (valable 60 minutes)",
                )
                .await
            {
                tracing::warn!("invitation acceptée : lien d'activation non envoyé ({e})");
            }
        }
        Ok(InvitationAccepteeDto {
            resultat: if cree {
                "compte_cree"
            } else {
                "compte_rattache"
            }
            .into(),
            message: if cree {
                "Votre compte est créé. Un lien pour choisir votre mot de passe vous a été envoyé."
                    .into()
            } else {
                "Votre compte existant est désormais rattaché à cet établissement.".into()
            },
        })
    }

    /// Droits par type de lien (paramétrage de l'établissement ; valeurs par défaut sinon).
    /// Champs facultatifs du formulaire de préinscription (lieu de naissance, filière), par campagne.
    pub async fn regler_formulaire_campagne_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        campagne_id: Uuid,
        b: &ReglageFormulaireBody,
    ) -> Result<CampagneDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let n = sqlx::query(
            "UPDATE ent_inscription_campagne SET demande_lieu_naissance = $3, demande_filiere = $4
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(campagne_id)
        .bind(b.lieu_naissance)
        .bind(b.filiere)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(introuvable());
        }
        inscriptions_modele::nouvelle_version_tx(
            &mut tx,
            etab,
            campagne_id,
            Some("formulaire"),
            actor,
        )
        .await?;
        tx.commit().await?;
        let r = self.campagne_row(etab, campagne_id).await?;
        self.campagne_dto(etab, r, true).await
    }

    pub async fn parametres_liens_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<ParametreLienDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let mut conn = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut out = Vec::new();
        for lien in ["mere", "pere", "tuteur", "autre"] {
            let d = Self::droits_lien_tx(&mut conn, etab, lien, lien != "autre").await?;
            out.push(ParametreLienDto {
                lien: lien.into(),
                peut_voir_notes: d.notes,
                peut_voir_vs: d.vs,
                peut_justifier_absence: d.justifier,
                peut_autoriser_sorties: d.sorties,
            });
        }
        Ok(out)
    }

    pub async fn definir_parametre_lien_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        p: &ParametreLienDto,
    ) -> Result<(), EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        if !matches!(p.lien.as_str(), "mere" | "pere" | "tuteur" | "autre") {
            return Err(invalide("type de lien inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_inscription_parametre_lien
                (etablissement_id, lien, peut_voir_notes, peut_voir_vs, peut_justifier_absence,
                 peut_autoriser_sorties, modifie_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7)
             ON CONFLICT (etablissement_id, lien) DO UPDATE SET
                peut_voir_notes = $3, peut_voir_vs = $4, peut_justifier_absence = $5,
                peut_autoriser_sorties = $6, modifie_par = $7, updated_at = now()",
        )
        .bind(etab)
        .bind(&p.lien)
        .bind(p.peut_voir_notes)
        .bind(p.peut_voir_vs)
        .bind(p.peut_justifier_absence)
        .bind(p.peut_autoriser_sorties)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await?;
        Ok(())
    }

    /// Refuser une invitation : le lien en attente est annulé, aucun accès n'est ouvert.
    pub async fn refuser_invitation(&self, etab: Uuid, jeton: &str) -> Result<(), EntDbError> {
        if jeton.trim().is_empty() || jeton.len() > 256 {
            return Err(invalide("invitation invalide ou expirée"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let inv: Option<(Uuid, Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, personne_id, responsable_id FROM ent_inscription_invitation
              WHERE jeton_hash = $1 AND etablissement_id = $2
                AND statut IN ('a_envoyer', 'envoyee', 'non_envoyee') AND expire_le > now()
              FOR UPDATE",
        )
        .bind(hash_token(jeton.trim()))
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (inv_id, personne_id, responsable_id) =
            inv.ok_or(invalide("invitation invalide ou expirée"))?;
        dossier_personnes::refuser_liens_attente_tx(
            &mut tx,
            etab,
            personne_id,
            &dossier_personnes::FiltreAttente {
                source: Some(dossier_personnes::SourceLien::Inscription),
                source_ref: Some(responsable_id),
                ..Default::default()
            },
            None,
        )
        .await?;
        // Lien déjà actif (personne sans compte au moment de la validation) : suspendu, pour
        // qu'il ne s'active jamais avec un compte ouvert plus tard sur cette fiche.
        let dossier: Option<(Uuid,)> = sqlx::query_as(
            "SELECT d.eleve_id FROM ent_inscription_invitation i
               JOIN ent_inscription_dossier d ON d.id = i.dossier_id AND d.etablissement_id = i.etablissement_id
              WHERE i.id = $1 AND i.etablissement_id = $2 AND d.eleve_id IS NOT NULL",
        )
        .bind(inv_id)
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some((eleve_id,)) = dossier {
            dossier_personnes::suspendre_lien_personne_tx(
                &mut tx,
                etab,
                personne_id,
                eleve_id,
                "Refus du responsable désigné (invitation)",
                None,
            )
            .await?;
        }
        sqlx::query(
            "UPDATE ent_inscription_invitation SET statut = 'refusee' WHERE id = $1 AND etablissement_id = $2",
        )
        .bind(inv_id)
        .bind(etab)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        Ok(())
    }

    // -- Réinscription par la famille (INS-07, INS-08) -------------------------

    pub(crate) async fn exiger_lien_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve_id: Option<Uuid>,
    ) -> Result<(), EntDbError> {
        if Role::parse(role) != Some(Role::Parent) {
            return Err(EntDbError::Forbidden);
        }
        let Some(e) = eleve_id else {
            return Err(introuvable());
        };
        if self.est_titulaire_autorise(etab, actor, e).await? {
            Ok(())
        } else {
            Err(introuvable())
        }
    }

    /// Dossiers de réinscription des enfants du responsable (campagnes ouvertes).
    pub async fn reinscriptions_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<DossierDto>, EntDbError> {
        if Role::parse(role) != Some(Role::Parent) {
            return Err(EntDbError::Forbidden);
        }
        let ids: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT d.id FROM ent_inscription_dossier d
               JOIN ent_inscription_campagne c ON c.id = d.campagne_id AND c.etablissement_id = d.etablissement_id
               JOIN ent_eleve_lien_famille l ON l.eleve_id = d.eleve_id AND l.etablissement_id = d.etablissement_id
              WHERE d.etablissement_id = $1 AND d.nature = 'reinscription' AND c.statut = 'ouverte'
                AND l.user_id = $2 AND l.autorite_parentale
              ORDER BY d.eleve_nom, d.eleve_prenom",
        )
        .bind(etab)
        .bind(actor)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        let mut out = Vec::new();
        for (id,) in ids {
            let d = self.dossier_row(etab, id).await?;
            let mut actions = Vec::new();
            if matches!(d.statut.as_str(), "brouillon" | "deposee") {
                let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
                if !date_limite_depassee_tx(&mut tx, etab, id).await? {
                    actions.push("confirmer".into());
                }
                actions.push("annoncer_depart".into());
            }
            // Tant que le secrétariat n'a pas confirmé, la famille peut revenir sur son départ.
            let depart_en_attente: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_depart
                                 WHERE etablissement_id = $1 AND dossier_id = $2 AND statut = 'prepare')",
            )
            .bind(etab)
            .bind(id)
            .fetch_one(&mut *TenantTx::begin(self.pool(), etab).await?)
            .await
            .map_err(db)?;
            if depart_en_attente && d.etat == "non_reinscription_famille" {
                actions.push("annuler_depart".into());
            }
            out.push(
                self.dossier_dto(etab, d, LecteurDossier::Famille(Some(actor)), actions)
                    .await?,
            );
        }
        Ok(out)
    }

    pub async fn confirmer_reinscription_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ConfirmationReinscriptionBody,
    ) -> Result<DossierDto, EntDbError> {
        let regime = regime_valide(&b.regime)?;
        let d = self.dossier_row(etab, id).await?;
        if d.nature != "reinscription" {
            return Err(introuvable());
        }
        self.exiger_lien_famille(etab, actor, role, d.eleve_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = dossier_tx(&mut tx, etab, id).await?;
        let (ouverte,): (bool,) = sqlx::query_as(
            "SELECT statut = 'ouverte' FROM ent_inscription_campagne WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(d.campagne_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !ouverte || !matches!(d.statut.as_str(), "brouillon" | "deposee") {
            return Err(conflit("réinscription non modifiable"));
        }
        if date_limite_depassee_tx(&mut tx, etab, id).await? {
            return Err(conflit(
                "La date limite de réinscription est passée : contactez le secrétariat, qui peut la prolonger.",
            ));
        }
        let email: Option<(String,)> =
            sqlx::query_as("SELECT lower(email) FROM ent_user WHERE id = $1")
                .bind(actor)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        sqlx::query(
            "UPDATE ent_inscription_dossier SET regime_demande = COALESCE($3, regime_demande),
                    deposant_user_id = $4, deposant_email = $5, depose_le = now(), updated_at = now()
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .bind(&regime)
        .bind(actor)
        .bind(email.map(|e| e.0))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if d.statut == "brouillon" {
            transitionner_tx(
                &mut tx,
                etab,
                &d,
                "confirmee",
                Cause::Etape,
                Some("Réinscription confirmée par la famille"),
                Some(actor),
            )
            .await?;
        }
        let annee: (String,) =
            sqlx::query_as("SELECT annee_cible FROM ent_inscription_campagne WHERE id = $1 AND etablissement_id = $2")
                .bind(d.campagne_id)
                .bind(etab)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        publier(
            &mut tx,
            etab,
            types::ELEVE_REINSCRIPTION_CONFIRMEE,
            AggregateKind::Eleve,
            d.eleve_id.unwrap_or_default(),
            d.eleve_id,
            json!({ "dossier_id": id, "annee_cible": annee.0 }),
            Some(actor),
        )
        .await?;
        commit(tx).await?;
        let d = self.dossier_row(etab, id).await?;
        self.dossier_dto(
            etab,
            d,
            LecteurDossier::Famille(Some(actor)),
            vec!["confirmer".into(), "annoncer_depart".into()],
        )
        .await
    }

    pub async fn annoncer_depart_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &DepartBody,
    ) -> Result<DossierDto, EntDbError> {
        let motif = b.motif.trim();
        if motif.is_empty() || motif.chars().count() > 1000 {
            return Err(invalide(
                "motif du départ obligatoire (1000 caractères au plus)",
            ));
        }
        let d = self.dossier_row(etab, id).await?;
        if d.nature != "reinscription" {
            return Err(introuvable());
        }
        self.exiger_lien_famille(etab, actor, role, d.eleve_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = dossier_tx(&mut tx, etab, id).await?;
        if !matches!(d.statut.as_str(), "brouillon" | "deposee") {
            return Err(conflit("réinscription non modifiable"));
        }
        // Le suivi lisible par les familles ne porte pas le motif : l'autre parent le lirait.
        transitionner_tx(
            &mut tx,
            etab,
            &d,
            "non_reinscription_famille",
            Cause::Etape,
            Some(TEXTE_DEPART_FAMILLE),
            Some(actor),
        )
        .await?;
        let note = format!("Motif du départ indiqué par la famille : {motif}");
        suivi_tx(
            &mut tx,
            etab,
            id,
            "commentaire",
            None,
            Some(&note),
            false,
            Some(actor),
        )
        .await?;
        // La fiche de départ attend la confirmation du secrétariat (EQ029).
        if let Some(e) = d.eleve_id {
            crate::departs::preparer_tx(
                &mut tx,
                etab,
                e,
                "famille",
                b.date_depart,
                Some(motif),
                Some(id),
                actor,
            )
            .await?;
        }
        // Motif hors de l'événement (texte libre, §4.1-3).
        publier(
            &mut tx,
            etab,
            types::SCOLARITE_DEPART_ANNONCE,
            AggregateKind::Eleve,
            d.eleve_id.unwrap_or_default(),
            d.eleve_id,
            json!({ "dossier_id": id, "date_depart": b.date_depart }),
            Some(actor),
        )
        .await?;
        commit(tx).await?;
        let d = self.dossier_row(etab, id).await?;
        if let Some(e) = d.eleve_id {
            self.prevenir_autres_titulaires(
                etab,
                e,
                Some(actor),
                "Un autre responsable a annoncé à l'établissement le départ de votre enfant à la \
rentrée. Si vous n'êtes pas d'accord, contactez le secrétariat.",
            )
            .await?;
        }
        self.dossier_dto(etab, d, LecteurDossier::Famille(Some(actor)), Vec::new())
            .await
    }
}

/// Ligne de suivi d'un départ annoncé, lue par tous les responsables.
pub(crate) const TEXTE_DEPART_FAMILLE: &str = "Départ à la rentrée annoncé par la famille";

/// Une fiche de départ écartée par l'établissement rouvre la réinscription.
pub(crate) async fn rouvrir_apres_depart_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    dossier: Uuid,
    actor: Uuid,
) -> Result<bool, EntDbError> {
    let d = dossier_tx(conn, etab, dossier).await?;
    if d.etat != "non_reinscription_famille" {
        return Ok(false);
    }
    transitionner_tx(
        conn,
        etab,
        &d,
        "a_confirmer",
        Cause::Etape,
        Some("Annonce de départ non retenue par l'établissement"),
        Some(actor),
    )
    .await?;
    Ok(true)
}

impl PgEnt {
    /// La famille revient sur son annonce, avant toute confirmation du secrétariat.
    pub async fn annuler_depart_famille(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let d = self.dossier_row(etab, id).await?;
        if d.nature != "reinscription" {
            return Err(introuvable());
        }
        self.exiger_lien_famille(etab, actor, role, d.eleve_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = dossier_tx(&mut tx, etab, id).await?;
        let en_attente = crate::departs::ecarter_du_dossier_tx(
            &mut tx,
            etab,
            id,
            "La famille est revenue sur son annonce",
            actor,
        )
        .await?;
        if d.etat != "non_reinscription_famille" || !en_attente {
            return Err(conflit(
                "ce départ ne s'annule plus : contactez l'établissement",
            ));
        }
        transitionner_tx(
            &mut tx,
            etab,
            &d,
            "a_confirmer",
            Cause::Etape,
            Some("La famille est revenue sur son annonce de départ"),
            Some(actor),
        )
        .await?;
        commit(tx).await?;
        if let Some(e) = d.eleve_id {
            self.prevenir_autres_titulaires(
                etab,
                e,
                Some(actor),
                "Un autre responsable a annulé l'annonce de départ de votre enfant.",
            )
            .await?;
        }
        Ok(())
    }
}

/// Vrai si le déposant du dossier `d` peut recevoir le nom de l'enfant et ses pièces : enfant pas
/// encore connu (candidature), responsable avec un lien auquel l'établissement peut écrire, ou
/// élève majeur lui-même. Ni interdiction de communication, ni personne sans autorité parentale.
const SQL_DEPOSANT_LIE: &str = "(d.eleve_id IS NULL
    OR EXISTS (SELECT 1 FROM ent_eleve_lien_famille_sollicitable l
                 JOIN ent_personne pe ON pe.id = l.personne_id AND pe.etablissement_id = l.etablissement_id
                 LEFT JOIN ent_user u ON u.id = l.user_id
                WHERE l.etablissement_id = d.etablissement_id AND l.eleve_id = d.eleve_id AND l.autorite_parentale
                  AND lower(d.deposant_email) IN (lower(pe.email), lower(u.email)))
    OR EXISTS (SELECT 1 FROM ent_personne pe
                 JOIN ent_eleve el ON el.id = pe.eleve_id AND el.etablissement_id = pe.etablissement_id
                WHERE pe.etablissement_id = d.etablissement_id AND pe.eleve_id = d.eleve_id
                  AND ent_eleve_est_majeur(el.date_naissance, el.date_naissance_precision, el.date_naissance_statut, ent_aujourdhui_etab(d.etablissement_id))
                  AND lower(pe.email) = lower(d.deposant_email)))";

/// Dossiers d'une relance : ceux dont il manque des pièces obligatoires, pas bloqués, pas
/// relancés depuis [`RELANCE_DELAI_JOURS`] jours, et dont le déposant peut être sollicité.
fn sql_a_relancer() -> String {
    format!("SELECT lower(d.deposant_email) AS email, d.id,
        btrim(d.eleve_prenom || ' ' || d.eleve_nom) AS eleve, p.libelle
   FROM ent_inscription_dossier d
   JOIN ent_inscription_campagne c ON c.id = d.campagne_id AND c.etablissement_id = d.etablissement_id
   JOIN ent_inscription_piece p ON p.dossier_id = d.id AND p.etablissement_id = d.etablissement_id
  WHERE d.etablissement_id = $1 AND c.statut = 'ouverte' AND d.deposant_email IS NOT NULL
    AND d.etat <> 'bloque_desaccord'
    AND d.statut IN ('deposee', 'en_instruction', 'incomplet', 'admis', 'brouillon')
    AND p.applicable AND p.bloquante AND p.statut IN ('attendue', 'refusee')
    AND (d.derniere_relance_le IS NULL OR d.derniere_relance_le < now() - make_interval(days => $2))
    AND NOT EXISTS (SELECT 1 FROM ent_personne_reserve nps
                      JOIN ent_personne pe ON pe.id = nps.personne_id AND pe.etablissement_id = nps.etablissement_id
                     WHERE nps.etablissement_id = d.etablissement_id AND nps.ne_pas_solliciter
                       AND lower(pe.email) = lower(d.deposant_email))
    AND NOT EXISTS (SELECT 1 FROM ent_inscription_responsable r
                     WHERE r.etablissement_id = d.etablissement_id AND r.dossier_id = d.id
                       AND r.ne_pas_solliciter AND lower(r.email) = lower(d.deposant_email))
    AND {SQL_DEPOSANT_LIE}
  ORDER BY 1, 3, d.id, p.code")
}

/// Une famille à relancer : ses dossiers, et les pièces par enfant.
struct Famille {
    email: String,
    dossiers: Vec<Uuid>,
    enfants: Vec<(String, Vec<String>)>,
}

fn grouper(lignes: Vec<(String, Uuid, String, String)>) -> Vec<Famille> {
    let mut familles: Vec<Famille> = Vec::new();
    for (email, dossier, eleve, piece) in lignes {
        if familles.last().is_none_or(|f| f.email != email) {
            familles.push(Famille {
                email,
                dossiers: Vec::new(),
                enfants: Vec::new(),
            });
        }
        let Some(f) = familles.last_mut() else {
            continue;
        };
        if !f.dossiers.contains(&dossier) {
            f.dossiers.push(dossier);
            f.enfants.push((eleve, Vec::new()));
        }
        if let Some(e) = f.enfants.last_mut() {
            e.1.push(piece);
        }
    }
    familles
}

impl PgEnt {
    /// Réinscriptions confirmées, complètes et sans désaccord : rien n'est coché d'avance.
    pub async fn dossiers_prets_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        campagne: Uuid,
    ) -> Result<Vec<DossierPretDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsValider)
            .await?;
        let voit_finances = self
            .a_action_etablissement(etab, actor, role, Action::FacturationLire)
            .await?;
        let mut lignes: Vec<(Uuid, String, Option<String>, bool, Option<Uuid>)> = sqlx::query_as(
            "SELECT d.id, btrim(d.eleve_nom || ' ' || d.eleve_prenom), d.niveau_demande,
                    EXISTS (SELECT 1 FROM ent_fac_facture f JOIN ent_fac_ligne l ON l.facture_id = f.id
                             WHERE f.etablissement_id = d.etablissement_id AND l.eleve_id = d.eleve_id
                               AND f.statut = 'emise' AND f.emise_at < now() - interval '30 days'),
                    d.eleve_id
               FROM ent_inscription_dossier d
              WHERE d.etablissement_id = $1 AND d.campagne_id = $2 AND d.nature = 'reinscription'
                AND d.etat = 'confirmee'
                AND NOT EXISTS (SELECT 1 FROM ent_inscription_piece p
                                 WHERE p.etablissement_id = d.etablissement_id AND p.dossier_id = d.id
                                   AND p.applicable AND p.bloquante AND p.statut NOT IN ('acceptee', 'dispensee'))
              ORDER BY d.niveau_demande NULLS LAST, 2",
        )
        .bind(etab)
        .bind(campagne)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        self.retirer_eleves_caches(etab, actor, role, &mut lignes, |l| l.4.unwrap_or_default())
            .await?;
        Ok(lignes
            .into_iter()
            .map(|(dossier_id, eleve, niveau, impaye, _)| DossierPretDto {
                dossier_id,
                eleve,
                niveau,
                impaye: impaye && voit_finances,
            })
            .collect())
    }

    /// Valide la liste cochée, dossier par dossier, avec les mêmes contrôles qu'à l'unité. Un
    /// refus n'arrête pas les suivants ; il est rendu avec son motif.
    pub async fn valider_lot_dossiers_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        campagne: Uuid,
        b: &LotValidationBody,
    ) -> Result<LotValidationDto, EntDbError> {
        if b.dossiers.len() > 500 {
            return Err(invalide("500 dossiers au plus par validation"));
        }
        let prets: std::collections::HashSet<Uuid> = self
            .dossiers_prets_for_actor(etab, actor, role, campagne)
            .await?
            .into_iter()
            .map(|d| d.dossier_id)
            .collect();
        let mut out = LotValidationDto::default();
        for &id in &b.dossiers {
            if !prets.contains(&id) {
                out.refus.push(RefusLotDto {
                    dossier_id: id,
                    motif: "dossier plus prêt à valider".into(),
                });
                continue;
            }
            match self
                .valider_inscription_for_actor(etab, actor, role, id, &ValidationBody::default())
                .await
            {
                Ok(_) => out.valides += 1,
                Err(e) => out.refus.push(RefusLotDto {
                    dossier_id: id,
                    motif: e.to_string(),
                }),
            }
        }
        Ok(out)
    }

    async fn familles_a_relancer(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<Famille>, EntDbError> {
        let mut lignes: Vec<(String, Uuid, String, String)> = sqlx::query_as(&sql_a_relancer())
            .bind(etab)
            .bind(i32::try_from(RELANCE_DELAI_JOURS).unwrap_or(7))
            .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
            .await
            .map_err(db)?;
        // Les dossiers d'élèves protégés cachés à ce lecteur sortent de la liste et de l'envoi.
        let dossiers: Vec<Uuid> = lignes.iter().map(|l| l.1).collect();
        let eleves: Vec<(Uuid, Uuid)> = sqlx::query_as(
            "SELECT id, eleve_id FROM ent_inscription_dossier
              WHERE etablissement_id = $1 AND id = ANY($2) AND eleve_id IS NOT NULL",
        )
        .bind(etab)
        .bind(&dossiers)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        let ids: Vec<Uuid> = eleves.iter().map(|e| e.1).collect();
        let caches = self.eleves_caches_au_tiers(etab, actor, role, &ids).await?;
        lignes.retain(|l| !eleves.iter().any(|e| e.0 == l.1 && caches.contains(&e.1)));
        Ok(grouper(lignes))
    }

    /// Une relance préparée par famille, tous enfants réunis. Rien ne part sans validation.
    pub async fn relances_familles_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<RelanceFamilleDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        Ok(self
            .familles_a_relancer(etab, actor, role)
            .await?
            .into_iter()
            .map(|f| RelanceFamilleDto {
                pieces: f.enfants.iter().map(|e| e.1.len() as i64).sum(),
                enfants: f.enfants.into_iter().map(|e| e.0).collect(),
                email: f.email,
            })
            .collect())
    }

    /// Envoie un seul message par famille retenue.
    pub async fn relancer_familles_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &RelanceFamillesBody,
    ) -> Result<RelanceFamillesDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        self.exiger_secretariat_ouvert(etab).await?;
        let mut out = RelanceFamillesDto::default();
        for mut f in self.familles_a_relancer(etab, actor, role).await? {
            if !b.emails.iter().any(|e| e.eq_ignore_ascii_case(&f.email)) {
                continue;
            }
            // Un dossier dont la personne est écartée (conflit d'intérêts) ne bloque pas les autres familles.
            let mut suivis = Vec::new();
            for (dossier, enfant) in f.dossiers.into_iter().zip(f.enfants) {
                match self.refuser_si_ecarte(etab, actor, role, dossier).await {
                    Ok(()) => suivis.push((dossier, enfant)),
                    Err(EntDbError::Domain(domain_eleve::DomainError::NotFound)) => {}
                    Err(e) => return Err(e),
                }
            }
            if suivis.is_empty() {
                continue;
            }
            (f.dossiers, f.enfants) = suivis.into_iter().unzip();
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            for (dossier, (_, pieces)) in f.dossiers.iter().zip(&f.enfants) {
                sqlx::query(
                    "UPDATE ent_inscription_dossier SET derniere_relance_le = now(), updated_at = now()
                      WHERE etablissement_id = $1 AND id = $2",
                )
                .bind(etab)
                .bind(dossier)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                suivi_tx(
                    &mut tx,
                    etab,
                    *dossier,
                    "relance",
                    None,
                    Some("Relance groupée des pièces manquantes"),
                    true,
                    Some(actor),
                )
                .await?;
                publier(
                    &mut tx,
                    etab,
                    types::ADMISSION_RELANCE_ENVOYEE,
                    AggregateKind::Admission,
                    *dossier,
                    None,
                    json!({ "dossier_id": dossier, "pieces": pieces.len() }),
                    Some(actor),
                )
                .await?;
            }
            commit(tx).await?;
            out.familles += 1;
            let detail = f
                .enfants
                .iter()
                .map(|(nom, pieces)| {
                    let liste = pieces
                        .iter()
                        .map(|p| format!("- {p}"))
                        .collect::<Vec<_>>()
                        .join("\n");
                    format!("{nom} :\n{liste}")
                })
                .collect::<Vec<_>>()
                .join("\n\n");
            let sujet = "Pièces manquantes de vos dossiers d'inscription";
            let corps_ent = "Des pièces manquent à vos dossiers d'inscription. Ouvrez votre espace de préinscription.";
            if !self
                .courriel_voulu(
                    etab,
                    &f.email,
                    "inscriptions.relance",
                    None,
                    sujet,
                    corps_ent,
                    Uuid::new_v4(),
                )
                .await?
            {
                continue;
            }
            let res = self
                .mailer()
                .send(OutgoingMail {
                    to: f.email.clone(),
                    subject: "Pièces manquantes de vos dossiers d'inscription".into(),
                    body_text: format!(
                        "Bonjour,\n\nIl manque encore les pièces suivantes :\n\n{detail}\n\n\
Vous pouvez les déposer depuis l'espace de préinscription de l'établissement.\n"
                    ),
                    attachments: vec![],
                })
                .await;
            if !matches!(&res, Ok(r) if matches!(r.status, ent_mail::MailSendStatus::Sent | ent_mail::MailSendStatus::DryRun))
            {
                out.echecs.push(f.email);
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests_unitaires {
    use super::*;

    #[test]
    fn une_relance_par_famille() {
        let (a, b, c) = (Uuid::from_u128(1), Uuid::from_u128(2), Uuid::from_u128(3));
        let ligne = |e: &str, d, n: &str, p: &str| (e.to_string(), d, n.to_string(), p.to_string());
        let f = grouper(vec![
            ligne("a@x.fr", a, "Ada", "Photo"),
            ligne("a@x.fr", a, "Ada", "Assurance"),
            ligne("a@x.fr", b, "Bob", "Photo"),
            ligne("b@x.fr", c, "Cléo", "Photo"),
        ]);
        assert_eq!(f.len(), 2);
        assert_eq!(f[0].dossiers, vec![a, b]);
        assert_eq!(f[0].enfants[0].1.len(), 2);
    }

    #[test]
    fn masque_iban() {
        assert_eq!(
            masquer_iban("FR7630006000011234567890189"),
            "FR76 •••• 0189"
        );
        assert_eq!(
            masquer_iban("FR76 3000 6000 0112 3456 7890 189"),
            "FR76 •••• 0189"
        );
        assert_eq!(masquer_iban("court"), "••••");
    }

    #[test]
    fn annee_cible() {
        assert!(annee_cible_valide("2027-2028"));
        assert!(!annee_cible_valide("2027-2029"));
        assert!(!annee_cible_valide("27-28"));
        assert!(!annee_cible_valide("2027"));
    }

    #[test]
    fn transitions_et_actions() {
        assert!(transition_instruction_admise("deposee", "en_instruction"));
        assert!(!transition_instruction_admise("validee", "en_instruction"));
        assert!(!transition_instruction_admise("deposee", "validee"));
        let a = actions_personnel("admission", "admis", true, false, false);
        assert!(
            !a.contains(&"valider".to_string()),
            "valider exige inscriptions.valider"
        );
        let a = actions_personnel("admission", "admis", false, false, true);
        assert!(a.contains(&"valider".to_string()));
        let a = actions_personnel("reinscription", "deposee", true, true, true);
        assert!(a.contains(&"valider".to_string()) && !a.contains(&"decider".to_string()));
    }

    #[test]
    fn actions_de_blocage() {
        assert_eq!(
            actions_blocage("deposee", "deposee", true, false),
            ["bloquer"]
        );
        assert!(actions_blocage("bloque_desaccord", "en_instruction", true, false).is_empty());
        assert_eq!(
            actions_blocage("bloque_desaccord", "en_instruction", false, true),
            ["debloquer"]
        );
        assert_eq!(
            actions_blocage("validee", "validee", true, true),
            ["annuler_validation"]
        );
    }

    #[test]
    fn parents_separes_email_obligatoire() {
        let r = ResponsableFormulaireDto {
            nom: "Durand".into(),
            meme_foyer: false,
            autorite_parentale: true,
            ..Default::default()
        };
        assert!(normaliser_responsable(&r).is_err());
        let r = ResponsableFormulaireDto {
            email: Some("Autre@Exemple.fr".into()),
            ..r
        };
        let n = normaliser_responsable(&r).unwrap();
        assert_eq!(n.email.as_deref(), Some("autre@exemple.fr"));
        assert_eq!(n.lien.as_deref(), Some("autre"));
    }

    #[test]
    fn code_six_chiffres_format() {
        for _ in 0..50 {
            let c = code_six_chiffres();
            assert_eq!(c.len(), 6);
            assert!(c.chars().all(|c| c.is_ascii_digit()));
        }
        let id = Uuid::new_v4();
        let sb = ent_auth::SecretBox::dev();
        let e = |i, c| empreinte_code_avec(&sb, i, c).unwrap();
        assert_eq!(e(id, "123456"), e(id, " 123456 "));
        assert_ne!(e(id, "123456"), e(Uuid::new_v4(), "123456"));
        // L'empreinte n'est plus un simple SHA-256 rejouable sans secret.
        assert_ne!(
            e(id, "123456"),
            hash_token(&format!("preinscription:{id}:123456"))
        );
    }

    #[test]
    fn initiales_titulaire() {
        assert_eq!(initiales("jean dupont"), "J. D.");
    }
}
