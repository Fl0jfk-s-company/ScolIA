//! État partagé d'`ent-db` : dépôts, services externes, pool. `ent-db::PgEnt` l'enveloppe et le
//! prolonge de ses méthodes métier.
use std::sync::{Arc, RwLock};
use std::time::Duration;

use ent_auth::{PasskeyEngine, SecretBox};
use ent_bank::BankConnector;
use ent_mail::MailService;
use ent_object::presign::Presigner;
use ent_object::upload::PolitiqueFichiers;
use ent_object::ObjectStore;
use ent_oidc::{HttpOidcTransport, OidcTransport};
use ent_push::PushService;
use ent_sms::SmsService;
use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;

use crate::absence_repo::PgAbsenceRepo;
use crate::absence_rh_repo::PgAbsenceRhRepo;
use crate::annonce_repo::PgAnnonceRepo;
use crate::appel_repo::PgAppelRepo;
use crate::auth_repo::PgAuthRepo;
use crate::bank_repo::BankRepo;
use crate::cahier_texte_repo::PgCahierTexteRepo;
use crate::carnet_repo::PgCarnetRepo;
use crate::competence_repo::PgCompetenceRepo;
use crate::conseil_classe_repo::PgConseilClasseRepo;
use crate::continuum_repo::PgContinuumRepo;
use crate::dispense_vs_repo::PgDispenseVsRepo;
use crate::doc_signer_repo::PgDocSignerRepo;
use crate::document_repo::PgDocumentRepo;
use crate::edt_contrainte_repo::PgEdtContrainteRepo;
use crate::edt_repo::PgEdtRepo;
use crate::eleve_compte_repo::PgEleveCompteRepo;
use crate::eleve_repo::PgEleveRepo;
use crate::erreurs::EntDbError;
use crate::event_store::PgEventStore;
use crate::filiere_repo::PgFiliereRepo;
use crate::foyer_repo::PgFoyerRepo;
use crate::iban_histo_repo::PgIbanHistoRepo;
use crate::info_comp_repo::PgInfoCompRepo;
use crate::inscription_repo::PgInscriptionRepo;
use crate::internat_repo::PgInternatRepo;
use crate::journal_repo::PgJournalRepo;
use crate::mail_repo::PgMailRepo;
use crate::matiere_repo::PgMatiereRepo;
use crate::menu_cantine_repo::PgMenuCantineRepo;
use crate::motif_repo::PgMotifRepo;
use crate::msg_repo::PgMsgRepo;
use crate::note_repo::PgNoteRepo;
use crate::oidc_repo::PgOidcRepo;
use crate::option_repo::PgOptionRepo;
use crate::param_etab_repo::PgParamEtabRepo;
use crate::passkey_repo::PgPasskeyRepo;
use crate::periode_repo::PgPeriodeRepo;
use crate::psy_repo::PgPsyRepo;
use crate::push_repo::PgPushRepo;
use crate::quotient_repo::PgQuotientRepo;
use crate::repas_repo::PgRepasRepo;
use crate::retard_repo::PgRetardRepo;
use crate::salle_repo::PgSalleRepo;
use crate::signal_repo::PgSignalRepo;
use crate::sms_repo::PgSmsRepo;
use crate::sortie_repo::PgSortieRepo;
use crate::stage_repo::PgStageRepo;
use crate::tarif_conso_repo::PgTarifConsoRepo;
use crate::tenant_tx::RlsMode;
use crate::tva_repo::PgTvaRepo;
use crate::url_guard::assert_local_postgres_url;
use crate::vacances_repo::PgVacancesRepo;
use crate::migrate::apply_socle_migrations;

/// Contrôles de démarrage fail-closed (hors labo/test).
struct RpConfigCheck;

impl RpConfigCheck {
    fn verifier() -> Result<(), EntDbError> {
        PasskeyEngine::from_env()?;
        SecretBox::from_env()?;
        Ok(())
    }
}

