//! Sécurité d'un compte (socle 1, lots A8 et A9) : codes de secours, alerte de nouvelle connexion, confirmation d'une
//! action sensible par passkey, réinitialisation des passkeys par la direction avec avis à la personne.

use chrono::{DateTime, Duration, Utc};
use ent_auth::{
    generate_challenge_token, generate_reset_token, hash_token, Action, AuthError,
    PasskeyAuthentication, PasskeyError, PublicKeyCredential,
};
use ent_mail::OutgoingMail;
use ent_types::personnels_temporaires::{
    OuvrirSecoursBody, SecoursEtatDto, SecoursOuvertDto, SecoursOuvertLigneDto, SECOURS_HEURES_MAX,
};
use serde_json::json;
use uuid::Uuid;

use crate::acces_controle::comptes_avec_action;
use crate::auth_repo::{
    AssuranceSession, ClientSession, OptionsSession, PorteeSession, SessionInfo,
};
use crate::comptes_securite_repo::Reconnaissance;
use crate::dossier_personnes::aujourdhui_tx;
use crate::notifications::{notifier_personne, EnvoiAPlanifier};
use crate::passkey_repo::CounterOutcome;
use crate::service::{EntDbError, LoginOutcome, OperationCompte, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub const KIND_SECOURS: &str = "acces.secours";

/// Nombre de codes d'un jeu.
pub const NOMBRE_DE_CODES: usize = 10;
/// Une confirmation par passkey vaut ce temps, une seule fois.
const PREUVE_MINUTES: i64 = 5;
/// Temps laissé à l'auteur d'une alerte, après son envoi, pour confirmer que c'est bien lui.
pub const CONFIRMATION_ALERTE_MINUTES: i64 = 30;
/// Préfixe d'une preuve envoyée à la place du mot de passe actuel. Un vrai mot de passe qui commencerait ainsi reste
/// accepté : la preuve n'est tentée que sur la forme exacte (préfixe et 64 caractères hexadécimaux).
pub const PREFIXE_PREUVE: &str = "preuve-passkey:";

/// Alphabet sans caractères qui se confondent (ni 0/O, ni 1/I/L, ni U/V).
const ALPHABET: &[u8; 30] = b"23456789ABCDEFGHJKMNPQRSTVWXYZ";

/// Comment un geste sensible a été confirmé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirmation {
    /// Passkey vérifiée à l'instant, ou mot de passe actuel exact.
    Forte,
    /// Rien de tout cela : le geste a été laissé passer par un repli, à inscrire tel quel au journal.
    Repli,
}

impl Confirmation {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Forte => "forte",
            Self::Repli => "repli",
        }
    }
}

/// Codes encore utilisables d'un compte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EtatCodesSecours {
    pub restants: i64,
    pub crees_le: Option<DateTime<Utc>>,
}

/// Issue d'une réinitialisation de passkeys demandée par la direction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResetPasskeys {
    pub retirees: u64,
    /// Présent quand l'établissement a choisi un délai : rien n'est encore retiré.
    pub effectif_le: Option<DateTime<Utc>>,
}

/// Douze caractères tirés d'octets aléatoires, sans biais (rejet au-delà du dernier multiple de 30).
pub(crate) fn nouveau_code() -> String {
    let mut code = String::with_capacity(14);
    let mut tires = 0;
    while tires < 12 {
        let (brut, _) = generate_reset_token();
        for i in (0..brut.len()).step_by(2) {
            let Ok(o) = u8::from_str_radix(&brut[i..i + 2], 16) else {
                continue;
            };
            if o >= 240 || tires == 12 {
                continue;
            }
            if tires > 0 && tires % 4 == 0 {
                code.push('-');
            }
            code.push(char::from(ALPHABET[usize::from(o) % ALPHABET.len()]));
            tires += 1;
        }
    }
    code
}

/// Pure : ce que la personne a recopié, sans tirets ni espaces, en majuscules. `None` si ce ne peut pas être un code.
fn code_normalise(saisie: &str) -> Option<String> {
    let c: String = saisie
        .chars()
        .filter(|c| !c.is_whitespace() && *c != '-')
        .map(|c| c.to_ascii_uppercase())
        .take(13)
        .collect();
    (c.len() == 12 && c.bytes().all(|b| ALPHABET.contains(&b))).then_some(c)
}

