//! Socle 28, lot MS1a : **création d'un établissement par la plateforme** (MSE-100 à MSE-105, §6.1 de
//! `docs/socles/28_MISE_EN_SERVICE.md`).
//!
//! Deux étapes, chacune sans effet de bord sur les données d'un autre établissement :
//!
//! 1. **préparer** ([`PgEnt::preparer_creation_etablissement`]) : toutes les vérifications (sous-domaine, UAI, profil,
//!    fuseau, contrat, sous-traitance) et la liste **complète** des problèmes, sans rien écrire ;
//! 2. **créer** ([`PgEnt::creer_etablissement_complet`]) : en **une transaction**, l'établissement, son domaine, son profil
//!    (UAI, secteur, degrés), son fuseau, son contrat et la fermeture explicite du module santé (A7). Tout ou rien.
//!
//! L'opérateur ne reçoit **aucun rôle** dans l'établissement créé (D-013). Lot MS1b : le **premier administrateur** est
//! invité par un lien à usage unique (MSE-104), renvoyé ou remplacé sans jamais laisser deux liens valables (MSE-105) ;
//! à l'acceptation, la politique du socle 1 s'applique (passkey obligatoire). La création elle-même (MS1a) n'écrit aucune
//! donnée personnelle.

use chrono::NaiveDate;
use uuid::Uuid;

use crate::etablissement_repo::{
    hote_reserve_plateforme, normaliser_domaine, rp_id_env, slug_valide, EtablissementInfo,
    LIBELLES_RESERVES,
};
use crate::pg_err::map_sqlx;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use domain_eleve::DomainError;

use crate::dossier_personnes::{creer_personne_tx, PersonneSaisie, SourceLien};
use crate::personnels_acces::InvitationEmise;
use ent_auth::{normalize_email, Role};

fn db(err: sqlx::Error) -> EntDbError {
    EntDbError::Domain(map_sqlx("mise_en_service", err))
}

/// Sous-domaines qu'aucun établissement ne peut prendre (en plus de [`LIBELLES_RESERVES`]) : noms techniques, de
/// marque ou qui prêteraient à confusion (hameçonnage).
pub const SOUS_DOMAINES_INTERDITS: &[&str] = &[
    "scolia",
    "ent",
    "plateforme",
    "operateur",
    "labo",
    "lab",
    "test",
    "dev",
    "preprod",
    "staging",
    "prod",
    "cdn",
    "sso",
    "login",
    "connexion",
    "health",
    "metrics",
    "docs",
    "blog",
    "ftp",
    "smtp",
    "imap",
    "pop",
    "ns1",
    "ns2",
    "root",
    "administrateur",
    "direction",
    "famille",
    "parents",
    "eleves",
    "securite",
    "paiement",
    "banque",
];

/// Longueur minimale d'un identifiant d'établissement (un identifiant trop court se confond avec un mot réservé).
pub const SLUG_LONGUEUR_MIN: usize = 3;

/// Secteur de l'établissement (profil du socle 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Secteur {
    Public,
    PriveSousContrat,
    PriveHorsContrat,
}

impl Secteur {
    pub fn code(self) -> &'static str {
        match self {
            Secteur::Public => "public",
            Secteur::PriveSousContrat => "prive_sous_contrat",
            Secteur::PriveHorsContrat => "prive_hors_contrat",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "public" => Some(Secteur::Public),
            "prive_sous_contrat" => Some(Secteur::PriveSousContrat),
            "prive_hors_contrat" => Some(Secteur::PriveHorsContrat),
            _ => None,
        }
    }
}

/// État du contrat à la création : un établissement **pilote** (année de transition, sans contrat commercial) ou un
/// contrat commercial (essai ou actif).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EtatContrat {
    Pilote,
    Essai,
    Actif,
}

impl EtatContrat {
    pub fn code(self) -> &'static str {
        match self {
            EtatContrat::Pilote => "pilote",
            EtatContrat::Essai => "essai",
            EtatContrat::Actif => "actif",
        }
    }
}

/// État du contrat de sous-traitance (RGPD art. 28).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SousTraitance {
    Absent,
    EnCours,
    Signe,
}

impl SousTraitance {
    pub fn code(self) -> &'static str {
        match self {
            SousTraitance::Absent => "absent",
            SousTraitance::EnCours => "en_cours",
            SousTraitance::Signe => "signe",
        }
    }
}

