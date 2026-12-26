//! Courriers et convocations : droits, pré-remplissage depuis les modules et réglage de l'établissement
//! (textes dans `ent-courriers`, mise en page dans `ent-pdf`).
//!
//! Le serveur pré-remplit ce qu'il sait ; la personne complète ou corrige avant d'imprimer. Tout passe par
//! `TenantTx`. Une adresse signalée « protégée » n'est jamais écrite ; les liens visés par une interdiction
//! n'apparaissent pas (`ent_eleve_lien_famille`).

use std::collections::{BTreeMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};
use ent_auth::Action;
use ent_courriers::{Domaine, Modele, Reglage};
use sqlx::PgConnection;
use uuid::Uuid;

use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;
use crate::vie_scolaire::{db, introuvable};

/// Ce sur quoi porte le document. Chaque domaine n'en lit qu'une partie.
#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct CibleCourrier {
    pub eleve_id: Option<Uuid>,
    /// Responsable (ou élève majeur) à qui le courrier est adressé.
    pub destinataire_id: Option<Uuid>,
    pub agent_id: Option<Uuid>,
    pub classe: Option<String>,
    pub du: Option<NaiveDate>,
    pub au: Option<NaiveDate>,
    pub punition_id: Option<Uuid>,
    pub convention_id: Option<Uuid>,
    pub sortie_id: Option<Uuid>,
    pub conseil_id: Option<Uuid>,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct DestinataireCourrier {
    pub personne_id: Uuid,
    pub nom: String,
    /// Vide si l'adresse manque ou est protégée.
    pub adresse: Vec<String>,
    pub adresse_protegee: bool,
}

#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct CourrierPrepare {
    pub champs: BTreeMap<String, String>,
    pub tables: BTreeMap<String, Vec<Vec<String>>>,
    pub destinataires: Vec<DestinataireCourrier>,
    /// Destinataire retenu (nom puis lignes d'adresse) ; vide pour un document sans adresse.
    pub destinataire: Vec<String>,
    /// « Le 12/03/2027 ».
    pub lieu_date: String,
    /// Nom de l'établissement, pour l'en-tête.
    pub etablissement: String,
}

fn jj(d: NaiveDate) -> String {
    d.format("%d/%m/%Y").to_string()
}

fn mettre(p: &mut CourrierPrepare, cle: &str, v: impl Into<String>) {
    let v = v.into();
    if !v.trim().is_empty() {
        p.champs.insert(cle.into(), v);
    }
}

fn nom_complet(prenom: &str, nom: &str) -> String {
    format!("{prenom} {}", nom.to_uppercase())
        .trim()
        .to_string()
}

fn civilite(c: Option<&str>) -> &'static str {
    match c {
        Some("mme") => "Madame ",
        Some("m") => "Monsieur ",
        _ => "",
    }
}

/// Action exigée, en plus de l'appartenance à l'établissement, pour voir et produire un document.
fn action_requise(m: &Modele) -> Action {
    match (m.domaine, m.code) {
        (Domaine::Assiduite, _) => Action::AbsencesJustifier,
        (Domaine::Discipline, _) => Action::DisciplineIncidentsTraiter,
        (Domaine::Conseils, _) => Action::ConseilsPlanifier,
        (Domaine::Stages, "convention_stage" | "avenant_stage" | "attestation_fin_stage") => {
            Action::ElevesScolariteGerer
        }
        (Domaine::Stages, "convocation_examen_blanc" | "emargement_epreuve") => {
            Action::ElevesScolariteGerer
        }
        (Domaine::Stages, _) => Action::SortiesGerer,
        (Domaine::Personnel, _) => Action::DocumentsPersonnelsLire,
        (Domaine::Listes, "etiquettes_adresses") => Action::ElevesExporter,
        (Domaine::Listes, _) => Action::ElevesAnnuaire,
        (Domaine::Scolarite, _) => Action::ElevesScolariteGerer,
        (Domaine::Finances, _) => Action::FacturationLire,
        (Domaine::Inscription, _) => Action::InscriptionsGerer,
    }
}

/// `fermees` : personnes dont l'agent ne doit pas lire l'adresse (conflit d'intérêts, protection).
async fn responsables(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    fermees: &HashSet<Uuid>,
) -> Result<Vec<DestinataireCourrier>, EntDbError> {
    let lignes: Vec<(
        Uuid,
        Option<String>,
        Option<String>,
        String,
        Option<String>,
        bool,
    )> = sqlx::query_as(
        "SELECT p.id, p.civilite, p.prenom, p.nom, p.adresse,
                EXISTS (SELECT 1 FROM ent_adresse_protegee a
                         WHERE a.etablissement_id = p.etablissement_id AND a.personne_id = p.id)
           FROM ent_eleve_lien_famille l
           JOIN ent_personne p ON p.etablissement_id = l.etablissement_id AND p.id = l.personne_id
          WHERE l.etablissement_id = $1 AND l.eleve_id = $2 AND l.autorite_parentale
          ORDER BY l.created_at, p.id",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    Ok(lignes
        .into_iter()
        .map(
            |(id, civ, prenom, nom, adresse, protegee)| DestinataireCourrier {
                personne_id: id,
                nom: format!(
                    "{}{}",
                    civilite(civ.as_deref()),
                    nom_complet(prenom.as_deref().unwrap_or(""), &nom)
                ),
                adresse: if protegee || fermees.contains(&id) {
                    Vec::new()
                } else {
                    lignes_adresse(adresse.as_deref())
                },
                adresse_protegee: protegee,
            },
        )
        .collect())
}

fn lignes_adresse(a: Option<&str>) -> Vec<String> {
    a.unwrap_or("")
        .split(['\n', ';'])
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect()
}

impl PgEnt {
    /// L'acteur peut-il voir et produire ce document ?
    pub async fn courrier_autorise(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        m: &Modele,
    ) -> Result<bool, EntDbError> {
        self.a_action_etablissement(etab, acteur, role, action_requise(m))
            .await
    }