pub struct PgEntCore {
    pub pool: PgPool,
    /// Tests en mode strict (`ENT_RLS_MODE=strict`) : pool du rôle propriétaire, réservé aux
    /// vérifications et à la préparation des données ; le code testé passe par `pool` (rôle
    /// applicatif sans BYPASSRLS, strict). Voir `tests_rls_stricte.rs`.
    pub pool_verif: Option<PgPool>,
    pub eleves: PgEleveRepo,
    pub absences: PgAbsenceRepo,
    pub periodes: PgPeriodeRepo,
    pub foyers: PgFoyerRepo,
    pub matieres: PgMatiereRepo,
    pub notes: PgNoteRepo,
    pub appels: PgAppelRepo,
    pub motifs: PgMotifRepo,
    pub signaux: PgSignalRepo,
    pub eleve_comptes: PgEleveCompteRepo,
    pub options: PgOptionRepo,
    pub documents: PgDocumentRepo,
    pub repas: PgRepasRepo,
    pub continuum: PgContinuumRepo,
    pub sorties: PgSortieRepo,
    pub internat: PgInternatRepo,
    pub dispenses_vs: PgDispenseVsRepo,
    pub journal: PgJournalRepo,
    pub docs_signer: PgDocSignerRepo,
    pub conseils: PgConseilClasseRepo,
    pub info_comp: PgInfoCompRepo,
    pub vacances: PgVacancesRepo,
    pub menus: PgMenuCantineRepo,
    pub quotients: PgQuotientRepo,
    pub tva: PgTvaRepo,
    pub params: PgParamEtabRepo,
    pub salles: PgSalleRepo,
    pub filieres: PgFiliereRepo,
    pub inscriptions: PgInscriptionRepo,
    pub iban_histo: PgIbanHistoRepo,
    pub tarifs: PgTarifConsoRepo,
    pub absences_rh: PgAbsenceRhRepo,
    pub stages: PgStageRepo,
    pub edt_contraintes: PgEdtContrainteRepo,
    pub annonces: PgAnnonceRepo,
    pub retards: PgRetardRepo,
    pub competences: PgCompetenceRepo,
    pub carnet: PgCarnetRepo,
    pub cahier_texte: PgCahierTexteRepo,
    pub psy: PgPsyRepo,
    pub edt: PgEdtRepo,
    pub messages: PgMsgRepo,
    pub mail_outbox: PgMailRepo,
    pub mailer: MailService,
    pub sms_outbox: PgSmsRepo,
    pub sms: SmsService,
    pub push_devices: PgPushRepo,
    pub push: PushService,
    pub bank_repo: BankRepo,
    pub bank: BankConnector,
    pub objects: ObjectStore,
    pub presigner: Presigner,
    /// D2 : politique des fichiers déposés (signatures, tailles, antivirus).
    pub uploads: PolitiqueFichiers,
    pub auth: PgAuthRepo,
    pub passkeys: PgPasskeyRepo,
    pub passkey_engine: Option<PasskeyEngine>,
    /// Coffre des secrets au repos (`ENT_SECRETS_KEY`). `None` seulement si la clé
    /// est absente/invalide hors labo/test : `connect` refuse alors de démarrer.
    pub secrets: Option<SecretBox>,
    pub recup: crate::recuperation_repo::PgRecuperationRepo,
    pub securite_comptes: crate::comptes_securite_repo::PgComptesSecuriteRepo,
    pub email_change: crate::email_change_repo::PgEmailChangeRepo,
    pub oidc: PgOidcRepo,
    pub oidc_transport: RwLock<Arc<dyn OidcTransport>>,
    pub events: PgEventStore,
    /// Un envoi `DryRun` compte comme réussi (labo / tests uniquement).
    pub mail_dry_run_accepte: bool,
}

/// Réglage du pool applicatif (audit R-05) : taille, délai d'attente d'une connexion et
/// durée maximale d'une requête, par variables d'environnement. Valeurs hors bornes ou
/// illisibles → refus de démarrer (jamais un repli silencieux).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReglagePool {
    pub max_connexions: u32,
    pub delai_acquisition: Duration,
    /// `0` = pas de limite (déconseillé).
    pub delai_requete_ms: u64,
}

impl ReglagePool {
    pub const MAX_DEFAUT: u32 = 20;
    pub const ACQUISITION_DEFAUT_S: u64 = 5;
    pub const REQUETE_DEFAUT_MS: u64 = 30_000;