/// Demande de création d'un établissement (saisie de l'opérateur, §6.1 point 3).
#[derive(Debug, Clone)]
pub struct DemandeCreation {
    /// Identifiant court = sous-domaine (`lpnb` → `lpnb.<domaine de base>`), immuable ensuite.
    pub slug: String,
    pub nom: String,
    /// UAI (7 chiffres et une lettre), facultatif à la création (l'annuaire public viendra avec le socle 9).
    pub uai: Option<String>,
    pub secteur: Secteur,
    /// `premier`, `second`, `post_bac`.
    pub degres: Vec<String>,
    /// Nom IANA ; défaut `Europe/Paris`.
    pub fuseau: Option<String>,
    pub contrat: EtatContrat,
    /// Code d'offre (obligatoire hors pilote).
    pub offre_code: Option<String>,
    pub debut_le: Option<NaiveDate>,
    pub sous_traitance: SousTraitance,
}

/// Un problème bloquant la création : code stable et message pour l'opérateur (jamais de donnée personnelle).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Probleme {
    pub code: &'static str,
    pub message: String,
}

fn p(code: &'static str, message: impl Into<String>) -> Probleme {
    Probleme {
        code,
        message: message.into(),
    }
}

/// UAI : 7 chiffres et une lettre majuscule (format seulement : l'existence n'est pas vérifiée ici).
pub fn uai_valide(uai: &str) -> bool {
    let b = uai.as_bytes();
    b.len() == 8 && b[..7].iter().all(u8::is_ascii_digit) && b[7].is_ascii_uppercase()
}

/// Vérifications **sans base** de la demande (pures, testées seules). Renvoie tous les problèmes, pas seulement le premier.
pub fn verifier_demande(d: &DemandeCreation, domaine_base: &str) -> Vec<Probleme> {
    let mut pb = Vec::new();
    let slug = d.slug.trim().to_ascii_lowercase();
    if !slug_valide(&slug) {
        pb.push(p("slug_invalide", "L'identifiant (sous-domaine) ne peut contenir que des lettres minuscules, des chiffres et des tirets, sans tiret aux extrémités."));
    } else if slug.len() < SLUG_LONGUEUR_MIN {
        pb.push(p(
            "slug_trop_court",
            format!("L'identifiant doit compter au moins {SLUG_LONGUEUR_MIN} caractères."),
        ));
    }
    if LIBELLES_RESERVES.contains(&slug.as_str())
        || SOUS_DOMAINES_INTERDITS.contains(&slug.as_str())
    {
        pb.push(p(
            "slug_reserve",
            "Cet identifiant est réservé à la plateforme.",
        ));
    }
    if slug.starts_with("xn--") {
        pb.push(p(
            "slug_punycode",
            "Les identifiants en punycode sont refusés (risque de confusion visuelle).",
        ));
    }
    let nom = d.nom.trim();
    if nom.is_empty() || nom.chars().count() > 200 {
        pb.push(p(
            "nom_invalide",
            "Le nom doit compter de 1 à 200 caractères.",
        ));
    }
    if let Some(uai) = &d.uai {
        if !uai_valide(uai) {
            pb.push(p(
                "uai_invalide",
                "L'UAI compte 7 chiffres suivis d'une lettre majuscule.",
            ));
        }
    }
    for g in &d.degres {
        if !["premier", "second", "post_bac"].contains(&g.as_str()) {
            pb.push(p("degre_inconnu", format!("Degré inconnu : « {g} ».")));
        }
    }
    if d.degres.is_empty() {
        pb.push(p(
            "degre_manquant",
            "Au moins un degré (premier, second, post_bac) doit être indiqué.",
        ));
    }
    if let Some(f) = &d.fuseau {
        // Format seulement : la base valide le nom IANA (contrainte de `ent_etablissement_parametre`).
        if f.trim().is_empty()
            || f.len() > 64
            || !f
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || "/_+-".contains(c))
        {
            pb.push(p(
                "fuseau_invalide",
                "Fuseau horaire invalide (nom IANA attendu, par exemple Europe/Paris).",
            ));
        }
    }
    match d.contrat {
        EtatContrat::Pilote => {}
        EtatContrat::Essai | EtatContrat::Actif => match d.offre_code.as_deref() {
            None => pb.push(p(
                "offre_manquante",
                "Un contrat commercial porte un code d'offre.",
            )),
            Some(o)
                if o.is_empty()
                    || o.len() > 40
                    || !o
                        .chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') =>
            {
                pb.push(p(
                    "offre_invalide",
                    "Code d'offre invalide (minuscules, chiffres, tiret bas).",
                ));
            }
            Some(_) => {}
        },
    }
    // §6.1 point 2 : sans contrat de sous-traitance signé ou en cours, la création reste possible (données fictives
    // seulement), mais l'opérateur doit le savoir : ce n'est pas un blocage ici, c'est la porte « données réelles » qui le
    // refusera. En revanche un contrat commercial sans aucune sous-traitance engagée est signalé comme bloquant.
    if d.contrat != EtatContrat::Pilote && d.sous_traitance == SousTraitance::Absent {
        pb.push(p(
            "sous_traitance_absente",
            "Un contrat commercial exige un contrat de sous-traitance (art. 28) signé ou en cours.",
        ));
    }
    // Le contrat « signé » exige un document de sous-traitance joint (contrainte `plt_contrat_signe_chk`) : la demande
    // n'en porte pas encore, donc hors pilote seul « en cours » est accepté ; on le dit avant que la base ne refuse.
    if d.contrat != EtatContrat::Pilote && d.sous_traitance == SousTraitance::Signe {
        pb.push(p(
            "sous_traitance_signe_sans_document",
            "Un contrat de sous-traitance « signé » exige le document joint, qui n'est pas encore rattaché à la demande : déclarer « en cours ».",
        ));
    }
    match normaliser_domaine(domaine_base) {
        None => pb.push(p("domaine_base_invalide", "Domaine de base invalide.")),
        Some(b) => {
            let hote = format!("{slug}.{b}");
            if normaliser_domaine(&hote).is_none() {
                pb.push(p(
                    "domaine_invalide",
                    "Le domaine obtenu n'est pas un nom d'hôte valide.",
                ));
            } else if hote_reserve_plateforme(&hote, rp_id_env().as_deref()) {
                pb.push(p(
                    "domaine_reserve",
                    "Ce domaine est réservé à la plateforme.",
                ));
            }
        }
    }
    pb
}