    async fn courrier_exiger(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        m: &Modele,
    ) -> Result<(), EntDbError> {
        if self.courrier_autorise(etab, acteur, role, m).await? {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Réglage de l'établissement pour ce document (vide : texte fourni).
    pub async fn courrier_reglage_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        m: &Modele,
    ) -> Result<Reglage, EntDbError> {
        self.courrier_exiger(etab, acteur, role, m).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let r: Option<(Option<String>, Option<String>)> =
            sqlx::query_as("SELECT corps, ajout FROM ent_courrier_reglage WHERE etablissement_id = $1 AND code = $2")
                .bind(etab)
                .bind(m.code)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db)?;
        Ok(r.map(|(corps, ajout)| Reglage { corps, ajout })
            .unwrap_or_default())
    }

    /// Enregistre (ou efface) le texte propre à l'établissement : mêmes personnes que les modèles de documents.
    pub async fn courrier_regler_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        m: &Modele,
        r: &Reglage,
    ) -> Result<(), EntDbError> {
        if !self
            .a_action_etablissement(etab, acteur, role, Action::DocumentsModelesParametrer)
            .await?
        {
            return Err(EntDbError::Forbidden);
        }
        ent_courriers::controler_reglage(m, r).map_err(|_| {
            EntDbError::SaisieInvalide(
                "texte refusé : mention obligatoire retirée ou champ inconnu",
            )
        })?;
        let net = |v: &Option<String>| {
            v.as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .map(String::from)
        };
        let (corps, ajout) = (net(&r.corps), net(&r.ajout));
        if corps.as_ref().is_some_and(|c| c.chars().count() > 8000)
            || ajout.as_ref().is_some_and(|a| a.chars().count() > 1500)
        {
            return Err(EntDbError::SaisieInvalide("texte trop long"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if corps.is_none() && ajout.is_none() {
            sqlx::query(
                "DELETE FROM ent_courrier_reglage WHERE etablissement_id = $1 AND code = $2",
            )
            .bind(etab)
            .bind(m.code)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        } else {
            sqlx::query(
                "INSERT INTO ent_courrier_reglage (etablissement_id, code, corps, ajout, modifie_par)
                 VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (etablissement_id, code) DO UPDATE
                    SET corps = EXCLUDED.corps, ajout = EXCLUDED.ajout, modifie_par = EXCLUDED.modifie_par, modifie_le = now()",
            )
            .bind(etab)
            .bind(m.code)
            .bind(corps)
            .bind(ajout)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
        }
        tx.commit().await.map_err(db)
    }

    /// Parmi les responsables de la cible, ceux dont l'adresse reste fermée à l'agent.
    async fn courrier_adresses_fermees(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        c: &CibleCourrier,
    ) -> Result<HashSet<Uuid>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let ids: Vec<Uuid> = sqlx::query_scalar(
            "SELECT DISTINCT l.personne_id FROM ent_eleve_lien l
              WHERE l.etablissement_id = $1 AND l.personne_id IS NOT NULL
                AND (l.eleve_id = $2 OR l.eleve_id IN
                     (SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND classe = $3))",
        )
        .bind(etab)
        .bind(c.eleve_id)
        .bind(c.classe.as_deref().map(str::trim))
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        drop(tx);
        self.personnes_en_conflit(etab, acteur, role, &ids).await
    }

    /// Ce que les modules savent déjà du document demandé. Rien n'est écrit.
    pub async fn courrier_preparer_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        m: &Modele,
        c: &CibleCourrier,
    ) -> Result<CourrierPrepare, EntDbError> {
        self.courrier_exiger(etab, acteur, role, m).await?;
        // E7 : un élève protégé n'existe pas pour un tiers, ni nommé ici, ni dans les listes plus bas.
        if let Some(e) = c.eleve_id {
            self.exiger_eleve_visible(etab, acteur, role, e).await?;
        }
        let jour = self.aujourdhui_etablissement(etab).await?;
        let profil = self.profil_champs(etab, acteur, role).await?;
        // R-A18 : lu avant la transaction, pour ne pas prendre une seconde connexion pendant qu'elle est ouverte.
        let fermees = self
            .courrier_adresses_fermees(etab, acteur, role, c)
            .await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let mut p = CourrierPrepare::default();
        communs(&mut tx, etab, acteur, jour, &mut p).await?;
        if let Some(e) = c.eleve_id {
            eleve(&mut tx, m, etab, e, jour, c, &fermees, &mut p).await?;
            // La période des absences ne vaut que là : ailleurs « période » désigne un trimestre ou une durée couverte.
            if m.domaine == Domaine::Assiduite {
                assiduite(&mut tx, m, etab, e, jour, c, &mut p).await?;
            }
            scolarite(&mut tx, m, etab, e, &mut p).await?;
            if m.domaine == Domaine::Finances {
                finances(&mut tx, m, etab, e, jour, c, &mut p).await?;
            }
        }
        // Chaque référence n'est lue que pour un document de son domaine : le droit sur les absences, par exemple, ne
        // donne pas à lire le motif d'une punition dans la case « Motif » d'un billet.
        let de = |d: Domaine, id: Option<Uuid>| id.filter(|_| m.domaine == d);
        if let (Some(id), Some(e)) = (de(Domaine::Discipline, c.punition_id), c.eleve_id) {
            punition(&mut tx, etab, e, id, &mut p).await?;
        }
        if let (Some(id), Some(e)) = (de(Domaine::Stages, c.convention_id), c.eleve_id) {
            stage(&mut tx, etab, e, id, &mut p).await?;
        }
        if let Some(id) = de(Domaine::Stages, c.sortie_id) {
            let ids: Vec<Uuid> = sqlx::query_scalar(
                "SELECT eleve_id FROM ent_sortie_participant WHERE etablissement_id = $1 AND sortie_id = $2",
            )
            .bind(etab)
            .bind(id)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let caches = self
                .proteges_caches_conn(&mut tx, etab, role, &profil, &ids)
                .await?;
            sortie(&mut tx, etab, id, &caches, &mut p).await?;
        }
        if let Some(classe) = c.classe.as_deref().filter(|x| !x.trim().is_empty()) {
            let ids: Vec<Uuid> = sqlx::query_scalar(
                "SELECT id FROM ent_eleve WHERE etablissement_id = $1 AND classe = $2",
            )
            .bind(etab)
            .bind(classe.trim())
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            let caches = self
                .proteges_caches_conn(&mut tx, etab, role, &profil, &ids)
                .await?;
            liste_classe(
                &mut tx,
                etab,
                classe.trim(),
                jour,
                m,
                &caches,
                &fermees,
                &mut p,
            )
            .await?;
        }
        if let Some(id) = c.agent_id {
            // Jamais de dossier d'agent sans le droit dédié, quel que soit le document demandé.
            if m.domaine != Domaine::Personnel {
                return Err(EntDbError::Forbidden);
            }
            agent(&mut tx, etab, id, jour, &mut p).await?;
        }
        if let Some(id) = de(Domaine::Conseils, c.conseil_id) {
            conseil(&mut tx, etab, id, &mut p).await?;
        }
        drop(tx);
        if let (Some(e), Domaine::Assiduite) = (c.eleve_id, m.domaine) {
            let (du, au) = periode(jour, c)?;
            let d = self.demi_journees(etab, Some(e), du, au).await?;
            let comptees = d.iter().filter(|x| x.comptee).count();
            let injustifiees = d.iter().filter(|x| x.non_justifiee).count();
            mettre(&mut p, "total_absences", comptees.to_string());
            mettre(&mut p, "total_injustifiees", injustifiees.to_string());
            mettre(&mut p, "demi_journees", injustifiees.to_string());
            if injustifiees == 0 {
                p.champs.remove("total_injustifiees");
                mettre(&mut p, "assidu", "oui");
            }
        }
        // Seuls les champs et tableaux du document sortent : une cible ne sert jamais à lire autre chose.
        p.champs.retain(|k, _| m.champs.iter().any(|x| x.cle == k));
        p.tables.retain(|k, _| m.tables.iter().any(|x| x.cle == k));
        Ok(p)
    }
}

