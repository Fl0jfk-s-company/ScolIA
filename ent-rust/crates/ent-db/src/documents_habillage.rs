//! Socle 7 : **habillage des documents** d'un établissement. Une seule fonction, [`PgEnt::habillage_documents`], donne
//! à tous les modules l'allure à appliquer (style, couleur, logo, nom, coordonnées, mentions). Le logo se dépose ici ;
//! le style, la couleur et les mentions se règlent par `parametrer_identite_for_actor`.

use ent_auth::Action;
use ent_pdf::{Bloc, Contenu, Couleur, Gabarit, Habillage, Meta, Signature, Style};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::ref_commun::{db, Acteur};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Un logo plus lourd est refusé (il est incorporé dans chaque document).
pub const LOGO_OCTETS_MAX: usize = 1_000_000;

fn invalide(m: &'static str) -> EntDbError {
    EntDbError::Refus(RefusMetier::Invalide, m)
}

/// Ligne du profil d'établissement utile à l'en-tête.
#[derive(sqlx::FromRow, Default)]
struct Profil {
    nom_officiel: Option<String>,
    nom_usage: Option<String>,
    adresse: Option<String>,
    telephone: Option<String>,
    courriel_contact: Option<String>,
    uai: Option<String>,
}

async fn lire_profil(conn: &mut PgConnection, etab: Uuid) -> Result<Profil, EntDbError> {
    Ok(sqlx::query_as::<_, Profil>(
        "SELECT nom_officiel, nom_usage, adresse, telephone, courriel_contact, uai
           FROM ent_etablissement_profil WHERE etablissement_id = $1",
    )
    .bind(etab)
    .fetch_optional(conn)
    .await
    .map_err(db)?
    .unwrap_or_default())
}

async fn lire_cle_logo(conn: &mut PgConnection, etab: Uuid) -> Result<Option<String>, EntDbError> {
    let r: Option<(Option<String>,)> =
        sqlx::query_as("SELECT logo_cle FROM ent_doc_identite WHERE etablissement_id = $1")
            .bind(etab)
            .fetch_optional(conn)
            .await
            .map_err(db)?;
    Ok(r.and_then(|x| x.0))
}

fn non_vide(s: Option<String>) -> Option<String> {
    s.map(|x| x.trim().to_string()).filter(|x| !x.is_empty())
}

/// Lignes de coordonnées et pied de page d'un document, depuis le profil et l'identité réglés.
fn coordonnees_et_pied(
    adresse: Option<String>,
    telephone: Option<String>,
    courriel: Option<String>,
    mentions: Option<String>,
    uai: Option<String>,
) -> (Vec<String>, String) {
    let contact: Vec<String> = [non_vide(telephone), non_vide(courriel)].into_iter().flatten().collect();
    let mut coordonnees = Vec::new();
    if let Some(a) = non_vide(adresse) {
        coordonnees.push(a.replace('\n', ", "));
    }
    if !contact.is_empty() {
        coordonnees.push(contact.join(" — "));
    }
    let mut pied = Vec::new();
    if let Some(m) = non_vide(mentions) {
        pied.push(m);
    }
    if let Some(u) = non_vide(uai) {
        pied.push(format!("UAI {u}"));
    }
    (coordonnees, pied.join(" — "))
}