    /// `lire(nom)` rend la valeur de la variable (testable sans toucher l'environnement).
    pub fn depuis(lire: impl Fn(&str) -> Option<String>) -> Result<Self, EntDbError> {
        fn nombre(
            lire: &impl Fn(&str) -> Option<String>,
            nom: &str,
            defaut: u64,
            min: u64,
            max: u64,
        ) -> Result<u64, EntDbError> {
            let Some(v) = lire(nom)
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
            else {
                return Ok(defaut);
            };
            v.parse::<u64>()
                .ok()
                .filter(|n| (min..=max).contains(n))
                .ok_or_else(|| {
                    EntDbError::Configuration(format!(
                        "{nom} doit être un entier entre {min} et {max}"
                    ))
                })
        }
        Ok(Self {
            max_connexions: nombre(&lire, "ENT_DB_POOL_MAX", Self::MAX_DEFAUT as u64, 1, 200)?
                as u32,
            delai_acquisition: Duration::from_secs(nombre(
                &lire,
                "ENT_DB_ACQUIRE_TIMEOUT_SECS",
                Self::ACQUISITION_DEFAUT_S,
                1,
                120,
            )?),
            delai_requete_ms: nombre(
                &lire,
                "ENT_DB_STATEMENT_TIMEOUT_MS",
                Self::REQUETE_DEFAUT_MS,
                0,
                600_000,
            )?,
        })
    }

    pub fn depuis_env() -> Result<Self, EntDbError> {
        Self::depuis(|n| std::env::var(n).ok())
    }
}

impl PgEntCore {
    /// Connexion **uniquement** si l'URL est localhost / 127.0.0.1.
    pub async fn connect(database_url: &str) -> Result<Self, EntDbError> {
        assert_local_postgres_url(database_url)?;
        // Fail-closed hors labo/test (socle 1, A5/A7) : configuration WebAuthn
        // (rp_id + origines https) et clé de chiffrement des secrets obligatoires.
        if !ent_auth::env_non_prod() {
            RpConfigCheck::verifier()?;
        }
        // B-04 : le mode RLS est validé et journalisé ; hors labo, seul `strict` démarre.
        let mode_rls = RlsMode::verifier_demarrage(
            std::env::var("ENT_RLS_MODE").ok().as_deref(),
            ent_auth::env_non_prod(),
        )
        .map_err(EntDbError::Configuration)?;
        tracing::info!(mode = ?mode_rls, "mode RLS effectif (ENT_RLS_MODE)");
        // R-05 : taille du pool, délai d'acquisition et durée maximale d'une requête.
        let reglage = ReglagePool::depuis_env()?;
        tracing::info!(
            max = reglage.max_connexions,
            acquisition_s = reglage.delai_acquisition.as_secs(),
            requete_ms = reglage.delai_requete_ms,
            "pool de connexions"
        );
        let mut options: sqlx::postgres::PgConnectOptions = database_url.parse()?;
        // Pas de compilation JIT : sur des requêtes courtes mais à gros plan (accès aux cours, périmètre d'un professeur),
        // PostgreSQL compilait ~1,5 s de code pour une exécution de ~40 ms. Une application transactionnelle n'en tire rien.
        options = options.options([("jit", "off")]);
        if reglage.delai_requete_ms > 0 {
            options =
                options.options([("statement_timeout", reglage.delai_requete_ms.to_string())]);
        }
        let pool = PgPoolOptions::new()
            .max_connections(reglage.max_connexions)
            .acquire_timeout(reglage.delai_acquisition)
            .connect_with(options)
            .await?;
        let mut ent = Self::from_pool(pool);
        // Production : le stockage d'objets est S3 ou rien (F-013, PRA §18.4) ; sans
        // configuration S3 complète le démarrage échoue au lieu de retomber sur le disque.
        if !ent_auth::env_non_prod() {
            ent.objects = ObjectStore::from_env_strict(false)?;
        }
        Ok(ent)
    }

