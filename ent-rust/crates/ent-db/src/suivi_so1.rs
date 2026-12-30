//! Socle 36 (suivi social, psychologique, protection de l'enfance), lot SO1 : **niveaux d'activation, cercles, cellule
//! protection, empêchements, paramètres et journal des accès**. Conception : `docs/socles/36_SUIVI_SOCIAL.md` §5, §6, §16, §17.
//!
//! * N-0 (protection) est toujours actif. N-1 exige l'attestation du DPO ; N-2 exige en plus l'hébergement HDS déclaré et
//!   N-1 actif. Chaque changement laisse une ligne au journal en ajout seul.
//! * La cellule protection compte de une à quatre personnes actives et n'est **jamais vidée** (R-SOC25, tenu par déclencheur) ;
//!   un empêchement (CSOC-02) exige qu'une autre personne reste en mesure de décider.
//! * La direction ne s'inscrit pas aux cercles psy et social (§16).
//! * Tout accès aux cercles et au journal laisse une ligne dans `ent_sui_acces`, **dans la même transaction** : si la trace
//!   échoue, la lecture échoue (R-SOC17). Le journal ne contient aucun contenu.
//! * Droits sans rôle par défaut : `suivi.niveau.lire|gerer|attester`, `suivi.parametrer`, `suivi.cellule_protection.gerer`,
//!   `suivi.cercles.gerer`, `suivi.journal.lire`. Aucune donnée d'élève n'est lue ni écrite par ce lot.

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::upload::{ErreurFichier, TypeFichier, UsageFichier};
use chrono::{DateTime, NaiveDate, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_object::ObjectStore;
use uuid::Uuid;

pub const CERCLES: [&str; 5] = ["protection", "psy", "social", "veille", "commission"];
pub const NIVEAUX: [&str; 2] = ["n1", "n2"];
pub const MOTIFS_EMPECHEMENT: [&str; 3] = ["auteur_presume", "absence", "autre"];

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn roles_admis(cercle: &str) -> &'static [&'static str] {
    match cercle {
        "protection" => &["titulaire", "delegue", "membre"],
        "psy" | "social" => &["titulaire", "remplacant"],
        _ => &["titulaire", "membre"],
    }
}

fn erreur_ecriture(e: sqlx::Error) -> EntDbError {
    match &e {
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23505") => conflit("déjà présent"),
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23503") => introuvable(),
        sqlx::Error::Database(d) if d.code().as_deref() == Some("23514") => refus("valeur refusée"),
        sqlx::Error::Database(d) if d.message().contains("dernier membre actif") => conflit(
            "la cellule protection ne peut pas être vidée : désigner d'abord un autre membre",
        ),
        sqlx::Error::Database(d) if d.message().contains("au plus quatre") => {
            conflit("la cellule protection compte au plus quatre membres actifs")
        }
        _ => db(e),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct NiveauSuivi {
    pub niveau: String,
    pub actif: bool,
    pub depuis: Option<DateTime<Utc>>,
    pub attestation_dpo: bool,
    pub hebergement_hds_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow, serde::Serialize)]
pub struct MembreCercle {
    pub id: Uuid,
    pub cercle: String,
    pub agent_id: Uuid,
    pub role_cercle: String,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    /// Vrai si un empêchement couvre aujourd'hui (cellule protection).
    pub empeche: bool,
    /// Nom affiché de l'agent.
    pub nom: String,
    /// L'empêchement en cours, pour le lever.
    pub empechement_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow, serde::Serialize, serde::Deserialize)]
pub struct ParametreSuivi {
    pub crip_libelle: Option<String>,
    pub crip_canal: Option<String>,
    pub crip_adresse: Option<String>,
    pub parquet_libelle: Option<String>,
    pub parquet_adresse: Option<String>,
    pub delai_prise_heures: i16,
    pub delai_reponse_demande_heures: i16,
    pub relance_ip_jours: i16,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow, serde::Serialize)]