/// Résultat de la préparation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Preparation {
    /// Domaine qui sera servi (`<slug>.<base>`), si la demande est valable.
    pub domaine: Option<String>,
    pub problemes: Vec<Probleme>,
}

impl Preparation {
    pub fn prete(&self) -> bool {
        self.problemes.is_empty() && self.domaine.is_some()
    }
}

impl PgEnt {
    /// MSE-100 à MSE-102 : prépare la création. **N'écrit rien.** Vérifie la demande puis l'unicité du slug, du domaine et de
    /// l'UAI. Les problèmes sont tous listés.
    pub async fn preparer_creation_etablissement(
        &self,
        demande: &DemandeCreation,
        domaine_base: &str,
    ) -> Result<Preparation, EntDbError> {
        let mut problemes = verifier_demande(demande, domaine_base);
        let slug = demande.slug.trim().to_ascii_lowercase();
        let domaine = normaliser_domaine(domaine_base).map(|b| format!("{slug}.{b}"));
        if slug_valide(&slug) {
            let pris: Option<(Uuid,)> =
                sqlx::query_as("SELECT id FROM ent_etablissement WHERE slug = $1")
                    .bind(&slug)
                    .fetch_optional(self.pool())
                    .await
                    .map_err(db)?;
            if pris.is_some() {
                problemes.push(p("slug_pris", "Cet identifiant est déjà utilisé."));
            }
        }
        if let Some(d) = &domaine {
            let pris: Option<(Uuid,)> = sqlx::query_as(
                "SELECT etablissement_id FROM ent_etablissement_domaine WHERE domaine = $1",
            )
            .bind(d)
            .fetch_optional(self.pool())
            .await
            .map_err(db)?;
            if pris.is_some() {
                problemes.push(p(
                    "domaine_pris",
                    "Ce domaine est déjà servi par un établissement.",
                ));
            }
        }
        if let Some(uai) = demande.uai.as_deref().filter(|u| uai_valide(u)) {
            // `ent_etablissement_profil` est sous RLS : sans établissement posé, la lecture ne voit rien en mode strict ;
            // l'index unique de la migration 2561 reste la garantie, ceci n'est que le message anticipé.
            let pris: Option<(Uuid,)> = sqlx::query_as(
                "SELECT etablissement_id FROM ent_etablissement_profil WHERE uai = $1",
            )
            .bind(uai)
            .fetch_optional(self.pool())
            .await
            .map_err(db)?;
            if pris.is_some() {
                problemes.push(p("uai_pris", "Cet UAI désigne déjà un établissement."));
            }
        }
        Ok(Preparation {
            domaine: if problemes.is_empty() { domaine } else { None },
            problemes,
        })
    }

