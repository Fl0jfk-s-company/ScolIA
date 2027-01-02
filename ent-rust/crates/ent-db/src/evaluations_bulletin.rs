//! Bulletins périodiques versionnés et exports de livrets (socle 2, lot S2-7 :
//! EVA-10, EVA-12, EVA-13, EVA-14).
//!
//! - Génération : période **fermée** ; une version = un instantané JSON figé + un PDF
//!   dérivé ; une nouvelle version n'est créée que si le fond a changé (empreinte),
//!   avec un **motif** obligatoire à partir de la version 2 ; la base interdit de
//!   modifier ou supprimer une version (déclencheur `ent_trg_bulletin_immuable`).
//! - Publication : la version remplace la précédente publiée, est **archivée** dans le
//!   dossier de l'élève (tiroir famille) et l'événement `note.bulletin_publie` part dans
//!   la même transaction (outbox) ; le consommateur `d6.evaluations` notifie les
//!   responsables autorisés (`peut_voir_notes`, lien actif) et l'élève.
//! - Lecture : personnel avec `notes.lire` sur l'élève (toutes les versions) ; familles et
//!   élève : la version **publiée** seulement.
//! - Exports LSU / LSL : format **documenté** non validé contre le XSD officiel [NV] ;
//!   chaque export est tracé (`ent_eva_export`, événement `export.realise`).

use std::collections::HashMap;

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use domain_eleve::evaluation::{
    format_fr, rendre_lsl_xml, rendre_lsu_xml, xml_bien_forme, LivretBilanCycle, LivretEleve,
    LivretMatiere, LivretPeriode, AVERTISSEMENT_LIVRETS,
};
use domain_eleve::NotePeriodeStatut;
use ent_auth::{Action, Role};
use ent_events::{types, AggregateKind, MetierEventDraft};
use ent_object::ObjectStore;
use ent_pdf::{Align, Colonne, Document, Ligne, Meta, Tableau};
use ent_types::evaluations::{
    BulletinConseilDto, BulletinContenuDto, BulletinDetailDto, BulletinDto, BulletinLigneDto,
    DemandeATraiterDto, DemandeExplicationDto, DemandeExplicationSaisieDto, ExportLivretDto, ReponseDemandeDto, GenererBulletinsBody, PublierBulletinsBody, RapportBulletinsDto,
    BilanCycleBulletinDto, ProjetBulletinDto, RubriquesBulletinDto, StageBulletinDto,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use ent_types::bulletin_reglages::PresentationBulletinDto;

use crate::bulletin_reglages::{libelle_decision, libelle_mention};
use crate::evaluations::{
    conflit, db, introuvable, refus, statut_periode_classe_tx, texte_borne, types_eva, CalculClasse,
};
use crate::outbox::Publier;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

/// Vide la rubrique « accompagnements » de l'instantané ; `true` s'il y avait quelque chose à retirer.
fn retirer_accompagnements(contenu: &mut serde_json::Value) -> bool {
    contenu
        .get_mut("rubriques")
        .and_then(|r| r.as_object_mut())
        .and_then(|r| r.remove("accompagnements"))
        .and_then(|v| v.as_array().map(|a| !a.is_empty()))
        .unwrap_or(false)
}

/// « Accompagnements » (PAP, PPS…) : exemplaire de la famille (élève compris) seulement (R-V37) ; parmi le personnel, la nature
/// d'un dispositif n'est servie qu'à la direction et à l'infirmerie (DINC-04).
fn lit_les_accompagnements(role: &str) -> bool {
    matches!(Role::parse(role), Some(Role::Parent | Role::Eleve | Role::Direction | Role::Infirmerie))
}

/// Retire la rubrique « accompagnements » à qui ne doit pas la lire ; `true` si l'instantané a changé.
pub(crate) fn taire_accompagnements(role: &str, contenu: &mut serde_json::Value) -> bool {
    !lit_les_accompagnements(role) && retirer_accompagnements(contenu)
}

fn empreinte(octets: &[u8]) -> String {
    let h = Sha256::digest(octets);
    h.iter().map(|b| format!("{b:02x}")).collect()
}

fn moy(x: Option<f64>) -> String {
    x.map(format_fr).unwrap_or_else(|| "—".into())
}

/// PDF du bulletin (le PDF ne contient que l'instantané), mis en page par la brique `ent-pdf` :
/// accents lisibles, tableau des moyennes à en-tête répété sur chaque page.
pub(crate) fn rendre_bulletin_pdf(c: &BulletinContenuDto, habillage: Option<&ent_pdf::Habillage>) -> Vec<u8> {
    rendre_bulletin_pdf_mention(c, None, habillage)
}

/// Même PDF, avec une mention en tête (lot V15 : « Duplicata délivré le … », « Bulletin rectifié »). Le fond reste
/// l'instantané immuable : seule la mention s'ajoute.
pub(crate) fn rendre_bulletin_pdf_mention(
    c: &BulletinContenuDto,
    mention: Option<&str>,
    habillage: Option<&ent_pdf::Habillage>,
) -> Vec<u8> {
    // Présentation réglable : la trame. Sinon (bulletin antérieur), l'ancienne mise en page ci-dessous, qui sert
    // aussi de repli si la trame refusait le modèle (contrôlé à la génération).
    if c.presentation.is_some() {
        if let Ok(pdf) = crate::bulletin_reglages::rendre(c, domain_eleve::bulletin_trame::Exemplaire::Famille, mention, habillage) {
            return pdf;
        }
    }
    let mut d = Document::new(Meta {
        titre: format!("Bulletin — {} {} — {}", c.eleve_prenom, c.eleve_nom, c.periode_libelle),
        auteur: c.etablissement.clone(),
        creation: None,
    })
    .avec_en_tete(&format!("{} — Bulletin scolaire", c.etablissement))
    .avec_pied(&format!("Bulletin — version {}", c.version));
    d.titre("Bulletin scolaire");
    d.paragraphe(&format!(
        "{} — {} au {}",
        c.periode_libelle,
        c.date_debut.format("%d/%m/%Y"),
        c.date_fin.format("%d/%m/%Y")
    ));
    d.paragraphe(&format!("Élève : {} {} · Classe : {}", c.eleve_prenom, c.eleve_nom, c.classe));
    d.paragraphe(&format!("Version {}", c.version));
    if let Some(m) = mention {
        d.sous_titre(m);
    }
    if let Some(m) = &c.motif {
        d.paragraphe(&format!("Motif de la nouvelle version : {m}"));
    }
    d.sous_titre("Matières");
    let annee_generale = c.presentation.as_ref().and_then(|p| p.moyenne_annuelle);
    let avec_annee = annee_generale.is_some() || c.lignes.iter().any(|l| l.moyenne_annuelle.is_some());
    let mut colonnes = vec![
        Colonne::new("Matière", 3.2, Align::Gauche),
        Colonne::new("Coef.", 1.1, Align::Droite),
        Colonne::new("Élève", 1.4, Align::Droite),
        Colonne::new("Classe", 1.4, Align::Droite),
        Colonne::new("Min.", 1.2, Align::Droite),
        Colonne::new("Max.", 1.2, Align::Droite),
        Colonne::new("Appréciation", 5.0, Align::Gauche),
    ];
    if avec_annee {
        colonnes.insert(3, Colonne::new("Année", 1.4, Align::Droite));
    }
    let mut t = Tableau::new(colonnes);
    for x in &c.lignes {
        let mut cases = vec![
            x.matiere.clone(),
            format_fr(x.coef),
            moy(x.moyenne),
            moy(x.moyenne_classe),
            moy(x.min),
            moy(x.max),
            x.appreciation.clone().unwrap_or_default(),
        ];
        if avec_annee {
            cases.insert(3, moy(x.moyenne_annuelle));
        }
        t.lignes.push(Ligne::new(cases));
    }
    let mut cases = vec![
        "Moyenne générale".to_string(),
        String::new(),
        moy(c.moyenne_generale),
        moy(c.moyenne_generale_classe),
        String::new(),
        String::new(),
        String::new(),
    ];
    if avec_annee {
        cases.insert(3, moy(annee_generale));
    }
    t.lignes.push(Ligne::grasse(cases));
    d.tableau(&t);
    d.paragraphe(&format!(
        "Vie scolaire : {} absence(s) dont {} non justifiée(s), {} retard(s)",
        c.absences, c.absences_non_justifiees, c.retards
    ));
    if let Some(a) = &c.appreciation_generale {
        d.sous_titre("Appréciation générale");
        d.paragraphe(a);
    }
    if let Some(cs) = &c.conseil {
        d.sous_titre("Conseil de classe");
        if !cs.appreciation.is_empty() {
            d.paragraphe(&cs.appreciation);
        }
        if let Some(m) = cs.mention.as_deref().map(libelle_mention).filter(|s| !s.is_empty()) {
            d.paragraphe(&format!("Mention : {m}"));
        }
        if let Some(x) = cs.decision_code.as_deref().map(libelle_decision).filter(|s| !s.is_empty()) {
            d.paragraphe(&format!("Décision : {x}"));
        }
        if let Some(a) = &cs.avis_orientation {
            d.paragraphe(&format!("Avis d'orientation : {a}"));
        }
    }
    d.espace(8.0);
    d.paragraphe(&format!(
        "Moyennes arrondies ({}) ; absent, dispensé et non noté exclus du calcul.",
        c.arrondi
    ));
    d.octets()
}

type BulletinTuple = (
    Uuid,
    Uuid,
    String,
    String,
    Uuid,
    i32,
    String,
    String,
    DateTime<Utc>,
    Option<DateTime<Utc>>,
    Option<String>,
);

const SELECT_BULLETIN: &str = "SELECT b.id, b.eleve_id, e.nom, e.prenom, b.periode_id, b.version, b.statut,
        b.empreinte, b.genere_le, b.publie_le, b.motif
   FROM ent_bulletin b
   JOIN ent_eleve e ON e.id = b.eleve_id AND e.etablissement_id = b.etablissement_id
  WHERE b.etablissement_id = $1";

fn bulletin_de(t: BulletinTuple) -> BulletinDto {
    BulletinDto {
        id: t.0,
        eleve_id: t.1,
        eleve_nom: t.2,
        eleve_prenom: t.3,
        periode_id: t.4,
        version: t.5,
        statut: t.6,
        empreinte: t.7,
        genere_le: t.8,
        publie_le: t.9,
        motif: t.10,
        explication_possible: true,
    }
}

struct Complements {
    professeurs: HashMap<(Uuid, Uuid), String>,
    professeur_principal: Option<String>,
    precedents: HashMap<Uuid, BulletinContenuDto>,
    derniere_periode: bool,
}

/// Ce que les autres domaines savent de la période, avant le tri par les cases du réglage.
#[derive(Default)]
struct Rubriques {
    /// Éléments travaillés, par matière.
    elements: HashMap<Uuid, String>,
    /// Synthèses de compétences validées, par (élève, matière).
    syntheses: HashMap<(Uuid, Uuid), String>,
    par_eleve: HashMap<Uuid, RubriquesBulletinDto>,
    /// Activités périscolaires (PS10), imprimées avec les projets si la case est cochée.
    activites: HashMap<Uuid, Vec<ProjetBulletinDto>>,
}

fn genre_projet(nature: &str) -> &'static str {
    match nature {
        "epi" => "EPI",
        "ap" => "Accompagnement personnalisé",
        "parcours_avenir" => "Parcours avenir",
        "parcours_citoyen" => "Parcours citoyen",
        "peac" => "Parcours d'éducation artistique et culturelle",
        "parcours_sante" => "Parcours éducatif de santé",
        _ => "Projet",
    }
}