async fn communs(
    conn: &mut PgConnection,
    etab: Uuid,
    acteur: Uuid,
    jour: NaiveDate,
    p: &mut CourrierPrepare,
) -> Result<(), EntDbError> {
    let (nom, adresse): (String, Option<String>) = sqlx::query_as(
        "SELECT COALESCE(NULLIF(btrim(pr.nom_officiel), ''), e.nom), pr.adresse
           FROM ent_etablissement e
           LEFT JOIN ent_etablissement_profil pr ON pr.etablissement_id = e.id
          WHERE e.id = $1",
    )
    .bind(etab)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?
    .unwrap_or_default();
    p.etablissement = nom.clone();
    mettre(p, "etablissement", nom.clone());
    mettre(p, "employeur", nom);
    mettre(
        p,
        "adresse_employeur",
        adresse.unwrap_or_default().replace('\n', ", "),
    );
    // Un compte peut ne pas avoir de nom affiché : on ne propose alors aucun signataire.
    let signataire: Option<Option<String>> =
        sqlx::query_scalar("SELECT display_name FROM ent_user WHERE id = $1")
            .bind(acteur)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?;
    let signataire = signataire.flatten().unwrap_or_default();
    // Le signataire proposé est la personne connectée ; elle le remplace au besoin.
    for cle in ["signataire", "chef"] {
        mettre(p, cle, signataire.clone());
    }
    let annee = crate::discipline_d1::annee_scolaire(jour);
    mettre(p, "annee", format!("{annee}-{}", annee + 1));
    p.lieu_date = format!("Le {}", jj(jour));
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn eleve(
    conn: &mut PgConnection,
    m: &Modele,
    etab: Uuid,
    id: Uuid,
    jour: NaiveDate,
    c: &CibleCourrier,
    fermees: &HashSet<Uuid>,
    p: &mut CourrierPrepare,
) -> Result<(), EntDbError> {
    let e: Option<(String, String, Option<String>, Option<NaiveDate>, Option<String>)> = sqlx::query_as(
        "SELECT prenom, nom, classe, date_naissance, ine FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let (prenom, nom, classe, naissance, ine) = e.ok_or_else(introuvable)?;
    let complet = nom_complet(&prenom, &nom);
    mettre(p, "eleve", complet.clone());
    mettre(p, "classe", classe.unwrap_or_default());
    mettre(p, "naissance", naissance.map(jj).unwrap_or_default());
    mettre(p, "ine", ine.unwrap_or_default());
    let majeur = crate::eleve_photo::majeur_ou_emancipe_tx(conn, etab, id, jour).await?;
    if !majeur {
        mettre(p, "mineur", "oui");
    }
    if naissance
        .and_then(|n| n.checked_add_months(chrono::Months::new(16 * 12)))
        .is_some_and(|s| s > jour)
    {
        mettre(p, "obligation", "oui");
    }
    let resp = responsables(conn, etab, id, fermees).await?;
    // Un contrat est remis à chaque parent : l'adresse de l'un ne se lit pas sur l'exemplaire de l'autre. Seuls un foyer à
    // adresse commune, ou un document destiné à une autorité (assiduité), portent toutes les adresses.
    let commune = resp.windows(2).all(|x| x[0].adresse == x[1].adresse);
    mettre(
        p,
        "responsables",
        resp.iter()
            .map(|r| {
                let visible = commune
                    || m.domaine == Domaine::Assiduite
                    || c.destinataire_id == Some(r.personne_id);
                if r.adresse.is_empty() || !visible {
                    r.nom.clone()
                } else {
                    format!("{}, {}", r.nom, r.adresse.join(", "))
                }
            })
            .collect::<Vec<_>>()
            .join(" ; "),
    );
    if let Some(r) = resp.first() {
        mettre(p, "responsable", r.nom.clone());
    }
    if majeur {
        // L'élève majeur est le destinataire : ses parents ne le sont que s'il est choisi de les informer.
        p.destinataire = vec![complet];
    } else {
        let choisi = match c.destinataire_id {
            Some(d) => Some(
                resp.iter()
                    .find(|r| r.personne_id == d)
                    .ok_or_else(introuvable)?,
            ),
            None => resp.first(),
        };
        if let Some(r) = choisi {
            p.destinataire = std::iter::once(r.nom.clone())
                .chain(r.adresse.clone())
                .collect();
        }
    }
    p.destinataires = resp;
    Ok(())
}

async fn scolarite(
    conn: &mut PgConnection,
    m: &Modele,
    etab: Uuid,
    eleve: Uuid,
    p: &mut CourrierPrepare,
) -> Result<(), EntDbError> {
    if m.domaine != Domaine::Scolarite {
        return Ok(());
    }
    let x: Option<(Option<NaiveDate>, Option<NaiveDate>, Option<String>)> = sqlx::query_as(
        "SELECT date_entree, date_sortie, motif_sortie FROM ent_eleve WHERE etablissement_id = $1 AND id = $2",
    )
    .bind(etab)
    .bind(eleve)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    let (entree, sortie, motif) = x.ok_or_else(introuvable)?;
    mettre(p, "entree", entree.map(jj).unwrap_or_default());
    mettre(p, "date_radiation", sortie.map(jj).unwrap_or_default());
    mettre(
        p,
        "motif",
        motif.as_deref().map(motif_de_sortie).unwrap_or_default(),
    );
    mettre(p, "sortie", sortie.map(jj).unwrap_or_default());
    if let Some(classe) = p.champs.get("classe").cloned() {
        mettre(p, "derniere_classe", classe);
    }
    Ok(())
}

/// Le code enregistré n'a pas à s'imprimer ; « autre » ou une saisie inconnue laissent la ligne à remplir.
fn motif_de_sortie(code: &str) -> &'static str {
    match code {
        "fin_de_cycle" => "Fin de cycle",
        "changement_etablissement" => "Changement d'établissement",
        "demenagement" => "Déménagement",
        "exclusion_definitive" => "Exclusion définitive",
        "abandon" => "Arrêt de la scolarité",
        "fin_obligation" => "Fin de l'obligation de scolarité",
        "instruction_famille" => "Instruction dans la famille",
        "etranger" => "Départ à l'étranger",
        _ => "",
    }
}

/// Montant en euros, à la française : « 1 234,50 € ».
fn euros(centimes: i64) -> String {
    let n = centimes.unsigned_abs();
    let entier = (n / 100).to_string();
    let mut groupe = String::new();
    for (i, c) in entier.chars().enumerate() {
        if i > 0 && (entier.len() - i).is_multiple_of(3) {
            groupe.push(' ');
        }
        groupe.push(c);
    }
    format!(
        "{}{groupe},{:02} €",
        if centimes < 0 { "-" } else { "" },
        n % 100
    )
}

fn moyen_libelle(m: &str) -> &'static str {
    match m {
        "especes" => "Espèces",
        "cheque" => "Chèque",
        "virement" => "Virement",
        "cb" => "Carte bancaire",
        "prelevement" => "Prélèvement",
        _ => "Autre",
    }
}

