//! Socle 39 (stages), lot ST1 (c) : **validation de la préconvention**, convention PDF et **signatures**
//! (`docs/socles/39_STAGES.md` §12, §13.1). Tout s'appuie sur le socle 7 : le document est émis et numéroté par son
//! registre, le circuit porte la preuve ; ce module n'ajoute que le lien avec le dossier.
//!
//! * **Signer sans compte** : élève, responsables, organisme et tuteur reçoivent un **lien personnel** et confirment par
//!   un code envoyé à la même adresse (SMS à défaut d'adresse quand un envoi existe).
//! * **L'établissement** signe **connecté avec sa passkey** (ou sur papier) : aucun lien ne l'engage.
//! * **Papier** : un scan signé vaut pour les signataires cochés ; l'agent qui l'enregistre en atteste.
//! * **L'établissement signe en dernier** (réglage `etablissement_signe_en_dernier`) : son invitation part quand les autres
//!   ont signé.
//! * Le dossier passe `a_valider` → `a_signer` → `signe`. Le renvoyer ou l'annuler ferme le circuit : les liens ne
//!   valent plus.

use base64::Engine;
use chrono::NaiveDate;
use ent_auth::Action;
use ent_auth::PublicKeyCredential;
use ent_mail::{MailAttachment, OutgoingMail};
use ent_types::stages::*;
use serde_json::json;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::documents::{DonneeRendu, CONVENTION_STAGE};
use crate::documents_repo::{
    journaliser as journaliser_document, publier, DemandeEmission, SujetDoc,
};
use crate::documents_signature::{ModeSignature, Ordre, RoleSignataire};
use crate::documents_signature_repo::{
    charger_circuit, clore_circuit, compte_du_signataire, jour_etab, masquer_nom_vide,
    titulaire_en_droit, DemandeCircuit, Externe, SignataireDemande,
};
use crate::documents_signature_signer::{
    contact_du_signataire, masquer_adresse, responsables_sortis, ContexteSignature, DecisionPapier,
    DefiPasskey, EnvoiCodeSignature, FutureEnvoi,
};
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::stage_repo::ecriture;
use crate::stages_abri::{abri_actif, message_urgence, refus_abri};
use crate::stages_st1::{evenement, fin, introuvable, personne_de, tenant};
use crate::stages_st1b::{charger, incrementer, journaliser, verrouiller};

type R<T> = Result<T, EntDbError>;

const EV_CONVENTION: &str = "stages.convention_emise";
const EV_SIGNEE: &str = "stages.convention_signee";
/// Délai laissé pour signer, au lancement comme à chaque renvoi d'un lien échu.
const DELAI_SIGNATURE_JOURS: i64 = 21;
const PAPIER_MAX_BASE64: usize = 21 * 1024 * 1024;

fn refus(nature: RefusMetier, message: &'static str) -> EntDbError {
    EntDbError::Refus(nature, message)
}

fn jour_fr(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

fn heures(m: u16) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}

fn plages(v: &[PlageStageDto]) -> String {
    v.iter()
        .map(|p| format!("{} - {}", heures(p.debut_min), heures(p.fin_min)))
        .collect::<Vec<_>>()
        .join(", ")
}

fn decoder(fichier_base64: &str) -> R<Vec<u8>> {
    if fichier_base64.len() > PAPIER_MAX_BASE64 {
        return Err(refus(
            RefusMetier::Invalide,
            "fichier trop volumineux (15 Mio au plus)",
        ));
    }
    base64::engine::general_purpose::STANDARD
        .decode(fichier_base64.trim())
        .map_err(|_| refus(RefusMetier::Invalide, "fichier illisible"))
}

/// Envoi des codes : courriel, ou SMS pour un signataire qui n'a qu'un mobile.
pub(crate) struct PortCourriel<'a>(pub(crate) &'a PgEnt);

impl EnvoiCodeSignature for PortCourriel<'_> {
    fn envoyer<'a>(&'a self, destinataire: &'a str, texte: &'a str) -> FutureEnvoi<'a> {
        Box::pin(async move {
            if !destinataire.contains('@') {
                let envoi = self
                    .0
                    .sms()
                    .send(ent_sms::OutgoingSms {
                        to: destinataire.to_string(),
                        body: texte.to_string(),
                    })
                    .await;
                return match envoi {
                    Ok(r)
                        if !matches!(
                            r.status,
                            ent_sms::SmsSendStatus::Sent | ent_sms::SmsSendStatus::DryRun
                        ) =>
                    {
                        Err("SMS non envoyé".into())
                    }
                    Ok(_) => Ok(()),
                    Err(_) => Err("SMS non envoyé".into()),
                };
            }
            if self
                .0
                .courriel(
                    destinataire,
                    "Votre code de signature",
                    texte.to_string(),
                    vec![],
                )
                .await
            {
                Ok(())
            } else {
                Err("courriel non envoyé".into())
            }
        })
    }
}

struct ConventionLigne {
    id: Uuid,
    document_id: Uuid,
    circuit_id: Uuid,
    etat: String,
}

async fn convention_active(
    conn: &mut PgConnection,
    etab: Uuid,
    stage_id: Uuid,
) -> R<Option<ConventionLigne>> {
    let r = sqlx::query(
        "SELECT id, document_id, circuit_id, etat FROM ent_stage_convention
          WHERE etablissement_id = $1 AND stage_id = $2 AND etat <> 'annulee'",
    )
    .bind(etab)
    .bind(stage_id)
    .fetch_optional(conn)
    .await
    .map_err(ecriture)?;
    Ok(r.map(|l| ConventionLigne {
        id: l.get("id"),
        document_id: l.get("document_id"),
        circuit_id: l.get("circuit_id"),
        etat: l.get("etat"),
    }))
}

