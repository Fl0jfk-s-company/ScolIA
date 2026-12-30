//! Socle 24, lot F4. **Engagements** (R-F29, FAC-215, FAC-216) : qui a signé le contrat et avec quelle clause de
//! solidarité, à part de la répartition des factures ; sans contrat lu, l'état reste `a_verifier`. **Échantillon**
//! (FAC-158) : un lot de plus de vingt pièces ne s'émet qu'après en avoir relu cinq, et une pièce modifiée depuis
//! oblige à relire.

use ent_auth::Action;
use ent_events::types;
use ent_types::finances::{
    EchantillonDto, EngagementDto, EnregistrerEngagementBody, SignataireDto,
};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::facturation_service::{journaliser_tx, Acte, Chemin};
use crate::finances::{annee_valide, db, facture_row, introuvable, invalide, publier_finance};
use crate::outbox::Causalite;
use crate::service::{EntDbError, PgEnt};

/// Au-delà de ce nombre de pièces, un échantillon relu est exigé.
pub(crate) const LOT_SANS_ECHANTILLON: usize = 20;
const TAILLE_ECHANTILLON: usize = 5;

/// Les responsables de l'élève (liens en cours), et l'élève lui-même s'il est majeur.
async fn candidats_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<Vec<SignataireDto>, EntDbError> {
    let lus: Vec<(Uuid, String)> = sqlx::query_as(
        "SELECT DISTINCT p.id, btrim(coalesce(p.prenom || ' ', '') || p.nom)
           FROM ent_personne p
          WHERE p.etablissement_id = $1 AND p.fusionnee_dans IS NULL AND (
                p.id IN (SELECT personne_id FROM ent_eleve_lien
                          WHERE etablissement_id = $1 AND eleve_id = $2 AND suspendu_le IS NULL
                            AND (date_fin IS NULL OR date_fin >= ent_aujourdhui_etab($1)))
             OR (p.eleve_id = $2 AND EXISTS (SELECT 1 FROM ent_eleve e
                          WHERE e.etablissement_id = $1 AND e.id = $2
                            AND ent_eleve_est_majeur(e.date_naissance, e.date_naissance_precision, e.date_naissance_statut, ent_aujourdhui_etab($1)))))
          ORDER BY 2, 1",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    Ok(lus
        .into_iter()
        .map(|(personne_id, nom)| SignataireDto { personne_id, nom })
        .collect())
}