fn libelle_accompagnement(kind: &str) -> &'static str {
    match kind {
        "pap" => "Plan d'accompagnement personnalisé (PAP)",
        "pps" => "Projet personnalisé de scolarisation (PPS)",
        "ppre" => "Programme personnalisé de réussite éducative (PPRE)",
        _ => "Unité localisée pour l'inclusion scolaire (ULIS)",
    }
}

fn arrondi_ecart(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

/// Compteurs de vie scolaire sur la période : (absences, dont non justifiées, retards).
type Compteurs = HashMap<Uuid, (i64, i64, i64)>;

/// Appréciations imprimées au bulletin ($1 établissement, $2 période de notes, $3 élèves, $4 classe) : celles que les
/// professeurs ont **validées** à l'écran actuel (`eva_appreciation`, par cours, rattaché à sa matière ; la générale n'a
/// pas de matière), puis, pour ce qu'il ne couvre pas, celles de l'ancien écran du conseil (`ent_note_appreciation`).
pub(crate) const APPRECIATIONS_DU_BULLETIN: &str = "
    WITH nouvelles AS (
        SELECT a.eleve_id, co.matiere_id, string_agg(a.texte, ' ' ORDER BY a.cree_le, a.id) AS texte
          FROM eva_appreciation a
          LEFT JOIN ent_cours co ON co.id = a.cours_id AND co.etablissement_id = a.etablissement_id
         WHERE a.etablissement_id = $1 AND a.eleve_id = ANY($3) AND a.etat = 'validee'
           AND a.periode_id = ent_periode_de_note_pour_classe($1, $2, $4)
           AND (a.type = 'generale' OR (a.type = 'cours' AND co.matiere_id IS NOT NULL))
         GROUP BY a.eleve_id, co.matiere_id)
    SELECT eleve_id, matiere_id, texte FROM nouvelles
    UNION ALL
    SELECT o.eleve_id, o.matiere_id, o.texte FROM ent_note_appreciation o
     WHERE o.etablissement_id = $1 AND o.periode_id = $2 AND o.eleve_id = ANY($3)
       AND NOT EXISTS (SELECT 1 FROM nouvelles n
                        WHERE n.eleve_id = o.eleve_id AND n.matiere_id IS NOT DISTINCT FROM o.matiere_id)";

impl PgEnt {
    pub(crate) async fn eva_compteurs_vs(
        &self,
        etab: Uuid,
        eleves: &[Uuid],
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<Compteurs, EntDbError> {
        // Une seule règle de décompte partout : les demi-journées de la vie scolaire.
        let demi_journees = self.calculer_demi_journees(etab, None, debut, fin).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let retards: Vec<(Uuid, i64)> = sqlx::query_as(
            "SELECT eleve_id, count(*)::bigint FROM ent_retard
              WHERE etablissement_id = $1 AND eleve_id = ANY($2) AND jour BETWEEN $3 AND $4
              GROUP BY eleve_id",
        )
        .bind(etab)
        .bind(eleves)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let mut out: Compteurs = HashMap::new();
        for d in demi_journees {
            if !d.compte || !eleves.contains(&d.eleve_id) {
                continue;
            }
            let x = out.entry(d.eleve_id).or_default();
            x.0 += 1;
            if d.non_justifiee {
                x.1 += 1;
            }
        }
        for (e, r) in retards {
            out.entry(e).or_default().2 = r;
        }
        Ok(out)
    }

    pub(crate) async fn eva_nom_etablissement(&self, etab: Uuid) -> Result<String, EntDbError> {
        let row: Option<(String,)> = sqlx::query_as("SELECT nom FROM ent_etablissement WHERE id = $1")
            .bind(etab)
            .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await?)
            .await
            .map_err(db)?;
        Ok(row.map(|(n,)| n).unwrap_or_else(|| "Établissement".into()))
    }

    /// Professeurs, professeur principal, bulletin précédent et rang de la période dans l'année.
    async fn eva_complements_bulletin(
        &self,
        etab: Uuid,
        calc: &CalculClasse,
        eleves: &[Uuid],
    ) -> Result<Complements, EntDbError> {
        let (debut, fin) = (calc.periode.date_debut, calc.periode.date_fin);
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let profs: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT a.eleve_id, s.matiere_id, string_agg(DISTINCT u.display_name, ', ' ORDER BY u.display_name)
               FROM ent_service_enseignement s
               JOIN ent_user u ON u.id = s.prof_user_id
               JOIN ent_annee_scolaire y ON y.id = s.annee_id AND y.etablissement_id = s.etablissement_id
               JOIN ent_affectation a ON a.etablissement_id = s.etablissement_id
                    AND (a.classe_id = s.classe_id OR a.groupe_id = s.groupe_id)
                    AND a.date_debut <= $4 AND (a.date_fin IS NULL OR a.date_fin >= $3)
              WHERE s.etablissement_id = $1 AND a.eleve_id = ANY($2) AND s.matiere_id IS NOT NULL
                AND u.display_name IS NOT NULL AND y.date_debut <= $4 AND y.date_fin >= $3
              GROUP BY a.eleve_id, s.matiere_id",
        )
        .bind(etab)
        .bind(eleves)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let pp: Option<String> = sqlx::query_scalar(
            "SELECT string_agg(DISTINCT u.display_name, ', ' ORDER BY u.display_name)
               FROM ent_service_enseignement s
               JOIN ent_user u ON u.id = s.prof_user_id
               JOIN ent_annee_scolaire y ON y.id = s.annee_id AND y.etablissement_id = s.etablissement_id
              WHERE s.etablissement_id = $1 AND s.classe_id = $2 AND s.professeur_principal
                AND y.date_debut <= $4 AND y.date_fin >= $3",
        )
        .bind(etab)
        .bind(calc.classe_id)
        .bind(debut)
        .bind(fin)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        // Périodes de la même année scolaire : la précédente publiée sert à l'évolution.
        let annee: Option<(NaiveDate, NaiveDate)> = sqlx::query_as(
            "SELECT date_debut, date_fin FROM ent_annee_scolaire
              WHERE etablissement_id = $1 AND date_debut <= $2 AND date_fin >= $2
              ORDER BY date_debut DESC LIMIT 1",
        )
        .bind(etab)
        .bind(debut)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (mut precedents, mut derniere_periode) = (HashMap::new(), false);
        if let Some((ad, af)) = annee {
            derniere_periode = !sqlx::query_scalar::<_, bool>(
                "SELECT EXISTS (SELECT 1 FROM ent_note_periode
                                 WHERE etablissement_id = $1 AND date_debut > $2 AND date_debut <= $3)",
            )
            .bind(etab)
            .bind(fin)
            .bind(af)
            .fetch_one(&mut *tx)
            .await
            .map_err(db)?;
            let anciens: Vec<(Uuid, serde_json::Value)> = sqlx::query_as(
                "SELECT DISTINCT ON (b.eleve_id) b.eleve_id, b.contenu
                   FROM ent_bulletin b JOIN ent_note_periode p ON p.id = b.periode_id AND p.etablissement_id = b.etablissement_id
                  WHERE b.etablissement_id = $1 AND b.eleve_id = ANY($2) AND b.statut = 'publie'
                    AND p.date_debut >= $3 AND p.date_debut < $4
                  ORDER BY b.eleve_id, p.date_debut DESC, b.version DESC",
            )
            .bind(etab)
            .bind(eleves)
            .bind(ad)
            .bind(debut)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            precedents = anciens
                .into_iter()
                .filter_map(|(e, v)| serde_json::from_value::<BulletinContenuDto>(v).ok().map(|c| (e, c)))
                .collect();
        }
        Ok(Complements {
            professeurs: profs.into_iter().map(|(e, m, n)| ((e, m), n)).collect(),
            professeur_principal: pp,
            precedents,
            derniere_periode,
        })
    }

    /// Rubriques hors notes de la période : éléments travaillés, projets, stages, attestations, accompagnements et bilan
    /// de fin de cycle. Tout est lu ; les cases du réglage décident ensuite de ce qui est figé dans le bulletin.
    async fn eva_rubriques_bulletin(
        &self,
        etab: Uuid,
        calc: &CalculClasse,
        eleves: &[Uuid],
        derniere_periode: bool,
    ) -> Result<Rubriques, EntDbError> {
        let (debut, fin) = (calc.periode.date_debut, calc.periode.date_fin);
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let mut out = Rubriques::default();
        let elements: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT matiere_id, texte FROM cmp_elements_travailles
              WHERE etablissement_id = $1 AND classe_id = $2 AND periode_id = $3",
        )
        .bind(etab)
        .bind(calc.classe_id)
        .bind(calc.periode.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        out.elements = elements
            .into_iter()
            .map(|(m, t)| {
                let t: Vec<&str> = t.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
                (m, t.join(" ; "))
            })
            .collect();
        // Seules les synthèses validées s'impriment : « non évalué » laisse la ligne sans mention (R-C5).
        let syntheses: Vec<(Uuid, Uuid, String)> = sqlx::query_as(
            "SELECT s.eleve_id, s.matiere_id, n.libelle
               FROM cmp_synthese s
               JOIN ref_cmp_echelle_niveau n ON n.id = s.niveau_id
              WHERE s.etablissement_id = $1 AND s.periode_id = $2 AND s.eleve_id = ANY($3) AND s.statut = 'valide'",
        )
        .bind(etab)
        .bind(calc.periode.id)
        .bind(eleves)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        out.syntheses = syntheses.into_iter().map(|(e, m, l)| ((e, m), l)).collect();
        let projets: Vec<(Uuid, String, String)> = sqlx::query_as(
            "SELECT DISTINCT r.eleve_id, p.nature, p.intitule
               FROM cmp_projet_eleve r
               JOIN cmp_projet p ON p.id = r.projet_id AND p.etablissement_id = r.etablissement_id
              WHERE r.etablissement_id = $1 AND r.eleve_id = ANY($2)
                AND r.du <= $4 AND (r.au IS NULL OR r.au >= $3)
                AND p.du <= $4 AND (p.au IS NULL OR p.au >= $3)
              ORDER BY r.eleve_id, p.nature, p.intitule",
        )
        .bind(etab)
        .bind(eleves)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (e, nature, intitule) in projets {
            let genre = genre_projet(&nature).to_string();
            out.par_eleve
                .entry(e)
                .or_default()
                .projets
                .push(ProjetBulletinDto { genre, intitule });
        }
        // Activités périscolaires suivies sur la période (PS10) : ajoutées aux projets si la case est cochée.
        let activites: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT DISTINCT i.eleve_id, a.libelle
               FROM ent_per_inscription i
               JOIN ent_per_activite a ON a.id = i.activite_id AND a.etablissement_id = i.etablissement_id
              WHERE i.etablissement_id = $1 AND i.eleve_id = ANY($2) AND i.etat = 'inscrit'
                AND a.nature IN ('club', 'atelier', 'association_sportive', 'autre')
                AND a.du <= $4 AND a.au >= $3
              ORDER BY 1, 2",
        )
        .bind(etab)
        .bind(eleves)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (e, libelle) in activites {
            out.activites
                .entry(e)
                .or_default()
                .push(ProjetBulletinDto { genre: "Activité".into(), intitule: libelle });
        }
        let stages: Vec<(Uuid, NaiveDate, NaiveDate, String)> = sqlx::query_as(
            "SELECT c.eleve_id, c.debut, c.fin, e.raison_sociale
               FROM ent_convention_stage c
               JOIN ent_entreprise e ON e.id = c.entreprise_id AND e.etablissement_id = c.etablissement_id
              WHERE c.etablissement_id = $1 AND c.eleve_id = ANY($2) AND c.statut <> 'annulee'
                AND c.debut <= $4 AND c.fin >= $3
             UNION ALL
             -- Dossiers du socle 39 ; ceux repris de l'ancienne table sont déjà comptés au-dessus.
             SELECT s.eleve_id, s.du, s.au, e.raison_sociale
               FROM ent_stage s
               JOIN ent_entreprise e ON e.id = s.entreprise_id AND e.etablissement_id = s.etablissement_id
              WHERE s.etablissement_id = $1 AND s.eleve_id = ANY($2) AND s.source <> 'reprise_rust_082'
                AND s.etat IN ('signe', 'en_cours', 'interrompu', 'termine', 'evalue', 'clos')
                AND s.du <= $4 AND s.au >= $3
             ORDER BY 1, 2",
        )
        .bind(etab)
        .bind(eleves)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (e, du, au, lieu) in stages {
            out.par_eleve
                .entry(e)
                .or_default()
                .stages
                .push(StageBulletinDto { du, au, lieu });
        }
        let attestations: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT a.eleve_id, c.libelle, a.niveau
               FROM ent_exa_certification_passage a
               JOIN ent_exa_certification_ref c ON c.id = a.certification_id AND c.etablissement_id = a.etablissement_id
              WHERE a.etablissement_id = $1 AND a.eleve_id = ANY($2) AND a.resultat = 'reussi' AND a.annule_le IS NULL
                AND a.passe_le BETWEEN $3 AND $4
              ORDER BY a.eleve_id, a.passe_le, c.libelle",
        )
        .bind(etab)
        .bind(eleves)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (e, libelle, niveau) in attestations {
            out.par_eleve
                .entry(e)
                .or_default()
                .attestations
                .push(niveau.map_or(libelle.clone(), |n| format!("{libelle} ({n})")));
        }
        // Plans pédagogiques seulement (dossiers d'inclusion en vigueur et anciennes déclarations) : ni PAI, protocole
        // de santé, ni demande MDPH en cours.
        let dispositifs: Vec<(Uuid, String)> = sqlx::query_as(
            "SELECT eleve_id, kind FROM ent_eleve_dispositif
              WHERE etablissement_id = $1 AND eleve_id = ANY($2) AND kind IN ('pap', 'pps', 'ppre', 'ulis')
                AND date_debut <= $4 AND (date_fin IS NULL OR date_fin >= $3)
              UNION
             SELECT eleve_id, piste FROM ent_inc_dossier
              WHERE etablissement_id = $1 AND eleve_id = ANY($2) AND piste IN ('pap', 'ppre')
                AND etape IN ('en_vigueur', 'revision') AND ouvert_le::date <= $4
              ORDER BY 1, 2",
        )
        .bind(etab)
        .bind(eleves)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        for (e, kind) in dispositifs {
            out.par_eleve
                .entry(e)
                .or_default()
                .accompagnements
                .push(libelle_accompagnement(&kind).to_string());
        }
        if derniere_periode {
            let bilans: Vec<(Uuid, i16, String, i16)> = sqlx::query_as(
                "SELECT b.eleve_id, b.cycle, c.composante, c.niveau
                   FROM ent_bilan_cycle b
                   JOIN ent_bilan_cycle_composante c ON c.bilan_id = b.id AND c.etablissement_id = b.etablissement_id
                   JOIN ent_annee_scolaire y ON y.id = b.annee_id AND y.etablissement_id = b.etablissement_id
                  WHERE b.etablissement_id = $1 AND b.eleve_id = ANY($2) AND b.statut IN ('valide', 'vise') AND c.niveau IS NOT NULL
                    AND y.date_debut <= $3 AND y.date_fin >= $3
                  ORDER BY b.eleve_id, b.cycle DESC, c.composante",
            )
            .bind(etab)
            .bind(eleves)
            .bind(debut)
            .fetch_all(&mut *tx)
            .await
            .map_err(db)?;
            for (e, cycle, composante, niveau) in bilans {
                let cycle = format!("cycle {cycle}");
                let domaine = domain_eleve::evaluation::COMPOSANTES_SOCLE
                    .iter()
                    .find(|(c, _)| *c == composante)
                    .map_or(composante.clone(), |(_, l)| (*l).to_string());
                let bilan = out
                    .par_eleve
                    .entry(e)
                    .or_default()
                    .bilan_cycle
                    .get_or_insert_with(|| BilanCycleBulletinDto {
                        cycle: cycle.clone(),
                        domaines: vec![],
                    });
                if bilan.cycle == cycle {
                    bilan.domaines.push((
                        domaine,
                        domain_eleve::evaluation::libelle_niveau_maitrise(niveau).to_string(),
                    ));
                }
            }
        }
        tx.commit().await.map_err(db)?;
        Ok(out)
    }

    /// Contenus (version 0, sans motif) de tous les élèves de la classe.
    async fn eva_contenus_bulletins(
        &self,
        etab: Uuid,
        calc: &CalculClasse,
    ) -> Result<Vec<(Uuid, BulletinContenuDto)>, EntDbError> {
        let a = calc.arrondi.as_str();
        let ids: Vec<Uuid> = calc.eleves.iter().map(|e| e.0).collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let apprs: Vec<(Uuid, Option<Uuid>, String)> = sqlx::query_as(
            APPRECIATIONS_DU_BULLETIN,
        )
        .bind(etab)
        .bind(calc.periode.id)
        .bind(&ids)
        .bind(calc.classe_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        // Décisions du conseil le plus récent **tenu** de la classe pour la période (BD2 : un conseil seulement planifié n'a rien
        // décidé ; ses propositions ne s'impriment pas — le bulletin sort alors sans rubrique du conseil, CB-31).
        type DecisionTuple = (Uuid, String, Option<String>, Option<String>, Option<String>);
        let decisions: Vec<DecisionTuple> = sqlx::query_as(
            "SELECT d.eleve_id, d.appreciation, d.mention, d.decision_code, d.avis_orientation
               FROM ent_conseil_classe_dossier d
              WHERE d.etablissement_id = $1 AND d.conseil_id = (
                    SELECT c.id FROM ent_conseil_classe c
                     WHERE c.etablissement_id = $1 AND c.classe_id = $2 AND c.periode_id = $3
                       AND c.statut = 'tenu'
                     ORDER BY c.jour DESC, c.created_at DESC LIMIT 1)",
        )
        .bind(etab)
        .bind(calc.classe_id)
        .bind(calc.periode.id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let compteurs = self
            .eva_compteurs_vs(etab, &ids, calc.periode.date_debut, calc.periode.date_fin)
            .await?;
        let nom_etab = self.eva_nom_etablissement(etab).await?;
        let type_classe = self.bul_type_classe(etab, calc.classe_id).await?;
        let r = self.bul_reglage(etab, &type_classe).await?;
        let choix = self.bul_matieres(etab, &type_classe).await?;
        // Conseil de classe tenu (socle 23) : son appréciation et ses mentions remplacent celles de l'ancien écran pour
        // les élèves qu'il a examinés ; la décision et l'avis d'orientation restent ceux saisis à l'ancien écran (une
        // proposition du conseil n'est pas une décision, R-B7). Seules les mentions « imprimées » et cochées sortent.
        let mut tx23 = TenantTx::begin(self.pool(), etab).await?;
        let examens: Vec<(Uuid, String, Option<String>)> = sqlx::query_as(
            "SELECT x.eleve_id, COALESCE(x.appreciation_conseil, ''),
                    (SELECT string_agg(t.libelle, ', ' ORDER BY t.ordre, t.libelle)
                       FROM cns_examen_mention m
                       JOIN cns_mention_type t ON t.id = m.mention_type_id AND t.etablissement_id = m.etablissement_id
                      WHERE m.etablissement_id = x.etablissement_id AND m.examen_id = x.id AND t.imprimee
                        AND CASE WHEN t.nature = 'mise_en_garde' THEN $5 ELSE $4 END)
               FROM cns_examen x
               JOIN cns_conseil c ON c.id = x.conseil_id AND c.etablissement_id = x.etablissement_id
              WHERE x.etablissement_id = $1 AND c.classe_id = $2
                AND c.periode_id = ent_periode_de_note_pour_classe($1, $3, $2)
                AND c.etat IN ('tenu', 'clos') AND x.etat = 'arrete'",
        )
        .bind(etab)
        .bind(calc.classe_id)
        .bind(calc.periode.id)
        .bind(r.mentions)
        .bind(r.mises_en_garde)
        .fetch_all(&mut *tx23)
        .await
        .map_err(db)?;
        drop(tx23);
        let examens: HashMap<Uuid, (String, Option<String>)> =
            examens.into_iter().map(|(e, a, m)| (e, (a, m))).collect();
        let complements = self.eva_complements_bulletin(etab, calc, &ids).await?;
        let rubriques = self
            .eva_rubriques_bulletin(etab, calc, &ids, complements.derniere_periode)
            .await?;
        let chiffres = !r.sans_note;
        let avis_visible = r.avis_orientation == "toutes"
            || (r.avis_orientation == "derniere" && complements.derniere_periode);
        // Moyenne de l'année : sur le dernier bulletin, à partir de deux périodes, mêmes notes publiées que le bulletin.
        let mut annuelles = HashMap::new();
        if r.moyenne_annuelle && complements.derniere_periode && chiffres {
            if let Some(p) = self.eva_periode_pour_classe(etab, calc.periode.id, calc.classe_id).await? {
                let mut tx_an = TenantTx::begin(self.pool(), etab).await?;
                for (id, _, _) in &calc.eleves {
                    let a = crate::evaluations_v1::annuelles_tx(&mut tx_an, etab, *id, p, true).await?;
                    if a.periodes.len() > 1 {
                        annuelles.insert(*id, a);
                    }
                }
            }
        }
        // Rang : celui de la moyenne générale parmi les élèves classés (ex æquo au même rang).
        let classees: Vec<f64> = calc.generales.values().map(|g| g.valeur()).collect();
        let mut out = Vec::new();
        for (id, nom, prenom) in &calc.eleves {
            let avant = complements.precedents.get(id);
            let mut lignes: Vec<(Option<i32>, BulletinLigneDto)> = Vec::new();
            for (m, lib, _, coef) in &calc.matieres {
                let choisi = choix.iter().find(|c| c.matiere_id == *m);
                if choisi.is_some_and(|c| c.affichage == "masquee") {
                    continue;
                }
                // Une spécialité ou option que l'élève ne suit pas n'a pas de ligne : ni cours, ni note, ni appréciation,
                // alors que d'autres élèves de la classe ont un professeur dans cette matière.
                if !calc.moyennes.contains_key(&(*id, *m))
                    && !complements.professeurs.contains_key(&(*id, *m))
                    && !apprs.iter().any(|(e, mm, _)| e == id && *mm == Some(*m))
                    && complements.professeurs.keys().any(|(_, mm)| mm == m)
                {
                    continue;
                }
                let montre = chiffres && choisi.is_none_or(|c| c.affichage == "moyenne");
                let st = calc.stats_matiere_montrables(m).filter(|_| montre);
                let moyenne = calc.moyennes.get(&(*id, *m)).map(|x| x.valeur()).filter(|_| montre);
                let ancienne = avant.and_then(|a| a.lignes.iter().find(|l| l.matiere == *lib)).and_then(|l| l.moyenne);
                lignes.push((
                    choisi.and_then(|c| c.ordre),
                    BulletinLigneDto {
                        matiere: lib.clone(),
                        coef: *coef,
                        moyenne,
                        moyenne_annuelle: annuelles
                            .get(id)
                            .and_then(|a| a.matieres.get(m))
                            .and_then(|x| x.affichee_m)
                            .filter(|_| montre)
                            .map(|x| x as f64 / 1000.0),
                        moyenne_classe: st.filter(|_| r.moyenne_classe).map(|s| s.moyenne.valeur()),
                        min: st.filter(|_| r.min_max).map(|s| s.min.valeur()),
                        max: st.filter(|_| r.min_max).map(|s| s.max.valeur()),
                        appreciation: apprs
                            .iter()
                            .find(|(e, mm, _)| e == id && *mm == Some(*m))
                            .map(|(_, _, t)| t.clone()),
                        professeur: complements
                            .professeurs
                            .get(&(*id, *m))
                            .filter(|_| r.nom_professeur)
                            .cloned(),
                        elements: rubriques
                            .elements
                            .get(m)
                            .filter(|_| r.competences)
                            .cloned()
                            .into_iter()
                            .collect(),
                        synthese: rubriques.syntheses.get(&(*id, *m)).filter(|_| r.competences).cloned(),
                        regroupement: Some(crate::bulletin_reglages::groupe_de(
                            r.regrouper_par_pole,
                            &choisi.and_then(|c| c.pole.clone()),
                        )),
                        evolution: moyenne
                            .zip(ancienne)
                            .filter(|_| r.evolution)
                            .map(|(a, b)| arrondi_ecart(a - b)),
                    },
                ));
            }
            crate::bulletin_reglages::ordonner(&mut lignes, r.regrouper_par_pole);
            let lignes: Vec<BulletinLigneDto> = lignes.into_iter().map(|(_, l)| l).collect();
            let generale = calc
                .generales
                .get(id)
                .map(|g| g.valeur())
                .filter(|_| chiffres && r.moyenne_generale);
            let rang = calc.generales.get(id).filter(|_| chiffres && r.rang).map(|g| {
                let v = g.valeur();
                1 + classees.iter().filter(|x| **x > v).count() as u32
            });
            let presentation = PresentationBulletinDto {
                type_classe: type_classe.clone(),
                sans_note: r.sans_note,
                coefficients: chiffres && r.coefficients,
                moyenne_classe: chiffres && r.moyenne_classe,
                min_max: chiffres && r.min_max,
                moyenne_generale: chiffres && r.moyenne_generale,
                evolution: chiffres && r.evolution,
                absences: r.absences,
                retards: r.retards,
                appreciation_generale: r.appreciation_generale,
                rang,
                effectif_classe: rang.map(|_| classees.len() as u32),
                moyenne_annuelle: annuelles
                    .get(id)
                    .and_then(|a| a.generale.affichee_m)
                    .filter(|_| r.moyenne_generale)
                    .map(|x| x as f64 / 1000.0),
                evolution_generale: generale
                    .zip(avant.and_then(|a| a.moyenne_generale))
                    .filter(|_| r.evolution)
                    .map(|(a, b)| arrondi_ecart(a - b)),
                professeur_principal: complements.professeur_principal.clone().filter(|_| r.professeur_principal),
                signataire: Some(r.signataire.clone()).filter(|s| !s.is_empty()),
                phrase_pied: Some(r.phrase_pied.clone()).filter(|s| !s.is_empty()),
            };
            let conseil = decisions
                .iter()
                .find(|d| d.0 == *id)
                .map(|(_, appreciation, mention, decision_code, avis)| BulletinConseilDto {
                    appreciation: if r.appreciation_generale { appreciation.clone() } else { String::new() },
                    mention: mention.clone().filter(|m| m != "aucune").filter(|m| {
                        if m.starts_with("mise_en_garde") || m.starts_with("avertissement") {
                            r.mises_en_garde
                        } else {
                            r.mentions
                        }
                    }),
                    decision_code: decision_code.clone().filter(|d| d != "aucune" && avis_visible),
                    avis_orientation: avis.clone().filter(|_| avis_visible),
                });
            let conseil = match examens.get(id) {
                Some((appreciation, mention)) => {
                    let mut c = conseil.unwrap_or(BulletinConseilDto {
                        appreciation: String::new(),
                        mention: None,
                        decision_code: None,
                        avis_orientation: None,
                    });
                    c.appreciation = if r.appreciation_generale { appreciation.clone() } else { String::new() };
                    c.mention = mention.clone();
                    Some(c)
                }
                None => conseil,
            };
            let (abs, abs_nj, ret) = compteurs.get(id).copied().unwrap_or_default();
            out.push((
                *id,
                BulletinContenuDto {
                    etablissement: nom_etab.clone(),
                    eleve_nom: nom.clone(),
                    eleve_prenom: prenom.clone(),
                    classe: calc.classe_code.clone(),
                    periode_code: calc.periode.code.clone(),
                    periode_libelle: calc.periode.libelle.clone(),
                    date_debut: calc.periode.date_debut,
                    date_fin: calc.periode.date_fin,
                    arrondi: a.to_string(),
                    lignes,
                    moyenne_generale: generale,
                    moyenne_generale_classe: calc
                        .stats_generale_montrables()
                        .filter(|_| chiffres && r.moyenne_generale && r.moyenne_classe)
                        .map(|s| s.moyenne.valeur()),
                    appreciation_generale: apprs
                        .iter()
                        .find(|(e, m, _)| e == id && m.is_none())
                        .filter(|_| r.appreciation_generale)
                        .map(|(_, _, t)| t.clone()),
                    conseil,
                    absences: if r.absences { abs } else { 0 },
                    absences_non_justifiees: if r.absences { abs_nj } else { 0 },
                    retards: if r.retards { ret } else { 0 },
                    version: 0,
                    motif: None,
                    presentation: Some(presentation),
                    rubriques: {
                        let mut x = rubriques.par_eleve.get(id).cloned().unwrap_or_default();
                        // Chaque rubrique suit la case du type de classe ; le bilan de cycle suit « compétences ».
                        if !r.projets {
                            x.projets.clear();
                        }
                        if r.activites {
                            x.projets.extend(rubriques.activites.get(id).cloned().unwrap_or_default());
                        }
                        if !r.stages {
                            x.stages.clear();
                        }
                        if !r.attestations {
                            x.attestations.clear();
                        }
                        if !r.accompagnements {
                            x.accompagnements.clear();
                        }
                        if !r.competences || !complements.derniere_periode {
                            x.bilan_cycle = None;
                        }
                        x
                    },
                },
            ));
        }
        Ok(out)
    }

    /// V3c (M4) : évaluations ouvertes de la classe sur la période qui ont des résultats mais **n'ont jamais été
    /// publiées** (ni `publiee_le`, ni `premiere_publiee_le`) : leurs notes sont absentes des moyennes imprimées.
    /// Une évaluation publiée puis retirée n'est pas « jamais publiée » (elle a une première publication).
    async fn eva_alertes_jamais_publiees(
        &self,
        etab: Uuid,
        eleves: &[(Uuid, String, String)],
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<String>, EntDbError> {
        let ids: Vec<Uuid> = eleves.iter().map(|e| e.0).collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        // Toutes les évaluations des élèves de la classe, cours de groupe (langue, option, spécialité) compris.
        let lignes: Vec<(String, NaiveDate, Option<String>)> = sqlx::query_as(
            "SELECT e.titre, e.date_eval,
                    (SELECT string_agg(DISTINCT u.display_name, ', ')
                       FROM ent_service_enseignement s JOIN ent_user u ON u.id = s.prof_user_id
                      WHERE s.etablissement_id = e.etablissement_id AND s.cours_id = e.cours_id)
               FROM eva_evaluation e
              WHERE e.etablissement_id = $1 AND e.date_eval BETWEEN $3 AND $4
                AND e.mode = 'note' AND e.etat = 'ouverte'
                AND e.publiee_le IS NULL AND e.premiere_publiee_le IS NULL
                AND EXISTS (SELECT 1 FROM eva_resultat r
                             WHERE r.etablissement_id = e.etablissement_id AND r.evaluation_id = e.id
                               AND r.statut = 'note' AND r.eleve_id = ANY($2))
              ORDER BY e.date_eval, e.titre, e.id",
        )
        .bind(etab)
        .bind(&ids)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|(titre, jour, prof)| {
                let prof = prof.map(|p| format!(" ({p})")).unwrap_or_default();
                format!("« {titre} » du {jour}{prof} : jamais publiée, ses notes ne sont pas dans les moyennes du bulletin")
            })
            .collect())
    }

    async fn exiger_action_bulletins(&self, etab: Uuid, acteur: Uuid, role: &str) -> Result<(), EntDbError> {
        Self::exiger_staff(role)?;
        if self
            .a_action_etablissement(etab, acteur, role, Action::BulletinsPublier)
            .await?
        {
            Ok(())
        } else {
            Err(EntDbError::Forbidden)
        }
    }

    /// Après une publication ou un retrait postérieur à l'arrêt : nouvelle version des bulletins déjà produits des
    /// classes dont l'instantané a changé (seuls les bulletins dont le fond change sont réécrits).
    pub(crate) async fn eva_refaire_bulletins(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classes: &[(Uuid, Uuid)],
        motif: &str,
    ) -> Result<(), EntDbError> {
        for (classe, periode) in classes {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            let periodes: Vec<Uuid> = bulletins_de_classe_tx(&mut tx, etab, *classe, *periode).await?.into_iter().map(|(p, _)| p).collect();
            tx.rollback().await.map_err(db)?;
            for p in periodes {
                let body = GenererBulletinsBody { classe_id: *classe, periode_id: p, motif: Some(motif.chars().take(500).collect()), sans_conseil: true };
                self.generer_bulletins_for_actor(etab, acteur, role, &body).await?;
            }
        }
        Ok(())
    }

    /// EVA-10 / EVA-14 : génère les bulletins d'une classe (nouvelle version si le fond a changé).
    pub async fn generer_bulletins_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        body: &GenererBulletinsBody,
    ) -> Result<RapportBulletinsDto, EntDbError> {
        self.exiger_action_bulletins(etab, acteur, role).await?;
        let periode = self.eva_periode(etab, body.periode_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if statut_periode_classe_tx(&mut tx, etab, body.periode_id, body.classe_id).await? != NotePeriodeStatut::Fermee {
            return Err(conflit("période non fermée pour cette classe : bulletin impossible"));
        }
        tx.commit().await.map_err(db)?;
        if !body.sans_conseil {
            let (attendu,): (bool,) = sqlx::query_as(
                "SELECT EXISTS (SELECT 1 FROM cns_conseil WHERE etablissement_id = $1 AND classe_id = $3 \
                       AND periode_id = ent_periode_de_note_pour_classe($1, $2, $3) AND etat IN ('planifie', 'prepare', 'en_seance', 'reouvert')) \
                   AND NOT EXISTS (SELECT 1 FROM cns_conseil WHERE etablissement_id = $1 AND classe_id = $3 \
                       AND periode_id = ent_periode_de_note_pour_classe($1, $2, $3) AND etat IN ('tenu', 'clos'))",
            )
            .bind(etab)
            .bind(body.periode_id)
            .bind(body.classe_id)
            .fetch_one(&mut *TenantTx::begin(self.pool(), etab).await?)
            .await
            .map_err(db)?;
            if attendu {
                return Err(conflit(
                    "le conseil de cette classe n'est pas encore tenu : tenez-le, ou confirmez la génération sans ses avis",
                ));
            }
        }
        let motif = match body.motif.as_deref() {
            Some(m) => Some(texte_borne(m, 500)?).filter(|m| !m.is_empty()),
            None => None,
        };
        // Le bulletin est un document VISIBLE des familles : il n'entre que les évaluations PUBLIÉES (R-V7, V3b). Une
        // note non publiée ne peut pas se déduire d'une moyenne imprimée au bulletin. (À l'arrêt des notes, les
        // évaluations « publiées à l'arrêt » le sont : le bulletin d'une période normale est complet.)
        let calc = self
            .eva_calculer_classe(etab, body.classe_id, body.periode_id, true)
            .await?;
        let contenus = self.eva_contenus_bulletins(etab, &calc).await?;
        for (_, c) in &contenus {
            if let Err(erreurs) = crate::bulletin_reglages::rendre(c, domain_eleve::bulletin_trame::Exemplaire::Famille, None, None)
            {
                tracing::warn!("bulletin refusé par la trame : {}", erreurs.iter().map(ToString::to_string).collect::<Vec<_>>().join(" ; "));
                return Err(refus("bulletin impossible : au moins une matière doit rester affichée, et aucune appréciation ne doit dépasser sa longueur"));
            }
        }
        // Première passe : ce qui change, sans rien écrire.
        let mut a_creer = Vec::new();
        let mut inchanges = 0u32;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        for (eleve, contenu) in contenus {
            let fond = serde_json::to_vec(&contenu).map_err(|_| refus("bulletin non sérialisable"))?;
            let emp = empreinte(&fond);
            let dernier: Option<(i32, String)> = sqlx::query_as(
                "SELECT version, empreinte FROM ent_bulletin
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND periode_id = $3
                  ORDER BY version DESC LIMIT 1",
            )
            .bind(etab)
            .bind(eleve)
            .bind(body.periode_id)
            .fetch_optional(&mut *tx)
            .await
            .map_err(db)?;
            match dernier {
                Some((_, e)) if e == emp => inchanges += 1,
                Some((v, _)) => {
                    if motif.as_deref().is_none_or(|m| m.chars().count() < 3) {
                        return Err(refus("motif obligatoire pour une nouvelle version de bulletin"));
                    }
                    a_creer.push((eleve, contenu, emp, v + 1));
                }
                None => a_creer.push((eleve, contenu, emp, 1)),
            }
        }
        let habillage = self.habillage_documents(etab).await?;
        let mut crees = Vec::new();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if statut_periode_classe_tx(&mut tx, etab, body.periode_id, body.classe_id).await? != NotePeriodeStatut::Fermee {
            return Err(conflit("période non fermée : bulletin impossible"));
        }
        for (eleve, mut contenu, emp, version) in a_creer {
            contenu.version = version;
            contenu.motif = if version > 1 { motif.clone() } else { None };
            let id = Uuid::new_v4();
            let pdf = rendre_bulletin_pdf(&contenu, Some(&habillage));
            let key = ObjectStore::key_for(etab, "bulletins", id, "pdf");
            let info = self.objet_put(&key, &pdf).await?;
            crate::objets::enregistrer_objet(&mut *tx, etab, &info, Some("application/pdf")).await?;
            let json = serde_json::to_value(&contenu).map_err(|_| refus("bulletin non sérialisable"))?;
            sqlx::query(
                "UPDATE ent_bulletin SET statut = 'remplace'
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND periode_id = $3 AND statut = 'genere'",
            )
            .bind(etab)
            .bind(eleve)
            .bind(body.periode_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "INSERT INTO ent_bulletin (id, etablissement_id, eleve_id, periode_id, version, contenu, empreinte,
                                           storage_key, octets, motif, genere_par_user_id)
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
            )
            .bind(id)
            .bind(etab)
            .bind(eleve)
            .bind(body.periode_id)
            .bind(version)
            .bind(&json)
            .bind(&emp)
            .bind(&key)
            .bind(pdf.len() as i32)
            .bind(&contenu.motif)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            tx.publier(MetierEventDraft {
                etablissement_id: etab,
                type_name: types_eva::BULLETIN_GENERE.to_string(),
                aggregate: AggregateKind::Eleve,
                aggregate_id: eleve,
                eleve_id: Some(eleve),
                payload: json!({ "periode_id": body.periode_id, "bulletin_id": id, "version": version }),
                actor_user_id: Some(acteur.to_string()),
            })
            .await?;
            crees.push(id);
        }
        // La génération vaut pour la tâche « bulletins à générer de nouveau » de la classe.
        let maintenant = Utc::now();
        let periode_annee = self.eva_periode_pour_classe(etab, body.periode_id, body.classe_id).await?;
        if let Some(periode_annee) = periode_annee {
        crate::afaire::fermer_tache(
            &mut tx,
            &crate::afaire::FermetureTache {
                etablissement_id: etab,
                nature: NATURE_A_REFAIRE,
                objet_id: objet_a_refaire(body.classe_id, periode_annee),
                destinataire: None,
                motif: crate::afaire::MotifClotureAfaire::Faite,
                par_compte_id: Some(acteur),
                version_source: maintenant.timestamp_micros(),
                maintenant,
            },
        )
        .await?;
        }
        tx.commit().await.map_err(db)?;
        let bulletins = self.eva_bulletins_par_ids(etab, &crees).await?;
        let alertes = self
            .eva_alertes_jamais_publiees(etab, &calc.eleves, periode.date_debut, periode.date_fin)
            .await?;
        let (conseil_tenu,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_conseil_classe
                             WHERE etablissement_id = $1 AND classe_id = $2 AND periode_id = $3 AND statut = 'tenu')
                 OR EXISTS (SELECT 1 FROM cns_conseil
                             WHERE etablissement_id = $1 AND classe_id = $2
                               AND periode_id = ent_periode_de_note_pour_classe($1, $3, $2) AND etat IN ('tenu', 'clos'))",
        )
        .bind(etab)
        .bind(body.classe_id)
        .bind(body.periode_id)
        .fetch_one(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        Ok(RapportBulletinsDto { bulletins, inchanges, alertes, conseil_non_tenu: !conseil_tenu })
    }

    async fn eva_bulletins_par_ids(&self, etab: Uuid, ids: &[Uuid]) -> Result<Vec<BulletinDto>, EntDbError> {
        let rows: Vec<BulletinTuple> = sqlx::query_as(&format!(
            "{SELECT_BULLETIN} AND b.id = ANY($2) ORDER BY e.nom, e.prenom, b.version"
        ))
        .bind(etab)
        .bind(ids)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        Ok(rows.into_iter().map(bulletin_de).collect())
    }

    /// Publie la dernière version générée de chaque élève de la classe : archivage au
    /// dossier (tiroir famille) et événement `note.bulletin_publie` (outbox).
    pub async fn publier_bulletins_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        body: &PublierBulletinsBody,
    ) -> Result<RapportBulletinsDto, EntDbError> {
        self.exiger_action_bulletins(etab, acteur, role).await?;
        let periode = self.eva_periode(etab, body.periode_id).await?;
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        if statut_periode_classe_tx(&mut tx, etab, body.periode_id, body.classe_id).await? != NotePeriodeStatut::Fermee {
            return Err(conflit("période rouverte : régénérer après fermeture avant de publier"));
        }
        tx.commit().await.map_err(db)?;
        let effectif = self
            .eva_effectif(etab, Some(body.classe_id), None, periode.date_debut, periode.date_fin)
            .await?;
        let ids: Vec<Uuid> = effectif.iter().map(|e| e.0).collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let a_publier: Vec<(Uuid, Uuid, i32, String)> = sqlx::query_as(
            "SELECT id, eleve_id, version, storage_key FROM ent_bulletin
              WHERE etablissement_id = $1 AND periode_id = $2 AND eleve_id = ANY($3) AND statut = 'genere'
              ORDER BY eleve_id, version DESC",
        )
        .bind(etab)
        .bind(body.periode_id)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let total = ids.len() as u32;
        let mut publies = Vec::new();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if statut_periode_classe_tx(&mut tx, etab, body.periode_id, body.classe_id).await? != NotePeriodeStatut::Fermee {
            return Err(conflit("période rouverte : régénérer après fermeture avant de publier"));
        }
        // V15, contre-revue E3 (b), défaut prudent (D-069) : la publication directe ne contourne pas le bloquant
        // « restriction non rattachée » du contrôle (EVA-246) : une restriction en vigueur qui ne vise aucune personne
        // identifiée bloque la publication de la classe entière, comme la programmation, tant que la direction ne l'a
        // pas rattachée. Relu dans la transaction de publication.
        let mut eleves_a_publier: Vec<Uuid> = a_publier.iter().map(|a| a.1).collect();
        eleves_a_publier.dedup();
        for eleve in &eleves_a_publier {
            let calc = crate::evaluations_v15::calculer_destinataires(&mut tx, etab, *eleve, Utc::now()).await?;
            if calc.restriction_non_rattachee {
                return Err(conflit(crate::evaluations_v15::BLOQUE_RESTRICTION_NON_RATTACHEE));
            }
        }
        let mut vus = std::collections::HashSet::new();
        for (id, eleve, version, key) in a_publier {
            if !vus.insert(eleve) {
                continue; // seule la plus récente version générée
            }
            // L'ancienne version publiée reste archivée au dossier, mais n'est plus
            // visible des familles (confidentialité « restreint »).
            sqlx::query(
                "UPDATE ent_eleve_document SET confidentialite = 'restreint'
                  WHERE etablissement_id = $1 AND id IN (
                        SELECT b.document_id FROM ent_bulletin b
                         WHERE b.etablissement_id = $1 AND b.eleve_id = $2 AND b.periode_id = $3
                           AND b.statut = 'publie' AND b.document_id IS NOT NULL)",
            )
            .bind(etab)
            .bind(eleve)
            .bind(body.periode_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "UPDATE ent_bulletin SET statut = 'remplace'
                  WHERE etablissement_id = $1 AND eleve_id = $2 AND periode_id = $3 AND statut = 'publie'",
            )
            .bind(etab)
            .bind(eleve)
            .bind(body.periode_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            let doc_id = Uuid::new_v4();
            sqlx::query(
                "INSERT INTO ent_eleve_document (id, etablissement_id, eleve_id, tiroir, titre, code, mime_type,
                                                 storage_key, confidentialite, source, created_by_user_id)
                 VALUES ($1,$2,$3,'famille',$4,$5,'application/pdf',$6,'standard','bulletin',$7)",
            )
            .bind(doc_id)
            .bind(etab)
            .bind(eleve)
            .bind(format!("Bulletin {} (version {version})", periode.libelle))
            .bind(format!("BULLETIN_{}_V{version}", periode.code))
            .bind(&key)
            .bind(acteur)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            sqlx::query(
                "UPDATE ent_bulletin SET statut = 'publie', publie_le = now(), publie_par_user_id = $3,
                                         document_id = $4
                  WHERE etablissement_id = $1 AND id = $2",
            )
            .bind(etab)
            .bind(id)
            .bind(acteur)
            .bind(doc_id)
            .execute(&mut *tx)
            .await
            .map_err(db)?;
            // V15 (R-V47) : destinataires calculés à la publication, pas à la génération, et figés avec la version.
            crate::evaluations_v15::figer_destinataires(&mut tx, etab, id, eleve, Utc::now()).await?;
            tx.publier(MetierEventDraft {
                etablissement_id: etab,
                type_name: types::NOTE_BULLETIN_PUBLIE.to_string(),
                aggregate: AggregateKind::Eleve,
                aggregate_id: eleve,
                eleve_id: Some(eleve),
                payload: json!({
                    "periode_id": body.periode_id,
                    "bulletin_id": id,
                    "version": version,
                    "document_id": doc_id,
                }),
                actor_user_id: Some(acteur.to_string()),
            })
            .await?;
            publies.push(id);
        }
        tx.commit().await.map_err(db)?;
        let bulletins = self.eva_bulletins_par_ids(etab, &publies).await?;
        Ok(RapportBulletinsDto {
            inchanges: total.saturating_sub(bulletins.len() as u32),
            bulletins,
            alertes: Vec::new(),
            conseil_non_tenu: false,
        })
    }

    /// Versions des bulletins d'une classe sur une période (direction, ou lecture des
    /// notes de l'établissement).
    pub async fn bulletins_classe_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        classe_id: Uuid,
        periode_id: Uuid,
    ) -> Result<Vec<BulletinDto>, EntDbError> {
        Self::exiger_staff(role)?;
        if !(self
            .a_action_etablissement(etab, acteur, role, Action::BulletinsPublier)
            .await?
            || self
                .a_action_etablissement(etab, acteur, role, Action::NotesLire)
                .await?
            || self.eva_est_pp(etab, acteur, classe_id).await?)
        {
            return Err(EntDbError::Forbidden);
        }
        let periode = self.eva_periode(etab, periode_id).await?;
        let ids: Vec<Uuid> = self
            .eva_effectif(etab, Some(classe_id), None, periode.date_debut, periode.date_fin)
            .await?
            .into_iter()
            .map(|e| e.0)
            .collect();
        // Élèves protégés : leurs bulletins sont retirés de la liste d'un tiers.
        let caches = self.eleves_caches_au_tiers(etab, acteur, role, &ids).await?;
        let ids: Vec<Uuid> = ids.into_iter().filter(|id| !caches.contains(id)).collect();
        let rows: Vec<BulletinTuple> = sqlx::query_as(&format!(
            "{SELECT_BULLETIN} AND b.periode_id = $2 AND b.eleve_id = ANY($3)
              ORDER BY e.nom, e.prenom, b.version DESC"
        ))
        .bind(etab)
        .bind(periode_id)
        .bind(&ids)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        Ok(rows.into_iter().map(bulletin_de).collect())
    }

    /// `true` : personnel (toutes versions) ; `false` : famille ou élève (publiée seule).
    pub(crate) async fn eva_acces_bulletins(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<bool, EntDbError> {
        if !self.actor_can_read_notes(etab, acteur, role, eleve_id).await? {
            return Err(EntDbError::Forbidden);
        }
        // Élève protégé : « introuvable » pour un tiers du personnel (sans effet sur la famille).
        self.exiger_eleve_visible(etab, acteur, role, eleve_id).await?;
        // V15 : un responsable sous restriction (interdiction de communication, ordonnance de protection, gel) ne lit
        // plus aucun bulletin, même si son lien ouvre encore les notes ; un ancien élève lit les siens un an (Q-EV22).
        if let Some(r @ (Role::Parent | Role::Eleve)) = Role::parse(role) {
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            if !crate::evaluations_v15::famille_peut_lire_bulletins(&mut tx, etab, acteur, r, eleve_id, Utc::now()).await? {
                return Err(EntDbError::Forbidden);
            }
        }
        Ok(Role::parse(role).is_some_and(|r| r.is_staff()))
    }

    pub async fn bulletins_eleve_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        eleve_id: Uuid,
    ) -> Result<Vec<BulletinDto>, EntDbError> {
        let staff = self.eva_acces_bulletins(etab, acteur, role, eleve_id).await?;
        let rows: Vec<BulletinTuple> = sqlx::query_as(&format!(
            "{SELECT_BULLETIN} AND b.eleve_id = $2 AND ($3 OR b.statut = 'publie')
              ORDER BY b.genere_le DESC, b.version DESC"
        ))
        .bind(etab)
        .bind(eleve_id)
        .bind(staff)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        let ouvertes = {
            let mut tx = TenantTx::begin(self.pool(), etab).await?;
            crate::structure_etab::structure::booleen(&mut tx, etab, "evaluations.demandes_explication").await?
        };
        Ok(rows.into_iter().map(|t| BulletinDto { explication_possible: ouvertes, ..bulletin_de(t) }).collect())
    }

    pub(crate) async fn eva_bulletin_accessible(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        bulletin_id: Uuid,
    ) -> Result<(BulletinDto, serde_json::Value, String, bool), EntDbError> {
        let row: Option<(Uuid, String, serde_json::Value, String)> = sqlx::query_as(
            "SELECT eleve_id, statut, contenu, storage_key FROM ent_bulletin
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(bulletin_id)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        let (eleve_id, statut, mut contenu, key) = row.ok_or_else(introuvable)?;
        let staff = match self.eva_acces_bulletins(etab, acteur, role, eleve_id).await {
            Ok(s) => s,
            // Une famille sans droit ne doit pas apprendre l'existence du bulletin.
            Err(EntDbError::Forbidden) if !Role::parse(role).is_some_and(|r| r.is_staff()) => {
                return Err(introuvable())
            }
            Err(e) => return Err(e),
        };
        if !staff && statut != "publie" {
            return Err(introuvable());
        }
        let dto = self
            .eva_bulletins_par_ids(etab, &[bulletin_id])
            .await?
            .pop()
            .ok_or_else(introuvable)?;
        let masque = taire_accompagnements(role, &mut contenu);
        Ok((dto, contenu, key, masque))
    }

    pub async fn bulletin_detail_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        bulletin_id: Uuid,
    ) -> Result<BulletinDetailDto, EntDbError> {
        let (bulletin, contenu, _, _) = self.eva_bulletin_accessible(etab, acteur, role, bulletin_id).await?;
        self.v15_noter_ouverture(etab, acteur, bulletin_id).await?;
        let contenu: BulletinContenuDto =
            serde_json::from_value(contenu).map_err(|_| refus("bulletin illisible"))?;
        Ok(BulletinDetailDto { bulletin, contenu })
    }

    /// Le bulletin rangé au dossier de l'élève est l'exemplaire de la famille : pour un lecteur qui ne doit pas lire les
    /// accompagnements, le PDF recomposé sans la rubrique ; `None` quand le fichier rangé convient tel quel.
    pub(crate) async fn bulletin_du_document_sans_accompagnements(
        &self,
        etab: Uuid,
        role: &str,
        document_id: Uuid,
    ) -> Result<Option<Vec<u8>>, EntDbError> {
        if lit_les_accompagnements(role) {
            return Ok(None);
        }
        // Par la clé du fichier, pour couvrir aussi un bulletin remplacé.
        let contenu: Option<serde_json::Value> = sqlx::query_scalar(
            "SELECT b.contenu FROM ent_bulletin b
               JOIN ent_eleve_document d ON d.etablissement_id = b.etablissement_id AND d.storage_key = b.storage_key
              WHERE b.etablissement_id = $1 AND d.id = $2 LIMIT 1",
        )
        .bind(etab)
        .bind(document_id)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        let Some(mut contenu) = contenu else { return Ok(None) };
        if !taire_accompagnements(role, &mut contenu) {
            return Ok(None);
        }
        let c: BulletinContenuDto = serde_json::from_value(contenu).map_err(|_| refus("bulletin illisible"))?;
        Ok(Some(rendre_bulletin_pdf(&c, Some(&self.habillage_documents(etab).await?))))
    }

    /// PDF d'une version (nom de fichier, octets).
    pub async fn bulletin_pdf_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        bulletin_id: Uuid,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        let (b, contenu, key, masque) = self.eva_bulletin_accessible(etab, acteur, role, bulletin_id).await?;
        // Le PDF archivé est l'exemplaire famille : on le recompose sans la rubrique pour les autres lecteurs.
        let octets = if masque {
            let c: BulletinContenuDto = serde_json::from_value(contenu).map_err(|_| refus("bulletin illisible"))?;
            rendre_bulletin_pdf(&c, Some(&self.habillage_documents(etab).await?))
        } else {
            self.lire_objet(etab, &key).await?
        };
        self.v15_noter_ouverture(etab, acteur, bulletin_id).await?;
        let nom = format!(
            "bulletin-{}-{}-v{}.pdf",
            nettoyer_nom(&b.eleve_nom),
            nettoyer_nom(&b.eleve_prenom),
            b.version
        );
        Ok((nom, octets))
    }

    // ───────────────────────────── Exports LSU / LSL ─────────────────────────────

    /// EVA-12 : export d'une classe et d'une période au format documenté [NV].
    pub async fn exporter_livret_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        format: &str,
        classe_id: Uuid,
        periode_id: Uuid,
    ) -> Result<ExportLivretDto, EntDbError> {
        Self::exiger_staff(role)?;
        // V0 (D14, D-022) : un seul droit pour tous les exports officiels, `exports.officiels`
        // (administratifs et direction) ; `livrets.exporter` n'est plus consulté.
        self.exiger_export_officiel(etab, acteur, role).await?;
        if !matches!(format, "lsu" | "lsl") {
            return Err(refus("format attendu : lsu ou lsl"));
        }
        // D-069 (passe 3) : l'export part vers un système national visible des familles ; comme le bulletin, il est
        // calculé sur le SEUL PUBLIÉ (`publiees_seulement = true`). Le personnel en est averti dans la réponse.
        let calc = self.eva_calculer_classe(etab, classe_id, periode_id, true).await?;
        let ids: Vec<Uuid> = calc.eleves.iter().map(|e| e.0).collect();
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let ines: Vec<(Uuid, Option<String>)> =
            sqlx::query_as("SELECT id, ine FROM ent_eleve WHERE etablissement_id = $1 AND id = ANY($2)")
                .bind(etab)
                .bind(&ids)
                .fetch_all(&mut *tx)
                .await
                .map_err(db)?;
        let ines: HashMap<Uuid, String> = ines
            .into_iter()
            .map(|(id, ine)| (id, ine.unwrap_or_default().trim().to_string()))
            .collect();
        let apprs: Vec<(Uuid, Option<Uuid>, String)> = sqlx::query_as(
            APPRECIATIONS_DU_BULLETIN,
        )
        .bind(etab)
        .bind(periode_id)
        .bind(&ids)
        .bind(calc.classe_id)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let compteurs = self
            .eva_compteurs_vs(etab, &ids, calc.periode.date_debut, calc.periode.date_fin)
            .await?;
        type BilanTuple = (Uuid, Uuid, i16, String);
        let bilans: Vec<BilanTuple> = sqlx::query_as(
            "SELECT b.id, b.eleve_id, b.cycle, b.synthese FROM ent_bilan_cycle b
              WHERE b.etablissement_id = $1 AND b.eleve_id = ANY($2) AND b.statut IN ('valide', 'vise')
                AND b.annee_id IN (SELECT y.id FROM ent_annee_scolaire y
                                    WHERE y.etablissement_id = $1 AND y.date_debut <= $3 AND y.date_fin >= $3)
              ORDER BY b.valide_le DESC",
        )
        .bind(etab)
        .bind(&ids)
        .bind(calc.periode.date_debut)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let comps: Vec<(Uuid, String, i16)> = sqlx::query_as(
            "SELECT bilan_id, composante, niveau FROM ent_bilan_cycle_composante
              WHERE etablissement_id = $1 AND bilan_id = ANY($2) AND niveau IS NOT NULL ORDER BY composante",
        )
        .bind(etab)
        .bind(bilans.iter().map(|b| b.0).collect::<Vec<_>>())
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let uai: Option<(String,)> = sqlx::query_as(
            "SELECT uai FROM ent_site WHERE etablissement_id = $1 AND uai IS NOT NULL AND btrim(uai) <> ''
              ORDER BY code LIMIT 1",
        )
        .bind(etab)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        // Rang de la période dans son année scolaire.
        let soeurs: Vec<(Uuid,)> = sqlx::query_as(
            "SELECT p.id FROM ent_note_periode p
              WHERE p.etablissement_id = $1
                AND p.date_debut >= (SELECT y.date_debut FROM ent_annee_scolaire y
                                      WHERE y.etablissement_id = $1 AND y.date_debut <= $2 AND y.date_fin >= $2
                                      ORDER BY y.date_debut DESC LIMIT 1)
                AND p.date_debut <= (SELECT y.date_fin FROM ent_annee_scolaire y
                                      WHERE y.etablissement_id = $1 AND y.date_debut <= $2 AND y.date_fin >= $2
                                      ORDER BY y.date_debut DESC LIMIT 1)
              ORDER BY p.date_debut, p.code",
        )
        .bind(etab)
        .bind(calc.periode.date_debut)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let indice = soeurs.iter().position(|(id,)| *id == periode_id).map(|i| i + 1).unwrap_or(1);
        let mut anomalies = Vec::new();
        if uai.is_none() {
            anomalies.push("UAI de l'établissement absent (référentiel : sites)".to_string());
        }
        let millesime = calc.periode.date_debut.year()
            - if calc.periode.date_debut.month() < 8 { 1 } else { 0 };
        let mut eleves = Vec::new();
        for (id, nom, prenom) in &calc.eleves {
            let ine = ines.get(id).cloned().unwrap_or_default();
            if ine.is_empty() {
                anomalies.push(format!("INE manquant : {prenom} {nom}"));
            }
            let (abs, abs_nj, ret) = compteurs.get(id).copied().unwrap_or_default();
            let bilan = bilans.iter().find(|b| b.1 == *id).map(|b| LivretBilanCycle {
                cycle: b.2,
                composantes: comps
                    .iter()
                    .filter(|c| c.0 == b.0)
                    .map(|c| (c.1.clone(), c.2))
                    .collect(),
                synthese: b.3.clone(),
            });
            eleves.push(LivretEleve {
                ine,
                nom: nom.clone(),
                prenom: prenom.clone(),
                division: calc.classe_code.clone(),
                matieres: calc
                    .matieres
                    .iter()
                    .map(|(m, lib, code, _)| LivretMatiere {
                        code: code.clone(),
                        libelle: lib.clone(),
                        moyenne: calc.moyennes.get(&(*id, *m)).map(|x| x.valeur()),
                        moyenne_classe: calc.stats_matiere_montrables(m).map(|s| s.moyenne.valeur()),
                        appreciation: apprs
                            .iter()
                            .find(|(e, mm, _)| e == id && *mm == Some(*m))
                            .map(|(_, _, t)| t.clone()),
                    })
                    .collect(),
                appreciation_generale: apprs
                    .iter()
                    .find(|(e, mm, _)| e == id && mm.is_none())
                    .map(|(_, _, t)| t.clone()),
                absences_justifiees: abs - abs_nj,
                absences_injustifiees: abs_nj,
                retards: ret,
                bilan_cycle: if format == "lsu" { bilan } else { None },
            });
        }
        let livret = LivretPeriode {
            uai: uai.map(|(u,)| u).unwrap_or_default(),
            millesime,
            periode_code: calc.periode.code.clone(),
            periode_indice: indice as u32,
            nb_periodes: soeurs.len().max(1) as u32,
            eleves,
        };
        let contenu = if format == "lsu" {
            rendre_lsu_xml(&livret)
        } else {
            rendre_lsl_xml(&livret)
        };
        xml_bien_forme(&contenu).map_err(|_| refus("export XML mal formé"))?;
        let emp = empreinte(contenu.as_bytes());
        let id = Uuid::new_v4();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        sqlx::query(
            "INSERT INTO ent_eva_export (id, etablissement_id, format, periode_id, classe_id, nb_eleves, empreinte,
                                         conforme_verifie, exporte_par_user_id)
             VALUES ($1,$2,$3,$4,$5,$6,$7,false,$8)",
        )
        .bind(id)
        .bind(etab)
        .bind(format)
        .bind(periode_id)
        .bind(classe_id)
        .bind(livret.eleves.len() as i32)
        .bind(&emp)
        .bind(acteur)
        .execute(&mut *tx)
        .await
        .map_err(db)?;
        tx.publier(MetierEventDraft {
            etablissement_id: etab,
            type_name: types_eva::EXPORT_REALISE.to_string(),
            aggregate: AggregateKind::NotePeriode,
            aggregate_id: periode_id,
            eleve_id: None,
            payload: json!({ "export_id": id, "format": format, "classe_id": classe_id, "nb_eleves": livret.eleves.len() }),
            actor_user_id: Some(acteur.to_string()),
        })
        .await?;
        tx.commit().await.map_err(db)?;
        Ok(ExportLivretDto {
            id,
            format: format.to_string(),
            nom_fichier: format!(
                "{format}-{}-{}.xml",
                nettoyer_nom(&calc.classe_code),
                nettoyer_nom(&calc.periode.code)
            ),
            contenu,
            avertissement: format!("{AVERTISSEMENT_LIVRETS} {AVERTISSEMENT_NON_PUBLIE}"),
            anomalies,
            nb_eleves: livret.eleves.len() as u32,
            empreinte: emp,
        })
    }
}

