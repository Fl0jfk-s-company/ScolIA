//! Démonstration du socle 7 : des certificats de scolarité dans le coffre des familles, et quelques attestations
//! d'inscription à signer (côté famille et au parapheur de la direction). Rejouable : si des certificats existent déjà,
//! rien n'est refait.

use ent_db::documents::{CachetEtablissement, ErreurCachet, RenduDocument, Scelle};
use ent_db::documents_pdf::RenduPdfDocuments;
use ent_db::documents_repo::{FiltreRegistre, Moteur};
use ent_db::documents_signature::Ordre;
use ent_db::documents_signature::RoleSignataire;
use ent_db::documents_signature_repo::{DemandeCircuit, SignataireDemande};
use ent_db::{Acteur, PgEnt};
use uuid::Uuid;

use crate::ErreurDemo;

/// Cachet de démonstration : ne scelle rien, et le dit dans sa référence.
struct CachetDemo;

impl CachetEtablissement for CachetDemo {
    fn sceller(&self, _etablissement: Uuid, pdf: &[u8]) -> Result<Scelle, ErreurCachet> {
        Ok(Scelle {
            octets: pdf.to_vec(),
            cle_ref: "dev-non-scelle".into(),
        })
    }
}

const FAMILLES_SERVIES: i64 = 12;
const A_SIGNER: usize = 4;

/// Rend (certificats remis, signatures demandées, refus explicites).
pub async fn charger_documents(
    ent: &PgEnt,
    etab: Uuid,
    direction: Uuid,
) -> Result<(usize, usize, Vec<String>), ErreurDemo> {
    // La direction : l'administrateur technique ne lit pas le registre des documents.
    let a = Acteur {
        etablissement_id: etab,
        user_id: direction,
        // L'administrateur ne lit pas le registre des documents : la direction le fait.
        role: "direction",
    };
    let deja = ent
        .registre_for_actor(
            &a,
            FiltreRegistre {
                nature_code: Some("eleve.certificat_scolarite".into()),
                eleve_id: None,
                etat: None,
                limite: Some(1),
            },
        )
        .await
        .map_err(|e| ErreurDemo::Ecriture(format!("lecture du registre : {e}")))?;
    if !deja.is_empty() {
        return Ok((0, 0, Vec::new()));
    }
    let eleves = ent
        .eleves_avec_famille_connectee(etab, FAMILLES_SERVIES)
        .await
        .map_err(|e| ErreurDemo::Ecriture(format!("élèves avec famille : {e}")))?;
    let rendu = RenduPdfDocuments;
    let cachet = CachetDemo;
    let moteur = Moteur {
        rendu: &rendu as &dyn RenduDocument,
        cachet: &cachet,
        url_verification: "https://scolia.fr/verifier",
    };
    let agents = ent
        .agents_signataires_for_actor(&a)
        .await
        .unwrap_or_default();
    let (mut certificats, mut demandes, mut refus) = (0, 0, Vec::new());
    for (i, eleve) in eleves.into_iter().enumerate() {
        match ent
            .emettre_certificat_scolarite_for_actor(&a, eleve, &moteur)
            .await
        {
            Ok(_) => certificats += 1,
            Err(e) => refus.push(format!("certificat : {e}")),
        }
        if i >= A_SIGNER {
            continue;
        }
        let emis = match ent
            .emettre_attestation_inscription_for_actor(&a, eleve, &moteur)
            .await
        {
            Ok(x) => x,
            Err(e) => {
                refus.push(format!("attestation : {e}"));
                continue;
            }
        };
        let signataires = agents
            .first()
            .filter(|_| i == 0)
            .map(|(id, _)| vec![SignataireDemande::agent(RoleSignataire::Etablissement, *id)])
            .unwrap_or_default();
        match ent
            .lancer_circuit_for_actor(
                &a,
                DemandeCircuit {
                    document_id: emis.document_id,
                    ordre: Some(Ordre::Parallele),
                    echeance: None,
                    titulaires_de_l_eleve: true,
                    signataires,
                },
            )
            .await
        {
            Ok(_) => demandes += 1,
            Err(e) => refus.push(format!("signature : {e}")),
        }
    }
    Ok((certificats, demandes, refus))
}
