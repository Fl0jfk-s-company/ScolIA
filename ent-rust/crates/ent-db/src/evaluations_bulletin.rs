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
};
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::evaluations::{
    conflit, db, introuvable, refus, statut_periode_tx, texte_borne, types_eva, CalculClasse,
};
use crate::outbox::Publier;
use crate::service::{EntDbError, PgEnt};
use crate::tenant_tx::TenantTx;

fn empreinte(octets: &[u8]) -> String {
    let h = Sha256::digest(octets);
    h.iter().map(|b| format!("{b:02x}")).collect()
}

fn moy(x: Option<f64>) -> String {
    x.map(format_fr).unwrap_or_else(|| "—".into())
}

fn libelle_mention(m: &str) -> &'static str {
    match m {
        "felicitations" => "Félicitations",
        "complement" => "Compliments",
        "encouragements" => "Encouragements",
        // Les anciens codes « avertissement_* » des bulletins déjà générés (immuables) sont
        // relus comme des mises en garde (R. 511-13 : l'avertissement est une sanction).
        "mise_en_garde_travail" | "avertissement_travail" => "Mise en garde (travail)",
        "mise_en_garde_conduite" | "avertissement_conduite" => "Mise en garde (conduite)",
        _ => "",
    }
}

fn libelle_decision(d: &str) -> &'static str {
    match d {
        "passage" => "Passage",
        "redoublement" => "Redoublement",
        "orientation" => "Orientation",
        "reserve" => "Décision réservée",
        _ => "",
    }
}

/// PDF du bulletin (le PDF ne contient que l'instantané), mis en page par la brique `ent-pdf` :
/// accents lisibles, tableau des moyennes à en-tête répété sur chaque page.
pub(crate) fn rendre_bulletin_pdf(c: &BulletinContenuDto) -> Vec<u8> {
    rendre_bulletin_pdf_mention(c, None)
}

/// Même PDF, avec une mention en tête (lot V15 : « Duplicata délivré le … », « Bulletin rectifié »). Le fond reste
/// l'instantané immuable : seule la mention s'ajoute.
pub(crate) fn rendre_bulletin_pdf_mention(c: &BulletinContenuDto, mention: Option<&str>) -> Vec<u8> {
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
    let mut t = Tableau::new(vec![
        Colonne::new("Matière", 3.2, Align::Gauche),
        Colonne::new("Coef.", 1.1, Align::Droite),
        Colonne::new("Élève", 1.4, Align::Droite),
        Colonne::new("Classe", 1.4, Align::Droite),
        Colonne::new("Min.", 1.2, Align::Droite),
        Colonne::new("Max.", 1.2, Align::Droite),
        Colonne::new("Appréciation", 5.0, Align::Gauche),
    ]);
    for x in &c.lignes {
        t.lignes.push(Ligne::new(vec![
            x.matiere.clone(),
            format_fr(x.coef),
            moy(x.moyenne),
            moy(x.moyenne_classe),
            moy(x.min),
            moy(x.max),
            x.appreciation.clone().unwrap_or_default(),
        ]));
    }
    t.lignes.push(Ligne::grasse(vec![
        "Moyenne générale".to_string(),
        String::new(),
        moy(c.moyenne_generale),
        moy(c.moyenne_generale_classe),
        String::new(),
        String::new(),
        String::new(),
    ]));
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
    }
}

/// Compteurs de vie scolaire sur la période : (absences, dont non justifiées, retards).
type Compteurs = HashMap<Uuid, (i64, i64, i64)>;

