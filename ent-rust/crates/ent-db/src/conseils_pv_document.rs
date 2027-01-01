//! Le procès-verbal validé, versé au registre des documents (socle 7) : émis une fois, immuable, lisible par la direction
//! et les membres du personnel présents à la séance. Il porte les décisions, jamais les échanges sur les cas.

use chrono::{DateTime, Utc};
use ent_auth::{Action, Role};
use ent_pdf::Meta;
use uuid::Uuid;

use crate::documents::{DemandeRendu, DonneeRendu, ErreurRendu, CONSEIL_PV};
use crate::documents_repo::{DemandeEmission, Moteur, SujetDoc};
use crate::ref_commun::{db, introuvable, Acteur};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

const PREFIXE: &str = "l";
const LONGUEUR_MAX: usize = 3800;

/// Rendu : les lignes figées à l'émission, dans l'ordre.
pub(crate) fn rendre(d: &DemandeRendu<'_>) -> Result<Vec<u8>, ErreurRendu> {
    let lignes: Vec<String> = (0..)
        .map_while(|i| {
            d.donnees
                .iter()
                .find(|x| x.cle == format!("{PREFIXE}{i:04}"))
                .map(|x| x.valeur.clone())
        })
        .collect();
    if lignes.is_empty() {
        return Err(ErreurRendu::Impossible("procès-verbal vide".into()));
    }
    let meta = Meta {
        titre: d.nature.libelle.to_string(),
        auteur: d.entite_raison_sociale.to_string(),
        creation: None,
    };
    Ok(ent_pdf::rendre_lignes(
        meta,
        "Document établi par l'établissement",
        &lignes,
    ))
}

/// Coupe un texte en lignes assez courtes pour être figées.
fn decouper(texte: &str, sortie: &mut Vec<String>) {
    for ligne in texte.lines() {
        let lettres: Vec<char> = ligne.chars().collect();
        if lettres.is_empty() {
            sortie.push(String::new());
        }
        for morceau in lettres.chunks(LONGUEUR_MAX) {
            sortie.push(morceau.iter().collect());
        }
    }
}

