//! Socle N1, mise en service du module Demandes : ouverture par défaut, détail d'une demande, réponses avec
//! fichiers, clôture, avis et registre de santé et de sécurité au travail.
//!
//! Tout accès à une demande passe par la garde unique [`charger_pour_acces`] : ce module n'en crée pas d'autre.

use crate::demandes::{
    charger_pour_acces, Geste, Issue, Lien, RefusDemande, SourcesDemandes, Statut,
};
use crate::demandes_catalogue as cat;
use crate::demandes_echanges::{DocumentsAbsents, Fil, NouveauMessage};
use crate::demandes_files::{charger_graphe, jour_metier};
use crate::demandes_routage::code_public;
use crate::notif_modules::{notifier_comptes, Avis};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::{etablissements_systeme, ContexteSysteme, TenantTx};
use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Role;
use ent_object::presign::{Disposition, LinkSpec};
use ent_object::upload::UsageFichier;
use ent_object::ObjectStore;
use sqlx::PgConnection;
use uuid::Uuid;

/// Fichiers par message au plus.
pub const FICHIERS_PAR_MESSAGE: usize = 4;
/// Fichiers par demande au plus (même plafond que les pièces, NXN-01).
pub const FICHIERS_PAR_DEMANDE: i64 = 12;
/// Code de la nature « fiche du registre santé et sécurité au travail ».
pub const NATURE_RSST: &str = "securite.signalement_rsst";

/// Un fichier reçu avant contrôle.
#[derive(Debug, Clone)]
pub struct FichierJoint {
    pub nom: String,
    pub mime: String,
    pub contenu: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FichierVu {
    pub id: Uuid,
    pub message_id: Option<Uuid>,
    pub interne: bool,
    pub mime: String,
    pub taille: i64,
    pub le: DateTime<Utc>,
}

/// Une ligne du registre santé et sécurité.
#[derive(Debug, Clone)]
pub struct LigneRegistre {
    pub id: Uuid,
    pub numero: String,
    pub statut: String,
    pub agent: String,
    pub depose_le: Option<DateTime<Utc>>,
    pub date_constat: Option<NaiveDate>,
    pub lieu: Option<String>,
    pub observations: Option<String>,
    pub suggestions: Option<String>,
    /// Dernière réponse visible de l'agent : les mesures prises ou prévues.
    pub mesures: Option<String>,
    pub clos_le: Option<DateTime<Utc>>,
}


/// Une démarche telle que l'établissement la règle.
#[derive(Debug, Clone)]
pub struct NatureReglee {
    pub code: &'static str,
    pub libelle: &'static str,
    pub publics_possibles: Vec<&'static str>,
    pub actif: bool,
    pub publics: Vec<String>,
    pub file_code: String,
}

/// Une règle qui fait membre d'un service.
#[derive(Debug, Clone)]
pub struct RegleLue {
    pub id: Uuid,
    pub file_id: Uuid,
    pub source: String,
    pub code: Option<String>,
    pub personne: Option<String>,
    pub responsable: bool,
}

#[derive(Debug, Clone)]
pub struct ServiceRegle {
    pub id: Uuid,
    pub code: String,
    pub libelle: String,
    pub membres: Vec<String>,
    pub regles: Vec<RegleLue>,
}

#[derive(Debug, Clone)]
pub struct ReglagesDemandes {
    pub natures: Vec<NatureReglee>,
    pub services: Vec<ServiceRegle>,
    /// Personnels en poste, à désigner dans un service.
    pub agents: Vec<(Uuid, String)>,
}

impl PgEnt {
    /// Met en service le module pour un établissement : crée les services par défaut (s'ils manquent) et ouvre,
    /// pour les démarches **jamais réglées**, tous les publics de leur déclaration. Une démarche déjà réglée
    /// (ouverte, fermée, publics choisis) n'est jamais touchée. Rend le nombre de démarches ouvertes.
    pub async fn ouvrir_demandes_defaut(&self, etab: Uuid) -> Result<usize, RefusDemande> {
        let deja: i64 = {
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_dem_nature_etab WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_one(&mut *tx)
                .await?;
            tx.commit().await?;
            n
        };
        let total = cat::toutes_les_natures().count() as i64;
        if deja >= total {
            return Ok(0);
        }
        self.creer_files_defaut(etab, None).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let mut ouvertes = 0;
        for n in cat::toutes_les_natures() {
            let r = sqlx::query(
                "INSERT INTO ent_dem_nature_etab (id, etablissement_id, nature_code, actif)
                 VALUES ($1, $2, $3, true) ON CONFLICT (etablissement_id, nature_code) DO NOTHING",
            )
            .bind(Uuid::new_v4())
            .bind(etab)
            .bind(n.code)
            .execute(&mut *tx)
            .await?;
            if r.rows_affected() == 0 {
                continue;
            }
            for p in n.publics {
                sqlx::query("INSERT INTO ent_dem_nature_public (etablissement_id, nature_code, public_code) VALUES ($1, $2, $3) ON CONFLICT DO NOTHING")
                    .bind(etab)
                    .bind(n.code)
                    .bind(code_public(*p))
                    .execute(&mut *tx)
                    .await?;
            }
            ouvertes += 1;
        }
        tx.commit().await?;
        Ok(ouvertes)
    }