    /// MSE-103 : crée l'établissement **en une transaction** (tout ou rien). Refuse si la préparation a des problèmes.
    /// Écrit : `ent_etablissement`, `ent_etablissement_domaine`, `ent_etablissement_parametre` (fuseau),
    /// `ent_etablissement_profil` (UAI, secteur, degrés), `plt_etablissement_contrat`, et `ent_module_etablissement`
    /// (santé **fermée**, A7). Aucun compte, aucune donnée de la vie scolaire.
    pub async fn creer_etablissement_complet(
        &self,
        demande: &DemandeCreation,
        domaine_base: &str,
    ) -> Result<EtablissementInfo, EntDbError> {
        let prep = self
            .preparer_creation_etablissement(demande, domaine_base)
            .await?;
        let Some(domaine) = prep.domaine.clone().filter(|_| prep.prete()) else {
            // Un slug ou un domaine déjà pris est un conflit ; le reste une valeur invalide.
            let conflit = prep
                .problemes
                .iter()
                .any(|x| ["slug_pris", "domaine_pris", "uai_pris"].contains(&x.code));
            return Err(EntDbError::Domain(if conflit {
                DomainError::Conflit
            } else {
                DomainError::ValeurInvalide
            }));
        };
        let slug = demande.slug.trim().to_ascii_lowercase();
        let nom = demande.nom.trim().to_string();
        let id = Uuid::new_v4();
        let fuseau = demande
            .fuseau
            .clone()
            .unwrap_or_else(|| "Europe/Paris".to_string());
        let degres: Vec<String> = {
            let mut v = demande.degres.clone();
            v.sort();
            v.dedup();
            v
        };
        let mut tx = TenantTx::begin(self.pool(), id).await.map_err(db)?;
        sqlx::query("INSERT INTO ent_etablissement (id, slug, nom) VALUES ($1, $2, $3)")
            .bind(id)
            .bind(&slug)
            .bind(&nom)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_etablissement_domaine (domaine, etablissement_id) VALUES ($1, $2)",
        )
        .bind(&domaine)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_etablissement_parametre (etablissement_id, fuseau) VALUES ($1, $2)",
        )
        .bind(id)
        .bind(&fuseau)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_etablissement_profil (etablissement_id, nom_officiel, uai, secteur, degres)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(&nom)
        .bind(demande.uai.as_deref())
        .bind(demande.secteur.code())
        .bind(&degres)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO plt_etablissement_contrat (etablissement_id, etat, offre_code, debut_le, sous_traitance_etat)
             VALUES ($1, $2, $3, $4, $5)",
        )
        .bind(id)
        .bind(demande.contrat.code())
        .bind(demande.offre_code.as_deref())
        .bind(demande.debut_le)
        .bind(demande.sous_traitance.code())
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // A7 : pas de donnée de santé sans hébergement HDS. Fermé explicitement (l'absence de ligne vaudrait déjà fermé).
        sqlx::query("INSERT INTO ent_module_etablissement (etablissement_id, module, actif) VALUES ($1, 'sante', false)")
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.audit_plateforme(
            id,
            "etablissement_cree_complet",
            "Établissement créé par la plateforme (préparation puis création)",
            serde_json::json!({ "acteur": "plateforme", "slug": slug, "contrat": demande.contrat.code(), "secteur": demande.secteur.code() }),
        )
        .await;
        Ok(EtablissementInfo {
            id,
            slug,
            nom,
            actif: true,
        })
    }
}

/// Premier administrateur d'un établissement (saisie de l'opérateur, MSE-104).
#[derive(Debug, Clone)]
pub struct PremierAdministrateur {
    pub nom: String,
    pub prenom: Option<String>,
    /// Adresse professionnelle : l'invitation lui est envoyée.
    pub email: String,
}