/// Mention ajoutée à l'avertissement de l'export LSU / LSL (D-069) : l'export est calculé sur le seul publié.
const AVERTISSEMENT_NON_PUBLIE: &str = "Les notes non publiées ne sont pas comptées dans cet export.";

/// Nom de fichier sûr : lettres ASCII, chiffres et tirets.
pub(crate) const NATURE_A_REFAIRE: &str = "evaluations.bulletins_a_refaire";

/// Objet de la tâche « à générer de nouveau » : une classe sur une période (générer une autre période ne la ferme pas).
fn objet_a_refaire(classe: Uuid, periode: Uuid) -> Uuid {
    Uuid::from_u128(classe.as_u128() ^ periode.as_u128().rotate_left(1))
}

/// Périodes de notes pour lesquelles des élèves d'une classe ont déjà un bulletin sur cette période de l'année, avec
/// « l'un d'eux est publié aux familles ».
pub(crate) async fn bulletins_de_classe_tx(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    classe: Uuid,
    periode: Uuid,
) -> Result<Vec<(Uuid, bool)>, EntDbError> {
    sqlx::query_as(
        "SELECT b.periode_id, bool_or(b.statut = 'publie') FROM ent_bulletin b
          WHERE b.etablissement_id = $1 AND ent_periode_de_note_pour_classe($1, b.periode_id, $2) = $3
            AND b.statut IN ('genere', 'publie')
            AND b.eleve_id IN (SELECT a.eleve_id FROM ent_affectation a, ent_periode p
                                WHERE a.etablissement_id = $1 AND a.classe_id = $2 AND p.etablissement_id = $1
                                  AND p.id = $3 AND a.date_debut <= p.date_fin
                                  AND (a.date_fin IS NULL OR a.date_fin >= p.date_debut))
          GROUP BY b.periode_id",
    )
    .bind(etab)
    .bind(classe)
    .bind(periode)
    .fetch_all(&mut **tx)
    .await
    .map_err(db)
}

