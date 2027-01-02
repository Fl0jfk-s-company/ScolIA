//! Socle 40 (restauration), lot R3 : prévision des effectifs et production. La prévision lit **la même fonction de
//! droit** que le self et la facture (R-RS5) : droit − non-repas, réservations comprises. Instantanés figés J-7, J-1
//! et J0 (S-4009), coefficient de présence **affiché, jamais appliqué** (R-RS22), plats du menu publié, assiettes
//! adaptées, liste de secours, commande au prestataire et repas servis.
//!
//! La commande est **préparée et datée** par ScolIA ; sa transmission (courriel, portail du prestataire) reste un
//! geste du responsable, qui la marque transmise.

use std::collections::{BTreeMap, HashMap, HashSet};

use chrono::{DateTime, Datelike, Duration, NaiveDate, NaiveTime, Utc};
use domain_eleve::{
    calculer_droit, consigne_alimentaire, effectif_corrige, repartir_options, service_ouvert_le,
    taux_presence, CauseNonRepas, DomainError, EntreeDroit, FormuleCode, InstantPrevision,
    JoursMasque, StatutDroit,
};
use serde::Serialize;
use sqlx::Row;
use uuid::Uuid;

use crate::ref_commun::db;
use crate::restauration_r1::fermetures_restauration;
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Le droit d'un élève concerné par un service un jour donné.
#[derive(Debug, Clone)]
pub(crate) struct EleveDuJour {
    pub(crate) eleve_id: Uuid,
    pub(crate) nom: String,
    pub(crate) prenom: String,
    pub(crate) classe: Option<String>,
    pub(crate) statut: StatutDroit,
    causes: Vec<CauseNonRepas>,
    inscrit: bool,
    passe: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Comptes {
    pub(crate) total: u32,
    pub(crate) forfait: u32,
    pub(crate) reserves: u32,
    pub(crate) retires: u32,
    pub(crate) paniers_famille: u32,
    en_sortie: u32,
    pris: u32,
    manquants: u32,
    imprevus: u32,
    par_cause: BTreeMap<&'static str, u32>,
}

pub(crate) fn compter(l: &[EleveDuJour]) -> Comptes {
    let mut c = Comptes::default();
    for e in l {
        match e.statut {
            StatutDroit::Du => {
                c.total += 1;
                if e.inscrit {
                    c.forfait += 1;
                } else {
                    c.reserves += 1;
                }
                if e.passe {
                    c.pris += 1;
                } else {
                    c.manquants += 1;
                }
            }
            StatutDroit::NonDu => {
                c.retires += 1;
                for cause in &e.causes {
                    *c.par_cause.entry(cause.as_str()).or_insert(0) += 1;
                }
                if e.causes.contains(&CauseNonRepas::PanierFamille) {
                    c.paniers_famille += 1;
                }
                if e.causes
                    .iter()
                    .any(|x| matches!(x, CauseNonRepas::SortieScolaire | CauseNonRepas::Voyage))
                {
                    c.en_sortie += 1;
                }
                if e.passe {
                    c.imprevus += 1;
                }
            }
            _ => {
                if e.passe {
                    c.imprevus += 1;
                }
            }
        }
    }
    c
}

#[derive(Debug, Clone, Serialize)]
pub struct PlatPrevu {
    pub option: Option<String>,
    pub libelle: String,
    pub categorie: String,
    pub nombre: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct InstantaneVue {
    pub instant: String,
    pub total: i32,
    pub cree_le: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize)]
pub struct EffectifJour {
    pub jour: NaiveDate,
    pub activite_id: Uuid,
    pub service: String,
    /// Repas dus : à préparer.
    pub total: u32,
    pub forfait: u32,
    pub reserves: u32,
    pub retires: u32,
    pub paniers_famille: u32,
    pub en_sortie: u32,
    pub pris: u32,
    pub manquants: u32,
    pub imprevus: u32,
    pub retires_par_cause: Vec<(String, u32)>,
    /// Taux de présence des repas dus, même jour de semaine, sur les semaines réglées.
    pub taux_presence_pct: Option<u32>,
    /// Effectif corrigé par ce taux : une indication, jamais appliquée d'office.
    pub effectif_suggere: Option<u32>,
    pub plats: Vec<PlatPrevu>,
    pub instantanes: Vec<InstantaneVue>,
    /// Différence avec l'instantané de la veille (RES-192).
    pub ecart_depuis_la_veille: Option<i64>,
    pub servis: Option<i32>,
}

#[derive(Debug, Clone, Serialize)]
pub struct LigneSecours {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Etiquette {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub classe: Option<String>,
    pub consignes: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AssiettesAdaptees {
    pub sante_active: bool,
    /// `(libellé de la consigne, nombre)`.
    pub par_consigne: Vec<(String, u32)>,
    pub etiquettes: Vec<Etiquette>,
}

#[derive(Debug, Clone, Serialize, serde::Deserialize)]
pub struct Prestataire {
    pub raison_sociale: String,
    pub courriel_commande: String,
    pub heure_commande: Option<NaiveTime>,
    pub contrat_sous_traitance_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CommandeVue {
    pub id: Uuid,
    pub activite_id: Uuid,
    pub jour: NaiveDate,
    pub total: i32,
    pub texte: String,
    pub cree_le: DateTime<Utc>,
    pub transmise_le: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Serialize)]
pub struct PrevuServi {
    pub jour: NaiveDate,
    pub activite_id: Uuid,
    pub prevu: Option<i32>,
    pub servis: i32,
}

impl PgEnt {
    pub(crate) async fn repas_service(
        &self,
        etab: Uuid,
        activite: Uuid,
    ) -> Result<(String, JoursMasque), EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "SELECT libelle, ouvert_lun, ouvert_mar, ouvert_mer, ouvert_jeu, ouvert_ven, ouvert_sam, ouvert_dim
               FROM ent_repas_activite WHERE etablissement_id = $1 AND id = $2 AND actif",
        )
        .bind(etab)
        .bind(activite)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .ok_or(EntDbError::Domain(DomainError::NotFound))?;
        Ok((
            r.get("libelle"),
            JoursMasque {
                lun: r.get("ouvert_lun"),
                mar: r.get("ouvert_mar"),
                mer: r.get("ouvert_mer"),
                jeu: r.get("ouvert_jeu"),
                ven: r.get("ouvert_ven"),
                sam: r.get("ouvert_sam"),
                dim: r.get("ouvert_dim"),
            },
        ))
    }

