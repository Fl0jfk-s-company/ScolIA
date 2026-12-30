//! Socle 44, lot RM5 (PB6) : **demander des copies de bout en bout**.
//!
//! * Le fichier à imprimer est stocké par ce module (`ent_dem_repro_fichier`, clé préfixée par l'établissement) :
//!   PDF contrôlé par son contenu et désarmé, photo JPEG ou PNG convertie en PDF. Word est refusé avec la marche à
//!   suivre.
//! * [`PortDocuments`] est synchrone : [`FichiersRepro`] charge d'abord ce qu'il faut, puis répond depuis la mémoire.
//!   L'effacement supprime les objets **avant** de le demander au moteur, qui ne marque que ce qui est confirmé.
//! * Un fichier déposé et jamais rattaché s'efface après 24 h.
//! * La lecture d'un fichier passe par le contrôle d'accès unique (`ouvrir_pdf_for_actor`), qui la journalise.

use crate::demandes::{personne_du_user, QuotasDemandes, RefusDemande};
use crate::demandes_echanges::PortDocuments;
use crate::demandes_files::jour_metier;
use crate::demandes_repro::{documents_echus, RapportRepro};
use crate::service::PgEnt;
use crate::tenant_tx::TenantTx;
use ent_auth::{Action, Role};
use ent_object::presign::{Disposition, LinkSpec};
use ent_object::upload::{TypeFichier, UsageFichier};
use ent_object::ObjectStore;
use ent_types::demandes::{
    AgentCopiesDto, CibleChoixCopiesDto, DetailCopiesDto, DocumentCopiesDto, FichierCopiesDto,
    FinitionsCopiesDto, LieuCopiesDto, OptionsCopiesDto, SiteCopiesDto,
};
use sqlx::PgConnection;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

/// Fichiers déposés mais pas encore rattachés, au plus, par personne.
const FICHIERS_EN_ATTENTE_MAX: i64 = 20;
const NAMESPACE: &str = "repro";

/// L'adaptateur du port des documents pour la reprographie, chargé avant l'appel au moteur.
#[derive(Default)]
pub struct FichiersRepro {
    fichiers: HashMap<Uuid, (Uuid, i32)>,
    liens: HashMap<Uuid, String>,
    effaces: HashSet<Uuid>,
}

impl PortDocuments for FichiersRepro {
    fn document_depose_par(&self, _: Uuid, document_id: Uuid, personne_id: Uuid) -> bool {
        self.fichiers
            .get(&document_id)
            .is_some_and(|(p, _)| *p == personne_id)
    }
    fn jeton_lecture(&self, _: Uuid, document_id: Uuid, _: Uuid) -> Option<String> {
        self.liens.get(&document_id).cloned()
    }
    fn pages_pdf(&self, _: Uuid, document_id: Uuid) -> Option<i32> {
        self.fichiers.get(&document_id).map(|(_, n)| *n)
    }
    fn effacer(&self, _: Uuid, document_id: Uuid) -> bool {
        self.effaces.contains(&document_id)
    }
}

/// PDF désarmé et nombre de pages, à partir d'un PDF ou d'une photo.
fn normaliser(octets: &[u8], type_fichier: TypeFichier) -> Result<(Vec<u8>, usize), RefusDemande> {
    match type_fichier {
        TypeFichier::Pdf => match ent_pdf::piece::desarmer_pdf(octets) {
            Ok(p) => Ok((p.octets, p.nb_pages)),
            Err(e) if e.to_string().contains("chiffré") => Err(RefusDemande::Invalide(
                "Ce PDF est protégé par un mot de passe : enregistrez-le sans mot de passe, ou prenez une photo.",
            )),
            Err(_) => Err(RefusDemande::Invalide("Ce PDF est illisible ou incomplet : réenregistrez-le.")),
        },
        TypeFichier::Jpeg | TypeFichier::Png => ent_pdf::piece::images_en_pdf(&[octets])
            .map(|p| (p.pdf, p.nb_pages))
            .map_err(|_| RefusDemande::Invalide("Cette photo est illisible : reprenez-la.")),
        _ => Err(RefusDemande::Invalide(
            "PDF ou photo (JPEG, PNG) seulement. Pour un document Word, enregistrez-le en PDF.",
        )),
    }
}