fn empreinte_code(user_id: Uuid, normalise: &str) -> String {
    hash_token(&format!("secours:{user_id}:{normalise}"))
}

/// Pure : l'appareil tel qu'une personne le reconnaît (« Firefox sur Windows »). Ni version ni détail technique : une
/// mise à jour du navigateur ne déclenche pas d'alerte.
pub fn famille_appareil(agent: &str) -> String {
    let a = agent.to_lowercase();
    let contient = |liste: &[&str]| liste.iter().any(|m| a.contains(m));
    let systeme = if contient(&["iphone", "ipad", "ios"]) {
        "iPhone ou iPad"
    } else if a.contains("android") {
        "Android"
    } else if a.contains("cros ") {
        "ChromeOS"
    } else if a.contains("windows") {
        "Windows"
    } else if contient(&["macintosh", "mac os"]) {
        "Mac"
    } else if a.contains("linux") {
        "Linux"
    } else {
        "un autre appareil"
    };
    let programme = if contient(&["scolia", "okhttp", "cfnetwork"]) {
        "Application ScolIA"
    } else if contient(&["edg/", "edga/", "edgios/"]) {
        "Edge"
    } else if contient(&["opr/", "opera"]) {
        "Opera"
    } else if contient(&["firefox/", "fxios/"]) {
        "Firefox"
    } else if contient(&["chrome/", "crios/", "chromium/"]) {
        "Chrome"
    } else if a.contains("safari/") {
        "Safari"
    } else {
        "Un autre navigateur"
    };
    format!("{programme} sur {systeme}")
}

impl PgEnt {
    // ───────────────────────────── Codes de secours (A8) ─────────────────────────────

    pub async fn codes_secours_etat(&self, user_id: Uuid) -> Result<EtatCodesSecours, EntDbError> {
        let (restants, crees_le) = self.securite_comptes.etat_codes(user_id).await?;
        Ok(EtatCodesSecours { restants, crees_le })
    }

    /// Crée un jeu de codes, affichés **une seule fois**. L'ancien jeu cesse aussitôt de fonctionner. Réservé aux
    /// comptes qui ont une passkey : sans elle, le mot de passe suffit déjà.
    pub async fn codes_secours_creer(
        &self,
        etab: Uuid,
        user_id: Uuid,
        role: &str,
        mot_de_passe: &str,
    ) -> Result<Vec<String>, EntDbError> {
        self.verifier_mot_de_passe_actuel(etab, user_id, mot_de_passe)
            .await?;
        if self.count_passkeys_for_user(user_id).await? == 0 {
            return Err(EntDbError::ConflitDossier(
                "Ajoutez d'abord une passkey : les codes servent à s'en passer.",
            ));
        }
        let mut codes: Vec<String> = Vec::with_capacity(NOMBRE_DE_CODES);
        while codes.len() < NOMBRE_DE_CODES {
            let c = nouveau_code();
            if !codes.contains(&c) {
                codes.push(c);
            }
        }
        let hashes: Vec<String> = codes
            .iter()
            .filter_map(|c| code_normalise(c))
            .map(|c| empreinte_code(user_id, &c))
            .collect();
        self.securite_comptes
            .remplacer_codes(user_id, &hashes)
            .await?;
        self.audit_compte(
            etab,
            user_id,
            role,
            "codes_secours_crees",
            "Codes de secours créés",
            json!({ "nombre": codes.len() }),
        )
        .await;
        self.avis_securite(
            user_id,
            "Nouveaux codes de secours",
            "De nouveaux codes de secours viennent d'être créés pour votre compte. Les anciens ne fonctionnent plus.",
        )
        .await;
        Ok(codes)
    }

