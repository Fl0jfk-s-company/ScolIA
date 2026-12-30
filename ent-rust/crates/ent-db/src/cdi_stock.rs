//! Socle 45 (CDI), lot BIB5 (première tranche) : récolement, propositions de désherbage, registre d'inventaire et import
//! du catalogue (`45_CDI.md` §9, CDI-136 à CDI-143). Aucun statut ne change sans décision (R-CDI12).

use std::collections::HashSet;

use chrono::NaiveDate;
use domain_eleve::{
    code_barres_saisi_admis, normaliser_texte, refus_transition_statut, StatutExemplaire,
};
use ent_auth::Action;
use ent_types::cdi_stock::*;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::cdi::{
    journaliser_exemplaire, valider_notice, AuteurSaisi, CreerAutorite, CreerExemplaires,
    NoticeSaisie, NoticeValide,
};
use crate::ref_commun::db;
use crate::sante_s1::{introuvable, refus, texte_ligne};
use crate::service::{EntDbError, PgEnt, RefusMetier};
use crate::tenant_tx::TenantTx;

/// Au-delà, on découpe le fichier : un import reste un geste relu.
pub const LIGNES_IMPORT_MAX: usize = 2000;

fn conflit(m: &'static str) -> EntDbError {
    refus(RefusMetier::Conflit, m)
}

