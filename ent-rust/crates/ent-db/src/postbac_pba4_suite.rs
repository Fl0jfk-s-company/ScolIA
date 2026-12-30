//! Socle 51, lot PBA4, suite : liste à transmettre à l'université (PBA-133), attestation descriptive de CPGE (PBA-142),
//! résultats de concours déclarés (PBA-143) et plannings de colles imprimables (PBA-268).
//!
//! * Coordination : droit `postbac.cpge` ; un colleur (`cpge.colles`) n'imprime que **son** planning ; l'étudiant connecté
//!   (compte lié à sa fiche) lit et déclare **ses** données, sans droit de catalogue.
//! * La transmission est un geste humain : aperçu (empreinte de la liste) puis confirmation ; rien n'est envoyé par l'ENT.
//! * Attestation figée à la délivrance ; concours en versions ajoutées. Aucune date lue sur l'horloge : `jour` est un paramètre.

use crate::assiduite_as9b::cellule_csv;
use crate::internat_nuit::{conflit, db, refus};
use crate::personnels::agent_du_user_tx;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use chrono::{Datelike, NaiveDate};
use domain_eleve::DomainError;
use ent_auth::Action;
use ent_pdf::{rendre_lignes, Align, Colonne, DateHeure, Document, Ligne, Meta, Tableau};
use sha2::{Digest, Sha256};
use sqlx::PgConnection;
use std::collections::HashSet;
use uuid::Uuid;

pub const RESULTATS_CONCOURS: [&str; 6] = [
    "admissible",
    "non_admissible",
    "liste_complementaire",
    "admis",
    "non_admis",
    "integre",
];

fn introuvable() -> EntDbError {
    EntDbError::Domain(DomainError::NotFound)
}