/// Tâche de la direction « bulletins à générer de nouveau » pour une classe dont les moyennes ont changé après coup.
pub(crate) async fn signaler_bulletins_a_refaire_tx(
    tx: &mut TenantTx<'_>,
    etab: Uuid,
    classe: Uuid,
    periode: Uuid,
    par: Option<Uuid>,
    maintenant: DateTime<Utc>,
) -> Result<(), EntDbError> {
    let code: String = sqlx::query_scalar(
        "SELECT c.code || ', ' || p.libelle FROM ent_classe c, ent_periode p
          WHERE c.etablissement_id = $1 AND c.id = $2 AND p.etablissement_id = $1 AND p.id = $3",
    )
        .bind(etab)
        .bind(classe)
        .bind(periode)
        .fetch_one(&mut **tx)
        .await
        .map_err(db)?;
    crate::afaire::ouvrir_tache(
        tx,
        &crate::afaire::OuvertureTache {
            etablissement_id: etab,
            nature: NATURE_A_REFAIRE,
            objet_id: objet_a_refaire(classe, periode),
            eleve_id: None,
            valeurs: vec![(crate::afaire::Var::Libelle, code)],
            destinataires: vec![],
            echeance_le: None,
            version_source: maintenant.timestamp_micros(),
            par_compte_id: par,
            maintenant,
        },
    )
    .await?;
    Ok(())
}

