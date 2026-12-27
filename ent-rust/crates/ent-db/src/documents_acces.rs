//! Socle 7, lot D16 : **communication maîtrisée** (conception DCT-148 et DCT-150).
//!
//! * **Accès temporaire** : la direction ouvre à des comptes précis, jusqu'à une date, une *sélection* de documents.
//!   Lecture seule, chaque page porte le nom du lecteur et la date ; un PDF qu'on ne sait pas filigraner n'est pas montré ;
//!   chaque consultation est tracée ; l'accès se ferme à tout moment. Le filigrane dissuade, il n'empêche pas une copie.
//! * **Dossier de contrôle** : une archive des documents choisis avec leur index (numéros, empreintes) pour une autorité.

use chrono::{DateTime, Duration, Utc};
use sqlx::Row;
use uuid::Uuid;

use crate::documents_repo::journaliser;
use crate::documents_zip::EcrivainZip;
use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

pub const ACCES_DOCUMENTS_MAX: usize = 100;
pub const ACCES_JOURS_MAX: i64 = 60;
const SELECTION_MAX_OCTETS: usize = 100 * 1024 * 1024;
const MOTIFS: [&str; 4] = [
    "instance",
    "controle",
    "famille_consultation",
    "contentieux",
];

#[derive(Debug, Clone)]
pub struct DemandeAcces {
    pub motif: String,
    pub libelle: String,
    pub emails: Vec<String>,
    pub documents: Vec<Uuid>,
    pub jusqu_au: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct DocumentAcces {
    pub document_id: Uuid,
    pub titre: String,
}

#[derive(Debug, Clone)]
pub struct Acces {
    pub id: Uuid,
    pub motif: String,
    pub libelle: String,
    pub jusqu_au: DateTime<Utc>,
    pub clos: bool,
    /// Vide pour la direction qui liste ; les documents consultables pour un bénéficiaire.
    pub documents: Vec<DocumentAcces>,
    pub nb_beneficiaires: i64,
    pub nb_consultations: i64,
}

fn refus(msg: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Conflit, msg)
}

impl PgEnt {
    /// Ouvrir ou exporter une sélection est réservé à la direction, qui doit elle-même pouvoir lire chaque document.
    async fn exiger_communication(
        &self,
        a: &Acteur<'_>,
        documents: &[Uuid],
    ) -> Result<Vec<DocumentLisible>, EntDbError> {
        if a.role != "direction" {
            return Err(EntDbError::Forbidden);
        }
        if documents.is_empty() || documents.len() > ACCES_DOCUMENTS_MAX {
            return Err(EntDbError::SaisieInvalide(
                "choisissez de 1 à 100 documents",
            ));
        }
        let mut sortie = Vec::new();
        let mut total = 0usize;
        for id in documents {
            // La lecture ordinaire porte le contrôle du domaine et exclut ce qui ne se communique pas (santé protégée,
            // bulletin de paie).
            let lu = self.lire_document_for_actor(a, *id, None).await?;
            if lu.etat != "emis" && lu.etat != "depose" && lu.etat != "accepte" {
                return Err(refus("seul un document en cours de validité se communique"));
            }
            total += lu.octets.len();
            if total > SELECTION_MAX_OCTETS {
                return Err(refus(
                    "sélection trop volumineuse : choisissez moins de documents",
                ));
            }
            sortie.push(DocumentLisible {
                id: *id,
                octets: lu.octets,
                empreinte: lu.empreinte_sha256,
                nature: lu.nature_code,
            });
        }
        Ok(sortie)
    }