impl PgEnt {
    /// Verse le procès-verbal validé (une seule fois) et rend l'identifiant du document.
    async fn verser_pv(
        &self,
        a: &Acteur<'_>,
        conseil: Uuid,
        moteur: &Moteur<'_>,
    ) -> Result<Uuid, EntDbError> {
        let etab = a.etablissement_id;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        type Ligne = (
            String,
            Option<String>,
            Option<String>,
            DateTime<Utc>,
            String,
            String,
            Option<String>,
            Option<DateTime<Utc>>,
        );
        let l: Option<Ligne> = sqlx::query_as(
            "SELECT p.etat, p.texte_synthese, p.interventions_delegues, c.debut, k.libelle, q.libelle,
                    u.display_name, p.valide_le
               FROM cns_pv p
               JOIN cns_conseil c ON c.etablissement_id = p.etablissement_id AND c.id = p.conseil_id
               JOIN ent_classe k ON k.etablissement_id = c.etablissement_id AND k.id = c.classe_id
               JOIN ent_periode q ON q.etablissement_id = c.etablissement_id AND q.id = c.periode_id
               LEFT JOIN ent_user u ON u.id = p.valide_par
              WHERE p.etablissement_id = $1 AND p.conseil_id = $2 FOR UPDATE OF p",
        )
        .bind(etab)
        .bind(conseil)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((etat, synthese, interventions, debut, classe, periode, president, valide_le)) = l
        else {
            return Err(introuvable());
        };
        // La ligne du procès-verbal reste verrouillée jusqu'à la fin : deux demandes ne versent qu'un document.
        let document: Option<Uuid> = sqlx::query_scalar(
            "SELECT id FROM ent_doc_document WHERE etablissement_id = $1 AND source_type = 'proces_verbal' AND source_id = $2
                AND nature_code = $3 LIMIT 1",
        )
        .bind(etab)
        .bind(conseil)
        .bind(CONSEIL_PV.code)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if let Some(d) = document {
            return Ok(d);
        }
        if etat != "valide" {
            return Err(crate::internat_nuit::conflit(
                "le procès-verbal n'est pas encore validé",
            ));
        }
        let jour = |d: DateTime<Utc>| {
            domain_eleve::horloge::date_paris(d)
                .format("%d/%m/%Y")
                .to_string()
        };
        let mut lignes = vec![
            "Procès-verbal du conseil de classe".to_string(),
            format!("Classe : {classe}, {periode}, séance du {}", jour(debut)),
        ];
        if let (Some(p), Some(v)) = (&president, valide_le) {
            lignes.push(format!(
                "Présidence : {p}, procès-verbal validé le {}",
                jour(v)
            ));
        }
        let presences: Vec<(String, String)> = sqlx::query_as(
            "SELECT u.display_name, p.presence FROM cns_participant p JOIN ent_user u ON u.id = p.user_id
              WHERE p.etablissement_id = $1 AND p.conseil_id = $2 ORDER BY u.display_name, u.id",
        )
        .bind(etab)
        .bind(conseil)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (titre, codes) in [
            ("Présents", &["present", "distance"][..]),
            ("Excusés", &["excuse"][..]),
            ("Absents", &["absent"][..]),
        ] {
            let noms: Vec<&str> = presences
                .iter()
                .filter(|(_, p)| codes.contains(&p.as_str()))
                .map(|(n, _)| n.as_str())
                .collect();
            if !noms.is_empty() {
                decouper(&format!("{titre} : {}", noms.join(", ")), &mut lignes);
            }
        }
        for (titre, texte) in [
            ("Synthèse de la classe", synthese),
            ("Interventions des délégués", interventions),
        ] {
            if let Some(t) = texte {
                lignes.push("---".into());
                lignes.push(titre.into());
                decouper(&t, &mut lignes);
            }
        }
        let decisions: Vec<(String, String, Option<String>, Option<String>, Vec<String>)> =
            sqlx::query_as(
                "SELECT e.nom, e.prenom, x.proposition_nature, x.avis_examen,
                        ARRAY(SELECT t.libelle FROM cns_examen_mention m
                                JOIN cns_mention_type t ON t.etablissement_id = m.etablissement_id AND t.id = m.mention_type_id
                               WHERE m.etablissement_id = x.etablissement_id AND m.examen_id = x.id AND t.imprimee
                               ORDER BY t.ordre, t.libelle)
                   FROM cns_examen x JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id
                  WHERE x.etablissement_id = $1 AND x.conseil_id = $2 AND x.etat = 'arrete'
                  ORDER BY e.nom, e.prenom",
            )
            .bind(etab)
            .bind(conseil)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        lignes.push("---".into());
        lignes.push("Décisions".into());
        for (nom, prenom, proposition, avis, mentions) in decisions {
            let mut parties = mentions;
            parties.extend(proposition.map(|p| format!("proposition : {}", p.replace('_', " "))));
            parties.extend(avis.map(|a| format!("avis pour l'examen : {}", a.replace('_', " "))));
            if !parties.is_empty() {
                decouper(
                    &format!("{} {prenom} : {}", nom.to_uppercase(), parties.join(" ; ")),
                    &mut lignes,
                );
            }
        }
        let donnees = lignes
            .into_iter()
            .enumerate()
            .map(|(i, valeur)| DonneeRendu {
                cle: format!("{PREFIXE}{i:04}"),
                valeur,
            })
            .collect();
        let emis = self
            .emettre_document_verifie(
                a,
                DemandeEmission {
                    nature_code: CONSEIL_PV.code.to_string(),
                    sujet: SujetDoc::Etablissement,
                    titre: format!("Procès-verbal du conseil de classe, {classe}, {periode}")
                        .chars()
                        .take(200)
                        .collect(),
                    annee_scolaire_id: None,
                    donnees,
                    destinataires: vec![],
                    source: Some(("conseils".into(), "proces_verbal".into(), conseil)),
                    au_nom_de_agent_id: None,
                    langue: "fr".into(),
                },
                moteur,
            )
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(emis.document_id)
    }

    /// Le procès-verbal validé en PDF : la direction, et le personnel présent à la séance. Versé au premier accès.
    pub async fn pv_document_pdf_a(
        &self,
        a: &Acteur<'_>,
        conseil: Uuid,
        moteur: &Moteur<'_>,
    ) -> Result<Vec<u8>, EntDbError> {
        let etab = a.etablissement_id;
        if !Role::parse(a.role).is_some_and(|r| r.is_staff()) {
            return Err(EntDbError::Forbidden);
        }
        let direction = self
            .a_action_etablissement(etab, a.user_id, a.role, Action::ConseilsPlanifier)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let present: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM cns_participant WHERE etablissement_id = $1 AND conseil_id = $2 AND user_id = $3
                              AND presence IN ('present','distance'))
                 OR EXISTS (SELECT 1 FROM cns_conseil WHERE etablissement_id = $1 AND id = $2
                              AND (president_user_id = $3 OR secretaire_user_id = $3))",
        )
        .bind(etab)
        .bind(conseil)
        .bind(a.user_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        if !direction && !present {
            return Err(introuvable());
        }
        let document = self.verser_pv(a, conseil, moteur).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let (cle, sha): (String, String) = sqlx::query_as(
            "SELECT v.cle_objet, v.empreinte_sha256 FROM ent_doc_document d
               JOIN ent_doc_version v ON v.etablissement_id = d.etablissement_id AND v.document_id = d.id
                    AND v.numero_version = d.version_courante
              WHERE d.etablissement_id = $1 AND d.id = $2 AND d.etat = 'emis'",
        )
        .bind(etab)
        .bind(document)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        self.lire_objet_empreinte(etab, &cle, Some(&sha)).await
    }
}
