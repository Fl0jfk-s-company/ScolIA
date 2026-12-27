//! Accueil, sorties et sûreté (socle 14) : procédure « élève introuvable ».
//!
//! * **R-AC30** une recherche s'ouvre depuis un appel, le portail ou autre (droit `accueil.alerte` ou `sorties.controler`) ;
//!   une seule ouverte par élève (409) ;
//! * **R-AC31** dernier lieu connu : cours prévu, appel du jour, infirmerie (heure seule, jamais de motif), contrôle au
//!   portail, remise à l'accueil ; contacts : responsables avec autorité parentale puis contacts d'urgence, sans les
//!   personnes visées par une interdiction ; un élève protégé caché au demandeur est introuvable ;
//! * **R-AC32** étapes horodatées à l'heure du serveur, en ajout seul ; les alertes sont **simulées**, rien n'est envoyé ;
//! * **R-AC33** clôture une seule fois, avec une issue et un compte rendu.

use crate::internat_nuit::{conflit, db, refus};
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{DateTime, NaiveDate, NaiveTime, Utc};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_types::recherche_eleve::*;
use uuid::Uuid;

pub const CODES_ETAPES: [&str; 10] = [
    "verifier_appel",
    "appeler_infirmerie",
    "verifier_sorties",
    "chercher_locaux",
    "appeler_eleve",
    "appeler_responsables",
    "prevenir_direction",
    "alerte_simulee",
    "appeler_autorites",
    "autre",
];
/// Étapes de la liste de contrôle (toutes sauf « autre »).
const CONTROLE: usize = 9;
pub const ISSUES_RECHERCHE: [&str; 5] = [
    "retrouve",
    "sortie_autorisee",
    "avec_la_famille",
    "autorites_saisies",
    "fausse_alerte",
];

type Ligne = (
    Uuid,
    Uuid,
    String,
    String,
    DateTime<Utc>,
    Option<DateTime<Utc>>,
    Option<String>,
    Option<String>,
);

const SELECTION: &str =
    "SELECT r.id, r.eleve_id, btrim(COALESCE(e.prenom, '') || ' ' || e.nom), r.origine, \
        r.signale_le, r.cloture_le, r.issue, r.compte_rendu \
   FROM ent_accueil_recherche r \
   JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id \
  WHERE r.etablissement_id = $1";

fn en_dto(l: Ligne) -> RechercheDto {
    RechercheDto {
        id: l.0,
        eleve_id: l.1,
        eleve_label: l.2,
        origine: l.3,
        signale_le: l.4,
        cloture_le: l.5,
        issue: l.6,
        compte_rendu: l.7,
    }
}

impl PgEnt {
    async fn exiger_recherche(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        for action in [Action::AccueilAlerte, Action::SortiesControler] {
            if self
                .a_action_etablissement(etab, actor, role, action)
                .await?
            {
                return Ok(());
            }
        }
        Err(EntDbError::Forbidden)
    }