    /// Tâche de fond : met en service chaque établissement qui ne l'est pas encore (idempotent).
    pub async fn ouvrir_demandes_partout(&self) -> Result<usize, EntDbError> {
        let etabs = etablissements_systeme(self.pool(), ContexteSysteme::JobPlanifie("demandes_ouverture")).await?;
        let mut n = 0;
        for etab in etabs {
            match self.ouvrir_demandes_defaut(etab).await {
                Ok(k) => n += k,
                Err(e) => tracing::warn!(error = %e, "demandes : mise en service non faite"),
            }
        }
        Ok(n)
    }

    /// L'état de lien de l'acteur avec une demande : `traitant` (membre du service) ou `demandeur`
    /// (demandeur, déposant, co-demandeur, copie interne). 404 neutre sinon.
    pub async fn lien_demande_for_actor(
        &self,
        etab: Uuid,
        user_id: Uuid,
        role: &str,
        sources: &dyn SourcesDemandes,
        id: Uuid,
    ) -> Result<&'static str, RefusDemande> {
        let role = Role::parse(role).ok_or(RefusDemande::Introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let a = charger_pour_acces(&mut tx, etab, user_id, role, sources, id, false).await?;
        tx.commit().await?;
        match a.lien {
            Lien::Traitant => Ok("traitant"),
            Lien::Demandeur | Lien::Deposant | Lien::CoDemandeur => Ok("demandeur"),
            _ => Err(RefusDemande::Introuvable),
        }
    }