/// Échéances de l'année scolaire et règlements d'une année civile, sur les factures qui citent l'élève.
/// Une pièce adressée à une **autre personne** que le payeur retenu (parents séparés) n'est jamais citée.
async fn finances(
    conn: &mut PgConnection,
    m: &Modele,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
    c: &CibleCourrier,
    p: &mut CourrierPrepare,
) -> Result<(), EntDbError> {
    use chrono::Datelike as _;
    let payeur = match c.destinataire_id {
        Some(d) => Some(d),
        // Sans choix : le responsable qui paie, à défaut le premier.
        None if p.champs.contains_key("mineur") => {
            let payeurs: Vec<Uuid> = sqlx::query_scalar(
                "SELECT personne_id FROM ent_fin_payeur_compte WHERE etablissement_id = $1 AND eleve_id = $2",
            )
            .bind(etab)
            .bind(eleve)
            .fetch_all(&mut *conn)
            .await
            .map_err(db)?;
            p.destinataires
                .iter()
                .find(|d| payeurs.contains(&d.personne_id))
                .or_else(|| p.destinataires.first())
                .map(|d| d.personne_id)
        }
        // Élève majeur sans payeur choisi : lui-même ; les pièces adressées à un parent ne lui sont pas citées.
        None => sqlx::query_scalar("SELECT id FROM ent_personne WHERE etablissement_id = $1 AND eleve_id = $2 AND fusionnee_dans IS NULL ORDER BY id LIMIT 1")
            .bind(etab)
            .bind(eleve)
            .fetch_optional(&mut *conn)
            .await
            .map_err(db)?,
    };
    if let Some(d) = payeur.and_then(|id| p.destinataires.iter().find(|d| d.personne_id == id)) {
        // Le document part à la personne dont il cite les pièces, même pour un élève majeur.
        let (nom, adresse) = (d.nom.clone(), d.adresse.clone());
        p.destinataire = std::iter::once(nom.clone()).chain(adresse).collect();
        mettre(p, "responsable", nom);
    } else if c.destinataire_id.is_some() {
        return Err(introuvable());
    }
    const FACTURES: &str = "f.etablissement_id = $1 AND f.type_piece = 'facture' AND f.statut IN ('emise', 'soldee')
        AND EXISTS (SELECT 1 FROM ent_fac_ligne l
                     WHERE l.etablissement_id = f.etablissement_id AND l.facture_id = f.id AND l.eleve_id = $2)
        AND NOT EXISTS (SELECT 1 FROM ent_fin_compte k
                         WHERE k.etablissement_id = f.etablissement_id AND k.id = f.compte_id
                           AND CASE k.type_debiteur
                                 WHEN 'personne' THEN k.personne_id IS DISTINCT FROM $3::uuid
                                 -- Compte d'un foyer : être du foyer ne suffit pas. Il faut le payer, ou avoir le partage de
                                 -- chacun des enfants cités sur la pièce (comptes propres et partages : migration 6456).
                                 WHEN 'foyer' THEN NOT EXISTS (
                                     SELECT 1 FROM ent_fin_payeur_compte y
                                      WHERE y.etablissement_id = k.etablissement_id AND y.personne_id = $3::uuid
                                        AND y.foyer_id = k.foyer_id)
                                     AND (NOT EXISTS (
                                            SELECT 1 FROM ent_eleve_lien_finances v
                                             WHERE v.etablissement_id = k.etablissement_id AND v.personne_id = $3::uuid
                                               AND v.foyer_id = k.foyer_id AND v.eleve_id = $2)
                                          OR EXISTS (
                                            SELECT 1 FROM ent_fac_ligne o
                                             WHERE o.etablissement_id = f.etablissement_id AND o.facture_id = f.id
                                               AND NOT EXISTS (
                                                    SELECT 1 FROM ent_eleve_lien_finances w
                                                     WHERE w.etablissement_id = k.etablissement_id
                                                       AND w.personne_id = $3::uuid AND w.foyer_id = k.foyer_id
                                                       AND w.eleve_id = o.eleve_id)))
                                 ELSE true
                               END)";

    let debut_annee = crate::discipline_d1::annee_scolaire(c.au.unwrap_or(jour));
    let (du, au) = (
        NaiveDate::from_ymd_opt(debut_annee, 9, 1).ok_or_else(introuvable)?,
        NaiveDate::from_ymd_opt(debut_annee + 1, 8, 31).ok_or_else(introuvable)?,
    );
    let echeances: Vec<(NaiveDate, String, String, i64)> = sqlx::query_as(&format!(
        "SELECT x.date_echeance, x.libelle, f.numero, x.montant_centimes
           FROM ent_fac_echeance x
           JOIN ent_fac_facture f ON f.etablissement_id = x.etablissement_id AND f.id = x.facture_id
          WHERE {FACTURES} AND x.date_echeance BETWEEN $4 AND $5
          ORDER BY x.date_echeance, f.numero, x.rang"
    ))
    .bind(etab)
    .bind(eleve)
    .bind(payeur)
    .bind(du)
    .bind(au)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    let total_du: i64 = echeances.iter().map(|x| x.3).sum();
    if !echeances.is_empty() {
        mettre(p, "total_du", euros(total_du));
    }
    // La table du même nom de l'accord d'étalement se remplit à la main.
    if m.code == "echeancier_paiement" {
        p.tables.insert(
            "echeances".into(),
            echeances
                .into_iter()
                .map(|(d, l, n, m)| vec![jj(d), l, n, euros(m)])
                .collect(),
        );
    }

    // Une attestation sert à la déclaration de revenus : au premier semestre, l'année écoulée.
    let civile = c.au.map(|d| d.year()).unwrap_or_else(|| {
        if jour.month() <= 6 {
            jour.year() - 1
        } else {
            jour.year()
        }
    });
    let reglements: Vec<(NaiveDate, String, String, i64)> = sqlx::query_as(&format!(
        "SELECT (x.encaisse_at AT TIME ZONE 'Europe/Paris')::date, x.moyen, f.numero, x.montant_centimes
           FROM ent_fac_encaissement x
           JOIN ent_fac_facture f ON f.etablissement_id = x.etablissement_id AND f.id = x.facture_id
          WHERE {FACTURES}
            AND EXTRACT(YEAR FROM x.encaisse_at AT TIME ZONE 'Europe/Paris') = $4
          ORDER BY x.encaisse_at, f.numero"
    ))
    .bind(etab)
    .bind(eleve)
    .bind(payeur)
    .bind(civile)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    mettre(p, "annee_civile", civile.to_string());
    // Sans règlement, pas de total : le document n'est pas produit sur une somme nulle.
    if !reglements.is_empty() {
        mettre(
            p,
            "total_regle",
            euros(reglements.iter().map(|x| x.3).sum()),
        );
    }
    p.tables.insert(
        "reglements".into(),
        reglements
            .into_iter()
            .map(|(d, m, n, v)| vec![jj(d), moyen_libelle(&m).to_string(), n, euros(v)])
            .collect(),
    );
    if matches!(m.code, "situation_compte" | "accord_etalement") {
        // Même calcul que la fiche facture : règlements encaissés et avoirs imputés, y compris un avoir d'une autre facture.
        let factures: Vec<(String, i64, i64)> = sqlx::query_as(&format!(
            "SELECT f.numero, f.total_centimes,
                    (COALESCE((SELECT sum(x.montant_centimes) FROM ent_fac_encaissement x
                        WHERE x.etablissement_id = f.etablissement_id AND x.facture_id = f.id), 0)
                     + COALESCE((SELECT sum(l.montant_centimes) FROM ent_fin_lettrage l
                        WHERE l.etablissement_id = f.etablissement_id AND l.facture_id = f.id
                          AND l.piece = 'avoir'), 0))::bigint
               FROM ent_fac_facture f
              WHERE {FACTURES}
              ORDER BY f.numero"
        ))
        .bind(etab)
        .bind(eleve)
        .bind(payeur)
        .fetch_all(&mut *conn)
        .await
        .map_err(db)?;
        if !factures.is_empty() {
            let du: i64 = factures.iter().map(|x| x.1).sum();
            let paye: i64 = factures.iter().map(|x| x.2).sum();
            let reste: i64 = factures.iter().map(|x| (x.1 - x.2).max(0)).sum();
            mettre(p, "total_facture", euros(du));
            mettre(p, "total_regle", euros(paye));
            mettre(p, "reste", euros(reste));
        }
        if m.code == "situation_compte" {
            p.tables.insert(
                "factures".into(),
                factures
                    .into_iter()
                    .map(|(n, du, paye)| vec![n, euros(du), euros(paye), euros((du - paye).max(0))])
                    .collect(),
            );
        }
    }
    if m.code == "mandat_prelevement" {
        let ics: Option<Option<String>> = sqlx::query_scalar(
            "SELECT crediteur_ics FROM ent_fin_parametres WHERE etablissement_id = $1",
        )
        .bind(etab)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
        mettre(p, "ics", ics.flatten().unwrap_or_default());
        if let Some(d) = p
            .destinataires
            .iter()
            .find(|d| Some(d.personne_id) == payeur)
        {
            let (nom, adresse) = (d.nom.clone(), d.adresse.join(", "));
            mettre(p, "debiteur", nom);
            mettre(p, "adresse_debiteur", adresse);
        }
    }
    Ok(())
}