    /// Connexion par mot de passe **et** code de secours, pour qui n'a plus sa passkey sous la main. Même réponse que de
    /// mauvais identifiants si le code est faux : elle ne dit pas que le mot de passe est bon.
    #[allow(clippy::too_many_arguments)]
    pub async fn connexion_code_secours(
        &self,
        email: &str,
        mot_de_passe: &str,
        etab: Uuid,
        ip: Option<&str>,
        appareil: Option<String>,
        code: &str,
    ) -> Result<LoginOutcome, EntDbError> {
        let ident = match self
            .auth_repo()
            .verify_credentials(email, mot_de_passe, etab, ip)
            .await
        {
            Ok(i) => i,
            Err(e) => {
                self.tracer_echec_connexion(etab, email, ip.is_some(), &e)
                    .await;
                return Err(match e {
                    AuthError::NotMember => AuthError::InvalidCredentials,
                    autre => autre,
                }
                .into());
            }
        };
        if !self.auth_repo().essai_code_secours(ident.user_id).await? {
            return Err(AuthError::TooManyAttempts.into());
        }
        let empreinte = code_normalise(code).map(|c| empreinte_code(ident.user_id, &c));
        let bon = match &empreinte {
            Some(e) => {
                self.securite_comptes
                    .consommer_code(ident.user_id, e)
                    .await?
            }
            None => false,
        };
        // Lot P10 (PRS-120) : le code d'un accès de secours se saisit au même endroit. Il ne vaut qu'ici, et sert autant
        // de fois que nécessaire jusqu'à la fin de l'accès.
        let secours = match &empreinte {
            Some(e) if !bon => {
                self.securite_comptes
                    .secours_par_code(ident.user_id, etab, e)
                    .await?
            }
            _ => None,
        };
        if !bon && secours.is_none() {
            self.tracer_echec_connexion(etab, email, ip.is_some(), &AuthError::InvalidCredentials)
                .await;
            return Err(AuthError::InvalidCredentials.into());
        }
        self.auth_repo().code_secours_reussi(ident.user_id).await?;
        let mut session = self
            .auth_repo()
            .issue_session(
                ident.user_id,
                etab,
                &ident.email,
                &ident.role,
                &OptionsSession {
                    client: ClientSession::Web,
                    assurance: AssuranceSession::MotDePasse,
                    portee: PorteeSession::Complete,
                    appareil: appareil.clone(),
                    ip: ip.map(str::to_string),
                },
            )
            .await?;
        if let Some(acces) = secours {
            session.expires_at = self
                .securite_comptes
                .lier_session_secours(session.session_id, session.etablissement_id, acces)
                .await?;
            self.audit_acces(
                etab,
                Some(ident.user_id),
                &ident.email,
                &ident.role,
                "connexion_acces_secours",
                "Connexion par accès de secours",
            )
            .await;
            self.noter_appareil(ident.user_id, appareil.as_deref(), true)
                .await;
            return Ok(LoginOutcome::Session(session));
        }
        self.audit_acces(
            etab,
            Some(ident.user_id),
            &ident.email,
            &ident.role,
            "connexion_code_secours",
            "Connexion par code de secours",
        )
        .await;
        let restants = self.codes_secours_etat(ident.user_id).await?.restants;
        self.avis_securite(
            ident.user_id,
            "Connexion avec un code de secours",
            &format!(
                "Un code de secours vient de servir à ouvrir votre compte. Il vous en reste {restants}. \
Si vous avez perdu l'appareil qui porte votre passkey, ajoutez-en une autre et retirez l'ancienne depuis « Sécurité du compte »."
            ),
        )
        .await;
        self.noter_appareil(ident.user_id, appareil.as_deref(), false)
            .await;
        Ok(LoginOutcome::Session(session))
    }

    // ───────────────────────────── Nouvelle connexion (A9) ─────────────────────────────

    /// Après une connexion réussie : note l'appareil et prévient la personne s'il est nouveau. N'échoue jamais la
    /// connexion.
    pub(crate) async fn noter_appareil(
        &self,
        user_id: Uuid,
        appareil: Option<&str>,
        prevenir: bool,
    ) {
        let Some(famille) = appareil.map(famille_appareil) else {
            return;
        };
        match self.securite_comptes.reconnaitre(user_id, &famille).await {
            Ok(Reconnaissance::Nouveau) if prevenir => {
                self.avis_securite(
                    user_id,
                    "Nouvelle connexion à votre compte",
                    &format!("Votre compte vient d'être ouvert depuis un appareil que vous n'aviez pas encore utilisé : {famille}."),
                )
                .await;
            }
            Ok(_) => {}
            Err(e) => tracing::warn!("appareil connu : {e}"),
        }
    }