async fn engagement_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    annee: &str,
) -> Result<EngagementDto, EntDbError> {
    let nom: Option<(String,)> = sqlx::query_as(
        "SELECT concat_ws(' ', prenom, nom) FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let Some((nom,)) = nom else {
        return Err(introuvable());
    };
    let lu: Option<(Uuid, String, Option<Uuid>)> = sqlx::query_as(
        "SELECT id, clause, document_id FROM ent_fin_engagement
          WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_scolaire = $3",
    )
    .bind(etab)
    .bind(eleve)
    .bind(annee)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let signataires: Vec<(Uuid, String)> = match &lu {
        None => Vec::new(),
        Some((id, _, _)) => sqlx::query_as(
            "SELECT p.id, btrim(coalesce(p.prenom || ' ', '') || p.nom) FROM ent_fin_engagement_signataire s
               JOIN ent_personne p ON p.etablissement_id = s.etablissement_id AND p.id = s.personne_id
              WHERE s.etablissement_id = $1 AND s.engagement_id = $2 ORDER BY 2, 1",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?,
    };
    Ok(EngagementDto {
        eleve_id: eleve,
        eleve: nom,
        annee_scolaire: annee.to_string(),
        clause: lu
            .as_ref()
            .map_or_else(|| "a_verifier".into(), |l| l.1.clone()),
        a_un_document: lu.as_ref().is_some_and(|l| l.2.is_some()),
        signataires: signataires
            .into_iter()
            .map(|(personne_id, nom)| SignataireDto { personne_id, nom })
            .collect(),
        candidats: candidats_tx(conn, etab, eleve).await?,
    })
}

impl PgEnt {
    /// La file des engagements à vérifier d'une année : les élèves inscrits (dossier validé) dont le contrat n'a pas été
    /// lu (FAC-216), 200 au plus.
    pub async fn engagements_a_verifier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        annee: &str,
    ) -> Result<Vec<EngagementDto>, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationEngagements)
            .await?;
        let annee = annee_valide(annee)?;
        let mut tx = self.fin_tx(etab).await?;
        let eleves: Vec<Uuid> = sqlx::query_scalar(
            "SELECT e.id FROM ent_eleve e
              WHERE e.etablissement_id = $1 AND e.fusionne_dans IS NULL
                AND EXISTS (SELECT 1 FROM ent_inscription_dossier d
                              JOIN ent_inscription_campagne c ON c.id = d.campagne_id AND c.etablissement_id = d.etablissement_id
                             WHERE d.etablissement_id = $1 AND d.eleve_id = e.id AND c.annee_cible = $2 AND d.statut = 'validee')
                AND NOT EXISTS (SELECT 1 FROM ent_fin_engagement g
                                 WHERE g.etablissement_id = $1 AND g.eleve_id = e.id AND g.annee_scolaire = $2
                                   AND g.clause <> 'a_verifier')
              ORDER BY e.nom, e.prenom, e.id LIMIT 200",
        )
        .bind(etab)
        .bind(&annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out = Vec::with_capacity(eleves.len());
        for e in eleves {
            out.push(engagement_tx(&mut tx, etab, e, &annee).await?);
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    pub async fn engagement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        annee: &str,
    ) -> Result<EngagementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationEngagements)
            .await?;
        let annee = annee_valide(annee)?;
        let mut tx = self.fin_tx(etab).await?;
        let r = engagement_tx(&mut tx, etab, eleve, &annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Enregistre les signataires et la clause (FAC-215). Sortir de `a_verifier` exige le contrat signé ; la solidarité
    /// suppose au moins deux signataires.
    pub async fn enregistrer_engagement_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        eleve: Uuid,
        b: &EnregistrerEngagementBody,
        fichier: Option<(String, Vec<u8>)>,
    ) -> Result<EngagementDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationEngagements)
            .await?;
        let annee = annee_valide(&b.annee_scolaire)?;
        if !["solidaire", "non_solidaire", "a_verifier"].contains(&b.clause.as_str()) {
            return Err(invalide("clause : solidaire, non_solidaire ou a_verifier"));
        }
        let mut signataires = b.signataires.clone();
        signataires.sort();
        signataires.dedup();
        match b.clause.as_str() {
            "solidaire" if signataires.len() < 2 => {
                return Err(invalide(
                    "une clause solidaire engage au moins deux signataires",
                ))
            }
            "non_solidaire" if signataires.is_empty() => {
                return Err(invalide("désignez au moins un signataire"))
            }
            _ => {}
        }
        let valide = match &fichier {
            None => None,
            Some((nom, contenu)) => {
                let v = self
                    .politique_fichiers()
                    .valider(
                        ent_object::upload::UsageFichier::Document,
                        nom,
                        None,
                        contenu,
                    )
                    .map_err(EntDbError::Fichier)?;
                if v.mime != "application/pdf" && !v.mime.starts_with("image/") {
                    return Err(invalide("le contrat signé est un PDF ou une image"));
                }
                Some(v)
            }
        };
        let mut tx = self.fin_tx(etab).await?;
        let candidats = candidats_tx(&mut tx, etab, eleve).await?;
        if signataires
            .iter()
            .any(|s| !candidats.iter().any(|c| c.personne_id == *s))
        {
            return Err(invalide(
                "un signataire n'est pas un responsable de l'élève",
            ));
        }
        let avant = engagement_tx(&mut tx, etab, eleve, &annee).await?;
        if b.clause != "a_verifier" && valide.is_none() && !avant.a_un_document {
            return Err(invalide(
                "joignez le contrat signé avant de fixer la clause",
            ));
        }
        let document = match (valide, fichier) {
            (Some(v), Some((_, contenu))) => Some(
                self.deposer_engagement(&mut tx, etab, actor, eleve, &v, &contenu)
                    .await?,
            ),
            _ => None,
        };
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO ent_fin_engagement (id, etablissement_id, eleve_id, annee_scolaire, clause, document_id, maj_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7)
             ON CONFLICT (etablissement_id, eleve_id, annee_scolaire) DO UPDATE
                SET clause = EXCLUDED.clause, document_id = COALESCE(EXCLUDED.document_id, ent_fin_engagement.document_id),
                    maj_le = now(), maj_par = EXCLUDED.maj_par
             RETURNING id",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(&annee)
        .bind(&b.clause)
        .bind(document)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query("DELETE FROM ent_fin_engagement_signataire WHERE etablissement_id = $1 AND engagement_id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        for s in &signataires {
            sqlx::query(
                "INSERT INTO ent_fin_engagement_signataire (etablissement_id, engagement_id, personne_id) VALUES ($1, $2, $3)",
            )
            .bind(etab)
            .bind(id)
            .bind(s)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "engagement.enregistrer",
                "engagement",
            )
            .eleve(eleve)
            .detail(&format!(
                "{annee} : {}, {} signataire(s)",
                b.clause,
                signataires.len()
            )),
        )
        .await?;
        publier_finance(
            &mut tx,
            etab,
            types::FACTURATION_ENGAGEMENT_MODIFIE,
            ent_events::AggregateKind::Eleve,
            eleve,
            Some(eleve),
            serde_json::json!({ "annee_scolaire": annee, "clause": b.clause }),
            Some(actor),
            Causalite::default(),
        )
        .await?;
        let r = engagement_tx(&mut tx, etab, eleve, &annee).await?;
        tx.commit().await.map_err(db)?;
        Ok(r)
    }

    /// Le contrat signé rejoint les documents, rattaché à l'élève, sans être poussé au coffre d'une famille.
    async fn deposer_engagement(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        actor: Uuid,
        eleve: Uuid,
        v: &ent_object::upload::FichierValide,
        contenu: &[u8],
    ) -> Result<Uuid, EntDbError> {
        let entite = crate::documents_repo::assurer_entite_etablissement(conn, etab).await?;
        let document = Uuid::new_v4();
        let cle = ent_object::ObjectStore::key_for(etab, "engagement_signe", document, v.extension);
        sqlx::query(
            "INSERT INTO ent_doc_document (id, etablissement_id, nature_code, entite_id, sujet_type, sujet_id, eleve_id, \
                    origine, sensibilite, domaine, titre, titre_neutre, etat, verification_publique, version_courante, \
                    categorie_conservation, cree_par) \
             VALUES ($1, $2, 'financier.engagement_signe', $3, 'eleve', $4, $4, 'numerise', 'C2', 'financier', \
                    'Contrat de scolarisation signé', 'Pièce', 'depose', 'aucune', 1, 'financier', $5)",
        )
        .bind(document)
        .bind(etab)
        .bind(entite)
        .bind(eleve)
        .bind(actor)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        let info = self.objet_put(&cle, contenu).await?;
        crate::objets::enregistrer_objet(&mut *conn, etab, &info, Some(v.mime)).await?;
        sqlx::query(
            "INSERT INTO ent_doc_version (id, etablissement_id, document_id, numero_version, cle_objet, empreinte_sha256, \
                    nb_pages, type_version, emise_par) VALUES ($1, $2, $3, 1, $4, $5, 1, 'importee', $6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(document)
        .bind(&cle)
        .bind(&info.sha256)
        .bind(actor)
        .execute(&mut *conn)
        .await
        .map_err(db)?;
        Ok(document)
    }

    /// Tire cinq pièces d'un lot à relire avant de l'émettre (FAC-158), et le note.
    pub async fn echantillon_emission_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        factures: &[Uuid],
    ) -> Result<EchantillonDto, EntDbError> {
        self.fin_exiger(etab, actor, role, Action::FacturationEmettre)
            .await?;
        if factures.is_empty() || factures.len() > 500 {
            return Err(invalide("entre 1 et 500 pièces"));
        }
        let mut tx = self.fin_tx(etab).await?;
        let empreinte = empreinte_lot(&mut tx, etab, factures).await?;
        let tirees: Vec<Uuid> = sqlx::query_scalar(
            "SELECT id FROM unnest($1::uuid[]) AS t(id) ORDER BY random() LIMIT $2",
        )
        .bind(factures)
        .bind(TAILLE_ECHANTILLON as i64)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut pieces = Vec::new();
        for id in tirees {
            pieces.push(facture_row(&mut tx, etab, id).await?.dto());
        }
        sqlx::query(
            "INSERT INTO ent_fin_echantillon (etablissement_id, empreinte, cree_par) VALUES ($1, $2, $3)
             ON CONFLICT (etablissement_id, empreinte, cree_par) DO UPDATE SET cree_le = now()",
        )
        .bind(etab)
        .bind(&empreinte)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        journaliser_tx(
            &mut tx,
            &Acte::new(
                etab,
                Some(actor),
                role,
                Chemin::Finances,
                "emission.echantillon",
                "facture",
            )
            .detail(&format!("lot de {} pièces", factures.len())),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(EchantillonDto { pieces })
    }
}