impl PgEnt {
    async fn exiger_personnel_deposant(
        &self,
        etab: Uuid,
        user_id: Uuid,
        role: &str,
    ) -> Result<(), RefusDemande> {
        let r = Role::parse(role).ok_or(RefusDemande::Interdit)?;
        if !r.is_staff()
            || !self
                .a_action_etablissement(etab, user_id, role, Action::DemandesDeposer)
                .await?
        {
            return Err(RefusDemande::Interdit);
        }
        Ok(())
    }

    /// Dépose un fichier à imprimer : contrôlé, désarmé, ses pages comptées.
    pub async fn deposer_fichier_repro_for_actor(
        &self,
        etab: Uuid,
        user_id: Uuid,
        role: &str,
        nom: &str,
        octets: &[u8],
    ) -> Result<FichierCopiesDto, RefusDemande> {
        self.limiter(
            "demandes.geste",
            user_id,
            QuotasDemandes::depuis_env().geste,
        )
        .await?;
        self.exiger_personnel_deposant(etab, user_id, role).await?;
        let nom = nom.trim();
        if nom.is_empty() || nom.chars().count() > 120 {
            return Err(RefusDemande::Invalide(
                "Le nom du fichier fait de 1 à 120 caractères.",
            ));
        }
        let valide = self
            .politique_fichiers()
            .valider(UsageFichier::Document, nom, None, octets)
            .map_err(|_| {
                RefusDemande::Invalide(
                    "Fichier refusé : trop lourd, vide, ou d'un type non accepté (PDF, JPEG, PNG).",
                )
            })?;
        let (pdf, pages) = normaliser(octets, valide.type_fichier)?;
        let pages = i32::try_from(pages)
            .ok()
            .filter(|p| (1..=2000).contains(p))
            .ok_or(RefusDemande::Invalide(
                "Un fichier compte de 1 à 2 000 pages.",
            ))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let moi = personne_du_user(&mut tx, etab, user_id).await?;
        let (attente,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_dem_repro_fichier
              WHERE etablissement_id = $1 AND depose_par_personne_id = $2 AND rattache_le IS NULL AND efface_le IS NULL",
        )
        .bind(etab)
        .bind(moi)
        .fetch_one(&mut *tx)
        .await?;
        if attente >= FICHIERS_EN_ATTENTE_MAX {
            return Err(RefusDemande::Conflit(
                "Trop de fichiers déposés sans demande : envoyez-les ou retirez-les.",
            ));
        }
        let id = Uuid::new_v4();
        let cle = ObjectStore::key_for(etab, NAMESPACE, id, "pdf");
        // Objet d'abord, lignes ensuite, dans la même transaction : un échec annule tout.
        let info = self
            .objet_put(&cle, &pdf)
            .await
            .map_err(|_| RefusDemande::Indisponible)?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some("application/pdf"))
            .await
            .map_err(|_| RefusDemande::Indisponible)?;
        let taille = i64::try_from(pdf.len()).unwrap_or(i64::MAX);
        sqlx::query(
            "INSERT INTO ent_dem_repro_fichier (id, etablissement_id, depose_par_personne_id, nom_affiche, cle_objet, taille_octets, pages)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(id)
        .bind(etab)
        .bind(moi)
        .bind(nom)
        .bind(&cle)
        .bind(taille)
        .bind(pages)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(FichierCopiesDto {
            id,
            nom: nom.to_string(),
            pages,
            taille,
        })
    }

    /// Retire un fichier que j'ai déposé et pas encore envoyé.
    pub async fn supprimer_fichier_repro_for_actor(
        &self,
        etab: Uuid,
        user_id: Uuid,
        id: Uuid,
    ) -> Result<(), RefusDemande> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let moi = personne_du_user(&mut tx, etab, user_id).await?;
        let r: Option<(String,)> = sqlx::query_as(
            "SELECT cle_objet FROM ent_dem_repro_fichier
              WHERE etablissement_id = $1 AND id = $2 AND depose_par_personne_id = $3
                AND rattache_le IS NULL AND efface_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .bind(moi)
        .fetch_optional(&mut *tx)
        .await?;
        let (cle,) = r.ok_or(RefusDemande::Introuvable)?;
        self.effacer_fichier_repro(&mut tx, etab, id, &cle).await?;
        tx.commit().await?;
        Ok(())
    }