    /// Avis de sécurité à la personne, à l'adresse de son compte. Au mieux : une messagerie en panne ne bloque rien et
    /// un envoi lent est abandonné. Aucun lien, pour ne pas habituer à cliquer.
    pub(crate) async fn avis_securite(&self, user_id: Uuid, sujet: &str, fait: &str) {
        if !self.mailer.is_ready() {
            return;
        }
        let Ok(to) = self.auth_repo().resolve_user_email(user_id).await else {
            return;
        };
        let mail = OutgoingMail {
            to,
            subject: format!("{sujet} (ScolIA)"),
            body_text: format!(
                "Bonjour,\n\n{fait}\n\nSi c'est vous, vous n'avez rien à faire. Sinon, changez votre mot de passe et \
fermez les sessions inconnues : ouvrez l'ENT comme d'habitude, puis « Sécurité du compte ». Prévenez aussi votre établissement.\n"
            ),
            attachments: vec![],
        };
        match tokio::time::timeout(std::time::Duration::from_secs(5), self.mailer.send(mail)).await
        {
            Ok(Ok(r)) if self.envoi_reussi(&r) => {}
            _ => tracing::warn!(user_id = %user_id, "avis de sécurité non envoyé"),
        }
    }

    // ───────────────────────────── Confirmer par passkey (A9) ─────────────────────────────

    /// Ouvre la vérification d'une passkey pour confirmer une action sensible.
    pub async fn passkey_confirmer_debut(
        &self,
        etab: Uuid,
        user_id: Uuid,
    ) -> Result<(String, serde_json::Value, DateTime<Utc>), EntDbError> {
        let passkeys = self.passkeys.list_passkeys(user_id).await?;
        if passkeys.is_empty() {
            return Err(EntDbError::ConflitDossier(
                "Aucune passkey sur ce compte : confirmez par votre mot de passe.",
            ));
        }
        let (options, etat) = self.passkey_engine()?.start_authentication(&passkeys)?;
        let etat =
            serde_json::to_value(&etat).map_err(|_| EntDbError::Passkey(PasskeyError::BadState))?;
        let options = serde_json::to_value(&options)
            .map_err(|_| EntDbError::Passkey(PasskeyError::BadState))?;
        let (brut, hash) = generate_challenge_token();
        let fin = Utc::now() + Duration::minutes(PREUVE_MINUTES);
        self.passkeys.prune_expired_challenges().await?;
        self.passkeys
            .insert_challenge(etab, user_id, "confirmer", &etat, &hash, fin, "web")
            .await?;
        Ok((brut, options, fin))
    }

    /// Vérifie la passkey et rend une preuve à usage unique, à envoyer **à la place du mot de passe actuel**.
    pub async fn passkey_confirmer_fin(
        &self,
        etab: Uuid,
        user_id: Uuid,
        jeton: &str,
        credential: &PublicKeyCredential,
    ) -> Result<String, EntDbError> {
        let refus = || EntDbError::Passkey(PasskeyError::AuthFinish);
        let defi = self
            .passkeys
            .take_challenge(&hash_token(jeton), "confirmer")
            .await?
            .ok_or_else(refus)?;
        if defi.user_id != user_id || defi.etablissement_id != etab {
            return Err(refus());
        }
        let etat: PasskeyAuthentication = serde_json::from_value(defi.state)
            .map_err(|_| EntDbError::Passkey(PasskeyError::BadState))?;
        let resultat = self
            .passkey_engine()?
            .finish_authentication(credential, &etat)?;
        match self.passkeys.apply_authentication(&resultat).await? {
            CounterOutcome::Regressed { .. } => {
                return Err(EntDbError::Passkey(PasskeyError::PossibleCompromise))
            }
            CounterOutcome::Unknown => return Err(refus()),
            CounterOutcome::Updated | CounterOutcome::Unchanged => {}
        }
        self.creer_preuve(etab, user_id).await
    }

    pub(crate) async fn creer_preuve(
        &self,
        etab: Uuid,
        user_id: Uuid,
    ) -> Result<String, EntDbError> {
        let (brut, hash) = generate_challenge_token();
        let fin = Utc::now() + Duration::minutes(PREUVE_MINUTES);
        self.passkeys
            .insert_challenge(etab, user_id, "preuve", &json!({}), &hash, fin, "web")
            .await?;
        Ok(format!("{PREFIXE_PREUVE}{brut}"))
    }