    async fn ligne_recherche(&self, etab: Uuid, id: Uuid) -> Result<Ligne, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l: Option<Ligne> = sqlx::query_as(&format!("{SELECTION} AND r.id = $2"))
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
        l.ok_or_else(|| DomainError::NotFound.into())
    }

    /// Recherches ouvertes, puis les 20 dernières closes.
    pub async fn recherches_eleves(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
    ) -> Result<Vec<RechercheDto>, EntDbError> {
        self.exiger_recherche(etab, actor, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut lignes: Vec<Ligne> = sqlx::query_as(&format!(
            "{SELECTION} AND r.cloture_le IS NULL ORDER BY r.signale_le DESC"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let closes: Vec<Ligne> = sqlx::query_as(&format!(
            "{SELECTION} AND r.cloture_le IS NOT NULL ORDER BY r.signale_le DESC LIMIT 20"
        ))
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        lignes.extend(closes);
        let ids: Vec<Uuid> = lignes.iter().map(|l| l.1).collect();
        let (_, caches) = self
            .masquer_proteges(etab, actor, role, &ids, "accueil.recherche")
            .await?;
        Ok(lignes
            .into_iter()
            .filter(|l| !caches.contains(&l.1))
            .map(en_dto)
            .collect())
    }

    pub async fn ouvrir_recherche_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        b: &RechercheOuvertureDto,
        maintenant: DateTime<Utc>,
    ) -> Result<RechercheDetailDto, EntDbError> {
        self.exiger_recherche(etab, actor, role).await?;
        if !["appel", "portail", "autre"].contains(&b.origine.as_str()) {
            return Err(refus("origine inconnue (appel, portail ou autre)"));
        }
        self.exiger_eleve_visible(etab, actor, role, b.eleve_id)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Deux signalements simultanés du même élève : le second attend puis voit la recherche ouverte.
        sqlx::query("SELECT pg_advisory_xact_lock(hashtextextended($1, 0))")
            .bind(format!("recherche:{etab}:{}", b.eleve_id))
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let existe: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(b.eleve_id)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        if existe.is_none() {
            return Err(DomainError::NotFound.into());
        }
        let ouverte: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_accueil_recherche \
              WHERE etablissement_id = $1 AND eleve_id = $2 AND cloture_le IS NULL",
        )
        .bind(etab)
        .bind(b.eleve_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ouverte.is_some() {
            return Err(conflit("une recherche est déjà ouverte pour cet élève"));
        }
        let id = Uuid::new_v4();
        sqlx::query(
            "INSERT INTO ent_accueil_recherche (id, etablissement_id, eleve_id, origine, signale_par, signale_le) \
             VALUES ($1,$2,$3,$4,$5,$6)",
        )
        .bind(id)
        .bind(etab)
        .bind(b.eleve_id)
        .bind(&b.origine)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.recherche_detail(etab, actor, role, id).await
    }

    pub async fn recherche_detail(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<RechercheDetailDto, EntDbError> {
        self.exiger_recherche(etab, actor, role).await?;
        let recherche = en_dto(self.ligne_recherche(etab, id).await?);
        let eleve = recherche.eleve_id;
        self.exiger_eleve_visible(etab, actor, role, eleve).await?;
        let maintenant = self.maintenant_etablissement(etab).await?;
        let lieux = self
            .derniers_lieux(etab, eleve, maintenant.date(), maintenant.time())
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let contacts: Vec<(String, String, Option<String>, Option<String>)> = sqlx::query_as(
            "WITH c AS ( \
                SELECT l.id AS lien_id, l.created_at, l.personne_id, l.lien AS relation, 0 AS rang, 0::int AS ordre FROM ent_eleve_lien l \
                 WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.autorite_parentale AND l.suspendu_le IS NULL \
                   AND (l.date_debut IS NULL OR l.date_debut <= $3) AND (l.date_fin IS NULL OR l.date_fin >= $3) \
                   AND l.personne_id IS NOT NULL \
                UNION ALL \
                SELECT NULL::uuid, u.created_at, u.personne_id, u.relation, 1, u.ordre::int FROM ent_eleve_contact_urgence u \
                 WHERE u.etablissement_id = $1 AND u.eleve_id = $2 AND u.statut = 'valide') \
             SELECT btrim(COALESCE(p.prenom, '') || ' ' || p.nom), c.relation, p.telephone, p.telephone_2 \
               FROM c JOIN ent_personne p ON p.etablissement_id = $1 AND p.id = c.personne_id \
              WHERE NOT EXISTS (SELECT 1 FROM ent_eleve_interdiction i \
                     WHERE i.etablissement_id = $1 AND i.eleve_id = $2 AND i.personne_id = c.personne_id \
                       AND i.levee_le IS NULL AND (i.au IS NULL OR i.au >= $3)) \
                AND NOT EXISTS (SELECT 1 FROM ent_lien_interdictions($1, $2, c.lien_id, c.personne_id, c.created_at)) \
              ORDER BY c.rang, c.ordre, p.nom, p.id",
        )
        .bind(etab)
        .bind(eleve)
        .bind(maintenant.date())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Recherche close : plus de raison de montrer les téléphones ni les lieux du jour.
        let (lieux, contacts) = if recherche.cloture_le.is_some() {
            (Vec::new(), Vec::new())
        } else {
            (lieux, contacts)
        };
        let etapes: Vec<(String, String, DateTime<Utc>)> = sqlx::query_as(
            "SELECT code, note, fait_le FROM ent_accueil_recherche_etape \
              WHERE etablissement_id = $1 AND recherche_id = $2 ORDER BY fait_le, cree_le",
        )
        .bind(etab)
        .bind(id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let controle = CODES_ETAPES[..CONTROLE]
            .iter()
            .map(|c| ControleDto {
                code: (*c).to_string(),
                faite: etapes.iter().any(|(e, _, _)| e == c),
            })
            .collect();
        Ok(RechercheDetailDto {
            recherche,
            lieux,
            contacts: contacts
                .into_iter()
                .map(
                    |(nom, relation, telephone, telephone_2)| ContactRechercheDto {
                        nom,
                        relation,
                        telephone,
                        telephone_2,
                    },
                )
                .collect(),
            controle,
            etapes: etapes
                .into_iter()
                .map(|(code, note, fait_le)| EtapeDto {
                    code,
                    note,
                    fait_le,
                })
                .collect(),
        })
    }

    async fn derniers_lieux(
        &self,
        etab: Uuid,
        eleve: Uuid,
        jour: NaiveDate,
        heure: NaiveTime,
    ) -> Result<Vec<LieuConnuDto>, EntDbError> {
        let lieu = |source: &str, heure: String, libelle: String| LieuConnuDto {
            source: source.to_string(),
            heure,
            libelle,
        };
        let mut lieux = Vec::new();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let classe: Option<(Option<String>,)> =
            sqlx::query_as("SELECT classe FROM ent_eleve WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(eleve)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        let appels: Vec<(String, String, String)> = sqlx::query_as(
            "SELECT to_char(a.created_at AT TIME ZONE ent_internat_fuseau($1), 'HH24:MI'), a.classe, l.etat \
               FROM ent_appel a JOIN ent_appel_ligne l ON l.etablissement_id = a.etablissement_id AND l.appel_id = a.id \
              WHERE a.etablissement_id = $1 AND l.eleve_id = $2 AND a.jour = $3 ORDER BY a.created_at DESC",
        )
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let infirmerie: Vec<(String,)> = sqlx::query_as(
            "SELECT to_char(created_at AT TIME ZONE ent_internat_fuseau($1), 'HH24:MI') FROM ent_infirmerie_passage \
              WHERE etablissement_id = $1 AND eleve_id = $2 AND jour = $3 ORDER BY created_at DESC",
        )
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let sorties: Vec<(String, String)> = sqlx::query_as(
            "SELECT to_char(created_at AT TIME ZONE ent_internat_fuseau($1), 'HH24:MI'), verdict FROM ent_sortie_controle \
              WHERE etablissement_id = $1 AND eleve_id = $2 AND jour = $3 ORDER BY created_at DESC",
        )
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let remises: Vec<(String,)> = sqlx::query_as(
            "SELECT to_char(a AT TIME ZONE ent_internat_fuseau($1), 'HH24:MI') FROM ent_accueil_remise \
              WHERE etablissement_id = $1 AND eleve_id = $2 AND jour = $3 AND issue = 'remis' ORDER BY a DESC",
        )
        .bind(etab)
        .bind(eleve)
        .bind(jour)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        for (h,) in remises {
            lieux.push(lieu(
                "remise",
                h,
                "Remis à une personne autorisée à l'accueil".into(),
            ));
        }
        for (h, verdict) in sorties {
            let t = if verdict == "autorisee" {
                "Sortie autorisée au portail"
            } else {
                "Sortie refusée au portail"
            };
            lieux.push(lieu("sortie", h, t.into()));
        }
        for (h,) in infirmerie {
            lieux.push(lieu("infirmerie", h, "Passage à l'infirmerie".into()));
        }
        for (h, classe, etat) in appels {
            let t = match etat.as_str() {
                "present" => "présent",
                "retard" => "en retard",
                _ => "absent",
            };
            lieux.push(lieu("appel", h, format!("Appel {classe} : {t}")));
        }
        // Tri du plus récent au plus ancien ; le cours prévu maintenant vient en tête.
        lieux.sort_by(|a, b| b.heure.cmp(&a.heure));
        if let Some((Some(classe),)) = classe {
            let cours = self.edt.list_pour_jour(etab, jour).await?;
            if let Some(c) = cours
                .iter()
                .find(|c| c.classe == classe && c.heure_debut <= heure && heure < c.heure_fin)
            {
                let salle = c
                    .salle
                    .as_deref()
                    .map(|s| format!(", salle {s}"))
                    .unwrap_or_default();
                lieux.insert(
                    0,
                    lieu(
                        "emploi_du_temps",
                        c.heure_debut.format("%H:%M").to_string(),
                        format!("Cours prévu maintenant : {}{salle}", c.matiere_libelle),
                    ),
                );
            }
        }
        Ok(lieux)
    }

    pub async fn noter_etape_recherche_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &EtapeSaisieDto,
        maintenant: DateTime<Utc>,
    ) -> Result<RechercheDetailDto, EntDbError> {
        self.exiger_recherche(etab, actor, role).await?;
        if !CODES_ETAPES.contains(&b.code.as_str()) {
            return Err(refus("étape inconnue"));
        }
        let note = b.note.trim();
        if note.chars().count() > 500 {
            return Err(refus("note trop longue (500 caractères au plus)"));
        }
        let l = self.ligne_recherche(etab, id).await?;
        self.exiger_eleve_visible(etab, actor, role, l.1).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ouverte: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_accueil_recherche \
              WHERE etablissement_id = $1 AND id = $2 AND cloture_le IS NULL FOR UPDATE",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if ouverte.is_none() {
            return Err(conflit("recherche déjà close"));
        }
        sqlx::query(
            "INSERT INTO ent_accueil_recherche_etape (id, etablissement_id, recherche_id, code, note, fait_par, fait_le) \
             VALUES ($1,$2,$3,$4,$5,$6,$7)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(id)
        .bind(&b.code)
        .bind(note)
        .bind(actor)
        .bind(maintenant)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        self.recherche_detail(etab, actor, role, id).await
    }

    pub async fn clore_recherche_a(
        &self,
        etab: Uuid,
        actor: Uuid,
        role: &str,
        id: Uuid,
        b: &ClotureRechercheDto,
        maintenant: DateTime<Utc>,
    ) -> Result<RechercheDetailDto, EntDbError> {
        self.exiger_recherche(etab, actor, role).await?;
        if !ISSUES_RECHERCHE.contains(&b.issue.as_str()) {
            return Err(refus("issue inconnue"));
        }
        let cr = b.compte_rendu.trim();
        if cr.is_empty() || cr.chars().count() > 1000 {
            return Err(refus("compte rendu obligatoire (1000 caractères au plus)"));
        }
        let l = self.ligne_recherche(etab, id).await?;
        self.exiger_eleve_visible(etab, actor, role, l.1).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let n = sqlx::query(
            "UPDATE ent_accueil_recherche SET cloture_le = $3, cloture_par = $4, issue = $5, compte_rendu = $6 \
              WHERE etablissement_id = $1 AND id = $2 AND cloture_le IS NULL",
        )
        .bind(etab)
        .bind(id)
        .bind(maintenant)
        .bind(actor)
        .bind(&b.issue)
        .bind(cr)
        .execute(&mut *tx)
        .await
        .map_err(db)?
        .rows_affected();
        if n == 0 {
            return Err(conflit("recherche déjà close"));
        }
        tx.commit().await.map_err(db)?;
        self.recherche_detail(etab, actor, role, id).await
    }
}
