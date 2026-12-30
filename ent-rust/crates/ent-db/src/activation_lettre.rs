//! Socle 28, lot MS6 (suite) : lettres d'activation imprimées (MSE-286, R-MSE44) et séances d'activation en classe (MSE-291).
//!
//! * Le code imprimé ne suffit jamais seul : il faut aussi un code envoyé à une coordonnée de la personne, ou le code de la séance,
//!   que seuls les élèves de la classe peuvent utiliser.
//! * La base ne garde que des empreintes ; le code de la lettre n'est jamais dans une adresse envoyée au serveur (il suit un « # »).
//! * Une nouvelle lettre annule la précédente. Cinq essais au plus par lettre, trois envois.
//! * Mêmes exclusions que le guichet : ni direction, ni administrateur, ni compte servant dans un autre établissement.

use crate::documents_signature::{empreinte_code, generer_code_numerique, masquer_telephone};
use crate::dossier_personnes::masquer_email;
use crate::internat_nuit::{conflit, db, refus};
use crate::portes::{journal_mes, COMPTE_ACTIVE};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, Duration, Utc};
use domain_eleve::DomainError;
use ent_auth::{generate_reset_token, hash_token, Action, Role};
use ent_mail::OutgoingMail;
use ent_pdf::{Align, Document, Meta};
use ent_sms::OutgoingSms;
use ent_types::activation_lettre::*;
use sqlx::PgConnection;
use uuid::Uuid;

const ESSAIS_MAX: i16 = 5;
const ENVOIS_MAX: i16 = 3;
const CONFIRMATION_MINUTES: i64 = 10;
/// Temps laissé pour choisir son mot de passe, une fois le code accepté.
const JETON_MINUTES: i64 = 15;

const INCONNU: &str =
    "ce code n'est pas reconnu : vérifiez la lettre, ou demandez-en une autre à l'établissement";
const TROP: &str = "trop d'essais avec cette lettre : demandez-en une autre à l'établissement";

/// Comptes à qui une lettre peut être remise, sur `u` (compte) et `m` (appartenance), établissement `$1`.
fn eligible() -> String {
    format!(
        "m.etablissement_id = $1 AND u.activation_attendue AND NOT {COMPTE_ACTIVE} AND ent_acces_ouvert(u.id, $1)
         AND m.role NOT IN ('admin', 'direction')
         AND NOT EXISTS (SELECT 1 FROM ent_membership m2 WHERE m2.user_id = u.id AND m2.etablissement_id <> $1)
         AND NOT EXISTS (SELECT 1 FROM eleve_compte_suspendu cs WHERE cs.etablissement_id = $1 AND cs.user_id = u.id)
         AND NOT EXISTS (SELECT 1 FROM ent_personne pe JOIN ent_personne_reserve pr
                             ON pr.etablissement_id = pe.etablissement_id AND pr.personne_id = pe.id
                          WHERE pe.etablissement_id = $1 AND pe.user_id = u.id AND pr.ne_pas_solliciter)"
    )
}

/// Comptes d'élèves et de familles par classe de l'année, aujourd'hui ou à venir : `(classe_id, public, compte_id, eleve_id)`.
const PAR_CLASSE: &str = "SELECT a.classe_id, 'eleves' AS public, ec.user_id AS compte_id, e.id AS eleve_id
       FROM ent_affectation a
       JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id AND e.status = 'actif' AND e.fusionne_dans IS NULL
       JOIN ent_eleve_compte ec ON ec.etablissement_id = e.etablissement_id AND ec.eleve_id = e.id
      WHERE a.etablissement_id = $1 AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1))
     UNION
     SELECT a.classe_id, 'familles', p.user_id, e.id
       FROM ent_affectation a
       JOIN ent_eleve e ON e.etablissement_id = a.etablissement_id AND e.id = a.eleve_id AND e.status = 'actif' AND e.fusionne_dans IS NULL
       JOIN ent_eleve_lien_famille_sollicitable l ON l.etablissement_id = e.etablissement_id AND l.eleve_id = e.id
       JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id AND p.user_id IS NOT NULL
      WHERE a.etablissement_id = $1 AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1))";