    pub async fn ouvrir_acces_temporaire_for_actor(
        &self,
        a: &Acteur<'_>,
        d: DemandeAcces,
    ) -> Result<Uuid, EntDbError> {
        let libelle = d.libelle.trim();
        if !MOTIFS.contains(&d.motif.as_str()) || !(3..=200).contains(&libelle.chars().count()) {
            return Err(EntDbError::SaisieInvalide(
                "indiquez le motif et un intitulé",
            ));
        }
        let maintenant = Utc::now();
        if d.jusqu_au <= maintenant || d.jusqu_au > maintenant + Duration::days(ACCES_JOURS_MAX) {
            return Err(EntDbError::SaisieInvalide(
                "la date de fin doit être dans les 60 prochains jours",
            ));
        }
        if d.emails.is_empty() || d.emails.len() > 30 {
            return Err(EntDbError::SaisieInvalide("indiquez de 1 à 30 personnes"));
        }
        let mut documents = d.documents.clone();
        documents.sort();
        documents.dedup();
        // Mieux vaut le savoir à l'ouverture qu'au moment où la personne invitée veut lire.
        for d in self.exiger_communication(a, &documents).await? {
            ent_pdf::filigraner(&d.octets, "essai").map_err(|_| {
                refus("un des documents ne peut pas porter de filigrane (image ou PDF extérieur) : retirez-le de la sélection")
            })?;
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_doc_acces_temporaire (id, etablissement_id, motif, libelle, jusqu_au, ouvert_par)
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(a.etablissement_id)
        .bind(&d.motif)
        .bind(libelle)
        .bind(d.jusqu_au)
        .bind(a.user_id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for email in &d.emails {
            let compte: Option<(Uuid,)> = sqlx::query_as(
                "SELECT u.id FROM ent_user u JOIN ent_membership m ON m.user_id = u.id
                  WHERE m.etablissement_id = $1 AND lower(u.email) = lower($2) AND ent_acces_ouvert(u.id, $1)
                  LIMIT 1",
            )
            .bind(a.etablissement_id)
            .bind(email.trim())
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            let (user,) = compte.ok_or(EntDbError::SaisieInvalide(
                "une des adresses n'a pas de compte ouvert dans l'établissement",
            ))?;
            sqlx::query(
                "INSERT INTO ent_doc_acces_beneficiaire (etablissement_id, acces_id, user_id) VALUES ($1,$2,$3)
                 ON CONFLICT DO NOTHING",
            )
            .bind(a.etablissement_id)
            .bind(id)
            .bind(user)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        for doc in &documents {
            sqlx::query("INSERT INTO ent_doc_acces_document (etablissement_id, acces_id, document_id) VALUES ($1,$2,$3)")
                .bind(a.etablissement_id)
                .bind(id)
                .bind(doc)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        journaliser(
            &mut tx,
            a,
            None,
            None,
            "acces_ouvert",
            (None, None),
            Some(&id.to_string()),
            Some(libelle),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// La direction voit tous les accès ; chaque autre compte, ceux qui lui sont ouverts et encore valides.
    pub async fn acces_temporaires_for_actor(
        &self,
        a: &Acteur<'_>,
    ) -> Result<Vec<Acces>, EntDbError> {
        let gere = a.role == "direction";
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let lignes = sqlx::query(
            "SELECT t.id, t.motif, t.libelle, t.jusqu_au, (t.clos_le IS NOT NULL OR t.jusqu_au <= now()) AS clos,
                    (SELECT count(*) FROM ent_doc_acces_beneficiaire b
                      WHERE b.etablissement_id = t.etablissement_id AND b.acces_id = t.id) AS nb_benef,
                    (SELECT count(*) FROM ent_doc_journal j
                      WHERE j.etablissement_id = t.etablissement_id AND j.action = 'acces_consulte'
                        AND j.cible = t.id::text) AS nb_vues
               FROM ent_doc_acces_temporaire t
              WHERE t.etablissement_id = $1
                AND ($2 OR (t.clos_le IS NULL AND t.jusqu_au > now() AND EXISTS (
                        SELECT 1 FROM ent_doc_acces_beneficiaire b
                         WHERE b.etablissement_id = t.etablissement_id AND b.acces_id = t.id AND b.user_id = $3)))
              ORDER BY t.ouvert_le DESC LIMIT 100",
        )
        .bind(a.etablissement_id)
        .bind(gere)
        .bind(a.user_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut sortie = Vec::new();
        for r in &lignes {
            let id: Uuid = r.try_get("id").map_err(db)?;
            let clos: bool = r.try_get("clos").map_err(db)?;
            let documents: Vec<(Uuid, String)> = if gere || clos {
                Vec::new()
            } else {
                sqlx::query_as(
                    "SELECT d.id, d.titre FROM ent_doc_acces_document x
                       JOIN ent_doc_document d ON d.etablissement_id = x.etablissement_id AND d.id = x.document_id
                      WHERE x.etablissement_id = $1 AND x.acces_id = $2
                        AND d.etat IN ('emis', 'depose', 'accepte') ORDER BY d.titre, d.id",
                )
                .bind(a.etablissement_id)
                .bind(id)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?
            };
            sortie.push(Acces {
                id,
                motif: r.try_get("motif").map_err(db)?,
                libelle: r.try_get("libelle").map_err(db)?,
                jusqu_au: r.try_get("jusqu_au").map_err(db)?,
                clos,
                documents: documents
                    .into_iter()
                    .map(|(document_id, titre)| DocumentAcces { document_id, titre })
                    .collect(),
                nb_beneficiaires: r.try_get("nb_benef").map_err(db)?,
                nb_consultations: r.try_get("nb_vues").map_err(db)?,
            });
        }
        tx.commit().await.map_err(db)?;
        Ok(sortie)
    }

    pub async fn clore_acces_temporaire_for_actor(
        &self,
        a: &Acteur<'_>,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        if a.role != "direction" {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let r = sqlx::query(
            "UPDATE ent_doc_acces_temporaire SET clos_le = now() WHERE etablissement_id = $1 AND id = $2 AND clos_le IS NULL",
        )
        .bind(a.etablissement_id)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        if r.rows_affected() == 0 {
            return Err(refus("cet accès est déjà fermé"));
        }
        journaliser(
            &mut tx,
            a,
            None,
            None,
            "acces_clos",
            (None, None),
            Some(&id.to_string()),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Le PDF filigrané au nom du lecteur. Hors bénéficiaire, hors délai ou hors sélection : introuvable.
    pub async fn consulter_acces_temporaire_for_actor(
        &self,
        a: &Acteur<'_>,
        acces_id: Uuid,
        document_id: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let ligne: Option<(Uuid, String, String, String)> = sqlx::query_as(
            "SELECT v.id, v.cle_objet, v.empreinte_sha256, u.email
               FROM ent_doc_acces_temporaire t
               JOIN ent_doc_acces_beneficiaire b ON b.etablissement_id = t.etablissement_id AND b.acces_id = t.id AND b.user_id = $3
               JOIN ent_doc_acces_document x ON x.etablissement_id = t.etablissement_id AND x.acces_id = t.id AND x.document_id = $4
               JOIN ent_doc_document d ON d.etablissement_id = x.etablissement_id AND d.id = x.document_id
                    AND d.etat IN ('emis', 'depose', 'accepte')
               JOIN ent_doc_version v ON v.etablissement_id = d.etablissement_id AND v.document_id = d.id
                    AND v.numero_version = d.version_courante
               JOIN ent_user u ON u.id = b.user_id
              WHERE t.etablissement_id = $1 AND t.id = $2 AND t.clos_le IS NULL AND t.jusqu_au > now()",
        )
        .bind(a.etablissement_id)
        .bind(acces_id)
        .bind(a.user_id)
        .bind(document_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (version_id, cle, sha, email) = ligne.ok_or_else(introuvable)?;
        sqlx::query(
            "INSERT INTO ent_doc_consultation (id, etablissement_id, document_id, version_id, acteur_user_id, profil, canal, motif)
             VALUES ($1,$2,$3,$4,$5,$6,'web','lecture')",
        )
        .bind(Uuid::new_v4())
        .bind(a.etablissement_id)
        .bind(document_id)
        .bind(version_id)
        .bind(a.user_id)
        .bind(a.role)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser(
            &mut tx,
            a,
            Some(document_id),
            None,
            "acces_consulte",
            (None, None),
            Some(&acces_id.to_string()),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        let octets = self
            .lire_objet_empreinte(a.etablissement_id, &cle, Some(&sha))
            .await?;
        let marque = format!(
            "Consulté par {email} le {}",
            Utc::now().format("%d/%m/%Y %H:%M UTC")
        );
        ent_pdf::filigraner(&octets, &marque)
            .map_err(|_| refus("ce document ne peut pas être présenté avec un filigrane : demandez-le à la direction"))
    }

    /// Archive des documents choisis, avec index (nature, empreinte). Journalisée.
    pub async fn dossier_de_controle_for_actor(
        &self,
        a: &Acteur<'_>,
        libelle: &str,
        documents: &[Uuid],
    ) -> Result<Vec<u8>, EntDbError> {
        let libelle = libelle.trim();
        if !(3..=200).contains(&libelle.chars().count()) {
            return Err(EntDbError::SaisieInvalide("donnez un intitulé au dossier"));
        }
        let mut documents = documents.to_vec();
        documents.sort();
        documents.dedup();
        let lus = self.exiger_communication(a, &documents).await?;
        let mut zip = EcrivainZip::nouveau();
        let illisible = |_| refus("export impossible");
        let mut index = String::from("\u{feff}fichier;nature;empreinte_sha256\r\n");
        for (i, d) in lus.iter().enumerate() {
            let nom = format!(
                "documents/{:03}-{}.{}",
                i + 1,
                d.id.simple(),
                extension(&d.octets)
            );
            zip.ajouter(&nom, &d.octets).map_err(illisible)?;
            index.push_str(&format!("{nom};{};{}\r\n", d.nature, d.empreinte));
        }
        zip.ajouter("index.csv", index.as_bytes())
            .map_err(illisible)?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        journaliser(
            &mut tx,
            a,
            None,
            None,
            "dossier_exporte",
            (None, None),
            Some(libelle),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(zip.terminer())
    }
}

/// Une pièce déposée peut être une photo : son nom de fichier ne doit pas la faire passer pour un PDF.
fn extension(octets: &[u8]) -> &'static str {
    match octets {
        [b'%', b'P', b'D', b'F', ..] => "pdf",
        [0x89, b'P', b'N', b'G', ..] => "png",
        [0xFF, 0xD8, 0xFF, ..] => "jpg",
        _ => "bin",
    }
}

struct DocumentLisible {
    id: Uuid,
    octets: Vec<u8>,
    empreinte: String,
    nature: String,
}
