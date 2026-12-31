//! INS-74 (R-I20) : le dossier scolaire part avec une liste fermée de documents (domaine scolarité, jamais santé ni suivi
//! social), par lien court ou sur papier, la famille en étant informée. Le bordereau reste dans la fiche de départ.

use chrono::{DateTime, Utc};
use ent_auth::Action;
use ent_types::departs_transmission::{
    DocumentTransmissibleDto, TransmissionBody, TransmissionDto, TransmissionPubliqueDto,
    JOURS_LIEN_TRANSMISSION,
};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::inscriptions::{commit, conflit, db, introuvable, invalide};
use crate::inscriptions_accords::nom_etablissement_tx;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Familles de natures qui composent un dossier scolaire.
const NATURES: [&str; 4] = [
    "eleve.certificat_",
    "evaluations.",
    "orientation.",
    "scolarite.",
];
const DOCUMENTS_MAX: usize = 100;
const OCTETS_MAX: usize = 40 * 1024 * 1024;

pub(crate) fn jeton_transmission(id: Uuid) -> Result<String, String> {
    let sb = ent_auth::SecretBox::from_env().map_err(|e| e.to_string())?;
    sb.hmac_hex("transmission-v1", id.as_bytes())
        .map_err(|e| e.to_string())
}

fn lien_invalide() -> EntDbError {
    invalide("ce lien n'est plus valable")
}

fn verifier_jeton(id: Uuid, jeton: &str) -> Result<(), EntDbError> {
    if jeton.is_empty() || jeton.len() > 256 {
        return Err(lien_invalide());
    }
    match jeton_transmission(id) {
        Ok(j)
            if ent_object::sha256_hex(j.as_bytes()) == ent_object::sha256_hex(jeton.as_bytes()) =>
        {
            Ok(())
        }
        _ => Err(lien_invalide()),
    }
}

async fn transmissibles_tx(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
) -> Result<Vec<DocumentTransmissibleDto>, EntDbError> {
    let l: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT d.id, d.titre, d.nature_code FROM ent_doc_document d
          WHERE d.etablissement_id = $1 AND d.eleve_id = $2 AND d.domaine = 'scolarite'
            AND d.sensibilite IN ('C0', 'C1', 'C2') AND d.etat IN ('emis', 'depose', 'accepte')
            AND d.nature_code LIKE ANY ($3)
            AND EXISTS (SELECT 1 FROM ent_doc_version v
                         WHERE v.etablissement_id = d.etablissement_id AND v.document_id = d.id)
          ORDER BY d.nature_code, d.titre, d.id",
    )
    .bind(etab)
    .bind(eleve)
    .bind(
        NATURES
            .iter()
            .map(|n| format!("{}%", n.replace('_', "\\_")))
            .collect::<Vec<_>>(),
    )
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(l.into_iter()
        .map(|(id, titre, nature)| DocumentTransmissibleDto { id, titre, nature })
        .collect())
}

impl PgEnt {
    async fn transmission_exiger(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        depart: Uuid,
    ) -> Result<(Uuid, String), EntDbError> {
        if !self
            .a_action_etablissement(etab, actor, role, Action::ElevesSortie)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT eleve_id, statut FROM ent_depart WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(depart)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let l = l.ok_or_else(introuvable)?;
        commit(tx).await?;
        self.exiger_eleve_visible(etab, actor, role, l.0).await?;
        self.exiger_pas_de_conflit(etab, actor, role, l.0).await?;
        Ok(l)
    }