    /// `Some(valable)` si la saisie a la forme d'une preuve par passkey (elle est alors consommée), `None` sinon.
    pub(crate) async fn preuve_passkey(
        &self,
        etab: Uuid,
        user_id: Uuid,
        saisie: &str,
    ) -> Result<Option<bool>, EntDbError> {
        let Some(brut) = saisie.strip_prefix(PREFIXE_PREUVE) else {
            return Ok(None);
        };
        if brut.len() != 64 || !brut.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Ok(None);
        }
        let ligne = self
            .passkeys
            .take_challenge(&hash_token(brut), "preuve")
            .await?;
        Ok(Some(ligne.is_some_and(|l| {
            l.user_id == user_id && l.etablissement_id == etab
        })))
    }

    /// Confirmation d'un geste qui **ne doit jamais être empêché** (lancer une alerte d'urgence) : passkey ou mot de
    /// passe si la personne les donne, repli sinon. Ne renvoie jamais d'erreur ; à l'appelant d'inscrire le résultat au
    /// journal. Pour tout autre geste sensible, employer `verifier_mot_de_passe_actuel`, qui refuse.
    ///
    /// Un mot de passe faux compte comme un essai raté : cette voie ne sert pas à le deviner.
    pub async fn confirmation_ou_repli(
        &self,
        etab: Uuid,
        user_id: Uuid,
        saisie: Option<&str>,
    ) -> Confirmation {
        let Some(s) = saisie.filter(|s| !s.is_empty()) else {
            return Confirmation::Repli;
        };
        let delai = std::time::Duration::from_secs(3);
        match tokio::time::timeout(delai, self.verifier_mot_de_passe_actuel(etab, user_id, s)).await
        {
            Ok(Ok(())) => Confirmation::Forte,
            _ => Confirmation::Repli,
        }
    }

    /// L'auteur d'une alerte **déjà partie** confirme que c'est bien lui. Facultatif : une preuve fausse ne défait rien
    /// (`Ok(false)`). `declenchee_le` vient de la ligne de l'alerte, déjà lue pour son auteur dans son établissement.
    /// `action` est inscrite au journal une seule fois ; une confirmation déjà faite répond `Ok(true)`, même hors délai.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn confirmer_alerte_partie(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        alerte_id: Uuid,
        declenchee_le: DateTime<Utc>,
        saisie: Option<&str>,
        maintenant: DateTime<Utc>,
        action: &str,
        libelle: &str,
    ) -> Result<bool, EntDbError> {
        if self.alerte_deja_confirmee(etab, alerte_id, action).await? {
            return Ok(true);
        }
        if maintenant > declenchee_le + Duration::minutes(CONFIRMATION_ALERTE_MINUTES) {
            return Err(EntDbError::ConflitDossier(
                "Trop tard pour confirmer : l'alerte est bien partie.",
            ));
        }
        // La preuve d'abord : aucun verrou n'est tenu pendant sa vérification.
        if self.confirmation_ou_repli(etab, acteur, saisie).await != Confirmation::Forte {
            return Ok(false);
        }
        // Deux confirmations au même instant : une seule ligne au journal. Verrou propre à la confirmation, qui ne gêne
        // ni la levée ni les suites de l'alerte.
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("alerte-confirmer:{alerte_id}"))
            .execute(&mut *tx)
            .await
            .map_err(crate::notifications::db)?;
        if !self.alerte_deja_confirmee(etab, alerte_id, action).await? {
            self.enregistrer_journal_interne(domain_eleve::EnregistrerJournal {
                etablissement_id: etab,
                eleve_id: None,
                domaine: "auth".into(),
                action: action.into(),
                libelle: libelle.into(),
                payload: json!({ "alerte_id": alerte_id, "role": role }),
                visible_famille: false,
                actor_user_id: Some(acteur),
            })
            .await?;
        }
        tx.commit().await.map_err(crate::notifications::db)?;
        Ok(true)
    }

    /// Confirmée après coup, ou dès l'envoi (urgence envoyée avec une preuve juste).
    async fn alerte_deja_confirmee(
        &self,
        etab: Uuid,
        alerte_id: Uuid,
        action: &str,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let deja: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_journal_modif
                             WHERE etablissement_id = $1 AND payload->>'alerte_id' = $2
                               AND (action = $3 OR (action = 'urgence_declenchee' AND payload->>'confirmation' = 'forte')))",
        )
        .bind(etab)
        .bind(alerte_id.to_string())
        .bind(action)
        .fetch_one(&mut *tx)
        .await
        .map_err(crate::notifications::db)?;
        tx.commit().await.map_err(crate::notifications::db)?;
        Ok(deja)
    }

    // ───────────────────────────── Passkeys réinitialisées par la direction (A8) ─────────────────────────────

    /// Délai choisi par l'établissement (0 : effet immédiat).
    pub async fn delai_reset_passkeys(&self, etab: Uuid) -> Result<i32, EntDbError> {
        Ok(self
            .politique_securite(etab)
            .await?
            .passkey_reset_delai_heures)
    }

    /// La direction réinitialise les passkeys d'un membre. La personne est toujours prévenue. Avec un délai, rien n'est
    /// retiré tout de suite : la personne reçoit les mêmes liens que dans la récupération en libre-service (annuler,
    /// puis terminer une fois le délai passé).
    pub async fn reset_passkeys_direction(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cible: Uuid,
        base_url: &str,
    ) -> Result<ResetPasskeys, EntDbError> {
        let role_cible = self
            .cible_compte_autorisee(etab, acteur, role, cible, OperationCompte::Identifiants)
            .await?;
        let delai = self.delai_reset_passkeys(etab).await?;
        if delai == 0 {
            let retirees = self
                .reset_passkeys_admin_for_actor(etab, acteur, role, cible)
                .await?;
            self.securite_comptes.supprimer_codes(cible).await?;
            self.avis_securite(
                cible,
                "Vos passkeys ont été réinitialisées",
                "Votre établissement vient de retirer les passkeys de votre compte et de fermer vos sessions. \
Connectez-vous avec votre mot de passe, puis enregistrez une nouvelle passkey.",
            )
            .await;
            return Ok(ResetPasskeys {
                retirees,
                effectif_le: None,
            });
        }
        if self.count_passkeys_for_user(cible).await? == 0 {
            return Err(EntDbError::ConflitDossier("Ce compte n'a pas de passkey."));
        }
        let (brut, hash) = generate_reset_token();
        if self.recup.creer(cible, etab, &hash).await?.is_none() {
            return Err(EntDbError::ConflitDossier(
                "Une réinitialisation est déjà en attente pour ce compte.",
            ));
        }
        let effectif_le = self
            .demarrer_recuperation_passkey(&brut, base_url, i64::from(delai))
            .await?;
        self.audit_compte(
            etab,
            acteur,
            role,
            "passkey_reset_differe",
            "Réinitialisation des passkeys demandée, avec délai",
            json!({ "cible_user_id": cible, "cible_role": role_cible.as_str(), "effectif_le": effectif_le }),
        )
        .await;
        Ok(ResetPasskeys {
            retirees: 0,
            effectif_le: Some(effectif_le),
        })
    }

    // ───────────────────────────── Accès de secours (socle 6, PRS-120, R-P16) ─────────────────────────────

    /// La sécurité du compte vaut dans tous les établissements ; un accès de secours ne vaut que dans le sien. Tant qu'il
    /// est ouvert ici, aucun geste sensible ne passe : sinon il servirait à contourner le délai de la récupération.
    pub(crate) async fn refuser_pendant_un_secours(
        &self,
        etab: Uuid,
        user_id: Uuid,
    ) -> Result<(), EntDbError> {
        if self
            .securite_comptes
            .secours_ouvert(user_id, etab)
            .await?
            .is_some()
        {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "Pendant un accès de secours, ce geste n'est pas possible : il attend la fin de la récupération de votre passkey.",
            ));
        }
        Ok(())
    }

    /// Ce que la direction peut proposer à un agent qui a perdu sa passkey.
    pub async fn secours_etat_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        cible: Uuid,
    ) -> Result<SecoursEtatDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AccesTemporaire)
            .await?;
        self.cible_compte_autorisee(etab, actor, role, cible, OperationCompte::Acces)
            .await?;
        Ok(SecoursEtatDto {
            possible: self
                .securite_comptes
                .recuperation_sans_secours(cible)
                .await?
                .is_some(),
            ouvert_jusqu_au: self.securite_comptes.secours_ouvert(cible, etab).await?,
        })
    }

    /// Ouvre un accès de secours : un code, affiché une seule fois, à remettre en main propre. Il s'ajoute au mot de passe
    /// de l'agent, ne vaut que dans cet établissement et se ferme avec la récupération. Une fois par récupération.
    pub async fn secours_ouvrir_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        cible: Uuid,
        b: &OuvrirSecoursBody,
    ) -> Result<SecoursOuvertDto, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AccesTemporaire)
            .await?;
        self.cible_compte_autorisee(etab, actor, role, cible, OperationCompte::Acces)
            .await?;
        if !(1..=SECOURS_HEURES_MAX).contains(&b.heures) {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "Un accès de secours dure de 1 à 48 heures.",
            ));
        }
        self.verifier_mot_de_passe_actuel(etab, actor, &b.current_password)
            .await?;
        let code = nouveau_code();
        let empreinte = code_normalise(&code)
            .map(|c| empreinte_code(cible, &c))
            .ok_or(EntDbError::Forbidden)?;
        let Some((id, expire_le)) = self
            .securite_comptes
            .ouvrir_secours(cible, etab, &empreinte, actor, b.heures)
            .await?
        else {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "Aucune récupération de passkey n'est en cours pour cette personne, ou un accès de secours a déjà servi. \
Elle doit d'abord demander la récupération depuis la page de connexion.",
            ));
        };
        self.audit_compte(
            etab,
            actor,
            role,
            "acces_secours_ouvert",
            "Accès de secours ouvert",
            json!({ "acces_id": id, "cible_user_id": cible, "expire_le": expire_le }),
        )
        .await;
        self.avis_securite(
            cible,
            "Un accès de secours est ouvert pour vous",
            &format!(
                "Un de vos établissements vient d'ouvrir un accès de secours à votre compte, pour {} heures au plus et chez lui \
seulement, en attendant la fin de la récupération de votre passkey.",
                b.heures
            ),
        )
        .await;
        self.secours_prevenir_ailleurs(etab, cible, id).await;
        Ok(SecoursOuvertDto { code, expire_le })
    }

    /// Prévient la direction des **autres** établissements de la personne, sans nommer celui qui a ouvert l'accès. Au
    /// mieux : un échec ailleurs n'empêche pas l'agent de travailler ici.
    async fn secours_prevenir_ailleurs(&self, etab: Uuid, cible: Uuid, acces: Uuid) {
        let autres = match self.auth_repo().list_memberships_for_user(cible).await {
            Ok(l) => l,
            Err(e) => {
                return tracing::error!(error = %e, "accès de secours : établissements de la personne illisibles")
            }
        };
        for (autre, _) in autres.into_iter().filter(|(e, _)| *e != etab) {
            if let Err(e) = self.secours_prevenir_un(autre, cible, acces).await {
                tracing::error!(etablissement_id = %autre, error = %e, "accès de secours : direction non prévenue");
            }
        }
    }

    async fn secours_prevenir_un(
        &self,
        etab: Uuid,
        cible: Uuid,
        acces: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let jour = aujourdhui_tx(&mut tx, etab).await?;
        let nom: Option<String> = sqlx::query_scalar(
            "SELECT btrim(coalesce(prenom || ' ', '') || nom) FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(cible)
        .fetch_optional(&mut *tx)
        .await?;
        let corps = format!(
            "{} a perdu sa passkey. Un autre établissement lui a ouvert un accès de secours, qui ne vaut pas chez vous. Si cela \
vous surprend, prenez contact avec cette personne.",
            nom.as_deref().unwrap_or("Un membre du personnel")
        );
        for u in comptes_avec_action(self, &mut tx, etab, jour, Action::AccesTemporaire).await? {
            if u == cible {
                continue;
            }
            notifier_personne(
                &mut tx,
                EnvoiAPlanifier {
                    etablissement_id: etab,
                    user_id: u,
                    kind: KIND_SECOURS,
                    titre: "Un accès de secours est ouvert ailleurs",
                    corps: &corps,
                    eleve_id: None,
                    notification_id: None,
                    source_type: "systeme",
                    source_id: acces,
                    cle_dedup: format!("acces:secours:{acces}"),
                    droit_requis: None,
                    regroupable: false,
                    canaux_voulus: &["email", "push"],
                },
                acces,
                Utc::now(),
            )
            .await?;
        }
        tx.commit().await?;
        Ok(())
    }

    /// Ferme l'accès de secours et les sessions qu'il a ouvertes.
    pub async fn secours_clore_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        cible: Uuid,
    ) -> Result<(), EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AccesTemporaire)
            .await?;
        self.cible_compte_autorisee(etab, actor, role, cible, OperationCompte::Acces)
            .await?;
        if !self.securite_comptes.clore_secours(cible, etab).await? {
            return Err(EntDbError::Refus(
                RefusMetier::Conflit,
                "Aucun accès de secours n'est ouvert pour cette personne.",
            ));
        }
        self.audit_compte(
            etab,
            actor,
            role,
            "acces_secours_clos",
            "Accès de secours clos",
            json!({ "cible_user_id": cible }),
        )
        .await;
        Ok(())
    }

    /// Accès de secours ouverts dans l'établissement (R-P23).
    pub async fn secours_ouverts_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<SecoursOuvertLigneDto>, EntDbError> {
        self.exiger_personnels(etab, actor, role, Action::AccesRevue)
            .await?;
        let ouverts = self.securite_comptes.secours_ouverts(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let mut out = Vec::with_capacity(ouverts.len());
        for (user, expire_le) in ouverts {
            let p: Option<(Option<Uuid>, String)> = sqlx::query_as(
                "SELECT a.id, btrim(coalesce(p.prenom || ' ', '') || p.nom) FROM ent_personne p
                   LEFT JOIN ent_agent a ON a.etablissement_id = p.etablissement_id AND a.personne_id = p.id
                  WHERE p.etablissement_id = $1 AND p.user_id = $2",
            )
            .bind(etab)
            .bind(user)
            .fetch_optional(&mut *tx)
            .await?;
            let (agent_id, personne) = p.unwrap_or((None, "Compte sans fiche".into()));
            out.push(SecoursOuvertLigneDto {
                agent_id,
                personne,
                expire_le,
            });
        }
        Ok(out)
    }

    /// Session d'un compte après connexion par passkey : note l'appareil, prévient s'il est nouveau.
    pub async fn passkey_login_finish_appareil(
        &self,
        jeton: &str,
        credential: &PublicKeyCredential,
        appareil: Option<String>,
        ip: Option<String>,
    ) -> Result<SessionInfo, EntDbError> {
        let s = self
            .passkey_login_finish_avec(jeton, credential, appareil.clone(), ip)
            .await?;
        self.noter_appareil(s.user_id, appareil.as_deref(), true)
            .await;
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_code_se_recopie_sans_piege() {
        let c = nouveau_code();
        assert_eq!(c.len(), 14, "{c}");
        assert_eq!(c.matches('-').count(), 2);
        let n = code_normalise(&c).expect("code valide");
        assert_eq!(code_normalise(&c.to_lowercase().replace('-', " ")), Some(n));
        for faux in [
            "",
            "ABCD",
            "ABCD-EFGH-JKM0",
            "ABCD-EFGH-JKMN-P",
            "motdepasse!!",
        ] {
            assert_eq!(code_normalise(faux), None, "{faux}");
        }
        assert_ne!(nouveau_code(), c);
    }

    #[test]
    fn un_appareil_se_dit_en_mots_simples_et_survit_a_une_mise_a_jour() {
        let ff = |v: &str| {
            format!("Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:{v}) Gecko/20100101 Firefox/{v}")
        };
        assert_eq!(famille_appareil(&ff("132.0")), "Firefox sur Windows");
        assert_eq!(
            famille_appareil(&ff("132.0")),
            famille_appareil(&ff("140.1"))
        );
        for (ua, dit) in [
            ("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15", "Safari sur Mac"),
            ("Mozilla/5.0 (iPhone; CPU iPhone OS 18_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Mobile/15E148 Safari/604.1", "Safari sur iPhone ou iPad"),
            ("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.0.0", "Edge sur Windows"),
            ("Mozilla/5.0 (X11; CrOS x86_64 14541.0.0) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36", "Chrome sur ChromeOS"),
            ("ScolIA/1.0 (Android 15)", "Application ScolIA sur Android"),
            ("", "Un autre navigateur sur un autre appareil"),
        ] {
            assert_eq!(famille_appareil(ua), dit);
        }
    }
}