fn nettoyer_nom(s: &str) -> String {
    let n: String = s
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '-' })
        .collect();
    let n = n.trim_matches('-').to_string();
    if n.is_empty() {
        "x".into()
    } else {
        n
    }
}

// ───────────────────────────── Demande d'explication (socle 23, BUL-260) ─────────────────────────────

const CIBLES_DEMANDE: [&str; 4] = ["appreciation", "mention", "moyenne", "autre"];
/// Demandes ouvertes qu'un même demandeur peut avoir sur un même bulletin.
const DEMANDES_OUVERTES_MAX: i64 = 5;

type LigneDemande = (
    Uuid,
    Uuid,
    Uuid,
    String,
    Option<String>,
    String,
    String,
    Option<String>,
    Option<DateTime<Utc>>,
    DateTime<Utc>,
);

const SELECT_DEMANDE: &str = "SELECT id, bulletin_id, eleve_id, cible, matiere, message, etat, reponse, repondu_le, cree_le \
     FROM ent_bul_demande";

fn demande_de(l: LigneDemande) -> DemandeExplicationDto {
    DemandeExplicationDto {
        id: l.0,
        bulletin_id: l.1,
        eleve_id: l.2,
        cible: l.3,
        matiere: l.4,
        message: l.5,
        etat: l.6,
        reponse: l.7,
        repondu_le: l.8,
        cree_le: l.9,
    }
}