/// Empreinte d'un lot : ses pièces et leurs totaux, sans ordre.
async fn empreinte_lot(
    conn: &mut PgConnection,
    etab: Uuid,
    factures: &[Uuid],
) -> Result<String, EntDbError> {
    let mut h = Sha256::new();
    let lus: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT id, total_centimes FROM ent_fac_facture WHERE etablissement_id = $1 AND id = ANY($2) ORDER BY id",
    )
    .bind(etab)
    .bind(factures)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    for (id, total) in lus {
        h.update(id.as_bytes());
        h.update(total.to_le_bytes());
    }
    Ok(format!("{:x}", h.finalize()))
}

/// Refuse l'émission d'un grand lot non relu depuis moins de 24 heures par la même personne.
pub(crate) async fn exiger_echantillon(
    conn: &mut PgConnection,
    etab: Uuid,
    actor: Uuid,
    factures: &[Uuid],
) -> Result<(), EntDbError> {
    if factures.len() <= LOT_SANS_ECHANTILLON {
        return Ok(());
    }
    let empreinte = empreinte_lot(conn, etab, factures).await?;
    let (relu,): (bool,) = sqlx::query_as(
        "SELECT EXISTS (SELECT 1 FROM ent_fin_echantillon
                         WHERE etablissement_id = $1 AND empreinte = $2 AND cree_par = $3
                           AND cree_le > now() - interval '24 hours')",
    )
    .bind(etab)
    .bind(empreinte)
    .bind(actor)
    .fetch_one(&mut *conn)
    .await
    .map_err(db)?;
    if relu {
        Ok(())
    } else {
        Err(crate::internat_nuit::conflit(
            "plus de 20 pièces : relisez d'abord un échantillon de 5 pièces de ce lot",
        ))
    }
}
