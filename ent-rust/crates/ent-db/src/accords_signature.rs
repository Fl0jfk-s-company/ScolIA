//! Socle 18, lot FO3 « écrans de signature » (migration 7208) : la famille signe là où un accord exige une preuve.
//!
//! 1. **Préparer** : avec ses choix, le décideur reçoit un document (texte français de la version en cours et ses
//!    réponses) et un circuit de signature du socle 7 dont il est le seul signataire.
//! 2. **Signer** : par les routes `/signatures/*` existantes (clé d'accès ; code SMS si l'objet n'exige pas S2).
//! 3. **Conclure** : la décision enregistrée reprend **les choix écrits dans le document**, avec la signature pour preuve
//!    ([`PgEnt::accords_decider_signe`], qui recontrôle tout). Rien n'est simulé : sans cachet, pas de document ; sans
//!    signature, pas de décision. Un refus complet ne demande aucune signature.

use chrono::{DateTime, Utc};
use ent_pdf::{Bloc, Contenu, Gabarit, Habillage, Meta};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::accords::{ChoixUsage, DecisionSaisie, MaDecision};
use crate::accords_service::{introuvable, Preuve};
use crate::accords_verifier::{objet_par_code, version_en_cours};
use crate::documents::{DemandeRendu, DonneeRendu, ErreurRendu, ACCORD_FAMILLE};
use crate::documents_natures::est_majeur;
use crate::documents_repo::{DemandeEmission, Moteur, SujetDoc};
use crate::documents_signature::{
    evaluer_mode, menu, nature_signature, ModeSignature, RoleSignataire,
};
use crate::documents_signature_repo::{
    reglage_menu, titulaire_en_droit, DemandeCircuit, SignataireDemande,
};
use crate::notifications::db;
use crate::ref_commun::Acteur;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use sqlx::PgConnection;

/// Taille d'un morceau de texte confié au moteur (les données d'un document sont bornées).
const MORCEAU: usize = 800;

#[derive(Debug, Clone, Serialize)]
pub struct DemandeSignatureVue {
    /// Absent quand la réponse a été enregistrée sans signature (refus complet).
    pub demande_id: Option<Uuid>,
    pub signataire_id: Option<Uuid>,
    pub document_id: Option<Uuid>,
    /// `passkey`, `code_sms`.
    pub modes: Vec<String>,
    /// La signature est déjà faite : il reste à conclure.
    pub signee: bool,
    pub enregistree: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ConclusionSaisie {
    pub demande_id: Uuid,
}

/// Forme canonique des choix : triés par code.
pub fn choix_encodes(usages: &[ChoixUsage]) -> String {
    let mut l: Vec<String> = usages
        .iter()
        .map(|u| format!("{}={}", u.code, u8::from(u.accorde)))
        .collect();
    l.sort();
    l.join(",")
}

pub fn choix_decodes(t: &str) -> Vec<ChoixUsage> {
    t.split(',')
        .filter_map(|p| p.split_once('='))
        .map(|(c, v)| ChoixUsage {
            code: c.to_string(),
            accorde: v == "1",
        })
        .collect()
}

/// Découpe sans couper un caractère.
pub fn morceaux(texte: &str, taille: usize) -> Vec<String> {
    let c: Vec<char> = texte.chars().collect();
    c.chunks(taille.max(1))
        .map(|m| m.iter().collect())
        .collect()
}

/// Les modes proposés selon la preuve exigée : S2 ne s'obtient que par clé d'accès.
pub fn modes_pour(preuve_min: &str) -> Vec<ModeSignature> {
    if preuve_min == "S2" {
        vec![ModeSignature::Passkey]
    } else {
        vec![ModeSignature::Passkey, ModeSignature::CodeSms]
    }
}

/// Rendu du document « accord de la famille » (branché dans `documents_pdf`).
pub(crate) fn rendre(d: &DemandeRendu<'_>) -> Result<Vec<u8>, ErreurRendu> {
    let une = |cle: &str| {
        d.donnees
            .iter()
            .find(|x| x.cle == cle)
            .map_or("", |x| x.valeur.as_str())
    };
    let suite = |prefixe: &str| -> Vec<String> {
        let mut l: Vec<(&str, &str)> = d
            .donnees
            .iter()
            .filter(|x| x.cle.starts_with(prefixe))
            .map(|x| (x.cle.as_str(), x.valeur.as_str()))
            .collect();
        l.sort();
        l.into_iter().map(|(_, v)| v.to_string()).collect()
    };
    let texte = suite("accord.texte.").concat();
    let choix = suite("accord.choix.");
    if texte.is_empty() || choix.is_empty() || une("accord.eleve").is_empty() {
        return Err(ErreurRendu::Impossible(
            "texte, réponses ou élève absents de l'accord".into(),
        ));
    }
    let mut h = match d.habillage {
        Some(h) => h.clone(),
        None => Habillage::simple(d.entite_raison_sociale),
    };
    h.etablissement = d.entite_raison_sociale.to_string();
    let mut blocs = vec![Bloc::Champs(vec![
        ("Élève".to_string(), une("accord.eleve").to_string()),
        ("Objet".to_string(), une("accord.objet").to_string()),
        (
            "Version du texte".to_string(),
            une("accord.version").to_string(),
        ),
    ])];
    blocs.extend(
        texte
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| Bloc::Paragraphe(l.to_string())),
    );
    blocs.push(Bloc::SousTitre("Ma réponse".into()));
    blocs.push(Bloc::Liste(choix));
    let contenu = Contenu {
        gabarit: Gabarit::Attestation,
        titre: d.nature.libelle.to_string(),
        reference: Some(format!(
            "N° {} — version {}",
            d.numero_affiche, d.numero_version
        )),
        lieu_date: Some(format!("Établi le {}.", d.date_emission)),
        blocs,
        ..Contenu::default()
    };
    let meta = Meta {
        titre: d.nature.libelle.to_string(),
        auteur: d.entite_raison_sociale.to_string(),
        creation: None,
    };
    Ok(ent_pdf::rendre_document(meta, &h, &contenu))
}