    pub async fn documents_transmissibles_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        depart: Uuid,
    ) -> Result<Vec<DocumentTransmissibleDto>, EntDbError> {
        let (eleve, _) = self.transmission_exiger(etab, actor, role, depart).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = transmissibles_tx(&mut tx, etab, eleve).await?;
        commit(tx).await?;
        Ok(l)
    }

    pub async fn transmissions_depart_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        depart: Uuid,
    ) -> Result<Vec<TransmissionDto>, EntDbError> {
        self.transmission_exiger(etab, actor, role, depart).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Vec<(
            Uuid,
            String,
            String,
            Vec<String>,
            DateTime<Utc>,
            Option<DateTime<Utc>>,
            Option<DateTime<Utc>>,
            bool,
        )> = sqlx::query_as(
            "SELECT id, destinataire, mode, titres, cree_le, expire_le, consultee_le,
                        coalesce(mode = 'lien' AND expire_le > now(), false)
                   FROM ent_depart_transmission
                  WHERE etablissement_id = $1 AND depart_id = $2 ORDER BY cree_le DESC, id",
        )
        .bind(etab)
        .bind(depart)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        Ok(l.into_iter()
            .map(|l| TransmissionDto {
                id: l.0,
                destinataire: l.1,
                mode: l.2,
                titres: l.3,
                cree_le: l.4,
                expire_le: l.5,
                consultee_le: l.6,
                ouvert: l.7,
            })
            .collect())
    }

    /// Enregistre le bordereau, coche « dossier transmis », informe les responsables et, par lien, écrit à l'accueil.
    pub async fn transmettre_dossier_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        depart: Uuid,
        b: &TransmissionBody,
    ) -> Result<Vec<TransmissionDto>, EntDbError> {
        let (eleve, statut) = self.transmission_exiger(etab, actor, role, depart).await?;
        if statut != "confirme" {
            return Err(conflit(
                "le départ doit être confirmé avant de transmettre le dossier",
            ));
        }
        let destinataire = b.destinataire.trim();
        if destinataire.is_empty() || destinataire.chars().count() > 200 {
            return Err(invalide("destinataire : de 1 à 200 caractères"));
        }
        if b.mode != "lien" && b.mode != "papier" {
            return Err(invalide("mode : lien ou papier"));
        }
        let email = b
            .email
            .as_deref()
            .map(|e| e.trim().to_lowercase())
            .filter(|e| !e.is_empty());
        if email
            .as_deref()
            .is_some_and(|e| !e.contains('@') || e.len() > 254)
        {
            return Err(invalide("adresse e-mail illisible"));
        }
        if b.mode == "lien" && email.is_none() {
            return Err(invalide("l'envoi par lien demande une adresse e-mail"));
        }
        if b.documents.is_empty() || b.documents.len() > DOCUMENTS_MAX {
            return Err(invalide("choisissez de 1 à 100 documents"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let possibles = transmissibles_tx(&mut tx, etab, eleve).await?;
        let mut titres = Vec::with_capacity(b.documents.len());
        for d in &b.documents {
            let doc = possibles
                .iter()
                .find(|p| p.id == *d)
                .ok_or_else(|| invalide("un document choisi n'est pas transmissible"))?;
            titres.push(doc.titre.clone());
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_depart_transmission
                (id, etablissement_id, depart_id, eleve_id, destinataire, email, mode, documents, titres, expire_le, cree_par)
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,
                     CASE WHEN $7 = 'lien' THEN now() + make_interval(days => $10::int) END, $11)",
        )
        .bind(id)
        .bind(etab)
        .bind(depart)
        .bind(eleve)
        .bind(destinataire)
        .bind(&email)
        .bind(&b.mode)
        .bind(&b.documents)
        .bind(&titres)
        .bind(i32::try_from(JOURS_LIEN_TRANSMISSION).unwrap_or(7))
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_depart_ligne (etablissement_id, depart_id, code, statut, maj_par)
             VALUES ($1,$2,'dossier_transmis','fait',$3)
             ON CONFLICT (depart_id, code) DO UPDATE SET statut = 'fait', motif = NULL, maj_par = EXCLUDED.maj_par, maj_le = now()",
        )
        .bind(etab)
        .bind(depart)
        .bind(actor)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let etablissement = nom_etablissement_tx(&mut tx, etab).await?;
        let (prenom, majeur): (String, bool) = sqlx::query_as(
            "SELECT prenom, coalesce(ent_eleve_est_majeur(date_naissance, date_naissance_precision,
                        date_naissance_statut, ent_aujourdhui_etab($1)), false)
               FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(eleve)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let mut envois: Vec<(String, String, String, String)> = Vec::new();
        if b.mode == "lien" {
            if let Some(to) = &email {
                envois.push((
                    format!("transmission:{id}"),
                    to.clone(),
                    "Dossier scolaire d'un élève".into(),
                    format!(
                        "Bonjour,\n\n{etablissement} vous transmet le dossier scolaire d'un élève qui rejoint {destinataire}.\n\n\
                         Ouvrez ce lien (valable {JOURS_LIEN_TRANSMISSION} jours) : {{LIEN}}\n"
                    ),
                ));
            }
        }
        // Un élève majeur est prévenu lui-même, à l'adresse de son compte ; ses parents ne le sont pas d'office.
        let destinataires: Vec<String> = if majeur {
            sqlx::query_scalar(
                "SELECT lower(u.email) FROM ent_eleve_compte c
                   JOIN ent_user u ON u.id = c.user_id
                  WHERE c.etablissement_id = $1 AND c.eleve_id = $2 AND u.email IS NOT NULL",
            )
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        } else {
            sqlx::query_scalar(
                "SELECT DISTINCT lower(p.email) FROM ent_eleve_lien_actif l
                   JOIN ent_personne p ON p.id = l.personne_id AND p.etablissement_id = l.etablissement_id
                  WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.autorite_parentale AND p.email IS NOT NULL
                    AND NOT EXISTS (SELECT 1 FROM ent_personne_reserve r
                                     WHERE r.etablissement_id = l.etablissement_id AND r.personne_id = p.id
                                       AND r.ne_pas_solliciter)",
            )
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?
        };
        let de_qui = if majeur {
            "de votre dossier".to_string()
        } else {
            format!("du dossier de {prenom}")
        };
        let liste = titres
            .iter()
            .map(|t| format!("- {t}"))
            .collect::<Vec<_>>()
            .join("\n");
        for to in destinataires {
            envois.push((
                format!("transmission-famille:{id}:{}", crate::notif_modules::uuid_stable(&to)),
                to,
                "Transmission du dossier scolaire".into(),
                format!(
                    "Bonjour,\n\n{etablissement} a transmis à {destinataire} les documents suivants {de_qui} :\n{liste}\n\n\
                     Vous pouvez en demander la consultation au secrétariat.\n"
                ),
            ));
        }
        for (cle, to, sujet, corps) in envois {
            sqlx::query(
                "INSERT INTO ent_inscription_envoi (id, etablissement_id, cle, kind, destinataire, sujet, corps)
                 VALUES ($1,$2,$3,'information',$4,$5,$6) ON CONFLICT (etablissement_id, cle) DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(cle)
            .bind(to)
            .bind(sujet)
            .bind(corps)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        commit(tx).await?;
        self.transmissions_depart_for_actor(etab, actor, role, depart)
            .await
    }

    /// Ferme un lien encore ouvert (mauvaise adresse, erreur de destinataire) ; un message pas encore parti est annulé.
    pub async fn fermer_transmission_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        depart: Uuid,
        id: Uuid,
    ) -> Result<Vec<TransmissionDto>, EntDbError> {
        self.transmission_exiger(etab, actor, role, depart).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_depart_transmission SET expire_le = now()
              WHERE etablissement_id = $1 AND depart_id = $2 AND id = $3 AND mode = 'lien' AND expire_le > now()",
        )
        .bind(etab)
        .bind(depart)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("ce lien est déjà fermé"));
        }
        sqlx::query(
            "UPDATE ent_inscription_envoi SET statut = 'annule'
              WHERE etablissement_id = $1 AND cle = $2 AND statut = 'a_envoyer'",
        )
        .bind(etab)
        .bind(format!("transmission:{id}"))
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        self.transmissions_depart_for_actor(etab, actor, role, depart)
            .await
    }

    pub async fn consulter_transmission(
        &self,
        etab: Uuid,
        id: Uuid,
        jeton: &str,
    ) -> Result<TransmissionPubliqueDto, EntDbError> {
        verifier_jeton(id, jeton)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(String, Vec<String>, DateTime<Utc>)> = sqlx::query_as(
            "SELECT btrim(e.prenom || ' ' || e.nom), t.titres, t.expire_le
               FROM ent_depart_transmission t
               JOIN ent_eleve e ON e.etablissement_id = t.etablissement_id AND e.id = t.eleve_id
              WHERE t.etablissement_id = $1 AND t.id = $2 AND t.mode = 'lien' AND t.expire_le > now()",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let l = l.ok_or_else(lien_invalide)?;
        let etablissement = nom_etablissement_tx(&mut tx, etab).await?;
        commit(tx).await?;
        Ok(TransmissionPubliqueDto {
            etablissement,
            eleve: l.0,
            titres: l.1,
            expire_le: l.2,
        })
    }

    /// Archive des documents du bordereau. Un document annulé depuis l'envoi n'y est plus.
    pub async fn archive_transmission(
        &self,
        etab: Uuid,
        id: Uuid,
        jeton: &str,
    ) -> Result<Vec<u8>, EntDbError> {
        verifier_jeton(id, jeton)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let t: Option<(Uuid, Vec<Uuid>)> = sqlx::query_as(
            "SELECT eleve_id, documents FROM ent_depart_transmission
              WHERE etablissement_id = $1 AND id = $2 AND mode = 'lien' AND expire_le > now()",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (eleve, documents) = t.ok_or_else(lien_invalide)?;
        let permis = transmissibles_tx(&mut tx, etab, eleve).await?;
        let mut fichiers = Vec::new();
        for doc in documents {
            let Some(p) = permis.iter().find(|p| p.id == doc) else {
                continue;
            };
            let (cle, sha): (String, String) = sqlx::query_as(
                "SELECT cle_objet, empreinte_sha256 FROM ent_doc_version
                  WHERE etablissement_id = $1 AND document_id = $2 ORDER BY numero_version DESC LIMIT 1",
            )
            .bind(etab)
            .bind(doc)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            fichiers.push((p.titre.clone(), cle, sha));
        }
        sqlx::query(
            "UPDATE ent_depart_transmission SET consultee_le = coalesce(consultee_le, now())
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(id)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        commit(tx).await?;
        let mut zip = crate::documents_zip::EcrivainZip::nouveau();
        let mut total = 0_usize;
        for (i, (titre, cle, sha)) in fichiers.iter().enumerate() {
            let octets = self.lire_objet_empreinte(etab, cle, Some(sha)).await?;
            total += octets.len();
            if total > OCTETS_MAX {
                return Err(conflit(
                    "dossier trop volumineux : transmettez-le sur papier",
                ));
            }
            let nom: String = titre
                .chars()
                .map(|c| {
                    if c.is_alphanumeric() || c == ' ' || c == '-' {
                        c
                    } else {
                        '_'
                    }
                })
                .take(80)
                .collect();
            zip.ajouter(&format!("{:02} {nom}.pdf", i + 1), &octets)
                .map_err(|_| conflit("archive impossible"))?;
        }
        Ok(zip.terminer())
    }
}