    /// Tous les élèves que le service concerne ce jour (inscrits, réservés ou passés), avec leur droit.
    pub(crate) async fn repas_eleves_du_jour(
        &self,
        etab: Uuid,
        activite: Uuid,
        jour: NaiveDate,
        ouverture: JoursMasque,
    ) -> Result<Vec<EleveDuJour>, EntDbError> {
        let mut tx = TenantTx::begin_lecture_coherente(self.pool(), etab)
            .await
            .map_err(db)?;
        let mut inscrits: HashSet<Uuid> = HashSet::new();
        for r in sqlx::query(
            "SELECT eleve_id, lun, mar, mer, jeu, ven, sam, dim FROM ent_eleve_grille_repas
              WHERE etablissement_id = $1 AND activite_id = $2 AND date_debut <= $3 AND (date_fin IS NULL OR date_fin >= $3)",
        )
        .bind(etab)
        .bind(activite)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        {
            let masque = JoursMasque {
                lun: r.get("lun"),
                mar: r.get("mar"),
                mer: r.get("mer"),
                jeu: r.get("jeu"),
                ven: r.get("ven"),
                sam: r.get("sam"),
                dim: r.get("dim"),
            };
            if masque.actif_le(jour) {
                inscrits.insert(r.get("eleve_id"));
            }
        }
        let reserves: HashSet<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_repas_reservation
              WHERE etablissement_id = $1 AND activite_id = $2 AND jour = $3 AND annule_le IS NULL",
        )
        .bind(etab)
        .bind(activite)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let passes: HashSet<Uuid> = sqlx::query_scalar(
            "SELECT eleve_id FROM ent_repas_passage
              WHERE etablissement_id = $1 AND activite_id = $2 AND jour = $3 AND NOT annule",
        )
        .bind(etab)
        .bind(activite)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .into_iter()
        .collect();
        let mut causes: HashMap<Uuid, Vec<CauseNonRepas>> = HashMap::new();
        for r in sqlx::query(
            "SELECT eleve_id, cause FROM ent_repas_non_repas_v
              WHERE etablissement_id = $1 AND activite_id = $2 AND jour = $3",
        )
        .bind(etab)
        .bind(activite)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        {
            let c: String = r.get("cause");
            if let Some(c) = CauseNonRepas::parse(&c) {
                causes.entry(r.get("eleve_id")).or_default().push(c);
            }
        }
        let fermetures = fermetures_restauration(&mut tx, etab, jour, jour).await?;
        let ids: Vec<Uuid> = inscrits
            .iter()
            .chain(reserves.iter())
            .chain(passes.iter())
            .copied()
            .collect();
        let eleves = sqlx::query(
            "SELECT id, nom, prenom, classe FROM ent_eleve
              WHERE etablissement_id = $1 AND id = ANY($2)
                AND (date_sortie IS NULL OR date_sortie >= $3) AND (date_entree IS NULL OR date_entree <= $3)
              ORDER BY classe, nom, prenom, id",
        )
        .bind(etab)
        .bind(&ids)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        let ouvert = service_ouvert_le(ouverture, jour, &fermetures);
        Ok(eleves
            .iter()
            .map(|r| {
                let id: Uuid = r.get("id");
                let inscrit = inscrits.contains(&id);
                let reserve = reserves.contains(&id);
                let passe = passes.contains(&id);
                let d = calculer_droit(&EntreeDroit {
                    formule: if inscrit {
                        Some(FormuleCode::Forfait)
                    } else if reserve {
                        Some(FormuleCode::Reservation)
                    } else {
                        None
                    },
                    service_ouvert: ouvert,
                    jour_inscrit: inscrit,
                    reservation_confirmee: reserve,
                    causes: causes.get(&id).cloned().unwrap_or_default(),
                    a_passe: passe,
                });
                EleveDuJour {
                    eleve_id: id,
                    nom: r.get("nom"),
                    prenom: r.get("prenom"),
                    classe: r.get("classe"),
                    statut: d.statut,
                    causes: d.causes,
                    inscrit,
                    passe,
                }
            })
            .collect())
    }