    /// Étapes visibles d'une demande (dépôt, vue, prise, clôture…), pour un demandeur ou un membre du service.
    pub async fn etapes_demande_for_actor(
        &self,
        etab: Uuid,
        user_id: Uuid,
        role: &str,
        sources: &dyn SourcesDemandes,
        id: Uuid,
    ) -> Result<Vec<(String, DateTime<Utc>)>, RefusDemande> {
        self.lien_demande_for_actor(etab, user_id, role, sources, id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Vec<(String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT type, le FROM ent_dem_fait WHERE etablissement_id = $1 AND demande_id = $2
                AND type IN ('depose','vue_par_service','prise','close','annulee','rouverte','complement_demande','complement_recu')
              ORDER BY rang",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(l)
    }

    /// Démarches, services, membres et personnels : tout ce qu'il faut à l'écran de réglage.
    pub async fn reglages_demandes_for_actor(&self, etab: Uuid, user: Uuid, role: &str) -> Result<ReglagesDemandes, RefusDemande> {
        self.exiger_parametrer_demandes(etab, user, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let jour = jour_metier(&mut tx, etab).await?;
        let g = charger_graphe(&mut tx, etab, jour).await?;
        let etats: Vec<(String, bool, Option<Uuid>)> =
            sqlx::query_as("SELECT nature_code, actif, file_defaut_id FROM ent_dem_nature_etab WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_all(&mut *tx)
                .await?;
        let publics: Vec<(String, String)> =
            sqlx::query_as("SELECT nature_code, public_code FROM ent_dem_nature_public WHERE etablissement_id = $1")
                .bind(etab)
                .fetch_all(&mut *tx)
                .await?;
        let natures = cat::toutes_les_natures()
            .map(|n| {
                let e = etats.iter().find(|e| e.0 == n.code);
                let file_code = e
                    .and_then(|e| e.2)
                    .and_then(|f| g.files.get(&f))
                    .map_or_else(|| n.file_defaut.to_string(), |f| f.code.clone());
                NatureReglee {
                    code: n.code,
                    libelle: n.libelle,
                    publics_possibles: n.publics.iter().map(|p| code_public(*p)).collect(),
                    actif: e.is_some_and(|e| e.1),
                    publics: publics.iter().filter(|p| p.0 == n.code).map(|p| p.1.clone()).collect(),
                    file_code,
                }
            })
            .collect();
        let regles: Vec<(Uuid, Uuid, String, Option<String>, Option<String>, bool)> = sqlx::query_as(
            "SELECT r.id, r.file_id, r.source, COALESCE(r.mission_type_code, r.fonction_code),
                    NULLIF(trim(concat(p.prenom, ' ', p.nom)), ''), r.responsable
               FROM ent_dem_file_membre_regle r
               LEFT JOIN ent_agent a ON a.etablissement_id = r.etablissement_id AND a.id = r.agent_id
               LEFT JOIN ent_personne p ON p.etablissement_id = r.etablissement_id AND p.id = COALESCE(a.personne_id, r.personne_id)
              WHERE r.etablissement_id = $1 AND r.annule_le IS NULL AND r.du <= $2 AND (r.au IS NULL OR r.au >= $2)
              ORDER BY r.rang, r.cree_le",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await?;
        let agents: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT a.id, trim(concat(p.prenom, ' ', p.nom)) FROM ent_agent a
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
               JOIN ent_agent_engagement e ON e.etablissement_id = a.etablissement_id AND e.agent_id = a.id
              WHERE a.etablissement_id = $1 AND a.fusionne_dans_agent_id IS NULL AND e.annule_le IS NULL
                AND e.du <= $2 AND (e.au IS NULL OR e.au >= $2)
              ORDER BY 2",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        let ids: Vec<Uuid> = g.membres.values().flatten().map(|m| m.personne_id).collect();
        let noms = self.noms_personnes(etab, &ids).await?;
        let mut services: Vec<ServiceRegle> = g
            .files
            .values()
            .map(|f| ServiceRegle {
                id: f.id,
                code: f.code.clone(),
                libelle: f.libelle.clone(),
                membres: g.membres_hors(f.id, &[]).iter().filter_map(|m| noms.get(&m.personne_id).cloned()).collect(),
                regles: regles
                    .iter()
                    .filter(|r| r.1 == f.id)
                    .map(|r| RegleLue { id: r.0, file_id: r.1, source: r.2.clone(), code: r.3.clone(), personne: r.4.clone(), responsable: r.5 })
                    .collect(),
            })
            .collect();
        services.sort_by(|a, b| a.libelle.cmp(&b.libelle));
        Ok(ReglagesDemandes { natures, services, agents })
    }

    /// Les fichiers d'une demande visibles de cet acteur.
    pub async fn fichiers_demande_for_actor(
        &self,
        etab: Uuid,
        user_id: Uuid,
        role: &str,
        sources: &dyn SourcesDemandes,
        id: Uuid,
    ) -> Result<Vec<FichierVu>, RefusDemande> {
        let role = Role::parse(role).ok_or(RefusDemande::Introuvable)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let acces = charger_pour_acces(&mut tx, etab, user_id, role, sources, id, false).await?;
        let tout = acces.lien == Lien::Traitant;
        if !tout && !matches!(acces.lien, Lien::Demandeur | Lien::Deposant | Lien::CoDemandeur | Lien::CopieInterne) {
            return Err(RefusDemande::Introuvable);
        }
        let l: Vec<(Uuid, Option<Uuid>, String, String, i64, DateTime<Utc>)> = sqlx::query_as(
            "SELECT id, message_id, visibilite, mime, taille, cree_le FROM ent_dem_fichier
              WHERE etablissement_id = $1 AND demande_id = $2 AND ($3 OR visibilite = 'demandeur') ORDER BY cree_le, id",
        )
        .bind(etab)
        .bind(id)
        .bind(tout)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(l.into_iter()
            .map(|(id, message_id, v, mime, taille, le)| FichierVu { id, message_id, interne: v == "interne", mime, taille, le })
            .collect())
    }

    /// Lien de téléchargement court d'un fichier, après contrôle du droit (404 neutre sinon).
    pub async fn lien_fichier_demande_for_actor(
        &self,
        etab: Uuid,
        user_id: Uuid,
        role: &str,
        sources: &dyn SourcesDemandes,
        id: Uuid,
        fichier_id: Uuid,
    ) -> Result<String, RefusDemande> {
        let visibles = self.fichiers_demande_for_actor(etab, user_id, role, sources, id).await?;
        if !visibles.iter().any(|f| f.id == fichier_id) {
            return Err(RefusDemande::Introuvable);
        }
        if !self.presigner().is_enabled() {
            return Err(RefusDemande::Indisponible);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (cle, mime): (String, String) = sqlx::query_as(
            "SELECT cle_objet, mime FROM ent_dem_fichier WHERE etablissement_id = $1 AND demande_id = $2 AND id = $3",
        )
        .bind(etab)
        .bind(id)
        .bind(fichier_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or(RefusDemande::Introuvable)?;
        tx.commit().await?;
        let ext = cle.rsplit_once('.').map(|(_, e)| e).unwrap_or("bin").to_string();
        self.presigner()
            .issue(
                &LinkSpec {
                    key: cle,
                    user_id,
                    etablissement_id: etab,
                    disposition: Disposition::Attachment,
                    // Le nom d'origine n'est jamais conservé (minimisation).
                    filename: format!("piece-jointe.{ext}"),
                    mime,
                },
                ent_object::presign::now_unix(),
            )
            .map(|l| l.url)
            .map_err(|_| RefusDemande::Indisponible)
    }

    /// Écrit une réponse, avec ou sans fichiers. `interne` : note réservée au service. Les fichiers sont contrôlés
    /// **avant** d'écrire le message, et héritent de sa visibilité.
    #[allow(clippy::too_many_arguments)]
    pub async fn repondre_demande_for_actor(
        &self,
        etab: Uuid,
        user_id: Uuid,
        role: &str,
        sources: &dyn SourcesDemandes,
        id: Uuid,
        texte: &str,
        interne: bool,
        fichiers: Vec<FichierJoint>,
    ) -> Result<Uuid, RefusDemande> {
        if fichiers.len() > FICHIERS_PAR_MESSAGE {
            return Err(RefusDemande::Invalide("Quatre fichiers au plus par message."));
        }
        let mut valides = Vec::with_capacity(fichiers.len());
        for f in &fichiers {
            let v = self
                .politique_fichiers()
                .valider(UsageFichier::Document, &f.nom, Some(&f.mime), &f.contenu)
                .map_err(|_| RefusDemande::Invalide("Ce fichier n'est pas accepté (PDF ou image, de taille raisonnable)."))?;
            valides.push((v.mime, v.extension, f.contenu.as_slice()));
        }
        if !valides.is_empty() {
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            // Contrôle du lien avant de compter : sans lien, 404 neutre.
            charger_pour_acces(&mut tx, etab, user_id, Role::parse(role).ok_or(RefusDemande::Introuvable)?, sources, id, false).await?;
            let (n,): (i64,) = sqlx::query_as("SELECT count(*) FROM ent_dem_fichier WHERE etablissement_id = $1 AND demande_id = $2")
                .bind(etab)
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;
            tx.commit().await?;
            if n + valides.len() as i64 > FICHIERS_PAR_DEMANDE {
                return Err(RefusDemande::Invalide("Douze fichiers au plus par demande."));
            }
        }
        let texte = match texte.trim() {
            "" if !valides.is_empty() => "Pièce jointe.",
            t => t,
        };
        let fil = if interne { Fil::Interne } else { Fil::Demandeur };
        let m = self
            .ecrire_message_for_actor(
                etab,
                user_id,
                role,
                sources,
                &DocumentsAbsents,
                id,
                NouveauMessage { fil, texte: texte.to_string(), pieces: vec![] },
            )
            .await?;
        if !valides.is_empty() {
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            let moi = crate::demandes::personne_du_user(&mut tx, etab, user_id).await?;
            for (mime, ext, octets) in valides {
                let fid = Uuid::new_v4();
                let cle = ObjectStore::key_for(etab, "demandes", fid, ext);
                sqlx::query(
                    "INSERT INTO ent_dem_fichier (id, etablissement_id, demande_id, message_id, visibilite, cle_objet, mime,
                            taille, sha256, depose_par_personne_id) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
                )
                .bind(fid)
                .bind(etab)
                .bind(id)
                .bind(m.id)
                .bind(if interne { "interne" } else { "demandeur" })
                .bind(&cle)
                .bind(mime)
                .bind(octets.len() as i64)
                .bind(ent_object::sha256_hex(octets))
                .bind(moi)
                .execute(&mut *tx)
                .await?;
                let info = self.objet_put(&cle, octets).await?;
                crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some(mime)).await?;
            }
            tx.commit().await?;
        }
        Ok(m.id)
    }

    /// Clôture une demande, avec ou sans message au demandeur (le justificatif se joint à ce message).
    #[allow(clippy::too_many_arguments)]
    pub async fn cloturer_demande_for_actor(
        &self,
        etab: Uuid,
        user_id: Uuid,
        role: &str,
        sources: &dyn SourcesDemandes,
        id: Uuid,
        version: i32,
        issue: Issue,
        message: Option<String>,
        fichiers: Vec<FichierJoint>,
    ) -> Result<crate::demandes::EtatDemande, RefusDemande> {
        let message = message.unwrap_or_default();
        if !message.trim().is_empty() || !fichiers.is_empty() {
            // La version est vérifiée avant le message : sinon un écran périmé écrirait sans clôturer.
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            let r = Role::parse(role).ok_or(RefusDemande::Introuvable)?;
            let a = charger_pour_acces(&mut tx, etab, user_id, r, sources, id, false).await?;
            tx.commit().await?;
            if a.lien != Lien::Traitant {
                return Err(RefusDemande::Interdit);
            }
            if a.ligne.version != version {
                return Err(RefusDemande::Conflit("La demande a changé entre-temps : rechargez-la."));
            }
            self.repondre_demande_for_actor(etab, user_id, role, sources, id, &message, false, fichiers).await?;
        }
        self.agir_sur_demande_for_actor(etab, user_id, role, sources, id, version, Geste::Cloturer { issue }).await
    }

    /// Registre de santé et de sécurité au travail : consultable par **tout membre du personnel** (les fiches et les
    /// mesures prises). Les familles et les élèves n'y ont pas accès.
    pub async fn registre_sst_for_actor(&self, etab: Uuid, role: &str) -> Result<Vec<LigneRegistre>, RefusDemande> {
        if !Role::parse(role).is_some_and(|r| r.is_staff()) {
            return Err(RefusDemande::Interdit);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        #[allow(clippy::type_complexity)]
        let l: Vec<(Uuid, String, String, Option<String>, Option<String>, Option<DateTime<Utc>>, Option<NaiveDate>, Option<String>, Option<String>, Option<String>, Option<DateTime<Utc>>)> =
            sqlx::query_as(
                "SELECT d.id, d.numero, d.statut, p.prenom, p.nom, d.depose_le,
                        (SELECT v.valeur_date FROM ent_dem_valeur v WHERE v.etablissement_id = d.etablissement_id AND v.demande_id = d.id AND v.champ_code = 'date_constat' LIMIT 1),
                        (SELECT v.valeur_texte FROM ent_dem_valeur v WHERE v.etablissement_id = d.etablissement_id AND v.demande_id = d.id AND v.champ_code = 'lieu' LIMIT 1),
                        d.texte,
                        (SELECT v.valeur_texte FROM ent_dem_valeur v WHERE v.etablissement_id = d.etablissement_id AND v.demande_id = d.id AND v.champ_code = 'suggestions' LIMIT 1),
                        d.clos_le
                   FROM ent_dem_demande d
                   LEFT JOIN ent_personne p ON p.etablissement_id = d.etablissement_id AND p.id = d.demandeur_personne_id
                  WHERE d.etablissement_id = $1 AND d.nature_code = $2 AND d.statut NOT IN ('brouillon', 'annulee')
                  ORDER BY d.depose_le DESC LIMIT 500",
            )
            .bind(etab)
            .bind(NATURE_RSST)
            .fetch_all(&mut *tx)
            .await?;
        let mut out = Vec::with_capacity(l.len());
        for (id, numero, statut, prenom, nom, depose_le, date_constat, lieu, observations, suggestions, clos_le) in l {
            // Mesures : la dernière réponse adressée au demandeur, écrite par quelqu'un d'autre que lui.
            let mesures: Option<(String,)> = sqlx::query_as(
                "SELECT m.texte FROM ent_dem_message m
                   JOIN ent_dem_demande d ON d.etablissement_id = m.etablissement_id AND d.id = m.demande_id
                  WHERE m.etablissement_id = $1 AND m.demande_id = $2 AND m.visibilite = 'demandeur' AND NOT m.texte_scelle
                    AND m.masque_le IS NULL AND m.auteur_personne_id IS DISTINCT FROM d.demandeur_personne_id
                  ORDER BY m.cree_le DESC LIMIT 1",
            )
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
            out.push(LigneRegistre {
                id,
                numero,
                statut,
                agent: [prenom, nom].into_iter().flatten().collect::<Vec<_>>().join(" "),
                depose_le,
                date_constat,
                lieu,
                observations,
                suggestions,
                mesures: mesures.map(|(t,)| t),
                clos_le,
            });
        }
        tx.commit().await?;
        Ok(out)
    }

    /// Membres d'une file avec leur nom et la règle qui les fait membres (réglages).
    pub async fn noms_personnes(&self, etab: Uuid, personnes: &[Uuid]) -> Result<std::collections::BTreeMap<Uuid, String>, RefusDemande> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Vec<(Uuid, Option<String>, String)> =
            sqlx::query_as("SELECT id, prenom, nom FROM ent_personne WHERE etablissement_id = $1 AND id = ANY($2)")
                .bind(etab)
                .bind(personnes)
                .fetch_all(&mut *tx)
                .await?;
        tx.commit().await?;
        Ok(l.into_iter().map(|(i, p, n)| (i, format!("{} {n}", p.unwrap_or_default()).trim().to_string())).collect())
    }
}

/// Avis d'un fait de demande (message dans l'ENT, puis e-mail et téléphone selon les préférences). Appelé à la
/// publication de l'enveloppe, dans la même transaction. Texte neutre : ni objet, ni message, ni nom.
pub(crate) async fn avis_demande(
    conn: &mut PgConnection,
    etab: Uuid,
    demande: Uuid,
    numero: &str,
    evenement: &str,
    acteur: Option<Uuid>,
) -> Result<(), RefusDemande> {
    let (kind, titre, corps, vers_service) = match evenement {
        "deposee" => ("demandes.deposee", "Nouvelle demande", format!("La demande {numero} attend votre service."), true),
        "echange_au_service" => ("demandes.complement_demande", "Réponse du demandeur", format!("La demande {numero} a reçu un message."), true),
        "echange_au_demandeur" => ("demandes.complement_demande", "Réponse à votre demande", format!("Votre demande {numero} a reçu une réponse."), false),
        "prise" => ("demandes.prise_en_charge", "Demande prise en charge", format!("Votre demande {numero} est prise en charge."), false),
        "close" => ("demandes.terminee", "Demande terminée", format!("Votre demande {numero} est terminée."), false),
        _ => return Ok(()),
    };
    let (file_id, demandeur, attribuee): (Uuid, Option<Uuid>, Option<Uuid>) = sqlx::query_as(
        "SELECT file_id, demandeur_personne_id, attribuee_a_agent_id FROM ent_dem_demande WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(demande)
    .fetch_one(&mut *conn)
    .await?;
    let personnes: Vec<Uuid> = if !vers_service {
        demandeur.into_iter().collect()
    } else if let Some(agent) = attribuee {
        sqlx::query_as::<_, (Uuid,)>("SELECT personne_id FROM ent_agent WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(agent)
            .fetch_all(&mut *conn)
            .await?
            .into_iter()
            .map(|(p,)| p)
            .collect()
    } else {
        let jour = jour_metier(&mut *conn, etab).await?;
        let g = charger_graphe(&mut *conn, etab, jour).await?;
        g.membres_hors(file_id, &[]).into_iter().map(|m| m.personne_id).collect()
    };
    let comptes: Vec<(Uuid,)> = sqlx::query_as(
        "SELECT user_id FROM ent_personne WHERE etablissement_id = $1 AND id = ANY($2) AND user_id IS NOT NULL
            AND user_id IS DISTINCT FROM $3",
    )
    .bind(etab)
    .bind(&personnes)
    .bind(acteur)
    .fetch_all(&mut *conn)
    .await?;
    if comptes.is_empty() {
        return Ok(());
    }
    let comptes: Vec<Uuid> = comptes.into_iter().map(|(u,)| u).collect();
    let avis = Avis {
        etablissement_id: etab,
        kind,
        titre,
        corps: &corps,
        eleve_id: None,
        objet_id: demande,
        cle: format!("{kind}|{demande}|{evenement}|{}", Utc::now().timestamp_micros()),
    };
    notifier_comptes(conn, &avis, &comptes).await?;
    Ok(())
}

/// Statut final : plus de réponse ni de geste.
pub fn est_terminee(statut: &str) -> bool {
    Statut::parse(statut).is_some_and(Statut::est_final)
}