/// Ce que l'émetteur d'une pièce financière affiche : coordonnées et pied de page, dans la transaction d'émission.
pub(crate) async fn coordonnees_emetteur_tx(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<(Vec<String>, String), EntDbError> {
    let identite = crate::documents_repo::lire_identite(conn, etab).await?.0;
    let p = lire_profil(conn, etab).await?;
    Ok(coordonnees_et_pied(p.adresse, p.telephone, p.courriel_contact, identite.mentions_pied, p.uai))
}

impl PgEnt {
    /// L'habillage des documents de l'établissement. Rien n'est obligatoire : un établissement qui n'a rien réglé a
    /// quand même un document propre (style contemporain, couleur de départ, son nom).
    pub async fn habillage_documents(&self, etab: Uuid) -> Result<Habillage, EntDbError> {
        let identite = self.identite_documents(etab).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = lire_profil(&mut tx, etab).await?;
        let cle = lire_cle_logo(&mut tx, etab).await?;
        // Sans profil renseigné, le nom sous lequel l'établissement a été créé vaut mieux qu'un mot générique.
        let nom_cree: Option<String> =
            sqlx::query_scalar("SELECT nom FROM ent_etablissement WHERE id = $1")
                .bind(etab)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        tx.commit().await.map_err(db)?;
        // Un logo momentanément illisible ne bloque pas l'impression : le nom reste en en-tête.
        let logo = match cle {
            Some(c) => self.objet_get(&c).await.ok(),
            None => None,
        };
        let (coordonnees, mentions_pied) = coordonnees_et_pied(p.adresse, p.telephone, p.courriel_contact, identite.mentions_pied, p.uai);
        Ok(Habillage {
            style: Style::depuis_code(&identite.style_code),
            couleur: identite
                .couleur_principale
                .as_deref()
                .and_then(Couleur::depuis_hex),
            etablissement: non_vide(p.nom_usage)
                .or_else(|| non_vide(p.nom_officiel))
                .or_else(|| non_vide(nom_cree))
                .unwrap_or_else(|| "Établissement".to_string()),
            coordonnees,
            logo,
            mentions_pied,
            fenetre_gauche: identite.fenetre_enveloppe == "gauche",
        })
    }

    /// L'habillage des pièces financières : même allure, au nom de l'établissement ou de son organisme de gestion.
    pub async fn habillage_finances(&self, etab: Uuid) -> Result<Habillage, EntDbError> {
        let mut h = self.habillage_documents(etab).await?;
        h.etablissement = self.nom_etablissement_document(etab).await?;
        Ok(h)
    }

    /// Le courrier d'une décision d'inscription, en PDF à l'en-tête de l'établissement (mêmes droits que sa lecture).
    pub async fn courrier_decision_pdf_for_actor(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        decision_id: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        let c = self
            .courrier_decision_for_actor(etab, actor, role, decision_id)
            .await?;
        let h = self.habillage_documents(etab).await?;
        Ok(lettre_a_la_famille(&h, &c.objet, &c.corps))
    }

    /// Refuse qui n'a pas le droit de régler l'identité des documents.
    pub async fn exiger_parametrage_documents(&self, a: &Acteur<'_>) -> Result<(), EntDbError> {
        self.exiger_action_documents(a, Action::DocumentsModelesParametrer)
            .await
            .map(|_| ())
    }

    /// Vrai si un logo est déposé.
    pub async fn logo_documents_depose(&self, etab: Uuid) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let c = lire_cle_logo(&mut tx, etab).await?;
        tx.commit().await.map_err(db)?;
        Ok(c.is_some())
    }

    /// Dépose (ou remplace) le logo : JPEG ou PNG, 1 Mo au plus, vérifié avant d'être gardé.
    pub async fn logo_documents_deposer_for_actor(
        &self,
        a: &Acteur<'_>,
        octets: &[u8],
    ) -> Result<(), EntDbError> {
        self.exiger_action_documents(a, Action::DocumentsModelesParametrer)
            .await?;
        if octets.is_empty() || octets.len() > LOGO_OCTETS_MAX {
            return Err(invalide("le logo doit peser au plus 1 Mo"));
        }
        ent_pdf::lire_image(octets).map_err(|_| {
            invalide("logo refusé : JPEG, ou PNG 8 bits non entrelacé de 4000 px au plus")
        })?;
        let png = octets.starts_with(b"\x89PNG");
        let (ext, mime) = if png {
            ("png", "image/png")
        } else {
            ("jpg", "image/jpeg")
        };
        // Les métadonnées (position, auteur) n'ont rien à faire dans des documents envoyés aux familles.
        let propre = crate::photo_nettoyage::sans_metadonnees(mime, octets)
            .map_err(|_| invalide("logo refusé : image illisible"))?;
        let cle = ent_object::ObjectStore::key_for(
            a.etablissement_id,
            "documents-logo",
            Uuid::new_v4(),
            ext,
        );
        let info = self.objet_put(&cle, &propre).await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let avant = lire_cle_logo(&mut tx, a.etablissement_id).await?;
        crate::objets::enregistrer_objet(&mut *tx, a.etablissement_id, &info, Some(mime)).await?;
        ecrire_cle(&mut tx, a, Some(&cle)).await?;
        tx.commit().await.map_err(db)?;
        self.retirer_objet_logo(a.etablissement_id, avant).await;
        Ok(())
    }

    /// Retire le logo : les documents suivants n'en portent plus (ceux déjà émis ne changent pas).
    pub async fn logo_documents_retirer_for_actor(&self, a: &Acteur<'_>) -> Result<(), EntDbError> {
        self.exiger_action_documents(a, Action::DocumentsModelesParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), a.etablissement_id)
            .await
            .map_err(db)?;
        let avant = lire_cle_logo(&mut tx, a.etablissement_id).await?;
        if avant.is_some() {
            ecrire_cle(&mut tx, a, None).await?;
        }
        tx.commit().await.map_err(db)?;
        self.retirer_objet_logo(a.etablissement_id, avant).await;
        Ok(())
    }

    /// L'ancien fichier est supprimé après coup ; un échec laisse un objet orphelin, sans autre effet.
    async fn retirer_objet_logo(&self, etab: Uuid, cle: Option<String>) {
        let Some(cle) = cle else { return };
        if self.objet_supprimer(&cle).await.is_ok() {
            if let Ok(mut tx) = TenantTx::begin(self.pool(), etab).await {
                if crate::objets::marquer_objet_supprime(&mut *tx, etab, &cle)
                    .await
                    .is_ok()
                {
                    let _ = tx.commit().await;
                }
            }
        }
    }

    /// Aperçu d'un style avant de l'enregistrer : un certificat d'exemple, sans aucune donnée réelle.
    pub async fn apercu_identite_for_actor(
        &self,
        a: &Acteur<'_>,
        style_code: Option<&str>,
        couleur: Option<&str>,
    ) -> Result<Vec<u8>, EntDbError> {
        self.exiger_action_documents(a, Action::DocumentsModelesParametrer)
            .await?;
        let mut h = self.habillage_documents(a.etablissement_id).await?;
        if let Some(s) = style_code {
            h.style = Style::depuis_code(s);
        }
        if let Some(c) = couleur.filter(|c| !c.is_empty()) {
            h.couleur = Couleur::depuis_hex(c);
        }
        Ok(ent_pdf::rendre_document(
            Meta {
                titre: "Aperçu".into(),
                ..Meta::default()
            },
            &h,
            &exemple(),
        ))
    }
}