impl PgEnt {
    /// Une famille ou un élève demande une explication sur un bulletin **publié** qu'il peut lire. Le personnel
    /// n'écrit pas ici. Cinq demandes ouvertes au plus par demandeur et par bulletin.
    pub async fn demander_explication_bulletin_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        bulletin_id: Uuid,
        saisie: &DemandeExplicationSaisieDto,
    ) -> Result<DemandeExplicationDto, EntDbError> {
        if !matches!(Role::parse(role), Some(Role::Parent | Role::Eleve)) {
            return Err(EntDbError::Forbidden);
        }
        if !CIBLES_DEMANDE.contains(&saisie.cible.as_str()) {
            return Err(refus("cible de la demande inconnue"));
        }
        let message = texte_borne(&saisie.message, 1000)?;
        if message.is_empty() {
            return Err(refus("message obligatoire"));
        }
        let matiere = match saisie.matiere.as_deref().map(str::trim) {
            None | Some("") => None,
            Some(m) => Some(texte_borne(m, 120)?),
        };
        // Même contrôle d'accès que la lecture : une famille sans droit n'apprend pas l'existence du bulletin.
        let (bulletin, _, _, _) = self.eva_bulletin_accessible(etab, acteur, role, bulletin_id).await?;
        if bulletin.statut != "publie" {
            return Err(introuvable());
        }
        {
            let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
            if !crate::structure_etab::structure::booleen(&mut tx, etab, "evaluations.demandes_explication").await? {
                return Err(refus(
                    "l'établissement ne reçoit pas les demandes d'explication en ligne : adressez-vous au professeur principal",
                ));
            }
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let (ouvertes,): (i64,) = sqlx::query_as(
            "SELECT count(*) FROM ent_bul_demande \
              WHERE etablissement_id = $1 AND bulletin_id = $2 AND demandeur_user_id = $3 AND etat = 'ouverte'",
        )
        .bind(etab)
        .bind(bulletin_id)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        if ouvertes >= DEMANDES_OUVERTES_MAX {
            return Err(conflit("trop de demandes ouvertes sur ce bulletin : attendez la réponse"));
        }
        let ligne: LigneDemande = sqlx::query_as(
            "INSERT INTO ent_bul_demande (id, etablissement_id, bulletin_id, eleve_id, demandeur_user_id, cible, matiere, message) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
             RETURNING id, bulletin_id, eleve_id, cible, matiere, message, etat, reponse, repondu_le, cree_le",
        )
        .bind(Uuid::new_v4())
        .bind(etab)
        .bind(bulletin_id)
        .bind(bulletin.eleve_id)
        .bind(acteur)
        .bind(&saisie.cible)
        .bind(matiere)
        .bind(message)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(demande_de(ligne))
    }

    /// Les demandes d'un bulletin : celles du demandeur pour une famille ou un élève, toutes pour le personnel
    /// qui lit les notes de l'élève.
    pub async fn demandes_bulletin_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        bulletin_id: Uuid,
    ) -> Result<Vec<DemandeExplicationDto>, EntDbError> {
        let (bulletin, _, _, _) = self.eva_bulletin_accessible(etab, acteur, role, bulletin_id).await?;
        let staff = Role::parse(role).is_some_and(|r| r.is_staff());
        let lignes: Vec<LigneDemande> = sqlx::query_as(&format!(
            "{SELECT_DEMANDE} WHERE etablissement_id = $1 AND bulletin_id = $2 AND ($3 OR demandeur_user_id = $4) \
              ORDER BY cree_le DESC, id"
        ))
        .bind(etab)
        .bind(bulletin.id)
        .bind(staff)
        .bind(acteur)
        .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        Ok(lignes.into_iter().map(demande_de).collect())
    }

    /// Demandes ouvertes que le personnel peut traiter : seulement celles des élèves dont il lit les notes.
    pub async fn demandes_a_traiter_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
    ) -> Result<Vec<DemandeATraiterDto>, EntDbError> {
        Self::exiger_staff(role)?;
        let lignes: Vec<(Uuid, Uuid, Uuid, String, Option<String>, String, String, Option<String>, Option<DateTime<Utc>>, DateTime<Utc>, String, String)> =
            sqlx::query_as(
                "SELECT d.id, d.bulletin_id, d.eleve_id, d.cible, d.matiere, d.message, d.etat, d.reponse, d.repondu_le, d.cree_le, \
                        e.nom, e.prenom \
                   FROM ent_bul_demande d JOIN ent_eleve e ON e.etablissement_id = d.etablissement_id AND e.id = d.eleve_id \
                  WHERE d.etablissement_id = $1 AND d.etat = 'ouverte' ORDER BY d.cree_le, d.id LIMIT 300",
            )
            .bind(etab)
            .fetch_all(&mut *TenantTx::begin(self.pool(), etab).await?)
            .await
            .map_err(db)?;
        let mut sortie = Vec::new();
        for l in lignes {
            if self.eva_acces_bulletins(etab, acteur, role, l.2).await.is_err() {
                continue;
            }
            sortie.push(DemandeATraiterDto {
                eleve_nom: l.10,
                eleve_prenom: l.11,
                demande: demande_de((l.0, l.1, l.2, l.3, l.4, l.5, l.6, l.7, l.8, l.9)),
            });
        }
        Ok(sortie)
    }

    /// Le personnel qui lit les notes de l'élève répond (une fois) ; la réponse est tracée avec son auteur.
    pub async fn repondre_demande_bulletin_a(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        demande_id: Uuid,
        saisie: &ReponseDemandeDto,
    ) -> Result<DemandeExplicationDto, EntDbError> {
        Self::exiger_staff(role)?;
        let reponse = texte_borne(&saisie.reponse, 1500)?;
        if reponse.is_empty() {
            return Err(refus("réponse obligatoire"));
        }
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let cible: Option<(Uuid, String)> = sqlx::query_as(
            "SELECT eleve_id, etat FROM ent_bul_demande WHERE etablissement_id = $1 AND id = $2 FOR UPDATE",
        )
        .bind(etab)
        .bind(demande_id)
        .fetch_optional(&mut *tx)
        .await
        .map_err(db)?;
        let (eleve_id, etat) = cible.ok_or_else(introuvable)?;
        if !self.eva_acces_bulletins(etab, acteur, role, eleve_id).await? {
            return Err(EntDbError::Forbidden);
        }
        if etat != "ouverte" {
            return Err(conflit("demande déjà répondue"));
        }
        let ligne: LigneDemande = sqlx::query_as(
            "UPDATE ent_bul_demande SET etat = 'repondue', reponse = $3, repondu_par = $4, repondu_le = now() \
              WHERE etablissement_id = $1 AND id = $2 \
              RETURNING id, bulletin_id, eleve_id, cible, matiere, message, etat, reponse, repondu_le, cree_le",
        )
        .bind(etab)
        .bind(demande_id)
        .bind(reponse)
        .bind(acteur)
        .fetch_one(&mut *tx)
        .await
        .map_err(db)?;
        tx.commit().await.map_err(db)?;
        Ok(demande_de(ligne))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noms_et_empreinte() {
        assert_eq!(nettoyer_nom("Élève/../4B"), "l-ve----4b");
        assert_eq!(nettoyer_nom("///"), "x");
        assert_eq!(empreinte(b"abc").len(), 64);
    }

    fn contenu_test(n: usize) -> BulletinContenuDto {
        BulletinContenuDto {
            etablissement: "Collège Saint-Étienne".into(),
            eleve_nom: "Élève".into(),
            eleve_prenom: "Hélène".into(),
            classe: "4ᵉ B".into(),
            periode_code: "T1".into(),
            periode_libelle: "Trimestre 1".into(),
            date_debut: NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
            date_fin: NaiveDate::from_ymd_opt(2026, 12, 18).unwrap(),
            arrondi: "centième".into(),
            lignes: (0..n)
                .map(|i| BulletinLigneDto {
                    moyenne_annuelle: None,
                    professeur: None,
                    synthese: None,
                    elements: vec![],
                    regroupement: None,
                    evolution: None,
                    matiere: format!("Matière {i:02} — Français œuvres"),
                    coef: 1.5,
                    moyenne: Some(12.5),
                    moyenne_classe: Some(11.0),
                    min: Some(4.0),
                    max: Some(19.5),
                    appreciation: Some(
                        "Élève sérieux, à l'écoute ; progrès réguliers en français, œuvre soignée. \
                         Poursuivre l'effort et soigner la présentation des évaluations écrites."
                            .into(),
                    ),
                })
                .collect(),
            moyenne_generale: Some(12.5),
            moyenne_generale_classe: Some(11.0),
            appreciation_generale: Some("Très bon trimestre — félicitations méritées.".into()),
            conseil: Some(BulletinConseilDto {
                appreciation: "Ensemble très satisfaisant.".into(),
                mention: Some("felicitations".into()),
                decision_code: Some("passage".into()),
                avis_orientation: Some("Seconde générale".into()),
            }),
            absences: 3,
            absences_non_justifiees: 1,
            retards: 2,
            version: 2,
            motif: Some("Correction d'une note saisie à tort".into()),
            presentation: None,
            rubriques: Default::default(),
        }
    }

    #[test]
    fn bulletin_pdf_accents_lisibles_et_tableau_sur_trois_pages() {
        use ent_pdf::releve::{texte, texte_des_pages, verifier_structure};
        let pdf = rendre_bulletin_pdf(&contenu_test(40), None);
        verifier_structure(&pdf);
        let t = texte(&pdf).replace('\n', " ");
        assert!(t.contains("Collège Saint-Étienne — Bulletin scolaire"), "{t}");
        assert!(t.contains("Élève : Hélène Élève · Classe : 4ᵉ B"), "{t}");
        assert!(t.contains("Décision : Passage") && t.contains("Mention : Félicitations"));
        assert!(t.contains("Vie scolaire : 3 absence(s) dont 1 non justifiée(s), 2 retard(s)"));
        let pages = texte_des_pages(&pdf);
        assert!(pages.len() >= 3, "{} pages", pages.len());
        for p in &pages {
            assert!(p.contains("Matière\nCoef."), "en-tête du tableau répété");
        }
        // Rendu déterministe : l'empreinte d'un même instantané ne bouge pas.
        assert_eq!(pdf, rendre_bulletin_pdf(&contenu_test(40), None));
    }
}