impl PgEnt {
    /// MSE-104 et MSE-105 : invite (ou ré-invite) le **premier administrateur** d'un établissement créé par la plateforme.
    ///
    /// * réservé à un compte **opérateur actif** de la plateforme (`plt_operateur`, rôle `operateur`) ; l'opérateur n'obtient
    ///   aucun rôle dans l'établissement ;
    /// * refusé (`Conflit`) si l'établissement a déjà un administrateur : ce n'est plus une mise en service ;
    /// * la première fois : la personne et l'agent sont créés puis l'invitation émise, **en une transaction** ; ensuite : la
    ///   même fiche est réutilisée et l'ancien lien est annulé avant l'émission (jamais deux liens valables), avec une
    ///   adresse éventuellement **remplacée** ;
    /// * l'envoi suit la validation ; un envoi qui échoue annule l'invitation (le jeton n'a jamais quitté le serveur).
    pub async fn inviter_premier_administrateur(
        &self,
        etablissement_id: Uuid,
        operateur: Uuid,
        admin: &PremierAdministrateur,
        public_base_url: &str,
    ) -> Result<InvitationEmise, EntDbError> {
        let actif: Option<(Uuid,)> = sqlx::query_as(
            "SELECT user_id FROM plt_operateur WHERE user_id = $1 AND actif AND role = 'operateur'",
        )
        .bind(operateur)
        .fetch_optional(self.pool())
        .await
        .map_err(db)?;
        if actif.is_none() {
            return Err(EntDbError::Forbidden);
        }
        let email = normalize_email(&admin.email)
            .map_err(|_| EntDbError::Domain(DomainError::ValeurInvalide))?;
        let nom = admin.nom.trim();
        if nom.is_empty() || nom.chars().count() > 120 {
            return Err(EntDbError::Domain(DomainError::ValeurInvalide));
        }
        if self.etablissement_info(etablissement_id).await?.is_none() {
            return Err(EntDbError::Forbidden);
        }
        // Avant toute écriture : sans URL publique ou sans messagerie, le lien serait inutilisable.
        if public_base_url.trim().is_empty() || !self.mailer().is_ready() {
            return Err(EntDbError::EnvoiImpossible);
        }
        let mut tx = TenantTx::begin(self.pool(), etablissement_id)
            .await
            .map_err(db)?;
        let (admins,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_membership WHERE etablissement_id = $1 AND role = 'admin'",
        )
        .bind(etablissement_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if admins > 0 {
            return Err(EntDbError::Domain(DomainError::Conflit));
        }
        // Une compte qui porte déjà cette adresse dans un autre établissement n'est pas un obstacle (identité partagée,
        // D-013) : l'acceptation demandera la confirmation explicite prévue par le socle 6.
        let precedent: Option<(Uuid,)> = sqlx::query_as(
            "SELECT agent_id FROM ent_agent_invitation
              WHERE etablissement_id = $1 AND profil_base = 'admin' ORDER BY cree_le LIMIT 1",
        )
        .bind(etablissement_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let agent_id = match precedent {
            Some((agent,)) => agent,
            None => {
                let saisie = PersonneSaisie {
                    nom: nom.to_string(),
                    prenom: admin.prenom.clone(),
                    email: Some(email.clone()),
                    ..Default::default()
                }
                .normaliser()?;
                let personne_id = creer_personne_tx(
                    &mut tx,
                    etablissement_id,
                    &saisie,
                    SourceLien::Saisie,
                    operateur,
                )
                .await?;
                let agent = Uuid::new_v4();
                sqlx::query(
                    "INSERT INTO ent_agent (id, etablissement_id, personne_id, source, cree_par_user_id)
                     VALUES ($1, $2, $3, 'saisie', $4)",
                )
                .bind(agent)
                .bind(etablissement_id)
                .bind(personne_id)
                .bind(operateur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
                agent
            }
        };
        let (brut, ligne) = self
            .emettre_invitation_tx(
                &mut tx,
                etablissement_id,
                operateur,
                agent_id,
                "email",
                Role::Admin,
                Some(&email),
                None,
            )
            .await?;
        tx.commit().await.map_err(db)?;
        self.audit_plateforme(
            etablissement_id,
            "premier_admin_invite",
            "Premier administrateur invité par la plateforme",
            serde_json::json!({ "acteur": "plateforme", "renvoi": precedent.is_some() }),
        )
        .await;
        self.livrer_invitation(
            etablissement_id,
            operateur,
            "email",
            ligne,
            brut,
            public_base_url,
        )
        .await
    }
}