pub struct AdulteConfiance {
    pub id: Uuid,
    pub agent_id: Uuid,
    pub du: NaiveDate,
    pub au: Option<NaiveDate>,
    pub nom: String,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow, serde::Serialize)]
pub struct EntreeAcces {
    pub id: Uuid,
    pub acteur_user_id: Uuid,
    pub casquette: String,
    pub cercle: String,
    pub categorie: String,
    pub objet_id: Option<Uuid>,
    pub contexte: Option<String>,
    pub le: DateTime<Utc>,
    pub acteur_nom: String,
}

impl PgEnt {
    async fn suivi_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, action)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    fn suivi_droit_cercle(cercle: &str) -> Action {
        if cercle == "protection" {
            Action::SuiviCelluleProtectionGerer
        } else {
            Action::SuiviCerclesGerer
        }
    }

    /// Trace un accès, dans la transaction de l'appelant (R-SOC17) : sans trace, pas d'accès.
    pub(crate) async fn suivi_tracer(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        acteur: Uuid,
        casquette: &str,
        cercle: &str,
        categorie: &str,
        objet: Option<Uuid>,
        contexte: Option<&str>,
    ) -> Result<(), EntDbError> {
        sqlx::query(
            "INSERT INTO ent_sui_acces (id, etablissement_id, acteur_user_id, casquette, cercle, categorie, objet_id, contexte) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(acteur)
        .bind(casquette)
        .bind(cercle)
        .bind(categorie)
        .bind(objet)
        .bind(contexte)
        .execute(&mut *conn)
        .await
        .map_err(erreur_ecriture)?;
        Ok(())
    }

    /// Agent de l'acteur dans l'établissement (le compte relie la personne, la personne l'agent).
    pub(crate) async fn suivi_agent_de(
        conn: &mut sqlx::PgConnection,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Option<Uuid>, EntDbError> {
        let r: Option<(Uuid,)> = sqlx::query_as(
            "SELECT ag.id FROM ent_agent ag JOIN ent_personne pe ON pe.etablissement_id = ag.etablissement_id AND pe.id = ag.personne_id \
             WHERE ag.etablissement_id = $1 AND pe.user_id = $2 LIMIT 1",
        )
        .bind(etab)
        .bind(user)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        Ok(r.map(|(i,)| i))
    }

    // ─────────────────────────── Niveaux ───────────────────────────

    /// Niveaux de l'établissement : N-0 toujours actif, puis N-1 et N-2 tels que déclarés.
    pub async fn suivi_niveaux_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<NiveauSuivi>, EntDbError> {
        self.suivi_exiger(etab, acteur, role, Action::SuiviNiveauLire)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        #[allow(clippy::type_complexity)]
        let lignes: Vec<(String, bool, Option<DateTime<Utc>>, bool, Option<String>)> = sqlx::query_as(
            "SELECT niveau, actif, depuis, attestation_dpo_objet_id IS NOT NULL, hebergement_hds_ref \
             FROM ent_sui_niveau WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let mut v = vec![NiveauSuivi {
            niveau: "n0".into(),
            actif: true,
            depuis: None,
            attestation_dpo: false,
            hebergement_hds_ref: None,
        }];
        for n in NIVEAUX {
            let l = lignes.iter().find(|l| l.0 == n);
            v.push(NiveauSuivi {
                niveau: n.into(),
                actif: l.map(|l| l.1).unwrap_or(false),
                depuis: l.and_then(|l| l.2),
                attestation_dpo: l.map(|l| l.3).unwrap_or(false),
                hebergement_hds_ref: l.and_then(|l| l.4.clone()),
            });
        }
        Ok(v)
    }

    /// Le DPO atteste son avis (objet du coffre) ; pour N-2, il consigne aussi la référence de l'hébergement HDS. N'active rien.
    pub async fn suivi_niveau_attester(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        niveau: &str,
        objet_id: Uuid,
        hebergement_hds_ref: Option<&str>,
    ) -> Result<(), EntDbError> {
        self.suivi_exiger(etab, acteur, role, Action::SuiviNiveauAttester)
            .await?;
        if !NIVEAUX.contains(&niveau) {
            return Err(refus("niveau inconnu (n1 ou n2)"));
        }
        let hds = hebergement_hds_ref.map(str::trim).filter(|s| !s.is_empty());
        if niveau == "n2" && hds.is_none() {
            return Err(refus(
                "N-2 : la référence de l'hébergement HDS est obligatoire",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Self::suivi_niveau_poser_avis(&mut tx, etab, acteur, role, niveau, objet_id, hds).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Le DPO dépose son avis écrit (PDF ou image) depuis l'écran et l'atteste dans la même opération. N'active rien.
    pub async fn suivi_niveau_deposer_avis(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        niveau: &str,
        nom: &str,
        octets: Vec<u8>,
        hebergement_hds_ref: Option<&str>,
    ) -> Result<(), EntDbError> {
        self.suivi_exiger(etab, acteur, role, Action::SuiviNiveauAttester)
            .await?;
        if !NIVEAUX.contains(&niveau) {
            return Err(refus("niveau inconnu (n1 ou n2)"));
        }
        let hds = hebergement_hds_ref.map(str::trim).filter(|s| !s.is_empty());
        if niveau == "n2" && hds.is_none() {
            return Err(refus(
                "N-2 : la référence de l'hébergement HDS est obligatoire",
            ));
        }
        let v = match self
            .politique_fichiers()
            .valider(UsageFichier::Document, nom, None, &octets)
        {
            Ok(v) => v,
            Err(ErreurFichier::Infecte(_)) => {
                return Err(refus("fichier refusé par le contrôle antivirus"))
            }
            Err(e) => return Err(EntDbError::Fichier(e)),
        };
        if !matches!(
            v.type_fichier,
            TypeFichier::Pdf | TypeFichier::Png | TypeFichier::Jpeg
        ) {
            return Err(refus("avis du DPO : PDF, PNG ou JPEG seulement"));
        }
        let contenu = match v.type_fichier {
            TypeFichier::Pdf => {
                ent_pdf::piece::desarmer_pdf(&octets)
                    .map_err(|e| EntDbError::ConflitDossierDetail(e.to_string()))?
                    .octets
            }
            TypeFichier::Jpeg => {
                ent_pdf::piece::jpeg_nettoye(&octets)
                    .map_err(|e| EntDbError::ConflitDossierDetail(e.to_string()))?
                    .octets
            }
            _ => octets,
        };
        let cle = ObjectStore::key_for(
            etab,
            "sui_avis_dpo",
            Uuid::new_v4(),
            v.type_fichier.extension(),
        );
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Objet d'abord, ligne ensuite, dans la même transaction : un échec annule tout.
        let info = self.objet_put(&cle, &contenu).await?;
        crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some(v.mime)).await?;
        let objet_id: Uuid = sqlx::query_scalar(
            "SELECT id FROM ent_objet WHERE etablissement_id = $1 AND cle_objet = $2",
        )
        .bind(etab)
        .bind(&cle)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_niveau_poser_avis(&mut tx, etab, acteur, role, niveau, objet_id, hds).await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    async fn suivi_niveau_poser_avis(
        tx: &mut TenantTx<'_>,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        niveau: &str,
        objet_id: Uuid,
        hds: Option<&str>,
    ) -> Result<(), EntDbError> {
        sqlx::query(
            "INSERT INTO ent_sui_niveau (etablissement_id, niveau, actif, attestation_dpo_objet_id, hebergement_hds_ref, modifie_par_user_id) \
             VALUES ($1,$2,false,$3,$4,$5) \
             ON CONFLICT (etablissement_id, niveau) DO UPDATE SET attestation_dpo_objet_id = EXCLUDED.attestation_dpo_objet_id, \
               hebergement_hds_ref = EXCLUDED.hebergement_hds_ref, modifie_par_user_id = EXCLUDED.modifie_par_user_id, modifie_le = now()",
        )
        .bind(etab)
        .bind(niveau)
        .bind(objet_id)
        .bind(hds)
        .bind(acteur)
        .execute(&mut **tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            tx,
            etab,
            acteur,
            role,
            "direction",
            "niveau_attestation",
            None,
            Some(niveau),
        )
        .await
    }

    /// Active ou désactive N-1 ou N-2. Refus sans attestation du DPO ; N-2 exige N-1 actif ; N-1 ne se désactive pas sous N-2.
    pub async fn suivi_niveau_gerer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        niveau: &str,
        actif: bool,
        motif: Option<&str>,
    ) -> Result<(), EntDbError> {
        self.suivi_exiger(etab, acteur, role, Action::SuiviNiveauGerer)
            .await?;
        if !NIVEAUX.contains(&niveau) {
            return Err(refus("niveau inconnu (n1 ou n2)"));
        }
        let motif = motif.map(str::trim).filter(|m| !m.is_empty());
        if motif.is_some_and(|m| m.chars().count() > 300) {
            return Err(refus("motif trop long (300 caractères)"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(String, bool, bool, bool)> = sqlx::query_as(
            "SELECT niveau, actif, attestation_dpo_objet_id IS NOT NULL, hebergement_hds_ref IS NOT NULL \
             FROM ent_sui_niveau WHERE etablissement_id = $1 FOR UPDATE",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let ligne = |n: &str| lignes.iter().find(|l| l.0 == n);
        let courant = ligne(niveau);
        if actif {
            let Some(c) = courant else {
                return Err(refus("l'avis écrit du DPO est exigé avant l'activation"));
            };
            if !c.2 {
                return Err(refus("l'avis écrit du DPO est exigé avant l'activation"));
            }
            if niveau == "n2" && !c.3 {
                return Err(refus("N-2 : l'hébergement HDS doit être déclaré"));
            }
            if niveau == "n2" && !ligne("n1").is_some_and(|l| l.1) {
                return Err(refus("N-2 exige que N-1 soit actif"));
            }
            if c.1 {
                return Err(conflit("niveau déjà actif"));
            }
        } else {
            if !courant.is_some_and(|c| c.1) {
                return Err(conflit("niveau déjà inactif"));
            }
            if niveau == "n1" && ligne("n2").is_some_and(|l| l.1) {
                return Err(conflit(
                    "N-1 ne peut pas être désactivé tant que N-2 est actif",
                ));
            }
        }
        sqlx::query(
            "UPDATE ent_sui_niveau SET actif = $3, depuis = CASE WHEN $3 THEN now() ELSE depuis END, \
               modifie_par_user_id = $4, modifie_le = now() WHERE etablissement_id = $1 AND niveau = $2",
        )
        .bind(etab)
        .bind(niveau)
        .bind(actif)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        sqlx::query(
            "INSERT INTO ent_sui_niveau_journal (id, etablissement_id, niveau, action, par_user_id, motif) VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(niveau)
        .bind(if actif { "active" } else { "desactive" })
        .bind(acteur)
        .bind(motif)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "direction",
            "niveau_changement",
            None,
            Some(niveau),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    // ─────────────────────────── Cercles ───────────────────────────

    /// Inscrit un agent à un cercle. La direction ne s'inscrit pas aux cercles psy et social. La cellule protection compte au plus quatre
    /// membres actifs ; on ne s'y inscrit soi-même que pour la créer (le chef d'établissement la préside) : dès qu'elle a eu un membre,
    /// c'est une autre personne habilitée qui inscrit, et qui en sort n'y revient pas seul.
    pub async fn suivi_cercle_ajouter(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cercle: &str,
        agent_id: Uuid,
        role_cercle: &str,
    ) -> Result<Uuid, EntDbError> {
        if !CERCLES.contains(&cercle) {
            return Err(refus("cercle inconnu"));
        }
        self.suivi_exiger(etab, acteur, role, Self::suivi_droit_cercle(cercle))
            .await?;
        if !roles_admis(cercle).contains(&role_cercle) {
            return Err(refus("rôle non admis dans ce cercle"));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if (cercle == "psy" || cercle == "social")
            && Self::suivi_agent_de(&mut tx, etab, acteur).await? == Some(agent_id)
        {
            return Err(refus(
                "la direction ne s'inscrit pas aux cercles psy et social",
            ));
        }
        if cercle == "protection"
            && Self::suivi_agent_de(&mut tx, etab, acteur).await? == Some(agent_id)
        {
            let deja_constituee: bool = sqlx::query_scalar(
                "SELECT EXISTS (SELECT 1 FROM ent_sui_cercle_membre WHERE etablissement_id = $1 AND cercle = 'protection')",
            )
            .bind(etab)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            if deja_constituee {
                return Err(refus("la cellule de protection existe déjà : une autre personne habilitée vous y inscrit"));
            }
        }
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        sqlx::query(
            "INSERT INTO ent_sui_cercle_membre (id, etablissement_id, cercle, agent_id, role_cercle, du, ajoute_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(cercle)
        .bind(agent_id)
        .bind(role_cercle)
        .bind(jour)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "direction",
            "cercle_ajout",
            Some(id),
            Some(cercle),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Clôt une appartenance (jamais supprimée). Refus pour le dernier membre actif de la cellule protection.
    pub async fn suivi_cercle_retirer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        membre_id: Uuid,
    ) -> Result<(), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<(String, Option<NaiveDate>)> = sqlx::query_as(
            "SELECT cercle, au FROM ent_sui_cercle_membre WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(membre_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (cercle, au) = l.ok_or_else(introuvable)?;
        // Le droit dépend du cercle : lu avant, vérifié avant toute écriture.
        if !self
            .a_action_etablissement(etab, acteur, role, Self::suivi_droit_cercle(&cercle))
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        if au.is_some() {
            return Err(conflit("appartenance déjà close"));
        }
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        sqlx::query("UPDATE ent_sui_cercle_membre SET au = GREATEST($3, du) WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(membre_id)
            .bind(jour)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "direction",
            "cercle_retrait",
            Some(membre_id),
            Some(&cercle),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Membres actifs d'un cercle, avec leur empêchement du jour. La lecture est tracée.
    pub async fn suivi_cercle_lister(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cercle: &str,
    ) -> Result<Vec<MembreCercle>, EntDbError> {
        if !CERCLES.contains(&cercle) {
            return Err(refus("cercle inconnu"));
        }
        self.suivi_exiger(etab, acteur, role, Self::suivi_droit_cercle(cercle))
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let v = sqlx::query_as::<_, MembreCercle>(
            "SELECT m.id, m.cercle, m.agent_id, m.role_cercle, m.du, m.au, \
                    EXISTS (SELECT 1 FROM ent_ip_empechement e WHERE e.etablissement_id = m.etablissement_id AND e.agent_id = m.agent_id \
                            AND e.du <= $3 AND (e.au IS NULL OR e.au >= $3)) AS empeche, \
                    COALESCE((SELECT btrim(COALESCE(p.prenom || ' ', '') || p.nom) FROM ent_agent a \
                        JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
                       WHERE a.etablissement_id = m.etablissement_id AND a.id = m.agent_id), 'Agent') AS nom, \
                    (SELECT e.id FROM ent_ip_empechement e WHERE e.etablissement_id = m.etablissement_id AND e.agent_id = m.agent_id \
                        AND e.du <= $3 AND (e.au IS NULL OR e.au >= $3) ORDER BY e.du LIMIT 1) AS empechement_id \
             FROM ent_sui_cercle_membre m WHERE m.etablissement_id = $1 AND m.cercle = $2 AND m.au IS NULL ORDER BY m.du, m.id",
        )
        .bind(etab)
        .bind(cercle)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "direction",
            "cercle_lecture",
            None,
            Some(cercle),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ─────────────────────────── Empêchement du chef (CSOC-02) ───────────────────────────

    /// Déclare l'empêchement d'un membre actif de la cellule protection. Refus si plus personne ne resterait en mesure de décider.
    pub async fn suivi_empechement_declarer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        agent_id: Uuid,
        motif: &str,
        au: Option<NaiveDate>,
    ) -> Result<Uuid, EntDbError> {
        self.suivi_exiger(etab, acteur, role, Action::SuiviCelluleProtectionGerer)
            .await?;
        if !MOTIFS_EMPECHEMENT.contains(&motif) {
            return Err(refus("motif d'empêchement inconnu"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        if au.is_some_and(|a| a < jour) {
            return Err(refus("la fin de l'empêchement précède aujourd'hui"));
        }
        // Verrou : la même règle que celle du déclencheur de cellule, pour que deux déclarations simultanées ne vident pas la cellule.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended('sui_cellule_protection:' || $1::text, 0))")
            .bind(etab)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let (est_membre,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_sui_cercle_membre WHERE etablissement_id = $1 AND cercle = 'protection' AND agent_id = $2 AND au IS NULL)",
        )
        .bind(etab)
        .bind(agent_id)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if !est_membre {
            return Err(refus(
                "cet agent n'est pas membre actif de la cellule protection",
            ));
        }
        let (autres,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_sui_cercle_membre m WHERE m.etablissement_id = $1 AND m.cercle = 'protection' AND m.au IS NULL \
               AND m.agent_id <> $2 AND NOT EXISTS (SELECT 1 FROM ent_ip_empechement e WHERE e.etablissement_id = m.etablissement_id \
                   AND e.agent_id = m.agent_id AND e.du <= $3 AND (e.au IS NULL OR e.au >= $3))",
        )
        .bind(etab)
        .bind(agent_id)
        .bind(jour)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if autres == 0 {
            return Err(conflit("aucun autre membre de la cellule ne serait en mesure de décider : désigner d'abord un délégué"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_ip_empechement (id, etablissement_id, agent_id, motif_code, du, au, declare_par_user_id) VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(id)
        .bind(etab)
        .bind(agent_id)
        .bind(motif)
        .bind(jour)
        .bind(au)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "direction",
            "empechement_declare",
            Some(id),
            Some(motif),
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    /// Lève un empêchement dès aujourd'hui.
    pub async fn suivi_empechement_lever(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        empechement_id: Uuid,
    ) -> Result<(), EntDbError> {
        self.suivi_exiger(etab, acteur, role, Action::SuiviCelluleProtectionGerer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        // La personne empêchée ne lève pas son propre empêchement : un autre décideur le fait (audit du 2026-12-22).
        let vise: Option<Uuid> = sqlx::query_scalar(
            "SELECT agent_id FROM ent_ip_empechement WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(empechement_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if vise.is_some() && vise == Self::suivi_agent_de(&mut tx, etab, acteur).await? {
            return Err(EntDbError::Forbidden);
        }
        // Levé : l'empêchement ne couvre plus aujourd'hui (`au` est inclus). S'il n'a pas commencé avant aujourd'hui,
        // il n'a plus de période : on le retire ; sinon on le termine hier.
        let supprime = sqlx::query(
            "DELETE FROM ent_ip_empechement WHERE etablissement_id = $1 AND id = $2 AND du >= $3 AND (au IS NULL OR au >= $3)",
        )
        .bind(etab)
        .bind(empechement_id)
        .bind(jour)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?
        .rows_affected();
        let r = if supprime > 0 {
            supprime
        } else {
            sqlx::query(
                "UPDATE ent_ip_empechement SET au = $3 - 1 WHERE etablissement_id = $1 AND id = $2 AND du < $3 AND (au IS NULL OR au >= $3)",
            )
            .bind(etab)
            .bind(empechement_id)
            .bind(jour)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?
            .rows_affected()
        };
        if r == 0 {
            return Err(introuvable());
        }
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "direction",
            "empechement_leve",
            Some(empechement_id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Membres de la cellule protection en mesure de décider aujourd'hui (actifs, sans empêchement). Sert aux lots suivants.
    pub async fn suivi_cellule_decideurs(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<MembreCercle>, EntDbError> {
        let v = self
            .suivi_cercle_lister(etab, acteur, role, "protection")
            .await?;
        Ok(v.into_iter().filter(|m| !m.empeche).collect())
    }

    // ─────────────────────────── Paramètres, adultes de confiance ───────────────────────────

    pub async fn suivi_parametre_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<ParametreSuivi, EntDbError> {
        self.suivi_exiger(etab, acteur, role, Action::SuiviParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let p = sqlx::query_as::<_, ParametreSuivi>(
            "SELECT crip_libelle, crip_canal, crip_adresse, parquet_libelle, parquet_adresse, delai_prise_heures, \
                    delai_reponse_demande_heures, relance_ip_jours FROM ent_sui_parametre WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(p.unwrap_or(ParametreSuivi {
            crip_libelle: None,
            crip_canal: None,
            crip_adresse: None,
            parquet_libelle: None,
            parquet_adresse: None,
            delai_prise_heures: 24,
            delai_reponse_demande_heures: 48,
            relance_ip_jours: 15,
        }))
    }

    pub async fn suivi_parametre_ecrire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        p: &ParametreSuivi,
    ) -> Result<(), EntDbError> {
        self.suivi_exiger(etab, acteur, role, Action::SuiviParametrer)
            .await?;
        let net = |s: &Option<String>| {
            s.as_ref()
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_sui_parametre (etablissement_id, crip_libelle, crip_canal, crip_adresse, parquet_libelle, parquet_adresse, \
               delai_prise_heures, delai_reponse_demande_heures, relance_ip_jours, modifie_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) \
             ON CONFLICT (etablissement_id) DO UPDATE SET crip_libelle = EXCLUDED.crip_libelle, crip_canal = EXCLUDED.crip_canal, \
               crip_adresse = EXCLUDED.crip_adresse, parquet_libelle = EXCLUDED.parquet_libelle, parquet_adresse = EXCLUDED.parquet_adresse, \
               delai_prise_heures = EXCLUDED.delai_prise_heures, delai_reponse_demande_heures = EXCLUDED.delai_reponse_demande_heures, \
               relance_ip_jours = EXCLUDED.relance_ip_jours, modifie_par_user_id = EXCLUDED.modifie_par_user_id, modifie_le = now()",
        )
        .bind(etab)
        .bind(net(&p.crip_libelle))
        .bind(net(&p.crip_canal))
        .bind(net(&p.crip_adresse))
        .bind(net(&p.parquet_libelle))
        .bind(net(&p.parquet_adresse))
        .bind(p.delai_prise_heures)
        .bind(p.delai_reponse_demande_heures)
        .bind(p.relance_ip_jours)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "direction",
            "parametre_ecrit",
            None,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn suivi_adulte_confiance_designer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        agent_id: Uuid,
    ) -> Result<Uuid, EntDbError> {
        self.suivi_exiger(etab, acteur, role, Action::SuiviParametrer)
            .await?;
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        sqlx::query("INSERT INTO ent_sui_adulte_confiance (id, etablissement_id, agent_id, du, designe_par_user_id) VALUES ($1,$2,$3,$4,$5)")
            .bind(id)
            .bind(etab)
            .bind(agent_id)
            .bind(jour)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "direction",
            "adulte_confiance_ajout",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn suivi_adulte_confiance_retirer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<(), EntDbError> {
        self.suivi_exiger(etab, acteur, role, Action::SuiviParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
        let r = sqlx::query("UPDATE ent_sui_adulte_confiance SET au = GREATEST($3, du) WHERE etablissement_id = $1 AND id = $2 AND au IS NULL")
            .bind(etab)
            .bind(id)
            .bind(jour)
            .execute(&mut *tx)
            .await
            .map_err(erreur_ecriture)?;
        if r.rows_affected() == 0 {
            return Err(introuvable());
        }
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            "direction",
            "adulte_confiance_retrait",
            Some(id),
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    pub async fn suivi_adulte_confiance_lister(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<AdulteConfiance>, EntDbError> {
        self.suivi_exiger(etab, acteur, role, Action::SuiviParametrer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, AdulteConfiance>(
            "SELECT c.id, c.agent_id, c.du, c.au, \
                    COALESCE((SELECT btrim(COALESCE(p.prenom || ' ', '') || p.nom) FROM ent_agent a \
                        JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
                       WHERE a.etablissement_id = c.etablissement_id AND a.id = c.agent_id), 'Agent') AS nom \
               FROM ent_sui_adulte_confiance c WHERE c.etablissement_id = $1 AND c.au IS NULL ORDER BY c.du, c.id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ─────────────────────────── Journal ───────────────────────────

    /// Journal des accès d'un cercle (ou « direction » pour les niveaux et paramètres). Lisible du titulaire actif du cercle
    /// et du DPO (droit d'attester), jamais d'un droit générique. La lecture du journal est elle-même tracée.
    pub async fn suivi_journal_lire(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        cercle: &str,
        limite: i64,
    ) -> Result<Vec<EntreeAcces>, EntDbError> {
        if !CERCLES.contains(&cercle) && cercle != "direction" {
            return Err(refus("cercle inconnu"));
        }
        self.suivi_exiger(etab, acteur, role, Action::SuiviJournalLire)
            .await?;
        let dpo = self
            .a_action_etablissement(etab, acteur, role, Action::SuiviNiveauAttester)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // CSOC-02 : le journal de la cellule est invisible de la personne mise en cause.
        if cercle == "protection" {
            let jour = self.aujourdhui_etablissement_conn(&mut tx, etab).await?;
            if Self::ip_position(&mut tx, etab, acteur, jour).await?.bloque {
                return Err(EntDbError::Forbidden);
            }
        }
        if !dpo {
            let titulaire = match Self::suivi_agent_de(&mut tx, etab, acteur).await? {
                Some(ag) => {
                    sqlx::query_as::<_, (bool,)>(
                        "SELECT EXISTS (SELECT 1 FROM ent_sui_cercle_membre WHERE etablissement_id = $1 AND cercle = $2 AND agent_id = $3 \
                           AND role_cercle = 'titulaire' AND au IS NULL)",
                    )
                    .bind(etab)
                    .bind(cercle)
                    .bind(ag)
                    .fetch_one(&mut *tx)
                    .await
                    .map_err(db)?
                    .0
                }
                None => false,
            };
            if !titulaire {
                return Err(EntDbError::Forbidden);
            }
        }
        let proches = Self::eleves_proches(&mut tx, etab, acteur).await?;
        let v = sqlx::query_as::<_, EntreeAcces>(
            "SELECT id, acteur_user_id, casquette, cercle, categorie, objet_id, contexte, le, \
                    COALESCE((SELECT btrim(COALESCE(p.prenom || ' ', '') || p.nom) FROM ent_personne p \
                       WHERE p.etablissement_id = ent_sui_acces.etablissement_id AND p.user_id = ent_sui_acces.acteur_user_id LIMIT 1), \
                       'Compte') AS acteur_nom \
               FROM ent_sui_acces \
             WHERE etablissement_id = $1 AND cercle = $2 \
               AND (objet_id IS NULL OR (objet_id NOT IN (SELECT id FROM ent_ip_dossier WHERE etablissement_id = $1 AND eleve_id = ANY ($4)) \
                    AND objet_id NOT IN (SELECT id FROM ent_sui_preoccupation WHERE etablissement_id = $1 AND eleve_id = ANY ($4)) \
                    AND objet_id NOT IN (SELECT preoccupation_id FROM ent_sui_preoccupation_ajout WHERE etablissement_id = $1 AND eleve_id = ANY ($4)))) \
             ORDER BY le DESC, id LIMIT $3",
        )
        .bind(etab)
        .bind(cercle)
        .bind(limite.clamp(1, 500))
        .bind(&proches)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Self::suivi_tracer(
            &mut tx,
            etab,
            acteur,
            role,
            cercle,
            "journal_lecture",
            None,
            None,
        )
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }
}
