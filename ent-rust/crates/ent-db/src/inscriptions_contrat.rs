//! I7 : contrat de scolarisation d'un dossier d'admission. Le texte vient de la trame « contrat de scolarisation »
//! (réécrite par l'établissement le cas échéant), il est figé à la proposition ; la famille le signe en ligne depuis
//! son espace (adresse vérifiée ou session), et la condition « contrat signé » est alors remplie.

use crate::inscriptions::{commit, conflit, db, dossier_tx, invalide, suivi_tx};
use crate::inscriptions_attente::reevaluer_tx;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use ent_auth::Action;
use ent_courriers::{Bloc, Compose, Reglage, Valeurs};
use ent_types::inscriptions_contrat::{ContratDto, PropositionContratBody, SignatureContratBody};
use uuid::Uuid;

const CHAMPS: &str = "id, texte, empreinte, propose_le, signe_le, signataire_nom";

type Ligne = (
    Uuid,
    String,
    String,
    chrono::DateTime<chrono::Utc>,
    Option<chrono::DateTime<chrono::Utc>>,
    Option<String>,
);

fn dto((id, texte, empreinte, propose_le, signe_le, signataire_nom): Ligne) -> ContratDto {
    ContratDto {
        id,
        texte,
        empreinte,
        propose_le,
        signe_le,
        signataire_nom,
    }
}