    pub fn from_pool(pool: PgPool) -> Self {
        Self {
            eleves: PgEleveRepo::new(pool.clone()),
            absences: PgAbsenceRepo::new(pool.clone()),
            periodes: PgPeriodeRepo::new(pool.clone()),
            foyers: PgFoyerRepo::new(pool.clone()),
            matieres: PgMatiereRepo::new(pool.clone()),
            notes: PgNoteRepo::new(pool.clone()),
            appels: PgAppelRepo::new(pool.clone()),
            motifs: PgMotifRepo::new(pool.clone()),
            signaux: PgSignalRepo::new(pool.clone()),
            eleve_comptes: PgEleveCompteRepo::new(pool.clone()),
            options: PgOptionRepo::new(pool.clone()),
            documents: PgDocumentRepo::new(pool.clone()),
            repas: PgRepasRepo::new(pool.clone()),
            continuum: PgContinuumRepo::new(pool.clone()),
            sorties: PgSortieRepo::new(pool.clone()),
            internat: PgInternatRepo::new(pool.clone()),
            dispenses_vs: PgDispenseVsRepo::new(pool.clone()),
            journal: PgJournalRepo::new(pool.clone()),
            docs_signer: PgDocSignerRepo::new(pool.clone()),
            conseils: PgConseilClasseRepo::new(pool.clone()),
            info_comp: PgInfoCompRepo::new(pool.clone()),
            vacances: PgVacancesRepo::new(pool.clone()),
            menus: PgMenuCantineRepo::new(pool.clone()),
            quotients: PgQuotientRepo::new(pool.clone()),
            tva: PgTvaRepo::new(pool.clone()),
            params: PgParamEtabRepo::new(pool.clone()),
            salles: PgSalleRepo::new(pool.clone()),
            filieres: PgFiliereRepo::new(pool.clone()),
            inscriptions: PgInscriptionRepo::new(pool.clone()),
            iban_histo: PgIbanHistoRepo::new(pool.clone()),
            tarifs: PgTarifConsoRepo::new(pool.clone()),
            absences_rh: PgAbsenceRhRepo::new(pool.clone()),
            stages: PgStageRepo::new(pool.clone()),
            edt_contraintes: PgEdtContrainteRepo::new(pool.clone()),
            annonces: PgAnnonceRepo::new(pool.clone()),
            retards: PgRetardRepo::new(pool.clone()),
            competences: PgCompetenceRepo::new(pool.clone()),
            carnet: PgCarnetRepo::new(pool.clone()),
            cahier_texte: PgCahierTexteRepo::new(pool.clone()),
            psy: PgPsyRepo::new(pool.clone()),
            edt: PgEdtRepo::new(pool.clone()),
            messages: PgMsgRepo::new(pool.clone()),
            mail_outbox: PgMailRepo::new(pool.clone()),
            mailer: MailService::from_env(),
            sms_outbox: PgSmsRepo::new(pool.clone()),
            sms: SmsService::from_env(),
            push_devices: PgPushRepo::new(pool.clone()),
            push: PushService::from_env(),
            bank_repo: BankRepo::new(pool.clone()),
            bank: BankConnector::from_env(),
            objects: ObjectStore::from_env(),
            presigner: Presigner::from_env(),
            uploads: PolitiqueFichiers::depuis_env(),
            auth: PgAuthRepo::new(pool.clone()),
            passkeys: PgPasskeyRepo::new(pool.clone()),
            passkey_engine: match PasskeyEngine::from_env() {
                Ok(e) => Some(e),
                Err(err) => {
                    tracing::warn!(error = %err, "WebAuthn indisponible : passkeys désactivées (fail-closed)");
                    None
                }
            },
            secrets: SecretBox::from_env().ok(),
            recup: crate::recuperation_repo::PgRecuperationRepo::new(pool.clone()),
            securite_comptes: crate::comptes_securite_repo::PgComptesSecuriteRepo::new(pool.clone()),
            email_change: crate::email_change_repo::PgEmailChangeRepo::new(pool.clone()),
            oidc: PgOidcRepo::new(pool.clone()),
            oidc_transport: RwLock::new(Arc::new(HttpOidcTransport::from_env())),
            events: PgEventStore::new(pool.clone()),
            pool,
            pool_verif: None,
            mail_dry_run_accepte: cfg!(feature = "labo"),
        }
    }

    /// Lab : force dry-run SMTP / SMS / push + banque + objet mémoire.
    pub fn install_mail_dry_run(&mut self) {
        self.mailer = MailService::dry_run_only();
        // Mode lab/test explicite : un reçu `DryRun` vaut envoi réussi.
        self.mail_dry_run_accepte = true;
        self.sms = SmsService::dry_run_only();
        self.push = PushService::dry_run_only();
        self.bank = BankConnector::dry_run_only();
        // Labo : respecte ENT_OBJECT_BACKEND (disk | memory | s3) / ENT_OBJECT_DIR / ENT_OBJECT_MEMORY ;
        // sans choix explicite, la mémoire (aucun fichier laissé sur disque).
        self.objects = ObjectStore::from_env();
        let choix_explicite =
            std::env::var("ENT_OBJECT_BACKEND").is_ok_and(|v| !v.trim().is_empty());
        if !(self.objects.is_memory()
            || self.objects.is_s3()
            || (self.objects.is_disk() && choix_explicite))
        {
            self.objects = ObjectStore::memory_only();
        }
    }