fn date_fr(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

fn meta(titre: &str, jour: NaiveDate) -> Meta {
    Meta {
        titre: titre.to_string(),
        auteur: "ScolIA".to_string(),
        creation: Some(DateHeure {
            an: u16::try_from(jour.year()).unwrap_or(2000),
            mois: u8::try_from(jour.month()).unwrap_or(1),
            jour: u8::try_from(jour.day()).unwrap_or(1),
            heure: 0,
            minute: 0,
            seconde: 0,
        }),
    }
}

/// Un étudiant de la liste à transmettre.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct LigneTransmission {
    pub eleve_id: Uuid,
    pub nom: String,
    pub prenom: String,
    pub date_naissance: Option<NaiveDate>,
    pub ine: Option<String>,
    pub numero_etudiant: Option<String>,
    pub inscrit_le: Option<NaiveDate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListeUniversite {
    pub convention_id: Uuid,
    pub universite_libelle: String,
    pub lignes: Vec<LigneTransmission>,
    /// Élèves à la confidentialité renforcée, absents de la liste : à traiter à part.
    pub exclus: usize,
    pub csv: String,
    pub empreinte: String,
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct TransmissionVue {
    pub id: Uuid,
    pub transmise_le: NaiveDate,
    pub nb_etudiants: i32,
    pub universite_libelle: String,
}

/// CSV (séparateur `;`, cellules neutralisées contre les formules) de la liste.
pub fn csv_liste(lignes: &[LigneTransmission]) -> String {
    let mut s =
        String::from("nom;prenom;date_naissance;ine;numero_etudiant;inscription_confirmee_le\r\n");
    for l in lignes {
        let champs = [
            l.nom.clone(),
            l.prenom.clone(),
            l.date_naissance.map(date_fr).unwrap_or_default(),
            l.ine.clone().unwrap_or_default(),
            l.numero_etudiant.clone().unwrap_or_default(),
            l.inscrit_le.map(date_fr).unwrap_or_default(),
        ];
        s.push_str(
            &champs
                .iter()
                .map(|c| cellule_csv(c))
                .collect::<Vec<_>>()
                .join(";"),
        );
        s.push_str("\r\n");
    }
    s
}

pub fn empreinte_texte(texte: &str) -> String {
    Sha256::digest(texte.as_bytes())
        .iter()
        .map(|o| format!("{o:02x}"))
        .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct AttestationCpge {
    pub id: Uuid,
    pub eleve_id: Uuid,
    pub annee_id: Uuid,
    pub version: i32,
    pub eleve_libelle: String,
    pub annee_libelle: String,
    pub unite_libelle: String,
    pub universite_libelle: Option<String>,
    pub matieres: String,
    pub credits: Option<i16>,
    pub credits_instance: Option<String>,
    pub delivree_le: NaiveDate,
}

const COL_ATTESTATION: &str = "id, eleve_id, annee_id, version, eleve_libelle, annee_libelle, unite_libelle, universite_libelle, \
     matieres, credits, credits_instance, delivree_le";

/// Lignes de l'attestation descriptive (rendu pur, testé sans base).
pub fn lignes_attestation(a: &AttestationCpge) -> Vec<String> {
    let mut l = vec![
        "Attestation descriptive — classe préparatoire aux grandes écoles".to_string(),
        String::new(),
        format!("Étudiant : {}", a.eleve_libelle),
        format!("Année universitaire : {}", a.annee_libelle),
        format!("Formation suivie : {}", a.unite_libelle),
    ];
    if let Some(u) = &a.universite_libelle {
        l.push(format!("Université d'inscription parallèle : {u}"));
    }
    if !a.matieres.is_empty() {
        l.push(format!(
            "Matières des interrogations orales suivies : {}",
            a.matieres
        ));
    }
    l.push(match (a.credits, &a.credits_instance) {
        (Some(c), Some(i)) => {
            format!("Crédits européens attribués pour l'année : {c} sur 60 (décision : {i})")
        }
        _ => "Crédits européens : aucune décision enregistrée à la date de délivrance.".to_string(),
    });
    l.push(String::new());
    l.push(format!(
        "Délivrée le {} (version {}).",
        date_fr(a.delivree_le),
        a.version
    ));
    l.push("Signature et cachet du chef d'établissement :".to_string());
    l
}

#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct ResultatConcours {
    pub eleve_id: Uuid,
    pub eleve_libelle: String,
    pub annee_id: Uuid,
    pub concours: String,
    pub ecole: String,
    pub resultat: String,
    pub origine: String,
    pub version: i32,
}

#[derive(Debug, Clone)]
pub struct DeclarationConcours {
    pub annee_id: Uuid,
    pub concours: String,
    pub ecole: String,
    pub resultat: String,
}

fn controler_concours(d: &DeclarationConcours) -> Result<(String, String), EntDbError> {
    let c = d.concours.trim().to_string();
    let e = d.ecole.trim().to_string();
    if c.is_empty() || c.chars().count() > 120 {
        return Err(refus("concours : 1 à 120 caractères"));
    }
    if e.chars().count() > 200 {
        return Err(refus("école : 200 caractères au plus"));
    }
    if !RESULTATS_CONCOURS.contains(&d.resultat.as_str()) {
        return Err(refus("résultat de concours inconnu"));
    }
    Ok((c, e))
}

/// Une colle imprimée dans un planning.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LignePlanning {
    pub quand: String,
    pub matiere: String,
    pub trinome: i16,
    pub membres: String,
    pub colleur: String,
    pub salle: String,
}

/// Planning imprimable (tableau, une ligne par colle). `avec_colleur` : faux pour le planning d'un seul colleur.
pub fn pdf_planning(
    titre: &str,
    lignes: &[LignePlanning],
    avec_colleur: bool,
    jour: NaiveDate,
) -> Vec<u8> {
    let mut d =
        Document::new(meta(titre, jour)).avec_pied("Planning de colles — document à usage interne");
    d.titre(titre);
    if lignes.is_empty() {
        d.paragraphe("Aucune colle prévue.");
        return d.octets();
    }
    let mut colonnes = vec![
        Colonne::new("Date et heure", 2.2, Align::Gauche),
        Colonne::new("Matière", 1.6, Align::Gauche),
        Colonne::new("Trinôme", 3.0, Align::Gauche),
        Colonne::new("Salle", 1.0, Align::Gauche),
    ];
    if avec_colleur {
        colonnes.insert(3, Colonne::new("Colleur", 1.8, Align::Gauche));
    }
    let mut t = Tableau::new(colonnes);
    for l in lignes {
        let mut c = vec![
            l.quand.clone(),
            l.matiere.clone(),
            format!("{} : {}", l.trinome, l.membres),
            l.salle.clone(),
        ];
        if avec_colleur {
            c.insert(3, l.colleur.clone());
        }
        t.lignes.push(Ligne::new(c));
    }
    d.tableau(&t);
    d.octets()
}

const SQL_PLANNING: &str = "SELECT to_char(c.creneau_debut AT TIME ZONE 'Europe/Paris', 'DD/MM/YYYY HH24\"h\"MI') AS quand, \
        COALESCE(m.libelle, '') AS matiere, t.numero AS trinome, \
        ARRAY(SELECT e.id FROM ent_cpge_trinome_membre tm JOIN ent_eleve e ON e.id = tm.eleve_id AND e.etablissement_id = tm.etablissement_id \
                   WHERE tm.etablissement_id = c.etablissement_id AND tm.trinome_id = c.trinome_id \
                     AND tm.du <= (c.creneau_debut AT TIME ZONE 'Europe/Paris')::date \
                     AND (tm.au IS NULL OR tm.au > (c.creneau_debut AT TIME ZONE 'Europe/Paris')::date) \
                   ORDER BY e.nom, e.prenom, e.id) AS ids, \
        ARRAY(SELECT btrim(e.nom || ' ' || COALESCE(e.prenom, '')) FROM ent_cpge_trinome_membre tm JOIN ent_eleve e ON e.id = tm.eleve_id AND e.etablissement_id = tm.etablissement_id \
                   WHERE tm.etablissement_id = c.etablissement_id AND tm.trinome_id = c.trinome_id \
                     AND tm.du <= (c.creneau_debut AT TIME ZONE 'Europe/Paris')::date \
                     AND (tm.au IS NULL OR tm.au > (c.creneau_debut AT TIME ZONE 'Europe/Paris')::date) \
                   ORDER BY e.nom, e.prenom, e.id) AS noms, \
        COALESCE(btrim(p.nom || ' ' || COALESCE(p.prenom, '')), '') AS colleur, COALESCE(s.libelle, '') AS salle \
     FROM ent_cpge_colle c \
     JOIN ent_cpge_trinome t ON t.etablissement_id = c.etablissement_id AND t.id = c.trinome_id \
     JOIN ent_cpge_colloscope cs ON cs.etablissement_id = c.etablissement_id AND cs.id = c.colloscope_id \
     LEFT JOIN ent_matiere m ON m.etablissement_id = c.etablissement_id AND m.id = c.matiere_id \
     LEFT JOIN ent_agent a ON a.etablissement_id = c.etablissement_id AND a.id = c.colleur_agent_id \
     LEFT JOIN ent_personne p ON p.etablissement_id = a.etablissement_id AND p.id = a.personne_id \
     LEFT JOIN ent_salle s ON s.etablissement_id = c.etablissement_id AND s.id = c.salle_id";

#[derive(sqlx::FromRow)]
struct LigneBrute {
    quand: String,
    matiere: String,
    trinome: i16,
    ids: Vec<Uuid>,
    noms: Vec<String>,
    colleur: String,
    salle: String,
}

/// Noms d'un trinôme à imprimer : un élève protégé n'est pas nommé, seulement compté.
fn membres_imprimes(ids: &[Uuid], noms: &[String], caches: &HashSet<Uuid>) -> String {
    let mut visibles: Vec<&str> = ids
        .iter()
        .zip(noms)
        .filter(|(id, _)| !caches.contains(id))
        .map(|(_, nom)| nom.as_str())
        .collect();
    let tus = ids.len() - visibles.len();
    let mention = format!("{tus} non nommé(s)");
    if tus > 0 {
        visibles.push(&mention);
    }
    visibles.join(", ")
}

impl PgEnt {
    /// Lignes prêtes à imprimer pour cette personne (le papier s'affiche et circule).
    async fn cpge_lignes_imprimables(
        &self,
        conn: &mut PgConnection,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        brutes: Vec<LigneBrute>,
    ) -> Result<Vec<LignePlanning>, EntDbError> {
        let tous: Vec<Uuid> = brutes.iter().flat_map(|l| l.ids.iter().copied()).collect();
        let caches = self
            .eleves_caches_au_tiers_conn(conn, etab, acteur, role, &tous)
            .await?;
        Ok(brutes
            .into_iter()
            .map(|l| LignePlanning {
                membres: membres_imprimes(&l.ids, &l.noms, &caches),
                quand: l.quand,
                matiere: l.matiere,
                trinome: l.trinome,
                colleur: l.colleur,
                salle: l.salle,
            })
            .collect())
    }

    async fn cpge_suite_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<(), EntDbError> {
        if self
            .a_action_etablissement(etab, acteur, role, Action::PostbacCpge)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    // ───────────── PBA-133 : liste à transmettre à l'université ─────────────

    /// Aperçu de la liste : étudiants de la CPGE au jour donné (groupes rattachés à l'unité), inscription parallèle comprise.
    pub async fn cpge_liste_universite(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Uuid,
        annee: Uuid,
        jour: NaiveDate,
    ) -> Result<ListeUniversite, EntDbError> {
        self.cpge_suite_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let convention: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT id, universite_libelle FROM ent_cpge_convention_universite \
             WHERE etablissement_id = $1 AND unite_id = $2 AND du <= $3 AND (au IS NULL OR au > $3) ORDER BY du DESC LIMIT 1",
        )
        .bind(etab)
        .bind(unite)
        .bind(jour)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let Some((convention_id, universite_libelle)) = convention else {
            return Err(conflit(
                "aucune convention avec une université en vigueur pour cette CPGE",
            ));
        };
        let annee_ici: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM ent_annee_scolaire WHERE etablissement_id = $1 AND id = $2)")
            .bind(etab)
            .bind(annee)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
        if !annee_ici {
            return Err(introuvable());
        }
        let toutes: Vec<LigneTransmission> = sqlx::query_as(
            "SELECT e.id AS eleve_id, e.nom, COALESCE(e.prenom, '') AS prenom, e.date_naissance, e.ine, i.numero_etudiant, i.inscrit_le \
             FROM ( SELECT DISTINCT a.eleve_id FROM ent_affectation a \
                      JOIN ent_postbac_sous_public sp ON sp.etablissement_id = a.etablissement_id AND sp.groupe_id = a.groupe_id \
                     WHERE a.etablissement_id = $1 AND sp.unite_id = $2 AND a.date_debut <= $3 AND (a.date_fin IS NULL OR a.date_fin >= $3) ) x \
             JOIN ent_eleve e ON e.id = x.eleve_id AND e.etablissement_id = $1 \
             LEFT JOIN ent_cpge_inscription_parallele i ON i.etablissement_id = $1 AND i.eleve_id = e.id AND i.annee_id = $4 \
             ORDER BY e.nom, e.prenom, e.id",
        )
        .bind(etab)
        .bind(unite)
        .bind(jour)
        .bind(annee)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        let total = toutes.len();
        let mut lignes = Vec::with_capacity(total);
        for l in toutes {
            if !self
                .eleve_cache_au_tiers(etab, acteur, role, l.eleve_id)
                .await?
            {
                lignes.push(l);
            }
        }
        self.tracer_consultation(
            etab,
            acteur,
            role,
            None,
            "cpge_liste_universite",
            "Liste des étudiants de CPGE pour l'université (identité et INE)",
            false,
        )
        .await?;
        let csv = csv_liste(&lignes);
        let empreinte = empreinte_texte(&csv);
        let exclus = total - lignes.len();
        Ok(ListeUniversite {
            convention_id,
            universite_libelle,
            lignes,
            exclus,
            csv,
            empreinte,
        })
    }

    /// Constate que la liste prévisualisée (même empreinte) a été transmise à l'université.
    #[allow(clippy::too_many_arguments)]
    pub async fn cpge_transmission_constater(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Uuid,
        annee: Uuid,
        jour: NaiveDate,
        empreinte: &str,
    ) -> Result<Uuid, EntDbError> {
        let liste = self
            .cpge_liste_universite(etab, acteur, role, unite, annee, jour)
            .await?;
        if liste.empreinte != empreinte {
            return Err(conflit(
                "la liste a changé depuis l'aperçu : le refaire avant de confirmer",
            ));
        }
        if liste.lignes.is_empty() {
            return Err(refus("aucun étudiant à transmettre"));
        }
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_cpge_transmission (id, etablissement_id, unite_id, annee_id, convention_id, transmise_le, nb_etudiants, empreinte, par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9)",
        )
        .bind(id)
        .bind(etab)
        .bind(unite)
        .bind(annee)
        .bind(liste.convention_id)
        .bind(jour)
        .bind(i32::try_from(liste.lignes.len()).unwrap_or(i32::MAX))
        .bind(&liste.empreinte)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        for l in &liste.lignes {
            sqlx::query("INSERT INTO ent_cpge_transmission_ligne (id, etablissement_id, transmission_id, eleve_id) VALUES ($1,$2,$3,$4)")
                .bind(Uuid::new_v4())
                .bind(etab)
                .bind(id)
                .bind(l.eleve_id)
                .execute(&mut *tx)
                .await
                .map_err(db)?;
        }
        tx.commit().await.map_err(db)?;
        Ok(id)
    }

    pub async fn cpge_transmissions(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        unite: Uuid,
    ) -> Result<Vec<TransmissionVue>, EntDbError> {
        self.cpge_suite_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, TransmissionVue>(
            "SELECT t.id, t.transmise_le, t.nb_etudiants, c.universite_libelle FROM ent_cpge_transmission t \
             JOIN ent_cpge_convention_universite c ON c.etablissement_id = t.etablissement_id AND c.id = t.convention_id \
             WHERE t.etablissement_id = $1 AND t.unite_id = $2 ORDER BY t.transmise_le DESC, t.cree_le DESC",
        )
        .bind(etab)
        .bind(unite)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    // ───────────── PBA-142 : attestation descriptive ─────────────

    /// Fiche élève du compte connecté, s'il y en a une.
    async fn cpge_eleve_du_compte(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Option<Uuid>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let e: Option<(Uuid,)> = sqlx::query_as(
            "SELECT eleve_id FROM ent_eleve_compte WHERE etablissement_id = $1 AND user_id = $2",
        )
        .bind(etab)
        .bind(user)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(e.map(|(i,)| i))
    }

    /// Délivre une attestation (contenu figé). L'étudiant doit avoir une inscription parallèle ou un trinôme cette année-là.
    pub async fn cpge_attestation_delivrer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        annee: Uuid,
        jour: NaiveDate,
    ) -> Result<AttestationCpge, EntDbError> {
        self.cpge_suite_exiger(etab, acteur, role).await?;
        self.exiger_eleve_visible(etab, acteur, role, eleve).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let base: Option<(String, String)> = sqlx::query_as(
            "SELECT btrim(e.nom || ' ' || COALESCE(e.prenom, '')), a.libelle FROM ent_eleve e, ent_annee_scolaire a \
             WHERE e.etablissement_id = $1 AND e.id = $2 AND a.etablissement_id = $1 AND a.id = $3",
        )
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (eleve_libelle, annee_libelle) = base.ok_or_else(introuvable)?;
        let parcours: Option<(String, Option<String>)> = sqlx::query_as(
            "SELECT unite, universite FROM ( \
                SELECT u.libelle AS unite, c.universite_libelle AS universite, 0 AS rang FROM ent_cpge_inscription_parallele i \
                  JOIN ent_cpge_convention_universite c ON c.etablissement_id = i.etablissement_id AND c.id = i.convention_id \
                  JOIN ent_postbac_unite u ON u.etablissement_id = c.etablissement_id AND u.id = c.unite_id \
                 WHERE i.etablissement_id = $1 AND i.eleve_id = $2 AND i.annee_id = $3 \
                UNION ALL \
                SELECT u.libelle, NULL, 1 FROM ent_cpge_trinome_membre m \
                  JOIN ent_cpge_trinome t ON t.etablissement_id = m.etablissement_id AND t.id = m.trinome_id \
                  JOIN ent_postbac_unite u ON u.etablissement_id = t.etablissement_id AND u.id = t.unite_id \
                 WHERE m.etablissement_id = $1 AND m.eleve_id = $2 AND t.annee_id = $3 ) p ORDER BY rang LIMIT 1",
        )
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (unite_libelle, universite) = parcours.ok_or_else(|| {
            conflit("cet étudiant n'a ni inscription parallèle ni trinôme de CPGE cette année-là")
        })?;
        let (matieres,): (String,) = sqlx::query_as(
            "SELECT COALESCE(string_agg(DISTINCT mt.libelle, ', ' ORDER BY mt.libelle), '') FROM ent_cpge_trinome_membre m \
               JOIN ent_cpge_trinome t ON t.etablissement_id = m.etablissement_id AND t.id = m.trinome_id \
               JOIN ent_cpge_colle c ON c.etablissement_id = m.etablissement_id AND c.trinome_id = m.trinome_id AND c.etat = 'faite' \
                    AND m.du <= (c.creneau_debut AT TIME ZONE 'Europe/Paris')::date \
                    AND (m.au IS NULL OR m.au > (c.creneau_debut AT TIME ZONE 'Europe/Paris')::date) \
               JOIN ent_matiere mt ON mt.etablissement_id = c.etablissement_id AND mt.id = c.matiere_id \
             WHERE m.etablissement_id = $1 AND m.eleve_id = $2 AND t.annee_id = $3",
        )
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let credits: Option<(i16, String)> = sqlx::query_as(
            "SELECT credits, instance FROM ent_cpge_credit_annuel WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 \
             ORDER BY version DESC LIMIT 1",
        )
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (version,): (i32,) = sqlx::query_as(
            "SELECT COALESCE(max(version), 0) + 1 FROM ent_cpge_attestation WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3",
        )
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        let a = AttestationCpge {
            id: Uuid::new_v4(),
            eleve_id: eleve,
            annee_id: annee,
            version,
            eleve_libelle,
            annee_libelle,
            unite_libelle,
            universite_libelle: universite,
            matieres,
            credits: credits.as_ref().map(|c| c.0),
            credits_instance: credits.map(|c| c.1),
            delivree_le: jour,
        };
        sqlx::query(
            "INSERT INTO ent_cpge_attestation (id, etablissement_id, eleve_id, annee_id, version, eleve_libelle, annee_libelle, unite_libelle, \
             universite_libelle, matieres, credits, credits_instance, delivree_le, par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14)",
        )
        .bind(a.id)
        .bind(etab)
        .bind(eleve)
        .bind(annee)
        .bind(a.version)
        .bind(&a.eleve_libelle)
        .bind(&a.annee_libelle)
        .bind(&a.unite_libelle)
        .bind(&a.universite_libelle)
        .bind(&a.matieres)
        .bind(a.credits)
        .bind(&a.credits_instance)
        .bind(jour)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(a)
    }

    /// Attestations d'un étudiant (coordination).
    pub async fn cpge_attestations(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
    ) -> Result<Vec<AttestationCpge>, EntDbError> {
        self.cpge_suite_exiger(etab, acteur, role).await?;
        self.exiger_eleve_visible(etab, acteur, role, eleve).await?;
        self.cpge_attestations_de(etab, eleve).await
    }

    /// Mes attestations (étudiant connecté).
    pub async fn cpge_mes_attestations(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Vec<AttestationCpge>, EntDbError> {
        match self.cpge_eleve_du_compte(etab, user).await? {
            Some(e) => self.cpge_attestations_de(etab, e).await,
            None => Ok(Vec::new()),
        }
    }

    async fn cpge_attestations_de(
        &self,
        etab: Uuid,
        eleve: Uuid,
    ) -> Result<Vec<AttestationCpge>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = format!(
            "SELECT {COL_ATTESTATION} FROM ent_cpge_attestation WHERE etablissement_id = $1 AND eleve_id = $2 ORDER BY annee_libelle, version DESC"
        );
        let v = sqlx::query_as::<_, AttestationCpge>(&sql)
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// PDF d'une attestation : la coordination, ou l'étudiant concerné. Toute autre personne : introuvable.
    pub async fn cpge_attestation_pdf(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        id: Uuid,
    ) -> Result<Vec<u8>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = format!("SELECT {COL_ATTESTATION} FROM ent_cpge_attestation WHERE etablissement_id = $1 AND id = $2");
        let a = sqlx::query_as::<_, AttestationCpge>(&sql)
            .bind(etab)
            .bind(id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?
            .ok_or_else(introuvable)?;
        tx.commit().await.map_err(db)?;
        if self.cpge_eleve_du_compte(etab, acteur).await? != Some(a.eleve_id) {
            if !self
                .a_action_etablissement(etab, acteur, role, Action::PostbacCpge)
                .await?
            {
                return Err(introuvable());
            }
            self.exiger_eleve_visible(etab, acteur, role, a.eleve_id)
                .await?;
        }
        Ok(rendre_lignes(
            meta("Attestation descriptive de CPGE", a.delivree_le),
            "Attestation descriptive de CPGE",
            &lignes_attestation(&a),
        ))
    }

    // ───────────── PBA-143 : résultats de concours déclarés ─────────────

    /// L'année scolaire courante de l'établissement (déclaration sans année).
    pub async fn cpge_annee_courante(&self, etab: Uuid) -> Result<Uuid, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let a: Option<(Uuid,)> = sqlx::query_as(
            "SELECT id FROM ent_annee_scolaire WHERE etablissement_id = $1 AND courante",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        a.map(|(i,)| i)
            .ok_or_else(|| conflit("aucune année scolaire courante"))
    }

    async fn cpge_concours_ecrire(
        &self,
        etab: Uuid,
        user: Uuid,
        eleve: Uuid,
        d: &DeclarationConcours,
        origine: &str,
    ) -> Result<i32, EntDbError> {
        let (concours, ecole) = controler_concours(d)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let cpge: Option<(i32,)> = sqlx::query_as(
            "SELECT 1 WHERE EXISTS (SELECT 1 FROM ent_cpge_inscription_parallele WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3) \
                OR EXISTS (SELECT 1 FROM ent_cpge_trinome_membre m JOIN ent_cpge_trinome t ON t.etablissement_id = m.etablissement_id \
                            AND t.id = m.trinome_id WHERE m.etablissement_id = $1 AND m.eleve_id = $2 AND t.annee_id = $3)",
        )
        .bind(etab)
        .bind(eleve)
        .bind(d.annee_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        if cpge.is_none() {
            return Err(refus(
                "seul un étudiant de CPGE de cette année déclare un résultat de concours",
            ));
        }
        let (version,): (i32,) = sqlx::query_as(
            "SELECT COALESCE(max(version), 0) + 1 FROM ent_cpge_concours WHERE etablissement_id = $1 AND eleve_id = $2 AND annee_id = $3 \
             AND concours = $4 AND ecole = $5",
        )
        .bind(etab)
        .bind(eleve)
        .bind(d.annee_id)
        .bind(&concours)
        .bind(&ecole)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_cpge_concours (id, etablissement_id, eleve_id, annee_id, concours, ecole, resultat, version, origine, declare_par_user_id) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(eleve)
        .bind(d.annee_id)
        .bind(&concours)
        .bind(&ecole)
        .bind(&d.resultat)
        .bind(version)
        .bind(origine)
        .bind(user)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(version)
    }

    /// Saisie par l'établissement.
    pub async fn cpge_concours_declarer(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve: Uuid,
        d: &DeclarationConcours,
    ) -> Result<i32, EntDbError> {
        self.cpge_suite_exiger(etab, acteur, role).await?;
        self.exiger_eleve_visible(etab, acteur, role, eleve).await?;
        self.cpge_concours_ecrire(etab, acteur, eleve, d, "etablissement")
            .await
    }

    /// Déclaration par l'étudiant lui-même.
    pub async fn cpge_mon_concours_declarer(
        &self,
        etab: Uuid,
        user: Uuid,
        d: &DeclarationConcours,
    ) -> Result<i32, EntDbError> {
        let eleve = self
            .cpge_eleve_du_compte(etab, user)
            .await?
            .ok_or(EntDbError::Forbidden)?;
        self.cpge_concours_ecrire(etab, user, eleve, d, "etudiant")
            .await
    }

    async fn cpge_concours_lire(
        &self,
        etab: Uuid,
        annee: Option<Uuid>,
        eleve: Option<Uuid>,
    ) -> Result<Vec<ResultatConcours>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let v = sqlx::query_as::<_, ResultatConcours>(
            "SELECT DISTINCT ON (r.eleve_id, r.annee_id, r.concours, r.ecole) r.eleve_id, \
                    btrim(e.nom || ' ' || COALESCE(e.prenom, '')) AS eleve_libelle, r.annee_id, r.concours, r.ecole, r.resultat, r.origine, r.version \
             FROM ent_cpge_concours r JOIN ent_eleve e ON e.etablissement_id = r.etablissement_id AND e.id = r.eleve_id \
             WHERE r.etablissement_id = $1 AND ($2::uuid IS NULL OR r.annee_id = $2) AND ($3::uuid IS NULL OR r.eleve_id = $3) \
             ORDER BY r.eleve_id, r.annee_id, r.concours, r.ecole, r.version DESC",
        )
        .bind(etab)
        .bind(annee)
        .bind(eleve)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(v)
    }

    /// Résultats courants d'une année (coordination) ; les élèves à confidentialité renforcée sont omis.
    pub async fn cpge_concours_annee(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        annee: Uuid,
    ) -> Result<Vec<ResultatConcours>, EntDbError> {
        self.cpge_suite_exiger(etab, acteur, role).await?;
        let mut v = Vec::new();
        for r in self.cpge_concours_lire(etab, Some(annee), None).await? {
            if !self
                .eleve_cache_au_tiers(etab, acteur, role, r.eleve_id)
                .await?
            {
                v.push(r);
            }
        }
        v.sort_by(|a, b| {
            (&a.eleve_libelle, &a.concours, &a.ecole).cmp(&(
                &b.eleve_libelle,
                &b.concours,
                &b.ecole,
            ))
        });
        Ok(v)
    }

    pub async fn cpge_mes_concours(
        &self,
        etab: Uuid,
        user: Uuid,
    ) -> Result<Vec<ResultatConcours>, EntDbError> {
        match self.cpge_eleve_du_compte(etab, user).await? {
            Some(e) => self.cpge_concours_lire(etab, None, Some(e)).await,
            None => Ok(Vec::new()),
        }
    }

    // ───────────── PBA-268 : plannings imprimables ─────────────

    /// Planning d'un colloscope (coordination), éventuellement d'un seul colleur — y compris un vacataire sans compte.
    pub async fn cpge_planning_colloscope_pdf(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        colloscope: Uuid,
        colleur: Option<Uuid>,
        jour: NaiveDate,
    ) -> Result<Vec<u8>, EntDbError> {
        self.cpge_suite_exiger(etab, acteur, role).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let version: Option<(i32, String)> = sqlx::query_as(
            "SELECT version, etat FROM ent_cpge_colloscope WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(colloscope)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (version, etat) = version.ok_or_else(introuvable)?;
        let sql = format!(
            "{SQL_PLANNING} WHERE c.etablissement_id = $1 AND c.colloscope_id = $2 AND c.etat IN ('proposee', 'prevue', 'faite') \
             AND ($3::uuid IS NULL OR c.colleur_agent_id = $3) ORDER BY c.creneau_debut, t.numero"
        );
        let lignes = sqlx::query_as::<_, LigneBrute>(&sql)
            .bind(etab)
            .bind(colloscope)
            .bind(colleur)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let lignes = self
            .cpge_lignes_imprimables(&mut tx, etab, acteur, role, lignes)
            .await?;
        tx.commit().await.map_err(db)?;
        let mut titre = format!("Colloscope, version {version}");
        if etat == "propose" {
            titre.push_str(" (proposition non publiée)");
        }
        Ok(pdf_planning(&titre, &lignes, colleur.is_none(), jour))
    }

    /// Mon planning de colleur : mes colles à venir des colloscopes publiés.
    pub async fn cpge_mon_planning_colleur_pdf(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        jour: NaiveDate,
    ) -> Result<Vec<u8>, EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::PostbacColles)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let agent = agent_du_user_tx(&mut tx, etab, acteur)
            .await?
            .ok_or(EntDbError::Forbidden)?;
        let sql = format!(
            "{SQL_PLANNING} WHERE c.etablissement_id = $1 AND cs.etat = 'publie' AND c.etat = 'prevue' AND c.colleur_agent_id = $2 \
             AND (c.creneau_debut AT TIME ZONE 'Europe/Paris')::date >= $3 ORDER BY c.creneau_debut, t.numero"
        );
        let lignes = sqlx::query_as::<_, LigneBrute>(&sql)
            .bind(etab)
            .bind(agent)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let lignes = self
            .cpge_lignes_imprimables(&mut tx, etab, acteur, role, lignes)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(pdf_planning("Mes colles à venir", &lignes, false, jour))
    }

    /// Mon planning d'étudiant : les colles prévues de mon trinôme (colloscope publié).
    pub async fn cpge_mon_planning_pdf(
        &self,
        etab: Uuid,
        user: Uuid,
        jour: NaiveDate,
    ) -> Result<Vec<u8>, EntDbError> {
        let eleve = self
            .cpge_eleve_du_compte(etab, user)
            .await?
            .ok_or(EntDbError::Forbidden)?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let sql = format!(
            "{SQL_PLANNING} JOIN ent_cpge_trinome_membre moi ON moi.etablissement_id = c.etablissement_id AND moi.trinome_id = c.trinome_id \
                 AND moi.eleve_id = $2 AND moi.du <= (c.creneau_debut AT TIME ZONE 'Europe/Paris')::date \
                 AND (moi.au IS NULL OR moi.au > (c.creneau_debut AT TIME ZONE 'Europe/Paris')::date) \
             WHERE c.etablissement_id = $1 AND cs.etat = 'publie' AND c.etat = 'prevue' \
             AND (c.creneau_debut AT TIME ZONE 'Europe/Paris')::date >= $3 ORDER BY c.creneau_debut"
        );
        let lignes = sqlx::query_as::<_, LigneBrute>(&sql)
            .bind(etab)
            .bind(eleve)
            .bind(jour)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
        let lignes = self
            .cpge_lignes_imprimables(&mut tx, etab, user, "eleve", lignes)
            .await?;
        tx.commit().await.map_err(db)?;
        Ok(pdf_planning("Mon colloscope", &lignes, true, jour))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn jour() -> NaiveDate {
        NaiveDate::from_ymd_opt(2027, 1, 15).unwrap()
    }

    #[test]
    fn csv_neutralise_les_formules_et_l_empreinte_suit_le_contenu() {
        let l = LigneTransmission {
            eleve_id: Uuid::from_u128(1),
            nom: "=1+1".into(),
            prenom: "Zoé".into(),
            date_naissance: NaiveDate::from_ymd_opt(2007, 3, 2),
            ine: None,
            numero_etudiant: None,
            inscrit_le: None,
        };
        let a = csv_liste(std::slice::from_ref(&l));
        assert!(a.contains("\"'=1+1\";\"Zoé\";\"02/03/2007\""));
        let mut autre = l;
        autre.prenom = "Léa".into();
        assert_ne!(empreinte_texte(&a), empreinte_texte(&csv_liste(&[autre])));
        assert_eq!(empreinte_texte(&a).len(), 64);
    }

    #[test]
    fn attestation_sans_decision_de_credits_le_dit() {
        let mut a = AttestationCpge {
            id: Uuid::from_u128(1),
            eleve_id: Uuid::from_u128(2),
            annee_id: Uuid::from_u128(3),
            version: 1,
            eleve_libelle: "Martin Léa".into(),
            annee_libelle: "2026-2027".into(),
            unite_libelle: "MPSI".into(),
            universite_libelle: None,
            matieres: String::new(),
            credits: None,
            credits_instance: None,
            delivree_le: jour(),
        };
        assert!(lignes_attestation(&a)
            .iter()
            .any(|l| l.contains("aucune décision")));
        a.credits = Some(60);
        a.credits_instance = Some("conseil de classe".into());
        assert!(lignes_attestation(&a)
            .iter()
            .any(|l| l.contains("60 sur 60")));
    }

    #[test]
    fn declaration_de_concours_controlee() {
        let mut d = DeclarationConcours {
            annee_id: Uuid::from_u128(1),
            concours: " X-ENS ".into(),
            ecole: String::new(),
            resultat: "admis".into(),
        };
        assert_eq!(controler_concours(&d).unwrap().0, "X-ENS");
        d.resultat = "gagne".into();
        assert!(controler_concours(&d).is_err());
    }

    #[test]
    fn planning_tait_les_eleves_proteges() {
        let (a, b) = (Uuid::new_v4(), Uuid::new_v4());
        let noms = ["Martin Léa".to_string(), "Petit Tom".to_string()];
        assert_eq!(
            membres_imprimes(&[a, b], &noms, &HashSet::new()),
            "Martin Léa, Petit Tom"
        );
        assert_eq!(
            membres_imprimes(&[a, b], &noms, &HashSet::from([b])),
            "Martin Léa, 1 non nommé(s)"
        );
    }

    #[test]
    fn planning_rend_un_pdf_meme_vide() {
        assert!(pdf_planning("Colloscope", &[], true, jour()).starts_with(b"%PDF"));
    }
}