/// Le document composé, en texte simple : lisible à l'écran, sur téléphone et à l'impression.
pub(crate) fn texte_de(c: &Compose) -> String {
    let mut t = vec![c.titre.clone()];
    for b in &c.blocs {
        match b {
            Bloc::Paragraphe(p) | Bloc::Encadre(p) => t.push(p.clone()),
            Bloc::SousTitre(s) => t.push(s.clone()),
            Bloc::Champs(l) => t.push(
                l.iter()
                    .map(|(k, v)| format!("{k} : {v}"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            Bloc::Liste(l) | Bloc::Cases(l) => t.push(
                l.iter()
                    .map(|x| format!("- {x}"))
                    .collect::<Vec<_>>()
                    .join("\n"),
            ),
            Bloc::Tableau { colonnes, lignes } => {
                let mut r = vec![colonnes.join(" | ")];
                r.extend(lignes.iter().map(|l| l.join(" | ")));
                t.push(r.join("\n"));
            }
            Bloc::LignesVides(_) | Bloc::Coupon { .. } | Bloc::SautDePage => {}
        }
    }
    t.join("\n\n")
}

impl PgEnt {
    /// Propose (ou repropose) le contrat à la famille d'un élève admis. Un contrat signé ne se remplace plus.
    pub async fn proposer_contrat_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        dossier: Uuid,
        b: &PropositionContratBody,
    ) -> Result<ContratDto, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        for v in [
            &b.contribution,
            &b.modalites,
            &b.acompte,
            &b.preavis,
            &b.options,
        ] {
            if v.as_deref().is_some_and(|v| v.chars().count() > 600) {
                return Err(invalide("un champ du contrat dépasse 600 caractères"));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = dossier_tx(&mut tx, etab, dossier).await?;
        if d.nature != "admission" || d.etat != "admis" {
            return Err(conflit(
                "le contrat se propose à un élève admis, avant son inscription",
            ));
        }
        let signe: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_inscription_contrat
              WHERE etablissement_id = $1 AND dossier_id = $2 AND remplace_le IS NULL AND signe_le IS NOT NULL)",
        )
        .bind(etab)
        .bind(dossier)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if signe {
            return Err(conflit("le contrat est déjà signé"));
        }
        let etablissement =
            crate::inscriptions_accords::nom_etablissement_tx(&mut tx, etab).await?;
        let responsables: Vec<String> = sqlx::query_scalar(
            "SELECT trim(coalesce(prenom,'') || ' ' || coalesce(nom,'')) FROM ent_inscription_responsable
              WHERE etablissement_id = $1 AND dossier_id = $2 ORDER BY rang",
        )
        .bind(etab)
        .bind(dossier)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let annee: Option<String> = sqlx::query_scalar(
            "SELECT annee_cible FROM ent_inscription_campagne WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(d.campagne_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        // Le signataire pour l'établissement est la direction, jamais l'agent qui prépare le contrat : son nom s'il
        // n'y a qu'un compte de direction (ou si c'est lui qui propose), sinon la fonction seule.
        let directions: Vec<(Uuid, Option<String>)> = sqlx::query_as(
            "SELECT u.id, u.display_name FROM ent_membership m JOIN ent_user u ON u.id = m.user_id
              WHERE m.etablissement_id = $1 AND m.role = 'direction' AND m.etat = 'ouvert'",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let chef: Option<String> = directions
            .iter()
            .find(|d| d.0 == actor)
            .or_else(|| (directions.len() == 1).then(|| &directions[0]))
            .and_then(|d| d.1.clone());
        let modele = ent_courriers::modele("contrat_scolarisation")
            .ok_or_else(|| invalide("trame de contrat absente"))?;
        let reglage: Option<(Option<String>, Option<String>)> = sqlx::query_as(
            "SELECT corps, ajout FROM ent_courrier_reglage WHERE etablissement_id = $1 AND code = $2",
        )
        .bind(etab)
        .bind(modele.code)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let reglage = reglage
            .map(|(corps, ajout)| Reglage { corps, ajout })
            .unwrap_or_default();
        let mut v = Valeurs::default()
            .avec("etablissement", etablissement.clone())
            .avec(
                "chef",
                chef.unwrap_or_else(|| "le chef d'établissement".into()),
            )
            .avec("responsables", responsables.join(" ; "))
            .avec("eleve", format!("{} {}", d.eleve_prenom, d.eleve_nom))
            .avec(
                "classe",
                d.niveau_demande
                    .clone()
                    .unwrap_or_else(|| "à préciser".into()),
            )
            .avec("annee", annee.unwrap_or_else(|| "à venir".into()));
        if let Some(n) = d.eleve_date_naissance {
            v.mettre("naissance", n.format("%d/%m/%Y").to_string());
        }
        if let Some(r) = &d.regime_demande {
            v.mettre("regime", r.clone());
        }
        for (cle, val) in [
            ("contribution", &b.contribution),
            ("modalites", &b.modalites),
            ("acompte", &b.acompte),
            ("preavis", &b.preavis),
            ("options", &b.options),
        ] {
            if let Some(val) = val {
                v.mettre(cle, val.clone());
            }
        }
        let compose = ent_courriers::composer(modele, &v, &reglage)
            .map_err(|e| {
                tracing::warn!(erreur = %e, "contrat : trame incomplète");
                invalide("la trame du contrat de votre établissement est incomplète : vérifiez-la dans les courriers")
            })?;
        let texte = texte_de(&compose);
        let empreinte = crate::documents_signature::sha256_hex(texte.as_bytes());
        sqlx::query(
            "UPDATE ent_inscription_contrat SET remplace_le = now()
              WHERE etablissement_id = $1 AND dossier_id = $2 AND remplace_le IS NULL",
        )
        .bind(etab)
        .bind(dossier)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        let id = Uuid::new_v4();
        let ligne: Ligne = sqlx::query_as(&format!(
            "INSERT INTO ent_inscription_contrat (id, etablissement_id, dossier_id, texte, empreinte, propose_par)
             VALUES ($1,$2,$3,$4,$5,$6) RETURNING {CHAMPS}"
        ))
        .bind(id)
        .bind(etab)
        .bind(dossier)
        .bind(&texte)
        .bind(&empreinte)
        .bind(actor)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(email) = &d.deposant_email {
            let lien = format!(
                "{}/web/preinscription",
                crate::inscriptions_reactions::base_publique()
            );
            sqlx::query(
                "INSERT INTO ent_inscription_envoi
                    (id, etablissement_id, dossier_id, cle, kind, destinataire, sujet, corps)
                 VALUES ($1,$2,$3,$4,'information',$5,$6,$7)",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(dossier)
            .bind(format!("contrat:{id}"))
            .bind(email)
            .bind("Le contrat de scolarisation est à signer")
            .bind(format!(
                "Bonjour,\n\nLe contrat de scolarisation de {} {} est prêt. Lisez-le et signez-le depuis votre espace : {lien}\n\n{etablissement}",
                d.eleve_prenom, d.eleve_nom
            ))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        suivi_tx(
            &mut tx,
            etab,
            dossier,
            "commentaire",
            None,
            Some("Contrat de scolarisation proposé à la famille"),
            true,
            Some(actor),
        )
        .await?;
        commit(tx).await?;
        Ok(dto(ligne))
    }

    /// Le contrat courant d'un dossier, pour le secrétariat.
    pub async fn contrat_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        dossier: Uuid,
    ) -> Result<Option<ContratDto>, EntDbError> {
        self.ins_exiger(etab, actor, role, Action::InscriptionsGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<Ligne> = sqlx::query_as(&format!(
            "SELECT {CHAMPS} FROM ent_inscription_contrat
              WHERE etablissement_id = $1 AND dossier_id = $2 AND remplace_le IS NULL"
        ))
        .bind(etab)
        .bind(dossier)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.map(dto))
    }

    /// Le contrat tel que la famille le lit : rien tant qu'une décision est en cours de modification.
    pub async fn contrat_famille(
        &self,
        etab: Uuid,
        jeton: &str,
        dossier: Uuid,
    ) -> Result<Option<ContratDto>, EntDbError> {
        self.dossier_du_deposant(etab, jeton, dossier).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if crate::inscriptions_decisions::visibilite_famille_tx(&mut tx, etab, dossier)
            .await?
            .is_some()
        {
            return Ok(None);
        }
        let l: Option<Ligne> = sqlx::query_as(&format!(
            "SELECT {CHAMPS} FROM ent_inscription_contrat
              WHERE etablissement_id = $1 AND dossier_id = $2 AND remplace_le IS NULL"
        ))
        .bind(etab)
        .bind(dossier)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        Ok(l.map(dto))
    }

    /// Signature par la famille : le nom saisi, l'adresse vérifiée, la date et l'empreinte du texte lu.
    pub async fn signer_contrat_famille(
        &self,
        etab: Uuid,
        jeton: &str,
        dossier: Uuid,
        b: &SignatureContratBody,
    ) -> Result<ContratDto, EntDbError> {
        let (v, _) = self.dossier_du_deposant(etab, jeton, dossier).await?;
        let nom = b.nom.trim();
        if nom.chars().count() < 3 || nom.chars().count() > 200 {
            return Err(invalide("écrivez votre nom et votre prénom"));
        }
        if !b.accepte {
            return Err(invalide("cochez la case d'acceptation du contrat"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let d = dossier_tx(&mut tx, etab, dossier).await?;
        crate::inscriptions_decisions::exiger_dossier_stable_famille_tx(&mut tx, etab, dossier)
            .await?;
        if d.etat != "admis" {
            return Err(conflit("ce contrat ne se signe plus"));
        }
        let ligne: Option<Ligne> = sqlx::query_as(&format!(
            "UPDATE ent_inscription_contrat SET signe_le = now(), signataire_nom = $4, signataire_email = $5
              WHERE etablissement_id = $1 AND dossier_id = $2 AND empreinte = $3
                AND remplace_le IS NULL AND signe_le IS NULL
          RETURNING {CHAMPS}"
        ))
        .bind(etab)
        .bind(dossier)
        .bind(&b.empreinte)
        .bind(nom)
        .bind(&v.email)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some(ligne) = ligne else {
            return Err(conflit(
                "le contrat a changé ou est déjà signé : rechargez la page",
            ));
        };
        sqlx::query(
            "UPDATE ent_inscription_condition
                SET remplie = true, remplie_le = now(), source = 'famille', source_ref = $3, motif = NULL
              WHERE etablissement_id = $1 AND dossier_id = $2 AND code = 'contrat_signe' AND NOT remplie",
        )
        .bind(etab)
        .bind(dossier)
        .bind(ligne.0)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        // La signature peut être la dernière condition : le dossier se confirme alors, comme après la réponse.
        reevaluer_tx(&mut tx, etab, dossier, None, true).await?;
        suivi_tx(
            &mut tx,
            etab,
            dossier,
            "condition",
            None,
            Some(&format!(
                "Contrat de scolarisation signé en ligne par {nom}"
            )),
            true,
            None,
        )
        .await?;
        commit(tx).await?;
        Ok(dto(ligne))
    }
}