    async fn effacer_fichier_repro(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        id: Uuid,
        cle: &str,
    ) -> Result<(), RefusDemande> {
        self.objet_supprimer(cle)
            .await
            .map_err(|_| RefusDemande::Indisponible)?;
        crate::objets::marquer_objet_supprime(&mut *conn, etab, cle)
            .await
            .map_err(|_| RefusDemande::Indisponible)?;
        sqlx::query("UPDATE ent_dem_repro_fichier SET efface_le = now() WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .execute(&mut *conn)
            .await?;
        Ok(())
    }

    /// Le port de dépôt : les fichiers cités, encore libres, avec leur déposant et leurs pages.
    pub async fn port_repro_fichiers(
        &self,
        etab: Uuid,
        ids: &[Uuid],
    ) -> Result<FichiersRepro, RefusDemande> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let l: Vec<(Uuid, Uuid, i32)> = sqlx::query_as(
            "SELECT id, depose_par_personne_id, pages FROM ent_dem_repro_fichier
              WHERE etablissement_id = $1 AND id = ANY($2) AND efface_le IS NULL AND rattache_le IS NULL",
        )
        .bind(etab)
        .bind(ids)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(FichiersRepro {
            fichiers: l.into_iter().map(|(i, p, n)| (i, (p, n))).collect(),
            ..Default::default()
        })
    }