    /// Tests (labo uniquement) : messagerie « prête » mais qui n'envoie rien de
    /// confirmé. `live = false` → reçus `DryRun` ; `live = true` → tentative SMTP
    /// vers un port local fermé (reçu `Failed`). `accepter_dry_run = false`
    /// reproduit le comportement de production (un `DryRun` n'est pas un envoi).
    #[cfg(feature = "labo")]
    pub fn installer_mailer_de_test(&mut self, live: bool, accepter_dry_run: bool) {
        self.mailer = MailService::with_config(
            ent_mail::SmtpConfig {
                from: "ent-test@example.test".into(),
                auth_user: "ent-test".into(),
                pass: "x".into(),
                host: "127.0.0.1".into(),
                port: 1,
                secure: false,
            },
            live,
        );
        self.mail_dry_run_accepte = accepter_dry_run;
    }

    pub fn mailer(&self) -> &MailService {
        &self.mailer
    }

    pub fn sms(&self) -> &SmsService {
        &self.sms
    }

    pub fn push(&self) -> &PushService {
        &self.push
    }

    pub fn bank(&self) -> &BankConnector {
        &self.bank
    }

    /// Remplace le magasin d'objets (tests et labo : fournisseur simulé, panne injectée).
    pub fn installer_objets(&mut self, objets: ObjectStore) {
        self.objects = objets;
    }

    pub fn objects(&self) -> &ObjectStore {
        &self.objects
    }

    /// Émetteur de liens courts (jetons HMAC locaux ou URL SigV4).
    pub fn presigner(&self) -> &Presigner {
        &self.presigner
    }

    /// D2 : remplace la politique des fichiers déposés (tests, branchement d'un antivirus).
    pub fn installer_politique_fichiers(&mut self, politique: PolitiqueFichiers) {
        self.uploads = politique;
    }

    /// D2 : politique courante (tailles maximales, analyseur).
    pub fn politique_fichiers(&self) -> &PolitiqueFichiers {
        &self.uploads
    }

    /// Remplace l'émetteur de liens (tests / démarrage explicite).
    pub fn installer_presigner(&mut self, presigner: Presigner) {
        self.presigner = presigner;
    }

    /// Applique les migrations. Si `ENT_DATABASE_MIGRATION_URL` est définie (rôle
    /// **propriétaire** des tables, C4), elles passent par une connexion dédiée,
    /// fermée ensuite : le rôle applicatif (`ENT_DATABASE_URL`) n'a alors aucun
    /// droit DDL. Sinon : comportement historique (migrations via le pool applicatif).
    pub async fn migrate(&self) -> Result<(), EntDbError> {
        // Tests en mode strict : les migrations passent par le propriétaire (le rôle applicatif n'a pas de DDL).
        // Posé par les tests en mode strict seulement (`None` partout ailleurs).
        if let Some(proprietaire) = &self.pool_verif {
            apply_socle_migrations(proprietaire).await?;
            return Ok(());
        }
        match migration_url_from_env() {
            Some(url) => {
                assert_local_postgres_url(&url)?;
                let owner_pool = PgPoolOptions::new().max_connections(2).connect(&url).await?;
                let r = apply_socle_migrations(&owner_pool).await;
                owner_pool.close().await;
                r?;
            }
            None => {
                // Pas de durée maximale de requête pour les migrations (R-05) : une
                // reprise de données longue ne doit pas être coupée par `statement_timeout`.
                let options = (*self.pool.connect_options())
                    .clone()
                    .options([("statement_timeout", "0")]);
                let mig = PgPoolOptions::new().max_connections(2).connect_with(options).await?;
                let r = apply_socle_migrations(&mig).await;
                mig.close().await;
                r?;
            }
        }
        Ok(())
    }
}

/// `ENT_DATABASE_MIGRATION_URL` (non vide) : URL du rôle propriétaire pour les migrations.
fn migration_url_from_env() -> Option<String> {
    std::env::var("ENT_DATABASE_MIGRATION_URL")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}