async fn assiduite(
    conn: &mut PgConnection,
    m: &Modele,
    etab: Uuid,
    eleve: Uuid,
    jour: NaiveDate,
    c: &CibleCourrier,
    p: &mut CourrierPrepare,
) -> Result<(), EntDbError> {
    let (du, au) = periode(jour, c)?;
    mettre(p, "periode", format!("du {} au {}", jj(du), jj(au)));
    let absences: Vec<(NaiveDate, NaiveDate, Option<String>, String)> = sqlx::query_as(
        // R-AS22 : le texte écrit par une famille ne sort pas sur un document qui peut être remis à l'autre responsable.
        "SELECT a.debut, a.fin,
                CASE WHEN EXISTS (SELECT 1 FROM ent_eleve_lien l JOIN ent_personne pe
                                    ON pe.etablissement_id = l.etablissement_id AND pe.id = l.personne_id
                                   WHERE l.etablissement_id = a.etablissement_id AND l.eleve_id = a.eleve_id
                                     AND pe.user_id = a.justifie_par_user_id)
                       OR EXISTS (SELECT 1 FROM ent_eleve_compte k
                                   WHERE k.etablissement_id = a.etablissement_id AND k.eleve_id = a.eleve_id
                                     AND k.user_id = a.justifie_par_user_id)
                     THEN NULL ELSE a.motif_justif END,
                a.statut
           FROM ent_absence a
          WHERE a.etablissement_id = $1 AND a.eleve_id = $2 AND a.debut <= $4 AND a.fin >= $3 ORDER BY a.debut, a.id",
    )
    .bind(etab)
    .bind(eleve)
    .bind(du)
    .bind(au)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    // Les absences « présent finalement » n'existent pas ; les rappels et signalements ne citent que les non justifiées.
    let seules_injustifiees = !matches!(m.code, "releve_absences");
    let lignes: Vec<BTreeMap<&str, String>> = absences
        .iter()
        .filter(|(_, _, _, statut)| {
            statut != "annulee_present" && !(seules_injustifiees && statut == "justifiee")
        })
        .map(|(d, f, motif, statut)| {
            let quand = if d == f {
                jj(*d)
            } else {
                format!("du {} au {}", jj(*d), jj(*f))
            };
            BTreeMap::from([
                ("Date", quand),
                ("Motif", motif.clone().unwrap_or_default()),
                ("Motif reçu", motif.clone().unwrap_or_default()),
                (
                    "Justifiée",
                    if statut == "justifiee" { "oui" } else { "non" }.to_string(),
                ),
            ])
        })
        .collect();
    ranger(m, "absences", lignes, p);
    let retards: Vec<(NaiveDate, Option<i32>, Option<String>)> = sqlx::query_as(
        "SELECT jour, minutes, motif FROM ent_retard
          WHERE etablissement_id = $1 AND eleve_id = $2 AND jour BETWEEN $3 AND $4 ORDER BY jour, created_at",
    )
    .bind(etab)
    .bind(eleve)
    .bind(du)
    .bind(au)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    mettre(p, "total_retards", retards.len().to_string());
    mettre(p, "nombre", retards.len().to_string());
    let lignes = retards
        .into_iter()
        .map(|(j, min, motif)| {
            BTreeMap::from([
                ("Date", jj(j)),
                ("Minutes", min.map(|x| x.to_string()).unwrap_or_default()),
                ("Motif", motif.unwrap_or_default()),
            ])
        })
        .collect();
    ranger(m, "retards", lignes, p);
    Ok(())
}