    /// Lien court vers un fichier à imprimer : droits contrôlés et lecture journalisée par le moteur.
    pub async fn lien_fichier_repro_for_actor(
        &self,
        etab: Uuid,
        user_id: Uuid,
        role: &str,
        demande: Uuid,
        fichier: Uuid,
    ) -> Result<String, RefusDemande> {
        if !self.presigner().is_enabled() {
            return Err(RefusDemande::Indisponible);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let r: Option<(String, String)> = sqlx::query_as(
            "SELECT cle_objet, nom_affiche FROM ent_dem_repro_fichier
              WHERE etablissement_id = $1 AND id = $2 AND efface_le IS NULL",
        )
        .bind(etab)
        .bind(fichier)
        .fetch_optional(&mut *tx)
        .await?;
        tx.commit().await?;
        let (cle, nom) = r.ok_or(RefusDemande::Introuvable)?;
        let nom = if nom.to_ascii_lowercase().ends_with(".pdf") {
            nom
        } else {
            format!("{nom}.pdf")
        };
        let lien = self
            .presigner()
            .issue(
                &LinkSpec {
                    key: cle,
                    user_id,
                    etablissement_id: etab,
                    disposition: Disposition::Attachment,
                    filename: nom,
                    mime: "application/pdf".into(),
                },
                ent_object::presign::now_unix(),
            )
            .map_err(|_| RefusDemande::Indisponible)?;
        let port = FichiersRepro {
            liens: HashMap::from([(fichier, lien.url)]),
            ..Default::default()
        };
        self.ouvrir_pdf_for_actor(etab, user_id, role, &port, demande, fichier)
            .await
    }

    /// Passage quotidien : fichiers orphelins (24 h) et fichiers des demandes arrivées à échéance.
    pub async fn effacer_fichiers_repro_tache(
        &self,
        etab: Uuid,
    ) -> Result<RapportRepro, RefusDemande> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let orphelins: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, cle_objet FROM ent_dem_repro_fichier
              WHERE etablissement_id = $1 AND rattache_le IS NULL AND efface_le IS NULL
                AND depose_le < now() - interval '24 hours'
              ORDER BY depose_le LIMIT 200 FOR UPDATE SKIP LOCKED",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        let mut rapport = RapportRepro::default();
        for (id, cle) in orphelins {
            self.effacer_fichier_repro(&mut tx, etab, id, &cle).await?;
            rapport.traitees += 1;
        }
        let jour = jour_metier(&mut tx, etab).await?;
        let echus = documents_echus(&mut tx, etab, jour).await?;
        let ids: Vec<Uuid> = echus.iter().map(|(_, d)| *d).collect();
        let cles: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT id, cle_objet FROM ent_dem_repro_fichier WHERE etablissement_id = $1 AND id = ANY($2) AND efface_le IS NULL",
        )
        .bind(etab)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await?;
        let mut port = FichiersRepro::default();
        for (id, cle) in cles {
            self.effacer_fichier_repro(&mut tx, etab, id, &cle).await?;
            port.effaces.insert(id);
        }
        tx.commit().await?;
        rapport.traitees += self.effacer_pdf_repro_echus(etab, &port).await?.traitees;
        Ok(rapport)
    }

    /// Ce qu'il faut pour remplir une demande de copies (ou tenir la file).
    pub async fn options_repro_for_actor(
        &self,
        etab: Uuid,
        user_id: Uuid,
        role: &str,
    ) -> Result<OptionsCopiesDto, RefusDemande> {
        self.exiger_personnel_deposant(etab, user_id, role).await?;
        let peut_valider = self
            .a_action_etablissement(etab, user_id, role, Action::DemandesReproValider)
            .await?;
        let peut_parametrer = self
            .a_action_etablissement(etab, user_id, role, Action::DemandesParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let jour = jour_metier(&mut tx, etab).await?;
        let sites = sites_copies(&mut tx, etab).await?;
        let lieux: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT id, site_id, libelle FROM ent_dem_repro_lieu_retrait
              WHERE etablissement_id = $1 AND actif ORDER BY libelle",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await?;
        let cibles: Vec<(Option<Uuid>, Option<Uuid>, String, i64)> = sqlx::query_as(
            "SELECT c.id, NULL::uuid, c.libelle,
                    (SELECT count(DISTINCT a.eleve_id) FROM ent_affectation a WHERE a.etablissement_id = c.etablissement_id
                        AND a.classe_id = c.id AND a.date_debut <= $2 AND (a.date_fin IS NULL OR a.date_fin >= $2))
               FROM ent_classe c JOIN ent_annee_scolaire y ON y.id = c.annee_id
              WHERE c.etablissement_id = $1 AND y.date_debut <= $2 AND y.date_fin >= $2
             UNION ALL
             SELECT NULL::uuid, g.id, g.libelle,
                    (SELECT count(DISTINCT a.eleve_id) FROM ent_affectation a WHERE a.etablissement_id = g.etablissement_id
                        AND a.groupe_id = g.id AND a.date_debut <= $2 AND (a.date_fin IS NULL OR a.date_fin >= $2))
               FROM ent_groupe g JOIN ent_annee_scolaire y ON y.id = g.annee_id
              WHERE g.etablissement_id = $1 AND y.date_debut <= $2 AND y.date_fin >= $2
             ORDER BY 3 LIMIT 500",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await?;
        let mes_sites: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT DISTINCT x.site_id FROM ent_dem_repro_receptionnaire x
               JOIN ent_agent a ON a.etablissement_id = x.etablissement_id AND a.id = x.agent_id
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE x.etablissement_id = $1 AND p.user_id = $2 AND x.du <= $3 AND (x.au IS NULL OR x.au > $3)",
        )
        .bind(etab)
        .bind(user_id)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(OptionsCopiesDto {
            sites,
            lieux: lieux
                .into_iter()
                .map(|(id, site_id, libelle)| LieuCopiesDto {
                    id,
                    site_id,
                    libelle,
                })
                .collect(),
            cibles: cibles
                .into_iter()
                .map(
                    |(classe_id, groupe_id, libelle, effectif)| CibleChoixCopiesDto {
                        classe_id,
                        groupe_id,
                        libelle,
                        effectif,
                    },
                )
                .collect(),
            peut_valider,
            peut_parametrer,
            mes_sites: mes_sites.into_iter().map(|(s,)| s).collect(),
        })
    }

    /// Les agents, avec les sites dont chacun tient la file : pour désigner la reprographie.
    pub async fn agents_repro_for_actor(
        &self,
        etab: Uuid,
        user_id: Uuid,
        role: &str,
    ) -> Result<Vec<AgentCopiesDto>, RefusDemande> {
        if !self
            .a_action_etablissement(etab, user_id, role, Action::DemandesParametrer)
            .await?
        {
            return Err(RefusDemande::Interdit);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let jour = jour_metier(&mut tx, etab).await?;
        let l: Vec<(Uuid, String, Vec<Uuid>)> = sqlx::query_as(
            "SELECT a.id, btrim(COALESCE(p.prenom, '') || ' ' || p.nom),
                    ARRAY(SELECT x.site_id FROM ent_dem_repro_receptionnaire x
                           WHERE x.etablissement_id = a.etablissement_id AND x.agent_id = a.id
                             AND x.du <= $2 AND (x.au IS NULL OR x.au > $2))
               FROM ent_agent a
               JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id
              WHERE a.etablissement_id = $1 AND p.user_id IS NOT NULL AND p.fusionnee_dans IS NULL
              ORDER BY p.nom, p.prenom LIMIT 500",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(l.into_iter()
            .map(|(agent_id, nom, sites)| AgentCopiesDto {
                agent_id,
                nom,
                sites,
            })
            .collect())
    }

    /// Détail d'une demande de copies : mêmes droits que [`PgEnt::detail_repro_for_actor`], avec les noms des
    /// fichiers, les finitions, les libellés des classes et les gestes permis.
    pub async fn detail_copies_for_actor(
        &self,
        etab: Uuid,
        user_id: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<DetailCopiesDto, RefusDemande> {
        let d = self.detail_repro_for_actor(etab, user_id, role, id).await?;
        let peut_valider = self
            .a_action_etablissement(etab, user_id, role, Action::DemandesReproValider)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let moi = personne_du_user(&mut tx, etab, user_id).await?;
        type Extra = (
            Option<String>,
            Option<String>,
            Option<Uuid>,
            Option<Uuid>,
            bool,
            bool,
            bool,
            Option<String>,
            Option<String>,
        );
        let x: Extra = sqlx::query_as(
            "SELECT dem.objet, r.consigne, dem.demandeur_personne_id, dem.deposant_personne_id,
                    r.perforation, r.plastification, r.reliure, r.validation_note,
                    NULLIF(btrim(COALESCE(p.prenom, '') || ' ' || p.nom), '')
               FROM ent_dem_repro r
               JOIN ent_dem_demande dem ON dem.etablissement_id = r.etablissement_id AND dem.id = r.demande_id
               LEFT JOIN ent_personne p ON p.etablissement_id = dem.etablissement_id AND p.id = dem.demandeur_personne_id
              WHERE r.etablissement_id = $1 AND r.demande_id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
        let docs: Vec<(Uuid, String, i32, bool)> = sqlx::query_as(
            "SELECT d.document_id, COALESCE(f.nom_affiche, 'Fichier'), d.pages, d.efface_le IS NOT NULL
               FROM ent_dem_repro_document d
               LEFT JOIN ent_dem_repro_fichier f ON f.etablissement_id = d.etablissement_id AND f.id = d.document_id
              WHERE d.etablissement_id = $1 AND d.demande_id = $2 ORDER BY d.cree_le, d.id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        let cibles: Vec<(Option<Uuid>, Option<Uuid>, String, i64)> = sqlx::query_as(
            "SELECT c.classe_id, c.groupe_id, COALESCE(cl.libelle, g.libelle, 'Autre'), c.exemplaires::bigint
               FROM ent_dem_repro_cible c
               LEFT JOIN ent_classe cl ON cl.etablissement_id = c.etablissement_id AND cl.id = c.classe_id
               LEFT JOIN ent_groupe g ON g.etablissement_id = c.etablissement_id AND g.id = c.groupe_id
              WHERE c.etablissement_id = $1 AND c.demande_id = $2 ORDER BY 3, c.id",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        let receptionnaire: (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_dem_repro_receptionnaire x
                JOIN ent_agent a ON a.etablissement_id = x.etablissement_id AND a.id = x.agent_id
                WHERE x.etablissement_id = $1 AND x.site_id = $2 AND a.personne_id = $3
                  AND x.du <= ent_aujourdhui_etab($1, now()) AND (x.au IS NULL OR x.au > ent_aujourdhui_etab($1, now())))",
        )
        .bind(etab)
        .bind(d.site_id)
        .bind(moi)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        let a_moi = x.2 == Some(moi) || x.3 == Some(moi);
        let receptionnaire = receptionnaire.0;
        let mut gestes: Vec<&str> = Vec::new();
        let etat = d.etat.as_str();
        if a_moi {
            if etat == "prete" {
                gestes.push("retiree");
            }
            if matches!(etat, "a_valider" | "a_imprimer") {
                gestes.push("annuler");
            }
            gestes.push("dupliquer");
        }
        if receptionnaire {
            if etat == "a_imprimer" {
                gestes.push("impression");
            }
            if matches!(etat, "a_imprimer" | "en_impression") {
                gestes.extend(["prete", "probleme", "transferer"]);
            }
        }
        if peut_valider && !a_moi && etat == "a_valider" {
            gestes.push("valider");
        }
        let ouvrable = a_moi
            || (receptionnaire && matches!(etat, "a_imprimer" | "en_impression" | "prete"))
            || (peut_valider && !a_moi && etat == "a_valider");
        if ouvrable && docs.iter().any(|f| !f.3) {
            gestes.push("ouvrir");
        }
        Ok(DetailCopiesDto {
            demande_id: d.demande_id,
            numero: d.numero,
            objet: x.0,
            etat: d.etat.clone(),
            site_id: d.site_id,
            format: d.format,
            couleur: d.couleur,
            recto_verso: d.recto_verso,
            agrafage: d.agrafage,
            finitions: FinitionsCopiesDto {
                perforation: x.4,
                plastification: x.5,
                reliure: x.6,
            },
            consigne: x.1,
            pages_total: d.pages_total,
            exemplaires_total: d.exemplaires_total,
            copies_total: d.copies_total,
            pour_le: d.pour_le,
            validation_requise: d.validation_requise,
            validation_note: x.7,
            avertissement_delai: d.avertissement_delai,
            avertissement_cfc: d.avertissement_cfc,
            retrait_lieu: d.retrait_lieu,
            demandeur_nom: x.8,
            documents: docs
                .into_iter()
                .map(|(id, nom, pages, efface)| DocumentCopiesDto {
                    id,
                    nom,
                    pages,
                    efface,
                })
                .collect(),
            cibles: cibles
                .into_iter()
                .map(
                    |(classe_id, groupe_id, libelle, effectif)| CibleChoixCopiesDto {
                        classe_id,
                        groupe_id,
                        libelle,
                        effectif,
                    },
                )
                .collect(),
            gestes: gestes.into_iter().map(str::to_string).collect(),
        })
    }
}

/// Les sites de l'établissement avec leurs réglages de reprographie (défauts si aucun).
pub(crate) async fn sites_copies(
    conn: &mut PgConnection,
    etab: Uuid,
) -> Result<Vec<SiteCopiesDto>, RefusDemande> {
    type Ligne = (
        Uuid,
        String,
        i32,
        i16,
        bool,
        bool,
        bool,
        bool,
        bool,
        i16,
        i16,
    );
    let l: Vec<Ligne> = sqlx::query_as(
        "SELECT s.id, s.libelle, COALESCE(r.seuil_copies, 500), COALESCE(r.delai_jours, 1::smallint),
                COALESCE(r.couleur_a_valider, true), COALESCE(r.perforation, true), COALESCE(r.plastification, true),
                COALESCE(r.reliure, true), COALESCE(r.a3, true), COALESCE(r.rappel_retrait_jours, 3::smallint),
                COALESCE(r.conservation_jours, 30::smallint)
           FROM ent_site s
           LEFT JOIN ent_dem_repro_site_reglage r ON r.etablissement_id = s.etablissement_id AND r.site_id = s.id
          WHERE s.etablissement_id = $1 AND s.actif ORDER BY s.libelle",
    )
    .bind(etab)
    .fetch_all(conn)
    .await?;
    Ok(l.into_iter()
        .map(|x| SiteCopiesDto {
            site_id: x.0,
            libelle: x.1,
            seuil_copies: x.2,
            delai_jours: x.3,
            couleur_a_valider: x.4,
            perforation: x.5,
            plastification: x.6,
            reliure: x.7,
            a3: x.8,
            rappel_retrait_jours: x.9,
            conservation_jours: x.10,
        })
        .collect())
}

impl PgEnt {
    /// Passage horaire de la reprographie, établissement par établissement : rappel des copies non retirées,
    /// fichiers orphelins et fichiers échus.
    pub async fn copies_repro_tache(&self) -> Result<u32, crate::EntDbError> {
        let borne = crate::service::etablissements_du_test();
        let mut total = 0;
        for etab in crate::tenant_tx::etablissements_systeme(
            self.pool(),
            crate::tenant_tx::ContexteSysteme::JobPlanifie("copies_repro"),
        )
        .await
        .map_err(crate::notifications::db)?
        {
            if borne.as_ref().is_some_and(|b| !b.contains(&etab)) {
                continue;
            }
            match self.rappeler_copies_non_retirees(etab).await {
                Ok(r) => total += r.traitees,
                Err(e) => {
                    tracing::warn!(error = %e.message_public(), "rappel des copies non exécuté")
                }
            }
            match self.effacer_fichiers_repro_tache(etab).await {
                Ok(r) => total += r.traitees,
                Err(e) => {
                    tracing::warn!(error = %e.message_public(), "effacement des fichiers à imprimer non exécuté")
                }
            }
        }
        Ok(total)
    }
}
