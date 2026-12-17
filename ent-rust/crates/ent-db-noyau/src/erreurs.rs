//! Erreurs de la couche base (déplacées de `service.rs`, réexportées à l'identique par `ent-db`).
use chrono::{DateTime, Utc};
use domain_eleve::{DomainError, EdtImportParseError};
use ent_auth::{AuthError, PasskeyError, SecretBoxError};
use ent_bank::BankParseError;
use ent_events::EventBusError;
use ent_object::upload::ErreurFichier;
use ent_object::ObjectStoreError;
use ent_oidc::OidcError;
use thiserror::Error;

use crate::url_guard::UrlGuardError;

/// Nature d'un refus métier explicite (voir [`EntDbError::Refus`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefusMetier {
    /// Donnée invalide (HTTP 422).
    Invalide,
    /// État incompatible avec l'action (HTTP 409).
    Conflit,
    /// Action refusée par une règle métier (HTTP 403).
    Interdit,
}

/// Cause d'un refus de DROIT à l'écriture d'un résultat d'évaluation (socle 21). Une cause par règle : un refus de
/// portée ne se présente jamais comme une période arrêtée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CauseRefusEcriture {
    /// L'acteur n'est ni titulaire, ni co-enseignant, ni suppléant en saisie du cours et ne porte pas `notes.corriger`.
    HorsDeVosCours,
    /// La période de la classe de l'élève est arrêtée (ou fermée) : seule la direction corrige, avec un motif.
    PeriodeArretee,
    /// L'élève n'a ni classe ni période à la date de l'évaluation (verrouillé comme un élève arrêté, M8).
    EleveSansPeriode,
    /// Période OUVERTE : la saisie revient au professeur du cours ; un porteur de `notes.corriger` hors du cours ne
    /// saisit pas à sa place (il corrige après l'arrêt, avec un motif).
    SaisieReserveeAuProfesseur,
}

impl CauseRefusEcriture {
    /// Message destiné à l'utilisateur (aucune donnée personnelle).
    pub fn message(self) -> &'static str {
        match self {
            Self::HorsDeVosCours => "ce cours n'est pas l'un de vos cours : vous ne pouvez pas y saisir de résultat",
            Self::PeriodeArretee => "période arrêtée : seule la direction corrige, avec un motif écrit",
            Self::EleveSansPeriode => {
                "cet élève n'a ni classe ni période à la date de l'évaluation : saisie impossible (vérifiez son affectation à la classe à cette date)"
            }
            Self::SaisieReserveeAuProfesseur => {
                "période ouverte : la saisie revient au professeur du cours ; la direction corrige après l'arrêt de la période, avec un motif écrit"
            }
        }
    }
}

#[derive(Debug, Error)]
pub enum EntDbError {
    #[error(transparent)]
    Url(#[from] UrlGuardError),
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
    #[error(transparent)]
    Domain(#[from] DomainError),
    #[error(transparent)]
    Event(#[from] EventBusError),
    #[error(transparent)]
    Migrate(#[from] crate::migrate::MigrateError),
    #[error(transparent)]
    Auth(#[from] AuthError),
    #[error(transparent)]
    Passkey(#[from] PasskeyError),
    #[error(transparent)]
    Oidc(#[from] OidcError),
    #[error(transparent)]
    Secrets(#[from] SecretBoxError),
    #[error("parcours SSO inconnu, expiré ou déjà utilisé")]
    OidcStateInvalide,
    #[error(
        "aucun compte local rattaché à cette identité SSO (création par un administrateur requise)"
    )]
    OidcCompteInconnu,
    #[error("fournisseur SSO introuvable ou désactivé")]
    OidcProviderInconnu,
    /// 2ᵉ facteur (passkey) requis pour ce compte
    #[error("2ᵉ facteur (passkey) requis pour ce compte")]
    PasskeyRequis,
    /// Configuration de démarrage invalide (variable d'environnement) : refus de démarrer.
    #[error("configuration invalide : {0}")]
    Configuration(String),
    #[error("accès refusé pour ce rôle")]
    Forbidden,
    /// Refus de droit à l'écriture d'un résultat, avec sa cause (socle 21). Interne à `ent-db` : l'écriture simple et les
    /// lots V4 la rendent en `Forbidden` ; seule la saisie en lot (V3) la présente case par case.
    #[error("{}", .0.message())]
    RefusDroitEcriture(CauseRefusEcriture),
    /// Saisie refusée par une règle du dossier élève (message sans donnée personnelle).
    #[error("valeur invalide : {0}")]
    SaisieInvalide(&'static str),
    /// Opération du dossier élève incompatible avec l'état actuel.
    #[error("opération en conflit : {0}")]
    ConflitDossier(&'static str),
    /// Même conflit, avec un détail construit (liste de domaines, de types d'événements) : le
    /// message est destiné à l'utilisateur et ne contient aucune donnée personnelle.
    #[error("opération en conflit : {0}")]
    ConflitDossierDetail(String),
    /// Refus métier explicite (S2-6) : le message est destiné à l'utilisateur.
    #[error("{1}")]
    Refus(RefusMetier, &'static str),
    /// Mot de passe actuel absent ou incorrect (re-vérification d'une action sensible).
    #[error("mot de passe actuel requis ou incorrect")]
    MotDePasseActuelInvalide,
    /// Envoi d'un lien impossible : la messagerie n'est pas prête (aucun secret n'est produit).
    #[error("envoi impossible : la messagerie n'est pas configurée")]
    EnvoiImpossible,
    /// Lien de récupération de passkey inconnu, déjà utilisé, annulé ou expiré.
    #[error("lien de récupération invalide ou expiré")]
    RecuperationLienInvalide,
    /// Finalisation demandée avant la fin du délai de sécurité (D-018).
    #[error("délai de sécurité en cours")]
    RecuperationDelaiEnCours(DateTime<Utc>),
    /// Lien de changement d'e-mail inconnu, déjà utilisé, annulé ou expiré (RF-01).
    #[error("lien de changement d'adresse invalide ou expiré")]
    EmailLienInvalide,
    /// Plafond de passkeys atteint pour ce compte.
    #[error("limite de passkeys atteinte ({0} maximum)")]
    PasskeyPlafond(i64),
    /// Nom de passkey invalide (trop long ou caractères de contrôle).
    #[error("nom de passkey invalide")]
    PasskeyNomInvalide,
    #[error("inventaire de sauvegarde d'un autre établissement refusé")]
    InventairePorteeEtrangere,
    #[error("code ou libellé matière vide")]
    MatiereInvalide,
    #[error("note hors barème")]
    NoteInvalide,
    #[error("appel déjà clos ou introuvable")]
    AppelInvalide,
    #[error("motif d'absence inconnu pour cet établissement")]
    MotifInconnu,
    #[error("code motif invalide")]
    MotifInvalide,
    #[error(transparent)]
    Bank(#[from] BankParseError),
    #[error(transparent)]
    Object(#[from] ObjectStoreError),
    #[error(transparent)]
    EdtImport(#[from] EdtImportParseError),
    #[error("fichier absent pour ce document")]
    FichierAbsent,
    /// Liens courts de fichiers non émissibles (secret de signature absent ou invalide : fail-closed).
    #[error("liens de fichiers indisponibles")]
    LiensIndisponibles,
    /// D2 : fichier déposé refusé (type réel, taille, nom, fichier actif, antivirus).
    #[error("{0}")]
    Fichier(ErreurFichier),
    #[error("import EDT refusé : conflits détectés")]
    EdtImportConflicts,
}