/// Ferme la convention en vigueur (renvoi à corriger, annulation du dossier) : liens et signatures en attente tombent.
pub(crate) async fn annuler_convention_tx(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    stage_id: Uuid,
    eleve_id: Uuid,
    motif: &str,
) -> R<()> {
    let Some(c) = convention_active(conn, a.etablissement_id, stage_id).await? else {
        return Ok(());
    };
    let circuit = charger_circuit(conn, a.etablissement_id, c.circuit_id, true).await?;
    if circuit.etat == "ouvert" {
        clore_circuit(conn, a, &circuit, "annule", motif, Some(eleve_id)).await?;
    }
    sqlx::query(
        "UPDATE ent_stage_convention SET etat = 'annulee' WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(a.etablissement_id)
    .bind(c.id)
    .execute(&mut *conn)
    .await
    .map_err(ecriture)?;
    // Le document ne doit pas rester « émis » : une convention annulée ne fait plus foi.
    let motif: String = format!("convention annulée : {motif}")
        .chars()
        .take(500)
        .collect();
    let version: Option<(i32,)> = sqlx::query_as(
        "UPDATE ent_doc_document SET etat = 'annule', annule_le = now(), annule_par = $3, annule_motif = $4, maj_le = now()
          WHERE etablissement_id = $1 AND id = $2 AND etat = 'emis' RETURNING version_courante",
    )
    .bind(a.etablissement_id)
    .bind(c.document_id)
    .bind(a.user_id)
    .bind(&motif)
    .fetch_optional(&mut *conn)
    .await
    .map_err(ecriture)?;
    let Some((version,)) = version else {
        return Ok(());
    };
    sqlx::query(
        "UPDATE ent_doc_mise_a_disposition SET retiree_le = now(), retrait_motif = 'document annulé'
          WHERE etablissement_id = $1 AND document_id = $2 AND retiree_le IS NULL",
    )
    .bind(a.etablissement_id)
    .bind(c.document_id)
    .execute(&mut *conn)
    .await
    .map_err(ecriture)?;
    journaliser_document(
        conn,
        a,
        Some(c.document_id),
        Some(version),
        "annule",
        (Some("emis"), Some("annule")),
        Some(CONVENTION_STAGE.code),
        Some(&motif),
    )
    .await?;
    publier(
        conn,
        a,
        "documents.annule",
        c.document_id,
        Some(eleve_id),
        json!({ "nature": CONVENTION_STAGE.code }),
    )
    .await?;
    Ok(())
}

struct Destinataire {
    id: Uuid,
    role: String,
    libelle: String,
    nom: String,
    etat: String,
    requis: bool,
}

async fn signataires(
    conn: &mut PgConnection,
    etab: Uuid,
    circuit_id: Uuid,
) -> R<Vec<Destinataire>> {
    let (eleve, nature): (Option<Uuid>, String) = sqlx::query_as(
        "SELECT d.eleve_id, c.nature_code FROM ent_doc_circuit c
           JOIN ent_doc_document d ON d.etablissement_id = c.etablissement_id AND d.id = c.document_id
          WHERE c.etablissement_id = $1 AND c.id = $2",
    )
    .bind(etab)
    .bind(circuit_id)
    .fetch_one(&mut *conn)
    .await
    .map_err(ecriture)?;
    let jour = jour_etab(conn, etab).await?;
    let sortis = match eleve {
        Some(e) => responsables_sortis(conn, etab, e, jour, &nature).await?,
        None => false,
    };
    let lignes = sqlx::query(
        "SELECT s.id, s.role, s.libelle_role, s.etat, s.requis,
                COALESCE(s.externe_nom,
                         (SELECT trim(concat_ws(' ', p.prenom, p.nom)) FROM ent_personne p
                           WHERE p.etablissement_id = s.etablissement_id AND p.id = s.personne_id),
                         (SELECT trim(concat_ws(' ', el.prenom, el.nom)) FROM ent_eleve el
                           WHERE el.etablissement_id = s.etablissement_id AND el.id = s.eleve_id),
                         (SELECT trim(concat_ws(' ', p.prenom, p.nom)) FROM ent_agent ag
                            JOIN ent_personne p ON p.etablissement_id = ag.etablissement_id AND p.id = ag.personne_id
                           WHERE ag.etablissement_id = s.etablissement_id AND ag.id = s.agent_id), '') AS nom
           FROM ent_doc_signataire s
          WHERE s.etablissement_id = $1 AND s.circuit_id = $2 AND s.etat <> 'remplace'
          ORDER BY s.rang",
    )
    .bind(etab)
    .bind(circuit_id)
    .fetch_all(conn)
    .await
    .map_err(ecriture)?;
    Ok(lignes
        .into_iter()
        .map(|l| Destinataire {
            id: l.get("id"),
            role: l.get("role"),
            libelle: l.get("libelle_role"),
            nom: masquer_nom_vide(l.get("nom")),
            etat: l.get("etat"),
            // Élève devenu majeur : la signature de ses responsables n'est plus attendue.
            requis: l.get::<bool, _>("requis")
                && !(sortis && l.get::<String, _>("role") == "titulaire"),
        })
        .collect())
}

fn contact_masque(c: &str) -> String {
    if c.contains('@') {
        masquer_adresse(c)
    } else {
        format!(
            "mobile •••{}",
            c.chars()
                .rev()
                .take(2)
                .collect::<String>()
                .chars()
                .rev()
                .collect::<String>()
        )
    }
}

/// Le signataire est-il encore partie à la convention, et un responsable l'est-il toujours de l'élève aujourd'hui ?
/// Relu avant toute lecture par lien et avant tout envoi.
async fn encore_en_droit(
    conn: &mut sqlx::PgConnection,
    etab: Uuid,
    signataire_id: Uuid,
) -> R<bool> {
    let r: Option<(String, String, Option<Uuid>, Option<Uuid>, String)> = sqlx::query_as(
        "SELECT s.etat, s.role, s.personne_id, d.eleve_id, c.nature_code
           FROM ent_doc_signataire s
           JOIN ent_doc_circuit c ON c.etablissement_id = s.etablissement_id AND c.id = s.circuit_id
           JOIN ent_doc_document d ON d.etablissement_id = c.etablissement_id AND d.id = c.document_id
          WHERE s.etablissement_id = $1 AND s.id = $2",
    )
    .bind(etab)
    .bind(signataire_id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(ecriture)?;
    let Some((etat, role, personne, eleve, nature)) = r else {
        return Ok(false);
    };
    if matches!(etat.as_str(), "retire" | "remplace") {
        return Ok(false);
    }
    if role == "externe" {
        // Un tuteur ou représentant désactivé au carnet perd son lien.
        let (actif,): (bool,) = sqlx::query_as(
            "SELECT COALESCE(bool_or(k.actif), true)
               FROM ent_doc_signataire s
               JOIN ent_stage_convention v ON v.etablissement_id = s.etablissement_id AND v.circuit_id = s.circuit_id
               JOIN ent_stage st ON st.etablissement_id = v.etablissement_id AND st.id = v.stage_id
               JOIN ent_entreprise_contact k ON k.etablissement_id = st.etablissement_id
                AND k.id IN (st.tuteur_contact_id, st.signataire_contact_id)
                AND trim(concat_ws(' ', k.prenom, k.nom)) = s.externe_nom
              WHERE s.etablissement_id = $1 AND s.id = $2",
        )
        .bind(etab)
        .bind(signataire_id)
        .fetch_one(&mut *conn)
        .await
        .map_err(ecriture)?;
        return Ok(actif);
    }
    if role != "titulaire" {
        return Ok(true);
    }
    let (Some(pe), Some(el)) = (personne, eleve) else {
        return Ok(false);
    };
    let jour = jour_etab(conn, etab).await?;
    titulaire_en_droit(conn, etab, pe, el, jour, &nature).await
}

/// Un lien renvoyé doit s'ouvrir : s'il expire dans les deux jours, le circuit et les liens demandés repartent pour un délai
/// entier. Jamais raccourcis (garde de la base).
async fn prolonger_si_echu(
    conn: &mut PgConnection,
    etab: Uuid,
    circuit_id: Uuid,
    cibles: &[Uuid],
) -> R<()> {
    let echeance = jour_etab(conn, etab).await? + chrono::Duration::days(DELAI_SIGNATURE_JOURS);
    let n = sqlx::query(
        "UPDATE ent_doc_signataire SET lien_expire_le = GREATEST(lien_expire_le, ($4::date + 1)::timestamptz)
          WHERE etablissement_id = $1 AND circuit_id = $2 AND id = ANY($3) AND etat = 'invite'
            AND lien_expire_le < now() + interval '2 days'",
    )
    .bind(etab)
    .bind(circuit_id)
    .bind(cibles)
    .bind(echeance)
    .execute(&mut *conn)
    .await
    .map_err(ecriture)?
    .rows_affected();
    // L'établissement n'a pas de lien : son tour vient parfois après l'échéance.
    sqlx::query(
        "UPDATE ent_doc_circuit SET echeance = $3
          WHERE etablissement_id = $1 AND id = $2 AND etat = 'ouvert' AND echeance < $3
            AND ($4 OR echeance < $3 - 19)",
    )
    .bind(etab)
    .bind(circuit_id)
    .bind(echeance)
    .bind(n > 0)
    .execute(&mut *conn)
    .await
    .map_err(ecriture)?;
    Ok(())
}

/// Ceux qui n'ont pas encore signé et dont on attend la signature.
fn attendu(d: &Destinataire) -> bool {
    d.etat == "invite" && d.requis
}

impl PgEnt {
    pub(crate) async fn courriel(
        &self,
        a: &str,
        sujet: &str,
        texte: String,
        pieces: Vec<MailAttachment>,
    ) -> bool {
        if !self.mailer().is_ready() {
            tracing::warn!("stages : messagerie non configurée, courriel non envoyé");
            return false;
        }
        let envoi = self
            .mailer()
            .send(OutgoingMail {
                to: a.to_string(),
                subject: sujet.to_string(),
                body_text: texte,
                attachments: pieces,
            })
            .await;
        match envoi {
            Ok(r) => self.envoi_reussi(&r),
            Err(_) => false,
        }
    }

    async fn nom_etablissement_stage(&self, etab: Uuid) -> R<String> {
        self.nom_etablissement_document(etab).await
    }

    // ─────────────── Validation et émission ───────────────

    /// Les comptes de direction et délégataires qui peuvent signer pour l'établissement.
    pub async fn signataires_etablissement_stage_for_actor(
        &self,
        a: &Acteur<'_>,
    ) -> R<Vec<SignataireEtablissementDto>> {
        self.exiger_stage(
            a.etablissement_id,
            a.user_id,
            a.role,
            Action::StagesPreparer,
        )
        .await?;
        let mut tx = tenant(self.pool(), a.etablissement_id).await?;
        let l: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT ag.id, trim(concat_ws(' ', p.prenom, p.nom))
               FROM ent_agent ag
               JOIN ent_personne p ON p.etablissement_id = ag.etablissement_id AND p.id = ag.personne_id
               JOIN ent_membership m ON m.etablissement_id = p.etablissement_id AND m.user_id = p.user_id
              WHERE ag.etablissement_id = $1 AND m.role = 'direction' AND p.fusionnee_dans IS NULL
              GROUP BY ag.id, p.nom, p.prenom
              ORDER BY p.nom, p.prenom, ag.id",
        )
        .bind(a.etablissement_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        Ok(l.into_iter()
            .map(|(agent_id, nom)| SignataireEtablissementDto { agent_id, nom })
            .collect())
    }

    /// STG-190 à STG-200 : valide la préconvention, émet la convention, lance le circuit et envoie les liens.
    pub async fn valider_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage_id: Uuid,
        b: ValiderStageBody,
        ctx: &ContexteSignature<'_>,
        base_url: &str,
    ) -> R<EnvoisConventionDto> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        if base_url.trim().is_empty() {
            return Err(EntDbError::EnvoiImpossible);
        }
        let choix = self.signataires_etablissement_stage_for_actor(a).await?;
        let chef = match b.signataire_agent_id {
            Some(id) => choix.iter().find(|s| s.agent_id == id),
            None => choix.first(),
        }
        .ok_or_else(|| {
            refus(
                RefusMetier::Conflit,
                "aucun chef d'établissement : créez la fiche d'un compte de direction",
            )
        })?
        .clone();

        // Un double clic n'émet pas deux conventions : la seconde validation est refusée tant que la première dure.
        let mut garde = tenant(self.pool(), etab).await?;
        let (seul,): (bool,) = sqlx::query_as(
            "SELECT pg_try_advisory_xact_lock(hashtextextended('stage-valider:' || $1::text, 0))",
        )
        .bind(stage_id)
        .fetch_one(&mut *garde)
        .await
        .map_err(ecriture)?;
        if !seul {
            return Err(refus(
                RefusMetier::Conflit,
                "cette convention est déjà en cours de validation",
            ));
        }

        // Lecture du dossier sous verrou de version ; l'émission suit, puis l'état change en revérifiant la version.
        let mut tx = tenant(self.pool(), etab).await?;
        let courant = verrouiller(&mut tx, etab, stage_id, b.version).await?;
        if courant != "a_valider" {
            return Err(refus(
                RefusMetier::Conflit,
                "seul un dossier soumis à validation se valide",
            ));
        }
        let dossier = charger(&mut tx, etab, stage_id).await?;
        if !dossier.soumission_possible || dossier.controles.iter().any(|c| c.niveau == "bloquant")
        {
            return Err(refus(
                RefusMetier::Conflit,
                "le dossier ne respecte plus les conditions : renvoyez-le à corriger",
            ));
        }
        let (Some(du), Some(au), Some(entreprise)) =
            (dossier.du, dossier.au, dossier.entreprise_id)
        else {
            return Err(refus(RefusMetier::Conflit, "organisme ou dates absents"));
        };
        let org = sqlx::query(
            "SELECT raison_sociale, COALESCE(siret, '') AS siret, COALESCE(adresse, '') AS adresse FROM ent_entreprise
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(entreprise)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        let organisme: String = org.get("raison_sociale");
        let mut contacts: Vec<(Uuid, String, String)> = Vec::new();
        for id in [dossier.signataire_contact_id, dossier.tuteur_contact_id]
            .into_iter()
            .flatten()
        {
            if contacts.iter().any(|(i, ..)| *i == id) {
                continue;
            }
            let c: Option<(String, Option<String>, Option<String>)> = sqlx::query_as(
                "SELECT trim(concat_ws(' ', prenom, nom)), email, telephone FROM ent_entreprise_contact
                  WHERE etablissement_id = $1 AND id = $2 AND actif",
            )
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(ecriture)?;
            let (nom, email, tel) = c.ok_or_else(introuvable)?;
            let canal = email.or(tel).ok_or_else(|| {
                refus(RefusMetier::Conflit, "le tuteur et le signataire de l'organisme doivent avoir un e-mail ou un mobile")
            })?;
            contacts.push((id, nom, canal));
        }
        let site: Option<(String,)> = sqlx::query_as(
            "SELECT trim(concat_ws(', ', libelle, adresse_ligne1, concat_ws(' ', code_postal, commune)))
               FROM ent_entreprise_site WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(dossier.site_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let referent: Option<(String, Option<Uuid>)> = sqlx::query_as(
            "SELECT trim(concat_ws(' ', p.prenom, p.nom)),
                    (SELECT ag.id FROM ent_agent ag WHERE ag.etablissement_id = p.etablissement_id AND ag.personne_id = p.id
                      ORDER BY ag.id LIMIT 1)
               FROM ent_personne p WHERE p.etablissement_id = $1 AND p.id = $2",
        )
        .bind(etab)
        .bind(dossier.referent_personne_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (naissance,): (Option<NaiveDate>,) = sqlx::query_as(
            "SELECT date_naissance FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(dossier.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (observation, dispositif): (bool, String) = sqlx::query_as(
            "SELECT observation_seule, libelle FROM ref_stage_dispositif WHERE code = $1",
        )
        .bind(&dossier.dispositif_code)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        let params: Option<(Option<String>, Option<String>, bool)> = sqlx::query_as(
            "SELECT assureur_nom, assurance_contrat, etablissement_signe_en_dernier FROM ent_stage_parametre
              WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (assureur, contrat, chef_en_dernier) = params.unwrap_or((None, None, true));
        let deliberation: Option<(String, chrono::NaiveDate)> = sqlx::query_as(
            "SELECT deliberation_ref, deliberation_le FROM ent_stage_parametre
              WHERE etablissement_id = $1 AND deliberation_ref IS NOT NULL AND deliberation_le IS NOT NULL",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let jour = jour_etab(&mut tx, etab).await?;
        let reglement =
            crate::stages_reglementaire::lire_reglement(&mut tx, etab, stage_id).await?;
        tx.commit().await.map_err(|_| introuvable())?;

        let eleve = format!("{} {}", dossier.eleve_prenom, dossier.eleve_nom);
        let mut donnees: Vec<DonneeRendu> = Vec::new();
        let mut donnee = |cle: &str, valeur: String| {
            if !valeur.trim().is_empty() {
                // Les listes (horaires, activités, signataires) sont numérotées : une clé est unique par version.
                let cle = match cle {
                    "horaire" | "activite" | "signataire" => format!("{cle}.{:03}", donnees.len()),
                    _ => cle.to_string(),
                };
                donnees.push(DonneeRendu { cle, valeur });
            }
        };
        donnee("eleve.nom", eleve.clone());
        donnee(
            "eleve.naissance",
            naissance.map(jour_fr).unwrap_or_default(),
        );
        donnee("eleve.classe", dossier.classe.clone().unwrap_or_default());
        donnee("organisme.nom", organisme.clone());
        donnee("organisme.siret", org.get("siret"));
        donnee("organisme.adresse", org.get("adresse"));
        donnee("organisme.site", site.map(|s| s.0).unwrap_or_default());
        let nom_contact = |id: Option<Uuid>| {
            contacts
                .iter()
                .find(|(i, ..)| Some(*i) == id)
                .map(|c| c.1.clone())
        };
        let tuteur = nom_contact(dossier.tuteur_contact_id).unwrap_or_default();
        let representant =
            nom_contact(dossier.signataire_contact_id).unwrap_or_else(|| tuteur.clone());
        donnee("organisme.representant", representant.clone());
        donnee("organisme.tuteur", tuteur.clone());
        donnee("etablissement.signataire", chef.nom.clone());
        donnee(
            "etablissement.referent",
            referent.as_ref().map(|r| r.0.clone()).unwrap_or_default(),
        );
        donnee("stage.dispositif", dispositif);
        donnee(
            "stage.observation",
            if observation { "oui" } else { "non" }.to_string(),
        );
        donnee("stage.du", jour_fr(du));
        donnee("stage.au", jour_fr(au));
        const JOURS: [&str; 7] = [
            "Lundi", "Mardi", "Mercredi", "Jeudi", "Vendredi", "Samedi", "Dimanche",
        ];
        for j in &dossier.horaires.semaine_type {
            let nom = JOURS[usize::from(j.jour_semaine.clamp(1, 7)) - 1];
            donnee("horaire", format!("{nom}|{}", plages(&j.plages)));
        }
        for e in &dossier.horaires.exceptions {
            let p = if e.plages.is_empty() {
                "non travaillé".to_string()
            } else {
                plages(&e.plages)
            };
            donnee("horaire", format!("{}|{p}", jour_fr(e.jour)));
        }
        for activite in &dossier.activites {
            donnee("activite", activite.clone());
        }
        donnee(
            "assurance",
            format!(
                "{}, contrat {}",
                assureur.unwrap_or_default(),
                contrat.unwrap_or_default()
            ),
        );
        if let Some((reference, le)) = deliberation {
            donnee(
                "etablissement.deliberation",
                format!("délibération {reference} du {}", jour_fr(le)),
            );
        }
        if let Some(m) = reglement.gratification_horaire_centimes {
            donnee(
                "gratification",
                format!("{},{:02} € par heure de présence", m / 100, m % 100),
            );
        }
        if dossier.travaux_reglementes {
            donnee(
                "travaux.description",
                reglement
                    .travaux_description
                    .clone()
                    .unwrap_or_else(|| "non détaillés".to_string()),
            );
            donnee(
                "travaux.derogation",
                reglement
                    .derogation_organisme_le
                    .map(jour_fr)
                    .unwrap_or_default(),
            );
        }
        donnee(
            "signataire",
            format!("Le chef d'établissement|{}", chef.nom),
        );
        donnee(
            "signataire",
            format!("L'organisme d'accueil|{representant}"),
        );
        donnee("signataire", format!("L'élève|{eleve}"));
        donnee(
            "signataire",
            "Le responsable légal (élève mineur)|".to_string(),
        );
        donnee("signataire", format!("Le tuteur|{tuteur}"));

        let document = self
            .emettre_document_for_actor(
                a,
                DemandeEmission {
                    nature_code: CONVENTION_STAGE.code.to_string(),
                    sujet: SujetDoc::Eleve(dossier.eleve_id),
                    titre: format!("Convention de stage — {eleve}"),
                    annee_scolaire_id: None,
                    donnees,
                    destinataires: vec![],
                    source: Some(("stages".into(), "stage".into(), stage_id)),
                    au_nom_de_agent_id: None,
                    langue: "fr".into(),
                },
                &ctx.moteur,
            )
            .await?;

        let mut autres: Vec<SignataireDemande> = contacts
            .iter()
            .map(|(_, nom, canal)| {
                SignataireDemande::externe(Externe {
                    nom: nom.clone(),
                    organisation: Some(organisme.chars().take(120).collect()),
                    telephone: canal.clone(),
                })
            })
            .collect();
        let mut chef_demande =
            SignataireDemande::agent(RoleSignataire::Etablissement, chef.agent_id);
        // Le chef engage l'établissement : passkey depuis son compte, ou papier. Jamais un lien reçu par courriel.
        chef_demande.modes = Some(vec![ModeSignature::Passkey, ModeSignature::Papier]);
        autres.push(chef_demande);
        let lance = self
            .lancer_circuit_service(
                a,
                DemandeCircuit {
                    document_id: document.document_id,
                    ordre: Some(Ordre::Parallele),
                    echeance: Some(du.max(jour + chrono::Duration::days(DELAI_SIGNATURE_JOURS))),
                    titulaires_de_l_eleve: true,
                    signataires: autres,
                },
            )
            .await;
        let lance = match lance {
            Ok(l) => l,
            Err(e) => {
                // La convention émise sans circuit ne doit pas rester en vigueur.
                let _ = self
                    .annuler_document_for_actor(a, document.document_id, "signatures non lancées")
                    .await;
                return Err(e);
            }
        };

        if let Err(e) = self
            .enregistrer_convention_stage(
                a,
                stage_id,
                b.version,
                document.document_id,
                lance.circuit_id,
            )
            .await
        {
            // Dossier renvoyé ou annulé pendant l'émission : ni liens valables ni convention orpheline.
            let mut tx = tenant(self.pool(), etab).await?;
            let circuit = charger_circuit(&mut tx, etab, lance.circuit_id, true).await?;
            clore_circuit(
                &mut tx,
                a,
                &circuit,
                "annule",
                "dossier modifié pendant la validation",
                Some(dossier.eleve_id),
            )
            .await?;
            fin(tx).await?;
            let _ = self
                .annuler_document_for_actor(a, document.document_id, "signatures non lancées")
                .await;
            return Err(e);
        }
        drop(garde);

        let cibles: Vec<Uuid> = {
            let mut tx = tenant(self.pool(), etab).await?;
            signataires(&mut tx, etab, lance.circuit_id)
                .await?
                .into_iter()
                .filter(|s| attendu(s) && !(chef_en_dernier && s.role == "etablissement"))
                .map(|s| s.id)
                .collect()
        };
        self.envoyer_liens_stage(etab, stage_id, lance.circuit_id, &cibles, base_url)
            .await
    }

    async fn enregistrer_convention_stage(
        &self,
        a: &Acteur<'_>,
        stage_id: Uuid,
        version: i32,
        document_id: Uuid,
        circuit_id: Uuid,
    ) -> R<()> {
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        verrouiller(&mut tx, etab, stage_id, version).await?;
        let personne = personne_de(&mut tx, etab, a.user_id).await?;
        sqlx::query(
            "INSERT INTO ent_stage_convention (id, etablissement_id, stage_id, document_id, circuit_id, cree_par_personne_id)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(stage_id)
        .bind(document_id)
        .bind(circuit_id)
        .bind(personne)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        sqlx::query(
            "UPDATE ent_stage SET etat = 'a_signer' WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(stage_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        incrementer(&mut tx, etab, stage_id).await?;
        journaliser(
            &mut tx,
            etab,
            stage_id,
            "convention_emise",
            Some("a_valider"),
            Some("a_signer"),
            None,
            personne,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            EV_CONVENTION,
            stage_id,
            a.user_id,
            json!({ "stage_id": stage_id }),
        )
        .await?;
        fin(tx).await
    }

    /// Envoie à chaque signataire son lien personnel. Une adresse manquante n'arrête rien : elle est signalée.
    async fn envoyer_liens_stage(
        &self,
        etab: Uuid,
        stage_id: Uuid,
        circuit_id: Uuid,
        cibles: &[Uuid],
        base_url: &str,
    ) -> R<EnvoisConventionDto> {
        let ecole = self.nom_etablissement_stage(etab).await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let d = charger(&mut tx, etab, stage_id).await?;
        let mut envois = Vec::new();
        let mut bilan = EnvoisConventionDto::default();
        prolonger_si_echu(&mut tx, etab, circuit_id, cibles).await?;
        // R-SG28 : les signataires de l'organisme ne reçoivent plus rien.
        let abri = abri_actif(&mut tx, etab, stage_id).await?;
        for s in signataires(&mut tx, etab, circuit_id).await? {
            if (abri && s.role == "externe")
                || !cibles.contains(&s.id)
                || !encore_en_droit(&mut tx, etab, s.id).await?
            {
                continue;
            }
            let adresse = contact_du_signataire(&mut tx, etab, s.id)
                .await
                .ok()
                .filter(|c| c.contains('@'));
            let (scelle,): (Option<String>,) =
                sqlx::query_as("SELECT lien_scelle FROM ent_doc_signataire WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(s.id)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(ecriture)?;
            let jeton = scelle.and_then(|x| {
                crate::champs_chiffres::ChampsSensibles::depuis_env()
                    .ouvrir("ent_doc_signataire", "lien_scelle", s.id, &x)
                    .ok()
            });
            // L'établissement reçoit une invitation à se connecter, sans lien qui engage.
            let jeton = if s.role == "etablissement" {
                Some(String::new())
            } else {
                jeton
            };
            match (adresse, jeton) {
                (Some(adresse), Some(jeton)) => envois.push((adresse, jeton, s)),
                _ => bilan.sans_adresse.push(s.nom),
            }
        }
        fin(tx).await?;
        let eleve = format!("{} {}", d.eleve_prenom, d.eleve_nom);
        let organisme = d.organisme.unwrap_or_default();
        let dates = match (d.du, d.au) {
            (Some(du), Some(au)) => format!("du {} au {}", jour_fr(du), jour_fr(au)),
            _ => String::new(),
        };
        for (adresse, jeton, s) in envois {
            let base = base_url.trim_end_matches('/');
            let texte = if s.role == "etablissement" {
                format!(
                    "Bonjour {},\n\nLa convention de stage de {eleve} ({organisme}, {dates}) attend votre signature pour \
                     l'établissement. Connectez-vous à l'ENT puis signez avec votre passkey :\n\
                     {base}/web/stages/dossiers/{stage_id}\n\n{ecole}\n",
                    s.nom,
                )
            } else {
                format!(
                "Bonjour {},\n\nLa convention de stage de {eleve} ({organisme}, {dates}) attend votre signature \
                 ({}).\n\nVotre lien personnel :\n{}/web/signature-stage/{jeton}\n\nVous y lirez la convention, puis \
                 recevrez un code de confirmation à cette adresse. Ne transférez pas ce message.\n\n{ecole}\n",
                s.nom,
                s.libelle,
                base,
                )
            };
            if self
                .courriel(
                    &adresse,
                    &format!("Convention de stage à signer — {eleve}"),
                    texte,
                    vec![],
                )
                .await
            {
                bilan.envoyes += 1;
            } else {
                bilan.sans_adresse.push(s.nom);
            }
        }
        Ok(bilan)
    }

    /// STG-205 : renvoie son lien à un signataire, ou à tous ceux qui n'ont pas signé.
    pub async fn relancer_convention_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage_id: Uuid,
        b: RelanceConventionBody,
        base_url: &str,
    ) -> R<EnvoisConventionDto> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        if base_url.trim().is_empty() {
            return Err(EntDbError::EnvoiImpossible);
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let c = convention_active(&mut tx, etab, stage_id)
            .await?
            .filter(|c| c.etat == "a_signer")
            .ok_or_else(|| {
                refus(
                    RefusMetier::Conflit,
                    "aucune convention n'attend de signature",
                )
            })?;
        let tous = signataires(&mut tx, etab, c.circuit_id).await?;
        let abri = abri_actif(&mut tx, etab, stage_id).await?;
        fin(tx).await?;
        let autres_restent = tous.iter().any(|s| attendu(s) && s.role != "etablissement");
        let cibles: Vec<Uuid> = tous
            .iter()
            .filter(|s| attendu(s))
            .filter(|s| b.signataire_id.is_none_or(|id| s.id == id))
            .filter(|s| !(autres_restent && s.role == "etablissement"))
            .filter(|s| !(abri && s.role == "externe"))
            .map(|s| s.id)
            .collect();
        if cibles.is_empty() && abri {
            return Err(refus_abri());
        }
        if cibles.is_empty() {
            return Err(refus(
                RefusMetier::Conflit,
                "cette signature n'est plus attendue",
            ));
        }
        self.envoyer_liens_stage(etab, stage_id, c.circuit_id, &cibles, base_url)
            .await
    }

    /// Après une signature : circuit complet → dossier signé et exemplaire envoyé ; sinon, à l'établissement de
    /// signer quand il ne reste que lui.
    async fn suites_signature_stage(&self, etab: Uuid, circuit_id: Uuid, base_url: &str) -> R<()> {
        let mut tx = tenant(self.pool(), etab).await?;
        let r: Option<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT v.id, v.stage_id, c.etat FROM ent_stage_convention v
               JOIN ent_doc_circuit c ON c.etablissement_id = v.etablissement_id AND c.id = v.circuit_id
              WHERE v.etablissement_id = $1 AND v.circuit_id = $2 AND v.etat = 'a_signer'
              FOR UPDATE OF v",
        )
        .bind(etab)
        .bind(circuit_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let Some((convention, stage_id, etat_circuit)) = r else {
            return Ok(());
        };
        if etat_circuit != "complet" {
            let restants: Vec<Destinataire> = signataires(&mut tx, etab, circuit_id)
                .await?
                .into_iter()
                .filter(attendu)
                .collect();
            fin(tx).await?;
            if let [seul] = restants.as_slice() {
                if seul.role == "etablissement" && !base_url.trim().is_empty() {
                    self.envoyer_liens_stage(etab, stage_id, circuit_id, &[seul.id], base_url)
                        .await?;
                }
            }
            return Ok(());
        }
        sqlx::query(
            "UPDATE ent_stage_convention SET etat = 'signee', signee_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(convention)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        sqlx::query("UPDATE ent_stage SET etat = 'signe' WHERE etablissement_id = $1 AND id = $2 AND etat = 'a_signer'")
            .bind(etab)
            .bind(stage_id)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
        incrementer(&mut tx, etab, stage_id).await?;
        journaliser(
            &mut tx,
            etab,
            stage_id,
            "convention_signee",
            Some("a_signer"),
            Some("signe"),
            None,
            None,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            EV_SIGNEE,
            stage_id,
            Uuid::nil(),
            json!({ "stage_id": stage_id }),
        )
        .await?;
        let mut adresses = Vec::new();
        let abri = abri_actif(&mut tx, etab, stage_id).await?;
        for s in signataires(&mut tx, etab, circuit_id).await? {
            if (abri && s.role == "externe") || !encore_en_droit(&mut tx, etab, s.id).await? {
                continue;
            }
            if let Ok(c) = contact_du_signataire(&mut tx, etab, s.id).await {
                if c.contains('@') && !adresses.contains(&c) {
                    adresses.push(c);
                }
            }
        }
        let d = charger(&mut tx, etab, stage_id).await?;
        fin(tx).await?;
        // Le tuteur reçoit son lien de suivi dès que la convention est signée ; le référent peut le renvoyer.
        if d.tuteur_contact_id.is_some() {
            if let Err(e) = self
                .envoyer_lien_tuteur(etab, stage_id, None, base_url)
                .await
            {
                tracing::warn!("stages : convention signée, lien du tuteur non envoyé : {e}");
            }
        }
        let pdf = self.pdf_convention(etab, circuit_id).await?;
        let eleve = format!("{} {}", d.eleve_prenom, d.eleve_nom);
        let ecole = self.nom_etablissement_stage(etab).await?;
        for adresse in adresses {
            let piece = MailAttachment {
                filename: "convention-de-stage.pdf".into(),
                mime: "application/pdf".into(),
                bytes: pdf.clone(),
            };
            self.courriel(
                &adresse,
                &format!("Convention de stage signée — {eleve}"),
                format!("Bonjour,\n\nLa convention de stage de {eleve} est signée par toutes les parties. Vous la trouverez en pièce jointe.\n\n{ecole}\n"),
                vec![piece],
            )
            .await;
        }
        Ok(())
    }

    // ─────────────── Suivi, papier, PDF ───────────────

    /// L'élève est devenu majeur et il ne manquait que ses responsables : la convention se clôt à l'ouverture du dossier, sans
    /// être renvoyée. Sans effet dans tous les autres cas.
    pub async fn clore_convention_eleve_majeur_for_actor(
        &self,
        a: &Acteur<'_>,
        ctx: &ContexteSignature<'_>,
        stage_id: Uuid,
        base_url: &str,
    ) -> R<bool> {
        let etab = a.etablissement_id;
        self.dossier_stage_for_actor(etab, a.user_id, a.role, stage_id)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let c = convention_active(&mut tx, etab, stage_id).await?;
        fin(tx).await?;
        let Some(c) = c.filter(|c| c.etat == "a_signer") else {
            return Ok(false);
        };
        if !self.clore_circuit_si_complet(a, ctx, c.circuit_id).await? {
            return Ok(false);
        }
        self.suites_signature_stage(etab, c.circuit_id, base_url)
            .await?;
        Ok(true)
    }

    /// STG-204 : la convention du dossier et l'état de chaque signature.
    pub async fn convention_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage_id: Uuid,
    ) -> R<ConventionStageSuiviDto> {
        let etab = a.etablissement_id;
        // Même droit et même 404 que la lecture du dossier.
        self.dossier_stage_for_actor(etab, a.user_id, a.role, stage_id)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let Some(c) = convention_active(&mut tx, etab, stage_id).await? else {
            return Ok(ConventionStageSuiviDto {
                etat: "aucune".into(),
                numero: None,
                signataires: vec![],
                je_signe: false,
            });
        };
        // Dernière signature posée hors de ce module (compte ENT, parapheur) : le dossier suit ici.
        let mut c = c;
        if c.etat == "a_signer"
            && charger_circuit(&mut tx, etab, c.circuit_id, false)
                .await?
                .etat
                == "complet"
        {
            fin(tx).await?;
            if let Err(e) = self.suites_signature_stage(etab, c.circuit_id, "").await {
                tracing::warn!("stages : suites de signature en échec : {e}");
            }
            tx = tenant(self.pool(), etab).await?;
            c = convention_active(&mut tx, etab, stage_id)
                .await?
                .ok_or_else(introuvable)?;
        }
        let numero: Option<(Option<String>,)> = sqlx::query_as(
            "SELECT concat(numero_annee, '-', serie_code, '-', lpad(numero::text, 6, '0')) FROM ent_doc_document
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(c.document_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let mut sortie = Vec::new();
        let mut je_signe = false;
        for s in signataires(&mut tx, etab, c.circuit_id).await? {
            let contact = contact_du_signataire(&mut tx, etab, s.id)
                .await
                .ok()
                .map(|x| contact_masque(&x));
            if s.role == "etablissement" && s.etat == "invite" {
                je_signe = compte_du_signataire(&mut tx, etab, s.id).await? == Some(a.user_id);
            }
            sortie.push(SignataireConventionDto {
                id: s.id,
                role: s.role,
                libelle: s.libelle,
                nom: s.nom,
                etat: s.etat,
                requis: s.requis,
                contact,
            });
        }
        fin(tx).await?;
        Ok(ConventionStageSuiviDto {
            etat: c.etat,
            numero: numero.and_then(|n| n.0),
            signataires: sortie,
            je_signe,
        })
    }

    /// STG-240, STG-241 : enregistre une signature papier (un scan vaut pour les signataires cochés).
    pub async fn papier_convention_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage_id: Uuid,
        b: PapierConventionBody,
        ctx: &ContexteSignature<'_>,
        base_url: &str,
    ) -> R<()> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        if b.signataires.is_empty() || b.signataires.len() > 20 {
            return Err(refus(
                RefusMetier::Invalide,
                "cochez au moins un signataire",
            ));
        }
        let octets = decoder(&b.fichier_base64)?;
        let mut tx = tenant(self.pool(), etab).await?;
        let c = convention_active(&mut tx, etab, stage_id)
            .await?
            .filter(|c| c.etat == "a_signer")
            .ok_or_else(|| {
                refus(
                    RefusMetier::Conflit,
                    "aucune convention n'attend de signature",
                )
            })?;
        let tous = signataires(&mut tx, etab, c.circuit_id).await?;
        // Vérifié avant tout dépôt : un responsable hors droit ne doit pas laisser le lot à moitié saisi.
        for s in tous
            .iter()
            .filter(|s| s.role == "titulaire" && b.signataires.contains(&s.id))
        {
            if !encore_en_droit(&mut tx, etab, s.id).await? {
                return Err(refus(
                    RefusMetier::Conflit,
                    "un responsable coché ne peut plus signer pour cet élève",
                ));
            }
        }
        fin(tx).await?;
        // Un scan déposé par le signataire se contrôle à part, après lecture : ici il serait validé sans
        // avoir été vu, et le fichier envoyé ignoré.
        if !b
            .signataires
            .iter()
            .all(|id| tous.iter().any(|s| s.id == *id && s.etat == "invite"))
        {
            return Err(refus(
                RefusMetier::Conflit,
                "une des signatures cochées n'est plus attendue",
            ));
        }
        // Le réglage se lit avant tout dépôt, pour ne pas laisser le lot à moitié saisi.
        if ent_auth::Role::parse(a.role) != Some(ent_auth::Role::Direction)
            && tous
                .iter()
                .any(|s| s.role == "etablissement" && b.signataires.contains(&s.id))
        {
            let mut tx = tenant(self.pool(), etab).await?;
            crate::documents_signature_signer::exiger_papier_du_chef_permis(&mut tx, etab).await?;
        }
        for id in &b.signataires {
            self.deposer_papier_for_actor(a, *id, &octets).await?;
            self.controler_papier_for_actor(a, ctx, *id, DecisionPapier::Valider)
                .await?;
        }
        self.suites_signature_stage(etab, c.circuit_id, base_url)
            .await
    }

    /// Le signataire d'une convention active de ce stage dont le scan attend le contrôle ; refus sinon.
    async fn papier_a_controler(
        &self,
        a: &Acteur<'_>,
        stage_id: Uuid,
        signataire_id: Uuid,
    ) -> R<Uuid> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        // Le scan est une lecture de la convention : même 404 que le dossier d'un élève protégé.
        self.dossier_stage_for_actor(etab, a.user_id, a.role, stage_id)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let c = convention_active(&mut tx, etab, stage_id)
            .await?
            .filter(|c| c.etat == "a_signer")
            .ok_or_else(|| {
                refus(
                    RefusMetier::Conflit,
                    "aucune convention n'attend de signature",
                )
            })?;
        let tous = signataires(&mut tx, etab, c.circuit_id).await?;
        fin(tx).await?;
        if !tous
            .iter()
            .any(|s| s.id == signataire_id && s.etat == "papier_depose")
        {
            return Err(refus(
                RefusMetier::Conflit,
                "aucun document n'attend votre contrôle",
            ));
        }
        Ok(c.circuit_id)
    }

    /// STG-241 : le scan déposé par un signataire, à lire avant de l'accepter (consultation journalisée).
    pub async fn lire_papier_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage_id: Uuid,
        signataire_id: Uuid,
    ) -> R<Vec<u8>> {
        self.papier_a_controler(a, stage_id, signataire_id).await?;
        self.lire_papier_for_actor(a, signataire_id).await
    }

    /// STG-241 : accepte (`motif_refus` absent) ou refuse le scan déposé. Refusé, le signataire redevient attendu.
    pub async fn controler_papier_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage_id: Uuid,
        signataire_id: Uuid,
        motif_refus: Option<String>,
        ctx: &ContexteSignature<'_>,
        base_url: &str,
    ) -> R<()> {
        let circuit_id = self.papier_a_controler(a, stage_id, signataire_id).await?;
        let decision = match motif_refus {
            None => DecisionPapier::Valider,
            Some(m) => DecisionPapier::Refuser(m),
        };
        self.controler_papier_for_actor(a, ctx, signataire_id, decision)
            .await?;
        self.suites_signature_stage(a.etablissement_id, circuit_id, base_url)
            .await
    }

    /// Le PDF signé s'il existe, sinon la version à signer.
    async fn pdf_convention(&self, etab: Uuid, circuit_id: Uuid) -> R<Vec<u8>> {
        let mut tx = tenant(self.pool(), etab).await?;
        let (cle,): (String,) = sqlx::query_as(
            "SELECT COALESCE(c.pdf_signe_cle_objet, v.cle_objet)
               FROM ent_doc_circuit c
               JOIN ent_doc_version v ON v.etablissement_id = c.etablissement_id AND v.id = c.version_id
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etab)
        .bind(circuit_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?
        .ok_or_else(introuvable)?;
        fin(tx).await?;
        self.objet_get(&cle).await
    }

    pub async fn pdf_convention_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage_id: Uuid,
    ) -> R<Vec<u8>> {
        let etab = a.etablissement_id;
        self.dossier_stage_for_actor(etab, a.user_id, a.role, stage_id)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let c = convention_active(&mut tx, etab, stage_id)
            .await?
            .ok_or_else(introuvable)?;
        fin(tx).await?;
        self.pdf_convention(etab, c.circuit_id).await
    }

    // ─────────────── Élève et responsables (compte) ───────────────

    /// Les signatures de conventions qui reviennent à ce compte (élève lui-même ou responsable en droit).
    async fn mes_signataires_stage(&self, a: &Acteur<'_>) -> R<Vec<(Uuid, Uuid, Uuid, String)>> {
        let mut tx = tenant(self.pool(), a.etablissement_id).await?;
        // (stage, circuit, signataire, état de sa signature)
        let l: Vec<(Uuid, Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT v.stage_id, v.circuit_id, s.id, s.etat
               FROM ent_stage_convention v
               JOIN ent_stage st ON st.etablissement_id = v.etablissement_id AND st.id = v.stage_id
               JOIN ent_doc_signataire s ON s.etablissement_id = v.etablissement_id AND s.circuit_id = v.circuit_id
               LEFT JOIN ent_personne p ON p.etablissement_id = s.etablissement_id AND p.id = s.personne_id
                AND p.user_id = $2
               LEFT JOIN ent_eleve_compte ec ON ec.etablissement_id = s.etablissement_id AND ec.eleve_id = s.eleve_id
                AND ec.user_id = $2
              WHERE v.etablissement_id = $1 AND v.etat <> 'annulee' AND s.etat <> 'remplace'
                AND s.role IN ('titulaire', 'eleve') AND (p.id IS NOT NULL OR ec.user_id IS NOT NULL)
              ORDER BY v.cree_le DESC
              LIMIT 100",
        )
        .bind(a.etablissement_id)
        .bind(a.user_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        // Un responsable dont le lien avec l'élève est suspendu ou retiré ne voit plus rien.
        let jour = jour_etab(&mut tx, a.etablissement_id).await?;
        let mut gardes = Vec::new();
        for ligne in l {
            let (role, personne, eleve): (String, Option<Uuid>, Uuid) = sqlx::query_as(
                "SELECT s.role, s.personne_id, st.eleve_id
                   FROM ent_doc_signataire s
                   JOIN ent_stage st ON st.etablissement_id = s.etablissement_id AND st.id = $3
                  WHERE s.etablissement_id = $1 AND s.id = $2",
            )
            .bind(a.etablissement_id)
            .bind(ligne.2)
            .bind(ligne.0)
            .fetch_one(&mut *tx)
            .await
            .map_err(ecriture)?;
            if role == "titulaire" {
                let Some(p) = personne else { continue };
                if !titulaire_en_droit(
                    &mut tx,
                    a.etablissement_id,
                    p,
                    eleve,
                    jour,
                    CONVENTION_STAGE.code,
                )
                .await?
                {
                    continue;
                }
            }
            gardes.push(ligne);
        }
        fin(tx).await?;
        Ok(gardes)
    }

    pub async fn mes_conventions_stage_for_actor(&self, a: &Acteur<'_>) -> R<Vec<MaConventionDto>> {
        let miens = self.mes_signataires_stage(a).await?;
        let mut tx = tenant(self.pool(), a.etablissement_id).await?;
        let mut sortie: Vec<MaConventionDto> = Vec::new();
        let urgence = message_urgence(&mut tx, a.etablissement_id).await?;
        for (stage_id, _, _, etat_signature) in miens {
            if sortie.iter().any(|m| m.stage_id == stage_id) {
                continue;
            }
            let d = charger(&mut tx, a.etablissement_id, stage_id).await?;
            let (Some(du), Some(au)) = (d.du, d.au) else {
                continue;
            };
            sortie.push(MaConventionDto {
                stage_id,
                eleve: format!("{} {}", d.eleve_prenom, d.eleve_nom),
                organisme: d.organisme.unwrap_or_default(),
                du,
                au,
                etat: if d.etat == "a_signer" {
                    "a_signer"
                } else {
                    "signee"
                }
                .into(),
                a_signer: etat_signature == "invite" && d.etat == "a_signer",
                message_urgence: urgence.clone(),
            });
        }
        fin(tx).await?;
        Ok(sortie)
    }

    /// « Renvoyez-moi mon lien » : la signature se fait ensuite comme pour tout le monde.
    pub async fn mon_lien_convention_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage_id: Uuid,
        base_url: &str,
    ) -> R<EnvoisConventionDto> {
        if base_url.trim().is_empty() {
            return Err(EntDbError::EnvoiImpossible);
        }
        let (_, circuit, signataire, _) = self
            .mes_signataires_stage(a)
            .await?
            .into_iter()
            .find(|(s, _, _, etat)| *s == stage_id && etat == "invite")
            .ok_or_else(introuvable)?;
        self.envoyer_liens_stage(
            a.etablissement_id,
            stage_id,
            circuit,
            &[signataire],
            base_url,
        )
        .await
    }

    pub async fn mon_pdf_convention_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage_id: Uuid,
    ) -> R<Vec<u8>> {
        let (_, circuit, _, _) = self
            .mes_signataires_stage(a)
            .await?
            .into_iter()
            .find(|(s, ..)| *s == stage_id)
            .ok_or_else(introuvable)?;
        self.pdf_convention(a.etablissement_id, circuit).await
    }

    // ─────────────── Signature de l'établissement, connecté et avec passkey ───────────────

    /// Le signataire « établissement » qu'attend la convention et que le compte connecté peut tenir, avec l'ordre réglé.
    async fn mon_signataire_etablissement(
        &self,
        a: &Acteur<'_>,
        stage_id: Uuid,
    ) -> R<(Uuid, Uuid)> {
        let etab = a.etablissement_id;
        self.dossier_stage_for_actor(etab, a.user_id, a.role, stage_id)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let c = convention_active(&mut tx, etab, stage_id)
            .await?
            .filter(|c| c.etat == "a_signer")
            .ok_or_else(|| {
                refus(
                    RefusMetier::Conflit,
                    "aucune convention n'attend de signature",
                )
            })?;
        let tous = signataires(&mut tx, etab, c.circuit_id).await?;
        let moi = tous
            .iter()
            .find(|s| s.role == "etablissement" && attendu(s))
            .ok_or_else(|| refus(RefusMetier::Conflit, "cette signature n'est plus attendue"))?;
        if compte_du_signataire(&mut tx, etab, moi.id).await? != Some(a.user_id) {
            return Err(EntDbError::Forbidden);
        }
        let en_dernier: Option<(bool,)> = sqlx::query_as(
            "SELECT etablissement_signe_en_dernier FROM ent_stage_parametre WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        if en_dernier.is_none_or(|x| x.0)
            && tous.iter().any(|s| s.role != "etablissement" && attendu(s))
        {
            return Err(refus(
                RefusMetier::Conflit,
                "l'établissement signe en dernier : il reste des signatures",
            ));
        }
        fin(tx).await?;
        Ok((moi.id, c.circuit_id))
    }

    pub async fn demarrer_signature_etablissement_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage_id: Uuid,
    ) -> R<DefiPasskey> {
        let (sid, _) = self.mon_signataire_etablissement(a, stage_id).await?;
        self.demarrer_signature_passkey_for_actor(a, sid).await
    }

    pub async fn signer_etablissement_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage_id: Uuid,
        defi_id: Uuid,
        credential: &PublicKeyCredential,
        ctx: &ContexteSignature<'_>,
        base_url: &str,
    ) -> R<()> {
        let (_, circuit) = self.mon_signataire_etablissement(a, stage_id).await?;
        self.exiger_signatures_non_suspendues(a.etablissement_id, stage_id)
            .await?;
        self.signer_passkey_for_actor(a, ctx, defi_id, credential)
            .await?;
        self.suites_signature_stage(a.etablissement_id, circuit, base_url)
            .await
    }

    // ─────────────── Lien public ───────────────

    /// Une demande d'avenant en attente suspend les signatures (NST-19).
    async fn exiger_signatures_non_suspendues(&self, etab: Uuid, stage: Uuid) -> R<()> {
        let mut tx = tenant(self.pool(), etab).await?;
        let attente = crate::stages_avenants::avenant_en_attente(&mut tx, etab, stage).await?;
        fin(tx).await?;
        if attente {
            return Err(refus(
                RefusMetier::Conflit,
                "une demande de modification est en cours : la signature reprendra après la réponse de l'établissement",
            ));
        }
        Ok(())
    }

    /// Le signataire que désigne un jeton. Inconnu, expiré ou hors stages : même 404.
    async fn resoudre_lien_stage(&self, etab: Uuid, jeton: &str) -> R<(Uuid, Uuid, Uuid)> {
        if jeton.len() != 64 || !jeton.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(introuvable());
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let r: Option<(Uuid, Uuid, Uuid)> = sqlx::query_as(
            "SELECT s.id, s.circuit_id, v.stage_id
               FROM ent_doc_signataire s
               JOIN ent_stage_convention v ON v.etablissement_id = s.etablissement_id AND v.circuit_id = s.circuit_id
              WHERE s.etablissement_id = $1 AND s.lien_jeton_sha256 = $2 AND s.lien_expire_le > now()
                AND s.role <> 'etablissement' AND v.etat <> 'annulee'
                AND NOT (s.role = 'externe' AND EXISTS (SELECT 1 FROM ent_stage_mise_a_l_abri m
                     WHERE m.etablissement_id = v.etablissement_id AND m.stage_id = v.stage_id
                       AND m.levee_le IS NULL))",
        )
        .bind(etab)
        .bind(crate::documents_signature::sha256_hex(jeton.as_bytes()))
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let r = r.ok_or_else(introuvable)?;
        // Annulée, retiré, remplacé ou droit suspendu : même 404 que pour un jeton inventé.
        if !encore_en_droit(&mut tx, etab, r.0).await? {
            return Err(introuvable());
        }
        fin(tx).await?;
        Ok(r)
    }

    pub async fn lien_signature_stage(&self, etab: Uuid, jeton: &str) -> R<LienSignatureDto> {
        let (sid, circuit, stage_id) = self.resoudre_lien_stage(etab, jeton).await?;
        let ecole = self.nom_etablissement_stage(etab).await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let d = charger(&mut tx, etab, stage_id).await?;
        let tous = signataires(&mut tx, etab, circuit).await?;
        let moi = tous.iter().find(|s| s.id == sid).ok_or_else(introuvable)?;
        let etat = match moi.etat.as_str() {
            "signe" => "signe",
            "papier_depose" => "papier_recu",
            "invite" => "a_signer",
            _ => "clos",
        };
        let contact = contact_du_signataire(&mut tx, etab, sid)
            .await
            .ok()
            .map(|c| contact_masque(&c));
        let dto = LienSignatureDto {
            etablissement: ecole,
            eleve: format!("{} {}", d.eleve_prenom, d.eleve_nom),
            organisme: d.organisme.unwrap_or_default(),
            du: d.du.ok_or_else(introuvable)?,
            au: d.au.ok_or_else(introuvable)?,
            signataire: moi.nom.clone(),
            role: moi.libelle.clone(),
            etat: etat.into(),
            contact,
        };
        fin(tx).await?;
        Ok(dto)
    }

    pub async fn lien_pdf_stage(&self, etab: Uuid, jeton: &str) -> R<Vec<u8>> {
        let (_, circuit, _) = self.resoudre_lien_stage(etab, jeton).await?;
        self.pdf_convention(etab, circuit).await
    }

    pub async fn lien_demander_code_stage(&self, etab: Uuid, jeton: &str) -> R<CodeEnvoyeDto> {
        self.resoudre_lien_stage(etab, jeton).await?;
        let (_, defi) = self
            .externe_demander_code(etab, jeton, &PortCourriel(self))
            .await?;
        Ok(CodeEnvoyeDto {
            defi_id: defi.defi_id,
            contact: defi.canal_masque,
        })
    }

    pub async fn lien_signer_stage(
        &self,
        etab: Uuid,
        jeton: &str,
        b: SignerLienBody,
        ctx: &ContexteSignature<'_>,
        base_url: &str,
    ) -> R<()> {
        let (_, circuit, stage) = self.resoudre_lien_stage(etab, jeton).await?;
        self.exiger_signatures_non_suspendues(etab, stage).await?;
        self.externe_signer_code(etab, ctx, jeton, b.defi_id, b.code.trim())
            .await?;
        // La signature est acquise : un envoi en échec ensuite ne doit pas la faire croire perdue.
        if let Err(e) = self.suites_signature_stage(etab, circuit, base_url).await {
            tracing::warn!("stages : suites de signature en échec : {e}");
        }
        Ok(())
    }

    /// STG-240 : le signataire dépose lui-même son scan ; l'établissement le contrôle (bouton « papier »).
    pub async fn lien_deposer_papier_stage(
        &self,
        etab: Uuid,
        jeton: &str,
        b: PapierLienBody,
    ) -> R<()> {
        let (sid, _, _) = self.resoudre_lien_stage(etab, jeton).await?;
        let octets = decoder(&b.fichier_base64)?;
        self.deposer_papier_du_lien(etab, sid, &octets).await
    }
}