/// Range des lignes selon les colonnes du document ; une colonne inconnue reste vide (à remplir).
fn ranger(m: &Modele, cle: &str, lignes: Vec<BTreeMap<&str, String>>, p: &mut CourrierPrepare) {
    let Some(t) = m.tables.iter().find(|t| t.cle == cle) else {
        return;
    };
    let v = lignes
        .into_iter()
        .map(|l| {
            t.colonnes
                .iter()
                .map(|c| l.get(c).cloned().unwrap_or_default())
                .collect()
        })
        .collect();
    p.tables.insert(cle.into(), v);
}

/// Sans période : depuis le début du mois (le seuil légal se compte dans le mois).
fn periode(jour: NaiveDate, c: &CibleCourrier) -> Result<(NaiveDate, NaiveDate), EntDbError> {
    let au = c.au.unwrap_or(jour);
    let du =
        c.du.unwrap_or_else(|| au - chrono::Days::new(u64::from(chrono::Datelike::day0(&au))));
    if du > au || (au - du).num_days() > 400 {
        return Err(EntDbError::SaisieInvalide(
            "période inversée ou trop longue",
        ));
    }
    Ok((du, au))
}

async fn punition(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    id: Uuid,
    p: &mut CourrierPrepare,
) -> Result<(), EntDbError> {
    #[derive(sqlx::FromRow)]
    struct Ligne {
        libelle: String,
        faits_le: NaiveDate,
        motif: String,
        jour: Option<NaiveDate>,
        heure: Option<String>,
        lieu: Option<String>,
        travail: Option<String>,
        echeance: Option<NaiveDate>,
        duree_minutes: Option<i16>,
        par: Option<String>,
    }
    // Socle 13 (D2) : `motif_famille` seulement, jamais le motif interne. Une retenue prend le jour et l'heure de sa séance.
    let x: Option<Ligne> = sqlx::query_as(
        "SELECT t.libelle, ent_aujourdhui_etab(u.etablissement_id, u.donnee_le) AS faits_le, u.motif_famille AS motif,
                (s.debut AT TIME ZONE z.fuseau)::date AS jour, s.lieu, u.travail, u.echeance,
                to_char(s.debut AT TIME ZONE z.fuseau, 'HH24 \"h\" MI') AS heure, u.duree_minutes, d.display_name AS par
           FROM ent_dis_punition u
           JOIN ent_dis_punition_type t ON t.etablissement_id = u.etablissement_id AND t.id = u.type_id
           CROSS JOIN LATERAL (SELECT COALESCE((SELECT fuseau FROM ent_etablissement_parametre
                                                 WHERE etablissement_id = u.etablissement_id), 'Europe/Paris') AS fuseau) z
           LEFT JOIN LATERAL (
                SELECT q.debut, COALESCE(sa.libelle, q.lieu_texte) AS lieu FROM ent_dis_retenue_affectation a
                  JOIN ent_dis_retenue_seance q ON q.etablissement_id = a.etablissement_id AND q.id = a.seance_id
                  LEFT JOIN ent_salle sa ON sa.etablissement_id = q.etablissement_id AND sa.id = q.salle_id
                 WHERE a.etablissement_id = u.etablissement_id AND a.punition_id = u.id AND a.fin_le IS NULL
                 ORDER BY q.debut DESC LIMIT 1) s ON true
           LEFT JOIN ent_user d ON d.id = u.donnee_par
          WHERE u.etablissement_id = $1 AND u.eleve_id = $2 AND u.id = $3 AND u.etat NOT IN ('annulee', 'levee')
            AND u.purge_le IS NULL",
    )
    .bind(etab)
    .bind(eleve)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    let x = x.ok_or_else(introuvable)?;
    mettre(p, "punition", x.libelle);
    mettre(p, "faits_le", jj(x.faits_le));
    mettre(p, "motif", x.motif);
    mettre(p, "date", x.jour.map(jj).unwrap_or_default());
    let duree = x.duree_minutes.map(|d| format!("durée : {d} minutes"));
    let heure: Vec<String> = x.heure.into_iter().chain(duree).collect();
    mettre(p, "heure", heure.join(", "));
    mettre(p, "lieu", x.lieu.unwrap_or_default());
    let travail = match (x.travail, x.echeance) {
        (Some(t), Some(d)) => format!("{t} (pour le {})", jj(d)),
        (Some(t), None) => t,
        (None, Some(d)) => format!("à rendre le {}", jj(d)),
        (None, None) => String::new(),
    };
    mettre(p, "travail", travail);
    mettre(p, "par", x.par.unwrap_or_default());
    Ok(())
}