    /// Passages des repas dus sur les mêmes jours de semaine passés ; les jours sans aucun pointage sont ignorés.
    async fn repas_taux_presence(
        &self,
        etab: Uuid,
        activite: Uuid,
        jour: NaiveDate,
        ouverture: JoursMasque,
        semaines: i16,
        aujourdhui: NaiveDate,
    ) -> Result<Option<u32>, EntDbError> {
        let (mut passes, mut dus) = (0u32, 0u32);
        let mut d = jour - Duration::weeks(1);
        while d >= aujourdhui {
            d -= Duration::weeks(1);
        }
        debug_assert_eq!(d.weekday(), jour.weekday());
        for _ in 0..semaines {
            let c = compter(
                &self
                    .repas_eleves_du_jour(etab, activite, d, ouverture)
                    .await?,
            );
            if c.pris > 0 {
                passes += c.pris;
                dus += c.total;
            }
            d -= Duration::weeks(1);
        }
        Ok(taux_presence(passes, dus))
    }

    async fn repas_plats_prevus(
        &self,
        etab: Uuid,
        activite: Uuid,
        jour: NaiveDate,
        total: u32,
        part_option_pct: u32,
        choix: &HashMap<Uuid, i64>,
    ) -> Result<Vec<PlatPrevu>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes = sqlx::query(
            "SELECT o.code AS code_option, p.id, p.libelle, p.categorie
               FROM ent_repas_menu m
               JOIN ent_repas_menu_version v
                 ON v.etablissement_id = m.etablissement_id AND v.menu_id = m.id AND v.etat = 'publie'
               JOIN ent_repas_menu_ligne l ON l.etablissement_id = v.etablissement_id AND l.menu_version_id = v.id
               JOIN ent_repas_plat p ON p.etablissement_id = l.etablissement_id AND p.id = l.plat_id
               LEFT JOIN ent_repas_menu_option o ON o.etablissement_id = l.etablissement_id AND o.id = l.option_id
              WHERE m.etablissement_id = $1 AND m.activite_id = $2 AND m.jour = $3
              ORDER BY CASE o.code WHEN 'defaut' THEN 0 WHEN 'a' THEN 1 ELSE 2 END, l.rang",
        )
        .bind(etab)
        .bind(activite)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // S-4011 : dès qu'un élève a choisi, les plats suivent les choix et les autres prennent le
        // premier plat ; sans aucun choix, la part réglée des options reste l'estimation.
        let ids_plats: Vec<Uuid> = lignes
            .iter()
            .filter(|r| r.get::<String, _>("categorie") == "plat")
            .map(|r| r.get("id"))
            .collect();
        let exprimes: i64 = ids_plats.iter().filter_map(|i| choix.get(i)).sum();
        let par_choix = ids_plats.len() > 1 && exprimes > 0;
        let autres: i64 = ids_plats.iter().skip(1).filter_map(|i| choix.get(i)).sum();
        let premier = ids_plats.first().copied();
        let lus: Vec<(Option<String>, String, String)> = lignes
            .iter()
            .map(|r| (r.get("code_option"), r.get("libelle"), r.get("categorie")))
            .collect();
        let est_option = |o: &Option<String>| matches!(o.as_deref(), Some("b" | "vegetarien"));
        let alternatives: HashSet<&str> = lus
            .iter()
            .filter(|l| est_option(&l.0))
            .filter_map(|l| l.0.as_deref())
            .collect();
        let (principal, autre) = if alternatives.is_empty() {
            (total, 0)
        } else {
            repartir_options(total, part_option_pct)
        };
        let nb = u32::try_from(alternatives.len()).unwrap_or(1).max(1);
        Ok(lus
            .iter()
            .zip(&lignes)
            .map(|((option, libelle, categorie), r)| {
                let id: Uuid = r.get("id");
                let nombre = if par_choix && categorie == "plat" {
                    let choisis = if Some(id) == premier {
                        i64::from(total) - autres
                    } else {
                        choix.get(&id).copied().unwrap_or(0)
                    };
                    u32::try_from(choisis.max(0)).unwrap_or(0)
                } else {
                    match option.as_deref() {
                        Some("a") => principal,
                        Some("b" | "vegetarien") => autre.div_ceil(nb),
                        _ => total,
                    }
                };
                PlatPrevu {
                    option: option.clone(),
                    libelle: libelle.clone(),
                    categorie: categorie.clone(),
                    nombre,
                }
            })
            .collect())
    }

    /// Premier jour après `apres` où ce service ouvre (jours de la semaine et calendrier) : la date proposée
    /// d'emblée par l'écran de prévision. À défaut dans les quatre mois, le lendemain.
    pub async fn repas_prochain_jour_de_service_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        activite: Uuid,
        apres: NaiveDate,
    ) -> Result<NaiveDate, EntDbError> {
        Self::exiger_self(role)?;
        let (_, ouverture) = self.repas_service(etab, activite).await?;
        let demain = apres + chrono::Duration::days(1);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let fermetures = fermetures_restauration(&mut tx, etab, demain, apres + chrono::Duration::days(120)).await?;
        tx.commit().await.map_err(db)?;
        Ok(demain
            .iter_days()
            .take(120)
            .find(|j| service_ouvert_le(ouverture, *j, &fermetures))
            .unwrap_or(demain))
    }

    /// Prévision d'un jour et d'un service (RES-180, 182, 183).
    pub async fn repas_effectif_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        activite: Uuid,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<EffectifJour, EntDbError> {
        Self::exiger_self(role)?;
        let (service, ouverture) = self.repas_service(etab, activite).await?;
        let eleves = self
            .repas_eleves_du_jour(etab, activite, jour, ouverture)
            .await?;
        let c = compter(&eleves);
        let mangent: Vec<Uuid> = eleves
            .iter()
            .filter(|e| e.statut == StatutDroit::Du)
            .map(|e| e.eleve_id)
            .collect();
        let choix = self
            .repas_choix_comptes(etab, activite, jour, &mangent)
            .await?;
        let reglage = self.repas_reglage(etab).await?;
        let aujourdhui = domain_eleve::horloge::date_paris(maintenant);
        let taux = self
            .repas_taux_presence(
                etab,
                activite,
                jour,
                ouverture,
                reglage.semaines_coefficient,
                aujourdhui,
            )
            .await?;
        let plats = self
            .repas_plats_prevus(
                etab,
                activite,
                jour,
                c.total,
                u32::try_from(reglage.part_option_pct).unwrap_or(0),
                &choix,
            )
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let instantanes: Vec<InstantaneVue> = sqlx::query(
            "SELECT instant, total, cree_le FROM ent_repas_prevision
              WHERE etablissement_id = $1 AND activite_id = $2 AND jour = $3 ORDER BY cree_le",
        )
        .bind(etab)
        .bind(activite)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| InstantaneVue {
            instant: r.get("instant"),
            total: r.get("total"),
            cree_le: r.get("cree_le"),
        })
        .collect();
        let servis: Option<i32> = sqlx::query_scalar(
            "SELECT servis FROM ent_repas_servi WHERE etablissement_id = $1 AND activite_id = $2 AND jour = $3",
        )
        .bind(etab)
        .bind(activite)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let veille = instantanes
            .iter()
            .find(|i| i.instant == "j_moins_1")
            .map(|i| i64::from(i.total));
        Ok(EffectifJour {
            jour,
            activite_id: activite,
            service,
            total: c.total,
            forfait: c.forfait,
            reserves: c.reserves,
            retires: c.retires,
            paniers_famille: c.paniers_famille,
            en_sortie: c.en_sortie,
            pris: c.pris,
            manquants: c.manquants,
            imprevus: c.imprevus,
            retires_par_cause: c
                .par_cause
                .into_iter()
                .map(|(k, n)| (k.to_string(), n))
                .collect(),
            taux_presence_pct: taux,
            effectif_suggere: taux.map(|t| effectif_corrige(c.total, t)),
            plats,
            ecart_depuis_la_veille: veille.map(|v| i64::from(c.total) - v),
            instantanes,
            servis,
        })
    }

    /// Fige la prévision (RES-181). Rend `false` si l'instantané J-7, J-1 ou J0 existait déjà.
    pub async fn repas_prevision_figer_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        activite: Uuid,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<bool, EntDbError> {
        Self::exiger_restauration(role)?;
        let aujourdhui = domain_eleve::horloge::date_paris(maintenant);
        if jour < aujourdhui {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "on ne fige pas la prévision d'un jour passé",
            ));
        }
        let (_, ouverture) = self.repas_service(etab, activite).await?;
        let c = compter(
            &self
                .repas_eleves_du_jour(etab, activite, jour, ouverture)
                .await?,
        );
        let n = |v: u32| i32::try_from(v).unwrap_or(i32::MAX);
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r = sqlx::query(
            "INSERT INTO ent_repas_prevision (id, etablissement_id, activite_id, jour, instant, total, forfait, reserves,
                                              retires, paniers_famille, fige_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
             ON CONFLICT DO NOTHING",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(activite)
        .bind(jour)
        .bind(InstantPrevision::pour(jour, aujourdhui).as_str())
        .bind(n(c.total))
        .bind(n(c.forfait))
        .bind(n(c.reserves))
        .bind(n(c.retires))
        .bind(n(c.paniers_famille))
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(r.rows_affected() > 0)
    }

    /// Liste de secours du service (RES-173, S-4010) : les élèves au repas dû, à imprimer.
    pub async fn repas_liste_secours_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        activite: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<LigneSecours>, EntDbError> {
        Self::exiger_self(role)?;
        let (_, ouverture) = self.repas_service(etab, activite).await?;
        let l = self
            .repas_eleves_du_jour(etab, activite, jour, ouverture)
            .await?;
        let ids: Vec<Uuid> = l.iter().map(|e| e.eleve_id).collect();
        let caches = self
            .eleves_caches_au_tiers(etab, acteur, role, &ids)
            .await?;
        Ok(l.into_iter()
            .filter(|e| e.statut == StatutDroit::Du && !caches.contains(&e.eleve_id))
            .map(|e| LigneSecours {
                eleve_id: e.eleve_id,
                nom: e.nom,
                prenom: e.prenom,
                classe: e.classe,
            })
            .collect())
    }

    /// Assiettes adaptées et étiquettes (RES-188, R-RS18) : élèves au repas dû qui portent une consigne
    /// alimentaire. Les consignes sont celles **du jour** ; leur lecture est journalisée.
    pub async fn repas_assiettes_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        activite: Uuid,
        jour: NaiveDate,
    ) -> Result<AssiettesAdaptees, EntDbError> {
        Self::exiger_self(role)?;
        let liste = match self
            .consignes_du_jour_repas_for_actor(etab, role, acteur)
            .await?
        {
            Ok(l) => l,
            Err(()) => {
                return Ok(AssiettesAdaptees {
                    sante_active: false,
                    par_consigne: vec![],
                    etiquettes: vec![],
                })
            }
        };
        let (_, ouverture) = self.repas_service(etab, activite).await?;
        let dus: HashSet<Uuid> = self
            .repas_eleves_du_jour(etab, activite, jour, ouverture)
            .await?
            .into_iter()
            .filter(|e| e.statut == StatutDroit::Du)
            .map(|e| e.eleve_id)
            .collect();
        let mut par_consigne: BTreeMap<String, u32> = BTreeMap::new();
        let mut etiquettes = Vec::new();
        for e in liste.into_iter().filter(|e| dus.contains(&e.eleve_id)) {
            let consignes: Vec<String> = e
                .contraintes
                .iter()
                .filter(|c| consigne_alimentaire(&c.code))
                .map(|c| c.libelle.clone())
                .collect();
            if consignes.is_empty() {
                continue;
            }
            for c in &consignes {
                *par_consigne.entry(c.clone()).or_insert(0) += 1;
            }
            etiquettes.push(Etiquette {
                eleve_id: e.eleve_id,
                nom: e.nom,
                prenom: e.prenom,
                classe: e.classe,
                consignes,
            });
        }
        Ok(AssiettesAdaptees {
            sante_active: true,
            par_consigne: par_consigne.into_iter().collect(),
            etiquettes,
        })
    }

    pub async fn repas_prestataire_for_actor(
        &self,
        etab: Uuid,
        role: &str,
    ) -> Result<Option<Prestataire>, EntDbError> {
        Self::exiger_restauration(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Ok(sqlx::query(
            "SELECT raison_sociale, courriel_commande, heure_commande, contrat_sous_traitance_le
               FROM ent_repas_prestataire WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?
        .map(|r| Prestataire {
            raison_sociale: r.get("raison_sociale"),
            courriel_commande: r.get("courriel_commande"),
            heure_commande: r.get("heure_commande"),
            contrat_sous_traitance_le: r.get("contrat_sous_traitance_le"),
        }))
    }

    pub async fn repas_prestataire_poser_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        p: Prestataire,
    ) -> Result<(), EntDbError> {
        Self::exiger_restauration(role)?;
        let nom = p.raison_sociale.trim();
        let courriel = p.courriel_commande.trim();
        if nom.is_empty()
            || nom.chars().count() > 200
            || courriel.len() > 254
            || !courriel.contains('@')
        {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "raison sociale ou adresse de commande invalide",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_repas_prestataire (etablissement_id, raison_sociale, courriel_commande, heure_commande,
                                                contrat_sous_traitance_le)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (etablissement_id) DO UPDATE SET raison_sociale = EXCLUDED.raison_sociale,
                 courriel_commande = EXCLUDED.courriel_commande, heure_commande = EXCLUDED.heure_commande,
                 contrat_sous_traitance_le = EXCLUDED.contrat_sous_traitance_le, modifie_le = now()",
        )
        .bind(etab)
        .bind(nom)
        .bind(courriel)
        .bind(p.heure_commande)
        .bind(p.contrat_sous_traitance_le)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Prépare le texte de la commande (RES-184) : des nombres, aucun nom.
    pub async fn repas_commande_creer_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        activite: Uuid,
        jour: NaiveDate,
        maintenant: DateTime<Utc>,
    ) -> Result<CommandeVue, EntDbError> {
        Self::exiger_restauration(role)?;
        let e = self
            .repas_effectif_for_actor(etab, role, activite, jour, maintenant)
            .await?;
        let assiettes = self
            .repas_assiettes_for_actor(etab, role, acteur, activite, jour)
            .await;
        let mut texte = format!(
            "Commande de repas — {} du {}\nRepas à préparer : {}\nPaniers apportés par les familles (non produits) : {}\n",
            e.service,
            jour.format("%d/%m/%Y"),
            e.total,
            e.paniers_famille
        );
        for p in &e.plats {
            texte.push_str(&format!("- {} : {}\n", p.libelle, p.nombre));
        }
        match assiettes {
            Ok(a) if a.sante_active => {
                for (c, n) in &a.par_consigne {
                    texte.push_str(&format!("Assiettes adaptées, {c} : {n}\n"));
                }
            }
            _ => texte.push_str("Consignes alimentaires : la liste de l'infirmerie fait foi.\n"),
        }
        let total = i32::try_from(e.total).unwrap_or(i32::MAX);
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cree_le: DateTime<Utc> = sqlx::query_scalar(
            "INSERT INTO ent_repas_commande (id, etablissement_id, activite_id, jour, total, texte, creee_par)
             VALUES ($1, $2, $3, $4, $5, $6, $7) RETURNING cree_le",
        )
        .bind(id)
        .bind(etab)
        .bind(activite)
        .bind(jour)
        .bind(total)
        .bind(&texte)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(CommandeVue {
            id,
            activite_id: activite,
            jour,
            total,
            texte,
            cree_le,
            transmise_le: None,
        })
    }

    pub async fn repas_commandes_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Vec<CommandeVue>, EntDbError> {
        Self::exiger_restauration(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Ok(sqlx::query(
            "SELECT id, activite_id, jour, total, texte, cree_le, transmise_le FROM ent_repas_commande
              WHERE etablissement_id = $1 AND jour = $2 ORDER BY cree_le DESC",
        )
        .bind(etab)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| CommandeVue {
            id: r.get("id"),
            activite_id: r.get("activite_id"),
            jour: r.get("jour"),
            total: r.get("total"),
            texte: r.get("texte"),
            cree_le: r.get("cree_le"),
            transmise_le: r.get("transmise_le"),
        })
        .collect())
    }

    pub async fn repas_commande_transmise_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        commande: Uuid,
    ) -> Result<(), EntDbError> {
        Self::exiger_restauration(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_repas_commande SET transmise_le = now(), transmise_par = $3
              WHERE etablissement_id = $1 AND id = $2 AND transmise_le IS NULL",
        )
        .bind(etab)
        .bind(commande)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(EntDbError::Domain(DomainError::NotFound));
        }
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Comptage des repas servis en fin de service (RES-185).
    pub async fn repas_servi_poser_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        acteur: Uuid,
        activite: Uuid,
        jour: NaiveDate,
        servis: i32,
    ) -> Result<(), EntDbError> {
        Self::exiger_self(role)?;
        if !(0..=100_000).contains(&servis) {
            return Err(EntDbError::Refus(
                RefusMetier::Invalide,
                "nombre de repas servis invalide",
            ));
        }
        self.repas_service(etab, activite).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_repas_servi (id, etablissement_id, activite_id, jour, servis, saisi_par)
             VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (etablissement_id, activite_id, jour) DO UPDATE SET servis = EXCLUDED.servis,
                 saisi_par = EXCLUDED.saisi_par, modifie_le = now()",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(activite)
        .bind(jour)
        .bind(servis)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// Historique prévu (veille, à défaut jour même) et servi (RES-191).
    pub async fn repas_prevu_servi_for_actor(
        &self,
        etab: Uuid,
        role: &str,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<PrevuServi>, EntDbError> {
        Self::exiger_self(role)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        Ok(sqlx::query(
            "SELECT s.jour, s.activite_id, s.servis,
                    (SELECT p.total FROM ent_repas_prevision p
                      WHERE p.etablissement_id = s.etablissement_id AND p.activite_id = s.activite_id AND p.jour = s.jour
                        AND p.instant IN ('j_moins_1', 'j0')
                      ORDER BY p.instant DESC LIMIT 1) AS prevu
               FROM ent_repas_servi s
              WHERE s.etablissement_id = $1 AND s.jour BETWEEN $2 AND $3
              ORDER BY s.jour, s.activite_id",
        )
        .bind(etab)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?
        .iter()
        .map(|r| PrevuServi {
            jour: r.get("jour"),
            activite_id: r.get("activite_id"),
            prevu: r.get("prevu"),
            servis: r.get("servis"),
        })
        .collect())
    }
}