const CLASSES: &str = "SELECT c.id, coalesce(nullif(btrim(c.libelle), ''), c.code) AS libelle, c.annee_id
       FROM ent_classe c JOIN ent_annee_scolaire an ON an.etablissement_id = c.etablissement_id AND an.id = c.annee_id
      WHERE c.etablissement_id = $1 AND an.date_fin >= ent_aujourdhui_etab($1)";

struct Destinataire {
    compte: Uuid,
    nom: String,
    courriel: String,
    profil: String,
    eleve: Option<Uuid>,
    /// « Paul Exemple, 6e B » : pour distribuer les lettres sans se tromper.
    remise: Option<String>,
}

struct Lettre {
    id: Uuid,
    compte: Uuid,
    essais: i16,
    envois: i16,
    role: String,
    courriel: String,
}

pub(crate) fn empreinte_lettre(etab: Uuid, propre: &str) -> String {
    hash_token(&format!("lettre:{etab}:{propre}"))
}

fn empreinte_seance(id: Uuid, code: &str) -> String {
    hash_token(&format!("seance:{id}:{code}"))
}

/// La lettre d'un code, verrouillée le temps de la décision. Inconnue, annulée, périmée ou déjà servie : même réponse.
async fn lettre_du_code(
    conn: &mut PgConnection,
    etab: Uuid,
    code: &str,
) -> Result<Lettre, EntDbError> {
    let propre = code_lettre_propre(code).ok_or(refus(INCONNU))?;
    let l: Option<(Uuid, Uuid, i16, i16, String, String)> = sqlx::query_as(&format!(
        "SELECT l.id, l.compte_id, l.essais, l.envois, m.role, u.email
           FROM mes_lettre_activation l JOIN ent_user u ON u.id = l.compte_id JOIN ent_membership m ON m.user_id = u.id
          WHERE l.etablissement_id = $1 AND l.code_empreinte = $2 AND l.annulee_le IS NULL AND l.expire_le > now() AND {}
          FOR UPDATE OF l",
        eligible()
    ))
    .bind(etab)
    .bind(empreinte_lettre(etab, &propre))
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    let (id, compte, essais, envois, role, courriel) = l.ok_or(refus(INCONNU))?;
    if essais >= ESSAIS_MAX {
        return Err(conflit(TROP));
    }
    Ok(Lettre {
        id,
        compte,
        essais,
        envois,
        role,
        courriel,
    })
}

async fn essai_rate(mut tx: TenantTx<'_>, etab: Uuid, lettre: Uuid) -> Result<(), EntDbError> {
    sqlx::query("UPDATE mes_lettre_activation SET essais = essais + 1 WHERE etablissement_id = $1 AND id = $2")
        .bind(etab)
        .bind(lettre)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
    tx.commit().await.map_err(db)
}