async fn campagnes_tx(
    c: &mut PgConnection,
    etab: Uuid,
    id: Option<Uuid>,
) -> Result<Vec<RecolementCdiDto>, EntDbError> {
    let l = sqlx::query(
        "SELECT r.id, r.libelle, r.localisation_id, (r.ouvert_le AT TIME ZONE 'Europe/Paris')::date,
                (r.clos_le AT TIME ZONE 'Europe/Paris')::date,
                (SELECT count(*) FROM ent_cdi_recolement_scan s WHERE s.etablissement_id = r.etablissement_id AND s.recolement_id = r.id)
           FROM ent_cdi_recolement r
          WHERE r.etablissement_id = $1 AND ($2::uuid IS NULL OR r.id = $2)
          ORDER BY r.ouvert_le DESC LIMIT 50",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(c)
    .await
    .map_err(db)?;
    Ok(l.iter()
        .map(|r| RecolementCdiDto {
            id: r.get(0),
            libelle: r.get(1),
            localisation_id: r.get(2),
            ouvert_le: r.get(3),
            clos_le: r.get(4),
            scannes: r.get(5),
        })
        .collect())
}

fn ligne(r: &sqlx::postgres::PgRow) -> LigneRecolementCdi {
    LigneRecolementCdi {
        exemplaire_id: r.get(0),
        code_barres: r.get(1),
        titre: r.get(2),
    }
}

/// Exemplaires qu'on s'attend à trouver en rayon : ni prêtés, ni perdus, ni retirés.
const ATTENDUS: &str = "FROM ent_exemplaire e JOIN ent_cdi_notice n ON n.etablissement_id = e.etablissement_id AND n.id = e.notice_id
  WHERE e.etablissement_id = $1 AND e.domaine = 'cdi' AND e.statut IN ('disponible', 'exclu_pret', 'reserve')
    AND ($3::uuid IS NULL OR e.localisation_id = $3)
    AND NOT EXISTS (SELECT 1 FROM ent_manuel_remise m WHERE m.etablissement_id = e.etablissement_id AND m.exemplaire_id = e.id AND m.rendu_le IS NULL)
    AND e.cree_le <= COALESCE((SELECT clos_le FROM ent_cdi_recolement r WHERE r.etablissement_id = $1 AND r.id = $2), now())";

const SCANNE: &str = "EXISTS (SELECT 1 FROM ent_cdi_recolement_scan s WHERE s.etablissement_id = e.etablissement_id AND s.recolement_id = $2 AND s.code_barres = e.code_barres)";

/// Verrouille la campagne : un scan tardif n'entre pas pendant qu'on la clôt, et l'inverse.
async fn verrouiller_tx(
    c: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
) -> Result<RecolementCdiDto, EntDbError> {
    sqlx::query(
        "SELECT 1 FROM ent_cdi_recolement WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
    )
    .bind(etab)
    .bind(id)
    .execute(&mut *c)
    .await
    .map_err(db)?;
    campagnes_tx(c, etab, Some(id))
        .await?
        .pop()
        .ok_or_else(introuvable)
}

async fn bilan_tx(
    c: &mut PgConnection,
    etab: Uuid,
    r: &RecolementCdiDto,
) -> Result<BilanRecolementCdi, EntDbError> {
    let attendus: i64 = sqlx::query_scalar(&format!("SELECT count(*) {ATTENDUS}"))
        .bind(etab)
        .bind(r.id)
        .bind(r.localisation_id)
        .fetch_one(&mut *c)
        .await
        .map_err(db)?;
    let manquants_total: i64 =
        sqlx::query_scalar(&format!("SELECT count(*) {ATTENDUS} AND NOT {SCANNE}"))
            .bind(etab)
            .bind(r.id)
            .bind(r.localisation_id)
            .fetch_one(&mut *c)
            .await
            .map_err(db)?;
    let manquants = sqlx::query(&format!("SELECT e.id, e.code_barres, n.titre {ATTENDUS} AND NOT {SCANNE} ORDER BY n.titre, e.code_barres LIMIT 1000"))
        .bind(etab)
        .bind(r.id)
        .bind(r.localisation_id)
        .fetch_all(&mut *c)
        .await
        .map_err(db)?;
    let scannes = "FROM ent_exemplaire e JOIN ent_cdi_notice n ON n.etablissement_id = e.etablissement_id AND n.id = e.notice_id
          WHERE e.etablissement_id = $1 AND EXISTS (SELECT 1 FROM ent_cdi_recolement_scan s WHERE s.etablissement_id = e.etablissement_id AND s.recolement_id = $2 AND s.code_barres = e.code_barres)";
    let pretes = sqlx::query(&format!(
        "SELECT e.id, e.code_barres, n.titre {scannes} AND e.statut = 'en_pret' ORDER BY n.titre"
    ))
    .bind(etab)
    .bind(r.id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let mal = sqlx::query(&format!(
        "SELECT e.id, e.code_barres, n.titre {scannes} AND $3::uuid IS NOT NULL AND e.localisation_id <> $3 ORDER BY n.titre"
    ))
    .bind(etab)
    .bind(r.id)
    .bind(r.localisation_id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    let inconnus: Vec<String> = sqlx::query_scalar(
        "SELECT s.code_barres FROM ent_cdi_recolement_scan s
          WHERE s.etablissement_id = $1 AND s.recolement_id = $2
            AND NOT EXISTS (SELECT 1 FROM ent_exemplaire e WHERE e.etablissement_id = s.etablissement_id AND e.code_barres = s.code_barres)
          ORDER BY s.code_barres",
    )
    .bind(etab)
    .bind(r.id)
    .fetch_all(&mut *c)
    .await
    .map_err(db)?;
    Ok(BilanRecolementCdi {
        attendus,
        scannes: r.scannes,
        manquants_total,
        manquants: manquants.iter().map(ligne).collect(),
        en_pret_mais_presents: pretes.iter().map(ligne).collect(),
        mal_ranges: mal.iter().map(ligne).collect(),
        inconnus,
    })
}

/// Découpe une ligne CSV à point-virgule (guillemets doublés admis).
fn champs(l: &str) -> Vec<String> {
    let mut v = vec![String::new()];
    let mut entre = false;
    let mut it = l.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if entre && it.peek() == Some(&'"') => {
                it.next();
                v.last_mut().expect("au moins un champ").push('"');
            }
            '"' => entre = !entre,
            ';' if !entre => v.push(String::new()),
            _ => v.last_mut().expect("au moins un champ").push(c),
        }
    }
    v.into_iter().map(|s| s.trim().to_string()).collect()
}

struct LigneImport {
    titre: String,
    auteur: Option<String>,
    isbn: Option<String>,
    nature: String,
    nombre: i32,
    cote: Option<String>,
}

fn lire_ligne(l: &str) -> Result<LigneImport, String> {
    let c = champs(l);
    let opt = |i: usize| c.get(i).filter(|s| !s.is_empty()).cloned();
    let titre = opt(0).ok_or("titre absent")?;
    let nombre = match opt(4) {
        None => 1,
        Some(n) => n
            .parse::<i32>()
            .ok()
            .filter(|n| (0..=200).contains(n))
            .ok_or("nombre d'exemplaires invalide")?,
    };
    Ok(LigneImport {
        titre,
        auteur: opt(1),
        isbn: opt(2),
        nature: opt(3).unwrap_or_else(|| "livre".into()).to_lowercase(),
        nombre,
        cote: opt(5),
    })
}

/// Des exemplaires à créer pour une fiche importée ; sans code, le compteur de l'établissement le donne.
pub(crate) struct LotImport {
    pub(crate) nombre: i32,
    pub(crate) code_barres: Option<String>,
    pub(crate) cote: Option<String>,
}

/// Un document lu dans un fichier d'import, quel que soit son format.
pub(crate) struct FicheImport {
    pub(crate) saisie: NoticeSaisie,
    /// Nom, prénom, rôle ; le premier est l'auteur principal.
    pub(crate) auteurs: Vec<(String, Option<String>, &'static str)>,
    pub(crate) lots: Vec<LotImport>,
}

/// Ce qu'un fichier a déjà annoncé, pour voir les doublons internes dès l'aperçu.
#[derive(Default)]
pub(crate) struct VusImport {
    documents: HashSet<String>,
    codes: HashSet<String>,
}

fn notice_importee(l: &LigneImport) -> NoticeSaisie {
    NoticeSaisie {
        nature: l.nature.clone(),
        titre: l.titre.clone(),
        sous_titre: None,
        serie_id: None,
        rang_serie: None,
        editeur: None,
        collection: None,
        annee: None,
        isbn: l.isbn.clone(),
        issn: None,
        langue: None,
        pages: None,
        niveau: None,
        genre_code: None,
        resume: None,
        cote: l.cote.clone(),
        adaptation: None,
        avertissement: None,
        lien_ressource: None,
        origine: None,
        date_parution: None,
        auteurs: vec![],
        sujets: vec![],
        confirmer_doublon: false,
        version: None,
    }
}

impl PgEnt {
    async fn cdi_stock_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        action: Action,
    ) -> Result<(), EntDbError> {
        self.pret_exiger(etab, acteur, role, action).await
    }

    /// Le même doublon que `cdi_notice_creer_for_actor` : ISBN connu, ou à défaut même titre, nature et premier auteur.
    async fn cdi_import_doublon(
        &self,
        etab: Uuid,
        v: &NoticeValide,
        auteur: Option<&str>,
    ) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let connu: bool = sqlx::query_scalar(
            "SELECT EXISTS (SELECT 1 FROM ent_cdi_notice n
                WHERE n.etablissement_id = $1 AND n.etat = 'active'
                  AND CASE WHEN $2::text IS NOT NULL THEN n.isbn13 = $2
                      ELSE n.titre_normalise = $3 AND n.nature_code = $4 AND n.rang_serie IS NULL
                           AND (SELECT x.nom_normalise FROM ent_cdi_notice_auteur a
                                  JOIN ent_cdi_autorite x ON x.etablissement_id = a.etablissement_id AND x.id = a.autorite_id
                                 WHERE a.etablissement_id = n.etablissement_id AND a.notice_id = n.id ORDER BY a.ordre LIMIT 1)
                               IS NOT DISTINCT FROM $5::text END)",
        )
        .bind(etab)
        .bind(&v.isbn13)
        .bind(&v.titre_normalise)
        .bind(v.nature.code())
        .bind(auteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(connu)
    }

    pub async fn cdi_recolements_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<RecolementCdiDto>, EntDbError> {
        self.cdi_stock_exiger(etab, acteur, role, Action::CdiExemplaires)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = campagnes_tx(&mut tx, etab, None).await?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn cdi_recolement_ouvrir_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        n: NouveauRecolementCdi,
    ) -> Result<RecolementCdiDto, EntDbError> {
        self.cdi_stock_exiger(etab, acteur, role, Action::CdiExemplaires)
            .await?;
        let libelle = n.libelle.trim();
        if libelle.is_empty() || libelle.chars().count() > 120 {
            return Err(conflit(
                "donnez un nom à la campagne (120 caractères au plus)",
            ));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if let Some(l) = n.localisation_id {
            let connue: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_cdi_localisation WHERE etablissement_id = $1 AND id = $2)")
                .bind(etab)
                .bind(l)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            if !connue {
                return Err(introuvable());
            }
        }
        let id = Uuid::new_v4();
        sqlx::query("INSERT INTO ent_cdi_recolement (id, etablissement_id, libelle, localisation_id, ouvert_par) VALUES ($1,$2,$3,$4,$5)")
            .bind(id)
            .bind(etab)
            .bind(libelle)
            .bind(n.localisation_id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = campagnes_tx(&mut tx, etab, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Un code déjà scanné n'est compté qu'une fois.
    pub async fn cdi_recolement_scanner_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        code: &str,
    ) -> Result<RecolementCdiDto, EntDbError> {
        self.cdi_stock_exiger(etab, acteur, role, Action::CdiExemplaires)
            .await?;
        let code = code.trim();
        if code.is_empty() || code.chars().count() > 40 {
            return Err(conflit("code-barres invalide"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let campagne = verrouiller_tx(&mut tx, etab, id).await?;
        if campagne.clos_le.is_some() {
            return Err(conflit("cette campagne est close"));
        }
        sqlx::query("INSERT INTO ent_cdi_recolement_scan (etablissement_id, recolement_id, code_barres, scanne_par) VALUES ($1,$2,$3,$4) ON CONFLICT DO NOTHING")
            .bind(etab)
            .bind(id)
            .bind(code)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        let v = campagnes_tx(&mut tx, etab, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    pub async fn cdi_recolement_bilan_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<BilanRecolementCdi, EntDbError> {
        self.cdi_stock_exiger(etab, acteur, role, Action::CdiExemplaires)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let campagne = campagnes_tx(&mut tx, etab, Some(id))
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        let b = bilan_tx(&mut tx, etab, &campagne).await?;
        tx.commit().await.map_err(db)?;
        Ok(b)
    }

    /// CDI-139 : clôt la campagne. Seuls les manquants choisis sont déclarés perdus.
    pub async fn cdi_recolement_clore_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
        c: CloreRecolementCdi,
    ) -> Result<(), EntDbError> {
        self.cdi_stock_exiger(etab, acteur, role, Action::CdiExemplaires)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let campagne = verrouiller_tx(&mut tx, etab, id).await?;
        if campagne.clos_le.is_some() {
            return Err(conflit("cette campagne est déjà close"));
        }
        let manquants: Vec<Uuid> = bilan_tx(&mut tx, etab, &campagne)
            .await?
            .manquants
            .iter()
            .map(|m| m.exemplaire_id)
            .collect();
        if c.perdus.iter().any(|p| !manquants.contains(p)) {
            return Err(conflit(
                "un exemplaire choisi n'est plus manquant : relisez le bilan",
            ));
        }
        for e in &c.perdus {
            let av: String = sqlx::query_scalar("SELECT statut FROM ent_exemplaire WHERE etablissement_id = $1 AND id = $2 FOR UPDATE")
                .bind(etab)
                .bind(e)
                .fetch_one(&mut *tx)
                .await
                .map_err(db)?;
            // Mêmes règles qu'à la main : un exemplaire prêté ou réservé entre-temps ne devient pas « perdu » d'ici.
            let de =
                StatutExemplaire::parse(&av).ok_or_else(|| conflit("statut actuel inconnu"))?;
            if let Some(m) = refus_transition_statut(de, StatutExemplaire::Perdu) {
                return Err(conflit(m));
            }
            sqlx::query("UPDATE ent_exemplaire SET statut = 'perdu', version = version + 1, modifie_le = now(), modifie_par = $3 WHERE etablissement_id = $1 AND id = $2")
                .bind(etab)
                .bind(e)
                .bind(acteur)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
            journaliser_exemplaire(
                &mut tx,
                etab,
                *e,
                "statut",
                Some(&av),
                Some("perdu"),
                acteur,
                Some("récolement"),
            )
            .await?;
        }
        sqlx::query("UPDATE ent_cdi_recolement SET clos_le = now(), clos_par = $3 WHERE etablissement_id = $1 AND id = $2")
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(())
    }

    /// CDI-140 : documents anciens et non empruntés depuis longtemps. Une proposition : rien n'est retiré ici.
    pub async fn cdi_desherbage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annees: i32,
    ) -> Result<Vec<PropositionDesherbageCdi>, EntDbError> {
        self.cdi_stock_exiger(etab, acteur, role, Action::CdiExemplaires)
            .await?;
        if !(1..=50).contains(&annees) {
            return Err(conflit("nombre d'années entre 1 et 50"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query(
            "SELECT e.id, e.code_barres, n.titre, e.acquis_le, d.dernier, e.etat
               FROM ent_exemplaire e
               JOIN ent_cdi_notice n ON n.etablissement_id = e.etablissement_id AND n.id = e.notice_id
               LEFT JOIN LATERAL (SELECT max((p.ouvert_le AT TIME ZONE 'Europe/Paris')::date) AS dernier FROM ent_pret p
                                   WHERE p.etablissement_id = e.etablissement_id AND p.exemplaire_id = e.id) d ON true
              WHERE e.etablissement_id = $1 AND e.domaine = 'cdi' AND e.statut IN ('disponible', 'exclu_pret')
                AND COALESCE(e.acquis_le, (e.cree_le AT TIME ZONE 'Europe/Paris')::date) < (now() - make_interval(years => $2))::date
                AND (d.dernier IS NULL OR d.dernier < (now() - make_interval(years => $2))::date)
              ORDER BY d.dernier NULLS FIRST, e.acquis_le NULLS FIRST, n.titre LIMIT 500",
        )
        .bind(etab)
        .bind(annees)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(l.iter()
            .map(|r| PropositionDesherbageCdi {
                exemplaire_id: r.get(0),
                code_barres: r.get(1),
                titre: r.get(2),
                acquis_le: r.get(3),
                dernier_pret: r.get(4),
                etat: r.get(5),
            })
            .collect())
    }

    /// CDI-142 : entrées et sorties d'inventaire d'une année civile, avec la valeur d'acquisition.
    pub async fn cdi_inventaire_csv_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: i32,
    ) -> Result<String, EntDbError> {
        self.cdi_stock_exiger(etab, acteur, role, Action::CdiExemplaires)
            .await?;
        if !(2000..=2100).contains(&annee) {
            return Err(conflit("année invalide"));
        }
        let debut =
            NaiveDate::from_ymd_opt(annee, 1, 1).ok_or_else(|| conflit("année invalide"))?;
        let fin =
            NaiveDate::from_ymd_opt(annee, 12, 31).ok_or_else(|| conflit("année invalide"))?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query(
            "SELECT m.mouvement, m.le, e.code_barres, n.titre, e.acquisition_mode, e.prix_centimes, e.retrait_devenir
               FROM ent_exemplaire e
               JOIN ent_cdi_notice n ON n.etablissement_id = e.etablissement_id AND n.id = e.notice_id
               CROSS JOIN LATERAL (VALUES
                    ('entree', COALESCE(e.acquis_le, (e.cree_le AT TIME ZONE 'Europe/Paris')::date)),
                    ('sortie', (e.retire_le AT TIME ZONE 'Europe/Paris')::date)) AS m(mouvement, le)
              WHERE e.etablissement_id = $1 AND e.domaine = 'cdi' AND m.le BETWEEN $2 AND $3
              ORDER BY m.le, m.mouvement, e.code_barres",
        )
        .bind(etab)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let cellule = |s: &str| {
            // Un tableur ne doit pas lire un titre comme une formule.
            let s = if s.starts_with(['=', '+', '-', '@']) {
                format!("'{s}")
            } else {
                s.to_string()
            };
            format!("\"{}\"", s.replace('"', "\"\""))
        };
        let mut sortie =
            String::from("\u{feff}mouvement;date;code;titre;mode;valeur_eur;devenir\n");
        for r in &l {
            let prix: Option<i64> = r.get(5);
            let valeur = prix.map_or(String::new(), |p| format!("{},{:02}", p / 100, p % 100));
            let mode: Option<String> = r.get(4);
            let devenir: Option<String> = r.get(6);
            sortie.push_str(&format!(
                "{};{};{};{};{};{};{}\n",
                r.get::<String, _>(0),
                r.get::<NaiveDate, _>(1),
                cellule(&r.get::<String, _>(2)),
                cellule(&r.get::<String, _>(3)),
                mode.unwrap_or_default(),
                valeur,
                if r.get::<String, _>(0) == "sortie" {
                    devenir.unwrap_or_default()
                } else {
                    String::new()
                }
            ));
        }
        Ok(sortie)
    }

    /// CDI-130 : le catalogue en CSV, **aux colonnes de l'import** (réversibilité), sans aucune donnée d'emprunteur.
    /// Une ligne par notice active ; `nombre` compte ses exemplaires non retirés.
    pub async fn cdi_catalogue_csv_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<String, EntDbError> {
        self.cdi_stock_exiger(etab, acteur, role, Action::CdiCataloguer)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let l = sqlx::query(
            "SELECT n.titre,
                    COALESCE((SELECT string_agg(trim(concat_ws(' ', au.prenom, au.nom)), ', ' ORDER BY a.ordre)
                                FROM ent_cdi_notice_auteur a
                                JOIN ent_cdi_autorite au ON au.etablissement_id = a.etablissement_id AND au.id = a.autorite_id
                               WHERE a.etablissement_id = n.etablissement_id AND a.notice_id = n.id AND a.role_code = 'auteur'), ''),
                    COALESCE(n.isbn13, ''), n.nature_code,
                    (SELECT count(*) FROM ent_exemplaire e
                      WHERE e.etablissement_id = n.etablissement_id AND e.notice_id = n.id AND e.retire_le IS NULL),
                    COALESCE(n.cote, '')
               FROM ent_cdi_notice n
              WHERE n.etablissement_id = $1 AND n.etat = 'active'
              ORDER BY n.titre_normalise, n.id",
        )
        .bind(etab)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        // Guillemets doublés : l'import relit points-virgules et guillemets ; `cellule_csv` neutralise les formules.
        let cellule = |s: String| crate::assiduite_as9b::cellule_csv(&s);
        let mut sortie = String::from("\u{feff}titre;auteur;isbn;nature;nombre;cote\n");
        for r in &l {
            sortie.push_str(&format!(
                "{};{};{};{};{};{}\n",
                cellule(r.get(0)),
                cellule(r.get(1)),
                r.get::<String, _>(2),
                r.get::<String, _>(3),
                r.get::<i64, _>(4),
                cellule(r.get(5)),
            ));
        }
        Ok(sortie)
    }

    /// Import d'un catalogue en CSV. Chaque ligne passe par les mêmes contrôles que la saisie à la main ; un doublon
    /// probable ou une ligne invalide est écarté et dit, jamais forcé.
    pub async fn cdi_importer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        i: ImportCatalogueCdi,
    ) -> Result<ResultatImportCdi, EntDbError> {
        self.cdi_stock_exiger(etab, acteur, role, Action::CdiCataloguer)
            .await?;
        self.cdi_stock_exiger(etab, acteur, role, Action::CdiExemplaires)
            .await?;
        // Sans en-tête, le premier document serait perdu sans un mot ; avec un autre séparateur, tout irait dans le titre.
        let entete = i
            .csv
            .lines()
            .next()
            .map(|l| champs(l.trim_start_matches('\u{feff}')))
            .unwrap_or_default();
        if entete.len() < 2 || !entete[0].eq_ignore_ascii_case("titre") {
            return Err(conflit("la première ligne doit être l'en-tête : titre;auteur;isbn;nature;nombre;cote (séparés par des points-virgules)"));
        }
        let lignes: Vec<&str> = i
            .csv
            .lines()
            .skip(1)
            .filter(|l| !l.trim().is_empty())
            .collect();
        if lignes.is_empty() {
            return Err(conflit(
                "le fichier ne contient aucune ligne après l'en-tête",
            ));
        }
        if lignes.len() > LIGNES_IMPORT_MAX {
            return Err(conflit("plus de 2000 lignes : découpez le fichier"));
        }
        let mut r = ResultatImportCdi {
            notices: 0,
            exemplaires: 0,
            erreurs: Vec::new(),
        };
        let mut vus = VusImport::default();
        for (n, brute) in lignes.iter().enumerate() {
            let ou = format!("ligne {}", n + 2);
            let l = match lire_ligne(brute) {
                Ok(l) => l,
                Err(m) => {
                    r.erreurs.push(format!("{ou} : {m}"));
                    continue;
                }
            };
            let saisie = notice_importee(&l);
            let fiche = FicheImport {
                saisie,
                auteurs: l.auteur.map(|a| (a, None, "auteur")).into_iter().collect(),
                lots: if l.nombre > 0 {
                    vec![LotImport {
                        nombre: l.nombre,
                        code_barres: None,
                        cote: l.cote,
                    }]
                } else {
                    Vec::new()
                },
            };
            self.cdi_importer_fiche(
                etab,
                acteur,
                role,
                i.localisation_id,
                i.apercu,
                &ou,
                fiche,
                &mut vus,
                &mut r,
            )
            .await?;
        }
        Ok(r)
    }

    /// Le tronc commun des imports : mêmes contrôles que la saisie à la main ; ce qui est écarté est dit, jamais forcé.
    #[allow(clippy::too_many_arguments)]
    pub(crate) async fn cdi_importer_fiche(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        localisation_id: Uuid,
        apercu: bool,
        ou: &str,
        fiche: FicheImport,
        vus: &mut VusImport,
        r: &mut ResultatImportCdi,
    ) -> Result<(), EntDbError> {
        let FicheImport {
            mut saisie,
            auteurs,
            lots,
        } = fiche;
        if auteurs.iter().any(|(nom, prenom, _)| {
            !texte_ligne(nom, 1, 200) || prenom.as_deref().is_some_and(|p| !texte_ligne(p, 1, 200))
        }) {
            r.erreurs.push(format!(
                "{ou} : nom de l'auteur trop long (200 caractères au plus)"
            ));
            return Ok(());
        }
        // Contrôlée avant de créer l'auteur, et de la même façon à l'aperçu : une ligne refusée ne laisse rien.
        let valide = match valider_notice(&saisie) {
            Ok(v) => v,
            Err(e) => {
                r.erreurs.push(format!("{ou} : {e}"));
                return Ok(());
            }
        };
        if apercu {
            let auteur = auteurs.first().map(|(nom, prenom, _)| {
                normaliser_texte(&format!("{nom} {}", prenom.as_deref().unwrap_or("")))
            });
            let cle = valide.isbn13.clone().unwrap_or_else(|| {
                format!(
                    "{}|{}|{auteur:?}",
                    valide.titre_normalise,
                    valide.nature.code()
                )
            });
            if !vus.documents.insert(cle)
                || self
                    .cdi_import_doublon(etab, &valide, auteur.as_deref())
                    .await?
            {
                r.erreurs.push(format!("{ou} : document déjà au catalogue ou plus haut dans le fichier, ajoutez plutôt un exemplaire"));
                return Ok(());
            }
            r.notices += 1;
            for lot in &lots {
                match &lot.code_barres {
                    None => r.exemplaires += i64::from(lot.nombre),
                    Some(code) if !code_barres_saisi_admis(code) => r
                        .erreurs
                        .push(format!("{ou} : code-barres « {code} » refusé")),
                    Some(code) => {
                        if !vus.codes.insert(code.clone())
                            || self.cdi_import_code_pris(etab, code).await?
                        {
                            r.erreurs
                                .push(format!("{ou} : le code-barres « {code} » est déjà pris"));
                        } else {
                            r.exemplaires += i64::from(lot.nombre);
                        }
                    }
                }
            }
            return Ok(());
        }
        for (nom, prenom, role_auteur) in auteurs {
            match self
                .cdi_autorite_creer_for_actor(etab, acteur, role, CreerAutorite { nom, prenom })
                .await
            {
                Ok(x) => {
                    if !saisie
                        .auteurs
                        .iter()
                        .any(|a| a.autorite_id == x.id && a.role == role_auteur)
                    {
                        saisie.auteurs.push(AuteurSaisi {
                            autorite_id: x.id,
                            role: role_auteur.into(),
                        });
                    }
                }
                Err(e @ (EntDbError::Refus(..) | EntDbError::Domain(_))) => {
                    r.erreurs.push(format!("{ou} : auteur refusé ({e})"));
                    return Ok(());
                }
                Err(e) => return Err(e),
            }
        }
        let notice = match self
            .cdi_notice_creer_for_actor(etab, acteur, role, saisie)
            .await
        {
            Ok(v) => v,
            Err(e @ (EntDbError::Refus(..) | EntDbError::Domain(_))) => {
                r.erreurs.push(format!("{ou} : {e}"));
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        r.notices += 1;
        for lot in lots {
            let ex = CreerExemplaires {
                notice_id: notice.id,
                nombre: lot.nombre,
                localisation_id,
                etat: None,
                acquisition_mode: None,
                acquis_le: None,
                prix_centimes: None,
                cote: lot.cote,
                code_barres: lot.code_barres,
            };
            match self
                .cdi_exemplaires_creer_for_actor(etab, acteur, role, ex)
                .await
            {
                Ok(v) => r.exemplaires += v.len() as i64,
                Err(e @ (EntDbError::Refus(..) | EntDbError::Domain(_))) => r
                    .erreurs
                    .push(format!("{ou} : exemplaires non créés ({e})")),
                Err(e) => return Err(e),
            }
        }
        Ok(())
    }

    async fn cdi_import_code_pris(&self, etab: Uuid, code: &str) -> Result<bool, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let pris: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_exemplaire WHERE etablissement_id = $1 AND code_barres = $2)")
            .bind(etab)
            .bind(code)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(pris)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn une_ligne_csv_garde_les_points_virgules_entre_guillemets() {
        assert_eq!(
            champs(r#""Un ; titre";Hugo;"""x""" "#),
            ["Un ; titre", "Hugo", "\"x\""]
        );
        assert!(lire_ligne(";Hugo").is_err());
        assert_eq!(lire_ligne("Titre;;;;3").unwrap().nombre, 3);
        assert!(lire_ligne("Titre;;;;abc").is_err());
    }
}
