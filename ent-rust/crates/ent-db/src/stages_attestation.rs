//! Socle 39 (stages), lot ST5 (`39_STAGES.md` §14, STG-284 à STG-289) : **attestation de stage**, contestation des
//! jours, **décompte des semaines** certifié et **évaluation de l'accueil** par l'élève.
//!
//! * L'attestation est un document du socle 7 : pré-remplie depuis le dossier et les absences signalées, signée par
//!   le tuteur (lien de suivi puis code, preuve du socle 7) ou sur papier, puis rangée au coffre de l'élève.
//! * Une correction (contestation acceptée) émet une nouvelle attestation ; la précédente est annulée.
//! * Le décompte ne compte que les attestations **signées** des périodes en entreprise (`pfmp`).
//! * L'avis de l'élève sur l'accueil n'a aucun effet sur son évaluation ; il n'est lu qu'en agrégat par organisme,
//!   et aucun lien externe ne le montre.

use std::collections::{BTreeSet, HashSet};

use base64::Engine;
use chrono::{Datelike, Duration, NaiveDate};
use domain_eleve::dossier_stage::est_ferie;
use ent_auth::Action;
use ent_mail::MailAttachment;
use ent_pdf::{
    rendre_document, Bloc, Contenu, Couleur, Gabarit, Habillage, Meta, Signature, Style,
};
use ent_types::stages::{CodeEnvoyeDto, SignerLienBody};
use ent_types::stages_attestation::*;
use serde_json::json;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::documents::{DemandeRendu, DonneeRendu, ErreurRendu, ATTESTATION_STAGE};
use crate::documents_repo::{
    journaliser as journaliser_document, publier, DemandeEmission, Moteur, SujetDoc,
};
use crate::documents_signature::Ordre;
use crate::documents_signature_repo::{
    charger_circuit, clore_circuit, jour_etab, DemandeCircuit, Externe, SignataireDemande,
};
use crate::documents_signature_signer::{ContexteSignature, DecisionPapier};
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::stage_repo::ecriture;
use crate::stages_convention::PortCourriel;
use crate::stages_st1::{evenement, fin, introuvable, personne_de, tenant};
use crate::stages_st1b::{charger, journaliser};

type R<T> = Result<T, EntDbError>;

const EV_SIGNEE: &str = "stages.attestation_signee";
const EV_CONTESTEE: &str = "stages.attestation_contestee";
const EV_CERTIFIE: &str = "stages.decompte_certifie";
const EV_MANQUANTES: &str = "stages.semaines_manquantes";
const EV_ACCUEIL: &str = "stages.accueil_evalue_eleve";
/// Délai laissé à l'organisme pour signer.
const DELAI_SIGNATURE_JOURS: i64 = 60;
const PAPIER_MAX_BASE64: usize = 21 * 1024 * 1024;
const MAX_ACTIVITES: usize = 30;
/// États d'un dossier qui s'atteste : le suivi, et la rupture pour les jours déjà faits.
const ETATS_ATTESTATION: [&str; 7] = [
    "signe",
    "en_cours",
    "interrompu",
    "rompu",
    "termine",
    "evalue",
    "clos",
];
/// Le seul dispositif dont les semaines comptent pour l'examen.
const DISPOSITIF_EXAMEN: &str = "pfmp";

fn refus(nature: RefusMetier, message: &'static str) -> EntDbError {
    EntDbError::Refus(nature, message)
}