impl PgEnt {
    /// Prépare le document à signer (ou enregistre directement un refus complet, qui ne demande aucune signature).
    pub async fn accords_preparer_signature(
        &self,
        a: &Acteur<'_>,
        d: DecisionSaisie,
        moteur: &Moteur<'_>,
    ) -> Result<DemandeSignatureVue, EntDbError> {
        let etab = a.etablissement_id;
        if d.usages.is_empty() || d.usages.len() > 40 {
            return Err(EntDbError::SaisieInvalide("au moins un usage (40 au plus)"));
        }
        if d.usages.iter().all(|u| !u.accorde) {
            self.accords_decider_signe(etab, a.user_id, d, Uuid::nil())
                .await?;
            return Ok(DemandeSignatureVue {
                demande_id: None,
                signataire_id: None,
                document_id: None,
                modes: Vec::new(),
                signee: false,
                enregistree: true,
            });
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let o = objet_par_code(&mut tx, etab, &d.objet_code)
            .await?
            .ok_or_else(introuvable)?;
        if !o.actif {
            return Err(EntDbError::ConflitDossier("cet accord n'est plus demandé"));
        }
        if o.preuve_min == "S0" || o.sujet_type != "eleve" {
            return Err(EntDbError::ConflitDossier(
                "cet accord ne demande pas de document à signer",
            ));
        }
        let eleve = d
            .eleve_id
            .ok_or(EntDbError::SaisieInvalide("élève requis pour cet accord"))?;
        // Même calcul que la décision : on n'émet rien pour qui n'a pas qualité.
        self.qualite_decideur(&mut tx, etab, a.user_id, eleve, &o, jour, false)
            .await?
            .ok_or_else(introuvable)?;
        let (version_id, numero, texte, ..) = version_en_cours(&mut tx, etab, o.id)
            .await?
            .ok_or(EntDbError::ConflitDossier("aucune version publiée"))?;
        let couverts: Vec<(String, String)> = sqlx::query_as(
            "SELECT u.code, u.libelle FROM ent_acc_version_usage vu
               JOIN ent_acc_usage u ON u.etablissement_id = vu.etablissement_id AND u.id = vu.usage_id
              WHERE vu.etablissement_id = $1 AND vu.version_id = $2 AND NOT u.mission ORDER BY u.ordre, u.code",
        )
        .bind(etab)
        .bind(version_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut lignes = Vec::new();
        for u in &d.usages {
            let Some((_, libelle)) = couverts.iter().find(|(c, _)| *c == u.code) else {
                return Err(EntDbError::SaisieInvalide(
                    "usage non couvert par la version en cours",
                ));
            };
            lignes.push(format!(
                "{libelle} : {}",
                if u.accorde { "j'autorise" } else { "je refuse" }
            ));
        }
        let choix = choix_encodes(&d.usages);
        let modes = modes_pour(&o.preuve_min);
        // Seuls les modes que le menu de l'établissement admet : la brique refuserait les autres.
        let nature = nature_signature(ACCORD_FAMILLE.code)
            .ok_or(EntDbError::ConflitDossier("ce document ne se signe pas"))?;
        let reglage = reglage_menu(&mut tx, etab, nature.code).await?;
        let menu_eff = menu(nature, reglage.as_ref());
        let modes: Vec<ModeSignature> = modes
            .into_iter()
            .filter(|m| evaluer_mode(nature, &menu_eff, *m).is_ok())
            .collect();
        if modes.is_empty() {
            return Err(EntDbError::ConflitDossier(
                "l'établissement n'a activé aucun mode de signature suffisant pour cet accord : contactez-le",
            ));
        }
        let codes_modes: Vec<String> = modes.iter().map(|m| m.code().to_string()).collect();
        // Une demande identique encore ouverte (ou signée et pas conclue) se reprend : pas de second document.
        let reprise: Option<(Uuid, Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT p.id, p.signataire_id, p.document_id, g.etat
               FROM ent_acc_signature_demande p
               JOIN ent_doc_signataire g ON g.etablissement_id = p.etablissement_id AND g.id = p.signataire_id
               JOIN ent_doc_circuit c ON c.etablissement_id = g.etablissement_id AND c.id = g.circuit_id
              WHERE p.etablissement_id = $1 AND p.demandeur_user_id = $2 AND p.version_id = $3
                AND p.sujet_eleve_id = $4 AND p.choix = $5 AND c.etat IN ('ouvert', 'complet')
                AND g.etat IN ('invite', 'signe')
                AND NOT EXISTS (SELECT 1 FROM ent_acc_preuve x JOIN ent_doc_signature s
                        ON s.etablissement_id = x.etablissement_id AND s.id = x.signature_id
                      WHERE s.etablissement_id = p.etablissement_id AND s.signataire_id = p.signataire_id)
                AND p.conclue_le IS NULL
                AND NOT EXISTS (SELECT 1 FROM ent_doc_signature s
                        JOIN ent_acc_decision x ON x.etablissement_id = s.etablissement_id AND x.objet_id = p.objet_id
                             AND x.decideur_user_id = p.demandeur_user_id AND x.sujet_eleve_id = p.sujet_eleve_id
                             AND x.decide_le > s.horodatage_serveur
                      WHERE s.etablissement_id = p.etablissement_id AND s.signataire_id = p.signataire_id)
              ORDER BY p.cree_le DESC LIMIT 1",
        )
        .bind(etab)
        .bind(a.user_id)
        .bind(version_id)
        .bind(eleve)
        .bind(&choix)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some((demande_id, signataire_id, document_id, etat)) = reprise {
            return Ok(DemandeSignatureVue {
                demande_id: Some(demande_id),
                signataire_id: Some(signataire_id),
                document_id: Some(document_id),
                modes: codes_modes,
                signee: etat == "signe",
                enregistree: false,
            });
        }
        let (prenom, nom): (String, String) = sqlx::query_as(
            "SELECT prenom, nom FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        let est_l_eleve: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 FROM ent_eleve_compte WHERE etablissement_id = $1 AND eleve_id = $2 AND user_id = $3",
        )
        .bind(etab)
        .bind(eleve)
        .bind(a.user_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let mut signataire = if est_l_eleve.is_some() {
            SignataireDemande::eleve(eleve)
        } else {
            let p: Option<(Uuid,)> = sqlx::query_as(
                "SELECT id FROM ent_personne WHERE etablissement_id = $1 AND user_id = $2 AND fusionnee_dans IS NULL",
            )
            .bind(etab)
            .bind(a.user_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let (personne,) = p.ok_or(EntDbError::ConflitDossier(
                "votre fiche ne permet pas de signer : adressez-vous à l'établissement",
            ))?;
            SignataireDemande::personne(RoleSignataire::Titulaire, personne)
        };
        // Tout ce que la brique de signature refuserait se contrôle **avant** d'émettre : pas de document orphelin.
        if est_l_eleve.is_some() {
            let (naissance,): (Option<chrono::NaiveDate>,) = sqlx::query_as(
                "SELECT date_naissance FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(eleve)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if !naissance.is_some_and(|n| est_majeur(n, jour)) {
                return Err(EntDbError::ConflitDossier(
                    "un élève mineur ne signe pas seul : demandez à un responsable de répondre",
                ));
            }
        } else if let Some(personne) = signataire.personne_id {
            if !titulaire_en_droit(&mut tx, etab, personne, eleve, jour, ACCORD_FAMILLE.code)
                .await?
            {
                return Err(EntDbError::ConflitDossier(
                    "votre situation auprès de cet élève ne permet pas de signer : adressez-vous à l'établissement",
                ));
            }
        }
        signataire.modes = Some(modes);
        drop(tx);

        let mut donnees = vec![
            DonneeRendu {
                cle: "accord.eleve".into(),
                valeur: format!("{prenom} {}", nom.to_uppercase()),
            },
            DonneeRendu {
                cle: "accord.objet".into(),
                valeur: o.libelle.clone(),
            },
            DonneeRendu {
                cle: "accord.version".into(),
                valeur: numero.to_string(),
            },
        ];
        for (i, m) in morceaux(&texte, MORCEAU).into_iter().enumerate() {
            donnees.push(DonneeRendu {
                cle: format!("accord.texte.{i:03}"),
                valeur: m,
            });
        }
        for (i, l) in lignes.into_iter().enumerate() {
            donnees.push(DonneeRendu {
                cle: format!("accord.choix.{i:03}"),
                valeur: l,
            });
        }
        let emis = self
            .emettre_document_verifie(
                a,
                DemandeEmission {
                    nature_code: ACCORD_FAMILLE.code.to_string(),
                    sujet: SujetDoc::Eleve(eleve),
                    titre: format!("Accord : {}", o.libelle)
                        .chars()
                        .take(200)
                        .collect(),
                    annee_scolaire_id: None,
                    donnees,
                    destinataires: Vec::new(),
                    source: Some(("accords".into(), "accord".into(), o.id)),
                    au_nom_de_agent_id: None,
                    langue: "fr".to_string(),
                },
                moteur,
            )
            .await?;
        self.accords_lier_document_service(etab, a.user_id, &o.code, eleve, emis.document_id)
            .await?;
        let circuit = self
            .lancer_circuit_service(
                a,
                DemandeCircuit {
                    document_id: emis.document_id,
                    ordre: None,
                    echeance: None,
                    titulaires_de_l_eleve: false,
                    signataires: vec![signataire],
                },
            )
            .await?;
        let signataire_id = *circuit.signataires.first().ok_or_else(introuvable)?;
        let demande_id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_acc_signature_demande
                (id, etablissement_id, objet_id, version_id, sujet_eleve_id, demandeur_user_id, document_id, signataire_id, choix)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(demande_id)
        .bind(etab)
        .bind(o.id)
        .bind(version_id)
        .bind(eleve)
        .bind(a.user_id)
        .bind(emis.document_id)
        .bind(signataire_id)
        .bind(&choix)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(DemandeSignatureVue {
            demande_id: Some(demande_id),
            signataire_id: Some(signataire_id),
            document_id: Some(emis.document_id),
            modes: codes_modes,
            signee: false,
            enregistree: false,
        })
    }

    /// Enregistre la décision **signée** : les choix viennent du document préparé, jamais de la requête. Une demande ne se
    /// conclut qu'une fois, quel que soit le résultat, et jamais par-dessus une décision plus récente que la signature
    /// (un accord retiré depuis ne revient pas).
    pub async fn accords_conclure_signature(
        &self,
        etab: Uuid,
        user: Uuid,
        demande_id: Uuid,
    ) -> Result<MaDecision, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(String, Uuid, Uuid, Uuid, Uuid, String, bool)> = sqlx::query_as(
            "SELECT o.code, p.objet_id, p.version_id, p.sujet_eleve_id, p.signataire_id, p.choix, p.conclue_le IS NOT NULL
               FROM ent_acc_signature_demande p
               JOIN ent_acc_objet o ON o.etablissement_id = p.etablissement_id AND o.id = p.objet_id
              WHERE p.etablissement_id = $1 AND p.id = $2 AND p.demandeur_user_id = $3
                FOR UPDATE OF p",
        )
        .bind(etab)
        .bind(demande_id)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (code, objet_id, version_id, eleve, signataire_id, choix, conclue) =
            l.ok_or_else(introuvable)?;
        if conclue {
            return Err(EntDbError::ConflitDossier(
                "cette réponse signée a déjà été enregistrée",
            ));
        }
        let courante = version_en_cours(&mut tx, etab, objet_id)
            .await?
            .map(|v| v.0);
        if courante != Some(version_id) {
            return Err(EntDbError::ConflitDossier(
                "le texte a changé : relisez-le et signez à nouveau",
            ));
        }
        let signature: Option<(Uuid, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, horodatage_serveur FROM ent_doc_signature WHERE etablissement_id = $1 AND signataire_id = $2
              ORDER BY horodatage_serveur DESC LIMIT 1",
        )
        .bind(etab)
        .bind(signataire_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (signature_id, signee_le) = signature.ok_or(EntDbError::ConflitDossier(
            "le document n'est pas encore signé",
        ))?;
        // Même verrou que la décision : aucun retrait ne se glisse entre le contrôle et l'écriture.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1::text, 13))")
            .bind(format!("{etab}:{user}:{eleve}:{objet_id}"))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        if decision_posterieure(&mut tx, etab, user, objet_id, eleve, signee_le).await? {
            return Err(EntDbError::ConflitDossier(
                "vous avez répondu depuis cette signature : relisez le texte et signez à nouveau",
            ));
        }
        let d = DecisionSaisie {
            objet_code: code,
            eleve_id: Some(eleve),
            usages: choix_decodes(&choix),
        };
        let (mut tx, m) = self
            .decider_dans_tx(tx, etab, user, d, Preuve::D6(signature_id), false, None)
            .await?;
        sqlx::query(
            "UPDATE ent_acc_signature_demande SET conclue_le = now() WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(demande_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(m)
    }
}

/// Ce décideur a-t-il décidé (accord, refus, retrait ou annulation) sur cet objet et cet élève après `depuis` ?
pub(crate) async fn decision_posterieure(
    conn: &mut PgConnection,
    etab: Uuid,
    user: Uuid,
    objet_id: Uuid,
    eleve: Uuid,
    depuis: DateTime<Utc>,
) -> Result<bool, EntDbError> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM ent_acc_decision
                         WHERE etablissement_id = $1 AND objet_id = $2 AND decideur_user_id = $3
                           AND sujet_eleve_id = $4 AND decide_le > $5)",
    )
    .bind(etab)
    .bind(objet_id)
    .bind(user)
    .bind(eleve)
    .bind(depuis)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_choix_signes_se_relisent_a_l_identique() {
        let u = vec![
            ChoixUsage {
                code: "site_public".into(),
                accorde: false,
            },
            ChoixUsage {
                code: "fil_classe".into(),
                accorde: true,
            },
        ];
        let t = choix_encodes(&u);
        assert_eq!(t, "fil_classe=1,site_public=0");
        assert_eq!(choix_encodes(&choix_decodes(&t)), t);
    }

    #[test]
    fn s2_ne_s_obtient_que_par_cle_d_acces() {
        assert_eq!(modes_pour("S2"), vec![ModeSignature::Passkey]);
        assert_eq!(modes_pour("S1").len(), 2);
    }

    #[test]
    fn le_texte_se_decoupe_sans_rien_perdre() {
        let t = "é".repeat(1700);
        let m = morceaux(&t, MORCEAU);
        assert_eq!(m.len(), 3);
        assert_eq!(m.concat(), t);
    }
}