/// Met en lettre à en-tête un projet de courrier déjà rédigé (objet, corps) : la signature du texte devient un bloc
/// de signature. Utilisée par les décisions d'inscription.
pub fn lettre_a_la_famille(habillage: &Habillage, objet: &str, corps: &str) -> Vec<u8> {
    let corps = corps
        .strip_suffix("Cordialement,\nLa direction")
        .unwrap_or(corps);
    let mut blocs: Vec<Bloc> = corps
        .split("\n\n")
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|p| Bloc::Paragraphe(p.to_string()))
        .collect();
    blocs.push(Bloc::Paragraphe("Cordialement,".into()));
    ent_pdf::rendre_document(
        Meta {
            titre: objet.to_string(),
            ..Meta::default()
        },
        habillage,
        &Contenu {
            gabarit: Gabarit::Lettre,
            titre: objet.to_string(),
            destinataire: vec!["Aux responsables légaux".into()],
            objet: Some(objet.to_string()),
            blocs,
            signatures: vec![Signature {
                qualite: "La direction".into(),
                nom: None,
            }],
            ..Contenu::default()
        },
    )
}

async fn ecrire_cle(
    conn: &mut PgConnection,
    a: &Acteur<'_>,
    cle: Option<&str>,
) -> Result<(), EntDbError> {
    sqlx::query(
        "INSERT INTO ent_doc_identite (etablissement_id, logo_cle, modifie_par) VALUES ($1,$2,$3)
         ON CONFLICT (etablissement_id) DO UPDATE SET logo_cle = EXCLUDED.logo_cle,
             version = ent_doc_identite.version + 1, modifie_le = now(), modifie_par = EXCLUDED.modifie_par",
    )
    .bind(a.etablissement_id)
    .bind(cle)
    .bind(a.user_id)
    .execute(&mut *conn)
    .await
    .map_err(db)?;
    sqlx::query(
        "INSERT INTO ent_doc_journal (id, etablissement_id, action, acteur_user_id, cible, apres)
         VALUES ($1,$2,'parametrage_modifie',$3,'logo',$4)",
    )
    .bind(Uuid::new_v4())
    .bind(a.etablissement_id)
    .bind(a.user_id)
    .bind(if cle.is_some() {
        "logo déposé"
    } else {
        "logo retiré"
    })
    .execute(conn)
    .await
    .map_err(db)?;
    Ok(())
}

fn exemple() -> Contenu {
    Contenu {
        gabarit: Gabarit::Attestation,
        titre: "Certificat de scolarité".into(),
        reference: Some("Exemple — aucune valeur".into()),
        concerne: vec![
            ("Élève".into(), "Camille EXEMPLE".into()),
            ("Né(e) le".into(), "14/05/2012".into()),
            ("Classe".into(), "4e B".into()),
        ],
        blocs: vec![
            Bloc::Paragraphe(
                "Nous certifions que l'élève désigné ci-dessus est scolarisé dans notre établissement \
                 pour l'année scolaire en cours."
                    .into(),
            ),
            Bloc::Paragraphe(
                "Ce certificat est délivré pour servir et valoir ce que de droit.".into(),
            ),
        ],
        lieu_date: Some("Fait le 1er septembre".into()),
        signatures: vec![Signature {
            qualite: "Le chef d'établissement".into(),
            nom: None,
        }],
        ..Contenu::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_lettre_reprend_le_texte_avec_une_seule_signature() {
        let pdf = lettre_a_la_famille(
            &Habillage::simple("Collège Test"),
            "Dossier R-1 : décision",
            "Madame, Monsieur,\n\nLéa est admise.\n\nCordialement,\nLa direction",
        );
        let t = ent_pdf::releve::texte(&pdf);
        assert!(
            t.contains("Léa est admise.") && t.contains("Collège Test"),
            "{t}"
        );
        assert_eq!(t.matches("La direction").count(), 1, "{t}");
    }
}