fn jour_fr(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

fn semaines_fr(dixiemes: u32) -> String {
    format!("{},{}", dixiemes / 10, dixiemes % 10)
}

fn non_neg(n: i32) -> u32 {
    u32::try_from(n).unwrap_or(0)
}

// ───────────────────────── Mise en page ─────────────────────────

pub(crate) fn rendre(d: &DemandeRendu<'_>) -> Result<Vec<u8>, ErreurRendu> {
    let une = |cle: &str| {
        d.donnees
            .iter()
            .find(|x| x.cle == cle)
            .map(|x| x.valeur.as_str())
            .unwrap_or("")
    };
    let liste = |prefixe: &str| -> Vec<String> {
        d.donnees
            .iter()
            .filter(|x| {
                x.cle
                    .strip_prefix(prefixe)
                    .is_some_and(|r| r.starts_with('.'))
            })
            .map(|x| x.valeur.clone())
            .collect()
    };
    if une("eleve.nom").is_empty() || une("organisme.nom").is_empty() || une("stage.du").is_empty()
    {
        return Err(ErreurRendu::Impossible(
            "élève, organisme ou dates absents de l'attestation".into(),
        ));
    }
    let champs = |paires: &[(&str, &str)]| {
        Bloc::Champs(
            paires
                .iter()
                .filter(|(_, c)| !une(c).is_empty())
                .map(|(l, c)| (l.to_string(), une(c).to_string()))
                .collect(),
        )
    };
    let mut h = match d.habillage {
        Some(h) => h.clone(),
        None => {
            let mut h = Habillage::simple(d.entite_raison_sociale);
            h.style = Style::depuis_code(d.style);
            h.couleur = d.couleur_principale.and_then(Couleur::depuis_hex);
            h.mentions_pied = d.mentions_pied.unwrap_or("").to_string();
            h
        }
    };
    h.etablissement = d.entite_raison_sociale.to_string();
    let mut blocs = vec![
        champs(&[
            ("Élève", "eleve.nom"),
            ("Né(e) le", "eleve.naissance"),
            ("Classe", "eleve.classe"),
        ]),
        champs(&[
            ("Organisme d'accueil", "organisme.nom"),
            ("SIRET", "organisme.siret"),
            ("Adresse", "organisme.adresse"),
            ("Tuteur", "organisme.tuteur"),
        ]),
        champs(&[
            ("Dispositif", "stage.dispositif"),
            ("Du", "stage.du"),
            ("Au", "stage.au"),
            ("Jours prévus", "stage.jours_prevus"),
            ("Jours de présence effective", "stage.jours_effectifs"),
            ("Soit, en semaines", "stage.semaines"),
        ]),
    ];
    let absences = liste("absence");
    blocs.push(Bloc::Paragraphe(if absences.is_empty() {
        "Aucune absence signalée.".into()
    } else {
        format!("Jours d'absence : {}.", absences.join(", "))
    }));
    let activites = liste("activite");
    if !activites.is_empty() {
        blocs.push(Bloc::SousTitre("Activités".into()));
        blocs.push(Bloc::Liste(activites));
    }
    blocs.push(Bloc::Paragraphe(
        "L'organisme d'accueil atteste que l'élève désigné ci-dessus a suivi le stage dans les conditions indiquées.".into(),
    ));
    Ok(rendre_document(
        Meta {
            titre: "Attestation de stage".into(),
            auteur: d.entite_raison_sociale.to_string(),
            creation: None,
        },
        &h,
        &Contenu {
            gabarit: Gabarit::Contrat,
            titre: "Attestation de stage".into(),
            reference: Some(format!("N° {}", d.numero_affiche)),
            blocs,
            signatures: vec![Signature {
                qualite: "L'organisme d'accueil".into(),
                nom: (!une("organisme.tuteur").is_empty())
                    .then(|| une("organisme.tuteur").to_string()),
            }],
            ..Contenu::default()
        },
    ))
}

// ───────────────────────── Lectures ─────────────────────────

struct Ligne {
    id: Uuid,
    numero: i32,
    etat: String,
    document_id: Uuid,
    circuit_id: Uuid,
    contact_id: Uuid,
    jours_prevus: i32,
    jours_effectifs: i32,
    jours_absents: Vec<NaiveDate>,
    semaines_dixiemes: i32,
    activites: Vec<String>,
    cree_par: Uuid,
}

/// L'attestation en vigueur d'un dossier.
async fn active(conn: &mut PgConnection, etab: Uuid, stage: Uuid) -> R<Option<Ligne>> {
    let r = sqlx::query(
        "SELECT id, numero, etat, document_id, circuit_id, contact_id, jours_prevus, jours_effectifs, jours_absents,
                semaines_dixiemes, activites, cree_par
           FROM ent_stage_attestation WHERE etablissement_id = $1 AND stage_id = $2 AND etat <> 'remplacee'",
    )
    .bind(etab)
    .bind(stage)
    .fetch_optional(conn)
    .await
    .map_err(ecriture)?;
    Ok(r.map(|l| Ligne {
        id: l.get("id"),
        numero: l.get("numero"),
        etat: l.get("etat"),
        document_id: l.get("document_id"),
        circuit_id: l.get("circuit_id"),
        contact_id: l.get("contact_id"),
        jours_prevus: l.get("jours_prevus"),
        jours_effectifs: l.get("jours_effectifs"),
        jours_absents: l.get("jours_absents"),
        semaines_dixiemes: l.get("semaines_dixiemes"),
        activites: l.get("activites"),
        cree_par: l.get("cree_par"),
    }))
}

/// Le signataire de l'organisme : (identifiant, état, lien scellé).
async fn signataire(
    conn: &mut PgConnection,
    etab: Uuid,
    circuit: Uuid,
) -> R<(Uuid, String, Option<String>)> {
    sqlx::query_as(
        "SELECT id, etat, lien_scelle FROM ent_doc_signataire
          WHERE etablissement_id = $1 AND circuit_id = $2 AND role = 'externe' AND etat <> 'remplace' LIMIT 1",
    )
    .bind(etab)
    .bind(circuit)
    .fetch_optional(conn)
    .await
    .map_err(ecriture)?
    .ok_or_else(introuvable)
}

async fn dto(conn: &mut PgConnection, etab: Uuid, l: Ligne) -> R<AttestationStageDto> {
    let papier =
        l.etat == "a_signer" && signataire(conn, etab, l.circuit_id).await?.1 == "papier_depose";
    Ok(AttestationStageDto {
        id: l.id,
        numero: non_neg(l.numero),
        etat: l.etat,
        jours_prevus: non_neg(l.jours_prevus),
        jours_effectifs: non_neg(l.jours_effectifs),
        jours_absents: l.jours_absents,
        semaines_dixiemes: non_neg(l.semaines_dixiemes),
        activites: l.activites,
        papier_a_controler: papier,
    })
}

/// Les jours où l'élève était attendu entre deux dates, et le nombre de jours d'une semaine de ce stage.
async fn jours_prevus(
    conn: &mut PgConnection,
    etab: Uuid,
    stage: Uuid,
    du: NaiveDate,
    au: NaiveDate,
) -> R<(Vec<NaiveDate>, u32)> {
    let type_: Vec<(i16,)> = sqlx::query_as(
        "SELECT DISTINCT jour_semaine FROM ent_stage_horaire_type WHERE etablissement_id = $1 AND stage_id = $2",
    )
    .bind(etab)
    .bind(stage)
    .fetch_all(&mut *conn)
    .await
    .map_err(ecriture)?;
    let exceptions: Vec<(NaiveDate, bool)> = sqlx::query_as(
        "SELECT jour, bool_or(debut_min IS NOT NULL) FROM ent_stage_horaire_exception
          WHERE etablissement_id = $1 AND stage_id = $2 GROUP BY jour",
    )
    .bind(etab)
    .bind(stage)
    .fetch_all(conn)
    .await
    .map_err(ecriture)?;
    let jours: HashSet<u32> = type_
        .iter()
        .map(|j| u32::try_from(j.0).unwrap_or(0))
        .collect();
    let mut v = Vec::new();
    let mut j = du;
    // Borne de sûreté : un stage ne dépasse pas une année.
    while j <= au && v.len() < 400 {
        let n = j.weekday().number_from_monday();
        let attendu = match exceptions.iter().find(|x| x.0 == j) {
            Some(x) => x.1,
            None => {
                !est_ferie(j)
                    && if jours.is_empty() {
                        n <= 5
                    } else {
                        jours.contains(&n)
                    }
            }
        };
        if attendu {
            v.push(j);
        }
        j += Duration::days(1);
    }
    let par_semaine = if jours.is_empty() {
        5
    } else {
        u32::try_from(jours.len()).unwrap_or(5)
    };
    Ok((v, par_semaine))
}

/// Les jours que l'établissement a retirés du stage : arrêts (suspension, interruption, rupture) et retours au lycée.
/// Rend ces jours et, si le stage est encore arrêté, le premier jour de cet arrêt.
pub(crate) async fn jours_retires(
    conn: &mut PgConnection,
    etab: Uuid,
    stage: Uuid,
    prevus: &[NaiveDate],
) -> R<(HashSet<NaiveDate>, Option<NaiveDate>)> {
    let arrets: Vec<(NaiveDate, Option<NaiveDate>)> = sqlx::query_as(
        "SELECT du, au FROM ent_stage_arret WHERE etablissement_id = $1 AND stage_id = $2",
    )
    .bind(etab)
    .bind(stage)
    .fetch_all(&mut *conn)
    .await
    .map_err(ecriture)?;
    let lycee: Vec<(NaiveDate,)> = sqlx::query_as(
        "SELECT jour FROM ent_stage_jour_lycee WHERE etablissement_id = $1 AND stage_id = $2",
    )
    .bind(etab)
    .bind(stage)
    .fetch_all(conn)
    .await
    .map_err(ecriture)?;
    let mut retires: HashSet<NaiveDate> = lycee.into_iter().map(|j| j.0).collect();
    retires.extend(prevus.iter().copied().filter(|j| {
        arrets
            .iter()
            .any(|(du, au)| du <= j && au.is_none_or(|au| *j <= au))
    }));
    let ouvert = arrets
        .iter()
        .filter(|a| a.1.is_none())
        .map(|a| a.0)
        .min();
    Ok((retires, ouvert))
}

/// Ferme une attestation : circuit ouvert clos, document annulé et retiré du coffre.
async fn annuler_document_tx(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    document_id: Uuid,
    circuit_id: Uuid,
    eleve: Uuid,
    motif: &str,
) -> R<()> {
    let etab = a.etablissement_id;
    let circuit = charger_circuit(conn, etab, circuit_id, true).await?;
    if circuit.etat == "ouvert" {
        clore_circuit(conn, a, &circuit, "annule", motif, Some(eleve)).await?;
    }
    let motif: String = format!("attestation remplacée : {motif}")
        .chars()
        .take(500)
        .collect();
    let version: Option<(i32,)> = sqlx::query_as(
        "UPDATE ent_doc_document SET etat = 'annule', annule_le = now(), annule_par = $3, annule_motif = $4, maj_le = now()
          WHERE etablissement_id = $1 AND id = $2 AND etat = 'emis' RETURNING version_courante",
    )
    .bind(etab)
    .bind(document_id)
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
    .bind(etab)
    .bind(document_id)
    .execute(&mut *conn)
    .await
    .map_err(ecriture)?;
    journaliser_document(
        conn,
        a,
        Some(document_id),
        Some(version),
        "annule",
        (Some("emis"), Some("annule")),
        Some(ATTESTATION_STAGE.code),
        Some(&motif),
    )
    .await?;
    publier(
        conn,
        a,
        "documents.annule",
        document_id,
        Some(eleve),
        json!({ "nature": ATTESTATION_STAGE.code }),
    )
    .await?;
    Ok(())
}

fn fini(etat: &str, au: Option<NaiveDate>, jour: NaiveDate) -> bool {
    matches!(etat, "termine" | "evalue" | "clos" | "interrompu" | "rompu") || au.is_some_and(|au| au <= jour)
}

impl PgEnt {
    // ─────────────── Préparation (référent, établissement) ───────────────

    /// STG-284 : pré-remplit l'attestation, l'émet, ouvre la signature de l'organisme et prévient le tuteur.
    pub async fn preparer_attestation_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: PreparerAttestationBody,
        moteur: &Moteur<'_>,
        base_url: &str,
    ) -> R<AttestationStageDto> {
        let (d, droits) = self.droits_suivi(a, stage).await?;
        if !droits.suivre && !droits.valider {
            return Err(EntDbError::Forbidden);
        }
        // Un stage rompu s'atteste aussi : les jours faits avant la rupture comptent.
        if !ETATS_ATTESTATION.contains(&d.etat.as_str()) {
            return Err(refus(
                RefusMetier::Conflit,
                "l'attestation suppose une convention signée",
            ));
        }
        let (Some(du), Some(au)) = (d.du, d.au) else {
            return Err(refus(RefusMetier::Conflit, "le dossier n'a pas de dates"));
        };
        let motif = b
            .motif_correction
            .as_deref()
            .map(str::trim)
            .filter(|m| !m.is_empty())
            .map(str::to_string);
        if motif.as_ref().is_some_and(|m| m.chars().count() > 500) {
            return Err(refus(
                RefusMetier::Invalide,
                "le motif est trop long (500 caractères au plus)",
            ));
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        if !fini(&d.etat, d.au, jour) {
            return Err(refus(
                RefusMetier::Conflit,
                "l'attestation se prépare à partir du dernier jour du stage",
            ));
        }
        let ancienne = active(&mut tx, etab, stage).await?;
        if ancienne.is_some() && motif.is_none() {
            return Err(refus(
                RefusMetier::Invalide,
                "une attestation existe déjà : dites pourquoi la remplacer",
            ));
        }
        // Un stage interrompu s'arrête au jour connu.
        let dernier = if d.etat == "interrompu" {
            au.min(jour)
        } else {
            au
        };
        let (prevus, par_semaine) = jours_prevus(&mut tx, etab, stage, du, dernier).await?;
        let (retires, arrete_le) = jours_retires(&mut tx, etab, stage, &prevus).await?;
        let prevus: Vec<NaiveDate> = prevus
            .into_iter()
            .filter(|j| !retires.contains(j))
            .collect();
        let dernier = arrete_le.map_or(dernier, |j| dernier.min(j - Duration::days(1)));
        if dernier < du {
            return Err(refus(
                RefusMetier::Conflit,
                "ce stage n'a pas commencé : il n'y a rien à attester",
            ));
        }
        let absents: BTreeSet<NaiveDate> = match &b.jours_absents {
            Some(l) => {
                if l.iter().any(|j| !prevus.contains(j)) {
                    return Err(refus(
                        RefusMetier::Invalide,
                        "un jour d'absence n'est pas un jour prévu du stage",
                    ));
                }
                l.iter().copied().collect()
            }
            None => {
                let l: Vec<(NaiveDate,)> = sqlx::query_as(
                    "SELECT DISTINCT jour FROM ent_stage_signalement
                      WHERE etablissement_id = $1 AND stage_id = $2 AND type = 'absence'",
                )
                .bind(etab)
                .bind(stage)
                .fetch_all(&mut *tx)
                .await
                .map_err(ecriture)?;
                l.into_iter()
                    .map(|x| x.0)
                    .filter(|j| prevus.contains(j))
                    .collect()
            }
        };
        let absents: Vec<NaiveDate> = absents.into_iter().collect();
        let effectifs = prevus.len().saturating_sub(absents.len());
        let effectifs = i32::try_from(effectifs).unwrap_or(0);
        let semaines =
            effectifs.saturating_mul(10) / i32::try_from(par_semaine.max(1)).unwrap_or(5);
        let fiche = charger(&mut tx, etab, stage).await?;
        let activites: Vec<String> = b
            .activites
            .clone()
            .unwrap_or_else(|| fiche.activites.clone())
            .iter()
            .map(|x| x.trim().to_string())
            .filter(|x| !x.is_empty())
            .collect();
        if activites.len() > MAX_ACTIVITES || activites.iter().any(|x| x.chars().count() > 300) {
            return Err(refus(
                RefusMetier::Invalide,
                "trente activités au plus, de 300 caractères",
            ));
        }
        let entreprise = fiche
            .entreprise_id
            .ok_or_else(|| refus(RefusMetier::Conflit, "organisme absent"))?;
        let contact = fiche
            .tuteur_contact_id
            .ok_or_else(|| refus(RefusMetier::Conflit, "le dossier n'a pas de tuteur"))?;
        let org: (String, String, String) = sqlx::query_as(
            "SELECT raison_sociale, COALESCE(siret, ''), COALESCE(adresse, '') FROM ent_entreprise
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(entreprise)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        let tuteur: Option<(String, Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT trim(concat_ws(' ', prenom, nom)), email, telephone FROM ent_entreprise_contact
              WHERE etablissement_id = $1 AND id = $2 AND actif",
        )
        .bind(etab)
        .bind(contact)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (tuteur, email, telephone) = tuteur.ok_or_else(introuvable)?;
        let canal = email.or(telephone).ok_or_else(|| {
            refus(
                RefusMetier::Conflit,
                "le tuteur n'a ni adresse électronique ni mobile",
            )
        })?;
        let (naissance,): (Option<NaiveDate>,) = sqlx::query_as(
            "SELECT date_naissance FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(d.eleve_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        let (dispositif,): (String,) =
            sqlx::query_as("SELECT libelle FROM ref_stage_dispositif WHERE code = $1")
                .bind(&fiche.dispositif_code)
                .fetch_one(&mut *tx)
                .await
                .map_err(ecriture)?;
        fin(tx).await?;

        let eleve = format!("{} {}", fiche.eleve_prenom, fiche.eleve_nom);
        let mut donnees: Vec<DonneeRendu> = [
            ("eleve.nom", eleve.clone()),
            (
                "eleve.naissance",
                naissance.map(jour_fr).unwrap_or_default(),
            ),
            ("eleve.classe", fiche.classe.clone().unwrap_or_default()),
            ("organisme.nom", org.0.clone()),
            ("organisme.siret", org.1),
            ("organisme.adresse", org.2),
            ("organisme.tuteur", tuteur.clone()),
            ("stage.dispositif", dispositif),
            ("stage.du", jour_fr(du)),
            ("stage.au", jour_fr(dernier)),
            ("stage.jours_prevus", prevus.len().to_string()),
            ("stage.jours_effectifs", effectifs.to_string()),
            ("stage.semaines", semaines_fr(non_neg(semaines))),
        ]
        .into_iter()
        .filter(|(_, v)| !v.trim().is_empty())
        .map(|(cle, valeur)| DonneeRendu {
            cle: cle.to_string(),
            valeur,
        })
        .collect();
        donnees.extend(absents.iter().enumerate().map(|(i, j)| DonneeRendu {
            cle: format!("absence.{i:03}"),
            valeur: jour_fr(*j),
        }));
        donnees.extend(activites.iter().enumerate().map(|(i, x)| DonneeRendu {
            cle: format!("activite.{i:03}"),
            valeur: x.clone(),
        }));
        // Le droit métier est vérifié ci-dessus : le référent n'a pas à émettre des documents en général.
        let document = self
            .emettre_document_verifie(
                a,
                DemandeEmission {
                    nature_code: ATTESTATION_STAGE.code.to_string(),
                    sujet: SujetDoc::Eleve(d.eleve_id),
                    titre: format!("Attestation de stage — {eleve}"),
                    annee_scolaire_id: None,
                    donnees,
                    destinataires: vec![],
                    source: Some(("stages".into(), "stage".into(), stage)),
                    au_nom_de_agent_id: None,
                    langue: "fr".into(),
                },
                moteur,
            )
            .await?;
        let lance = self
            .lancer_circuit_service(
                a,
                DemandeCircuit {
                    document_id: document.document_id,
                    ordre: Some(Ordre::Parallele),
                    echeance: Some(jour + Duration::days(DELAI_SIGNATURE_JOURS)),
                    titulaires_de_l_eleve: false,
                    signataires: vec![SignataireDemande::externe(Externe {
                        nom: tuteur,
                        organisation: Some(org.0.chars().take(120).collect()),
                        telephone: canal,
                    })],
                },
            )
            .await;
        let lance = match lance {
            Ok(l) => l,
            Err(e) => {
                let _ = self
                    .annuler_document_for_actor(a, document.document_id, "signature non lancée")
                    .await;
                return Err(e);
            }
        };

        let ecrit: R<()> = async {
            let mut tx = tenant(self.pool(), etab).await?;
            if let Some(x) = &ancienne {
                annuler_document_tx(&mut tx, a, x.document_id, x.circuit_id, d.eleve_id, motif.as_deref().unwrap_or(""))
                    .await?;
                sqlx::query("UPDATE ent_stage_attestation SET etat = 'remplacee' WHERE etablissement_id = $1 AND id = $2")
                    .bind(etab)
                    .bind(x.id)
                    .execute(&mut *tx)
                    .await
                    .map_err(ecriture)?;
            }
            sqlx::query(
                "INSERT INTO ent_stage_attestation
                    (id, etablissement_id, stage_id, numero, document_id, circuit_id, contact_id, jours_prevus,
                     jours_effectifs, jours_absents, semaines_dixiemes, activites, motif_correction, cree_par)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(stage)
            .bind(ancienne.as_ref().map_or(1, |x| x.numero + 1))
            .bind(document.document_id)
            .bind(lance.circuit_id)
            .bind(contact)
            .bind(i32::try_from(prevus.len()).unwrap_or(0))
            .bind(effectifs)
            .bind(&absents)
            .bind(semaines)
            .bind(&activites)
            .bind(&motif)
            .bind(a.user_id)
            .execute(&mut *tx)
            .await
            .map_err(ecriture)?;
            let moi = personne_de(&mut tx, etab, a.user_id).await?;
            journaliser(&mut tx, etab, stage, "attestation_preparee", None, None, motif.as_deref(), moi).await?;
            fin(tx).await
        }
        .await;
        if let Err(e) = ecrit {
            let _ = self
                .annuler_document_for_actor(a, document.document_id, "attestation non enregistrée")
                .await;
            return Err(e);
        }
        // Le tuteur retrouve l'attestation sur sa page de suivi ; sans courriel, le papier reste possible.
        if let Err(e) = self
            .envoyer_lien_tuteur(etab, stage, Some(a.user_id), base_url)
            .await
        {
            tracing::warn!("stages : attestation prête, lien du tuteur non envoyé : {e}");
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let l = active(&mut tx, etab, stage)
            .await?
            .ok_or_else(introuvable)?;
        let r = dto(&mut tx, etab, l).await?;
        fin(tx).await?;
        Ok(r)
    }

    /// Circuit complet : l'attestation passe signée et rejoint le coffre de l'élève. Sans effet sinon.
    async fn suites_attestation_stage(&self, etab: Uuid, stage: Uuid) -> R<()> {
        let mut tx = tenant(self.pool(), etab).await?;
        let Some(l) = active(&mut tx, etab, stage)
            .await?
            .filter(|l| l.etat == "a_signer")
        else {
            return Ok(());
        };
        if charger_circuit(&mut tx, etab, l.circuit_id, false)
            .await?
            .etat
            != "complet"
        {
            return Ok(());
        }
        let r = sqlx::query(
            "UPDATE ent_stage_attestation SET etat = 'signee', signee_le = now()
              WHERE etablissement_id = $1 AND id = $2 AND etat = 'a_signer'",
        )
        .bind(etab)
        .bind(l.id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if r.rows_affected() != 1 {
            return Ok(());
        }
        let (eleve,): (Uuid,) = sqlx::query_as(
            "SELECT eleve_id FROM ent_stage WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(stage)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        let a = Acteur {
            etablissement_id: etab,
            user_id: l.cree_par,
            role: "administratif",
        };
        crate::documents_coffre::ranger_signe_au_coffre(
            &mut tx,
            &a,
            l.document_id,
            l.circuit_id,
            eleve,
        )
        .await?;
        journaliser(
            &mut tx,
            etab,
            stage,
            "attestation_signee",
            None,
            None,
            None,
            None,
        )
        .await?;
        evenement(
            &mut tx,
            etab,
            EV_SIGNEE,
            stage,
            Uuid::nil(),
            json!({ "stage_id": stage }),
        )
        .await?;
        fin(tx).await
    }

    async fn contestations_stage(&self, etab: Uuid, stage: Uuid) -> R<Vec<ContestationStageDto>> {
        let mut tx = tenant(self.pool(), etab).await?;
        let l = sqlx::query(
            "SELECT id, auteur, jours, motif, etat, reponse FROM ent_stage_contestation
              WHERE etablissement_id = $1 AND stage_id = $2 ORDER BY cree_le DESC LIMIT 50",
        )
        .bind(etab)
        .bind(stage)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        Ok(l.iter()
            .map(|r| ContestationStageDto {
                id: r.get("id"),
                auteur: r.get("auteur"),
                jours: r.get("jours"),
                motif: r.get("motif"),
                etat: r.get("etat"),
                reponse: r.get("reponse"),
            })
            .collect())
    }

    pub async fn attestation_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
    ) -> R<DossierAttestationDto> {
        let (_, droits) = self.droits_suivi(a, stage).await?;
        if !droits.lire {
            return Err(EntDbError::Forbidden);
        }
        let etab = a.etablissement_id;
        // Signature posée hors de ce module (parapheur, contrôle d'un papier) : le dossier suit ici.
        if let Err(e) = self.suites_attestation_stage(etab, stage).await {
            tracing::warn!("stages : suites de l'attestation en échec : {e}");
        }
        let mut tx = tenant(self.pool(), etab).await?;
        let attestation = match active(&mut tx, etab, stage).await? {
            Some(l) => Some(dto(&mut tx, etab, l).await?),
            None => None,
        };
        fin(tx).await?;
        Ok(DossierAttestationDto {
            attestation,
            contestations: self.contestations_stage(etab, stage).await?,
            peut_preparer: droits.suivre || droits.valider,
        })
    }

    /// STG-285 sur papier : le scan signé par l'organisme vaut signature ; l'agent qui l'enregistre en atteste.
    pub async fn papier_attestation_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: PapierAttestationBody,
        ctx: &ContexteSignature<'_>,
    ) -> R<()> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesPreparer)
            .await?;
        if b.fichier_base64.len() > PAPIER_MAX_BASE64 {
            return Err(refus(
                RefusMetier::Invalide,
                "fichier trop volumineux (15 Mio au plus)",
            ));
        }
        let octets = base64::engine::general_purpose::STANDARD
            .decode(b.fichier_base64.trim())
            .map_err(|_| refus(RefusMetier::Invalide, "fichier illisible"))?;
        let mut tx = tenant(self.pool(), etab).await?;
        let l = active(&mut tx, etab, stage)
            .await?
            .filter(|l| l.etat == "a_signer")
            .ok_or_else(|| {
                refus(
                    RefusMetier::Conflit,
                    "aucune attestation n'attend de signature",
                )
            })?;
        let (sid, etat, _) = signataire(&mut tx, etab, l.circuit_id).await?;
        fin(tx).await?;
        if etat != "invite" {
            return Err(refus(
                RefusMetier::Conflit,
                "cette signature n'est plus attendue",
            ));
        }
        self.deposer_papier_for_actor(a, sid, &octets).await?;
        self.controler_papier_for_actor(a, ctx, sid, DecisionPapier::Valider)
            .await?;
        self.suites_attestation_stage(etab, stage).await
    }

    async fn pdf_attestation(&self, etab: Uuid, stage: Uuid) -> R<Vec<u8>> {
        let mut tx = tenant(self.pool(), etab).await?;
        let l = active(&mut tx, etab, stage)
            .await?
            .ok_or_else(introuvable)?;
        let (cle,): (String,) = sqlx::query_as(
            "SELECT COALESCE(c.pdf_signe_cle_objet, v.cle_objet)
               FROM ent_doc_circuit c
               JOIN ent_doc_version v ON v.etablissement_id = c.etablissement_id AND v.id = c.version_id
              WHERE c.etablissement_id = $1 AND c.id = $2",
        )
        .bind(etab)
        .bind(l.circuit_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?
        .ok_or_else(introuvable)?;
        fin(tx).await?;
        self.objet_get(&cle).await
    }

    /// Le PDF : établissement, élève ou responsable.
    pub async fn pdf_attestation_stage_for_actor(&self, a: &Acteur<'_>, stage: Uuid) -> R<Vec<u8>> {
        let (_, droits) = self.droits_suivi(a, stage).await?;
        if !droits.lire {
            self.mon_stage(a, stage).await?;
        }
        self.pdf_attestation(a.etablissement_id, stage).await
    }

    // ─────────────── Contestation (STG-286) ───────────────

    pub async fn contester_attestation_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: ContesterAttestationBody,
    ) -> R<()> {
        let (d, droits) = self.droits_suivi(a, stage).await?;
        let auteur = if droits.suivre {
            "referent"
        } else if self.mon_stage(a, stage).await?.1 {
            "eleve"
        } else {
            "responsable"
        };
        let motif = b.motif.trim().to_string();
        if motif.is_empty() || motif.chars().count() > 1000 {
            return Err(refus(
                RefusMetier::Invalide,
                "dites ce qui est inexact (1 000 caractères au plus)",
            ));
        }
        if b.jours.len() > 200
            || b.jours
                .iter()
                .any(|j| d.du.is_none_or(|du| *j < du) || d.au.is_none_or(|au| *j > au))
        {
            return Err(refus(
                RefusMetier::Invalide,
                "un jour n'est pas dans les dates du stage",
            ));
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let l = active(&mut tx, etab, stage)
            .await?
            .ok_or_else(|| refus(RefusMetier::Conflit, "aucune attestation à contester"))?;
        let (ouvertes,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_stage_contestation
              WHERE etablissement_id = $1 AND stage_id = $2 AND etat = 'ouverte'",
        )
        .bind(etab)
        .bind(stage)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        if ouvertes >= 3 {
            return Err(refus(
                RefusMetier::Conflit,
                "une contestation attend déjà une réponse",
            ));
        }
        sqlx::query(
            "INSERT INTO ent_stage_contestation
                (id, etablissement_id, stage_id, attestation_id, auteur, auteur_user_id, jours, motif)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(stage)
        .bind(l.id)
        .bind(auteur)
        .bind(a.user_id)
        .bind(&b.jours)
        .bind(&motif)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        evenement(
            &mut tx,
            etab,
            EV_CONTESTEE,
            stage,
            a.user_id,
            json!({ "stage_id": stage }),
        )
        .await?;
        let referent: Option<(Option<String>,)> = sqlx::query_as(
            "SELECT COALESCE(NULLIF(p.email, ''), u.email) FROM ent_stage s
               JOIN ent_personne p ON p.etablissement_id = s.etablissement_id AND p.id = s.referent_personne_id
               LEFT JOIN ent_user u ON u.id = p.user_id
              WHERE s.etablissement_id = $1 AND s.id = $2",
        )
        .bind(etab)
        .bind(stage)
        .fetch_optional(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        if let Some(adresse) = referent.and_then(|r| r.0).filter(|_| auteur != "referent") {
            let ecole = self.nom_etablissement_document(etab).await?;
            self.courriel(
                &adresse,
                "Une attestation de stage est contestée",
                format!("Bonjour,\n\nUne attestation de stage est contestée. Le détail est dans l'ENT, rubrique Stages.\n\n{ecole}\n"),
                Vec::<MailAttachment>::new(),
            )
            .await;
        }
        Ok(())
    }

    /// Répond à une contestation ; acceptée, l'attestation reste à préparer de nouveau avec les bons jours.
    pub async fn traiter_contestation_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        contestation: Uuid,
        b: TraiterContestationBody,
    ) -> R<()> {
        let (_, droits) = self.droits_suivi(a, stage).await?;
        if !droits.suivre && !droits.valider {
            return Err(EntDbError::Forbidden);
        }
        let reponse = b.reponse.trim();
        if reponse.is_empty() || reponse.chars().count() > 1000 {
            return Err(refus(
                RefusMetier::Invalide,
                "répondez en quelques mots (1 000 caractères au plus)",
            ));
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let r = sqlx::query(
            "UPDATE ent_stage_contestation SET etat = $4, reponse = $5, traite_par = $6, traite_le = now()
              WHERE etablissement_id = $1 AND stage_id = $2 AND id = $3 AND etat = 'ouverte'",
        )
        .bind(etab)
        .bind(stage)
        .bind(contestation)
        .bind(if b.acceptee { "acceptee" } else { "rejetee" })
        .bind(reponse)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if r.rows_affected() != 1 {
            return Err(introuvable());
        }
        fin(tx).await
    }

    // ─────────────── Organisme : lien de suivi du tuteur ───────────────

    /// L'attestation que ce lien peut voir et signer : celle préparée pour le tuteur toujours en place.
    async fn attestation_du_lien(&self, etab: Uuid, jeton: &str) -> R<(Uuid, Option<Ligne>)> {
        // Même résolution (et même 404) que le reste de la page du tuteur.
        let (stage, _) = self.resoudre_lien_tuteur(etab, jeton).await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let (tuteur,): (Option<Uuid>,) = sqlx::query_as(
            "SELECT tuteur_contact_id FROM ent_stage WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(stage)
        .fetch_one(&mut *tx)
        .await
        .map_err(ecriture)?;
        let l = active(&mut tx, etab, stage)
            .await?
            .filter(|l| Some(l.contact_id) == tuteur);
        fin(tx).await?;
        Ok((stage, l))
    }

    pub async fn lien_attestation_stage(
        &self,
        etab: Uuid,
        jeton: &str,
    ) -> R<Option<LienAttestationDto>> {
        let (_, l) = self.attestation_du_lien(etab, jeton).await?;
        let Some(l) = l else {
            return Ok(None);
        };
        let mut tx = tenant(self.pool(), etab).await?;
        let x = dto(&mut tx, etab, l).await?;
        fin(tx).await?;
        Ok(Some(LienAttestationDto {
            etat: if x.papier_a_controler {
                "papier_recu".into()
            } else {
                x.etat
            },
            jours_prevus: x.jours_prevus,
            jours_effectifs: x.jours_effectifs,
            jours_absents: x.jours_absents,
            activites: x.activites,
        }))
    }

    pub async fn lien_attestation_pdf_stage(&self, etab: Uuid, jeton: &str) -> R<Vec<u8>> {
        let (stage, l) = self.attestation_du_lien(etab, jeton).await?;
        l.ok_or_else(introuvable)?;
        self.pdf_attestation(etab, stage).await
    }

    /// Le jeton de signature du tuteur, gardé scellé par le socle 7 : il ne quitte jamais le serveur.
    async fn jeton_signature_attestation(&self, etab: Uuid, jeton: &str) -> R<(Uuid, String)> {
        let (stage, l) = self.attestation_du_lien(etab, jeton).await?;
        let l = l.filter(|l| l.etat == "a_signer").ok_or_else(introuvable)?;
        let mut tx = tenant(self.pool(), etab).await?;
        let (sid, _, scelle) = signataire(&mut tx, etab, l.circuit_id).await?;
        fin(tx).await?;
        let jeton = scelle
            .and_then(|x| {
                crate::champs_chiffres::ChampsSensibles::depuis_env()
                    .ouvrir("ent_doc_signataire", "lien_scelle", sid, &x)
                    .ok()
            })
            .ok_or_else(introuvable)?;
        Ok((stage, jeton))
    }

    pub async fn lien_attestation_code_stage(&self, etab: Uuid, jeton: &str) -> R<CodeEnvoyeDto> {
        let (_, signature) = self.jeton_signature_attestation(etab, jeton).await?;
        let (_, defi) = self
            .externe_demander_code(etab, &signature, &PortCourriel(self))
            .await?;
        Ok(CodeEnvoyeDto {
            defi_id: defi.defi_id,
            contact: defi.canal_masque,
        })
    }

    pub async fn lien_attestation_signer_stage(
        &self,
        etab: Uuid,
        jeton: &str,
        b: SignerLienBody,
        ctx: &ContexteSignature<'_>,
    ) -> R<()> {
        let (stage, signature) = self.jeton_signature_attestation(etab, jeton).await?;
        self.externe_signer_code(etab, ctx, &signature, b.defi_id, b.code.trim())
            .await?;
        // La signature est acquise : un échec ensuite ne doit pas la faire croire perdue.
        if let Err(e) = self.suites_attestation_stage(etab, stage).await {
            tracing::warn!("stages : suites de l'attestation en échec : {e}");
        }
        Ok(())
    }

    // ─────────────── Élève et responsables ───────────────

    /// Les stages suivis de l'élève connecté (ou des enfants du responsable).
    pub async fn mes_attestations_stage_for_actor(
        &self,
        a: &Acteur<'_>,
    ) -> R<Vec<MonAttestationDto>> {
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let l: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT s.id FROM ent_stage s
              WHERE s.etablissement_id = $1 AND s.etat = ANY($3)
                AND (s.eleve_id IN (SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2)
                  OR s.eleve_id IN (SELECT l.eleve_id FROM ent_eleve_lien_famille l
                                      JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
                                     WHERE l.etablissement_id = $1 AND p.user_id = $2))
              ORDER BY s.du DESC NULLS LAST LIMIT 50",
        )
        .bind(etab)
        .bind(a.user_id)
        .bind(ETATS_ATTESTATION.to_vec())
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        let jour = jour_etab(&mut tx, etab).await?;
        fin(tx).await?;
        let mut sortie = Vec::new();
        for (stage,) in l {
            // Droit du jour relu dossier par dossier (lien suspendu, interdiction).
            let Ok((d, est_eleve)) = self.mon_stage(a, stage).await else {
                continue;
            };
            if let Err(e) = self.suites_attestation_stage(etab, stage).await {
                tracing::warn!("stages : suites de l'attestation en échec : {e}");
            }
            let mut tx = tenant(self.pool(), etab).await?;
            let fiche = charger(&mut tx, etab, stage).await?;
            let attestation = match active(&mut tx, etab, stage).await? {
                Some(x) => Some(dto(&mut tx, etab, x).await?),
                None => None,
            };
            let (contestee, evalue): (bool, bool) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM ent_stage_contestation
                                 WHERE etablissement_id = $1 AND stage_id = $2 AND etat = 'ouverte'),
                        EXISTS (SELECT 1 FROM ent_stage_avis_accueil WHERE etablissement_id = $1 AND stage_id = $2)",
            )
            .bind(etab)
            .bind(stage)
            .fetch_one(&mut *tx)
            .await
            .map_err(ecriture)?;
            fin(tx).await?;
            sortie.push(MonAttestationDto {
                stage_id: stage,
                eleve: format!("{} {}", fiche.eleve_prenom, fiche.eleve_nom),
                organisme: fiche.organisme.unwrap_or_default(),
                du: d.du,
                au: d.au,
                attestation,
                contestation_en_cours: contestee,
                peut_evaluer_accueil: est_eleve && !evalue && fini(&d.etat, d.au, jour),
                // L'avis de l'élève ne regarde pas ses responsables.
                accueil_evalue: est_eleve && evalue,
            });
        }
        Ok(sortie)
    }

    /// STG-289 (L124-4) : l'élève seul, une fois, à la fin du stage.
    pub async fn evaluer_accueil_eleve_for_actor(
        &self,
        a: &Acteur<'_>,
        stage: Uuid,
        b: AvisAccueilBody,
    ) -> R<()> {
        let (d, est_eleve) = self.mon_stage(a, stage).await?;
        if !est_eleve {
            return Err(EntDbError::Forbidden);
        }
        let notes = [b.accueil, b.encadrement, b.activites, b.securite];
        if notes.iter().any(|n| !(1..=4).contains(n)) {
            return Err(refus(
                RefusMetier::Invalide,
                "répondez aux quatre questions",
            ));
        }
        let commentaire = b
            .commentaire
            .as_deref()
            .map(str::trim)
            .filter(|c| !c.is_empty());
        if commentaire.is_some_and(|c| c.chars().count() > 1000) {
            return Err(refus(
                RefusMetier::Invalide,
                "le commentaire est trop long (1 000 caractères au plus)",
            ));
        }
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        if !ETATS_ATTESTATION.contains(&d.etat.as_str()) || !fini(&d.etat, d.au, jour) {
            return Err(refus(
                RefusMetier::Conflit,
                "cette évaluation s'ouvre à la fin du stage",
            ));
        }
        let r = sqlx::query(
            "INSERT INTO ent_stage_avis_accueil
                (id, etablissement_id, stage_id, eleve_id, accueil, encadrement, activites, securite, recommande, commentaire)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)
             ON CONFLICT (etablissement_id, stage_id) DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(stage)
        .bind(d.eleve_id)
        .bind(i16::from(b.accueil))
        .bind(i16::from(b.encadrement))
        .bind(i16::from(b.activites))
        .bind(i16::from(b.securite))
        .bind(b.recommande)
        .bind(commentaire)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        if r.rows_affected() != 1 {
            return Err(refus(
                RefusMetier::Conflit,
                "vous avez déjà répondu pour ce stage",
            ));
        }
        // L'événement ne porte ni note ni texte.
        evenement(
            &mut tx,
            etab,
            EV_ACCUEIL,
            stage,
            a.user_id,
            json!({ "stage_id": stage }),
        )
        .await?;
        fin(tx).await
    }

    // ─────────────── Établissement : accueil et semaines ───────────────

    async fn exiger_lecture_stages(&self, a: &Acteur<'_>) -> R<()> {
        if self
            .peut_lire_stages_etablissement(a.etablissement_id, a.user_id, a.role)
            .await?
            || self
                .a_action_etablissement(
                    a.etablissement_id,
                    a.user_id,
                    a.role,
                    Action::StagesPreparer,
                )
                .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    pub async fn accueil_organismes_stage_for_actor(
        &self,
        a: &Acteur<'_>,
    ) -> R<Vec<AccueilOrganismeDto>> {
        self.exiger_lecture_stages(a).await?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let l = sqlx::query(
            "SELECT o.id, o.raison_sociale, count(*) AS n,
                    round(avg(v.accueil) * 10)::int AS accueil, round(avg(v.encadrement) * 10)::int AS encadrement,
                    round(avg(v.activites) * 10)::int AS activites, round(avg(v.securite) * 10)::int AS securite,
                    count(*) FILTER (WHERE v.recommande) AS oui,
                    array_agg(v.commentaire ORDER BY v.commentaire) FILTER (WHERE v.commentaire IS NOT NULL) AS commentaires
               FROM ent_stage_avis_accueil v
               JOIN ent_stage s ON s.etablissement_id = v.etablissement_id AND s.id = v.stage_id
               JOIN ent_entreprise o ON o.etablissement_id = s.etablissement_id AND o.id = s.entreprise_id
              WHERE v.etablissement_id = $1
              GROUP BY o.id, o.raison_sociale ORDER BY o.raison_sociale LIMIT 500",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        Ok(l.iter()
            .map(|r| AccueilOrganismeDto {
                organisme_id: r.get("id"),
                organisme: r.get("raison_sociale"),
                reponses: u32::try_from(r.get::<i64, _>("n")).unwrap_or(0),
                accueil: non_neg(r.get("accueil")),
                encadrement: non_neg(r.get("encadrement")),
                activites: non_neg(r.get("activites")),
                securite: non_neg(r.get("securite")),
                recommandent: u32::try_from(r.get::<i64, _>("oui")).unwrap_or(0),
                commentaires: r
                    .get::<Option<Vec<String>>, _>("commentaires")
                    .unwrap_or_default(),
            })
            .collect())
    }

    /// Les classes qui ont des périodes en entreprise ou des semaines dues.
    pub async fn classes_semaines_stage_for_actor(&self, a: &Acteur<'_>) -> R<Vec<ClasseStageDto>> {
        self.exiger_lecture_stages(a).await?;
        let etab = a.etablissement_id;
        let mut tx = tenant(self.pool(), etab).await?;
        let l: Vec<(String,)> = sqlx::query_as(
            "SELECT e.classe FROM ent_stage s
               JOIN ent_eleve e ON e.etablissement_id = s.etablissement_id AND e.id = s.eleve_id
              WHERE s.etablissement_id = $1 AND s.dispositif_code = $2 AND e.classe IS NOT NULL
             UNION SELECT classe FROM ent_stage_semaines_dues WHERE etablissement_id = $1
             ORDER BY 1 LIMIT 200",
        )
        .bind(etab)
        .bind(DISPOSITIF_EXAMEN)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        Ok(l.into_iter()
            .map(|(c,)| ClasseStageDto { classe: c })
            .collect())
    }

    pub async fn semaines_classe_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        classe: &str,
    ) -> R<SemainesClasseDto> {
        self.exiger_lecture_stages(a).await?;
        let etab = a.etablissement_id;
        let certifier = self
            .a_action_etablissement(etab, a.user_id, a.role, Action::StagesParametrer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let jour = jour_etab(&mut tx, etab).await?;
        let dues: Option<(i16,)> =
            sqlx::query_as("SELECT semaines FROM ent_stage_semaines_dues WHERE etablissement_id = $1 AND classe = $2")
                .bind(etab)
                .bind(classe)
                .fetch_optional(&mut *tx)
                .await
                .map_err(ecriture)?;
        let dues = dues.and_then(|d| u16::try_from(d.0).ok());
        let l = sqlx::query(
            "SELECT e.id, e.prenom || ' ' || e.nom AS eleve,
                    COALESCE(x.semaines, 0)::bigint AS semaines, COALESCE(x.jours, 0)::bigint AS jours,
                    (SELECT count(*) FROM ent_stage s
                      WHERE s.etablissement_id = e.etablissement_id AND s.eleve_id = e.id AND s.dispositif_code = $3
                        AND s.etat = ANY($4) AND (s.au < $5 OR s.etat IN ('rompu', 'termine', 'evalue', 'clos'))
                        AND NOT EXISTS (SELECT 1 FROM ent_stage_arret r
                                         WHERE r.etablissement_id = s.etablissement_id AND r.stage_id = s.id
                                           AND r.type = 'rupture' AND r.du <= s.du)
                        AND NOT EXISTS (SELECT 1 FROM ent_stage_attestation t
                                         WHERE t.etablissement_id = s.etablissement_id AND t.stage_id = s.id
                                           AND t.etat = 'signee')) AS manquantes,
                    c.certifie_le::date AS certifie_le, c.semaines_dixiemes AS certifiees
               FROM ent_eleve e
               LEFT JOIN LATERAL (
                    SELECT sum(t.semaines_dixiemes) AS semaines, sum(t.jours_effectifs) AS jours
                      FROM ent_stage s
                      JOIN ent_stage_attestation t ON t.etablissement_id = s.etablissement_id AND t.stage_id = s.id
                       AND t.etat = 'signee'
                     WHERE s.etablissement_id = e.etablissement_id AND s.eleve_id = e.id AND s.dispositif_code = $3) x ON true
               LEFT JOIN LATERAL (
                    SELECT certifie_le, semaines_dixiemes FROM ent_stage_decompte d
                     WHERE d.etablissement_id = e.etablissement_id AND d.eleve_id = e.id
                     ORDER BY certifie_le DESC LIMIT 1) c ON true
              WHERE e.etablissement_id = $1 AND e.classe = $2
              ORDER BY e.nom, e.prenom LIMIT 100",
        )
        .bind(etab)
        .bind(classe)
        .bind(DISPOSITIF_EXAMEN)
        .bind(ETATS_ATTESTATION.to_vec())
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await?;
        let eleves = l
            .iter()
            .map(|r| {
                let semaines = u32::try_from(r.get::<i64, _>("semaines")).unwrap_or(0);
                let certifiees: Option<i32> = r.get("certifiees");
                SemainesEleveDto {
                    eleve_id: r.get("id"),
                    eleve: r.get("eleve"),
                    semaines_dixiemes: semaines,
                    jours_effectifs: u32::try_from(r.get::<i64, _>("jours")).unwrap_or(0),
                    attestations_manquantes: u32::try_from(r.get::<i64, _>("manquantes"))
                        .unwrap_or(0),
                    manquantes_dixiemes: dues
                        .map_or(0, |d| (u32::from(d) * 10).saturating_sub(semaines)),
                    certifie_le: r.get("certifie_le"),
                    certification_perimee: certifiees.is_some_and(|c| non_neg(c) != semaines),
                }
            })
            .collect();
        Ok(SemainesClasseDto {
            semaines_dues: dues,
            eleves,
            peut_certifier: certifier,
        })
    }

    pub async fn fixer_semaines_dues_stage_for_actor(
        &self,
        a: &Acteur<'_>,
        classe: &str,
        b: SemainesDuesBody,
    ) -> R<()> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesParametrer)
            .await?;
        let classe = classe.trim();
        if classe.is_empty() || classe.chars().count() > 40 || !(1..=60).contains(&b.semaines) {
            return Err(refus(RefusMetier::Invalide, "indiquez de 1 à 60 semaines"));
        }
        let mut tx = tenant(self.pool(), etab).await?;
        sqlx::query(
            "INSERT INTO ent_stage_semaines_dues (id, etablissement_id, classe, semaines, maj_par)
             VALUES ($1,$2,$3,$4,$5)
             ON CONFLICT (etablissement_id, classe) DO UPDATE SET semaines = $4, maj_par = $5, maj_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(classe)
        .bind(i16::try_from(b.semaines).unwrap_or(1))
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        fin(tx).await
    }

    /// STG-287 et STG-288 : certifie ce que les attestations signées établissent aujourd'hui.
    pub async fn certifier_decompte_stage_for_actor(&self, a: &Acteur<'_>, eleve: Uuid) -> R<()> {
        let etab = a.etablissement_id;
        self.exiger_stage(etab, a.user_id, a.role, Action::StagesParametrer)
            .await?;
        let mut tx = tenant(self.pool(), etab).await?;
        let (classe,): (Option<String>,) =
            sqlx::query_as("SELECT classe FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(eleve)
                .fetch_optional(&mut *tx)
                .await
                .map_err(ecriture)?
                .ok_or_else(introuvable)?;
        let l: Vec<(Uuid, i32, i32)> = sqlx::query_as(
            "SELECT t.id, t.semaines_dixiemes, t.jours_effectifs FROM ent_stage s
               JOIN ent_stage_attestation t ON t.etablissement_id = s.etablissement_id AND t.stage_id = s.id
              WHERE s.etablissement_id = $1 AND s.eleve_id = $2 AND s.dispositif_code = $3 AND t.etat = 'signee'",
        )
        .bind(etab)
        .bind(eleve)
        .bind(DISPOSITIF_EXAMEN)
        .fetch_all(&mut *tx)
        .await
        .map_err(ecriture)?;
        if l.is_empty() {
            return Err(refus(
                RefusMetier::Conflit,
                "aucune attestation signée à certifier",
            ));
        }
        let semaines: i32 = l.iter().map(|x| x.1).sum();
        let jours: i32 = l.iter().map(|x| x.2).sum();
        let attestations: Vec<Uuid> = l.iter().map(|x| x.0).collect();
        let dues: Option<(i16,)> =
            sqlx::query_as("SELECT semaines FROM ent_stage_semaines_dues WHERE etablissement_id = $1 AND classe = $2")
                .bind(etab)
                .bind(classe)
                .fetch_optional(&mut *tx)
                .await
                .map_err(ecriture)?;
        let dues = dues.map(|d| d.0);
        sqlx::query(
            "INSERT INTO ent_stage_decompte
                (id, etablissement_id, eleve_id, semaines_dixiemes, jours_effectifs, semaines_dues, attestations, certifie_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(semaines)
        .bind(jours)
        .bind(dues)
        .bind(&attestations)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(ecriture)?;
        evenement(
            &mut tx,
            etab,
            EV_CERTIFIE,
            eleve,
            a.user_id,
            json!({ "eleve_id": eleve }),
        )
        .await?;
        if dues.is_some_and(|d| semaines < i32::from(d) * 10) {
            evenement(
                &mut tx,
                etab,
                EV_MANQUANTES,
                eleve,
                a.user_id,
                json!({ "eleve_id": eleve }),
            )
            .await?;
        }
        fin(tx).await
    }
}
