//! **Paquet de réversibilité** (socle 9, lot X19, ITP-57) : les données métier de l'établissement, en format ouvert, pour
//! les reprendre ailleurs. Droit `echanges.reversibilite` (direction) ; chaque paquet est tracé, rendu à la demande et
//! **jamais conservé**.
//!
//! La liste des tables est **choisie une à une** : une table n'y entre que si la direction y a droit en entier. Santé,
//! suivi psychologique et social, messagerie, votes, paie et comptes de connexion n'y sont pas. Dans les tables retenues,
//! les colonnes chiffrées, binaires ou secrètes sont retirées et nommées au manifeste.

use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::echanges_ecrans::PARTIES_REVERSIBILITE;
use uuid::Uuid;

use crate::echanges_securite::PersonnesExport;
use crate::internat_nuit::{db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Archive chiffrée et son mot de passe, à ne montrer qu'une fois.
pub struct PaquetChiffre {
    pub octets: Vec<u8>,
    pub mot_de_passe: String,
}

/// Code de la partie (voir `PARTIES_REVERSIBILITE`) et ses tables.
const PARTIES: [(&str, &[&str]); 6] = [
    (
        "eleves",
        &[
            "ent_eleve",
            "ent_eleve_identite",
            "ent_eleve_identifiant",
            "ent_eleve_scolarisation",
            "ent_eleve_inscription",
            "ent_eleve_scolarite_annee",
            "ent_eleve_contact_urgence",
        ],
    ),
    (
        "responsables",
        &[
            "ent_personne",
            "ent_personne_coordonnee",
            "ent_foyer",
            "ent_foyer_membre",
            "ent_foyer_adresse",
            "ent_adresse",
            "ent_eleve_lien",
            "ent_eleve_residence",
        ],
    ),
    (
        "structure",
        &[
            "ent_annee_scolaire",
            "ent_periode",
            "ent_niveau",
            "ent_classe",
            "ent_groupe",
            "ent_matiere",
            "ent_salle",
            "ent_service_enseignement",
            "ent_agent",
        ],
    ),
    (
        "vie_scolaire",
        &["ent_appel", "ent_appel_ligne", "ent_absence", "ent_retard"],
    ),
    (
        "evaluations",
        &[
            "eva_evaluation",
            "eva_resultat",
            "eva_appreciation",
            "ent_bulletin",
        ],
    ),
    (
        "finances",
        &[
            "ent_fac_facture",
            "ent_fac_ligne",
            "ent_fac_encaissement",
            "ent_fin_reglement",
            "ent_cg_exercice",
            "ent_cg_compte",
            "ent_cg_journal",
            "ent_cg_ecriture",
            "ent_cg_ecriture_ligne",
        ],
    ),
];

/// Au-delà, on refuse plutôt que de livrer un fichier incomplet.
const LIGNES_MAX: i64 = 200_000;

/// Colonne à ne jamais sortir : binaire (contenu chiffré), secret d'après son nom, ou note qu'un professeur garde pour lui
/// (« visible du seul professeur, jamais exportée », EVA-137 : la direction ne la lit pas non plus à l'écran).
pub fn colonne_secrete(nom: &str, type_sql: &str) -> bool {
    type_sql == "bytea"
        || [
            "secret",
            "password",
            "mot_de_passe",
            "jeton",
            "token",
            "scelle",
            "chiffre_",
            "_chiffre",
            "nonce",
            "cle_",
            "_hash",
            "hash_",
            "note_privee",
        ]
        .iter()
        .any(|m| nom.contains(m))
}

impl PgEnt {
    /// Une partie en archive ZIP **chiffrée** (AES-256) : un fichier JSON Lines par table, un manifeste et un mode
    /// d'emploi. Geste ★ : passkey récente. Le mot de passe est tiré au sort, rendu une fois et jamais conservé.
    pub async fn reversibilite_zip_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        partie: &str,
        session: Uuid,
        maintenant: DateTime<Utc>,
    ) -> Result<PaquetChiffre, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::EchangesReversibilite)
            .await?;
        self.exiger_passkey_recente(etab, actor, session).await?;
        let inconnue = crate::vie_scolaire::introuvable;
        let (_, tables) = PARTIES
            .iter()
            .find(|p| p.0 == partie)
            .ok_or_else(inconnue)?;
        let (_, libelle) = PARTIES_REVERSIBILITE
            .iter()
            .find(|p| p.0 == partie)
            .ok_or_else(inconnue)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut fichiers = Vec::new();
        let mut manifeste = Vec::new();
        for table in *tables {
            let colonnes: Vec<(String, String)> = sqlx::query_as(
                "SELECT column_name::text, data_type::text FROM information_schema.columns \
                  WHERE table_schema = 'public' AND table_name = $1 ORDER BY ordinal_position",
            )
            .bind(table)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let (retirees, gardees): (Vec<_>, Vec<_>) = colonnes
                .into_iter()
                .partition(|(n, t)| colonne_secrete(n, t));
            // Les noms viennent du catalogue PostgreSQL et d'une liste écrite ici, jamais de la requête.
            let liste = gardees
                .iter()
                .map(|(n, _)| format!("\"{n}\""))
                .collect::<Vec<_>>()
                .join(", ");
            let lignes: Vec<String> = sqlx::query_scalar(&format!(
                "SELECT row_to_json(x)::text FROM (SELECT {liste} FROM public.{table} WHERE etablissement_id = $1 LIMIT $2) x"
            ))
            .bind(etab)
            .bind(LIGNES_MAX + 1)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            if lignes.len() as i64 > LIGNES_MAX {
                return Err(refus("cette partie est trop volumineuse pour un seul fichier : demandez une extraction assistée"));
            }
            manifeste.push(serde_json::json!({
                "table": table,
                "lignes": lignes.len(),
                "colonnes": gardees.iter().map(|(n, t)| serde_json::json!({"nom": n, "type": t})).collect::<Vec<_>>(),
                "colonnes_retirees": retirees.iter().map(|(n, _)| n).collect::<Vec<_>>(),
            }));
            let mut contenu = lignes.join("\n");
            if !contenu.is_empty() {
                contenu.push('\n');
            }
            fichiers.push((format!("{table}.jsonl"), contenu.into_bytes()));
        }
        // De qui ce paquet porte des données (trace par personne, ITP-56).
        let requete = match partie {
            "responsables" => "SELECT 'personne', id FROM ent_personne WHERE etablissement_id = $1",
            "structure" => "SELECT 'agent', id FROM ent_agent WHERE etablissement_id = $1",
            _ => "SELECT 'eleve', id FROM ent_eleve WHERE etablissement_id = $1",
        };
        let qui: Vec<(String, Uuid)> = sqlx::query_as(requete)
            .bind(etab)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let nature = match partie {
            "responsables" => "personne",
            "structure" => "agent",
            _ => "eleve",
        };
        tx.commit().await.map_err(db)?;
        let manifeste = serde_json::json!({
            "format": "scolia.reversibilite.etablissement",
            "version": 1,
            "partie": partie,
            "libelle": libelle,
            "produit_le": maintenant.to_rfc3339(),
            "tables": manifeste,
        });
        fichiers.push((
            "manifeste.json".into(),
            serde_json::to_vec_pretty(&manifeste).unwrap_or_default(),
        ));
        fichiers.push((
            "LISEZMOI.txt".into(),
            "Un fichier par table, au format JSON Lines (UTF-8) : une ligne par enregistrement. manifeste.json donne les \
             colonnes et leurs types. Les identifiants relient les fichiers entre eux (par exemple eleve_id). Les fichiers \
             joints (documents, photos) ne sont pas dans ce paquet. \
             ATTENTION : les adresses protégées, les interdictions (remise, contact) et les mesures de confidentialité n'y sont \
             pas non plus. Reportez-les à la main dans le nouvel outil avant de l'ouvrir aux familles. Ce paquet contient des données personnelles : \
             conservez-le en lieu sûr et effacez-le après la reprise.\n"
                .as_bytes()
                .to_vec(),
        ));
        // 100 bits tirés au sort, en groupes lisibles.
        let alea = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let mot_de_passe = [
            &alea[..6],
            &alea[6..12],
            &alea[20..26],
            &alea[32..38],
            &alea[38..44],
        ]
        .join("-");
        let sels: Vec<[u8; 16]> = fichiers
            .iter()
            .map(|_| *Uuid::new_v4().as_bytes())
            .collect();
        let octets = ent_object::zip::ecrire_chiffre(&fichiers, &mot_de_passe, &sels)
            .ok_or_else(|| refus("paquet trop volumineux pour un fichier"))?;
        let trace = format!("Paquet de réversibilité : {libelle}");
        self.tracer_consultation(etab, actor, role, None, "reversibilite", &trace, false)
            .await?;
        self.exports_tracer_a(
            etab,
            actor,
            "reversibilite",
            libelle,
            PersonnesExport::Liste(qui.into_iter().map(|q| (nature, q.1)).collect()),
        )
        .await?;
        Ok(PaquetChiffre {
            octets,
            mot_de_passe,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registre_donnees::{Portee, REGISTRE};

    #[test]
    fn chaque_table_sortie_est_connue_de_l_etablissement_et_hors_domaines_reserves() {
        assert_eq!(PARTIES.map(|p| p.0), PARTIES_REVERSIBILITE.map(|p| p.0));
        for (partie, tables) in PARTIES {
            for t in tables {
                let c = REGISTRE
                    .iter()
                    .find(|c| c.nom == *t)
                    .unwrap_or_else(|| panic!("{partie} : {t} inconnue"));
                assert!(matches!(c.portee, Portee::Etablissement), "{t}");
                assert!(
                    ![
                        "sante",
                        "messagerie",
                        "identite_acces",
                        "paie_rh",
                        "espaces",
                        "conformite"
                    ]
                    .contains(&c.domaine),
                    "{t} relève d'un domaine qui ne sort pas en bloc"
                );
            }
        }
    }

    #[test]
    fn les_colonnes_secretes_sont_reconnues() {
        assert!(colonne_secrete("contenu", "bytea"));
        assert!(colonne_secrete("ics_token", "text"));
        assert!(colonne_secrete("mot_de_passe_hash", "text"));
        assert!(colonne_secrete("note_privee", "text"));
        assert!(!colonne_secrete("nom", "text"));
        assert!(!colonne_secrete("total_centimes", "bigint"));
    }
}