async fn stage(
    conn: &mut PgConnection,
    etab: Uuid,
    eleve: Uuid,
    id: Uuid,
    p: &mut CourrierPrepare,
) -> Result<(), EntDbError> {
    let x: Option<(String, Option<String>, String, NaiveDate, NaiveDate, Option<String>, DateTime<Utc>)> = sqlx::query_as(
        "SELECT e.raison_sociale, e.siret, e.adresse, s.debut, s.fin, s.tuteur_nom, s.created_at
           FROM ent_convention_stage s
           JOIN ent_entreprise e ON e.etablissement_id = s.etablissement_id AND e.id = s.entreprise_id
          WHERE s.etablissement_id = $1 AND s.eleve_id = $2 AND s.id = $3",
    )
    .bind(etab)
    .bind(eleve)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    let (entreprise, siret, adresse, debut, fin, tuteur, cree) = x.ok_or_else(introuvable)?;
    mettre(p, "entreprise", entreprise);
    mettre(p, "siret", siret.unwrap_or_default());
    mettre(p, "adresse_entreprise", adresse);
    mettre(p, "debut", jj(debut));
    mettre(p, "fin", jj(fin));
    mettre(p, "tuteur", tuteur.unwrap_or_default());
    mettre(p, "signee_le", jj(cree.date_naive()));
    Ok(())
}

async fn sortie(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    caches: &HashSet<Uuid>,
    p: &mut CourrierPrepare,
) -> Result<(), EntDbError> {
    let x: Option<(String, String, Option<String>, Option<String>, DateTime<Utc>, DateTime<Utc>, Option<String>, Option<String>, String)> =
        sqlx::query_as(
            "SELECT s.titre, s.nature, s.destination_libelle, s.pays, s.debut, s.fin, pe.prenom, pe.nom, s.destination
               FROM ent_sortie s
               LEFT JOIN ent_personne pe ON pe.etablissement_id = s.etablissement_id AND pe.id = s.porteur_personne_id
              WHERE s.etablissement_id = $1 AND s.id = $2",
        )
        .bind(etab)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await
        .map_err(db)?;
    let (titre, nature, lieu, pays, debut, fin, prenom, nom, zone) = x.ok_or_else(introuvable)?;
    let fuseau: String = sqlx::query_scalar("SELECT to_char($1::timestamptz AT TIME ZONE 'Europe/Paris', 'DD/MM/YYYY \"à\" HH24\"h\"MI')")
        .bind(debut)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    let retour: String = sqlx::query_scalar("SELECT to_char($1::timestamptz AT TIME ZONE 'Europe/Paris', 'DD/MM/YYYY \"à\" HH24\"h\"MI')")
        .bind(fin)
        .fetch_one(&mut *conn)
        .await
        .map_err(db)?;
    mettre(p, "intitule", titre);
    mettre(
        p,
        "destination",
        [lieu, pays]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(", "),
    );
    mettre(p, "depart", fuseau.clone());
    mettre(p, "retour", retour);
    mettre(p, "date", fuseau);
    mettre(
        p,
        if nature == "obligatoire" {
            "obligatoire"
        } else {
            "facultative"
        },
        "oui",
    );
    if zone == "etranger" || zone == "frontalier" {
        mettre(p, "etranger", "oui");
    }
    mettre(
        p,
        "responsable",
        nom.map(|n| nom_complet(prenom.as_deref().unwrap_or(""), &n))
            .unwrap_or_default(),
    );
    let participants: Vec<(Uuid, String, String, Option<String>)> = sqlx::query_as(
        "SELECT e.id, e.nom, e.prenom, e.classe FROM ent_sortie_participant x
           JOIN ent_eleve e ON e.etablissement_id = x.etablissement_id AND e.id = x.eleve_id
          WHERE x.etablissement_id = $1 AND x.sortie_id = $2
            AND x.etat IN ('inscrit', 'pret', 'bloque', 'parti', 'rentre', 'remis', 'parti_seul_autorise')
          ORDER BY e.nom, e.prenom, e.id",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    // L'effectif compte tout le monde : personne ne doit être oublié au départ ni au retour.
    mettre(p, "effectif", participants.len().to_string());
    let (masques, participants): (Vec<_>, Vec<_>) = participants
        .into_iter()
        .partition(|x| caches.contains(&x.0));
    let mut classes: Vec<String> = participants.iter().filter_map(|x| x.3.clone()).collect();
    classes.sort();
    classes.dedup();
    mettre(p, "classe", classes.join(", "));
    let mut lignes: Vec<Vec<String>> = participants
        .into_iter()
        .map(|(_, n, pr, cl)| {
            vec![
                n.to_uppercase(),
                pr,
                cl.unwrap_or_default(),
                String::new(),
                String::new(),
            ]
        })
        .collect();
    if !masques.is_empty() {
        let mut l = vec![String::new(); 5];
        l[0] = non_affiches(masques.len());
        lignes.push(l);
    }
    p.tables.insert("participants".into(), lignes);
    Ok(())
}

fn non_affiches(n: usize) -> String {
    format!("{n} élève(s) non affiché(s), voir la direction")
}

#[allow(clippy::too_many_arguments)]
async fn liste_classe(
    conn: &mut PgConnection,
    etab: Uuid,
    classe: &str,
    jour: NaiveDate,
    m: &Modele,
    caches: &HashSet<Uuid>,
    fermees: &HashSet<Uuid>,
    p: &mut CourrierPrepare,
) -> Result<(), EntDbError> {
    let mut eleves: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT id, nom, prenom FROM ent_eleve
          WHERE etablissement_id = $1 AND classe = $2 AND status = 'actif' ORDER BY nom, prenom, id",
    )
    .bind(etab)
    .bind(classe)
    .fetch_all(&mut *conn)
    .await
    .map_err(db)?;
    // Élèves protégés : leur nom ne s'imprime pas pour un tiers. Sur la liste d'appel de secours, leur nombre reste compté
    // et signalé (une évacuation ne doit oublier personne) ; sur les autres listes ils sont simplement absents.
    let total = eleves.len();
    eleves.retain(|e| !caches.contains(&e.0));
    let masques = total - eleves.len();
    let secours = m.code == "appel_secours";
    mettre(p, "classe", classe);
    mettre(p, "selection", format!("Classe {classe}"));
    mettre(
        p,
        "effectif",
        (if secours { total } else { eleves.len() }).to_string(),
    );
    if m.code == "appel_secours" {
        mettre(p, "date", jj(jour));
    }
    let lignes = eleves.iter().enumerate().map(|(i, (_, nom, prenom))| {
        let mut l = vec![(i + 1).to_string(), nom.to_uppercase(), prenom.clone()];
        if m.code == "appel_secours" {
            l.remove(0);
        }
        let n = m
            .tables
            .iter()
            .find(|t| t.cle == "eleves")
            .map(|t| t.colonnes.len())
            .unwrap_or(l.len());
        l.resize(n, String::new());
        l
    });
    let mut lignes: Vec<Vec<String>> = lignes.collect();
    if secours && masques > 0 {
        let colonnes = m
            .tables
            .iter()
            .find(|t| t.cle == "eleves")
            .map(|t| t.colonnes.len())
            .unwrap_or(1);
        let mut l = vec![String::new(); colonnes];
        l[0] = non_affiches(masques);
        lignes.push(l);
    }
    p.tables.insert("eleves".into(), lignes);
    if m.code == "etiquettes_adresses" {
        let mut adresses: Vec<Vec<String>> = Vec::new();
        for (id, _, _) in &eleves {
            for r in responsables(conn, etab, *id, fermees).await? {
                if r.adresse.is_empty() {
                    continue;
                }
                let ville = r.adresse.last().cloned().unwrap_or_default();
                let rue = r.adresse[..r.adresse.len() - 1].join(", ");
                let ligne = vec![r.nom, rue, ville];
                // Une fratrie ou deux parents à la même adresse ne donnent pas deux fois la même étiquette.
                if !adresses.contains(&ligne) {
                    adresses.push(ligne);
                }
            }
        }
        p.tables.insert("adresses".into(), adresses);
    }
    Ok(())
}