impl PgEnt {
    pub(crate) async fn eva_compteurs_vs(
        &self,
        etab: Uuid,
        eleves: &[Uuid],
        debut: NaiveDate,
        fin: NaiveDate,
    ) -> Result<Compteurs, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await?;
        let absences: Vec<(Uuid, i64, i64)> = sqlx::query_as(
            "SELECT eleve_id, count(*)::bigint,
                    count(*) FILTER (WHERE statut <> 'justifiee')::bigint
               FROM ent_absence
              WHERE etablissement_id = $1 AND eleve_id = ANY($2) AND debut <= $4 AND fin >= $3
                AND statut <> 'annulee_present'
              GROUP BY eleve_id",
        )
        .bind(etab)
        .bind(eleves)
        .bind(debut)
        .bind(fin)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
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
        for (e, n, nj) in absences {
            out.entry(e).or_default().0 = n;
            out.entry(e).or_default().1 = nj;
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
            "SELECT eleve_id, matiere_id, texte FROM ent_note_appreciation
              WHERE etablissement_id = $1 AND periode_id = $2 AND eleve_id = ANY($3)",
        )
        .bind(etab)
        .bind(calc.periode.id)
        .bind(&ids)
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
        let mut out = Vec::new();
        for (id, nom, prenom) in &calc.eleves {
            let lignes = calc
                .matieres
                .iter()
                .map(|(m, lib, _, coef)| {
                    let st = calc.stats_matiere_montrables(m);
                    BulletinLigneDto {
                        matiere: lib.clone(),
                        coef: *coef,
                        moyenne: calc.moyennes.get(&(*id, *m)).map(|x| x.valeur()),
                        moyenne_classe: st.map(|s| s.moyenne.valeur()),
                        min: st.map(|s| s.min.valeur()),
                        max: st.map(|s| s.max.valeur()),
                        appreciation: apprs
                            .iter()
                            .find(|(e, mm, _)| e == id && *mm == Some(*m))
                            .map(|(_, _, t)| t.clone()),
                    }
                })
                .collect();
            let conseil = decisions
                .iter()
                .find(|d| d.0 == *id)
                .map(|(_, appreciation, mention, decision_code, avis)| BulletinConseilDto {
                    appreciation: appreciation.clone(),
                    mention: mention.clone().filter(|m| m != "aucune"),
                    decision_code: decision_code.clone().filter(|d| d != "aucune"),
                    avis_orientation: avis.clone(),
                });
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
                    moyenne_generale: calc.generales.get(id).map(|g| g.valeur()),
                    moyenne_generale_classe: calc.stats_generale_montrables().map(|s| s.moyenne.valeur()),
                    appreciation_generale: apprs
                        .iter()
                        .find(|(e, m, _)| e == id && m.is_none())
                        .map(|(_, _, t)| t.clone()),
                    conseil,
                    absences: abs,
                    absences_non_justifiees: abs_nj,
                    retards: ret,
                    version: 0,
                    motif: None,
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
        classe_id: Uuid,
        du: NaiveDate,
        au: NaiveDate,
    ) -> Result<Vec<String>, EntDbError> {
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        let lignes: Vec<(String, NaiveDate)> = sqlx::query_as(
            "SELECT e.titre, e.date_eval
               FROM eva_evaluation e
               JOIN ent_cours c ON c.id = e.cours_id AND c.etablissement_id = e.etablissement_id
              WHERE e.etablissement_id = $1 AND c.classe_id = $2 AND e.date_eval BETWEEN $3 AND $4
                AND e.mode = 'note' AND e.etat = 'ouverte'
                AND e.publiee_le IS NULL AND e.premiere_publiee_le IS NULL
                AND EXISTS (SELECT 1 FROM eva_resultat r
                             WHERE r.etablissement_id = e.etablissement_id AND r.evaluation_id = e.id
                               AND r.statut = 'note')
              ORDER BY e.date_eval, e.titre, e.id",
        )
        .bind(etab)
        .bind(classe_id)
        .bind(du)
        .bind(au)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        Ok(lignes
            .into_iter()
            .map(|(titre, jour)| format!("« {titre} » du {jour} : jamais publiée, ses notes ne sont pas dans les moyennes du bulletin"))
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
        if periode.statut != NotePeriodeStatut::Fermee {
            return Err(conflit("période non fermée : bulletin impossible"));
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
        let mut crees = Vec::new();
        let mut tx = TenantTx::begin(self.pool(), etab).await.map_err(db)?;
        if statut_periode_tx(&mut tx, etab, body.periode_id).await? != NotePeriodeStatut::Fermee {
            return Err(conflit("période non fermée : bulletin impossible"));
        }
        for (eleve, mut contenu, emp, version) in a_creer {
            contenu.version = version;
            contenu.motif = if version > 1 { motif.clone() } else { None };
            let id = Uuid::new_v4();
            let pdf = rendre_bulletin_pdf(&contenu);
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
        tx.commit().await.map_err(db)?;
        let bulletins = self.eva_bulletins_par_ids(etab, &crees).await?;
        let alertes = self
            .eva_alertes_jamais_publiees(etab, body.classe_id, periode.date_debut, periode.date_fin)
            .await?;
        let (conseil_tenu,): (bool,) = sqlx::query_as(
            "SELECT EXISTS (SELECT 1 FROM ent_conseil_classe
                             WHERE etablissement_id = $1 AND classe_id = $2 AND periode_id = $3 AND statut = 'tenu')",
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
        if periode.statut != NotePeriodeStatut::Fermee {
            return Err(conflit("période rouverte : régénérer après fermeture avant de publier"));
        }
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
        if statut_periode_tx(&mut tx, etab, body.periode_id).await? != NotePeriodeStatut::Fermee {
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
    async fn eva_acces_bulletins(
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
        Ok(rows.into_iter().map(bulletin_de).collect())
    }

    async fn eva_bulletin_accessible(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        bulletin_id: Uuid,
    ) -> Result<(BulletinDto, serde_json::Value, String), EntDbError> {
        let row: Option<(Uuid, String, serde_json::Value, String)> = sqlx::query_as(
            "SELECT eleve_id, statut, contenu, storage_key FROM ent_bulletin
              WHERE etablissement_id = $1 AND id = $2",
        )
        .bind(etab)
        .bind(bulletin_id)
        .fetch_optional(&mut *TenantTx::begin(self.pool(), etab).await?)
        .await
        .map_err(db)?;
        let (eleve_id, statut, contenu, key) = row.ok_or_else(introuvable)?;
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
        Ok((dto, contenu, key))
    }

    pub async fn bulletin_detail_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        bulletin_id: Uuid,
    ) -> Result<BulletinDetailDto, EntDbError> {
        let (bulletin, contenu, _) = self.eva_bulletin_accessible(etab, acteur, role, bulletin_id).await?;
        let contenu: BulletinContenuDto =
            serde_json::from_value(contenu).map_err(|_| refus("bulletin illisible"))?;
        Ok(BulletinDetailDto { bulletin, contenu })
    }

    /// PDF d'une version (nom de fichier, octets).
    pub async fn bulletin_pdf_for_actor(
        &self,
        etab: Uuid,
        acteur: Uuid,
        role: &str,
        bulletin_id: Uuid,
    ) -> Result<(String, Vec<u8>), EntDbError> {
        let (b, _, key) = self.eva_bulletin_accessible(etab, acteur, role, bulletin_id).await?;
        let octets = self.lire_objet(etab, &key).await?;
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
            "SELECT eleve_id, matiere_id, texte FROM ent_note_appreciation
              WHERE etablissement_id = $1 AND periode_id = $2 AND eleve_id = ANY($3)",
        )
        .bind(etab)
        .bind(periode_id)
        .bind(&ids)
        .fetch_all(&mut *tx)
        .await
        .map_err(db)?;
        let compteurs = self
            .eva_compteurs_vs(etab, &ids, calc.periode.date_debut, calc.periode.date_fin)
            .await?;
        type BilanTuple = (Uuid, Uuid, i16, String);
        let bilans: Vec<BilanTuple> = sqlx::query_as(
            "SELECT b.id, b.eleve_id, b.cycle, b.synthese FROM ent_bilan_cycle b
              WHERE b.etablissement_id = $1 AND b.eleve_id = ANY($2) AND b.statut = 'valide'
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
              WHERE etablissement_id = $1 AND bilan_id = ANY($2) ORDER BY composante",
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
        let (bulletin, _, _) = self.eva_bulletin_accessible(etab, acteur, role, bulletin_id).await?;
        if bulletin.statut != "publie" {
            return Err(introuvable());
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
        let (bulletin, _, _) = self.eva_bulletin_accessible(etab, acteur, role, bulletin_id).await?;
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
        }
    }

    #[test]
    fn bulletin_pdf_accents_lisibles_et_tableau_sur_trois_pages() {
        use ent_pdf::releve::{texte, texte_des_pages, verifier_structure};
        let pdf = rendre_bulletin_pdf(&contenu_test(40));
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
        assert_eq!(pdf, rendre_bulletin_pdf(&contenu_test(40)));
    }
}