impl PgEnt {
    /// Ce qu'il reste à activer, classe par classe.
    pub async fn lettres_vue(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<LettresVue, EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ComptesActiverLot)
            .await?;
        let el = eligible();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let classes: Vec<(Uuid, String, i64, i64)> = sqlx::query_as(&format!(
            "WITH x AS ({PAR_CLASSE}), c AS ({CLASSES})
             SELECT c.id, c.libelle, count(DISTINCT u.id) FILTER (WHERE x.public = 'eleves'),
                    count(DISTINCT u.id) FILTER (WHERE x.public = 'familles')
               FROM c JOIN x ON x.classe_id = c.id JOIN ent_user u ON u.id = x.compte_id JOIN ent_membership m ON m.user_id = u.id
              WHERE m.etablissement_id = $1 AND {el} AND ($2 OR m.role IN ('parent', 'eleve')) GROUP BY c.id, c.libelle ORDER BY c.libelle, c.id"
        ))
        .bind(etab)
        .bind(Role::parse(role).is_some_and(|r| r.can_gerer_personnels()))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let personnels = if Role::parse(role).is_some_and(|r| r.can_gerer_personnels()) {
            let n: i64 = sqlx::query_scalar(&format!(
                "SELECT count(*) FROM ent_membership m JOIN ent_user u ON u.id = m.user_id WHERE m.etablissement_id = $1 AND {el} AND m.role NOT IN ('parent', 'eleve')"
            ))
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            Some(n)
        } else {
            None
        };
        Ok(LettresVue {
            classes: classes
                .into_iter()
                .map(|(classe_id, libelle, eleves, familles)| ClasseLettres {
                    classe_id,
                    libelle,
                    eleves,
                    familles,
                })
                .collect(),
            personnels,
        })
    }

    async fn lettres_destinataires(
        &self,
        etab: Uuid,
        role: &str,
        b: &ImprimerLettres,
    ) -> Result<Vec<Destinataire>, EntDbError> {
        let gere_personnels = Role::parse(role).is_some_and(|r| r.can_gerer_personnels());
        let el = eligible();
        // Les comptes sans lettre valable d'abord : au-delà du plafond, une seconde impression donne la suite.
        let ordre = "(EXISTS (SELECT 1 FROM mes_lettre_activation l WHERE l.etablissement_id = $1 AND l.compte_id = u.id
                          AND l.annulee_le IS NULL AND l.expire_le > now()))";
        type L = (Uuid, String, String, String, Option<Uuid>, Option<String>);
        const NOM: &str = "coalesce(nullif(btrim(u.display_name), ''), u.email)";
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<L> = if let Some(compte) = b.compte_id {
            sqlx::query_as(&format!(
                "SELECT u.id, {NOM}, u.email, m.role,
                        (SELECT ec.eleve_id FROM ent_eleve_compte ec WHERE ec.etablissement_id = $1 AND ec.user_id = u.id LIMIT 1), NULL::text
                   FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
                  WHERE {el} AND u.id = $2 AND ($3 OR m.role IN ('parent', 'eleve'))"
            ))
            .bind(etab)
            .bind(compte)
            .bind(gere_personnels)
            .fetch_all(&mut *tx)
            .await
        } else if b.public == "personnels" {
            if !gere_personnels {
                return Err(EntDbError::Forbidden);
            }
            sqlx::query_as(&format!(
                "SELECT u.id, {NOM}, u.email, m.role, NULL::uuid, NULL::text FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
                  WHERE m.etablissement_id = $1 AND {el} AND m.role NOT IN ('parent', 'eleve') ORDER BY {ordre}, 2, u.id LIMIT $2"
            ))
            .bind(etab)
            .bind(LETTRES_MAX)
            .fetch_all(&mut *tx)
            .await
        } else if ["familles", "eleves"].contains(&b.public.as_str()) {
            let classe = b.classe_id.ok_or(refus("choisissez une classe"))?;
            sqlx::query_as(&format!(
                "SELECT DISTINCT ON (g, tri, u.id) u.id, {NOM}, u.email, m.role, x.eleve_id,
                        CASE WHEN x.public = 'familles' THEN e.prenom || ' ' || e.nom || ', ' || c.libelle ELSE c.libelle END,
                        {ordre} AS g, e.nom || ' ' || e.prenom AS tri
                   FROM ({PAR_CLASSE}) x JOIN ({CLASSES}) c ON c.id = x.classe_id
                   JOIN ent_eleve e ON e.etablissement_id = $1 AND e.id = x.eleve_id
                   JOIN ent_user u ON u.id = x.compte_id JOIN ent_membership m ON m.user_id = u.id
                  WHERE {el} AND x.classe_id = $2 AND x.public = $3 AND ($5 OR m.role IN ('parent', 'eleve')) ORDER BY g, tri, u.id LIMIT $4"
            ))
            .bind(etab)
            .bind(classe)
            .bind(&b.public)
            .bind(LETTRES_MAX)
            .bind(gere_personnels)
            .fetch_all(&mut *tx)
            .await
        } else {
            return Err(refus("dites à qui vont les lettres"));
        }
        .map_err(db)?;
        let mut vus = std::collections::HashSet::new();
        // Deux enfants dans la classe : une seule lettre pour le parent.
        Ok(lignes
            .into_iter()
            .filter(|l| vus.insert(l.0))
            .map(
                |(compte, nom, courriel, profil, eleve, remise)| Destinataire {
                    compte,
                    nom,
                    courriel,
                    profil,
                    eleve,
                    remise,
                },
            )
            .collect())
    }

    /// Imprime les lettres (PDF, une page par compte). Chaque impression crée de nouveaux codes : les lettres précédentes des mêmes
    /// comptes ne servent plus. Un élève que l'agent ne peut pas voir n'y figure pas.
    pub async fn lettres_imprimer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        b: &ImprimerLettres,
        url: &str,
    ) -> Result<(Vec<u8>, usize), EntDbError> {
        self.exiger_action_etab(etab, acteur, role, Action::ComptesActiverLot)
            .await?;
        if url.trim().is_empty() {
            return Err(EntDbError::EnvoiImpossible);
        }
        let mut choisis = Vec::new();
        for d in self.lettres_destinataires(etab, role, b).await? {
            let visible = match d.eleve {
                None => true,
                Some(e) => match self.exiger_eleve_visible(etab, acteur, role, e).await {
                    Ok(()) => true,
                    Err(EntDbError::Domain(_) | EntDbError::Forbidden) => false,
                    Err(e) => return Err(e),
                },
            };
            if visible {
                choisis.push(d);
            }
        }
        if choisis.is_empty() {
            return Err(conflit(
                "aucun compte à activer : tout le monde l'est déjà, ou aucun compte n'est ouvert",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let nom_etab: String = sqlx::query_scalar("SELECT coalesce((SELECT nom FROM ent_etablissement WHERE id = $1), 'Votre établissement')")
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        let jours = match crate::portes::reglage(&mut tx, etab)
            .await?
            .invitations_jours
        {
            0 => 60,
            j => i64::from(j),
        };
        let expire_le = Utc::now() + Duration::days(jours);
        let jusqu_au: String =
            sqlx::query_scalar("SELECT to_char(ent_aujourdhui_etab($1, $2), 'DD/MM/YYYY')")
                .bind(etab)
                .bind(expire_le)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
        let mut pages = Vec::with_capacity(choisis.len());
        for d in choisis {
            let code = crate::comptes_securite::nouveau_code();
            let propre = code_lettre_propre(&code).ok_or(DomainError::NotFound)?;
            sqlx::query(
                "UPDATE mes_lettre_activation SET annulee_le = now()
                  WHERE etablissement_id = $1 AND compte_id = $2 AND annulee_le IS NULL",
            )
            .bind(etab)
            .bind(d.compte)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO mes_lettre_activation (id, etablissement_id, compte_id, code_empreinte, emise_par, expire_le)
                 VALUES ($1,$2,$3,$4,$5,$6)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(d.compte)
            .bind(empreinte_lettre(etab, &propre))
            .bind(acteur)
            .bind(expire_le)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            // Une lettre vaut une invitation : elle rouvre un compte fermé et repousse sa fermeture. Pas de relance : la date de la
            // première invitation ne change pas, une personne jamais invitée par courriel n'en reçoit donc aucune.
            sqlx::query("UPDATE ent_user SET derniere_invitation_le = greatest(coalesce(derniere_invitation_le, now()), now()) WHERE id = $1")
                .bind(d.compte)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            pages.push((d, code));
        }
        let n = pages.len();
        journal_mes(
            &mut tx,
            etab,
            Some(acteur),
            "compte",
            &format!("{n} lettre(s) d'activation imprimée(s)"),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        self.audit_compte(
            etab,
            acteur,
            role,
            "activation_lettres",
            "Lettres d'activation imprimées",
            serde_json::json!({ "nombre": n }),
        )
        .await;
        let base = url.trim_end_matches('/');
        Ok((lettres_pdf(&nom_etab, etab, base, &jusqu_au, &pages)?, n))
    }

    /// Étape publique 1 : la personne a recopié le code de sa lettre. Avec le code de la séance en classe, elle choisit tout de suite son
    /// mot de passe ; sinon un code part vers une coordonnée qu'elle a déjà confirmée, à défaut l'adresse de son compte.
    pub async fn lettre_saisir(
        &self,
        etab: Uuid,
        b: &SaisirLettre,
    ) -> Result<SuiteLettre, EntDbError> {
        let ouverture = self.ouverture(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = lettre_du_code(&mut tx, etab, &b.code).await?;
        if !Role::parse(&l.role).is_some_and(|r| ouverture.admet(r)) {
            return Err(conflit("l'ENT n'est pas encore ouvert : gardez votre lettre, l'établissement vous préviendra"));
        }
        // RF-01 : adresse changée par un tiers il y a moins de trois jours.
        if self.email_change.est_gele(l.compte).await? {
            return Err(refus(INCONNU));
        }
        if let Some(saisi) = b.seance.as_deref().filter(|s| !s.trim().is_empty()) {
            let ouvertes: Vec<(Uuid, String)> = sqlx::query_as(
                "SELECT s.id, s.code_empreinte FROM mes_seance_activation s
                  WHERE s.etablissement_id = $1 AND s.fermee_le IS NULL AND s.expire_le > now()
                    AND EXISTS (SELECT 1 FROM ent_affectation a JOIN ent_eleve_compte ec
                                    ON ec.etablissement_id = a.etablissement_id AND ec.eleve_id = a.eleve_id
                                 WHERE a.etablissement_id = $1 AND a.classe_id = s.classe_id AND ec.user_id = $2
                                   AND (a.date_fin IS NULL OR a.date_fin >= ent_aujourdhui_etab($1)))",
            )
            .bind(etab)
            .bind(l.compte)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let trouvee = code_six_chiffres(saisi).and_then(|c| {
                ouvertes
                    .into_iter()
                    .find(|(id, e)| *e == empreinte_seance(*id, &c))
                    .map(|x| x.0)
            });
            let Some(seance) = trouvee else {
                essai_rate(tx, etab, l.id).await?;
                return Err(refus(
                    "le code de la classe n'est pas le bon, ou la séance est terminée",
                ));
            };
            return self.lettre_accepter(tx, etab, &l, Some(seance)).await;
        }
        if l.envois >= ENVOIS_MAX {
            return Err(conflit(TROP));
        }
        let verifiees: Vec<(String, String)> = sqlx::query_as(
            "SELECT DISTINCT ON (c.type) c.type, c.valeur FROM ent_personne p
               JOIN ent_personne_coordonnee c ON c.etablissement_id = p.etablissement_id AND c.personne_id = p.id
              WHERE p.etablissement_id = $1 AND p.user_id = $2 AND c.au IS NULL AND c.verifiee_le IS NOT NULL
                AND c.verification_voie IN ('code_email', 'code_sms') AND c.type IN ('email', 'mobile')
              ORDER BY c.type, c.principal DESC, c.verifiee_le DESC",
        )
        .bind(etab)
        .bind(l.compte)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let de = |t: &str| verifiees.iter().find(|v| v.0 == t).map(|v| v.1.clone());
        let mobile = de("mobile").filter(|_| self.sms().is_ready());
        let courriel = de("email").unwrap_or_else(|| l.courriel.clone());
        let code = generer_code_numerique();
        sqlx::query(
            "UPDATE mes_lettre_activation SET confirmation_empreinte = $3, confirmation_expire_le = now() + make_interval(mins => $4), envois = envois + 1
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(l.id)
        .bind(empreinte_code(l.id, &code))
        .bind(CONFIRMATION_MINUTES as i32)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // L'envoi est compté avant de partir : une panne ne permet pas d'en demander sans fin.
        tx.commit().await.map_err(db)?;
        let mut parti = None;
        if let Some(to) = mobile {
            let masque = masquer_telephone(&to);
            let body = format!("ScolIA : votre code d'activation est {code} (valable {CONFIRMATION_MINUTES} min). Ne le donnez à personne.");
            let r = self.sms().send(OutgoingSms { to, body }).await;
            parti = matches!(r, Ok(ref r) if self.sms_envoi_reussi(r)).then_some(masque);
        }
        // Pas de mobile, ou SMS en panne : le même code part par courriel.
        if parti.is_none() {
            let masque = masquer_email(&courriel);
            let r = self
                .mailer()
                .send(OutgoingMail {
                    to: courriel,
                    subject: "Votre code d'activation ENT".into(),
                    body_text: format!(
                        "Bonjour,\n\nVous activez votre compte ENT avec la lettre de l'établissement. Votre code : {code}\n\
Il est valable {CONFIRMATION_MINUTES} minutes. Ne le donnez à personne, même au téléphone.\n\n\
Si ce n'est pas vous, prévenez l'établissement : quelqu'un a votre lettre.\n"
                    ),
                    attachments: vec![],
                })
                .await;
            parti = matches!(r, Ok(ref r) if self.envoi_reussi(r)).then_some(masque);
        }
        let Some(envoye_a) = parti else {
            tracing::warn!("lettre d'activation : code de confirmation non envoyé");
            return Err(EntDbError::EnvoiImpossible);
        };
        Ok(SuiteLettre {
            envoye_a: Some(envoye_a),
            jeton: None,
        })
    }

    /// Étape publique 2 : le code reçu ouvre le choix du mot de passe.
    pub async fn lettre_confirmer(
        &self,
        etab: Uuid,
        b: &ConfirmerLettre,
    ) -> Result<SuiteLettre, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = lettre_du_code(&mut tx, etab, &b.code).await?;
        let attendue: Option<String> = sqlx::query_scalar(
            "SELECT confirmation_empreinte FROM mes_lettre_activation
              WHERE etablissement_id = $1 AND id = $2 AND confirmation_expire_le > now()",
        )
        .bind(etab)
        .bind(l.id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .flatten();
        let Some(attendue) = attendue else {
            return Err(refus("ce code a expiré : demandez-en un nouveau"));
        };
        if !code_six_chiffres(&b.confirmation).is_some_and(|c| empreinte_code(l.id, &c) == attendue)
        {
            essai_rate(tx, etab, l.id).await?;
            return Err(if l.essais + 1 >= ESSAIS_MAX {
                conflit(TROP)
            } else {
                refus("ce n'est pas le code envoyé")
            });
        }
        if self.email_change.est_gele(l.compte).await? {
            return Err(refus(INCONNU));
        }
        self.lettre_accepter(tx, etab, &l, None).await
    }

    /// Les deux preuves sont réunies : jeton de choix du mot de passe, quinze minutes, une fois. La lettre reste valable tant que le
    /// compte n'est pas activé : qui ferme la page trop tôt recommence avec un nouveau code.
    async fn lettre_accepter(
        &self,
        mut tx: TenantTx<'_>,
        etab: Uuid,
        l: &Lettre,
        seance: Option<Uuid>,
    ) -> Result<SuiteLettre, EntDbError> {
        sqlx::query(
            "UPDATE mes_lettre_activation SET utilisee_le = now(), seance_id = coalesce($3, seance_id), confirmation_empreinte = NULL,
                    confirmation_expire_le = NULL WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(l.id)
        .bind(seance)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let (brut, empreinte) = generate_reset_token();
        self.auth
            .create_password_reset(
                l.compte,
                &empreinte,
                Utc::now() + Duration::minutes(JETON_MINUTES),
            )
            .await?;
        let par = if seance.is_some() {
            "séance en classe"
        } else {
            "code de confirmation"
        };
        self.audit_acces(
            etab,
            Some(l.compte),
            &l.courriel,
            &l.role,
            "activation_lettre",
            &format!("Lettre d'activation acceptée ({par})"),
        )
        .await;
        Ok(SuiteLettre {
            envoye_a: None,
            jeton: Some(brut),
        })
    }

    // ── Séance en classe ─────────────────────────────────────────────────────────────────────────────────────────────

    /// Classes où l'acteur peut ouvrir une séance : toutes pour qui active les comptes, les siennes pour le professeur principal.
    pub async fn seances_activation(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<ClasseSeance>, EntDbError> {
        let toutes = self
            .a_action_etablissement(etab, acteur, role, Action::ComptesActiverLot)
            .await?;
        let el = eligible();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type L = (Uuid, String, i64, Option<Uuid>, Option<DateTime<Utc>>, i64);
        let l: Vec<L> = sqlx::query_as(&format!(
            "WITH x AS ({PAR_CLASSE}), c AS ({CLASSES})
             SELECT c.id, c.libelle,
                    (SELECT count(DISTINCT u.id) FROM x JOIN ent_user u ON u.id = x.compte_id JOIN ent_membership m ON m.user_id = u.id
                      WHERE x.classe_id = c.id AND x.public = 'eleves' AND {el}),
                    s.id, s.expire_le,
                    (SELECT count(*) FROM mes_lettre_activation l JOIN ent_user u ON u.id = l.compte_id
                      WHERE l.etablissement_id = $1 AND l.seance_id = s.id AND NOT u.activation_attendue)
               FROM c LEFT JOIN LATERAL (SELECT id, expire_le FROM mes_seance_activation
                                          WHERE etablissement_id = $1 AND classe_id = c.id AND fermee_le IS NULL AND expire_le > now()
                                          ORDER BY ouverte_le DESC LIMIT 1) s ON true
              WHERE $2 OR EXISTS (SELECT 1 FROM ent_service_enseignement se WHERE se.etablissement_id = $1 AND se.prof_user_id = $3
                                     AND se.classe_id = c.id AND se.professeur_principal AND se.annee_id = c.annee_id)
              ORDER BY c.libelle, c.id"
        ))
        .bind(etab)
        .bind(toutes)
        .bind(acteur)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        if !toutes && l.is_empty() {
            return Err(EntDbError::Forbidden);
        }
        Ok(l.into_iter()
            .map(
                |(classe_id, libelle, a_activer, id, expire_le, actives)| ClasseSeance {
                    classe_id,
                    libelle,
                    a_activer,
                    seance: id.zip(expire_le).map(|(id, expire_le)| SeanceEnCours {
                        id,
                        expire_le,
                        actives,
                    }),
                },
            )
            .collect())
    }

    async fn exiger_seance_classe(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: Uuid,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::ComptesActiverLot)
            .await?
            || self.eva_est_pp(etab, acteur, classe).await?
        {
            return Ok(());
        }
        Err(EntDbError::Forbidden)
    }

    /// Ouvre une séance de vingt minutes ; la précédente de la classe se ferme. Le code n'est montré qu'ici.
    pub async fn seance_activation_ouvrir(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe: Uuid,
    ) -> Result<SeanceOuverte, EntDbError> {
        self.exiger_seance_classe(etab, acteur, role, classe)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let libelle: Option<String> = sqlx::query_scalar(&format!(
            "SELECT x.libelle FROM ({CLASSES}) x WHERE x.id = $2"
        ))
        .bind(etab)
        .bind(classe)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let libelle = libelle.ok_or(DomainError::NotFound)?;
        sqlx::query("UPDATE mes_seance_activation SET fermee_le = now() WHERE etablissement_id = $1 AND classe_id = $2 AND fermee_le IS NULL")
            .bind(etab)
            .bind(classe)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let (id, code) = (Uuid::new_v4(), generer_code_numerique());
        let expire_le: DateTime<Utc> = sqlx::query_scalar(
            "INSERT INTO mes_seance_activation (id, etablissement_id, classe_id, code_empreinte, ouverte_par, expire_le)
             VALUES ($1,$2,$3,$4,$5, now() + make_interval(mins => $6)) RETURNING expire_le",
        )
        .bind(id)
        .bind(etab)
        .bind(classe)
        .bind(empreinte_seance(id, &code))
        .bind(acteur)
        .bind(SEANCE_MINUTES as i32)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        journal_mes(
            &mut tx,
            etab,
            Some(acteur),
            "compte",
            &format!("Séance d'activation ouverte en {libelle}"),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(SeanceOuverte {
            id,
            code,
            expire_le,
        })
    }

    pub async fn seance_activation_fermer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let classe: Option<Uuid> = sqlx::query_scalar(
            "SELECT classe_id FROM mes_seance_activation WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.exiger_seance_classe(etab, acteur, role, classe.ok_or(DomainError::NotFound)?)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query("UPDATE mes_seance_activation SET fermee_le = now() WHERE etablissement_id = $1 AND id = $2 AND fermee_le IS NULL")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)
    }
}

fn lettres_pdf(
    etab: &str,
    id: Uuid,
    base: &str,
    jusqu_au: &str,
    pages: &[(Destinataire, String)],
) -> Result<Vec<u8>, EntDbError> {
    let mut d = Document::new(Meta {
        titre: "Lettres d'activation".into(),
        auteur: etab.into(),
        creation: None,
    })
    .avec_pied("Lettre personnelle. À remettre en main propre ou sous pli fermé.");
    for (i, (p, code)) in pages.iter().enumerate() {
        if i > 0 {
            d.saut_de_page();
        }
        d.titre(etab);
        d.ligne_droite(&p.nom, p.remise.as_deref().unwrap_or(""), true);
        d.espace(8.0);
        d.sous_titre("Activez votre compte ENT");
        d.paragraphe(match p.profil.as_str() {
            "parent" => "L'ENT de l'établissement vous donne les absences, les notes, les devoirs et les messages de votre enfant. Votre compte est prêt ; il reste à l'activer.",
            "eleve" => "L'ENT de l'établissement te donne ton emploi du temps, tes devoirs et tes notes. Ton compte est prêt ; il reste à l'activer.",
            _ => "L'ENT de l'établissement remplace nos anciens outils. Votre compte est prêt ; il reste à l'activer.",
        });
        d.espace(8.0);
        d.paragraphe(&format!(
            "1. Photographiez ce code avec un téléphone, ou ouvrez {base}/web/activer"
        ));
        d.espace(4.0);
        d.qr(
            &format!("{base}/web/activer?e={id}#{code}"),
            120.0,
            Align::Gauche,
        )
        .map_err(|_| conflit("l'adresse de l'ENT est trop longue pour un code à photographier"))?;
        d.espace(4.0);
        d.paragraphe("2. Vérifiez ou recopiez votre code personnel :");
        d.sous_titre(code);
        d.paragraphe(if p.profil == "eleve" {
            "3. En classe, ajoute le code écrit au tableau. Sinon, un code t'est envoyé : recopie-le."
        } else {
            "3. Un second code vous est envoyé par SMS ou par courriel : recopiez-le."
        });
        d.paragraphe("4. Choisissez un mot de passe. C'est fini.");
        d.espace(8.0);
        d.paragraphe(&format!(
            "Adresse de connexion : {}. Lettre valable jusqu'au {jusqu_au}.",
            masquer_email(&p.courriel)
        ));
        d.filet();
        d.sous_titre("Reconnaître un vrai message");
        d.paragraphe(&format!(
            "L'établissement ne vous demandera jamais votre mot de passe ni un de ces codes, ni par message ni par téléphone. L'adresse de l'ENT commence toujours par {base}. Au moindre doute, appelez l'établissement."
        ));
        d.paragraphe("Pas de téléphone, une adresse qui a changé ? Passez au secrétariat avec une pièce d'identité : le compte s'active sur place.");
    }
    Ok(d.octets())
}