async fn agent(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    jour: NaiveDate,
    p: &mut CourrierPrepare,
) -> Result<(), EntDbError> {
    let x: Option<(Option<String>, Option<String>, String, Option<String>, bool)> = sqlx::query_as(
        "SELECT pe.civilite, pe.prenom, pe.nom, pe.adresse,
                EXISTS (SELECT 1 FROM ent_adresse_protegee a
                         WHERE a.etablissement_id = pe.etablissement_id AND a.personne_id = pe.id)
           FROM ent_agent a JOIN ent_personne pe ON pe.etablissement_id = a.etablissement_id AND pe.id = a.personne_id
          WHERE a.etablissement_id = $1 AND a.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(&mut *conn)
    .await
    .map_err(db)?;
    let (civ, prenom, nom, adresse, protegee) = x.ok_or_else(introuvable)?;
    let complet = format!(
        "{}{}",
        civilite(civ.as_deref()),
        nom_complet(prenom.as_deref().unwrap_or(""), &nom)
    );
    mettre(p, "agent", complet.clone());
    mettre(p, "accompagnateur", complet.clone());
    let lignes = if protegee {
        Vec::new()
    } else {
        lignes_adresse(adresse.as_deref())
    };
    mettre(p, "adresse_agent", lignes.join(", "));
    p.destinataire = std::iter::once(complet).chain(lignes).collect();
    let engagements: Vec<(NaiveDate, Option<NaiveDate>, String)> = sqlx::query_as(
        "SELECT du, au, nature FROM ent_agent_engagement WHERE etablissement_id = $1 AND agent_id = $2 ORDER BY du",
    )
    .bind(etab)
    .bind(id)
    .fetch_all(conn)
    .await
    .map_err(db)?;
    let en_cours = engagements
        .iter()
        .rev()
        .find(|(du, au, _)| *du <= jour && au.is_none_or(|a| a >= jour));
    if let Some((du, au, _)) = en_cours.or(engagements.last()) {
        mettre(p, "depuis", jj(*du));
        mettre(p, "jusqu_au", au.map(jj).unwrap_or_default());
        mettre(p, "fin", au.map(jj).unwrap_or_default());
    }
    if let Some((du, _, _)) = engagements.first() {
        mettre(p, "entree", jj(*du));
        mettre(p, "debut", jj(*du));
    }
    if let Some(au) = engagements.last().and_then(|e| e.1) {
        mettre(p, "sortie", jj(au));
    }
    p.tables.insert(
        "emplois".into(),
        engagements
            .into_iter()
            .map(|(du, au, _)| vec![String::new(), jj(du), au.map(jj).unwrap_or_default()])
            .collect(),
    );
    Ok(())
}

async fn conseil(
    conn: &mut PgConnection,
    etab: Uuid,
    id: Uuid,
    p: &mut CourrierPrepare,
) -> Result<(), EntDbError> {
    let x: Option<(String, String, NaiveDate, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT c.classe, c.periode_libelle, c.jour, c.heure::text, c.lieu FROM ent_conseil_classe c
          WHERE c.etablissement_id = $1 AND c.id = $2",
    )
    .bind(etab)
    .bind(id)
    .fetch_optional(conn)
    .await
    .map_err(db)?;
    let (classe, periode, jour, heure, lieu) = x.ok_or_else(introuvable)?;
    mettre(p, "classe", classe);
    mettre(p, "periode", periode);
    mettre(p, "date", jj(jour));
    mettre(
        p,
        "heure",
        heure
            .unwrap_or_default()
            .chars()
            .take(5)
            .collect::<String>(),
    );
    mettre(p, "lieu", lieu.unwrap_or_default());
    Ok(())
}
